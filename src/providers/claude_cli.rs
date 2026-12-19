// Author: Julian Bolivar
// Version: 4.2.0
// Date: 2026-09-20

use crate::error::ProviderError;
use crate::provider::{
    Completion, CompletionConfig, CompletionTelemetry, LlmProvider, ReasoningControl,
    ReasoningState, resolve_claude_alias,
};
use serde::Deserialize;
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// LLM provider that communicates with Claude via the `claude` CLI tool
/// as a subprocess using `tokio::process`.
///
/// Supports model alias resolution (e.g., "sonnet" maps to "claude-sonnet-4-6"),
/// detects nested session environments via the `CLAUDECODE` env var, and handles
/// double-nested JSON parsing from the CLI output envelope.
///
/// Feature-gated behind `claude-cli`.
///
/// # Security
///
/// `tokio::process::Command::new("claude")` calls the executable directly without
/// invoking a shell, preventing shell injection even with user-controlled prompts.
///
/// Neither prompt travels on the command line, where any local user could read it in a
/// process listing. The user prompt goes through stdin. The system prompt goes into a
/// private temp file whose path is passed with `--system-prompt-file`; the file name never
/// contains any of the prompt. On Unix the file is readable and writable by its owner only
/// (`0600`). On Windows it inherits the ACL of the user's `%TEMP%` directory, which on a
/// standard profile was measured with `icacls` to grant only the user, `SYSTEM` and the
/// Administrators group. The user is the account the process runs as; under an elevated
/// token the file's owner is the Administrators group instead, which changes nothing about
/// who can read it. The file is exactly as private as that directory: if `%TEMP%` is
/// redirected or shared, whoever can read it can read the system prompt.
///
/// The file lives for one call. It is removed when the call ends, whether it succeeded,
/// failed, timed out or was cancelled. If the process dies before it can remove the file
/// (a kill, a power cut, `process::exit`), two things clean up after it: on Windows the OS
/// deletes the file as soon as its last handle closes, and on every platform the files of
/// this kind older than 24 hours are swept before the next one is created. That sweep has
/// limits. Leftovers of another process are always swept; this process's own are swept
/// only once it has been creating temp files for 24 hours. Nothing is recovered if no
/// process ever calls the CLI again. And a direct call to [`LlmProvider::complete`] outside
/// the orchestrator, which is what applies the timeout, can lose its live file to the
/// sweep if it runs for more than 24 hours. When a call is cancelled while the CLI is still
/// running, the CLI is killed and the file is removed only after it has exited, with no
/// deadline on that wait: a CLI that never exits keeps its file until it does or until a
/// later sweep. This is accepted on purpose, because removing the file earlier would leave
/// a running CLI reading a file that is gone.
///
/// # CLI version
///
/// `--system-prompt-file` was verified against Claude Code CLI **2.1.353**; that is the
/// minimum this provider supports. The option is not listed as an option of its own in
/// `claude --help`, so a CLI that does not know it fails the call with
/// [`ProviderError::Process`] whose `stderr` names the option. When that happens, check the
/// CLI version. Like every `Process` error it is not retried and it condemns the lineage for
/// the whole run. In the rotation telemetry it appears as `kind: transport` with
/// `is_connection == false`, so it is not a network failure, and its `detail` starts with
/// `process error (exit_code=` followed by what the CLI printed.
///
/// When the API keeps answering with an error, the CLI may send further requests of its own
/// that carry its default system prompt instead of the one this provider passed. That was
/// observed with 2.1.353 against a server that answered every request with HTTP 400; it was
/// not observed on successful calls. This provider does not control those requests.
///
/// # Windows Limitation
///
/// `child.kill()` on Windows uses `TerminateProcess`, which does not propagate to
/// grandchild processes. If the `claude` CLI spawns subprocesses, those may survive
/// a timeout kill.
///
/// # Examples
///
/// ```no_run
/// use magi_core::providers::claude_cli::ClaudeCliProvider;
/// use magi_core::provider::{LlmProvider, CompletionConfig};
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let provider = ClaudeCliProvider::new("sonnet")?;
/// assert_eq!(provider.name(), "claude-cli");
/// assert_eq!(provider.model(), "claude-sonnet-4-6");
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct ClaudeCliProvider {
    /// The resolved model identifier sent to the CLI.
    model_id: String,
    /// The executable to launch. `"claude"` for every constructor a consumer can
    /// reach; the test-only constructor points it at a stub instead.
    ///
    /// It exists because the defect this provider carries is a deadlock between
    /// TWO PROCESSES, and a mock cannot reproduce one: the test needs a real child
    /// that writes to stderr before it reads stdin. Nothing else about the
    /// provider changes -- the default is the same literal that was hard-coded.
    binary: String,
}

/// The executable every consumer-reachable constructor launches.
const DEFAULT_BINARY: &str = "claude";

/// The CLI option that names the file holding the system prompt.
const PROMPT_FILE_FLAG: &str = "--system-prompt-file";

/// Name prefix of every system-prompt temp file this provider creates.
///
/// The orphan sweep only ever touches entries that start with this prefix followed by
/// `-`, so nothing else in the temp directory is at risk.
const TEMP_FILE_PREFIX: &str = "magi-core-system-prompt";

/// Age past which a leftover system-prompt temp file is swept as an orphan.
///
/// A temp file lives for a single CLI call. Under [`Magi`](crate::orchestrator::Magi) that
/// call is bounded by the agent timeout (`MagiConfig::timeout`, 1 320 s by default), and
/// 24 hours is orders of magnitude above it, so no file of a live call -- of this process
/// or of another one -- can reach this age. A `timeout` configured at 24 hours or more is
/// outside what is supported.
///
/// The bound holds only under the orchestrator. [`ClaudeCliProvider::complete`] is public
/// and applies no timeout of its own, so a direct call against a CLI that hangs has no
/// bounded lifetime: after 24 hours its live file can be swept by another process's next
/// creation, or by this process's once it has been creating temp files for 24 hours (see
/// [`sweep_orphans`]). The harm is bounded: that call loses a file the CLI already read
/// when it started.
const ORPHAN_TEMP_FILE_AGE: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Unix permission bits of the temp file: read and write for its owner only.
#[cfg(unix)]
const OWNER_READ_WRITE_MODE: u32 = 0o600;

/// `CreateFileW` flag `FILE_FLAG_DELETE_ON_CLOSE`: the OS deletes the file when its last
/// handle closes, even if the process dies without running any destructor.
#[cfg(windows)]
const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;

/// `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`.
///
/// Without `FILE_SHARE_DELETE` no other process -- the CLI included -- could open a file
/// that was created with [`FILE_FLAG_DELETE_ON_CLOSE`].
#[cfg(windows)]
const WINDOWS_SHARE_ALL: u32 = 0x0000_0007;

/// Per-process counter that keeps two temp file names apart within one nanosecond.
static TEMP_FILE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The instant, on the monotonic clock, at which this process created its first temp file.
///
/// Every temp file of this process is created after it, so the real age of any of them is
/// at most `elapsed()`. A jump of the wall clock does not move it.
static TEMP_FILE_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// A private temp file that holds the CLI system prompt for the length of one call.
///
/// The file is created with `create_new`, so an existing path -- planted or left behind --
/// is never opened or overwritten. Its name never derives from its contents. On Unix the
/// file is readable and writable by its owner only (`0600`). On Windows no ACL is set: the
/// file inherits the DACL of the user's `%TEMP%` directory, which on a standard profile
/// grants only the user the process runs as, `SYSTEM` and the Administrators group; setting
/// one explicitly would need `unsafe` code or a dependency.
///
/// Cleanup has three layers:
///
/// 1. `Drop` removes the file on success, error, timeout and cancellation.
/// 2. On Windows the file is opened with [`FILE_FLAG_DELETE_ON_CLOSE`] and the handle lives
///    inside the struct, so the OS deletes the file when the handle closes, even if the
///    process dies without running `Drop` (a kill, `process::exit`, `panic = "abort"`).
/// 3. Before every creation, [`sweep_orphans`] removes files of this kind older than
///    [`ORPHAN_TEMP_FILE_AGE`]; on Unix this is the only layer that survives a dead process.
///
/// Creating the file costs O(n) in the length of the contents, plus one sweep of the
/// target directory.
struct TempFile {
    /// Where the file lives.
    path: std::path::PathBuf,
    /// The delete-on-close handle. Nobody reads it: it is kept only so the handle stays
    /// open while the file is alive.
    #[cfg(windows)]
    _delete_on_close: std::fs::File,
}

impl TempFile {
    /// Creates a temp file holding `contents` in the system temp directory.
    ///
    /// # Errors
    ///
    /// Same as [`TempFile::create_in`].
    fn create(contents: &str) -> std::io::Result<TempFile> {
        Self::create_in(&std::env::temp_dir(), contents)
    }

    /// Creates a temp file holding exactly the bytes of `contents` in `dir`.
    ///
    /// It first sweeps the orphans of `dir` (see [`sweep_orphans`]); the sweep never fails
    /// the creation. The name is `{TEMP_FILE_PREFIX}-{pid}-{seq}-{nanos}.txt`. If that name
    /// already exists (a reused pid plus a clock that went back, or a planted entry), the
    /// creation fails with `AlreadyExists` and is not retried under another name.
    ///
    /// # Errors
    ///
    /// Any I/O error from opening or writing the file. If the write fails, the file is
    /// removed before returning.
    ///
    /// # Complexity
    ///
    /// O(n) in the length of `contents`, plus O(entries of `dir`) for the sweep.
    fn create_in(dir: &std::path::Path, contents: &str) -> std::io::Result<TempFile> {
        use std::io::Write;

        let process_age = TEMP_FILE_EPOCH
            .get_or_init(std::time::Instant::now)
            .elapsed();
        sweep_orphans(
            dir,
            std::time::SystemTime::now(),
            ORPHAN_TEMP_FILE_AGE,
            process_age,
        );
        let seq = TEMP_FILE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = dir.join(format!(
            "{TEMP_FILE_PREFIX}-{}-{seq}-{nanos}.txt",
            std::process::id()
        ));
        let file = open_new(&path)?;
        // The struct exists before the write, so a failed write still removes the file.
        #[cfg(windows)]
        let temp = TempFile {
            path,
            _delete_on_close: file,
        };
        #[cfg(windows)]
        let mut writer = &temp._delete_on_close;
        #[cfg(not(windows))]
        let temp = TempFile { path };
        #[cfg(not(windows))]
        let mut writer = file;
        writer.write_all(contents.as_bytes())?;
        writer.flush()?;
        Ok(temp)
    }

    /// The path of the file, to hand to the CLI.
    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

/// Removes the file.
///
/// `NotFound` is the one error ignored: the file is already gone, which is the result
/// this destructor wants. Any other error is logged with `tracing::warn!` and swallowed,
/// never a panic, because a destructor must not fail the call that owns it.
///
/// On Windows, while the delete-on-close handle is open, a file that someone else removed
/// first stays delete-pending, so `remove_file` here may answer `PermissionDenied` instead
/// of `NotFound`. That is logged like any other error, and the OS deletes the file a moment
/// later, when the handle closes.
impl Drop for TempFile {
    fn drop(&mut self) {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!(
                path = %self.path.display(),
                error = %e,
                "could not remove the system prompt temp file"
            ),
        }
    }
}

/// Opens a brand-new file at `path` for writing.
///
/// `create_new` refuses a path that already exists, so an entry planted there is never
/// opened or overwritten. On Unix the file is created with mode `0600`. On Windows it is
/// opened with [`FILE_FLAG_DELETE_ON_CLOSE`] and [`WINDOWS_SHARE_ALL`], so the OS deletes it
/// when the returned handle and every other handle on it close, and the CLI can still
/// open it meanwhile.
///
/// # Errors
///
/// `AlreadyExists` if `path` exists, or any other I/O error from the open.
fn open_new(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(OWNER_READ_WRITE_MODE);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options
            .share_mode(WINDOWS_SHARE_ALL)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
    }
    options.open(path)
}

/// Removes the system-prompt temp files of `dir` that were left behind by a process that
/// died without running `Drop`.
///
/// An entry is removed when its name starts with `{TEMP_FILE_PREFIX}-` and its
/// modification time is more than `max_age` before `now`. An entry whose modification time
/// cannot be read, or lies after `now`, is kept. The name filter runs before any metadata
/// is read, so an unrelated entry costs only its name in the listing. Entries are not
/// filtered by type.
///
/// **This process's own files.** An entry named `{TEMP_FILE_PREFIX}-{pid}-` with this
/// process's id belongs to a call of this process that may still be running, and a wall
/// clock that jumps forward by more than `max_age` (a misset clock corrected by NTP, a
/// resumed VM) would make it look stale. While `process_age` -- the age of this process on
/// the monotonic clock, measured from [`TEMP_FILE_EPOCH`] -- is below `max_age`, those
/// entries are never swept: no file of this process can really be that old. Once
/// `process_age` reaches `max_age`, they are judged like any other entry, so a stale
/// remnant of this process is still reclaimed by a long-lived host.
///
/// What the sweep does not cover:
///
/// - (a) a clock jump of more than `max_age` in a process that has been creating temp
///   files for `max_age` can sweep the file of a live call of this process;
/// - (b) an orphan of an earlier process that had the same pid stays exempt until this
///   process reaches `max_age`, and is swept then;
/// - (c) a clock jump between different processes;
/// - a direct call to [`ClaudeCliProvider::complete`] outside the orchestrator that runs
///   longer than [`ORPHAN_TEMP_FILE_AGE`] (see that constant).
///
/// **Errors never fail the caller.** A listing error is logged with one `tracing::warn!`
/// and the sweep returns. A deletion error other than `NotFound` is counted, and one
/// `tracing::warn!` at the end reports the count and the first path, so a sweep never
/// writes more than two log lines whatever the size of the directory. `NotFound` means
/// another sweep removed the entry between the listing and the deletion, which is the
/// result wanted. An old entry that cannot be removed (a directory carrying the prefix, or
/// another user's orphan under a sticky-bit `/tmp`) is reported on every sweep while it
/// exists.
///
/// # Complexity
///
/// O(entries of `dir`) per call. There is one sweep per CLI call, and each call already
/// spawns a process: listing 33 512 entries took 155-209 ms on a Windows host, and 50 000
/// entries 0.08 s on Linux. A run of `analyze()` pays one listing per CLI call it makes,
/// so the ratio of sweep to call does not grow with the run. The work is blocking file
/// system I/O; [`ClaudeCliProvider::complete`] runs it on tokio's blocking pool, so it
/// never holds an executor thread.
fn sweep_orphans(
    dir: &std::path::Path,
    now: std::time::SystemTime,
    max_age: std::time::Duration,
    process_age: std::time::Duration,
) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            tracing::warn!(
                dir = %dir.display(),
                error = %e,
                "could not list the temp directory to sweep orphan prompt files"
            );
            return;
        }
    };
    let prefix = format!("{TEMP_FILE_PREFIX}-");
    let own_prefix = format!("{TEMP_FILE_PREFIX}-{}-", std::process::id());
    let exempt_own = process_age < max_age;
    let mut failed = 0usize;
    let mut first_failure: Option<(std::path::PathBuf, std::io::Error)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(&prefix) || (exempt_own && name.starts_with(&own_prefix)) {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age <= max_age {
            continue;
        }
        let path = entry.path();
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                failed += 1;
                if first_failure.is_none() {
                    first_failure = Some((path, e));
                }
            }
        }
    }
    if let Some((path, error)) = first_failure {
        tracing::warn!(
            count = failed,
            first = %path.display(),
            error = %error,
            "could not remove orphan system prompt temp files"
        );
    }
}

