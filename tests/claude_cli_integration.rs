// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Integration tests for `ClaudeCliProvider`, driven against a real child process.
//!
//! Gated on both features: everything here needs the provider (`claude-cli`) and
//! the stub binary plus the environment helpers (`test-utils`). Without the gate
//! the file would fail to compile under default features, because
//! `CARGO_BIN_EXE_stub_cli` only exists when the stub is built.
//!
//! The file exists from the first commit of this milestone and not from the task
//! that fills it, because the per-commit gate names this binary in its filter:
//! `binary(/cli/)` matches binary NAMES, and nextest refuses to parse a filterset
//! whose `binary(...)` matches none -- measured in this tree at exit 94, not the
//! silent zero a missing filter usually gives.
//!
//! Renaming this file breaks that filter. If it is renamed, the filter in
//! `scripts/ms2_commit_gate.sh` moves in the same change.

#![cfg(all(feature = "claude-cli", feature = "test-utils"))]

mod common;

use common::{
    CLEANUP_DEADLINE, DEADLINE, POLL_INTERVAL, PROMPT_BYTES, STUB_MID_WRITE_EXIT, StubCli,
    WriteProbe, complete_against_stub, complete_with_system_against_stub, provider_for,
    wait_for_recorded_prompt_file, wait_until_gone, write_blocks_without_a_drainer,
};
use magi_core::error::ProviderError;
use magi_core::provider::{CompletionConfig, LlmProvider};
use magi_core::test_support::{
    CAP_MARKER, CAPTURED_404, ERROR_BODY_CAP, USER_PROMPT, big_prompt, cannot_test,
    captured_envelope_with_stop_reason, captured_failure_with_api_error_status,
    captured_failure_without_api_error_status, envelope_with_is_error_false, result_of,
};
use serial_test::serial;

/// The scaffolding's own test.
///
/// A stub the milestone's central assertion depends on cannot be the one thing
/// nobody verifies: if it silently emitted nothing, the precondition probe would
/// report "this platform absorbed the burst" and the deadlock scenario would
/// excuse itself with a reason that never happened.
///
/// It lives in this file rather than in `common/mod.rs` because a `#[test]` there
/// is compiled into every binary that declares `mod common;` -- it would run once
/// per binary and report under a name that appears more than once.
#[tokio::test]
#[serial]
async fn the_stub_emits_the_burst_it_was_configured_with() {
    use tokio::io::AsyncReadExt;

    const BURST: usize = 64 * 1024;

    let mut stub = StubCli::new()
        .writes_stderr_before_reading_stdin(BURST)
        .exits_mid_write();
    let exe = stub.path().to_path_buf();

    let mut child = tokio::process::Command::new(&exe)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("the stub spawns");

    // Drained HERE on purpose, unlike the precondition probe: this test measures
    // what the stub emits, not whether an undrained parent blocks.
    let mut err = child.stderr.take().expect("stderr is piped");
    let mut sink = Vec::new();
    err.read_to_end(&mut sink).await.expect("draining stderr");

    let status = child.wait().await.expect("reaping the stub");

    assert_eq!(
        sink.len(),
        BURST,
        "the stub must emit exactly the burst it was configured with"
    );
    assert_eq!(
        status.code(),
        Some(common::STUB_MID_WRITE_EXIT),
        "exits_mid_write must use the pinned exit code, which the precedence table \
         splits two of its rows by"
    );
}

/// E-10: a child that floods stderr before reading stdin must not hang the parent.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE, which is
// process-global state.
async fn a_verbose_child_does_not_hang_the_parent() {
    // The pipe buffer size is the OS's, so this asserts the PROPERTY, not a number
    // -- but the number is picked against the CEILING rather than against "more
    // than a reasonable buffer", which is intuition. Linux lets a pipe grow to
    // /proc/sys/fs/pipe-max-size, default 1 MiB: exactly that would leave ZERO
    // margin on a maximally expanded pipe. 4 MiB is 4x that ceiling.
    //
    // MEASURED HERE, and it is NOT the figure this milestone inherited. The plan
    // recorded "Windows blocks the writer at 8 KiB", which would put the margin at
    // 512x; the doubling in `PROMPT_BYTES` shows the stdin pipe on this host
    // absorbing 1 MiB and blocking at 4 MiB, so the real margin is under 4x. The
    // burst that keeps the child from reading is a separate measurement: its stderr
    // pipe absorbs 64 KiB and blocks at 1 MiB.
    //
    // That margin is what decides whether the `CANNOT_TEST` branch below is
    // reachable, so the smaller number is the one to carry: a host with a larger
    // stdin pipe can absorb this payload, and then the scenario declines to run
    // rather than passing -- which is the probe working, not a regression.
    const STDERR_BYTES: usize = 4 * 1024 * 1024;

    // PRECONDITION SEEDED BY ANOTHER PATH, and CHECKED rather than believed. If the
    // write does NOT block without a concurrent drainer, this platform absorbs the
    // whole margin, the deadlock was never exercised, and a green here would be
    // green by omission. THREE branches, not two: with a bool, a write ERROR read as
    // "absorbed" and the test excused itself with a false reason -- a harness
    // failure dressed as a platform limit. `Failed` panics WITHOUT the
    // `CANNOT_TEST:` prefix, so it is not adjudicable and blocks the round.
    match write_blocks_without_a_drainer(STDERR_BYTES, PROMPT_BYTES).await {
        WriteProbe::Blocked => {}
        // No `return`: `cannot_test` returns `!`, so it already diverges.
        WriteProbe::Absorbed => {
            cannot_test("this platform absorbed 4 MiB; the deadlock was not reproduced")
        }
        WriteProbe::Failed(e) => panic!("harness failure while seeding the deadlock: {e}"),
    }

    // EXPLICIT TIMEOUT on the call under test: without it, a regression of the
    // deadlock leaves this test HANGING instead of red, and a gate that hangs is
    // worse than one that fails -- it says nothing and burns the clock until
    // somebody kills it. 30 s is two orders of magnitude over what the call takes
    // when it works, and a fraction of any CI timeout.
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        complete_against_stub(
            // `.stdout()` is explicit: the stub has to exit 0 with a valid envelope
            // after the burst, or the `is_ok()` below cannot hold. The burst is the
            // obstacle; the happy ending is what proves it was cleared.
            StubCli::new()
                .writes_stderr_before_reading_stdin(STDERR_BYTES)
                .stdout(captured_envelope_with_stop_reason("end_turn").as_str()),
            // ONE source for the size, shared with the probe above.
            &big_prompt(PROMPT_BYTES),
        ),
    )
    .await
    // Two DIFFERENT failures, hence two assertions: the timeout says "the deadlock
    // is back", the `is_ok()` says "the call failed for something else". Collapsing
    // them would make a deadlock regression read as an ordinary provider error.
    .expect("the deadlock is back: complete() did not return within 30 s");
    assert!(
        outcome.is_ok(),
        "the call must complete instead of deadlocking"
    );
}

/// Case (3) of the precedence table: the child died, so the child's exit is the
/// diagnosis -- not the broken pipe the parent noticed.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_child_that_dies_mid_write_reports_the_process_not_the_broken_pipe() {
    let err = complete_against_stub(StubCli::new().exits_mid_write(), &big_prompt(PROMPT_BYTES))
        .await
        .unwrap_err();
    // THE EXIT CODE, not just the variant. `matches!(Process { .. })` passes for row
    // (2b) too -- which produces `exit_code: None` -- so a bare variant assertion
    // CANNOT FAIL if the precedence inverts, and inverting it is this task's own
    // mutation operator. The stub exits with a KNOWN code precisely so this
    // assertion has a number to check.
    match err {
        ProviderError::Process { exit_code, .. } => assert_eq!(
            exit_code,
            Some(STUB_MID_WRITE_EXIT),
            "row (3) must carry the child's own exit code; `None` is row (2b)"
        ),
        other => panic!("expected Process with the child's exit code, got {other:?}"),
    }
}

/// Row (2b): the write did not complete, so the result is NEVER `Ok` -- not even on
/// exit 0.
///
/// It is the only branch that could return a verdict the model formed over a
/// TRUNCATED prompt, which is exactly what the sentinel work exists to prevent. The
/// table declared it and no test asserted it, so the milestone's worst consequence
/// was the one thing left unpinned.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_failed_prompt_write_is_never_ok_even_on_exit_zero() {
    // The child reads a little, closes stdin, writes a VALID envelope and exits 0.
    // Everything about the process says success; only the write says otherwise.
    let stub = StubCli::new()
        .read_limit(4 * 1024)
        .stdout(captured_envelope_with_stop_reason("end_turn").as_str())
        .exit_code(0);

    let result = complete_against_stub(stub, &big_prompt(PROMPT_BYTES)).await;

    match result {
        Ok(_) => panic!("a truncated prompt must never produce Ok, whatever the exit code"),
        Err(ProviderError::Process {
            exit_code, stderr, ..
        }) => {
            // `None` and not `Some(0)`: the PROCESS succeeded and the WRITE failed, so
            // a `Some(0)` would be a failure variant declaring success.
            assert_eq!(
                exit_code, None,
                "the process did not fail; the write did, so there is no exit code to report"
            );
            assert!(
                stderr.starts_with("prompt write did not complete: "),
                "the field must say what actually failed: {stderr}"
            );
        }
        Err(other) => panic!("expected Process, got {other:?}"),
    }
}