/// The child process of one CLI call and the temp file that holds its system prompt,
/// released together.
///
/// **Invariant:** both fields are `Some` from [`CliInvocation::new`] until `Drop`. They are
/// `Option`s only so that `Drop` can move both values into a task. The order in which the
/// fields are declared plays no part: `Drop` takes both with `take()` and fixes the order of
/// release in its body.
///
/// # Why the guard exists
///
/// `kill_on_drop` kills the child but does not wait for it to die, and on Windows a file
/// that a still-running process opened without `FILE_SHARE_DELETE` cannot be deleted (the
/// removal fails with a sharing violation, os error 32). A `TempFile` dropped next to a
/// child that is being killed would therefore leave the system prompt on disk. Measured
/// without this guard: the file was still there, three runs out of three. So the guard
/// releases the file only once the child has exited.
///
/// # What `Drop` does, in order
///
/// 0. If `try_wait` says the child already exited (the normal path: the call waited for
///    it), the file is released at once. An error from `try_wait` counts as a live child.
/// 1. The child is sent a kill with `start_kill`; an error goes to `tracing::warn!`.
/// 2. If a tokio runtime is current, a task is spawned that waits for the child (an error
///    goes to `tracing::warn!`) and only then releases the file.
/// 3. With no runtime, nothing can wait: the child and the file are released at once (a
///    best-effort removal) and a `tracing::warn!` names the orphan sweep as the fallback.
///    If the child still holds the file without delete sharing, the removal fails and
///    the file waits for the sweep.
///
/// The same path runs whether or not the temp file keeps its own delete-on-close handle.
/// On Windows with that handle, and on Unix, the wait is defence in depth: no test fails on
/// an unmutated tree without it. It is indispensable on Windows when the handle cannot be
/// kept. Two paths, with and without the wait, would duplicate `Drop` and its proof.
///
/// # Gaps, stated rather than hidden
///
/// - If the runtime is shutting down, the spawned task is discarded without running; the
///   file is then left to `TempFile`'s own `Drop` and to the orphan sweep.
/// - The task of step 2 has **no bound**: nobody awaits it and `wait()` has no deadline,
///   so a child that will not be reaped (blocked in an uninterruptible wait, for instance)
///   keeps one task and one temp file alive until it exits or the process ends. The only
///   backstop is the 24-hour orphan sweep, and only from a later call. A deadline is not
///   added on purpose: it would release the file in exactly the case the guard covers.
///
/// # Complexity
///
/// O(1) per call, plus one task per call dropped while its child is alive. What is retained
/// is at most one task and one file per such call, never growth per finished call.
struct CliInvocation {
    /// The running CLI. `Some` from `new` until `Drop`.
    child: Option<tokio::process::Child>,
    /// The system prompt file the CLI reads. `Some` from `new` until `Drop`.
    prompt_file: Option<TempFile>,
}

impl CliInvocation {
    /// Binds `child` and the `prompt_file` it reads, so they are released together.
    fn new(child: tokio::process::Child, prompt_file: TempFile) -> CliInvocation {
        CliInvocation {
            child: Some(child),
            prompt_file: Some(prompt_file),
        }
    }

    /// Waits for the child and collects its stdout and stderr, without consuming it.
    ///
    /// It takes `&mut self` because the guard must still own the child while the wait is in
    /// progress, which is exactly when a cancellation arrives.
    ///
    /// **Concurrency contract:** both pipe reads, each to EOF, and the `wait()` advance
    /// together from the first poll; none waits for another. A child that writes more than
    /// a pipe buffer holds (about 64 KiB) blocks until somebody reads that pipe, so awaiting
    /// the exit before reading, or reading stdout to EOF before starting on stderr, would
    /// hang the call until the orchestrator's timeout and deliver it as an opaque `Timeout`.
    ///
    /// Two simpler shapes were rejected:
    ///
    /// - (A) moving the `Child` out and calling tokio's `Child::wait_with_output`: it
    ///   consumes the child, so during the wait the guard no longer has it and its `Drop`
    ///   cannot wait for the child before releasing the file.
    /// - (B) reading stdout and stderr in two `tokio::spawn` tasks next to `wait()`: the
    ///   guard keeps the child, but the two tasks outlive a cancelled call unless their
    ///   handles are kept and aborted in the same `Drop`, which adds state and paths.
    ///
    /// Three futures over `&mut self`, joined in the same poll with no task, die with the
    /// call's future and add no state.
    ///
    /// # Errors
    ///
    /// Any I/O error from reading the pipes or waiting (the wait's error first), or an
    /// error if the child was already released, which `complete` never does.
    async fn wait_with_output(&mut self) -> std::io::Result<std::process::Output> {
        let Some(child) = self.child.as_mut() else {
            return Err(std::io::Error::other("the CLI child was already released"));
        };
        let stdout = read_pipe(child.stdout.take());
        let stderr = read_pipe(child.stderr.take());
        let ((stdout, stderr), status) = join_both(join_both(stdout, stderr), child.wait()).await;
        Ok(std::process::Output {
            status: status?,
            stdout: stdout?,
            stderr: stderr?,
        })
    }
}

/// Releases the child and the temp file together, in the order described on
/// [`CliInvocation`]: the file goes only once the child has exited, when that can be waited
/// for. Never panics; every error is logged with `tracing::warn!`.
impl Drop for CliInvocation {
    fn drop(&mut self) {
        let (Some(mut child), Some(prompt_file)) = (self.child.take(), self.prompt_file.take())
        else {
            return;
        };
        if let Ok(Some(_)) = child.try_wait() {
            drop(prompt_file);
            return;
        }
        if let Err(e) = child.start_kill() {
            tracing::warn!(error = %e, "could not kill the CLI child");
        }
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    if let Err(e) = child.wait().await {
                        tracing::warn!(error = %e, "could not wait for the killed CLI child");
                    }
                    drop(prompt_file);
                });
            }
            Err(no_runtime) => {
                drop(child);
                drop(prompt_file);
                tracing::warn!(
                    error = %no_runtime,
                    "no runtime to wait for the killed CLI child; its prompt file was \
                     removed at once if possible, and the orphan sweep is the fallback"
                );
            }
        }
    }
}

/// Reads `pipe` to its end; an absent pipe reads as empty.
///
/// # Errors
///
/// Any I/O error from the read.
async fn read_pipe<R>(pipe: Option<R>) -> std::io::Result<Vec<u8>>
where
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::AsyncReadExt;

    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        pipe.read_to_end(&mut bytes).await?;
    }
    Ok(bytes)
}

/// Polls `a` and `b` in the same task until both are done, and returns both outputs.
///
/// Polled by hand rather than with `tokio::join!`: that macro lives behind tokio's `macros`
/// feature, which this crate enables only as a dev-dependency (`cargo tree -e normal` shows
/// no `tokio-macros` in the runtime graph), and turning it on would hand every consumer a
/// new proc-macro crate.
///
/// The semantics are the ones the CLI call needs and the ones `try_join!` would not give:
/// both futures run to completion and neither is cancelled when the other resolves. When
/// the child dies mid-write there is a broken pipe AND an exit code waiting, and the
/// caller's precedence needs both -- cancelling on the first error would deliver the pipe
/// error and lose the exit code, which is the datum that wins. There is no `spawn` either,
/// so nothing outlives the caller's future.
///
/// **Re-poll invariant:** the closure runs again on every wake, so a poll that returns
/// `Pending` leaves the state as it found it. `take()` empties both slots, so the second
/// arm puts back whichever output was already there; without that, a ready future's output
/// would be lost and the join would wait forever. Destructured rather than unwrapped, so
/// no scheduling order can turn it into a panic.
async fn join_both<A, B>(a: A, b: B) -> (A::Output, B::Output)
where
    A: std::future::Future,
    B: std::future::Future,
{
    let mut a = std::pin::pin!(a);
    let mut b = std::pin::pin!(b);
    let mut a_done = None;
    let mut b_done = None;
    std::future::poll_fn(|cx| {
        if a_done.is_none()
            && let std::task::Poll::Ready(v) = a.as_mut().poll(cx)
        {
            a_done = Some(v);
        }
        if b_done.is_none()
            && let std::task::Poll::Ready(v) = b.as_mut().poll(cx)
        {
            b_done = Some(v);
        }
        match (a_done.take(), b_done.take()) {
            (Some(x), Some(y)) => std::task::Poll::Ready((x, y)),
            (x, y) => {
                a_done = x;
                b_done = y;
                std::task::Poll::Pending
            }
        }
    })
    .await
}

impl ClaudeCliProvider {
    /// Creates a new `ClaudeCliProvider` with model alias resolution.
    ///
    /// # Model Aliases
    ///
    /// - `"sonnet"` maps to `"claude-sonnet-4-6"`
    /// - `"opus"` maps to `"claude-opus-4-7"`
    /// - `"haiku"` maps to `"claude-haiku-4-5-20251001"`
    /// - Any string containing `"claude-"` is passed through as-is
    /// - Anything else returns `ProviderError::Auth`
    ///
    /// # Errors
    ///
    /// - `ProviderError::NestedSession` if `CLAUDECODE` env var is set
    /// - `ProviderError::Auth` if the model alias is unknown
    pub fn new(model: impl Into<String>) -> Result<Self, ProviderError> {
        if std::env::var("CLAUDECODE").is_ok() {
            return Err(ProviderError::NestedSession);
        }

        let model = model.into();
        let model_id = resolve_claude_alias(&model)?;

        Ok(Self {
            model_id,
            binary: DEFAULT_BINARY.to_string(),
        })
    }

    /// Creates a provider that launches `binary` instead of `claude`.
    ///
    /// Test-only, and behind `test-utils`, which is NOT in `default` -- so a consumer
    /// reaches it only by asking for it. It is not invisible, though: `docs.rs` builds
    /// this crate with every feature on, so it renders there like any other published
    /// item. What the gate buys is that nobody depends on it by accident, not that it
    /// cannot be seen.
    ///
    /// It exists for one reason: the deadlock this provider can hit is between two
    /// processes, and reproducing it needs a real child whose behaviour the test
    /// controls.
    ///
    /// **The nested-session guard is KEPT deliberately.** Pointing the provider at
    /// a stub does not make the caller any less nested, and dropping the check here
    /// would mean the test path and the production path disagree about when
    /// construction is legal -- so a test could pass in a shape production refuses.
    /// The consequence is real and the caller has to handle it: a development
    /// machine that IS a Claude Code session sets `CLAUDECODE`, so every
    /// integration test has to clear it around the construction. That is what
    /// [`crate::test_support::without_claudecode`] is for.
    ///
    /// # Errors
    ///
    /// - [`ProviderError::NestedSession`] if `CLAUDECODE` is set.
    /// - [`ProviderError::Auth`] if the model alias is unknown.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn with_binary(
        binary: impl Into<String>,
        model: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        if std::env::var("CLAUDECODE").is_ok() {
            return Err(ProviderError::NestedSession);
        }

        let model = model.into();
        let model_id = resolve_claude_alias(&model)?;

        Ok(Self {
            model_id,
            binary: binary.into(),
        })
    }

    /// Returns the provider name.
    pub fn name(&self) -> &str {
        "claude-cli"
    }

    /// Returns the resolved model identifier.
    pub fn model(&self) -> &str {
        &self.model_id
    }

    /// Builds the CLI arguments for launching the `claude` subprocess.
    ///
    /// Returns
    /// `["--print", "--output-format", "json", "--model", model_id, "--system-prompt-file", path]`.
    ///
    /// Only the PATH of the system prompt file is on the command line, never its text. The
    /// path stays an `OsString` all the way to the child: a temp directory whose name is not
    /// valid Unicode must reach the CLI unchanged, which a lossy conversion would not do.
    fn build_args(&self, system_prompt_file: &std::path::Path) -> Vec<std::ffi::OsString> {
        vec![
            "--print".into(),
            "--output-format".into(),
            "json".into(),
            "--model".into(),
            std::ffi::OsString::from(&self.model_id),
            PROMPT_FILE_FLAG.into(),
            system_prompt_file.as_os_str().to_os_string(),
        ]
    }
}

/// Deserializes the CLI envelope ONCE and applies its error convention.
///
/// Split out so a caller that also wants the envelope's `usage` does not pay for a second full
/// parse of the same bytes into the same type — which is what it did, and the envelope carries a
/// whole completion's worth of text.
pub(crate) fn parse_envelope(raw: &str) -> Result<CliOutput, ProviderError> {
    let output: CliOutput = serde_json::from_str(raw).map_err(|e| ProviderError::Process {
        exit_code: None,
        // CAPPED, and this is the producer that made the field's guarantee false:
        // `serde_json` embeds the offending value VERBATIM, and the offending value is
        // the child's stdout -- text this crate did not author, with no bound of its
        // own. Measured before this line: a 100 KB value produced a 100,095-byte
        // diagnosis on its way to `failed_agents` and the serialized report.
        stderr: cap_to_error_budget(format!("failed to parse CLI output: {e}")),
    })?;

    if output.is_error {
        // No process to speak of here: this is the envelope alone, parsed from a
        // string. Whoever has an exit code passes it.
        return Err(classify_envelope_error(output, None));
    }

    Ok(output)
}

/// The lowest status this provider will hand to [`ProviderError::Http`].
const MIN_HTTP_STATUS: i64 = 100;

/// The highest status this provider will hand to [`ProviderError::Http`].
const MAX_HTTP_STATUS: i64 = 599;

/// Turns a failing envelope into the error its `api_error_status` describes.
///
/// # Why the status decides, and why it is gated by range
///
/// The CLI passes the upstream API's HTTP status through, so a rate limit reported
/// this way is the same condition the HTTP provider reports as `429` -- and it goes
/// through the same table. Before this, every in-band failure became `Process`, which
/// is hard-coded non-retryable, so the identical condition was retried on one path
/// and abandoned on the other with nothing declaring the asymmetry.
///
/// The range gate is not decoration. `Http.status` is `u16` and governs LINEAGE
/// CONDEMNATION, so admitting a negative or a `99999` would not be "an odd status" --
/// it would fabricate one no server returned and let it decide which lineage is
/// condemned. `u16::try_from` and never `as u16`: the cast truncates in silence, and
/// a `99999` would become `34463`, a perfectly valid `u16` and a status nobody sent.
///
/// A real status outside the range, if one ever existed, falls to `Process`. That is
/// not retried and, like any `Process` error, it condemns the lineage for the whole run;
/// what it costs is diagnosis, because the operator sees a process error where a status
/// would have named the cause.
///
/// # Complexity
/// O(n) in the length of `result`, from the cap's single copy.
fn classify_envelope_error(output: CliOutput, exit_code: Option<i32>) -> ProviderError {
    let status = match output.api_error_status {
        ApiErrorStatus::Value(n) if (MIN_HTTP_STATUS..=MAX_HTTP_STATUS).contains(&n) => {
            u16::try_from(n).ok()
        }
        ApiErrorStatus::Value(_) => None,
        ApiErrorStatus::Unreadable => {
            // PER EVENT, and deliberately not latched: the other warnings in this
            // crate name a state the builder fixes, so a second telling would describe
            // something that provably did not change. This one names an ENVELOPE, and
            // every completion brings a different one -- latching it would hide the
            // second occurrence, which is the datum that says the backend changed its
            // wire format mid-run.
            tracing::warn!(
                "the CLI envelope carried an api_error_status that is not an integer; classifying as a local process failure"
            );
            None
        }
        // The field never came, so this failure never reached the API.
        ApiErrorStatus::Absent => None,
    };

    match status {
        Some(status) => ProviderError::Http {
            status,
            body: cap_to_error_budget(output.result),
            retry_after_raw: Vec::new(),
            received_at: None,
        },
        // LABELLED, like the exit != 0 path, and CAPPED, like its sibling arm above.
        // This is the dominant in-band failure path, and leaving it raw made the
        // published contract of `ProviderError::Process.stderr` false: that field now
        // states that this provider labels whatever is not really stderr. The label
        // caps as a side effect, so the bound comes with it.
        // The exit code is the CALLER's to supply, and it is not always `None`: an
        // envelope that classifies a failure does not erase the fact that the child
        // ALSO died with its own code. `exit_code: None` is defined by this crate's
        // published rustdoc as "the process did not fail", so hard-coding it here made
        // that field say the opposite of what happened on the non-zero-exit path.
        None => ProviderError::Process {
            exit_code,
            stderr: label_envelope_diagnosis(&output.result),
        },
    }
}

/// Traces whatever the prompt write did, on a path where something else is the error.
///
/// ONE function and a `match` with no `_`, rather than an `if let` per site naming a
/// single variant. Two failure paths reach here -- a child that exited non-zero and a
/// reap that failed -- and until now both named only `Truncated`, so a `Flush` was
/// dropped in silence on exactly the paths where an operator most needs to know
/// whether the prompt ever reached the child. The success path had always handled
/// both, which made this two sites treating one fact differently from their sibling:
/// this project's most-repeated defect, and one half of it was introduced by the fix
/// for the other half.
///
/// Exhaustive on purpose (this crate's standing rule): a third variant must break the
/// build until somebody decides what it means here, rather than vanish into a `_`.
///
/// It never changes the error that gets returned. The write outcome is secondary on
/// these paths by the precedence table's own ruling; what changes is only what the
/// operator sees.
fn trace_write_outcome_on_a_failure_path(write_outcome: &Result<(), WriteFailure>, context: &str) {
    match write_outcome {
        Ok(()) => {}
        Err(WriteFailure::Truncated(e)) => tracing::warn!(
            error = %e,
            "the prompt write did not complete, but {context} and that is the diagnosis"
        ),
        // The bytes DID arrive; only the teardown failed. Worth saying precisely
        // because it is the opposite diagnosis from the arm above -- the child had the
        // prompt -- and an operator reading a process failure needs that distinction.
        Err(WriteFailure::Flush(e)) => tracing::warn!(
            error = %e,
            "the prompt was delivered but closing its pipe failed, and {context}"
        ),
    }
}

/// Classifies a child that exited non-zero, which is row (3) of the precedence table.
///
/// Extracted from `complete()` rather than left inline, and the reason is the one
/// the reviewer gave: the method had grown past 180 lines of nested matches over
/// write outcomes, exit codes and envelope shapes, and a precedence rule inverted
/// in there is exactly the defect this milestone exists to fix. The behaviour is
/// unchanged -- every arm returns the same error it returned inline.
///
/// The caller has already established `!output.status.success()`; this function
/// does not re-check it.
fn classify_child_failure(
    output: &std::process::Output,
    write_outcome: &Result<(), WriteFailure>,
) -> ProviderError {
    // Row (3): the child died for its own reason, and THAT code is the diagnosis.
    // Whatever the parent noticed about the write is secondary and goes to tracing,
    // never into the error type.
    trace_write_outcome_on_a_failure_path(write_outcome, "the child exited non-zero");
    // STDOUT FIRST. The discriminator arrives there precisely in the case where this
    // crate used to stop reading stdout, so an envelope that parses classifies the
    // failure; stderr is the FALLBACK, never the other way round. An empty stdout
    // counts as a parse failure -- it is the normal case when the binary did not
    // start, and the real reason is on stderr.
    let stdout = String::from_utf8_lossy(&output.stdout);
    match serde_json::from_str::<CliOutput>(&stdout) {
        // The envelope declares the failure, so it classifies it.
        Ok(envelope) if envelope.is_error => {
            classify_envelope_error(envelope, output.status.code())
        }
        // The two sources CONTRADICT each other: the envelope describes the
        // conversation, the exit code describes the process, and a process that died
        // did not complete whatever its last message says. The process wins, and the
        // envelope's `result` travels as the diagnosis -- LABELLED, because a field
        // named `stderr` has to say when what it carries is not stderr.
        Ok(envelope) => ProviderError::Process {
            exit_code: output.status.code(),
            stderr: label_envelope_diagnosis(&envelope.result),
        },
        Err(_) => {
            // CAPPED like everything else that reaches this field. The child's stderr
            // is arbitrary and `wait_with_output` reads it to EOF with no bound of its
            // own -- this milestone's own scenario writes 4 MiB there -- while the
            // model-authored `result`, which is inherently modest, was already
            // bounded. Capping two of three producers and leaving the unbounded one is
            // the wrong two.
            ProviderError::Process {
                exit_code: output.status.code(),
                stderr: cap_to_error_budget(String::from_utf8_lossy(&output.stderr).to_string()),
            }
        }
    }
}

/// Bounds UNLABELLED text to the budget every `ProviderError` body fits within.
///
/// Only caps when the text EXCEEDS the bound: text that fits travels whole and RAW.
/// The three `label_*` functions are the labelled counterpart; this is what everything
/// else goes through, and "everything else" is the load-bearing word -- `Process.stderr`
/// publishes a boundedness guarantee, and a guarantee is only as true as its least
/// careful producer. It was named `cap_envelope_body` while the envelope's `result` was
/// its only caller; the name stopped being true when the arbitrary-sized producers
/// started using it.
fn cap_to_error_budget(text: String) -> String {
    if text.len() <= crate::error::MAX_ERROR_BODY_PREFIX_BYTES {
        return text;
    }
    crate::error::mark_within_cap(&text, crate::error::MAX_ERROR_BODY_PREFIX_BYTES)
}

/// Strips code fences from text.
///
/// Removes `` ```json\n `` prefix and `` \n``` `` suffix if present.
/// Also handles plain `` ``` `` without language tag.
fn strip_code_fences(text: &str) -> &str {
    let stripped = text
        .strip_prefix("```json\n")
        .or_else(|| text.strip_prefix("```\n"));

    match stripped {
        Some(inner) => inner.strip_suffix("\n```").unwrap_or(inner),
        None => text,
    }
}

/// The three states of the envelope's `api_error_status`, which an `Option` could
/// not tell apart without the reader remembering which `None` was which.
///
/// * `Absent` -- the field did not come. A local CLI failure never reached the API.
/// * `Unreadable` -- it came and is not an integer.
/// * `Value(n)` -- it came and is an integer; whether it is a usable status is a
///   later question, and one this type deliberately does not answer.
#[derive(Debug, Default, PartialEq)]
pub(crate) enum ApiErrorStatus {
    #[default]
    Absent,
    Unreadable,
    Value(i64),
}

/// Reads `api_error_status` FAIL-SOFT, in both dimensions, and never returns `Err`.
///
/// The field comes from JSON this crate did not write, so a shape it cannot read must
/// not kill the envelope: `result` is the only diagnosis the CLI gives, and losing it
/// to a wire-format surprise is the same damage the whole REQ exists to avoid, entering
/// through the type instead of through the range.
///
/// Anything that is not a JSON integer becomes [`ApiErrorStatus::Unreadable`] -- a
/// string, `null`, a container, a bool, a float, and the overflow case, which is the
/// one nobody writes: an integer that is a perfectly good JSON number and does not fit
/// `i64`. It is `Unreadable` and not `Absent` because "the field did not come" and
/// "it came and I could not read it" are a local CLI failure and a wire-format
/// regression, and collapsing them is what an `Option` did.
///
/// Whether a `Value(n)` is a USABLE status is a later question, and deliberately not
/// asked here: this answers "is it an integer", the range gate answers "is it a status".
fn de_api_error_status<'de, D>(deserializer: D) -> Result<ApiErrorStatus, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_i64() {
        Some(n) => ApiErrorStatus::Value(n),
        None => ApiErrorStatus::Unreadable,
    })
}

/// Outer JSON envelope from the Claude CLI tool.
#[derive(Debug, Deserialize)]
pub(crate) struct CliOutput {
    is_error: bool,
    result: String,
    /// Why the backend stopped, when it said. Absent on envelopes that do not
    /// carry it, which is a `None` that means "this one did not say" rather than
    /// "this backend cannot".
    #[serde(default)]
    stop_reason: Option<String>,
    /// The upstream HTTP status the CLI passed through, when it did.
    ///
    /// Read by [`classify_envelope_error`], which decides whether it is a status this
    /// provider will hand to [`ProviderError::Http`].
    #[serde(default, deserialize_with = "de_api_error_status")]
    api_error_status: ApiErrorStatus,
    /// Token counts, when the CLI envelope reports them. `#[serde(default)]`:
    /// the envelope does not guarantee this field across CLI versions, and
    /// `is_error`/`result` extraction must not depend on it.
    #[serde(default)]
    usage: Option<CliUsage>,
}

/// Token counts from the CLI envelope's `usage` object.
///
/// # The envelope reports both sides
///
/// Verified against CAPTURED envelopes rather than against `CliOutput`, which is this
/// crate's own view of the wire and would only ever confirm itself: thirteen of them,
/// twelve successes and one failure, produced by the same
/// `claude --print --output-format json` this provider invokes. The envelope carries a
/// field literally named `stop_reason`, and `usage` carries `output_tokens` alongside
/// `input_tokens`. Both are read, and
/// [`crate::provider::FinishReason::from_wire`] does the translation rather than a
/// second table.
///
/// The captures are tracked, redacted to the fields a requirement consumes, under
/// `src/providers/fixtures/envelopes/`.
#[derive(Debug, Default, Deserialize)]
struct CliUsage {
    #[serde(default)]
    input_tokens: Option<u32>,
    #[serde(default)]
    output_tokens: Option<u32>,
}

/// The two ways writing the prompt can fail, kept apart because collapsing them
/// produced a false statement.
///
/// * `Truncated` -- `write_all` failed, so the child may have seen a partial prompt.
/// * `Flush` -- `write_all` COMPLETED and the teardown failed, so the bytes were
///   delivered and only the pipe's shutdown did not.
///
/// With a bare `io::Error`, a shutdown failure was reported as "prompt write did not
/// complete", which invents a truncation that did not happen -- the same class of lie
/// the labels exist to prevent.
///
/// It deliberately does NOT implement `Display`: the `label_*` helpers take
/// `&dyn Display`, so the call site has to match first and hand over the `io::Error`
/// inside. Passing the enum whole would not compile, which is the point.
#[derive(Debug)]
pub(crate) enum WriteFailure {
    Truncated(std::io::Error),
    Flush(std::io::Error),
}