/// A prompt that WAS delivered is never reported as truncated.
///
/// # This does NOT exercise `WriteFailure::Flush`, and the name used to say it did
///
/// The child here drains to EOF, so `write_all` completes, `shutdown()` succeeds and
/// the call returns `Ok`. Whether a teardown fails at all is the operating system's
/// call, so a test that demanded one would depend on something the product does not
/// control -- and, worse, would be adjudicating a condition it cannot seed.
///
/// **`WriteFailure::Flush` therefore has NO coverage**, and that is carried as a
/// declared gap rather than implied by a hopeful name: fold `Flush` into `Truncated`
/// and delete the variant, and this test stays green. What it does pin is the
/// property the product does control -- a delivered prompt does not come back
/// labelled as an incomplete one -- which is the half that a collapsed error type
/// got wrong.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_delivered_prompt_is_never_reported_as_truncated() {
    // The read limit is ABOVE the prompt, so the child takes the whole thing and
    // then closes: the write completes and only the shutdown can fail. Below the
    // prompt it would seed the other branch -- one knob, two branches, by argument.
    let stub = StubCli::new()
        .read_limit(PROMPT_BYTES * 2)
        .stdout(captured_envelope_with_stop_reason("end_turn").as_str())
        .exit_code(0);

    let result = complete_against_stub(stub, &big_prompt(PROMPT_BYTES)).await;

    // The property asserted is the NEGATIVE one, and deliberately so: whether the
    // teardown fails at all is the operating system's call, so demanding that it
    // does would make this test depend on something the product does not control.
    // What the product controls is that a delivered prompt is never reported as a
    // truncated one.
    if let Err(ProviderError::Process { stderr, .. }) = &result {
        assert!(
            !stderr.starts_with("prompt write did not complete: "),
            "the prompt WAS delivered; a teardown failure must not claim otherwise: {stderr}"
        );
    }
    assert!(
        result.is_ok(),
        "a delivered prompt and a clean exit must complete: {result:?}"
    );
}

/// E-3b: a non-zero exit must NOT discard the envelope.
///
/// This is the half that unblocks the other: the discriminator arrives on stdout
/// precisely in the case where the crate stopped reading stdout.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_nonzero_exit_code_does_not_discard_the_envelope() {
    let err = complete_against_stub(
        StubCli::new()
            .exit_code(1)
            .stdout(CAPTURED_404)
            .stderr("noise"),
        USER_PROMPT,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, ProviderError::Http { status: 404, .. }));
}

/// E-3c: when the process and the envelope contradict each other, the process wins.
///
/// The only branch where the two sources disagree, so the one a future refactor can
/// invert without anything complaining.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn when_the_process_and_the_envelope_disagree_the_process_wins() {
    let envelope = envelope_with_is_error_false();
    let err = complete_against_stub(
        StubCli::new().exit_code(1).stdout(&envelope).stderr(""),
        USER_PROMPT,
    )
    .await
    .unwrap_err();
    match err {
        // `..` MANDATORY: this test lives outside the crate and `ProviderError` is
        // `#[non_exhaustive]`, so an exhaustive destructure does not compile (E0639).
        // The rule belongs to the SIDE that looks, not to the variant -- which is why
        // the unit test next door does not need it.
        ProviderError::Process {
            exit_code, stderr, ..
        } => {
            assert_eq!(exit_code, Some(1));
            // The stub sets stderr EMPTY on purpose: what must travel as the
            // diagnosis is the ENVELOPE's `result`, and it goes in LABELLED, never
            // raw -- a field named `stderr` holding something that is not stderr is
            // the defect class this release corrects.
            //
            // NOT `starts_with(ENVELOPE_DIAGNOSIS_PREFIX)`: that constant is
            // `pub(crate)` and this test cannot see it. The prefix is pinned by its
            // own unit test; here we assert what a CONSUMER can observe.
            let result = result_of(&envelope);
            assert!(!result.is_empty());
            assert!(stderr.contains(result.as_str()));
            assert_ne!(stderr, result, "it travels LABELLED, not raw");
        }
        other => panic!("the exit code must win, got {other:?}"),
    }
}

/// The path R-3 opens that no test walked: exit != 0 with EMPTY stdout.
///
/// The normal case when the binary did not start. "Parsing stdout fails" includes
/// that emptiness -- otherwise `complete()` would report a parse error over nothing
/// instead of the real reason, which is on stderr.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn an_empty_stdout_falls_back_to_stderr() {
    let err = complete_against_stub(
        StubCli::new()
            .exit_code(127)
            .stdout("")
            .stderr("claude: command not found"),
        USER_PROMPT,
    )
    .await
    .unwrap_err();

    match err {
        ProviderError::Process {
            exit_code, stderr, ..
        } => {
            assert_eq!(exit_code, Some(127));
            assert!(
                stderr.contains("command not found"),
                "stderr is the fallback"
            );
        }
        other => panic!("expected Process, got {other:?}"),
    }
}

/// E-3d: the IN-BAND path, end to end -- exit 0 with `is_error: true`.
///
/// The rate-limit shape, which is the case R-3 exists for. The other two integration
/// tests are both exit != 0, so without this one the branch travels only through a
/// unit test.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn the_in_band_error_path_reaches_the_consumer_as_http() {
    let err = complete_against_stub(
        StubCli::new()
            .exit_code(0)
            .stdout(&captured_failure_with_api_error_status(429)),
        USER_PROMPT,
    )
    .await
    .expect_err("an in-band error is still an error");
    assert!(matches!(err, ProviderError::Http { status: 429, .. }));
}

/// The third and fourth crossings of the exit-code matrix, which nothing exercised.
///
/// One test is exit != 0 WITH a status; another is exit != 0 with `is_error: false`.
/// Missing were both halves of `is_error: true` WITHOUT a status -- a CLI failure
/// that never reached the API. It must be `Process` on both exit paths, and exit 0
/// does not turn it into `Ok`: the envelope declared that it failed.
///
/// Both halves are asserted here because the first version of this closed ONE of the
/// two cells and called the matrix complete -- the sibling-site class this campaign
/// has paid for repeatedly.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_local_cli_failure_stays_process_when_the_child_also_died() {
    let err = complete_against_stub(
        StubCli::new()
            .exit_code(1)
            .stdout(&captured_failure_without_api_error_status()),
        USER_PROMPT,
    )
    .await
    .expect_err("the envelope declared a failure");
    // THE EXIT CODE, not just the variant -- the same reason its sibling in this file
    // spells out: a bare `matches!(Process { .. })` cannot fail if the code is lost,
    // and losing it is exactly what happens when the envelope classifies a failure
    // that the CHILD also reported. `None` on this path would say "the process did
    // not fail", which is what the published rustdoc of `exit_code` defines it as,
    // and the process did fail: it exited 1.
    match err {
        ProviderError::Process { exit_code, .. } => assert_eq!(
            exit_code,
            Some(1),
            "the child died with its own code; the envelope classifying the failure \
             does not erase it"
        ),
        other => panic!("expected Process carrying the child's exit code, got {other:?}"),
    }
}

/// Its twin on the OTHER exit path, and separate rather than a loop over both.
///
/// A loop aborts on the first failing input, so the second cell would go unasserted
/// exactly when the first regresses -- which is when it matters most. The same
/// reasoning splits the two parse-failure shapes in the unit tests.
///
/// Exit 0 does NOT turn this into `Ok`: the envelope declared that it failed.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_local_cli_failure_stays_process_on_a_clean_exit() {
    let err = complete_against_stub(
        StubCli::new()
            .exit_code(0)
            .stdout(&captured_failure_without_api_error_status()),
        USER_PROMPT,
    )
    .await
    .expect_err("the envelope declared a failure, and exit 0 does not undo that");
    assert!(
        matches!(err, ProviderError::Process { .. }),
        "a failure that never reached the API stays Process, got {err:?}"
    );
}

/// The HAPPY PATH, end to end, which no scenario covered.
///
/// It lives at the END of the chain on purpose: written earlier, the task that
/// rewrote `complete()` would have rewritten it too. Everything else asserts a
/// failure; this asserts that when nothing goes wrong the consumer gets a
/// `Completion` with the telemetry the envelope reported.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn a_successful_envelope_reaches_the_consumer_as_a_completion() {
    let completion = complete_against_stub(
        StubCli::new()
            .exit_code(0)
            .stdout(captured_envelope_with_stop_reason("end_turn").as_str()),
        USER_PROMPT,
    )
    .await
    .expect("exit 0 with a valid envelope completes");

    assert!(
        !completion.text.is_empty(),
        "the result travels as the text"
    );
    assert!(
        completion.telemetry.finish.is_some(),
        "the backend said why it stopped, and it survives the whole path"
    );
    assert!(
        completion.telemetry.completion_tokens.is_some(),
        "and how much it wrote"
    );
}

/// The third producer of `Process.stderr`, and the only one whose size a CHILD picks.
///
/// `wait_with_output` drains stderr to EOF with no bound of its own, so whatever the
/// child wrote arrives whole unless something caps it. Nothing asserted that cap, which
/// meant reverting it left the suite green -- the shape this project's own rule calls a
/// fix that protects nothing.
///
/// Reaching this arm needs BOTH halves: a non-zero exit, and stdout that does not parse
/// as an envelope. Empty stdout supplies the second.
#[tokio::test]
#[serial] // MANDATORY: `complete_against_stub` mutates CLAUDECODE.
async fn an_oversized_child_stderr_is_capped_before_it_reaches_the_consumer() {
    let noise = "E".repeat(ERROR_BODY_CAP * 4);
    let err = complete_against_stub(StubCli::new().exit_code(1).stderr(&noise), USER_PROMPT)
        .await
        .expect_err("a non-zero exit with unparseable stdout is a Process failure");

    let ProviderError::Process { stderr, .. } = err else {
        panic!("expected Process carrying the child's stderr, got {err:?}");
    };
    assert!(
        stderr.len() <= ERROR_BODY_CAP,
        "the child chose this size, so the crate has to bound it: {} > {}",
        stderr.len(),
        ERROR_BODY_CAP
    );
    assert!(
        stderr.ends_with(CAP_MARKER),
        "and it has to say it cut, not just cut: {}",
        // A BYTE index into text the child wrote, so it needs the char boundary: this
        // line only runs once the assertion has already failed, and a byte-index panic
        // there would replace the diagnosis with a different failure. Cheap insurance
        // against a class this crate paid for once in `fit_content`.
        &stderr[stderr.floor_char_boundary(stderr.len().saturating_sub(80))..]
    );
}