/// Label put on the envelope's `result` when it travels as a process diagnosis.
///
/// A field named `stderr` carrying something that is not stderr is the defect class
/// this release corrects elsewhere, so it says what it carries. Its content is fixed
/// here rather than at the moment the code is written: two things match it -- the
/// unit test that pins it and the mutation operator that empties it -- and choosing
/// it later leaves both agreeing with whatever the code says.
///
/// `Http.body` is NOT labelled. There the field is called `body` and what it carries
/// IS the body, so a prefix would only spend diagnosis budget.
pub(crate) const ENVELOPE_DIAGNOSIS_PREFIX: &str = "cli envelope: ";

/// Labels the envelope's `result` for the `Process.stderr` path.
pub(crate) fn label_envelope_diagnosis(result: &dyn std::fmt::Display) -> String {
    label_with(ENVELOPE_DIAGNOSIS_PREFIX, result)
}

/// Label put on the write error when the prompt did not reach the child.
///
/// Its content is fixed here rather than at the moment the code is written, because
/// TWO things match it: the unit test that pins it and the mutation operator that
/// empties it. Choosing it later leaves both agreeing with whatever the code says.
pub(crate) const PROMPT_WRITE_DIAGNOSIS_PREFIX: &str = "prompt write did not complete: ";

/// Label put on the error when reaping the child failed.
///
/// A third label rather than reusing the write one, because reusing it asserted a
/// failure that did not happen: reaping a child is not writing a prompt, and a
/// `stderr` reading "prompt write did not complete" over an operating-system
/// failure is the same lie the labels exist to prevent.
pub(crate) const REAP_DIAGNOSIS_PREFIX: &str = "child reap failed: ";

/// The one place that caps and labels; every `label_*` delegates here.
///
/// The cap bounds the FINAL string, label included -- the consumer receives the
/// labelled one, so that is what must fit. Hence the budget passed to
/// `mark_within_cap` is the cap minus the prefix; handing it the whole cap yields
/// `cap + prefix.len()` bytes, which overruns the very constant that exists to
/// bound what reaches an error body.
///
/// It caps only when the text EXCEEDS the budget. Otherwise every unit test that
/// pins a literal would be asserting against a marked string and could never pass.
fn label_with(prefix: &str, text: &dyn std::fmt::Display) -> String {
    let cap = crate::error::MAX_ERROR_BODY_PREFIX_BYTES;

    // A prefix that does not itself fit leaves NO budget for anything, and the
    // prefix alone already breaks the contract -- so the prefix is what gets capped.
    // Unreachable with the three shipped prefixes (15-31 bytes), and handled rather
    // than commented, because the comment that used to stand here was FALSE about
    // the line below it: it said `mark_within_cap` returns the truncated marker for
    // a zero budget, and what it returns is the EMPTY string, after which the whole
    // prefix was concatenated in front regardless.
    if prefix.len() >= cap {
        return crate::error::mark_within_cap(prefix, cap);
    }

    let rendered = text.to_string();
    let budget = cap - prefix.len();
    if rendered.len() <= budget {
        // Only caps when the text EXCEEDS. Otherwise every sibling test asserting a
        // literal would be asserting against a marked string and could never pass.
        return format!("{prefix}{rendered}");
    }
    format!(
        "{prefix}{}",
        crate::error::mark_within_cap(&rendered, budget)
    )
}

/// Labels the error from a failed prompt write.
pub(crate) fn label_prompt_write_diagnosis(err: &dyn std::fmt::Display) -> String {
    label_with(PROMPT_WRITE_DIAGNOSIS_PREFIX, err)
}

/// Labels the error from a failed child reap.
pub(crate) fn label_reap_diagnosis(err: &dyn std::fmt::Display) -> String {
    label_with(REAP_DIAGNOSIS_PREFIX, err)
}

/// Parses the CLI output envelope into a [`Completion`], carrying whatever
/// telemetry the envelope holds.
///
/// # Parameters
/// * `raw` — the subprocess's raw stdout.
/// * `reasoning` — the caller's [`ReasoningControl`], read only to decide
///   whether to DECLARE that this provider cannot honour
///   [`ReasoningControl::Disabled`] (C-8) — `claude --print` exposes no flag
///   for its reasoning channel at all, and `ClaudeCliProvider` does **not**
///   delegate to [`crate::providers::claude::ClaudeProvider`]: it is an
///   independent struct with its own `model_id`, so omitting this call would
///   leave a provider declaring nothing — the exact silent no-op C-8 exists to
///   stop.
///
/// # Returns
/// A [`Completion`] whose text has its code fences stripped, and whose telemetry
/// carries what the envelope reported: `prompt_tokens` from `usage.input_tokens`,
/// `completion_tokens` from `usage.output_tokens`, and `finish` translated from
/// `stop_reason` by [`crate::provider::FinishReason::from_wire`]. Each stays `None`
/// when its field is absent — that says "this envelope did not report it", never a
/// zero, which would claim a measurement that did not happen.
///
/// # Errors
/// Shares its error path with [`parse_envelope`], which owns the envelope's convention.
pub(crate) fn parse_completion(
    raw: &str,
    reasoning: ReasoningControl,
) -> Result<Completion, ProviderError> {
    let output = parse_envelope(raw)?;
    let text = strip_code_fences(&output.result).to_string();

    let usage = output.usage.unwrap_or_default();

    let mut telemetry = CompletionTelemetry::unmeasured();
    if let Some(n) = usage.input_tokens {
        telemetry = telemetry.with_prompt_tokens(n);
    }
    if let Some(n) = usage.output_tokens {
        telemetry = telemetry.with_completion_tokens(n);
    }
    // `from_wire` and NOT a second table: the vocabulary is published once, in
    // `provider.rs`, and a provider that reimplements it is how two wires come to
    // disagree about the same word.
    if let Some(reason) = output.stop_reason.as_deref() {
        telemetry = telemetry.with_finish(crate::provider::FinishReason::from_wire(reason));
    }
    telemetry = telemetry.with_reasoning(match reasoning {
        // `Enabled` shares this arm with `Disabled`: this wire exposes no separate reasoning
        // channel at all, so neither position can be honoured, and both are declared the same
        // way rather than one of them silently reporting as though it worked.
        ReasoningControl::Disabled | ReasoningControl::Enabled => ReasoningState::Unsupported {
            backend: "anthropic-cli".to_string(),
            // This wire exposes no separate reasoning channel at all, so there was nothing to
            // read — which is `None`, not a zero. A zero would say the channel was read and
            // found empty, a stronger claim than anything this provider can make.
            chars: None,
            text: None,
        },
        ReasoningControl::Default => ReasoningState::NotMeasured,
    });

    Ok(Completion::new(text).with_telemetry(telemetry))
}

#[async_trait::async_trait]
impl LlmProvider for ClaudeCliProvider {
    /// Sends a completion request by launching a `claude` subprocess.
    ///
    /// The subprocess is launched directly, without a shell, so there is no
    /// shell injection risk on either channel.
    ///
    /// **Neither prompt is on the command line, so neither is bound by its
    /// length limit.** The user prompt goes through stdin. The system prompt is
    /// written, byte for byte and with no byte order mark, to a private temp
    /// file whose path goes on argv as `--system-prompt-file`; a custom prompt
    /// loaded through `with_prompts_from_directory` can therefore be larger than the
    /// 32,767 characters `CreateProcess` allows for a whole Windows command
    /// line. The CLI forwards the file's bytes unchanged (it does not even strip
    /// a BOM), which is why the file holds exactly the bytes of the prompt and
    /// nothing else. See the type-level `# Security` section for the file's
    /// permissions and cleanup.
    ///
    /// The file is created before the child is spawned. If it cannot be
    /// written, the call fails with [`ProviderError::Process`] (`exit_code:
    /// None`, a message that starts with `failed to write the system prompt
    /// file`) and no child is launched. That is the class the sibling spawn
    /// failure already uses: a local failure that stops the CLI from running,
    /// not a network one.
    ///
    /// The timeout is NOT applied here — the orchestrator wraps the
    /// entire agent task in `tokio::time::timeout`.
    ///
    /// **Note:** `config.max_tokens` / `config.temperature` are ignored because
    /// the `claude --print` CLI does not expose those flags — it uses its own
    /// server-side defaults. `config.reasoning` IS read, only to declare
    /// [`crate::provider::ReasoningState::Unsupported`] when the caller asked
    /// to disable it (C-8): the CLI exposes no such flag either, and the
    /// forbidden thing was never carrying on, it was carrying on in silence.
    /// Users who need fine-grained control should use
    /// [`ClaudeProvider`](crate::providers::claude::ClaudeProvider) (HTTP API)
    /// instead.
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        // The sweep lists the whole temp directory, so the file is created on the blocking
        // pool rather than on an executor thread the other seats share. If this future is
        // dropped while it waits, the task still finishes and its unclaimed `TempFile` is
        // dropped with it, which removes the file.
        let contents = system_prompt.to_owned();
        let created = tokio::task::spawn_blocking(move || TempFile::create(&contents))
            .await
            .map_err(std::io::Error::other)
            .and_then(|created| created);
        let prompt_file = created.map_err(|e| ProviderError::Process {
            exit_code: None,
            stderr: cap_to_error_budget(format!("failed to write the system prompt file: {e}")),
        })?;
        let args = self.build_args(prompt_file.path());