const SYSTEM: &str = "SECRET-SYSTEM-PROMPT-7f3a: you are Caspar.";

#[tokio::test]
#[serial]
async fn the_system_prompt_never_travels_on_argv_and_reaches_the_child_by_file() {
    let mut stub = StubCli::new()
        .records_invocation()
        .stdout(&captured_envelope_with_stop_reason("end_turn"));
    let out = complete_with_system_against_stub(&mut stub, SYSTEM, USER_PROMPT).await;
    assert!(out.is_ok(), "{out:?}");
    let seen = stub.observed().expect("the stub recorded its invocation");
    assert!(
        seen.args
            .iter()
            .all(|a| !a.contains("SECRET-SYSTEM-PROMPT")),
        "{:?}",
        seen.args
    );
    assert!(
        !seen.args.iter().any(|a| a == "--system-prompt"),
        "{:?}",
        seen.args
    );
    let file = seen.prompt_file.expect("--system-prompt-file was passed");
    assert!(!file.to_string_lossy().contains("SECRET"), "{file:?}");
    assert_eq!(seen.prompt_bytes.as_deref(), Some(SYSTEM.as_bytes()));
    assert!(!file.exists(), "success must leave no temp file: {file:?}");
}

#[tokio::test]
#[serial]
async fn a_failing_child_leaves_no_prompt_file() {
    let mut stub = StubCli::new()
        .records_invocation()
        .exit_code(1)
        .stderr("boom");
    let out = complete_with_system_against_stub(&mut stub, SYSTEM, USER_PROMPT).await;
    assert!(matches!(out, Err(ProviderError::Process { .. })), "{out:?}");
    let file = stub
        .observed()
        .and_then(|o| o.prompt_file)
        .expect("recorded");
    assert!(!file.exists(), "{file:?}");
}

#[tokio::test]
#[serial]
async fn a_timed_out_completion_leaves_no_prompt_file() {
    let mut stub = StubCli::new().records_invocation().sleeps_ms(10_000);
    let elapsed = tokio::time::timeout(
        std::time::Duration::from_millis(1_500),
        complete_with_system_against_stub(&mut stub, SYSTEM, USER_PROMPT),
    )
    .await;
    // `ClaudeCliProvider::complete` applies no timeout
    // of its own (its rustdoc says so: the orchestrator wraps the call), so
    // the outer 1.5 s bound is the only one; if a provider-side timeout ever appears and fires
    // first, this assertion fails here, naming the cause, instead of passing for the wrong one.
    assert!(
        elapsed.is_err(),
        "the outer 1.5 s bound must fire first (the provider has no timeout of its own): {elapsed:?}"
    );
    let file = stub
        .observed()
        .and_then(|o| o.prompt_file)
        .expect("recorded before sleeping");
    // The guard removes the file only after the killed child
    // has exited, from a task of its own, so the check waits a bounded time instead of reading
    // the file system once.
    assert!(
        wait_until_gone(&file, CLEANUP_DEADLINE).await,
        "the prompt file must be removed once the child has exited: {file:?}"
    );
}

#[tokio::test]
#[serial]
async fn a_cancelled_completion_leaves_no_prompt_file() {
    let mut stub = StubCli::new().records_invocation().sleeps_ms(10_000);
    let provider = provider_for(&mut stub);
    let task = tokio::spawn(async move {
        provider
            .complete(SYSTEM, USER_PROMPT, &CompletionConfig::default())
            .await
    });
    let file = wait_for_recorded_prompt_file(&stub, DEADLINE).await;
    task.abort();
    assert!(task.await.expect_err("aborted").is_cancelled());
    // bounded wait, as above.
    assert!(
        wait_until_gone(&file, CLEANUP_DEADLINE).await,
        "the prompt file must be removed once the child has exited: {file:?}"
    );
}

#[tokio::test]
#[serial]
async fn cancelling_while_the_child_holds_the_prompt_file_open_leaves_no_file() {
    let mut stub = StubCli::new()
        .records_invocation()
        .holds_prompt_file_open()
        .sleeps_ms(10_000);
    let provider = provider_for(&mut stub);
    let task = tokio::spawn(async move {
        provider
            .complete(SYSTEM, USER_PROMPT, &CompletionConfig::default())
            .await
    });
    let file = wait_for_recorded_prompt_file(&stub, DEADLINE).await;
    task.abort();
    let _ = task.await;
    // bounded wait, as above.
    assert!(
        wait_until_gone(&file, CLEANUP_DEADLINE).await,
        "the prompt file must be removed once the child has exited: {file:?}"
    );
}

/// The case the guard exists for: a child that opened the
/// prompt file WITHOUT `FILE_SHARE_DELETE` and is still alive when the call is dropped. A
/// `TempFile` dropped at that moment cannot delete the file on Windows (sharing violation, and
/// `kill_on_drop` does not wait for the child to die), so the guard must wait for the killed
/// child to exit before releasing it. Measured before the guard: the file was still there,
/// three runs out of three.
#[tokio::test]
#[serial]
async fn cancelling_while_the_child_holds_the_prompt_file_without_delete_sharing_leaves_no_file() {
    let mut stub = StubCli::new()
        .records_invocation()
        .holds_prompt_file_open_without_delete_sharing()
        .sleeps_ms(10_000);
    let provider = provider_for(&mut stub);
    let task = tokio::spawn(async move {
        provider
            .complete(SYSTEM, USER_PROMPT, &CompletionConfig::default())
            .await
    });
    let file = wait_for_recorded_prompt_file(&stub, DEADLINE).await;
    task.abort();
    let _ = task.await;
    assert!(
        wait_until_gone(&file, CLEANUP_DEADLINE).await,
        "the prompt file must be removed once the killed child has exited: {file:?}"
    );
}

/// The guard's fallback when it is dropped outside any
/// tokio runtime: nothing can wait for the child, so the guard kills it and removes the file
/// at once (best effort). The call is driven inside a runtime until the child has recorded its
/// prompt file, then dropped OUTSIDE `block_on`, where `Handle::try_current()` fails. A child
/// that does not hold the file lets that removal succeed, and that is what this pins; a child
/// that holds it without delete sharing makes it fail, and that case is left to the 24 h
/// orphan sweep (declared, not tested).
#[test]
#[serial]
fn dropping_a_call_outside_any_runtime_still_removes_a_prompt_file_the_child_does_not_hold() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime to drive the call");
    let mut stub = StubCli::new().records_invocation().sleeps_ms(10_000);
    let provider = provider_for(&mut stub);
    let mut call = Box::pin(async move {
        provider
            .complete(SYSTEM, USER_PROMPT, &CompletionConfig::default())
            .await
    });
    let started = std::time::Instant::now();
    let file = runtime.block_on(async {
        loop {
            let polled = tokio::time::timeout(POLL_INTERVAL, call.as_mut()).await;
            assert!(
                polled.is_err(),
                "the sleeping child cannot have answered: {polled:?}"
            );
            if let Some(path) = stub.observed().and_then(|o| o.prompt_file) {
                break path;
            }
            assert!(
                started.elapsed() < DEADLINE,
                "the child never recorded its prompt file"
            );
        }
    });
    drop(call); // outside `block_on`: no runtime is current, so the guard takes its fallback
    assert!(
        !file.exists(),
        "without a runtime the guard must still remove a file the child does not hold: {file:?}"
    );
}

#[tokio::test]
#[serial]
async fn a_system_prompt_larger_than_the_windows_command_line_reaches_the_child_whole() {
    let big = "x".repeat(64 * 1024); // 2x the 32 767-character CreateProcess budget
    let mut stub = StubCli::new()
        .records_invocation()
        .stdout(&captured_envelope_with_stop_reason("end_turn"));
    let out = complete_with_system_against_stub(&mut stub, &big, USER_PROMPT).await;
    assert!(out.is_ok(), "{out:?}");
    assert_eq!(
        stub.observed()
            .expect("recorded")
            .prompt_bytes
            .map(|b| b.len()),
        Some(big.len())
    );
}

#[tokio::test]
#[serial]
async fn the_prompt_file_carries_the_exact_bytes_including_non_ascii_and_crlf() {
    let system = "Línea uno\r\nZweite Zeile ✓ 漢字\n";
    let mut stub = StubCli::new()
        .records_invocation()
        .stdout(&captured_envelope_with_stop_reason("end_turn"));
    complete_with_system_against_stub(&mut stub, system, USER_PROMPT)
        .await
        .expect("completes");
    assert_eq!(
        stub.observed().expect("recorded").prompt_bytes.as_deref(),
        Some(system.as_bytes())
    );
}

/// An empty input: `complete` is public and nothing
/// upstream rejects an empty system prompt, so it must reach the child as a zero-byte file, never
/// be dropped from argv or replaced. Whether the real CLI reads an empty file the way it reads
/// `--system-prompt ""` is a property of the CLI. Measured against CLI 2.1.353, the two calls
/// used the same number of input tokens, below the default prompt's: an empty file replaces the
/// default prompt just as an empty argument does.
#[tokio::test]
#[serial]
async fn an_empty_system_prompt_reaches_the_child_as_an_empty_file() {
    let mut stub = StubCli::new()
        .records_invocation()
        .stdout(&captured_envelope_with_stop_reason("end_turn"));
    let out = complete_with_system_against_stub(&mut stub, "", USER_PROMPT).await;
    assert!(out.is_ok(), "{out:?}");
    let seen = stub.observed().expect("recorded");
    assert!(
        seen.args.iter().any(|a| a == "--system-prompt-file"),
        "{:?}",
        seen.args
    );
    let file = seen
        .prompt_file
        .expect("an empty prompt still travels by file");
    // `Some` and empty: the stub READ a zero-byte
    // file. A stub that could not read it records `None`, so this cannot pass by accident.
    assert_eq!(
        seen.prompt_bytes,
        Some(Vec::new()),
        "the stub must have read an empty file, not failed to read one"
    );
    assert!(!file.exists(), "success must leave no temp file: {file:?}");
}