        let mut child = Command::new(&self.binary)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| ProviderError::Process {
                exit_code: None,
                // Capped too. An OS spawn error is short in practice, so this one is
                // not the leak -- it is the SIBLING SITE of the one that was, and
                // fixing the site a finding names while leaving its twin is the
                // failure this campaign has now repeated seven times. A guarantee
                // that holds for the producers somebody remembered is not a
                // guarantee.
                stderr: cap_to_error_budget(format!("failed to spawn claude process: {e}")),
            })?;

        // THE FIX. The write and the reap run CONCURRENTLY, through `join_both`,
        // which polls both to completion in this task. The reap drains stdout and
        // stderr; the defect it closed was never that it did not drain, it was that
        // it ran AFTER the write had completed. With a large prompt and a child that
        // fills its stderr pipe before reading stdin, both sides block and neither
        // can move.
        //
        // `stdin` is taken BEFORE the child moves into the guard, so the write half
        // owns its pipe and holds no borrow of the guard the reap borrows.
        let stdin = child.stdin.take();
        let mut invocation = CliInvocation::new(child, prompt_file);
        let write = async move {
            let Some(mut stdin) = stdin else {
                return Ok(());
            };
            if let Err(e) = stdin.write_all(user_prompt.as_bytes()).await {
                return Err(WriteFailure::Truncated(e));
            }
            let flush = stdin.shutdown().await;
            // EXPLICIT drop, never implicit at the end of the block. The child's EOF
            // comes from this drop, and the whole deadlock hangs off it -- an
            // implicit one is what a refactor moves without noticing.
            drop(stdin);
            flush.map_err(WriteFailure::Flush)
        };

        let (write_outcome, reaped) = join_both(write, invocation.wait_with_output()).await;

        // The reap can fail, and that branch exists. `wait_with_output()` returns
        // `io::Result<Output>`: an OS failure, not a model one, so the exit code is
        // unknown and the diagnostic gets its OWN label -- reusing the write one
        // would assert a write failure that did not happen.
        let output = match reaped {
            Ok(output) => output,
            Err(e) => {
                // THE SIBLING SITE of the one in `classify_child_failure`, and it
                // used to be missing entirely. The reap failure is the dominant error
                // and stays the one returned -- the child's state is unknown, so
                // nothing else can be asserted -- but the write outcome was being
                // dropped in silence here.
                trace_write_outcome_on_a_failure_path(&write_outcome, "reaping the child failed");
                return Err(ProviderError::Process {
                    exit_code: None,
                    stderr: label_reap_diagnosis(&e),
                });
            }
        };

        if !output.status.success() {
            return Err(classify_child_failure(&output, &write_outcome));
        }

        // Exit 0, so the write outcome is consulted BEFORE the parsing path. The
        // match is exhaustive and carries no `_`: a new variant must break the build
        // until somebody decides its consequence.
        match write_outcome {
            Ok(()) => {}
            // Rows (2) and (2b): the write did not complete, so the result is NEVER
            // `Ok`, whatever the exit code. The child may have read part of the
            // prompt and produced something from it, and returning that would be a
            // verdict on mutilated input.
            //
            // `exit_code: None` and not `Some(0)`: the process succeeded and the
            // WRITE failed, so a `Some(0)` would be a failure variant declaring
            // success.
            Err(WriteFailure::Truncated(e)) => {
                return Err(ProviderError::Process {
                    exit_code: None,
                    stderr: label_prompt_write_diagnosis(&e),
                });
            }
            // The bytes were delivered; only the teardown failed. Reporting that as a
            // truncation invents one.
            Err(WriteFailure::Flush(e)) => {
                tracing::warn!(error = %e, "the prompt was delivered; closing its pipe failed");
            }
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_completion(&stdout, config.reasoning)
    }

    fn name(&self) -> &str {
        ClaudeCliProvider::name(self)
    }

    fn model(&self) -> &str {
        ClaudeCliProvider::model(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::MAX_ERROR_BODY_PREFIX_BYTES;
    use crate::provider::FinishReason;
    use crate::provider::is_retryable;
    use crate::test_support::{
        CAPTURED_404, FAILURE_KEEP_LIST, SUCCESS_KEEP_LIST, captured_envelope_with_stop_reason,
        captured_failure_with_api_error_status, captured_failure_with_oversized_result,
        captured_failure_with_unusable_api_error_status, captured_failure_without_api_error_status,
        envelope_with_is_error_false_and_status, result_of,
    };
    use crate::test_support::{with_claudecode, without_claudecode};
    use serial_test::serial;

    #[test]
    fn the_cli_status_is_classified_like_the_http_path() {
        // E-3. Synthetic is ONLY the field the scenario varies; the shape stays
        // measured.
        let out = captured_failure_with_api_error_status(429);
        match parse_envelope(&out) {
            // ALL FOUR FIELDS, not just the status: the conversion decides every one
            // of them, and with `..` three quarters would go unpinned. `body` matters
            // most -- it is the only diagnosis the CLI gives.
            Err(ProviderError::Http {
                status,
                body,
                retry_after_raw,
                received_at,
            }) => {
                assert_eq!(status, 429);
                // Without this, an `assert_eq!` between two empty strings would pass,
                // and losing the `result` is precisely the regression.
                assert!(!body.is_empty(), "the body cannot arrive empty");
                // SHORT case: a `result` under the cap travels whole and RAW.
                // `Http.body` is NOT labelled -- the label lives on the
                // `Process.stderr` path, where a field named `stderr` has to say that
                // what it carries is not stderr. Here the field is called `body` and
                // what it carries IS the body.
                assert_eq!(
                    body,
                    result_of(&out),
                    "a `result` under the cap travels intact and raw"
                );
                assert!(body.len() <= MAX_ERROR_BODY_PREFIX_BYTES);
                assert!(
                    retry_after_raw.is_empty(),
                    "the envelope carries no equivalent header"
                );
                assert!(received_at.is_none(), "with no header there is no instant");
                assert!(is_retryable(&ProviderError::Http {
                    status,
                    body: String::new(),
                    retry_after_raw: vec![],
                    received_at: None,
                }));
            }
            other => panic!("expected Http {{ status: 429 }}, got {other:?}"),
        }
        // 404 travels the same path and is NOT retryable -- one table, both providers.
        let out_404 = captured_failure_with_api_error_status(404);
        assert!(!is_retryable(&parse_envelope(&out_404).unwrap_err()));
        // Edge (a): a status on an envelope that does not claim failure is not a
        // failure -- `is_error` governs and the status is not read.
        assert!(parse_envelope(&envelope_with_is_error_false_and_status()).is_ok());
        // A LOCAL CLI failure never reached the API, so Process is the right answer.
        assert!(matches!(
            parse_envelope(&captured_failure_without_api_error_status()),
            Err(ProviderError::Process { .. })
        ));
        // PRESENT BUT UNUSABLE is a THIRD case and not the same as absent. BOTH
        // shapes, because `null` is valid JSON for the field and a string is not, so a
        // parser can treat them differently without anyone noticing.
        for unusable in ["\"429\"", "null"] {
            assert!(
                matches!(
                    parse_envelope(&captured_failure_with_unusable_api_error_status(unusable)),
                    Err(ProviderError::Process { .. })
                ),
                "an unreadable status must not become an Http: {unusable}"
            );
        }
    }

    #[test]
    fn an_envelope_without_is_error_is_a_failure_not_a_success() {
        // Pins an invariant that is an ABSENCE: `is_error` must NOT carry
        // `#[serde(default)]`. With the attribute, an envelope that never said whether
        // it failed would deserialize as a SUCCESS -- the safe direction is the other
        // one, because a missing field is a wire this crate does not understand.
        //
        // Mutation: adding `#[serde(default)]` to `is_error` must turn this red.
        let without = r#"{"result":"something happened"}"#;
        assert!(
            serde_json::from_str::<CliOutput>(without).is_err(),
            "an envelope that does not say whether it failed must not parse as success"
        );
    }

    #[test]
    fn an_out_of_range_api_error_status_is_not_an_http_error() {
        // THE BOUNDARIES, not a far-away value. A `99999` passes with `100..=599`,
        // with `99..=600` and with `0..=99999`, so it cannot detect an off-by-one --
        // the same vacuity the oversized-result test corrects next door.
        //
        // The range is a decision of this plan rather than of the spec, and it was
        // escalated and kept: `Http.status` is `u16` and GOVERNS lineage condemnation,
        // so putting a negative or a `99999` in there is not "an odd status" -- it is
        // fabricating one no server returned and letting it decide which lineage is
        // condemned.
        //
        // Declared consequence: a real status outside `100..=599`, if one ever
        // existed, would fall to `Process`, which is not retried and condemns the
        // lineage for the whole run like any `Process` error; the cost is diagnosis.
        //
        // Mutation: widening to `99..=600` must redden TWO rows and leave the rest
        // green. If only one falls, the test is not covering both ends.
        for (value, expect_http) in [
            (99i64, false),
            (100, true),
            (599, true),
            (600, false),
            (-1, false),
            (99999, false),
        ] {
            let raw = captured_failure_with_api_error_status(value);
            let err = parse_envelope(&raw).expect_err("is_error is true, so this fails");
            if expect_http {
                match err {
                    ProviderError::Http { status, .. } => assert_eq!(
                        i64::from(status),
                        value,
                        "an in-range status must arrive unchanged"
                    ),
                    other => panic!("{value} is a usable status; got {other:?}"),
                }
            } else {
                assert!(
                    matches!(err, ProviderError::Process { .. }),
                    "{value} cannot be an HTTP status, so it must stay Process"
                );
            }
        }
    }

    #[test]
    fn an_oversized_envelope_result_is_capped_and_says_so() {
        // The cap assertion is VACUOUS against the real fixture: its `result` is two
        // lines, so `len() <= 8 KiB` holds with the truncation deleted. Only a
        // `result` that EXCEEDS the cap tells a working cap from an absent one.
        //
        // Mutation: removing the truncation from the CLI path must redden THIS test
        // and leave the short case green. If the short case falls too, it was not
        // isolated.
        let raw = captured_failure_with_oversized_result(16 * 1024);
        let ProviderError::Http { body, .. } =
            parse_envelope(&raw).expect_err("is_error is true, so this fails")
        else {
            panic!("an envelope with a usable status becomes Http");
        };
        assert!(
            body.len() <= MAX_ERROR_BODY_PREFIX_BYTES,
            "the body must fit the cap: {} > {}",
            body.len(),
            MAX_ERROR_BODY_PREFIX_BYTES
        );
        assert!(
            body.ends_with(crate::error::TRUNCATION_MARKER),
            "a capped body says so"
        );
        let original = result_of(&raw);
        let kept = body
            .strip_suffix(crate::error::TRUNCATION_MARKER)
            .expect("the marker was just asserted");
        assert!(
            original.starts_with(kept),
            "what precedes the marker is a prefix of the original result"
        );
    }

    #[test]
    fn a_non_json_stdout_is_a_process_failure() {
        // One of the two shapes the capture spike provoked. Each captured shape needs
        // a consumer: a capture without one is wasted work and, worse, reads as
        // coverage.
        //
        // SEPARATE from its sibling below rather than a loop over both, and the reason
        // is the one this milestone learned twice: a loop aborts on the first failing
        // input, so the second shape would go unasserted exactly when the first
        // regresses -- which is the moment the second matters most.
        assert!(
            matches!(
                parse_envelope("just some plain text, not JSON at all"),
                Err(ProviderError::Process { .. })
            ),
            "output that is not JSON at all must fall to Process"
        );
    }

    #[test]
    fn a_json_object_without_the_result_field_is_a_process_failure() {
        // The other captured shape, from the same fixture directory as the envelopes
        // that DO parse. Same branch, different input -- a parser can treat the two
        // differently without anyone noticing, which is why they are asserted apart.
        assert!(
            matches!(
                parse_envelope(include_str!("fixtures/envelopes/empty_object.json")),
                Err(ProviderError::Process { .. })
            ),
            "valid JSON that is not an envelope must fall to Process"
        );
    }

    #[test]
    fn the_in_band_diagnosis_is_labelled_and_capped_like_its_sibling() {
        // The IN-BAND failure path -- an envelope that declares a failure with no
        // usable status -- is the dominant one: every exit-0 `is_error: true`
        // envelope without a status reaches it. It used to hand the envelope's
        // `result` to `Process.stderr` RAW and UNBOUNDED, while the exit != 0 path
        // labelled the same content and the sibling arm of the same `match` capped
        // it.
        //
        // Both halves matter and each has its own reason:
        //
        // * LABELLED, because `ProviderError::Process.stderr` now publishes -- in
        //   PUBLIC rustdoc, on docs.rs -- that this provider labels whatever is not
        //   really stderr. Leaving the dominant path unlabelled made that sentence
        //   false the day it shipped.
        // * CAPPED, because this error reaches `failed_agents` and the serialized
        //   report, and the cap was moved into `error.rs` by this very milestone so a
        //   `ProviderError` could bound what it carries.
        //
        // The existing tests on this path assert only the VARIANT, so none of them
        // would have noticed either.
        let raw = captured_failure_without_api_error_status();
        let ProviderError::Process { stderr, .. } =
            parse_envelope(&raw).expect_err("is_error is true, so this fails")
        else {
            panic!("an envelope with no usable status stays a Process failure");
        };
        assert!(
            stderr.starts_with("cli envelope: "),
            "the dominant in-band path must label too, or the published contract of \
             `Process.stderr` is false: {stderr}"
        );
        assert!(
            stderr.contains(result_of(&raw).as_str()),
            "the envelope's own diagnosis has to survive the labelling"
        );

        // And the cap, asserted with a `result` that EXCEEDS it -- against the real
        // fixture the length check holds with the cap deleted.
        //
        // The status is dropped HERE rather than by a second helper: the oversized
        // capture keeps its `api_error_status`, so it reaches the `Http` arm and not
        // this one. Composing the two conditions locally keeps the helper honest for
        // its own caller and adds no surface.
        let oversized = {
            let mut v: serde_json::Value =
                serde_json::from_str(&captured_failure_with_oversized_result(16 * 1024))
                    .expect("the oversized fixture parses");
            v.as_object_mut()
                .expect("the fixture is an object")
                .remove("api_error_status");
            v.to_string()
        };
        let ProviderError::Process { stderr, .. } =
            parse_envelope(&oversized).expect_err("is_error is true, so this fails")
        else {
            panic!("an envelope with no usable status stays a Process failure");
        };
        assert!(
            stderr.len() <= MAX_ERROR_BODY_PREFIX_BYTES,
            "the labelled diagnosis must fit the cap: {} > {}",
            stderr.len(),
            MAX_ERROR_BODY_PREFIX_BYTES
        );
        // AND that it says so. A cap that truncated without marking would satisfy the
        // length bound above and hand the consumer a silently shortened diagnosis --
        // which is the sibling assertion this test was missing.
        assert!(
            stderr.ends_with(crate::error::TRUNCATION_MARKER),
            "a capped diagnosis has to announce the cut: {stderr}"
        );
    }

    #[test]
    fn the_diagnosis_prefix_labels_the_envelope_result() {
        // THE LITERAL, never `starts_with(ENVELOPE_DIAGNOSIS_PREFIX)`: with the
        // constant on both sides, emptying it moves both and the test stays green over
        // a label that vanished.
        assert_eq!(
            label_envelope_diagnosis(&"boom"),
            "cli envelope: boom",
            "a field named `stderr` must say when what it carries is not stderr"
        );
    }

    #[test]
    fn the_ms1_surface_this_milestone_consumes_is_reachable() {
        // COMPILATION probe, not a behaviour test: what it verifies is that these two
        // items EXIST with the visibility this milestone needs, from THIS feature set.
        // A grep finds the declaration and cannot see the `#[cfg]` that leaves it out
        // -- which is exactly the trap this milestone hit with the error-body cap, so
        // repeating it inside the guard written to avoid it would be the whole joke.
        //
        // Under the stacked branch topology it is guaranteed by construction, so this
        // is the last-resort probe for someone branching from elsewhere. The
        // assertions are deliberately trivial: one that also asserted behaviour would
        // go red for a second reason and stop being a probe.
        assert!(!crate::provider::is_retryable(
            &ProviderError::NestedSession
        ));
        assert!(crate::error::mark_within_cap("", 0).is_empty());

        // The same probe over the API SHAPES the tests assume: `FinishReason` compared
        // with `assert_eq!` needs `PartialEq + Debug`, and the two telemetry fields are
        // read through `Completion.telemetry`, never `Completion.finish` -- `Completion`
        // has exactly `text` and `telemetry`. Discovering either by compiling the Red
        // sends the executor hunting for a typo instead of a missing derive.
        assert_eq!(FinishReason::from_wire("end_turn"), FinishReason::Stop);
        let probe = parse_completion(
            r#"{"is_error":false,"result":"hi"}"#,
            ReasoningControl::default(),
        )
        .expect("a minimal envelope completes");
        assert!(probe.telemetry.finish.is_none());
        assert!(probe.telemetry.completion_tokens.is_none());
    }

    #[test]
    fn the_reap_prefix_labels_its_error() {
        // THE LITERAL, never `starts_with(REAP_DIAGNOSIS_PREFIX)`. With the constant
        // on both sides, emptying it moves both and the test stays GREEN over a
        // label that vanished -- the vacuity 3.1.0 already paid for once. The
        // mutation operator is still "empty the constant"; what changes is that it
        // can now go red.
        assert_eq!(
            label_reap_diagnosis(&"boom"),
            "child reap failed: boom",
            "the reap label is its own, because reaping a child is not writing a prompt"
        );
    }

    #[test]
    fn the_prompt_write_prefix_labels_its_error() {
        // Its OWN test and not its sibling's: a shared assertion goes green on the
        // other constant and says nothing about this one.
        assert_eq!(
            label_prompt_write_diagnosis(&"boom"),
            "prompt write did not complete: boom",
            "the write label states what failed, so the field does not lie about what it carries"
        );
    }

    #[test]
    fn label_with_caps_only_when_the_text_exceeds() {
        use crate::error::{MAX_ERROR_BODY_PREFIX_BYTES, TRUNCATION_MARKER};

        // Half of the contract: a text that fits is NOT marked. Without this, every
        // sibling test asserting a literal would be asserting against a marked
        // string and could never pass.
        assert_eq!(label_with("p: ", &"short"), "p: short");

        // The other half, and the one the mutation targets: the cap bounds the
        // LABELLED result, so the budget handed to `mark_within_cap` is the cap
        // MINUS the prefix. Passing the whole cap produces `cap + prefix.len()`
        // bytes -- an overrun of the constant that exists to bound what reaches an
        // error body, and invisible unless the length is asserted.
        let prefix = "p: ";
        let long = "x".repeat(MAX_ERROR_BODY_PREFIX_BYTES * 2);
        let labelled = label_with(prefix, &long);
        assert!(
            labelled.len() <= MAX_ERROR_BODY_PREFIX_BYTES,
            "the labelled result must fit the cap, not the cap plus the prefix: {} > {}",
            labelled.len(),
            MAX_ERROR_BODY_PREFIX_BYTES
        );
        assert!(labelled.starts_with(prefix), "the prefix survives the cap");
        assert!(
            labelled.ends_with(TRUNCATION_MARKER),
            "a capped text says so"
        );
    }

    /// A prefix LONGER than the cap must not smuggle itself past it.
    ///
    /// Unreachable with the three shipped prefixes (15-31 bytes against 8192), and
    /// pinned anyway because the comment that used to justify the gap was FALSE
    /// about the code beside it: it said `mark_within_cap` "already returns the
    /// truncated marker in that case", and with a budget of zero that function
    /// returns the EMPTY string -- after which the whole prefix is concatenated in
    /// front regardless. BOTH branches returned the prefix entire, so the function
    /// broke the contract its own rustdoc states: the cap bounds the FINAL string.
    #[test]
    fn a_prefix_longer_than_the_cap_is_itself_capped() {
        use crate::error::MAX_ERROR_BODY_PREFIX_BYTES;

        let oversized = "p".repeat(MAX_ERROR_BODY_PREFIX_BYTES + 100);

        // BOTH branches of the function, because they reach the overflow by
        // different routes: an empty text takes the early return, a non-empty one
        // goes through `mark_within_cap` with a zero budget. The first is the one
        // the finding named; testing only it would leave the sibling open, which is
        // this project's most-repeated defect.
        for text in ["", "some text"] {
            let labelled = label_with(&oversized, &text);
            assert!(
                labelled.len() <= MAX_ERROR_BODY_PREFIX_BYTES,
                "text {text:?}: the labelled result must fit the cap: {} > {}",
                labelled.len(),
                MAX_ERROR_BODY_PREFIX_BYTES
            );
        }
    }

    #[test]
    #[serial]
    fn the_cannot_test_prefix_is_emitted_only_outside_ci() {
        use crate::test_support::cannot_test;

        // The self-test of the adjudication path. It asserts the message FORMAT in
        // both directions, which is what a closing report adjudicates on and what a
        // rewording would break in silence.
        //
        // What it CANNOT prove is that the panic happens at all -- that is decided
        // by the precondition probe on a real platform. It proves the format.
        fn message_with(magi_ci: Option<&str>) -> String {
            let original = std::env::var("MAGI_CI").ok();
            unsafe {
                match magi_ci {
                    Some(v) => std::env::set_var("MAGI_CI", v),
                    None => std::env::remove_var("MAGI_CI"),
                }
            }
            let caught = std::panic::catch_unwind(|| cannot_test("the reason"));
            unsafe {
                match original {
                    Some(v) => std::env::set_var("MAGI_CI", v),
                    None => std::env::remove_var("MAGI_CI"),
                }
            }
            let payload = caught.expect_err("cannot_test always panics");
            payload
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_else(|| "<not a string payload>".to_string())
        }

        let local = message_with(None);
        assert!(
            local.starts_with("CANNOT_TEST: "),
            "off a runner the prefix is what makes the skip adjudicable: {local}"
        );
        assert!(
            !local.contains("prefix suppressed"),
            "nothing was suppressed here: {local}"
        );

        let on_ci = message_with(Some("1"));
        assert!(
            !on_ci.starts_with("CANNOT_TEST: "),
            "on a runner there must be nothing to adjudicate: {on_ci}"
        );
        assert!(
            on_ci.contains("[prefix suppressed: MAGI_CI is set]"),
            "a suppression nobody can see is worse than none: {on_ci}"
        );

        // An EMPTY variable is not "set". Without this, a machine exporting it blank
        // would close the adjudication path with nobody deciding so.
        let blank = message_with(Some(""));
        assert!(
            blank.starts_with("CANNOT_TEST: "),
            "an empty MAGI_CI must not count as set: {blank}"
        );
    }

    #[test]
    fn the_cli_envelope_reports_what_the_backend_said() {
        // The fixture is CAPTURED and redacted, never hand-written: a hand-written one
        // reproduces the view the crate already has, which is how this defect survived.
        // `parse_completion` takes the RAW string and parses it itself -- it does NOT
        // take a `CliOutput`.
        let raw = include_str!("fixtures/envelopes/success_end_turn.json");

        let completion = parse_completion(raw, ReasoningControl::default())
            .expect("a successful envelope completes");
        // `.telemetry.finish`, NOT `.finish`: `Completion` has exactly two fields --
        // `text` and `telemetry` -- and `finish` lives on `CompletionTelemetry`.
        assert!(
            completion.telemetry.finish.is_some(),
            "the backend DID say why it stopped"
        );
        assert!(
            completion.telemetry.completion_tokens.is_some(),
            "and how much it wrote"
        );
    }

    #[test]
    fn the_failure_envelope_deserializes_its_api_status() {
        // The field is ADDED in this task -- R-3 consumes it in the next one -- so its
        // deserialization is asserted HERE. Without this, the task ships a struct field
        // whose only verification lives in another commit.
        let raw = include_str!("fixtures/envelopes/failure_404.json");
        let out: CliOutput = serde_json::from_str(raw).expect("the captured envelope parses");
        assert_eq!(out.api_error_status, ApiErrorStatus::Value(404));
    }

    #[test]
    fn an_absent_api_status_is_distinguishable_from_an_unreadable_one() {
        // THE WHOLE POINT OF THE THREE-STATE TYPE. With `Option<i64>` both cases were
        // `None`, so the `warn!` R-3 adds promised a distinction the type could not
        // make: "there was no status" and "there was something I could not read" are a
        // local CLI failure and a wire-format regression, and they must not share a
        // value.
        //
        // What is asserted is the DISCRIMINATOR, not the log line. What stays uncovered
        // is someone deleting the `warn!` and leaving the arm -- declared, not
        // simulated.
        let absent: CliOutput =
            serde_json::from_str(&captured_failure_without_api_error_status()).unwrap();
        assert_eq!(
            absent.api_error_status,
            ApiErrorStatus::Absent,
            "absent must stay absent"
        );
        // EVERY JSON shape that is not an integer, not two of them. The fail-soft
        // deserializer's whole job is to never return `Err`, so its risk is a shape
        // nobody tried. The last one is the OVERFLOW case, and it is the one nobody
        // writes: an integer that is a perfectly good JSON number and does not fit
        // `i64`. It is handled correctly BY CONSTRUCTION -- serde refuses it and the
        // `deserialize_with` catches the refusal -- but "correct by construction" is
        // exactly the claim this array exists to stop trusting.
        for unusable in [
            "\"429\"",
            "null",
            "[]",
            "{}",
            "true",
            "4.29",
            "99999999999999999999",
        ] {
            let out: CliOutput =
                serde_json::from_str(&captured_failure_with_unusable_api_error_status(unusable))
                    .expect("a weird field must NOT kill the envelope");
            assert_eq!(
                out.api_error_status,
                ApiErrorStatus::Unreadable,
                "present but unreadable: {unusable}"
            );
        }
    }

    #[test]
    fn an_unknown_stop_reason_is_not_mapped_to_stop() {
        // `end_turn` is the only value captured. The rest of the vocabulary is NOT
        // invented: what is not recognised falls in the variant that says so, never in
        // Stop by default -- inventing Stop is exactly what 4.0.0 rejected.
        let raw = captured_envelope_with_stop_reason("some_future_reason");
        let completion = parse_completion(&raw, ReasoningControl::default()).unwrap();
        // THE EXACT VARIANT, not `!= Stop`. A negative assertion passes ALSO when
        // `finish` is None -- which is a DIFFERENT bug: it would mean the backend said
        // why it stopped and we dropped it. `Other` keeps the raw string, so a value
        // measured later can be promoted without losing what arrived.
        assert_eq!(
            completion.telemetry.finish,
            Some(FinishReason::Other("some_future_reason".to_string())),
            "an unrecognised stop_reason keeps its raw value; it is not Stop and not None"
        );
    }

    #[test]
    fn the_captured_envelope_keeps_exactly_the_consumed_fields() {
        // TWO fixtures, because the consumed set DIFFERS by envelope type: the success
        // one carries `stop_reason` and `usage.output_tokens`; the failure one carries
        // `api_error_status` and neither of those.
        let cases: &[(&str, &[&str])] = &[
            (
                include_str!("fixtures/envelopes/success_end_turn.json"),
                &SUCCESS_KEEP_LIST,
            ),
            (CAPTURED_404, &FAILURE_KEEP_LIST),
        ];

        for (raw, expected) in cases {
            let v: serde_json::Value = serde_json::from_str(raw).unwrap();
            let obj = v.as_object().unwrap();

            // FOUR and THREE are different numbers and both are right: the raw failure
            // capture carries four fields exclusive to a failure and only ONE of them
            // is consumed by a REQ, so after redaction its expected list has three.
            //
            // EXACT count: one key too many is as much a defect as one too few.
            assert_eq!(obj.len(), expected.len(), "fixture keys: {:?}", obj.keys());
            for key in *expected {
                assert!(obj.contains_key(*key), "consumed field {key} missing");
            }

            // NESTED, not just the root: a forbidden field under `usage` survives a
            // root-level check -- which is exactly what R-35 is for.
            if let Some(usage) = obj.get("usage").and_then(|u| u.as_object()) {
                assert_eq!(usage.len(), 1, "usage keeps only output_tokens");
                assert!(usage.contains_key("output_tokens"));
            }
            for banned in ["session_id", "uuid", "total_cost_usd", "inference_geo"] {
                assert!(!raw.contains(banned), "{banned} must have been redacted");
            }
        }
    }

    // NOTE: These tests manipulate the CLAUDECODE environment variable, which is
    // process-global state. The #[serial] attribute ensures they never run in
    // parallel, making them safe under both `cargo nextest` and `cargo test`.

    // -- BDD Scenario 23: detects nested session --

    /// CLAUDECODE env var present returns Err(ProviderError::NestedSession) in constructor.
    #[test]
    #[serial]
    fn test_new_with_claudecode_env_returns_nested_session_error() {
        with_claudecode(|| {
            let result = ClaudeCliProvider::new("sonnet");
            assert!(result.is_err());
            let err = result.unwrap_err();
            assert!(
                matches!(err, ProviderError::NestedSession),
                "expected NestedSession, got: {err}"
            );
        });
    }

    // -- Model alias resolution --

    /// new("sonnet") maps to "claude-sonnet-4-6".
    #[test]
    #[serial]
    fn test_new_sonnet_maps_to_claude_sonnet_model() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("sonnet").unwrap();
            assert_eq!(provider.model(), "claude-sonnet-4-6");
        });
    }

    #[test]
    #[serial]
    fn claude_cli_reports_no_endpoint() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("sonnet").unwrap();
            assert_eq!(provider.endpoint(), None);
        });
    }

    /// new("opus") maps to "claude-opus-4-7".
    #[test]
    #[serial]
    fn test_new_opus_maps_to_claude_opus_model() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("opus").unwrap();
            assert_eq!(provider.model(), "claude-opus-4-7");
        });
    }

    /// new("haiku") maps to "claude-haiku-4-5-20251001".
    #[test]
    #[serial]
    fn test_new_haiku_maps_to_claude_haiku_model() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("haiku").unwrap();
            assert_eq!(provider.model(), "claude-haiku-4-5-20251001");
        });
    }

    /// new("claude-custom-model") passes through (contains "claude-").
    #[test]
    #[serial]
    fn test_new_claude_prefix_passes_through() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("claude-custom-model").unwrap();
            assert_eq!(provider.model(), "claude-custom-model");
        });
    }

    /// new("invalid") returns ProviderError::Auth.
    #[test]
    #[serial]
    fn test_new_invalid_model_returns_auth_error() {
        without_claudecode(|| {
            let result = ClaudeCliProvider::new("invalid");
            assert!(result.is_err());
            let err = result.unwrap_err();
            assert!(
                matches!(err, ProviderError::Auth { .. }),
                "expected Auth, got: {err}"
            );
        });
    }

    /// Mixed case aliases (Sonnet, SONNET) rejected with ProviderError::Auth.
    #[test]
    #[serial]
    fn test_new_mixed_case_alias_returns_auth_error() {
        without_claudecode(|| {
            let result_upper = ClaudeCliProvider::new("Sonnet");
            let result_all_caps = ClaudeCliProvider::new("SONNET");
            assert!(
                matches!(result_upper.unwrap_err(), ProviderError::Auth { .. }),
                "expected Auth for 'Sonnet'"
            );
            assert!(
                matches!(result_all_caps.unwrap_err(), ProviderError::Auth { .. }),
                "expected Auth for 'SONNET'"
            );
        });
    }

    // -- Accessors --

    /// provider.name() returns "claude-cli".
    #[test]
    #[serial]
    fn test_provider_name_returns_claude_cli() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("sonnet").unwrap();
            assert_eq!(provider.name(), "claude-cli");
        });
    }

    /// provider.model() returns the resolved model_id.
    #[test]
    #[serial]
    fn test_provider_model_returns_resolved_model_id() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("opus").unwrap();
            assert_eq!(provider.model(), "claude-opus-4-7");
        });
    }

    // -- BDD Scenario 18: command arguments --

    #[test]
    #[serial]
    fn build_args_passes_the_prompt_by_file_and_never_by_text() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("sonnet").expect("constructs");
            let path = std::path::Path::new("/tmp/magi-core-system-prompt-1-0-0.txt");
            let args = provider.build_args(path);
            let expected: Vec<std::ffi::OsString> = [
                "--print",
                "--output-format",
                "json",
                "--model",
                "claude-sonnet-4-6",
                "--system-prompt-file",
            ]
            .iter()
            .map(std::ffi::OsString::from)
            .chain(std::iter::once(path.as_os_str().to_os_string()))
            .collect();
            assert_eq!(args, expected);
            assert!(!args.iter().any(|a| a == "--system-prompt"));
        });
    }

    #[test]
    #[serial]
    fn build_args_passes_the_prompt_file_path_without_lossy_conversion() {
        without_claudecode(|| {
            let provider = ClaudeCliProvider::new("sonnet").expect("constructs");
            // A name that is NOT valid Unicode: on a valid-Unicode
            // path `to_string_lossy` loses nothing, so the mutation below could never go red.
            #[cfg(windows)]
            let name: std::ffi::OsString = {
                use std::os::windows::ffi::OsStringExt;
                std::ffi::OsString::from_wide(&[0x004A, 0xD800, 0x0070])
            };
            #[cfg(unix)]
            let name: std::ffi::OsString = {
                use std::os::unix::ffi::OsStrExt;
                std::ffi::OsStr::from_bytes(b"J\xffp").to_os_string()
            };
            let path = std::env::temp_dir().join("Julián-✓").join(name);
            assert!(
                path.to_str().is_none(),
                "the fixture must not be valid Unicode"
            );
            let args = provider.build_args(&path);
            assert_eq!(args.last().map(|a| a.as_os_str()), Some(path.as_os_str()));
        });
    }

    // -- BDD Scenario 19: parses double-nested JSON --

    /// The envelope parser extracts the inner result from `{"is_error": false, "result": ...}`.
    #[test]
    fn test_parse_cli_output_extracts_inner_result() {
        let outer = r#"{"type":"result","subtype":"success","is_error":false,"result":"{\"agent\":\"melchior\",\"verdict\":\"approve\"}","usage":{"input_tokens":100}}"#;
        let result = parse_envelope(outer).unwrap().result;
        assert_eq!(result, r#"{"agent":"melchior","verdict":"approve"}"#);
    }

    // -- BDD Scenario 20: detects error in CLI response --

    /// A failing envelope with no usable status is a `Process` failure.
    ///
    /// The hand-written fixture this used to carry paired `is_error: true` with
    /// `subtype: "error"`, a combination the real CLI does NOT produce -- measured
    /// against captured envelopes, where a genuine failure carries
    /// `subtype: "success"`. An invented fixture confirms the view the crate already
    /// has instead of contrasting it, which is how the whole class of defect this
    /// milestone corrects survived.
    ///
    /// It now starts from the captured failure with its `api_error_status` removed,
    /// which is the same condition by a shape that was measured.
    #[test]
    fn test_parse_cli_output_error_flag_returns_process_error() {
        let result = parse_envelope(&captured_failure_without_api_error_status());
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            matches!(err, ProviderError::Process { .. }),
            "expected Process, got: {err}"
        );
    }

    /// Malformed JSON returns ProviderError::Process.
    #[test]
    fn test_parse_cli_output_malformed_json_returns_process_error() {
        let result = parse_envelope("not valid json");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            matches!(err, ProviderError::Process { .. }),
            "expected Process, got: {err}"
        );
    }

    // -- Task 11: telemetry the CLI provider CAN report --

    /// The envelope in this test carries `usage.input_tokens` and no `stop_reason`,
    /// so `finish` stays `None` — which says "this envelope did not report it",
    /// never a `Stop` nobody sent.
    ///
    /// This doc block is the THIRD site that claimed the wire has no `stop_reason`
    /// "verified against the envelope shape", and the third that had been checked
    /// against `CliOutput` rather than against an envelope. The requirement names
    /// two; this one is their sibling, found by grepping for the word rather than
    /// by trusting the list. Fixing the sites a finding names and leaving their
    /// siblings is the recurring shape this release exists to correct.
    #[test]
    fn an_envelope_without_a_stop_reason_leaves_finish_none() {
        // The assertion is unchanged and still true; its NAME and its message were
        // not. They said "the CLI envelope has no stop_reason", which is a claim
        // about the wire, and the wire does carry one -- measured against captured
        // envelopes. What is true is narrower and is what this test now says: THIS
        // envelope does not carry the field, so `finish` stays `None`.
        let raw = r#"{"is_error":false,"result":"hi","usage":{"input_tokens":100}}"#;
        let out = super::parse_completion(raw, ReasoningControl::default())
            .expect("valid envelope parses");
        assert_eq!(out.telemetry.prompt_tokens, Some(100));
        assert_eq!(
            out.telemetry.finish, None,
            "this envelope carries no stop_reason, so there is nothing to translate"
        );
    }

    /// Task 11 / C-8: `ClaudeCliProvider` is an INDEPENDENT struct — it does not
    /// delegate to `ClaudeProvider` — so omitting it would leave a provider
    /// declaring nothing, exactly the silent no-op this task exists to stop.
    /// The `claude --print` CLI exposes no flag for its reasoning channel at
    /// all, so `Disabled` is DECLARED here too.
    #[test]
    fn the_cli_provider_declares_unsupported_when_the_caller_disables_reasoning() {
        use crate::provider::ReasoningState;

        let raw = r#"{"is_error":false,"result":"hi"}"#;
        let out = super::parse_completion(raw, ReasoningControl::Disabled)
            .expect("valid envelope parses");
        assert!(
            matches!(
                out.telemetry.reasoning,
                ReasoningState::Unsupported { ref backend, .. } if backend == "anthropic-cli"
            ),
            "expected Unsupported{{backend: \"anthropic-cli\"}}, got {:?}",
            out.telemetry.reasoning
        );
    }

    /// Mirror of the `Disabled` test above, for `Enabled`: the CLI exposes no flag for its
    /// reasoning channel in either direction, so both positions are declared the same way
    /// rather than one of them silently reporting as though it worked.
    #[test]
    fn the_cli_provider_declares_unsupported_when_the_caller_enables_reasoning() {
        use crate::provider::ReasoningState;

        let raw = r#"{"is_error":false,"result":"hi"}"#;
        let out =
            super::parse_completion(raw, ReasoningControl::Enabled).expect("valid envelope parses");
        assert!(
            matches!(
                out.telemetry.reasoning,
                ReasoningState::Unsupported { ref backend, .. } if backend == "anthropic-cli"
            ),
            "expected Unsupported{{backend: \"anthropic-cli\"}}, got {:?}",
            out.telemetry.reasoning
        );
    }

    /// The other half of C-8: nothing asked, nothing declared.
    #[test]
    fn the_cli_provider_declares_nothing_when_reasoning_control_is_default() {
        use crate::provider::ReasoningState;

        let raw = r#"{"is_error":false,"result":"hi"}"#;
        let out =
            super::parse_completion(raw, ReasoningControl::Default).expect("valid envelope parses");
        assert_eq!(out.telemetry.reasoning, ReasoningState::NotMeasured);
    }

    // -- BDD Scenario 21: strips code fences --

    /// extract_json removes ```json ... ``` wrapping.
    #[test]
    fn test_strip_code_fences_removes_json_fence() {
        let input = "```json\n{\"key\": \"value\"}\n```";
        let result = strip_code_fences(input);
        assert_eq!(result, "{\"key\": \"value\"}");
    }

    /// extract_json removes plain ``` ... ``` wrapping.
    #[test]
    fn test_strip_code_fences_removes_plain_fence() {
        let input = "```\n{\"key\": \"value\"}\n```";
        let result = strip_code_fences(input);
        assert_eq!(result, "{\"key\": \"value\"}");
    }

    /// No fences returns text unchanged.
    #[test]
    fn test_strip_code_fences_no_fences_returns_unchanged() {
        let input = r#"{"key": "value"}"#;
        let result = strip_code_fences(input);
        assert_eq!(result, input);
    }

    /// The producer that is fed by text this crate did not author.
    ///
    /// `serde_json` embeds the offending value VERBATIM in its message, and the
    /// value here is the child's stdout -- arbitrary bytes with no bound of their
    /// own. So this path, and not the spawn one beside it, is what decides whether
    /// `Process.stderr`'s published guarantee is true. Measured before the fix:
    /// a 100 KB value produced a 100,095-byte diagnosis.
    #[test]
    fn a_parse_failure_does_not_carry_the_whole_offending_value() {
        let oversized = "A".repeat(MAX_ERROR_BODY_PREFIX_BYTES * 4);
        let raw = format!(r#"{{"is_error": "{oversized}", "result": "x"}}"#);

        let err = parse_envelope(&raw).expect_err("a string where a bool belongs cannot parse");
        let ProviderError::Process { stderr, .. } = err else {
            panic!("a parse failure is a Process error, got {err:?}");
        };
        assert!(
            stderr.len() <= MAX_ERROR_BODY_PREFIX_BYTES,
            "the parse diagnosis carries the offending value; it must fit the cap: {} > {}",
            stderr.len(),
            MAX_ERROR_BODY_PREFIX_BYTES
        );
        assert!(
            stderr.ends_with(crate::error::TRUNCATION_MARKER),
            "a capped diagnosis has to announce the cut: {stderr}"
        );
    }

    #[test]
    fn temp_file_writes_exactly_the_given_bytes() {
        let dir = tempdir_for_test("bytes");
        let file = TempFile::create_in(&dir, "line one\r\nlínea ✓\n").expect("creates");
        let read = std::fs::read(file.path()).expect("readable while alive");
        assert_eq!(read, "line one\r\nlínea ✓\n".as_bytes());
    }

    #[test]
    fn temp_file_names_never_contain_the_contents_and_are_distinct() {
        let dir = tempdir_for_test("names");
        let secret = "SECRET-SYSTEM-PROMPT-7f3a";
        let a = TempFile::create_in(&dir, secret).expect("creates a");
        let b = TempFile::create_in(&dir, secret).expect("creates b");
        assert_ne!(a.path(), b.path(), "two live files never share a path");
        for f in [&a, &b] {
            let name = f
                .path()
                .file_name()
                .and_then(|n| n.to_str())
                .expect("utf-8 name");
            assert!(name.starts_with(TEMP_FILE_PREFIX), "{name}");
            assert!(name.contains(&std::process::id().to_string()), "{name}");
            assert!(!name.contains("SECRET"), "{name}");
            assert_eq!(f.path().parent(), Some(dir.as_path()));
        }
    }

    #[test]
    fn temp_file_open_new_refuses_an_existing_path() {
        let dir = tempdir_for_test("exists");
        let path = dir.join("taken.txt");
        std::fs::write(&path, "planted").expect("plant");
        let err = open_new(&path).expect_err("create_new must refuse");
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read_to_string(&path).expect("still there"),
            "planted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn temp_file_is_owner_read_write_only_on_unix() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir_for_test("mode");
        let file = TempFile::create_in(&dir, "x").expect("creates");
        let mode = std::fs::metadata(file.path())
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    /// Well-known SID of `NT AUTHORITY\SYSTEM`.
    const SYSTEM_SID: &str = "S-1-5-18";

    /// Well-known SID of the `BUILTIN\Administrators` group.
    const ADMINISTRATORS_SID: &str = "S-1-5-32-544";

    /// Well-known SID of `OWNER RIGHTS`, which only narrows what the owner may do.
    const OWNER_RIGHTS_SID: &str = "S-1-3-4";

    /// Returns the grantees of a file's allow-ACEs that are neither the user the process runs
    /// as, nor `SYSTEM`, nor the Administrators group, nor `OWNER RIGHTS`.
    ///
    /// `OWNER RIGHTS` is accepted because it grants nothing beyond what the owner already
    /// holds: the owner is the user under a normal token and the Administrators group under an
    /// elevated one, and both are accepted anyway.
    ///
    /// The comparison is against the token user, never the file owner: under an elevated
    /// token Windows makes the Administrators group the owner of new files, while the
    /// inherited ACE still names the user. Full SIDs are compared, never SDDL aliases such as
    /// `LA` or `BA`, whose spelling depends on which account happens to be the user.
    fn unexpected_grantees<'a>(user_sid: &str, grantees: &[&'a str]) -> Vec<&'a str> {
        grantees
            .iter()
            .copied()
            .filter(|sid| {
                ![user_sid, SYSTEM_SID, ADMINISTRATORS_SID, OWNER_RIGHTS_SID].contains(sid)
            })
            .collect()
    }

    #[test]
    fn dacl_check_accepts_the_user_system_and_administrators_whoever_owns_the_file() {
        // An elevated hosted runner: the token user is the built-in administrator account
        // (RID 500, SDDL alias `LA`) and the file owner is the Administrators group.
        let user = "S-1-5-21-1326781838-1725453237-3268527573-500";
        let grantees = [SYSTEM_SID, ADMINISTRATORS_SID, user];
        assert!(unexpected_grantees(user, &grantees).is_empty());
    }

    #[test]
    fn dacl_check_accepts_owner_rights() {
        // `OWNER RIGHTS` only narrows what the owner may do; it gives no one else access.
        let user = "S-1-5-21-109643017-1657918577-1409245047-1001";
        let grantees = [SYSTEM_SID, ADMINISTRATORS_SID, user, "S-1-3-4"];
        assert!(unexpected_grantees(user, &grantees).is_empty());
    }

    #[test]
    fn dacl_check_rejects_every_other_grantee() {
        let user = "S-1-5-21-109643017-1657918577-1409245047-1001";
        let others = [
            "S-1-5-32-545", // BUILTIN\Users
            "S-1-1-0",      // Everyone
            "S-1-5-11",     // Authenticated Users
            "S-1-5-21-109643017-1657918577-1409245047-1002",
        ];
        for other in others {
            let grantees = [SYSTEM_SID, ADMINISTRATORS_SID, user, other];
            assert_eq!(unexpected_grantees(user, &grantees), vec![other]);
        }
    }

    /// Characters that open or close a PowerShell single-quoted string: the ASCII apostrophe
    /// and the four typographic single quotes.
    const POWERSHELL_SINGLE_QUOTES: [char; 5] =
        ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

    /// Quotes `text` as a PowerShell single-quoted string literal. Inside one, any of
    /// [`POWERSHELL_SINGLE_QUOTES`] is written twice to stand for itself, and nothing else is
    /// special.
    fn powershell_literal(text: &str) -> String {
        let mut quoted = String::with_capacity(text.len() + 2);
        quoted.push('\'');
        for c in text.chars() {
            if POWERSHELL_SINGLE_QUOTES.contains(&c) {
                quoted.push(c);
            }
            quoted.push(c);
        }
        quoted.push('\'');
        quoted
    }

    #[test]
    fn powershell_literal_doubles_single_quotes() {
        assert_eq!(powershell_literal(r"C:\Temp"), r"'C:\Temp'");
        assert_eq!(
            powershell_literal(r"C:\Users\O'Brien\Temp"),
            r"'C:\Users\O''Brien\Temp'"
        );
        // PowerShell also closes a single-quoted string on the typographic quotes.
        assert_eq!(
            powershell_literal("O\u{2019}Brien \u{2018}\u{201A}\u{201B}"),
            "'O\u{2019}\u{2019}Brien \u{2018}\u{2018}\u{201A}\u{201A}\u{201B}\u{201B}'"
        );
    }

    /// The real file's DACL. PowerShell prints the SID of the user this process runs as,
    /// then the SID of every allow-ACE, so the check does not depend on the language of the
    /// Windows install the way `icacls` output does.
    #[cfg(windows)]
    #[test]
    fn temp_file_dacl_on_windows_grants_only_the_user_system_and_administrators() {
        let file = TempFile::create("x").expect("creates");
        let script = format!(
            "[Security.Principal.WindowsIdentity]::GetCurrent().User.Value; \
             (Get-Acl -LiteralPath {}).GetAccessRules($true, $true, \
             [Security.Principal.SecurityIdentifier]) | \
             Where-Object {{ $_.AccessControlType -eq 'Allow' }} | \
             ForEach-Object {{ $_.IdentityReference.Value }}",
            powershell_literal(&file.path().display().to_string())
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .expect("powershell runs");
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        let user = lines.next().expect("the token user SID");
        let grantees: Vec<&str> = lines.collect();
        assert!(
            grantees.contains(&user),
            "the user is not a grantee: {text}"
        );
        let unexpected = unexpected_grantees(user, &grantees);
        assert!(
            unexpected.is_empty(),
            "unexpected grantees {unexpected:?} in {text}"
        );
    }

    #[test]
    fn temp_file_is_removed_on_drop() {
        let dir = tempdir_for_test("drop");
        let file = TempFile::create_in(&dir, "x").expect("creates");
        let path = file.path().to_path_buf();
        assert!(path.exists());
        drop(file);
        assert!(!path.exists(), "Drop must remove the file");
    }

    #[test]
    fn temp_file_drop_tolerates_a_file_already_gone() {
        let dir = tempdir_for_test("gone");
        let file = TempFile::create_in(&dir, "x").expect("creates");
        std::fs::remove_file(file.path()).expect("removed out from under it");
        // must not panic: NotFound is the one error Drop ignores. On Windows, while the
        // delete-on-close handle is open, the external removal can leave the file
        // delete-pending, so Drop may see PermissionDenied and log a warn instead; the
        // OS deletes the file when the handle closes. Either way, no panic.
        drop(file);
    }

    /// Drop's OTHER branch:
    /// a deletion error that is not `NotFound` is logged and swallowed, never a panic. A
    /// directory planted at the file's path cannot be removed with `remove_file`
    /// (`EISDIR`/`EPERM`), the same portable trick the sweep's deletion-error test uses.
    /// Unix only: on Windows a file still held by the delete-on-close handle stays
    /// delete-pending, so no directory can take its path while the `TempFile` lives.
    #[cfg(unix)]
    #[test]
    fn temp_file_drop_survives_a_deletion_error_other_than_not_found() {
        let dir = tempdir_for_test("drop-error");
        let file = TempFile::create_in(&dir, "x").expect("creates");
        let path = file.path().to_path_buf();
        std::fs::remove_file(&path).expect("removed out from under it");
        std::fs::create_dir(&path).expect("a directory now holds the path");
        drop(file); // must not panic: only NotFound is silent, everything else is a warn
        assert!(path.is_dir(), "Drop must leave what it could not remove");
    }

    #[test]
    fn temp_file_create_uses_the_system_temp_dir() {
        let file = TempFile::create("x").expect("creates");
        assert_eq!(file.path().parent(), Some(std::env::temp_dir().as_path()));
    }

    /// The orphan of a process that died without running `Drop`: older than the threshold, so the
    /// next creation sweeps it away.
    #[test]
    fn an_orphan_older_than_the_threshold_is_removed_before_the_next_temp_file() {
        let dir = tempdir_for_test("orphan");
        // Another process's id, never this one's: the
        // sweep leaves this process's files alone (see the test below). On Windows process ids
        // are multiples of four, so `id + 1` is never a live process there.
        let other_pid = std::process::id().wrapping_add(1);
        let orphan = dir.join(format!("{TEMP_FILE_PREFIX}-{other_pid}-1-1.txt"));
        std::fs::write(&orphan, "left behind").expect("plant");
        backdate(
            &orphan,
            ORPHAN_TEMP_FILE_AGE + std::time::Duration::from_secs(3_600),
        );
        let fresh = TempFile::create_in(&dir, "x").expect("creates");
        assert!(!orphan.exists(), "the sweep must remove the stale orphan");
        assert!(fresh.path().exists(), "the new file is never swept");
    }

    #[test]
    fn a_recent_file_or_one_with_another_prefix_is_left_alone() {
        let dir = tempdir_for_test("keep");
        let recent = dir.join(format!("{TEMP_FILE_PREFIX}-2-2-2.txt")); // a live call of another process
        let foreign = dir.join("someone-elses-old-file.txt");
        std::fs::write(&recent, "live").expect("plant recent");
        std::fs::write(&foreign, "not ours").expect("plant foreign");
        backdate(&foreign, ORPHAN_TEMP_FILE_AGE * 10);
        let _fresh = TempFile::create_in(&dir, "x").expect("creates");
        assert!(
            recent.exists(),
            "a file younger than the threshold belongs to a live call"
        );
        assert!(
            foreign.exists(),
            "only files with our prefix are ever swept"
        );
    }

    #[test]
    fn a_file_with_a_modification_time_in_the_future_is_left_alone() {
        let dir = tempdir_for_test("future");
        let skewed = dir.join(format!("{TEMP_FILE_PREFIX}-3-3-3.txt"));
        std::fs::write(&skewed, "clock skew").expect("plant");
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(3_600);
        std::fs::File::options()
            .write(true)
            .open(&skewed)
            .and_then(|f| f.set_modified(future))
            .expect("set a future mtime");
        // fourth argument: the process age; irrelevant
        // here (the entry carries another pid), so the youngest possible.
        sweep_orphans(
            &dir,
            std::time::SystemTime::now(),
            ORPHAN_TEMP_FILE_AGE,
            std::time::Duration::ZERO,
        );
        assert!(
            skewed.exists(),
            "an unreadable age (mtime after now) must keep the entry"
        );
    }

    /// A file named with THIS process's id belongs to
    /// a call of this process that may still be running. A wall clock that jumps forward by more
    /// than the threshold makes such a live file look stale, and the sweep of a parallel seat
    /// must not delete it. That holds only while the
    /// process itself is younger than the threshold on the monotonic clock: then no file of
    /// this process can really be that old. Dropping the own-pid rule from the sweep turns
    /// this test red.
    #[test]
    fn a_stale_looking_file_of_this_process_is_left_alone() {
        let dir = tempdir_for_test("own-pid");
        let own = dir.join(format!("{TEMP_FILE_PREFIX}-{}-6-6.txt", std::process::id()));
        std::fs::write(&own, "a live call of this process").expect("plant");
        backdate(&own, ORPHAN_TEMP_FILE_AGE * 2);
        let young_process = ORPHAN_TEMP_FILE_AGE - std::time::Duration::from_secs(3_600);
        sweep_orphans(
            &dir,
            std::time::SystemTime::now(),
            ORPHAN_TEMP_FILE_AGE,
            young_process,
        );
        assert!(
            own.exists(),
            "while the process is younger than the threshold, its files are never swept"
        );
    }

    /// The own-pid exemption is
    /// bounded: once this process has been creating temp files for longer than the threshold,
    /// a stale file of its own (a remnant of a guard dropped without a runtime, or during a
    /// runtime shutdown) is swept like any other, so a long-lived host still reclaims it.
    #[test]
    fn a_stale_file_of_this_process_is_swept_once_the_process_has_outlived_the_threshold() {
        let dir = tempdir_for_test("own-pid-old");
        let own = dir.join(format!("{TEMP_FILE_PREFIX}-{}-7-7.txt", std::process::id()));
        std::fs::write(&own, "a remnant of this process").expect("plant");
        backdate(&own, ORPHAN_TEMP_FILE_AGE * 2);
        let old_process = ORPHAN_TEMP_FILE_AGE + std::time::Duration::from_secs(3_600);
        sweep_orphans(
            &dir,
            std::time::SystemTime::now(),
            ORPHAN_TEMP_FILE_AGE,
            old_process,
        );
        assert!(
            !own.exists(),
            "a stale file of a process older than the threshold is swept like any other"
        );
    }

    /// A directory carrying the prefix cannot be removed with `remove_file` on ANY platform
    /// (`PermissionDenied` on Windows, `IsADirectory`/`PermissionDenied` on Unix), so the deletion
    /// error is reproduced portably without depending on file permissions or on running as root.
    #[test]
    fn a_sweep_deletion_error_does_not_fail_the_call() {
        let dir = tempdir_for_test("sweep-error");
        let undeletable = dir.join(format!("{TEMP_FILE_PREFIX}-4-4-4.txt"));
        std::fs::create_dir(&undeletable).expect("a directory with the prefix name");
        backdate(&undeletable, ORPHAN_TEMP_FILE_AGE * 2);
        let file =
            TempFile::create_in(&dir, "x").expect("the sweep error must not fail the creation");
        assert!(file.path().exists());
        assert!(
            undeletable.is_dir(),
            "the entry that could not be deleted is still there"
        );
    }

    /// The LIST-error branch of the sweep: a directory
    /// that does not exist cannot be listed on any platform (`NotFound`), so the branch is
    /// reproduced portably, without permission tricks (mode 0300 fails under root and has no
    /// Windows equivalent without an ACL). The sweep returns `()`, so "does not fail the call"
    /// means it returns instead of panicking.
    #[test]
    fn a_sweep_over_a_directory_that_cannot_be_listed_returns_quietly() {
        let parent = tempdir_for_test("sweep-list-error");
        let missing = parent.join("never-created");
        assert!(!missing.exists(), "the fixture must not exist");
        sweep_orphans(
            &missing,
            std::time::SystemTime::now(),
            ORPHAN_TEMP_FILE_AGE,
            std::time::Duration::ZERO,
        );
        assert!(
            !missing.exists(),
            "the sweep never creates the directory it could not list"
        );
    }

    /// The layer that survives a process dying without running `Drop`: the OS deletes the file
    /// when the last handle closes. `open_new` is exercised directly, so `TempFile::drop` is not
    /// involved at all.
    #[cfg(windows)]
    #[test]
    fn the_file_is_deleted_by_the_os_when_the_handle_closes_even_without_drop() {
        let dir = tempdir_for_test("os-delete");
        let path = dir.join(format!("{TEMP_FILE_PREFIX}-5-5-5.txt"));
        let handle = open_new(&path).expect("opens with delete-on-close");
        assert!(path.exists());
        assert!(
            std::fs::read(&path).is_ok(),
            "the share mode lets a second opener read it"
        );
        drop(handle);
        assert!(
            !path.exists(),
            "the OS must delete the file when the last handle closes"
        );
    }

    /// Sets the modification time of `path` to `age` before now.
    fn backdate(path: &std::path::Path, age: std::time::Duration) {
        let when = std::time::SystemTime::now() - age;
        let file = if path.is_dir() {
            open_dir_for_set_modified(path)
        } else {
            std::fs::File::options().write(true).open(path)
        }
        .expect("open for set_modified");
        file.set_modified(when).expect("set mtime");
    }

    /// A directory handle `set_modified` accepts: plain `File::open` on Unix; on Windows a
    /// directory only opens with `FILE_FLAG_BACKUP_SEMANTICS`, and `SetFileTime` needs
    /// `FILE_WRITE_ATTRIBUTES` access (plain `File::open` answers `Access is denied`).
    fn open_dir_for_set_modified(path: &std::path::Path) -> std::io::Result<std::fs::File> {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            const FILE_WRITE_ATTRIBUTES: u32 = 0x0000_0100;
            std::fs::File::options()
                .access_mode(FILE_WRITE_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(path)
        }
        #[cfg(not(windows))]
        {
            std::fs::File::open(path)
        }
    }

    /// A per-test directory under the system temp dir, so parallel tests never share files.
    /// Removed when the guard drops, so a run leaves nothing behind in the temp dir.
    struct TestDir(std::path::PathBuf);

    impl std::ops::Deref for TestDir {
        type Target = std::path::PathBuf;
        fn deref(&self) -> &std::path::PathBuf {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tempdir_for_test(tag: &str) -> TestDir {
        let dir = std::env::temp_dir().join(format!(
            "magi-core-tempfile-test-{}-{tag}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("test dir");
        TestDir(dir)
    }
}