/// The guard's `wait_with_output` must read BOTH pipes
/// while it waits. The child floods stdout, then stderr, each well past a pipe buffer; a reap
/// that awaits the exit first, or drains stdout to EOF before it starts on stderr, leaves the
/// child blocked on a full pipe and the call hanging. The outer bound turns that hang into a red
/// instead of a gate that never ends. Awaiting the exit before reading, or draining stdout to
/// EOF before starting on stderr, turns it red.
#[tokio::test]
#[serial]
async fn a_child_that_writes_megabytes_to_stdout_and_stderr_does_not_hang_the_call() {
    /// Four times the largest pipe buffer measured on these hosts (1 MiB), as in
    /// `a_verbose_child_does_not_hang_the_parent`.
    const PIPE_FLOOD_BYTES: usize = 4 * 1024 * 1024;
    // JSON accepts leading whitespace, so the padded envelope still parses as a success.
    let stdout = format!(
        "{}{}",
        " ".repeat(PIPE_FLOOD_BYTES),
        captured_envelope_with_stop_reason("end_turn")
    );
    let mut stub = StubCli::new()
        .stdout(&stdout)
        .stderr(&"E".repeat(PIPE_FLOOD_BYTES));
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        complete_with_system_against_stub(&mut stub, SYSTEM, USER_PROMPT),
    )
    .await;
    let out = outcome.expect("the call must finish: a reap that does not read both pipes hangs");
    assert!(out.is_ok(), "{out:?}");
}

#[tokio::test]
#[serial]
async fn a_cli_that_rejects_the_prompt_file_option_fails_as_a_process_error_and_leaves_no_file() {
    let mut stub = StubCli::new()
        .records_invocation()
        .exit_code(1)
        .stderr("error: unknown option '--system-prompt-file'");
    let out = complete_with_system_against_stub(&mut stub, SYSTEM, USER_PROMPT).await;
    match out {
        Err(ProviderError::Process { stderr, .. }) => {
            assert!(stderr.contains("--system-prompt-file"), "{stderr}")
        }
        other => panic!("expected a Process error: {other:?}"),
    }
    let file = stub
        .observed()
        .and_then(|o| o.prompt_file)
        .expect("recorded");
    assert!(!file.exists(), "{file:?}");
}

/// Sets one environment variable and restores it on
/// drop, so a panic inside `complete` (or in an assertion) cannot leave the remaining
/// `#[serial]` tests of this binary pointed at a directory that does not exist.
struct EnvVarRestore {
    var: &'static str,
    saved: Option<std::ffi::OsString>,
}

impl EnvVarRestore {
    /// Records the current value of `var`, then sets it to `value`.
    fn set(var: &'static str, value: &std::path::Path) -> Self {
        let saved = std::env::var_os(var);
        // SAFETY: no other thread touches the environment while it changes. Every test of
        // this binary that reads or writes it is `#[serial]`, and the blocking-pool thread
        // that later reads the temp dir starts after this call returns, so its read is
        // ordered after the write. `Drop` restores the value.
        unsafe { std::env::set_var(var, value) };
        Self { var, saved }
    }
}

impl Drop for EnvVarRestore {
    fn drop(&mut self) {
        // SAFETY: as in `set`; runs on the normal path and while unwinding.
        unsafe {
            match self.saved.take() {
                Some(v) => std::env::set_var(self.var, v),
                None => std::env::remove_var(self.var),
            }
        }
    }
}

/// The creation-failure branch of `complete` had no test: the
/// temp dir is pointed at a directory that does not exist, so `create_new` fails.
#[tokio::test]
#[serial]
async fn a_prompt_file_that_cannot_be_created_fails_as_a_process_error_without_spawning_the_child()
{
    let mut stub = StubCli::new().records_invocation(); // built BEFORE the temp dir moves
    let provider = provider_for(&mut stub);
    let missing = std::env::temp_dir().join("magi-core-no-such-dir-for-the-prompt-file");
    let _ = std::fs::remove_dir_all(&missing);
    let var = if cfg!(windows) { "TMP" } else { "TMPDIR" };
    let before = std::env::var_os(var);
    let out = {
        let _restore = EnvVarRestore::set(var, &missing);
        provider
            .complete(SYSTEM, USER_PROMPT, &CompletionConfig::default())
            .await
    };
    assert_eq!(
        std::env::var_os(var),
        before,
        "the guard must restore {var}"
    );
    match out {
        Err(ProviderError::Process {
            exit_code: None,
            stderr,
            ..
        }) => {
            assert!(
                stderr.contains("failed to write the system prompt file"),
                "{stderr}"
            )
        }
        other => panic!("expected a Process error before any spawn: {other:?}"),
    }
    assert!(
        stub.observed().is_none(),
        "the child must never have been spawned"
    );
}

/// Prefix of every prompt file the provider creates.
const PROMPT_FILE_PREFIX: &str = "magi-core-system-prompt";

/// How many times each drop order of the cancellation test below is repeated.
const DROP_ORDER_ROUNDS: usize = 3;

/// The prompt files left in `dir`.
fn prompt_files_in(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .expect("the redirected temp dir is readable")
        .map(|entry| entry.expect("a readable entry").path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(PROMPT_FILE_PREFIX))
        })
        .collect()
}

/// Polls `dir` every [`POLL_INTERVAL`] until it holds no prompt file; `false` if one is still
/// there when `deadline` runs out.
fn wait_until_no_prompt_file(dir: &std::path::Path, deadline: std::time::Duration) -> bool {
    let start = std::time::Instant::now();
    while !prompt_files_in(dir).is_empty() {
        if start.elapsed() >= deadline {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    true
}

/// Polls `call` exactly once on `runtime`, which queues the creation of its prompt file.
fn poll_once<F: std::future::Future>(
    runtime: &tokio::runtime::Runtime,
    mut call: std::pin::Pin<&mut F>,
) {
    runtime.block_on(std::future::poll_fn(|cx| {
        assert!(
            call.as_mut().poll(cx).is_pending(),
            "the creation cannot be done yet"
        );
        std::task::Poll::Ready(())
    }));
}

/// The window between creating the prompt file and handing it to the guard. The file is
/// created on the blocking pool and the call awaits that task, so a call dropped there leaves
/// the finished `TempFile` with nobody to claim it; tokio drops an unclaimed output, and that
/// drop is what removes the file. Both orders are driven on a runtime whose blocking pool has
/// ONE thread, so the pool runs its tasks in the order they were queued:
///
/// - dropped BEFORE the creation runs: a gate task occupies the only blocking thread, the call
///   is polled once (which queues the creation) and dropped, then the gate opens;
/// - dropped AFTER the creation finished but before the call resumed: the call is polled once,
///   a sentinel queued behind the creation proves it finished, the file is seen on disk, and
///   only then the call is dropped.
///
/// The temp dir is redirected to a fresh empty directory, so nothing else writes there. A
/// creation that leaks its `TempFile` (forgotten, or kept somewhere that outlives the call)
/// leaves the file behind and turns this red.
#[test]
#[serial]
fn a_call_dropped_while_its_prompt_file_is_being_created_leaves_no_file() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .expect("a runtime with one blocking thread");
    let mut stub = StubCli::new().records_invocation(); // built BEFORE the temp dir moves
    let provider = provider_for(&mut stub);
    let dir =
        std::env::temp_dir().join(format!("magi-core-dropped-creation-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a fresh temp dir");
    let var = if cfg!(windows) { "TMP" } else { "TMPDIR" };
    let restore = EnvVarRestore::set(var, &dir);
    let config = CompletionConfig::default();
    let drain_blocking_pool = || {
        runtime
            .block_on(async { tokio::task::spawn_blocking(|| ()).await })
            .expect("the sentinel runs");
    };

    for _ in 0..DROP_ORDER_ROUNDS {
        // Dropped before the creation runs.
        let (open_gate, gate) = std::sync::mpsc::channel::<()>();
        let gate_task = {
            let _context = runtime.enter();
            tokio::task::spawn_blocking(move || {
                let _ = gate.recv();
            })
        };
        let mut call = Box::pin(provider.complete(SYSTEM, USER_PROMPT, &config));
        poll_once(&runtime, call.as_mut());
        drop(call);
        open_gate.send(()).expect("the gate task is waiting");
        runtime.block_on(gate_task).expect("the gate task ends");
        drain_blocking_pool();
        assert!(
            wait_until_no_prompt_file(&dir, CLEANUP_DEADLINE),
            "a call dropped before its prompt file was created left {:?}",
            prompt_files_in(&dir)
        );

        // Dropped after the creation finished, before the call resumed.
        let mut call = Box::pin(provider.complete(SYSTEM, USER_PROMPT, &config));
        poll_once(&runtime, call.as_mut());
        drain_blocking_pool();
        assert_eq!(
            prompt_files_in(&dir).len(),
            1,
            "the finished creation must hold exactly one file until the call is dropped"
        );
        drop(call);
        assert!(
            wait_until_no_prompt_file(&dir, CLEANUP_DEADLINE),
            "a call dropped after its prompt file was created left {:?}",
            prompt_files_in(&dir)
        );
    }

    drop(restore);
    assert!(
        stub.observed().is_none(),
        "the child must never have been spawned"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
