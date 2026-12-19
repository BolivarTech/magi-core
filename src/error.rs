// Author: Julian Bolivar
// Version: 4.2.0
// Date: 2026-09-20

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::{Duration, Instant};

use serde::Serialize;
use thiserror::Error;

use crate::reporting::{CompletionRecord, ExtractionFailure};
use crate::rotation::AgentRotation;
use crate::schema::AgentName;

/// The reason `RetryProvider` deliberately stopped retrying.
///
/// Exists so that giving up is **not a silent decision**: the consumer can
/// distinguish, by `match`, an abandonment of our own from a server error.
///
/// # Stability
///
/// `#[non_exhaustive]` on the enum **and on its struct-like variants**, in
/// symmetry with [`ProviderError`] (A1/A2): the enum-level attribute only
/// enables adding new variants; the per-variant attribute enables adding new
/// **fields** (e.g. a field on `RetryAfterTooLong`) without breaking. Consumers
/// use `_ => ...` when matching and `..` when destructuring.
///
/// # `Display` and `Debug` never print the raw `Retry-After` text
///
/// Both are written by hand. The value of an unintelligible `Retry-After` was chosen by the
/// server, so it is shown by its length in bytes and kept whole only in
/// [`AbandonReason::RetryAfterUnintelligible::raw`](AbandonReason::RetryAfterUnintelligible).
/// The two numeric reasons print exactly what the derived `Debug` printed.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AbandonReason {
    /// The server asked to wait longer than we accept (`retry_after_cap`).
    #[non_exhaustive]
    RetryAfterTooLong {
        /// What the server requested.
        requested: Duration,
        /// Our limit.
        cap: Duration,
    },
    /// A `Retry-After` was present but could not be interpreted (date form,
    /// discordant segments, garbage). We do not guess: we give up.
    #[non_exhaustive]
    RetryAfterUnintelligible {
        /// The raw value received, for diagnostics. When an intermediary merged
        /// repeated headers, this may be a comma-joined string.
        ///
        /// It is text the server chose, and it travels only through this field: the
        /// `Display` and `Debug` of both this reason and [`ProviderError::RetryAbandoned`]
        /// show its length in bytes, never its content, and the abandonment warning logs the
        /// same length. Read it from here when you need it.
        raw: String,
    },
    /// `operation_budget` was exhausted before `max_retries` was consumed.
    #[non_exhaustive]
    OperationBudgetExhausted {
        /// Time elapsed since the first attempt.
        elapsed: Duration,
        /// The configured budget.
        budget: Duration,
    },
}

impl fmt::Display for AbandonReason {
    /// Renders the reason for [`ProviderError::RetryAbandoned`]'s message.
    ///
    /// The two numeric reasons render as their `Debug` form, which is what the message carried
    /// before it was written by hand. An unintelligible `Retry-After` renders as its length in
    /// bytes: its text was chosen by the server and stays in its field.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RetryAfterTooLong { .. } | Self::OperationBudgetExhausted { .. } => {
                fmt::Debug::fmt(self, f)
            }
            Self::RetryAfterUnintelligible { raw } => {
                write!(f, "unintelligible Retry-After ({} bytes)", raw.len())
            }
        }
    }
}

impl fmt::Debug for AbandonReason {
    /// Same shape as a derived `Debug`, except that the raw `Retry-After` text of
    /// [`AbandonReason::RetryAfterUnintelligible`] is shown as `raw_len: N` (its length in
    /// bytes). The text was chosen by the server; it stays in the `raw` field for whoever
    /// reads it.
    ///
    /// The match is exhaustive on purpose: a new reason does not compile until someone decides
    /// what its `Debug` may show.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RetryAfterTooLong { requested, cap } => f
                .debug_struct("RetryAfterTooLong")
                .field("requested", requested)
                .field("cap", cap)
                .finish(),
            Self::RetryAfterUnintelligible { raw } => f
                .debug_struct("RetryAfterUnintelligible")
                .field("raw_len", &raw.len())
                .finish(),
            Self::OperationBudgetExhausted { elapsed, budget } => f
                .debug_struct("OperationBudgetExhausted")
                .field("elapsed", elapsed)
                .field("budget", budget)
                .finish(),
        }
    }
}

/// The phrase that marks the branch where the cap IS the fix.
///
/// A constant rather than a literal repeated in three files, because the wording is
/// declared non-contractual in the migration guide and was nonetheless pinned by raw
/// substrings in the tests of two providers -- so rewording it for clarity broke tests
/// that were meant to assert the BRANCH, not the sentence. The message is composed from
/// these and the tests assert these, which is what makes the pin structural.
pub(crate) const REMEDY_PRESCRIBES: &str = "configurable via";

/// The phrase that marks the branch where the backend named a reason and it is not the budget.
pub(crate) const REMEDY_RULED_OUT: &str = "does not address";

/// The phrase that marks the branch where neither direction is supportable.
pub(crate) const REMEDY_UNKNOWN: &str = "cannot be told";

/// The half of the empty-completion message that depends on what stopped the model.
///
/// The cap is stated either way, because "what budget was in force" is an
/// observation. What is conditional is the PRESCRIPTION: telling an operator to
/// raise `max_tokens` when the backend said it refused sends them to change a
/// number that had nothing to do with it -- the same shape of misdiagnosis as the
/// `http error 0` this release removed, one layer in.
///
/// The third branch is the one that took two rounds to get right. Saying "not the
/// budget" for a reason this crate does not interpret asserts a negative it cannot
/// support. So the unknown case says what is true -- that it cannot be told -- and
/// the vendor vocabularies were widened until only genuinely novel values land
/// there.
///
/// **The prescribing branch is hedged, and it has to be.** `Length` covers two
/// conditions with OPPOSITE remedies -- an undersized output budget and a prompt
/// that filled the context window -- because that is how both wires report them.
/// Prescribing the cap unconditionally would have been the same defect as the one
/// above, one branch over: correct for half the inputs and harmful for the rest.
///
/// # Parameters
///
/// * `bearing` -- from `CompletionTelemetry::budget_bearing`.
///
/// # Returns
///
/// The sentence tail, already carrying its leading punctuation.
fn empty_completion_remedy(
    bearing: crate::provider::BudgetBearing,
    prompt_tokens: Option<u32>,
) -> String {
    use crate::provider::BudgetBearing as B;
    match bearing {
        B::MayExplain => {
            // The measurement is PRINTED, not merely named. Telling a reader to compare
            // `prompt_tokens` against the context window while withholding the number is
            // advice they cannot act on from the message they are holding.
            let measured = match prompt_tokens {
                Some(n) => format!("The prompt measured {n} tokens: if that is"),
                None => "The prompt was not measured; if it is".to_string(),
            };
            format!(
                ", {REMEDY_PRESCRIBES} `CompletionConfig::max_tokens`. {measured} already near the model's context window, it is the input that has to shrink and raising the cap will not help -- both causes arrive under the same termination and this crate does not guess between them."
            )
        }
        B::RuledOut => format!(
            ", but the termination the backend reported is not the budget running out, so raising `CompletionConfig::max_tokens` {REMEDY_RULED_OUT} this."
        ),
        B::Unknown => format!(
            ", and the termination the backend reported is not one this crate interprets, so whether the budget was reached {REMEDY_UNKNOWN} from it."
        ),
    }
}

/// Renders the trailing clause of the [`ProviderError::EmptyCompletion`] message that names
/// what the reasoning channel measured -- the number
/// [`CompletionTelemetry::reasoning`](crate::provider::CompletionTelemetry) already carries,
/// printed rather than left in the record alone. This closes the gap the field's own
/// documentation names: the registry had the measurement since `4.0.0`, and the `Display` is
/// what did not print it.
///
/// # Four forms, one per [`ReasoningState`](crate::provider::ReasoningState) variant
///
/// * `Measured` -- the channel was read, in characters. A **measured zero** is printed as
///   zero, never omitted: it is the evidence the model did not reason, which is the branch
///   that points at the daemon rather than at the budget.
/// * `Unsupported` with a count -- the control was not honoured, and the channel measured
///   that many characters anyway.
/// * `Unsupported` without a count -- the control was not honoured, and the channel could
///   not be read either.
/// * `NotMeasured` -- nobody measured the channel at all.
///
/// # What it never prints
///
/// Only the number and the state. The reasoning text itself, when the caller opted into
/// carrying it, stays under `reasoning_trace` -- a `Display` carrying model prose is the leak
/// channel `3.1.0` closed for URLs, reopened here for text. The match below never reads the
/// `text` field of either variant, by construction, and takes no `_` arm: a state added later
/// has to be given its own clause here to compile.
///
/// # Parameters
///
/// * `state` -- the reasoning measurement to describe.
///
/// # Returns
///
/// The clause on its own, with no leading punctuation or space: the caller supplies both, the
/// same convention [`empty_completion_remedy`] follows.
fn reasoning_clause(state: &crate::provider::ReasoningState) -> String {
    use crate::provider::ReasoningState as R;
    match state {
        R::Measured { chars, .. } => {
            format!("The reasoning channel measured {chars} characters.")
        }
        R::Unsupported {
            backend,
            chars: Some(n),
            ..
        } => format!(
            "The backend `{backend}` did not honour the reasoning control; the channel measured {n} characters."
        ),
        R::Unsupported {
            backend,
            chars: None,
            ..
        } => format!(
            "The backend `{backend}` did not honour the reasoning control; the channel was not readable."
        ),
        R::NotMeasured => "The reasoning channel was not measured.".to_string(),
    }
}

/// Errors originating from LLM provider implementations.
///
/// Each variant represents a distinct failure mode that providers
/// can encounter when communicating with LLM backends.
///
/// # Stability
///
/// `#[non_exhaustive]` on the enum **and on every variant**, the unit variant
/// `NestedSession` included: consumers must include a `_ => ...` arm when matching, and use
/// `..` when destructuring a variant. This allows adding variants and fields in future
/// minor releases without breaking.
///
/// # The text a server chose stays out of `Display` and `Debug`
///
/// The `Display` of [`ProviderError::Http`] is the status alone, the `Display` of
/// [`ProviderError::RetryAbandoned`] shows an unintelligible `Retry-After` by its length, and the
/// `Display` of [`ProviderError::Auth`] with a status is `auth error {status}`. `Debug` is written
/// by hand for the same reason: it prints `body_len`, `retry_after_raw_len`, `raw_len` and, for an
/// `Auth` with a status, `message_len` in place of the texts, which stay in their typed fields.
/// Every other field prints as a derived `Debug` would.
///
/// # Construction from another crate
///
/// Every variant is `#[non_exhaustive]`, so another crate cannot write its literal (and cannot
/// name `NestedSession` as a value); [`ProviderError::external`] is the only constructor it can
/// reach. Each block below pins that for one struct-like variant: it must fail with `E0639`, and
/// it compiles the day the attribute is lost.
/// A field whose own type is `#[non_exhaustive]` comes in as a parameter, so that the literal
/// fails only because of the variant it names.
///
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::Http {
///     status: 500, body: String::new(), retry_after_raw: Vec::new(), received_at: None,
/// };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::Network { message: String::new() };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::Timeout { message: String::new() };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::Auth { message: String::new(), status: None };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::Process { exit_code: None, stderr: String::new() };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::ResponseTooLarge { limit: 1 };
/// ```
/// ```compile_fail,E0639
/// fn build(reason: magi_core::error::AbandonReason) -> magi_core::error::ProviderError {
///     magi_core::error::ProviderError::RetryAbandoned { reason, attempts: 1 }
/// }
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::External {
///     message: String::new(), kind: magi_core::error::ExternalErrorKind::Network,
/// };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::ResponseContract {
///     reason: magi_core::error::ResponseContractCause::Unreadable, detail: String::new(),
/// };
/// ```
/// ```compile_fail,E0639
/// fn build(telemetry: magi_core::provider::CompletionTelemetry) -> magi_core::error::ProviderError {
///     magi_core::error::ProviderError::EmptyCompletion { telemetry, cap: 1 }
/// }
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::NoGeneration { done_reason: None };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::ContextLengthExceeded { status: 400, body: String::new() };
/// ```
/// ```compile_fail,E0639
/// let _ = magi_core::error::ProviderError::InvalidConfig { message: String::new() };
/// ```
#[derive(Clone, Error)]
#[non_exhaustive]
pub enum ProviderError {
    /// HTTP response with a non-success status code.
    ///
    /// Its `Display` is `http error {status}`: the body is not part of it.
    #[error("http error {status}")]
    #[non_exhaustive]
    Http {
        /// HTTP status code.
        status: u16,
        /// The response body, as the server sent it.
        ///
        /// # Text the server chose, and only this field carries it
        ///
        /// It is capped at 8 KiB (the crate-private `MAX_ERROR_BODY_PREFIX_BYTES`) and marked
        /// when cut, but it is **not** redacted: a server that echoes your credential back puts
        /// it here. That is why it is kept out of this variant's `Display` and `Debug`, and so
        /// out of `failed_agents`, the serialized report and the rotation telemetry, which are
        /// all built from the `Display`.
        ///
        /// # Where it goes when a seat fails
        ///
        /// The orchestrator turns a seat's error into its text on the spot and does not keep the
        /// `ProviderError`. So when a seat fails inside a run that still reaches its quorum, the
        /// body is not stored anywhere the caller can reach, and no error returned by
        /// `analyze()` carries the `ProviderError` either. To keep it, wrap the provider in an
        /// `LlmProvider` of your own that reads `ProviderError::Http { body, .. }` from the error
        /// `complete` returns, stores it where you decide, and then returns the error.
        body: String,
        /// **Raw** values of the `Retry-After` header, in order of arrival.
        /// Empty means the server did not send it. It is a `Vec` because HTTP
        /// allows the header to be **repeated** and the HTTP spec requires
        /// keeping the **first valid** one, skipping malformed ones — a single
        /// `String` could not represent that. Interpreting them is
        /// `RetryProvider`'s job, since only it knows the configured cap.
        retry_after_raw: Vec<String>,
        /// Instant at which the response **headers** were received. This is the
        /// epoch against which a honored `retry_after` is discounted.
        received_at: Option<Instant>,
    },

    /// Network-level failure (DNS, connection refused, etc.).
    #[error("network error: {message}")]
    #[non_exhaustive]
    Network {
        /// Description of the network failure.
        message: String,
    },

    /// Provider did not respond within the allowed time.
    #[error("timeout: {message}")]
    #[non_exhaustive]
    Timeout {
        /// Description of the timeout condition.
        message: String,
    },

    /// Authentication or authorization failure.
    ///
    /// With a status, `Display` is `auth error {status}`: the body the server sent stays in
    /// `message` and out of the text. Without one, `message` is text this crate wrote and
    /// `Display` is `auth error: {message}`. `Debug` follows the same split: `message_len` with a
    /// status, `message` without.
    #[error("{}", auth_display(.message, .status))]
    #[non_exhaustive]
    Auth {
        /// Description of the authentication failure.
        ///
        /// When `status` is `Some`, this is the body the server sent, which may echo a
        /// credential, so it is kept out of `Display` and `Debug`.
        message: String,
        /// The HTTP status the failure came from.
        ///
        /// `Some(n)` when the failure is an HTTP response with that status (the providers of
        /// this crate report `401` and `403` this way); `None` when there was no response, as
        /// for an unknown model alias. The two cases are told apart because `message` is read
        /// differently: with a status it is text the server chose and is kept out of `Display`
        /// and `Debug`, without one it is text this crate wrote and is shown. So every `Auth`
        /// built from an HTTP response carries `Some(status)`; no constructor is reachable from
        /// another crate, since the variant is `#[non_exhaustive]`.
        status: Option<u16>,
    },

    /// CLI subprocess provider failed.
    #[error("process error (exit_code={exit_code:?}): {stderr}")]
    #[non_exhaustive]
    Process {
        /// Exit code of the child process, if available.
        ///
        /// `None` is what a failure of the crate's own side carries -- a prompt that
        /// could not be written, a child that could not be reaped, an envelope whose
        /// status is unusable.
        ///
        /// # It does NOT mean the process succeeded, and one case proves it
        ///
        /// On Unix a child killed by a SIGNAL has no exit code at all
        /// (`ExitStatus::code()` returns `None`), so a signalled child arrives here
        /// as `None` while having failed for its own reason. This line used to say
        /// `None` "says the PROCESS did not fail", which was a checkable claim about
        /// the code below it and false in exactly that case.
        ///
        /// Distinguishing the two would need a platform-specific `ExitStatusExt` and
        /// a field to carry the signal, which no consumer has asked for; the
        /// diagnosis in `stderr` still names what happened. So the ambiguity is
        /// STATED rather than resolved: read `None` as "no exit code was available",
        /// never as "the process was fine".
        exit_code: Option<i32>,
        /// The child's standard error, OR a diagnosis the provider substituted for it.
        ///
        /// # What it can hold
        ///
        /// The CLI provider carries three LABELLED diagnoses here, each naming the
        /// thing that actually failed rather than borrowing another's name: the
        /// envelope's own `result` whenever the envelope is what reported the failure,
        /// a prompt write that did not complete, and a child that could not be reaped.
        ///
        /// It also carries unlabelled text, and that is NOT only the child's stderr:
        /// a failure to spawn the process, or to parse its output, is described in
        /// prose written by this crate. So a reader cannot conclude from the absence
        /// of a label that what follows came from the child — the labels tell you
        /// which of the three substitutions happened, not that everything else is
        /// verbatim.
        ///
        /// # It is bounded, and in the CLI provider that is by construction
        ///
        /// Every producer in that provider routes through the same byte budget, the
        /// labelled ones and the unlabelled ones alike. That matters because two of
        /// them carry text this crate did not author: a parse failure embeds the
        /// child's own output in the message it reports, and a child's stderr is
        /// whatever the child chose to write. Whatever lands here travels on to
        /// `failed_agents` and into the serialized report, so an unbounded producer
        /// would be an unbounded report.
        ///
        /// The mock provider behind `test-utils` builds this variant too, from fixed
        /// literals and an agent name. Bounded, but by what it happens to interpolate
        /// rather than by a cap — said here instead of left to the word "every",
        /// which would be the kind of quantifier that is true until somebody edits
        /// one of the three sites it silently covers.
        ///
        /// A truncated value says so; it never arrives quietly shortened.
        stderr: String,
    },

    /// Detected nested session (e.g., `CLAUDECODE` env var present).
    ///
    /// The variant is `#[non_exhaustive]`: it reports a condition only the CLI provider detects,
    /// so it cannot be built outside this crate, and a path pattern needs the braces
    /// (`NestedSession { .. }`).
    #[error("nested session detected: cannot launch CLI provider from within an existing session")]
    #[non_exhaustive]
    NestedSession,

    /// Response body exceeded the size this crate is willing to buffer.
    ///
    /// **Not a transport failure**: the server answered fine, it answered *too much*. Condemnation
    /// is mage-local and it never counts toward the endpoint-down latch — a content failure does
    /// not license run-wide consequences.
    ///
    /// # Remediation depends on the cause
    ///
    /// - The **endpoint** returns oversized junk regardless of input → lower `max_tokens`, or drop
    ///   that endpoint from the pool.
    /// - The **input** legitimately demands a long answer → **raise** `max_tokens` (which raises
    ///   this cap, since it is derived) or split the input. Lowering it here makes things worse.
    #[error("response body exceeded {limit} bytes")]
    #[non_exhaustive]
    ResponseTooLarge {
        /// The cap that was exceeded, so a reader never has to parse the message.
        limit: usize,
    },

    /// `RetryProvider` stopped retrying by its own decision.
    ///
    /// The message renders `reason` with its `Display`, which shows an unintelligible
    /// `Retry-After` by its length in bytes; the raw text stays in
    /// [`AbandonReason::RetryAfterUnintelligible`].
    #[error("retry abandoned after {attempts} attempt(s): {reason}")]
    #[non_exhaustive]
    RetryAbandoned {
        /// Why it was abandoned.
        reason: AbandonReason,
        /// Attempts made before abandoning.
        attempts: u32,
    },

    /// Failure reported by an [`LlmProvider`] implemented OUTSIDE this crate.
    ///
    /// [`LlmProvider`]: crate::provider::LlmProvider
    ///
    /// Build it with [`ProviderError::external`] — the only constructor reachable from another
    /// crate, and deliberately the only one.
    ///
    /// # The message is third-party text, and this crate cannot redact it
    ///
    /// It travels into the report like any other error message, but this crate does not author it
    /// and **cannot** clean it: recognising a secret inside arbitrary prose is not something a
    /// library can do. **This text reaches the report; do not put credentials in it.** It is part
    /// of this variant's `Display`, so it lands in `failed_agents` and in the serialized report.
    /// The cap below limits the blast radius; it does not prevent a leak.
    ///
    /// # It names a shape; the core decides the consequences
    ///
    /// An external crate says *what kind* of failure happened. Whether that is retried, and
    /// whether it condemns a lineage, stays here — see [`ExternalErrorKind`].
    #[error("external provider error ({kind:?}): {message}")]
    #[non_exhaustive]
    External {
        /// Third-party diagnostic text, capped and marked when cut.
        message: String,
        /// The SHAPE of the failure.
        kind: ExternalErrorKind,
    },

    /// The endpoint answered, but what it sent does not satisfy the response contract.
    ///
    /// **Mage-local, and the reason is that a lineage is not an endpoint**: in the usual
    /// deployment all three mages reach the SAME backend with DIFFERENT lineages, so condemning
    /// one lineage run-wide would not shield the others from a misbehaving endpoint — it would
    /// pay the cost of the condemnation without buying its protection. Where the scope of a
    /// fault is in doubt, this crate condemns mage-local, because the error is asymmetric:
    /// condemning run-wide when it should have been local takes a HEALTHY candidate away from
    /// the other two seats, while the reverse only costs each seat one attempt discovering the
    /// same thing.
    ///
    /// # Where `Http { status: 0 }` went
    ///
    /// Until `4.0.0` an unreadable body became an `Http` error carrying a synthetic status of
    /// zero — a contract failure wearing an HTTP error's clothes, which is how it inherited
    /// run-wide semantics it was never entitled to. There is no synthetic status any more, and
    /// `Http.status` now only ever holds a real one.
    #[error("response contract violated: {reason}{}", crate::error::suffix(.detail))]
    #[non_exhaustive]
    ResponseContract {
        /// Which part of the contract was not met.
        reason: ResponseContractCause,
        /// Which operation and endpoint it happened on, redacted, when the caller knew.
        ///
        /// Empty when there is nothing to add: a body that parsed and carried no message
        /// describes itself, and the seat is already named where the failure is reported.
        ///
        /// It exists because the variant that replaced the synthetic HTTP status inherited none
        /// of its `body`, and one of the cases routed here is a redirect-policy failure — where
        /// the whole diagnostic value is WHICH endpoint refused. `3.1.0` spent a milestone
        /// establishing that a redacted URL must still say which endpoint failed; dropping it
        /// here would have taken that back for one path without anyone deciding to.
        ///
        /// Composed by the crate's single transport-error mapper, which is the only place that
        /// renders an endpoint at all — so whatever appears here is redacted by construction.
        ///
        /// **Bounded**, at 256 characters. It reaches the serialized report, which
        /// this crate has already identified as its most-shared and least-inspected channel, and
        /// every other outside-authored text that gets there is capped.
        ///
        /// Where the bound actually comes from, stated precisely because the obvious phrasing
        /// is wrong: `#[non_exhaustive]` stops only ANOTHER crate from writing the literal.
        /// Inside this one it does not, and most sites do write it — with an **empty** detail,
        /// because their cause is already typed and free text would restate it untyped. An
        /// empty string needs no bound. Every site that passes real text goes through the
        /// crate-private `response_contract` constructor, which is what caps it. (Named, not
        /// linked: it is `pub(crate)`, and public docs cannot link to a private item.)
        detail: String,
    },

    /// The model produced no usable content.
    ///
    /// Commonly the model spent its entire output budget in a reasoning channel and emitted
    /// nothing: HTTP 200, `finish_reason` of `length`, empty content.
    ///
    /// **Mage-local**: the endpoint answered perfectly — it answered *nothing*. That says
    /// nothing about what a DIFFERENT mage would get from the same lineage.
    ///
    /// # Not retried
    ///
    /// Retrying with the same budget reproduces the failure by construction, and that is
    /// measured, not assumed.
    #[error(
        "empty completion: the model returned no content (termination: {:?}). \
         The output budget in force was {cap} tokens{} {}",
        .telemetry.finish,
        empty_completion_remedy(.telemetry.budget_bearing(), .telemetry.prompt_tokens),
        reasoning_clause(&.telemetry.reasoning)
    )]
    #[non_exhaustive]
    EmptyCompletion {
        /// What the provider measured about the completion that came back empty.
        ///
        /// It carries the termination reason, the token counts and -- the reason this is a
        /// whole telemetry rather than a lone one -- the **reasoning measurement**. That is the
        /// exact failure this release exists to diagnose: the model spent its entire output
        /// budget reasoning and emitted nothing, and the `Display` of this variant now prints
        /// that measurement in its own closing sentence (see `reasoning_clause`), so an
        /// operator reading `failed_agents` or `rotations[..].detail` sees where the budget
        /// went instead of a bare "empty, budget 16384" -- the registry had carried the number
        /// since `4.0.0`; what closed here is that the message finally says it too.
        ///
        /// # Reading the measurement (2026-09-20)
        ///
        /// When the channel is `Measured` and the completion was cut for running out of
        /// budget, the count is what the model spent on REASONING ALONE, not on the completion
        /// as a whole. Measured against a real system prompt and a production-sized bundle,
        /// across three models that each spent their whole cap reasoning, the ratio landed
        /// between 3.8 and 4.6 characters per token of that cap -- so a `length` cut whose
        /// entire budget went to reasoning reads as roughly `4-5 * cap` characters on this
        /// field, not a lower number that would suggest the model stopped reasoning early and
        /// simply failed to answer.
        ///
        /// It is the same type the success path returns, so
        /// [`CompletionRecord::from_telemetry`](crate::reporting::CompletionRecord::from_telemetry)
        /// fills a record identically either way: one shape, not two that can drift.
        telemetry: crate::provider::CompletionTelemetry,
        /// The output budget in force for the completion that came back empty.
        ///
        /// It exists so the MESSAGE can name the number the operator has to change. It is not
        /// the source of [`crate::reporting::CompletionRecord::cap`], which is set by the caller
        /// for the same reason stated there — a provider does not know what it was given, so a
        /// record that read the budget off a response would be reporting the provider's opinion
        /// of it. The two are the same number by construction, and the caller owns it.
        cap: u32,
    },

    /// The backend accepted the request and generated nothing at all.
    ///
    /// **This is a defect in `magi-core`, not a failure of the model**, and it does not rotate:
    /// rotating would reproduce our own bad request against every seat in turn. The orchestrator
    /// raises it to [`MagiError`] and aborts the run.
    ///
    /// # The message separates what was OBSERVED from what is INFERRED
    ///
    /// The observation is that the token counters are **absent** — absent, not zero — which is
    /// the discriminant. The inference is the cause, and it rests on a single captured case, so
    /// it is stated as a hypothesis. A second cause producing the same footprint would not make
    /// the observation wrong; it would make the hypothesis wrong, and whoever finds it needs to
    /// see which was which.
    ///
    /// # Known false positive
    ///
    /// `done_reason: "load"` literally means the model was loading, so a transient cold start is
    /// the most plausible way to see this footprint without anyone having written a bad request.
    /// A cold start was captured and does **not** match — it answers `stop`, with content and
    /// with counters present — but that is one observation, not a proof of exclusivity.
    #[error(
        "no generation - token counters absent (termination: {done_reason:?}); the known cause \
         of this is a request without `messages`, which points at a defect in magi-core"
    )]
    #[non_exhaustive]
    NoGeneration {
        /// The termination reason observed, when the backend reported one.
        done_reason: Option<crate::provider::FinishReason>,
    },

    /// The provider could not be built from the configuration it was given.
    ///
    /// Raised by the fallible constructors when the configuration cannot be used:
    /// `OllamaProvider::new`/`with_timeout` and `OpenAiCompatibleProvider::with_dialect` when the
    /// base URL does not parse, names a scheme other than `http`/`https`, or the HTTP client cannot
    /// be built with the requested settings; `ClaudeProvider::new`/`with_timeout` only when the
    /// HTTP client cannot be built, since their base URL is fixed. **No request was sent**, so this says nothing about any
    /// endpoint, lineage or model.
    ///
    /// Not retried: the same configuration fails the same way. Mage-local if it ever reaches the
    /// orchestrator, and it never feeds the endpoint-down latch or an endpoint condemnation.
    ///
    /// `message` is written by this crate and never contains the raw base URL (see the URL
    /// authority's parser), so it carries no credential.
    #[error("invalid provider configuration: {message}")]
    #[non_exhaustive]
    InvalidConfig {
        /// What was wrong with the configuration, without echoing the input.
        message: String,
    },

    /// The server said, in a field meant for machines, that the prompt does not fit the model's
    /// context window.
    ///
    /// Only `OpenAiCompatibleProvider` (feature `openai-compat`)
    /// produces it, for a `400` whose body carries the OpenAI `error.code`
    /// `"context_length_exceeded"`. Other backends do not say it in a field a machine can read,
    /// so their rejection keeps the [`ProviderError::Http`] route:
    ///
    /// - OpenRouter sends a numeric `code` (`400`) and the cause only in its message.
    /// - Anthropic sends `invalid_request_error` with the cause in prose.
    /// - Ollama's native API and its cloud models give the cause only in prose; its `/v1`
    ///   endpoint sends `code: null`.
    /// - A local Ollama server does not reject at all: it truncates the input to its effective
    ///   context without an error.
    /// - vLLM has not been measured.
    ///
    /// Not retryable (the same request fails the same way), not a connection failure, and not
    /// mage-local: the orchestrator takes that model, on that endpoint, out of the run for every
    /// seat, and keeps its lineage. Its `Display` shows only the status; `body` holds the
    /// server's text, which this crate did not write, and its `Debug` shows only the body's
    /// length in bytes.
    #[error("context length exceeded (http {status})")]
    #[non_exhaustive]
    ContextLengthExceeded {
        /// HTTP status code of the rejection.
        status: u16,
        /// The response body, as the server sent it.
        body: String,
    },
}

/// The `Display` text of [`ProviderError::Auth`]: the status alone when the failure came from an
/// HTTP response, and the crate's own message when it did not.
fn auth_display(message: &str, status: &Option<u16>) -> String {
    match status {
        Some(status) => format!("auth error {status}"),
        None => format!("auth error: {message}"),
    }
}

/// Renders an optional diagnostic tail, so an empty one adds no punctuation.
///
/// A free function rather than an `Option<String>` field: the empty case is common and an
/// `Option` would make every construction site write `None` for it, which reads as a decision
/// where there was none.
pub(crate) fn suffix(detail: &str) -> String {
    if detail.is_empty() {
        String::new()
    } else {
        format!(" ({detail})")
    }
}

impl fmt::Debug for ProviderError {
    /// Same shape as a derived `Debug` (variant name, then each field in order, in both `{:?}`
    /// and `{:#?}`), except for the text a server chose, which is shown by its length in bytes:
    ///
    /// - [`ProviderError::Http`]: `body_len` in place of `body`, and `retry_after_raw_len` (the
    ///   sum of the lengths of every raw `Retry-After` value, `0` without the header) in place of
    ///   `retry_after_raw`;
    /// - [`ProviderError::Auth`] with a status: `message_len` in place of `message`; without
    ///   one, `message` is text this crate wrote and prints as is;
    /// - [`ProviderError::RetryAbandoned`]: its `reason` prints through
    ///   [`AbandonReason`]'s `Debug`, which shows `raw_len`.
    ///
    /// The texts stay in their typed fields for whoever reads them. The match is exhaustive on
    /// purpose: a new variant does not compile until someone decides what its `Debug` may show.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.debug_fields(f)
    }
}

impl ProviderError {
    /// The body of [`ProviderError`]'s `Debug`: one exhaustive match, described on that impl.
    ///
    /// A private method so the trait method stays a one-line delegation and the long match reads
    /// on its own. It constructs nothing; it only destructures, and a pattern is never a
    /// construction for the lint that guards which variants another crate can obtain
    /// (`magi_closed_variant_door`).
    fn debug_fields(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http {
                status,
                body,
                retry_after_raw,
                received_at,
            } => f
                .debug_struct("Http")
                .field("status", status)
                .field("body_len", &body.len())
                .field(
                    "retry_after_raw_len",
                    &retry_after_raw.iter().map(String::len).sum::<usize>(),
                )
                .field("received_at", received_at)
                .finish(),
            Self::Network { message } => {
                f.debug_struct("Network").field("message", message).finish()
            }
            Self::Timeout { message } => {
                f.debug_struct("Timeout").field("message", message).finish()
            }
            Self::Auth {
                message,
                status: status @ Some(_),
            } => f
                .debug_struct("Auth")
                .field("message_len", &message.len())
                .field("status", status)
                .finish(),
            Self::Auth {
                message,
                status: None,
            } => f
                .debug_struct("Auth")
                .field("message", message)
                .field("status", &None::<u16>)
                .finish(),
            Self::Process { exit_code, stderr } => f
                .debug_struct("Process")
                .field("exit_code", exit_code)
                .field("stderr", stderr)
                .finish(),
            Self::NestedSession => f.write_str("NestedSession"),
            Self::ResponseTooLarge { limit } => f
                .debug_struct("ResponseTooLarge")
                .field("limit", limit)
                .finish(),
            Self::RetryAbandoned { reason, attempts } => f
                .debug_struct("RetryAbandoned")
                .field("reason", reason)
                .field("attempts", attempts)
                .finish(),
            Self::External { message, kind } => f
                .debug_struct("External")
                .field("message", message)
                .field("kind", kind)
                .finish(),
            Self::ResponseContract { reason, detail } => f
                .debug_struct("ResponseContract")
                .field("reason", reason)
                .field("detail", detail)
                .finish(),
            Self::EmptyCompletion { telemetry, cap } => f
                .debug_struct("EmptyCompletion")
                .field("telemetry", telemetry)
                .field("cap", cap)
                .finish(),
            Self::NoGeneration { done_reason } => f
                .debug_struct("NoGeneration")
                .field("done_reason", done_reason)
                .finish(),
            // Crate-authored text that never repeats the base URL: shown in full, as a derived
            // `Debug` would.
            Self::InvalidConfig { message } => f
                .debug_struct("InvalidConfig")
                .field("message", message)
                .finish(),
            Self::ContextLengthExceeded { status, body } => f
                .debug_struct("ContextLengthExceeded")
                .field("status", status)
                .field("body_len", &body.len())
                .finish(),
        }
    }
}

/// Which part of a provider's response contract was not met.
///
/// One variant per sub-case, inside a single [`ProviderError::ResponseContract`], because the
/// unit of separation in [`ProviderError`] is the **consequence** and all three of these share it.
/// Splitting them into sibling error variants would force the orchestrator's classifier to nest
/// a match to reach the same answer — and this crate has already paid for a nested match that
/// stole the outer one's state.
///
/// # Migrating from a synthetic `Http { status: 0 }`
///
/// This example is a **doctest**, so it is compiled: the same shape written into
/// `docs/migration-v4.0.md` is prose that nothing checks, and one snippet there had already
/// gone stale against a field rename before anyone noticed. Whatever a reader copies should
/// have been compiled at least once.
///
/// ```
/// use magi_core::prelude::{ProviderError, ResponseContractCause};
///
/// fn is_a_contract_failure(err: &ProviderError) -> bool {
///     match err {
///         ProviderError::ResponseContract { reason, .. } => match reason {
///             ResponseContractCause::Unreadable => true,
///             ResponseContractCause::NoMessage => true,
///             ResponseContractCause::RedirectRefused => true,
///             // `#[non_exhaustive]`: a cause added later lands here rather than
///             // failing to compile for every consumer.
///             _ => true,
///         },
///         _ => false,
///     }
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResponseContractCause {
    /// The body could not be read as the format the provider speaks.
    ///
    /// Retryable, and it is the only one of these that is: a body can be unreadable because it
    /// was **truncated in transit** — a connection cut mid-response, a proxy that clipped it —
    /// and asking again can genuinely return something different.
    Unreadable,

    /// The body parsed, but carried no message for this crate to read.
    ///
    /// Named for what is missing rather than for the wire's field name: `{"choices": []}` is
    /// perfectly VALID JSON that simply does not carry what the contract promises, so a name
    /// saying "malformed" would be false for this half of the family. And `choices` is OpenAI's
    /// vocabulary, while this type is public and this crate is provider-agnostic.
    NoMessage,

    /// The endpoint answered with a redirect chain this crate would not follow.
    ///
    /// Not retryable: the same request follows the same chain and fails the same way, so a retry
    /// only spends budget.
    ///
    /// # Why it lives among the contract causes and not on its own
    ///
    /// The unit of separation in [`ProviderError`] is the **consequence**, and this shares its
    /// consequence exactly with [`Self::NoMessage`] — mage-local, never retried. A sibling error
    /// variant would force the orchestrator's classifier to reach the same answer through a
    /// second arm, and this crate has already paid for a classifier that grew one match too many.
    ///
    /// # What it must never be
    ///
    /// [`ProviderError::Network`], whose connection class feeds the endpoint-down latch: two of
    /// these would abort a whole run over a misconfigured redirect chain seen by one seat. Until
    /// `4.0.0` this case borrowed the synthetic zero status for exactly that reason, which is how
    /// a routing decision ended up encoded in a number that was never an HTTP status.
    RedirectRefused,
}

impl fmt::Display for ResponseContractCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "the response body could not be read",
            Self::NoMessage => "the response carried no message",
            Self::RedirectRefused => "the response was a redirect chain this crate will not follow",
        })
    }
}

/// Cap for the diagnostic prefix of an error body.
///
/// It lives HERE and not with the HTTP plumbing that used to own it, for the same
/// reason `TRUNCATION_MARKER` does: the cap is a property of what a `ProviderError`
/// may carry, not of any one transport. The CLI provider needs it too, and
/// `providers/provider_url.rs` is gated on the HTTP features -- so with only
/// `claude-cli` enabled the constant did not exist at all, and the label helpers
/// that bound their diagnostics could not be written.
///
/// Gated on the features that actually have a consumer, which is what its previous
/// home gave it for free by being gated itself. The list is a TRIPWIRE rather than
/// a maintenance burden: a future provider that needs the cap gets a dead-code
/// error naming this constant, which is a compile failure pointing at the line to
/// edit -- not a silent one.
#[cfg(any(
    feature = "claude-api",
    feature = "openai-compat",
    feature = "claude-cli"
))]
pub(crate) const MAX_ERROR_BODY_PREFIX_BYTES: usize = 8 * 1024;

/// HTTP status of a rejected credential. Read by the HTTP providers that map it to
/// [`ProviderError::Auth`].
pub(crate) const STATUS_UNAUTHORIZED: u16 = 401;

/// HTTP status of an account that cannot pay for the request.
pub(crate) const STATUS_PAYMENT_REQUIRED: u16 = 402;

/// HTTP status of a credential that may not use the resource. Mapped like
/// [`STATUS_UNAUTHORIZED`].
#[cfg(any(feature = "claude-api", feature = "openai-compat"))]
pub(crate) const STATUS_FORBIDDEN: u16 = 403;

/// HTTP status of a request the server would not process as sent. Read by the
/// OpenAI-compatible provider, which tells a context-length rejection apart from the rest.
#[cfg(feature = "openai-compat")]
pub(crate) const STATUS_BAD_REQUEST: u16 = 400;

/// Marker appended when text is cut, so a truncated message never reads as a complete one.
///
/// Lives here rather than beside the retry machinery because this is the foundation layer: the
/// error type must not import from the layers above it, and the crate's single truncation
/// helper — [`mark_within_cap`], just below — needs this constant. It sat in `provider.rs`
/// briefly and made `error.rs` depend upwards.
pub(crate) const TRUNCATION_MARKER: &str = " … (truncated)";

/// Truncates `text` to fit within `cap` bytes and appends [`TRUNCATION_MARKER`], unconditionally.
///
/// This function has **no early return**: even a `text` that already fits inside `cap` comes back
/// with the marker appended, because it does not decide whether truncation happened — the caller
/// does. Three of this crate's four truncation call sites want the input returned intact when it
/// fits, and each keeps its own `if len <= cap` guard before calling this helper; the fourth marks
/// a body a *reader* cut short, which can be shorter than `cap` and still be incomplete — an
/// early return here would erase that signal in exactly the case that most resembles a complete
/// body.
///
/// # Contract
///
/// - The marker is reserved **inside** `cap`, never appended on top of it: the result is always
///   `<= cap` bytes.
/// - The cut lands on a character boundary, never a byte index — a raw slice there can panic on
///   multi-byte text.
/// - When `cap` is smaller than the marker itself, the marker is trimmed to `cap` (on a character
///   boundary) and returned alone; `text` contributes nothing.
///
/// # Measured edge values (against the real marker, `" … (truncated)"`, 16 bytes)
///
/// | `cap` | output |
/// |---|---|
/// | 0 | `""` |
/// | 1, 2, 3 | `" "` (one space; the ellipsis cannot be cut in half) |
/// | 4 | `" …"` |
/// | 16 (`== TRUNCATION_MARKER.len()`) | the whole marker |
///
/// An empty `text` returns the marker, not the empty string, for the same reason as the
/// short-body case above: absence of content is not the same as absence of truncation.
///
/// # Panics
///
/// Never — every cut lands on a `char` boundary via [`str::floor_char_boundary`].
pub(crate) fn mark_within_cap(text: &str, cap: usize) -> String {
    if cap < TRUNCATION_MARKER.len() {
        let cut = TRUNCATION_MARKER.floor_char_boundary(cap);
        return TRUNCATION_MARKER[..cut].to_string();
    }
    let budget = cap.saturating_sub(TRUNCATION_MARKER.len());
    let cut = text.floor_char_boundary(budget);
    format!("{}{TRUNCATION_MARKER}", &text[..cut])
}

/// Upper bound, in bytes, for the text an external provider may attach to a failure.
///
/// A bound, not a filter: the text that fits travels into `failed_agents` and the serialized
/// report unredacted, so it must not contain credentials.
pub const MAX_EXTERNAL_MESSAGE_BYTES: usize = 400;

// The cap must leave room for the marker, or the budget subtraction below it underflows to zero
// and the truncated message would be the marker alone — a diagnostic that says only that there
// was one. The relation was load-bearing and implicit, held by the happy accident that 400 sits
// far above the marker's 16 BYTES (its ellipsis is multi-byte, so that is not its 14 characters —
// and bytes are what `len()` returns and what the subtraction spends). Stated here it becomes a
// compile error rather than a surprise, which is the move this milestone makes wherever it can.
const _: () = assert!(MAX_EXTERNAL_MESSAGE_BYTES > TRUNCATION_MARKER.len());

/// How an external provider's failure should be treated.
///
/// Deliberately **coarser** than [`ProviderError`]: a third party names the shape of its failure,
/// and this crate keeps ownership of retry classification and lineage condemnation. That split is
/// the whole design — it is why an external provider can fail in a typed way without acquiring the
/// ability to decide what happens next.
///
/// # There is no `Schema` variant, on purpose
///
/// A provider returns a `String`; it does not validate verdicts. Schema failures belong to this
/// crate's own path, and letting a third party claim them would misattribute the adherence
/// telemetry that exists to answer *which model stops following the contract*.
///
/// # When all three seats share one external backend
///
/// Each seat condemns the lineage **locally** and rotates on its own; the endpoint-down latch
/// never fires, because a third-party backend's failure says nothing this crate can verify about
/// the lineages the *other* seats are using. The waste is **bounded** — by each mage's rotation
/// cap and by the timeouts you configured — so the run finishes and degrades honestly rather than
/// hanging.
///
/// The worst case is not a clean outage but an **intermittent** backend: each seat rotates, finds
/// it healthy again, and drains budget in small steps without ever reaching a fast fail. If your
/// seats share a backend, the lineage diversity that rotation promises does not exist — and that
/// is a configuration decision this crate cannot infer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExternalErrorKind {
    /// Connection-level failure reaching the backend.
    Network,
    /// The backend did not answer in time.
    Timeout,
    /// Rejected credentials or insufficient permissions.
    Auth,
    /// Rate limited. Retryable, but the scheduling stays here: this carries no `Retry-After`.
    RateLimit,
    /// The backend failed on its own side — the 5xx shape.
    ServerError,
    /// Anything else. **Not** retryable: an escape hatch must not silently buy retries.
    Other,
}

/// Upper bound on [`ProviderError::ResponseContract`]'s `detail`, in characters.
///
/// Chosen to match the reasoning already written for the rotation detail: long enough for a
/// composed message naming an operation and a redacted endpoint, short enough that a hostile or
/// merely verbose backend cannot inflate a report through it.
#[cfg(any(feature = "claude-api", feature = "openai-compat"))]
pub(crate) const MAX_CONTRACT_DETAIL_CHARS: usize = 256;

impl ProviderError {
    /// Builds a [`ProviderError::ResponseContract`] with its `detail` bounded.
    ///
    /// # Why a constructor rather than a convention
    ///
    /// The field's invariant used to be prose — *"composed by the single transport-error mapper,
    /// so it is redacted by construction"*. That was true of every site that existed, which is
    /// not the same as being true. A bound stated only in a doc comment is enforced by whoever
    /// reads it, and this text reaches the serialized report.
    ///
    /// Truncation is on a character boundary and never panics.
    ///
    /// # `pub(crate)`, and the redaction gate is what said so
    ///
    /// It was written `pub` and the CI rule refused it: `error.rs` holds exactly ONE public
    /// door, and whatever that door builds is what the outside world can build. A contract
    /// failure is this crate's own reading of a response — an external provider claiming one
    /// would be asserting something only the parser can know. `external` stays the only public
    /// constructor, which is the shape `3.1.0` settled on.
    /// Gated with its only caller, the shared transport mapper, which exists only when an
    /// HTTP provider is compiled in. Without the gate the default feature set fails on an
    /// unused function -- and silencing that with an attribute would have kept a
    /// constructor alive in a build where nothing can construct.
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    pub(crate) fn response_contract(
        reason: ResponseContractCause,
        detail: impl Into<String>,
    ) -> Self {
        let mut detail = detail.into();
        if detail.chars().count() > MAX_CONTRACT_DETAIL_CHARS {
            let cut = detail
                .char_indices()
                .nth(MAX_CONTRACT_DETAIL_CHARS)
                .map_or(detail.len(), |(i, _)| i);
            detail.truncate(cut);
        }
        Self::ResponseContract { reason, detail }
    }

    /// Builds a [`ProviderError::Auth`] from an HTTP response that refused the credential.
    ///
    /// # Parameters
    /// - `status`: the HTTP status of the response (the providers of this crate pass `401` or
    ///   `403`).
    /// - `body`: the body the server sent. It is text a server chose, so it stays in `message` and
    ///   out of `Display` and `Debug`.
    ///
    /// # Returns
    /// An `Auth` error with `status: Some(status)`. Never fails.
    ///
    /// # Why a named constructor
    ///
    /// `Auth.message` is read two ways depending on `status`: server text when there is a status,
    /// crate text when there is none. Building every variant through one of two named
    /// constructors keeps the pairing in one place, so a response body can never be paired with
    /// `status: None` and end up displayed.
    #[cfg(any(test, feature = "claude-api", feature = "openai-compat"))]
    pub(crate) fn auth_from_response(status: u16, body: String) -> Self {
        Self::Auth {
            message: body,
            status: Some(status),
        }
    }

    /// Builds a [`ProviderError::Auth`] whose message this crate wrote, with no HTTP response
    /// behind it (for example, an unknown model alias).
    ///
    /// # Parameters
    /// - `message`: text this crate wrote; it is shown by `Display` and `Debug`, so it must never
    ///   contain a credential.
    ///
    /// # Returns
    /// An `Auth` error with `status: None`. Never fails.
    #[cfg(any(test, feature = "claude-api", feature = "claude-cli"))]
    pub(crate) fn auth_local(message: String) -> Self {
        Self::Auth {
            message,
            status: None,
        }
    }

    /// Builds a failure from an [`LlmProvider`] implemented outside this crate.
    ///
    /// [`LlmProvider`]: crate::provider::LlmProvider
    ///
    /// # Parameters
    /// - `message`: third-party diagnostic text. Truncated to [`MAX_EXTERNAL_MESSAGE_BYTES`] with
    ///   a visible marker. **This text reaches the report; do not include credentials** — it is
    ///   part of the error's `Display`, which `failed_agents` and the serialized report are made
    ///   of. See [`ProviderError::External`].
    /// - `kind`: the shape of the failure. It does **not** decide the consequences.
    ///
    /// # Returns
    /// A [`ProviderError::External`]. Never fails, never panics — including on multi-byte input,
    /// where the cut lands on a character boundary.
    ///
    /// # Why this exists at all
    ///
    /// Every variant of this enum is `#[non_exhaustive]`, the bare unit variant `NestedSession`
    /// included, so none of them can be built from another crate. Without a constructor an
    /// external provider could *compile* but could not **fail in a typed way** — which pushed
    /// implementors toward lying with an unrelated variant or panicking. `#[non_exhaustive]` and
    /// this constructor are a pair; either alone is broken.
    ///
    /// # Examples
    ///
    /// ```
    /// use magi_core::error::{ExternalErrorKind, ProviderError};
    ///
    /// let err = ProviderError::external("backend unreachable", ExternalErrorKind::Network);
    /// assert!(err.to_string().contains("backend unreachable"));
    /// ```
    pub fn external(message: impl Into<String>, kind: ExternalErrorKind) -> Self {
        let raw: String = message.into();
        let message = if raw.len() <= MAX_EXTERNAL_MESSAGE_BYTES {
            raw
        } else {
            mark_within_cap(&raw, MAX_EXTERNAL_MESSAGE_BYTES)
        };
        Self::External { message, kind }
    }
}

/// Unified error type for the magi-core crate.
///
/// All public APIs return `Result<T, MagiError>`. This enum unifies
/// provider errors, validation failures, and I/O errors into a single type.
///
/// Marked `#[non_exhaustive]` (added v0.5.0) so future variants can be
/// introduced in minor releases without breaking downstream exhaustive
/// matchers. Consumers MUST include a `_ => ...` arm when matching.
#[non_exhaustive]
#[derive(Debug, Error)]
pub enum MagiError {
    /// Invalid input or schema violation.
    #[error("validation error: {0}")]
    Validation(String),

    /// Wraps a provider-specific error.
    #[error(transparent)]
    Provider(#[from] ProviderError),

    /// Fewer agents completed successfully than the minimum threshold.
    ///
    /// In serial dispatch this can arrive before every seat has run: once the seats that
    /// failed leave too few possible verdicts, no further seat is dispatched, and those seats
    /// are named in [`PartialRun::not_dispatched`]. The variant is `#[non_exhaustive]`:
    /// match it with `..`. Its `Display` text does not include `partial`.
    #[error("insufficient agents: {succeeded} succeeded, {required} required")]
    #[non_exhaustive]
    InsufficientAgents {
        /// Number of agents that completed successfully.
        succeeded: usize,
        /// Minimum number of agents required (the effective `min_agents`: a configured `0`
        /// counts as `1`).
        required: usize,
        /// What the run still knows per seat. Empty when the error comes from
        /// [`crate::consensus::ConsensusEngine::determine`], which does not know how the
        /// seats were dispatched.
        partial: Box<PartialRun>,
    },

    /// JSON deserialization failure.
    #[error("deserialization error: {0}")]
    Deserialization(String),

    /// Content exceeds configured maximum input size.
    ///
    /// The variant is `#[non_exhaustive]`: match it with `..`. It is built only by
    /// `Magi::analyze`, for an input longer than `max_input_len`.
    #[error("input too large: {size} bytes exceeds maximum of {max} bytes")]
    #[non_exhaustive]
    InputTooLarge {
        /// Actual size of the input in bytes.
        size: usize,
        /// Maximum allowed size in bytes.
        max: usize,
    },

    /// Input rejected by invariant check (e.g., prompt nonce collision).
    ///
    /// The variant is `#[non_exhaustive]`: match it with `..`.
    #[error("invalid input: {reason}")]
    #[non_exhaustive]
    InvalidInput {
        /// Description of the invariant violation.
        reason: String,
    },

    /// **v0.5.0** — Input did not pass the caller-supplied complexity gate.
    /// No LLM dispatch occurred. The caller's predicate is `bool`-returning;
    /// the `reason` string in this variant is **library-synthesized**, not
    /// caller-supplied — see field doc below for the format.
    ///
    /// The variant itself is `#[non_exhaustive]` so future fields (e.g.,
    /// structured `content_len: usize`, `mode: Mode`) can be added without
    /// breaking match patterns. Match using `..` rest pattern.
    ///
    /// See [`MagiBuilder::with_complexity_gate`](crate::orchestrator::MagiBuilder::with_complexity_gate).
    #[error("skipped by complexity gate: {reason}")]
    #[non_exhaustive]
    SkippedByComplexityGate {
        /// Library-synthesized description of the skip, currently in the
        /// format `"complexity gate rejected: mode={mode}, content_len={N}"`
        /// where `content_len` is the byte length (not UTF-8 char count).
        ///
        /// **The exact format is NOT part of the SemVer contract.** It may
        /// change between minor releases to add more diagnostic context.
        /// Treat this string as human-readable log output only. For
        /// structured logging on skip rate, count occurrences of the
        /// variant itself; do not parse this field. Future versions may
        /// expose `content_len` / `mode` as structured fields on this
        /// variant (enabled by `#[non_exhaustive]`).
        reason: String,
    },

    /// Filesystem I/O error.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// Endpoint-down fast-fail: two distinct lineages failed at the
    /// connection level, so no endpoint is reachable, and the seats still in
    /// flight can no longer reach the consensus quorum. The run aborts **before**
    /// consensus rather than degrade; a run whose seats rotated and recovered is
    /// never abandoned on the latch alone. Additive (enabled by `#[non_exhaustive]`).
    ///
    /// The variant is `#[non_exhaustive]` too, so it cannot be built with a literal outside
    /// this crate; read it with `..`. None of `succeeded`, `required` or `partial` is part of
    /// the `Display` text.
    ///
    /// ```
    /// use magi_core::prelude::*;
    /// fn undispatched(err: &MagiError) -> Option<&std::collections::BTreeSet<AgentName>> {
    ///     match err {
    ///         MagiError::EndpointDown { partial, .. } | MagiError::CrateDefect { partial, .. } => {
    ///             Some(&partial.not_dispatched)
    ///         }
    ///         _ => None,
    ///     }
    /// }
    /// # let _ = undispatched;
    /// ```
    #[error("endpoint down: no lineage reachable ({})", .lineages.iter().map(|l| l.as_str()).collect::<Vec<_>>().join(", "))]
    #[non_exhaustive]
    EndpointDown {
        /// The connection-failed lineages that tripped the fast-fail.
        lineages: Vec<crate::rotation::Lineage>,
        /// Seats that held a valid verdict when the run was cut, with the same meaning as
        /// in [`MagiError::InsufficientAgents`].
        succeeded: usize,
        /// The effective `min_agents` the run needed (a configured `0` counts as `1`), as in
        /// [`MagiError::InsufficientAgents`].
        required: usize,
        /// What the run still knows per seat. In serial dispatch, `not_dispatched` names the
        /// seats never launched; in parallel dispatch it is empty.
        partial: Box<PartialRun>,
    },

    /// The quorum became unreachable and at least one endpoint refused the account (HTTP 401/402).
    ///
    /// Only a provider that reports its endpoint (`LlmProvider::endpoint`) can lead here, and
    /// only a refusal seen by a seat that ended without a verdict decides it: one whose seat
    /// rotated to another endpoint and produced a verdict does not. The fix is usually on the
    /// account (credits, key), not on the network.
    ///
    /// # Precedence
    ///
    /// When a run ends below its quorum, the error is the first that applies: `CrateDefect`,
    /// then `AccountRefused`, then `EndpointDown`, then `InsufficientAgents`. The endpoint-down
    /// lineages that this variant outranked are kept in `lineages`.
    ///
    /// When an account refusal and an endpoint-down condition arrive in the same parallel run,
    /// the refusal wins, and the run ends once the seats still in flight have finished rather
    /// than at the first endpoint-down signal. In a parallel run the refusal is seen once it has
    /// happened: if the endpoint-down cut is decided while a seat whose refusal has not arrived
    /// yet is still in flight, the run ends with `EndpointDown`.
    ///
    /// The variant is `#[non_exhaustive]`, so it cannot be built with a literal outside this
    /// crate; read it with `..`. Only `endpoints` is part of the `Display` text.
    ///
    /// ```
    /// use magi_core::prelude::*;
    /// fn top_up_hint(err: &MagiError) -> Option<String> {
    ///     match err {
    ///         MagiError::AccountRefused { endpoints, lineages, partial, .. } => Some(format!(
    ///             "check the account on {}; also lost: {lineages:?}; never sent: {:?}",
    ///             endpoints.join(", "),
    ///             partial.not_dispatched
    ///         )),
    ///         _ => None,
    ///     }
    /// }
    /// # let _ = top_up_hint;
    /// ```
    ///
    /// An outside crate cannot build the variant with a literal:
    ///
    /// ```compile_fail,E0639
    /// // Keep every field listed: a missing one fails with E0063 and the #[non_exhaustive] check goes blind.
    /// let _ = magi_core::error::MagiError::AccountRefused {
    ///     endpoints: vec![],
    ///     lineages: vec![],
    ///     succeeded: 0,
    ///     required: 2,
    ///     partial: Default::default(),
    /// };
    /// ```
    #[error("account refused by endpoint ({})", .endpoints.join(", "))]
    #[non_exhaustive]
    AccountRefused {
        /// Every refusing endpoint, as `EndpointId`'s redacted display, in `EndpointId` order:
        /// scheme, then host, then port as a number (so `:9` comes before `:10`). Each origin once: two
        /// refused keys on one origin print the same text and are listed once. Never a key or its fingerprint.
        endpoints: Vec<String>,
        /// The lineages whose connection failures had also tripped the endpoint-down condition, which the
        /// account refusal outranked. Same type and order as `EndpointDown::lineages`. Empty when no
        /// endpoint-down condition was set. Read it before acting on the refusal: a non-empty list is a
        /// second, independent cause (lost connections) that topping up the account will not clear.
        /// A single lost lineage does not set that condition, so it is not listed here: an empty
        /// list does not rule out a lost connection; `partial.causes` and `partial.rotations` show it.
        lineages: Vec<crate::rotation::Lineage>,
        /// Seats that produced a valid verdict before the run stopped (as in `InsufficientAgents`).
        succeeded: usize,
        /// The effective `min_agents` the run needed (as in `InsufficientAgents`).
        required: usize,
        /// What each seat had done when the run stopped. A hint, not a census (see `PartialRun`).
        // boxed like the other three variants: the four maps would
        // push `MagiError` past clippy's `result_large_err` threshold if `PartialRun` sat inline.
        partial: Box<PartialRun>,
    },

    /// A defect in **this crate**, detected at run time. Aborts the run.
    ///
    /// # Why this is not a `failed_agents` entry
    ///
    /// `failed_agents` is where model failures land every day. A bug of ours filed there is
    /// invisible in the noise of the normal, and the operator goes and looks at the model. This
    /// project has already paid that bill once, on a defect that masqueraded as a provider error
    /// and cost a great deal to identify as local.
    ///
    /// # The message separates OBSERVATION from HYPOTHESIS, and so does this type
    ///
    /// The two are distinct **fields**, not two halves of one sentence, so the distinction
    /// survives however the text is later formatted. What was measured is a fact; what caused it
    /// is an inference drawn from a single captured case.
    #[error("defect in magi-core, run aborted: {observation}; {hypothesis} (agent {}, model {model})", .agent.display_name())]
    #[non_exhaustive]
    CrateDefect {
        /// What was MEASURED, with no causal claim attached.
        observation: String,
        /// The known cause, offered as a hypothesis. Text this crate authors, never the wire's.
        hypothesis: &'static str,
        /// The seat that hit it.
        agent: crate::schema::AgentName,
        /// The model in force when it happened.
        model: String,
        /// The seats that had already been **joined** when the abort was reached.
        ///
        /// # It is a hint, not a census — and the distinction is why it is named this way
        ///
        /// Membership is decided by dispatch and join ORDER, not by who answered: a seat that
        /// had produced its verdict but had not yet been joined is absent from this list. So it
        /// cannot be read as *did this hit every seat, or one?* — an earlier version of this
        /// documentation claimed exactly that, and the code never supported it.
        ///
        /// What it is good for is the opposite direction: a NON-empty list proves other seats
        /// got that far, which is what tells you the defect is not simply "the run never
        /// started". Empty is the common case, because the discriminant is that no generation
        /// happened, so the backend answers in fractions of a second.
        ///
        /// It never includes the seat that hit the defect (that one is `agent`), and together
        /// with `partial.not_dispatched` it does not cover every seat: in parallel dispatch, a
        /// seat dispatched and aborted before it was joined appears in neither.
        joined_before_abort: Vec<crate::schema::AgentName>,
        /// What the run still knows per seat. In serial dispatch, `not_dispatched` names the
        /// seats never launched; in parallel dispatch it is empty. Not a complement of
        /// `joined_before_abort`: see that field for the seats neither list names.
        partial: Box<PartialRun>,
    },

    /// A resolvable system prompt violates the verdict-marker contract.
    ///
    /// Returned by `MagiBuilder::build()` **before any provider is resolved**, and by
    /// [`crate::prompts::validate_prompt`]. It does **not** trigger retry or rotation:
    /// a stale prompt is not fixed by asking the model again. It is a sibling of the
    /// validation path, not a child of it.
    ///
    /// Additive via the enum's `#[non_exhaustive]`; the variant is `#[non_exhaustive]`
    /// too, so match with `..`.
    // `AgentName` has no `Display` (only `display_name()`), so the format string calls
    // it explicitly. Both `agent` and `mode` are optional in the rendering, so the
    // message never claims an owner it does not have.
    #[error("prompt contract violated{}{}: {reason}",
            agent.map_or_else(|| " (unassigned prompt)".to_string(),
                              |a| format!(" for {}", a.display_name())),
            mode.map_or_else(String::new, |m| format!(" (mode {m:?})")))]
    #[non_exhaustive]
    PromptContract {
        /// Whose prompt, when known.
        ///
        /// `Some` on the path that resolves prompts — `build()` always knows the seat,
        /// and a message that cannot say which of the three files to open is not
        /// actionable. `None` for [`crate::prompts::validate_prompt`], where the
        /// **consumer** hands over a loose string and has not chosen a seat yet.
        ///
        /// # Why this is optional, and not always known
        ///
        /// The obvious shape is a plain `AgentName`, reasoning *"no prompt is
        /// ownerless"*. That holds for prompts the crate **resolves**; it does not hold
        /// for a consumer validating a string in their own test suite. With a required
        /// field, that path would have to name a mage — and would name the **wrong**
        /// one: someone checking their Caspar prompt would read *"Melchior"*. An
        /// actively misleading error is worse than an honest `None`,
        /// so the field is optional. Use
        /// [`crate::prompts::validate_prompt_for`] when the seat IS known.
        agent: Option<crate::schema::AgentName>,
        /// `Some` for a per-mode override; `None` for a mode-agnostic override, an
        /// embedded prompt, or a consumer-supplied string.
        mode: Option<crate::schema::Mode>,
        /// Which rule was violated, and how to check it before deploying.
        reason: String,
    },
}

/// What a run cut short still knows, per seat.
///
/// Carried by [`MagiError::InsufficientAgents`], [`MagiError::AccountRefused`],
/// [`MagiError::EndpointDown`] and [`MagiError::CrateDefect`]. A run stopped because its quorum
/// became unreachable in serial dispatch always ends in one of these errors, never in a report,
/// so this is where the seats it did not send are named.
///
/// The four per-seat maps hold the same values, with the same types, that the matching fields
/// of [`MagiReport`](crate::reporting::MagiReport) would have held had the run succeeded, built
/// by the same code: a consumer renders a failed run with the code it already has for a
/// successful one. They are moved out of the dispatch once, never copied.
///
/// **A hint, not a census.** When the run was cut with seats still in flight (an abort in
/// parallel dispatch), those seats were cancelled before reporting and appear in no map; the
/// same contract as `CrateDefect::joined_before_abort`.
///
/// **No HTTP body.** `causes` are the strings `failed_agents` carries, and those never include
/// the body of an HTTP error or the server's text of an `Auth` error with a status: that text
/// stays in the typed field of the [`ProviderError`] and is not reachable from here.
///
/// **Empty does not mean clean.** An empty `partial` here means *unknown to the engine*, never
/// *no seat failed*: the engine sees only the outputs it was given, not the dispatch. Inside
/// `Magi::analyze` the dispatcher cuts before the engine can return this error. That is the
/// case of [`ConsensusEngine::determine`](crate::consensus::ConsensusEngine::determine), which
/// returns [`MagiError::InsufficientAgents`] with every field empty.
///
/// The type is `#[non_exhaustive]` and may gain fields; read it by field. It derives
/// `Serialize` and deliberately not `Deserialize`: it travels inside a [`MagiError`], which
/// is never deserialized, so reading one back is not part of the contract.
///
/// ```
/// use magi_core::prelude::*;
/// fn undispatched(err: &MagiError) -> Option<&std::collections::BTreeSet<AgentName>> {
///     match err {
///         MagiError::InsufficientAgents { partial, .. } => Some(&partial.not_dispatched),
///         _ => None,
///     }
/// }
/// # let _ = undispatched;
/// ```
///
/// Reading the per-seat causes of any of the four variants, with `..` so later fields do not
/// break the pattern:
///
/// ```
/// use magi_core::prelude::*;
/// fn causes(err: &MagiError) -> Option<&std::collections::BTreeMap<AgentName, String>> {
///     match err {
///         MagiError::InsufficientAgents { partial, .. }
///         | MagiError::AccountRefused { partial, .. }
///         | MagiError::EndpointDown { partial, .. }
///         | MagiError::CrateDefect { partial, .. } => Some(&partial.causes),
///         _ => None,
///     }
/// }
/// # let _ = causes;
/// ```
///
/// An outside crate cannot build a `PartialRun` with a literal:
///
/// ```compile_fail,E0639
/// // Keep every field listed: a missing one fails with E0063 and the #[non_exhaustive] check goes blind.
/// let _ = magi_core::error::PartialRun {
///     causes: Default::default(),
///     rotations: Default::default(),
///     completions: Default::default(),
///     extraction_failures: Default::default(),
///     not_dispatched: Default::default(),
/// };
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PartialRun {
    /// Per failed seat, the cause [`MagiReport::failed_agents`](crate::reporting::MagiReport::failed_agents)
    /// would have carried: the same strings, built by the same code, so they never carry an
    /// HTTP body. A seat the dispatcher skipped before sending anything (its endpoint had
    /// already refused the account, or its model had already rejected the request size) is
    /// here, with a `not attempted` cause.
    pub causes: BTreeMap<AgentName, String>,
    /// Per seat, the rotation record [`MagiReport::rotations`](crate::reporting::MagiReport::rotations)
    /// would have carried. Empty on the non-rotating path, which records no rotation. On the
    /// rotating path every seat is seeded with a chain-empty record before dispatch, so a seat
    /// in [`PartialRun::not_dispatched`] keeps that record: `model_used` equal to
    /// `model_configured`, no hop. It says the seat never rotated, not that it ran.
    pub rotations: BTreeMap<AgentName, AgentRotation>,
    /// Per seat, the completion records [`MagiReport::completions`](crate::reporting::MagiReport::completions)
    /// would have carried. Absent for a seat that made no attempt.
    pub completions: BTreeMap<AgentName, Vec<CompletionRecord>>,
    /// Per seat, the extraction failures
    /// [`MagiReport::extraction_failures`](crate::reporting::MagiReport::extraction_failures)
    /// would have carried. Kept for parity with the report although no consumer has asked for
    /// it yet.
    pub extraction_failures: BTreeMap<AgentName, Vec<ExtractionFailure>>,
    /// Seats a serial run never dispatched: the quorum was already unreachable, or the run
    /// was aborted before their turn. Always empty in parallel dispatch, where every seat is
    /// launched up front.
    ///
    /// "Dispatched" means the seat entered the dispatch. A seat the dispatcher stopped before
    /// it sent a request, because its endpoint had already refused the account or its model had
    /// already rejected the request size, did enter it: it is listed in [`PartialRun::causes`],
    /// not here. The field holds only seats whose turn never came.
    pub not_dispatched: BTreeSet<AgentName>,
}

impl MagiError {
    /// Attaches `partial` to the variants that carry one (`InsufficientAgents`,
    /// `EndpointDown`, `CrateDefect`); any other variant is returned unchanged, and the
    /// variants' other fields are never touched. Total: never panics. The variants hold a
    /// `Box<PartialRun>`, whose content is replaced.
    ///
    /// The `match` is exhaustive, one arm per variant and no catch-all. That absence is the
    /// guard: a variant added later does not compile until someone writes its arm, so a new
    /// error that should carry a `PartialRun` cannot lose it in silence. The
    /// `wildcard_enum_match_arm` lint rejects a catch-all written as `_` or as a binding.
    #[deny(clippy::wildcard_enum_match_arm)]
    pub(crate) fn with_partial(mut self, partial: PartialRun) -> MagiError {
        match &mut self {
            MagiError::InsufficientAgents { partial: slot, .. }
            | MagiError::EndpointDown { partial: slot, .. }
            | MagiError::CrateDefect { partial: slot, .. }
            | MagiError::AccountRefused { partial: slot, .. } => **slot = partial,
            MagiError::Validation(_)
            | MagiError::Provider(..)
            | MagiError::Deserialization(_)
            | MagiError::InputTooLarge { .. }
            | MagiError::InvalidInput { .. }
            | MagiError::SkippedByComplexityGate { .. }
            | MagiError::Io(_)
            | MagiError::PromptContract { .. } => {}
        }
        self
    }
}

impl From<serde_json::Error> for MagiError {
    fn from(err: serde_json::Error) -> Self {
        MagiError::Deserialization(err.to_string())
    }
}

#[cfg(test)]
mod tests {

    // ---- Task 3b: the three response-contract variants ----

    #[test]
    fn the_unit_of_separation_is_the_consequence_not_the_case() {
        // One variant per family, with a typed reason inside for the sub-cases. A single
        // `Contract { reason }` spanning all three families would force the orchestrator's
        // classifier to NEST a match to decide the consequence — and this crate already paid for
        // that: one of the 3.1.0 defects was a nested match that stole the outer one's state.
        let a = ProviderError::ResponseContract {
            reason: ResponseContractCause::NoMessage,
            detail: String::new(),
        };
        let b = ProviderError::ResponseContract {
            reason: ResponseContractCause::Unreadable,
            detail: String::new(),
        };
        assert_eq!(
            std::mem::discriminant(&a),
            std::mem::discriminant(&b),
            "both sub-cases share one variant because they share one consequence"
        );
    }

    #[test]
    fn empty_choices_is_valid_json_so_the_name_must_not_say_malformed() {
        // `{"choices": []}` parses perfectly; it simply does not carry what the contract
        // promises. A name saying "malformed" would be false for half the family. And
        // `NoMessage`, not `NoChoices`: `choices` is OpenAI vocabulary and this type is PUBLIC.
        let n = format!("{:?}", ResponseContractCause::NoMessage);
        assert!(!n.to_lowercase().contains("malformed"), "{n}");
        assert!(!n.to_lowercase().contains("choices"), "{n}");
    }

    #[test]
    fn no_generation_carries_the_observed_reason_and_nothing_else() {
        // The counters are ABSENT — that IS the discriminant. Inventing a zero for them would
        // assert a measurement that never happened.
        let e = ProviderError::NoGeneration {
            done_reason: Some(crate::provider::FinishReason::Load),
        };
        assert!(!format!("{e:?}").contains("tokens"));
    }

    #[test]
    fn an_empty_completion_names_the_cap_and_says_it_is_configurable() {
        // The whole point of the diagnosis axis: the message has to contain its own fix. An
        // operator reading "http error 0" went and looked at a network that answered 200.
        let rendered = ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(crate::provider::FinishReason::Length),
            cap: 4096,
        }
        .to_string();
        assert!(rendered.contains("4096"), "{rendered}");
        assert!(rendered.contains("max_tokens"), "{rendered}");
        assert!(
            !rendered.to_lowercase().contains("http"),
            "a content failure must not render as a transport one: {rendered}"
        );
    }

    /// Builds the rendered message for an `EmptyCompletion` carrying the given reasoning
    /// state, with everything else held fixed at a representative value.
    fn empty_with(reasoning: ReasoningState) -> String {
        ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(FinishReason::Length)
                .with_reasoning(reasoning),
            cap: 16_384,
        }
        .to_string()
    }

    /// The four clauses, asserted by SUBSTRING and literal: the editorial pass may not touch
    /// them, and a consumer reading `failed_agents` matches this prose.
    #[test]
    fn an_empty_completion_ends_with_the_reasoning_measurement_in_one_of_four_forms() {
        let measured = empty_with(ReasoningState::Measured {
            chars: 61_204,
            text: None,
        });
        assert!(
            measured.ends_with("The reasoning channel measured 61204 characters."),
            "{measured}"
        );

        let unsupported = empty_with(ReasoningState::Unsupported {
            backend: "ollama".to_string(),
            chars: Some(208),
            text: None,
        });
        assert!(
            unsupported.ends_with(
                "The backend `ollama` did not honour the reasoning control; the channel measured 208 characters."
            ),
            "{unsupported}"
        );

        let unreadable = empty_with(ReasoningState::Unsupported {
            backend: "anthropic".to_string(),
            chars: None,
            text: None,
        });
        assert!(
            unreadable.ends_with(
                "The backend `anthropic` did not honour the reasoning control; the channel was not readable."
            ),
            "{unreadable}"
        );

        let not_measured = empty_with(ReasoningState::NotMeasured);
        assert!(
            not_measured.ends_with("The reasoning channel was not measured."),
            "{not_measured}"
        );
    }

    /// A measured ZERO is printed as zero, never omitted: it is the evidence the model did not
    /// reason, which is the branch that points at the daemon rather than at the budget.
    #[test]
    fn a_measured_zero_is_printed_not_omitted() {
        let s = empty_with(ReasoningState::Measured {
            chars: 0,
            text: None,
        });
        assert!(
            s.ends_with("The reasoning channel measured 0 characters."),
            "{s}"
        );
    }

    /// The clause is ADDITIVE: everything the message said before is still there, in order.
    #[test]
    fn the_clause_is_appended_after_the_remedy() {
        let s = empty_with(ReasoningState::Measured {
            chars: 7,
            text: None,
        });
        let remedy = s
            .find(REMEDY_PRESCRIBES)
            .expect("the remedy is still there");
        let clause = s
            .find("The reasoning channel")
            .expect("and the clause follows");
        assert!(remedy < clause, "{s}");
        assert!(s.contains("16384"), "{s}");
    }

    /// Never the text: the trace stays under `reasoning_trace`, and a Display carrying model
    /// prose is the leak channel `3.1.0` closed for URLs, reopened for text.
    #[test]
    fn the_message_never_carries_the_reasoning_text() {
        let s = empty_with(ReasoningState::Measured {
            chars: 6,
            text: Some("SECRET".to_string()),
        });
        assert!(!s.contains("SECRET"), "{s}");
    }

    /// Same leak channel, the `Unsupported` variant: the control was not honoured, the channel
    /// carries a count AND, when the caller opted in, a trace -- and the trace must not leak
    /// any more than `Measured`'s does.
    #[test]
    fn the_unsupported_clause_never_carries_the_reasoning_text_either() {
        let s = empty_with(ReasoningState::Unsupported {
            backend: "ollama".to_string(),
            chars: Some(6),
            text: Some("SECRET".to_string()),
        });
        assert!(
            s.ends_with(
                "The backend `ollama` did not honour the reasoning control; the channel measured 6 characters."
            ),
            "{s}"
        );
        assert!(!s.contains("SECRET"), "{s}");
    }

    #[test]
    fn an_empty_completion_prescribes_the_cap_only_where_the_cap_is_the_fix() {
        // BOTH messages state the budget in force, because "what was the budget" is an
        // observation. What must not survive a refusal is the PRESCRIPTION: sending an
        // operator to raise `max_tokens` when the backend said it refused is the same shape
        // of misdiagnosis as the `http error 0` this release removed, one layer down -- and
        // it reached here through the one lane the termination narrowing does not cover, a
        // text-only response that came back blank.
        //
        // Three groups, not two. The unknown group is the correction of a first attempt that
        // put every unrecognised reason on the "not the budget" side, which asserted a
        // negative from an uninterpreted string -- the same defect, sign flipped.
        let render = |f: Option<FinishReason>| {
            let mut t = crate::provider::CompletionTelemetry::unmeasured();
            if let Some(f) = f {
                t = t.with_finish(f);
            }
            ProviderError::EmptyCompletion {
                telemetry: t,
                cap: 16_384,
            }
            .to_string()
        };

        // Unknown is NOT evidence that the budget was untouched, so absent prescribes too.
        for may in [None, Some(FinishReason::Length)] {
            let s = render(may);
            assert!(s.contains("16384"), "{s}");
            assert!(
                s.contains("not measured"),
                "the sentence names the prompt as the other cause, so it must say whether the prompt was measured: {s}"
            );
            assert!(
                s.contains(REMEDY_PRESCRIBES),
                "the budget can explain this, so the message must carry its own fix: {s}"
            );
            assert!(!s.contains(REMEDY_RULED_OUT), "{s}");
            assert!(!s.contains(REMEDY_UNKNOWN), "{s}");
        }

        // Reasons this crate INTERPRETS, and neither of them is the budget.
        for ruled_out in [FinishReason::Stop, FinishReason::Load] {
            let s = render(Some(ruled_out));
            assert!(
                s.contains("16384"),
                "the budget in force stays an observation: {s}"
            );
            assert!(
                s.contains(REMEDY_RULED_OUT),
                "prescribing the cap for a reason the backend named is a misdiagnosis: {s}"
            );
            assert!(
                !s.contains(REMEDY_PRESCRIBES),
                "prescription survived a termination that rules it out: {s}"
            );
        }

        // A reason this crate does NOT interpret -- one no vendor publishes, which is what
        // this branch is for now that both published vocabularies are translated. It could
        // be anything, a new way of saying the room ran out included, so claiming the budget
        // was not involved would be inventing evidence in the other direction.
        let s = render(Some(FinishReason::Other(
            "a_reason_invented_after_this_was_written".to_string(),
        )));
        assert!(s.contains("16384"), "{s}");
        assert!(
            s.contains(REMEDY_UNKNOWN),
            "an uninterpreted reason supports neither direction: {s}"
        );
        assert!(!s.contains(REMEDY_PRESCRIBES), "{s}");
        assert!(!s.contains(REMEDY_RULED_OUT), "{s}");

        // The number is PRINTED when it exists. Naming `prompt_tokens` as the thing to
        // compare while withholding it is advice the reader cannot act on.
        let measured = ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(FinishReason::Length)
                .with_prompt_tokens(63_924),
            cap: 16_384,
        }
        .to_string();
        assert!(
            measured.contains("63924"),
            "the prompt measurement must appear in the sentence that tells you to check it: {measured}"
        );
    }

    /// The format string joins the remedy and the clause with a single literal space
    /// (`{} {}`), and each half supplies its own punctuation -- the remedy ends in ".",
    /// the clause starts with "The ". Every `BudgetBearing` branch is exercised because
    /// each one renders a different remedy tail, and the join point is the same literal
    /// in all four: a change to that one space would move together.
    #[test]
    fn the_remedy_and_the_reasoning_clause_are_separated_by_exactly_one_space() {
        let reasoning = ReasoningState::Measured {
            chars: 42,
            text: None,
        };

        let render = |t: crate::provider::CompletionTelemetry| {
            ProviderError::EmptyCompletion {
                telemetry: t.with_reasoning(reasoning.clone()),
                cap: 16_384,
            }
            .to_string()
        };

        let cases = [
            // MayExplain, prompt_tokens measured.
            crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(FinishReason::Length)
                .with_prompt_tokens(63_924),
            // MayExplain, prompt_tokens absent.
            crate::provider::CompletionTelemetry::unmeasured().with_finish(FinishReason::Length),
            // RuledOut.
            crate::provider::CompletionTelemetry::unmeasured().with_finish(FinishReason::Stop),
            // Unknown.
            crate::provider::CompletionTelemetry::unmeasured().with_finish(FinishReason::Other(
                "a_reason_invented_after_this_was_written".to_string(),
            )),
        ];

        for t in cases {
            let s = render(t);
            assert!(
                !s.contains("  "),
                "no two consecutive spaces anywhere in the message: {s}"
            );
            let clause_start = s
                .find("The reasoning channel")
                .expect("the clause is present");
            assert_eq!(
                &s[clause_start - 2..clause_start],
                ". ",
                "the remedy's final period and exactly one space precede the clause: {s}"
            );
            assert_ne!(
                s.as_bytes()[clause_start - 3],
                b' ',
                "a third preceding space would mean the join grew an extra byte: {s}"
            );
        }
    }

    #[test]
    fn a_crate_defect_keeps_the_observation_apart_from_the_hypothesis() {
        // Separate FIELDS, not two halves of one sentence, so the distinction survives however
        // the text is later formatted. The attribution rests on a single captured case; whoever
        // meets a second cause with the same footprint has to be able to see which was which.
        let e = MagiError::CrateDefect {
            observation: "no generation - token counters absent".to_string(),
            hypothesis: "the known cause is a request without `messages`",
            agent: crate::schema::AgentName::Caspar,
            model: "glm-5.2:cloud".to_string(),
            // Empty is the honest value here: nothing had answered when a scripted defect fires.
            joined_before_abort: Vec::new(),
            partial: Box::default(),
        };
        let rendered = e.to_string();
        assert!(rendered.contains("no generation - token counters absent"));
        assert!(rendered.contains("the known cause is"));
        assert!(
            rendered.contains("magi-core"),
            "the category has to be legible, or the bug hides in the noise of ordinary model \
             failures: {rendered}"
        );
    }
    use super::*;
    use crate::provider::FinishReason;
    use crate::provider::ReasoningState;

    // -- MS2: EndpointDown variant --

    #[test]
    fn test_endpoint_down_variant_carries_lineages() {
        use crate::rotation::Lineage;
        let e = MagiError::EndpointDown {
            lineages: vec![Lineage::from("a"), Lineage::from("b")],
            succeeded: 0,
            required: 2,
            partial: Box::default(),
        };
        assert!(matches!(e, MagiError::EndpointDown { .. }));
        assert!(e.to_string().contains("endpoint")); // Display mentions endpoint-down
    }

    // -- ProviderError Display tests --

    /// The status is shown; the body a server chose is not, and stays in its field.
    #[test]
    fn test_provider_error_http_display_is_the_status_alone_and_the_body_stays_in_its_field() {
        let err = ProviderError::Http {
            status: 500,
            body: "Internal Server Error".to_string(),
            retry_after_raw: vec![],
            received_at: None,
        };
        assert_eq!(err.to_string(), "http error 500");
        assert!(
            matches!(&err, ProviderError::Http { body, .. } if body == "Internal Server Error")
        );
    }

    /// The README's two lists say which variants carry a server's text in their Display. Each claim
    /// is checked against the Display itself, so the day a Display changes (say, `Auth` stops showing its body), the
    /// README has to move with it or this test goes red.
    #[test]
    fn the_readme_lists_each_variant_on_the_side_its_display_is_on() {
        const README: &str = include_str!("../README.md");
        const NO_LONGER: &str = "These no longer travel in the error text:";
        const STILL: &str = "These still travel in the error text:";
        const MARKER: &str = "SERVER-TEXT-MARKER";

        fn list_after<'a>(readme: &'a str, intro: &str) -> Vec<&'a str> {
            let mut lines = readme.lines().skip_while(|l| l.trim() != intro);
            assert!(lines.next().is_some(), "the README lost the line {intro:?}");
            lines
                .skip_while(|l| l.trim().is_empty())
                .take_while(|l| l.trim_start().starts_with("- "))
                .collect()
        }
        fn listed(list: &[&str], variant: &str) -> bool {
            let name = format!("`{variant}`");
            list.iter().any(|l| l.contains(&name))
        }

        let no_longer = list_after(README, NO_LONGER);
        let still = list_after(README, STILL);
        let shown = [
            (
                "Http",
                ProviderError::Http {
                    status: 500,
                    body: MARKER.to_string(),
                    retry_after_raw: vec![],
                    received_at: None,
                }
                .to_string(),
            ),
            (
                "RetryAbandoned",
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::RetryAfterUnintelligible {
                        raw: MARKER.to_string(),
                    },
                    attempts: 2,
                }
                .to_string(),
            ),
            (
                "Auth",
                ProviderError::Auth {
                    message: MARKER.to_string(),
                    status: Some(401),
                }
                .to_string(),
            ),
        ];
        let mut wrong = Vec::new();
        for (variant, text) in shown {
            let travels = text.contains(MARKER);
            let (right, other) = if travels {
                (&still, &no_longer)
            } else {
                (&no_longer, &still)
            };
            if !listed(right, variant) || listed(other, variant) {
                let side = if travels { STILL } else { NO_LONGER };
                wrong.push(format!(
                    "`{variant}` belongs only under {side:?}; its Display is {text:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "README and Display disagree: {wrong:#?}");
    }

    #[test]
    fn an_invalid_config_error_displays_its_class_and_the_crate_authored_message() {
        let err = ProviderError::InvalidConfig {
            message: "invalid base_url scheme: ftp (expected http/https)".to_owned(),
        };
        assert_eq!(
            err.to_string(),
            "invalid provider configuration: invalid base_url scheme: ftp (expected http/https)"
        );
    }

    #[test]
    fn an_invalid_config_error_debug_shows_the_crate_authored_message_in_full() {
        let err = ProviderError::InvalidConfig {
            message: "invalid base_url scheme: ftp (expected http/https)".to_owned(),
        };
        assert_eq!(
            format!("{err:?}"),
            r#"InvalidConfig { message: "invalid base_url scheme: ftp (expected http/https)" }"#
        );
        assert!(
            format!("{err:#?}")
                .contains("message: \"invalid base_url scheme: ftp (expected http/https)\"")
        );
    }

    #[test]
    fn an_auth_error_built_from_a_response_carries_its_status() {
        let e = ProviderError::auth_from_response(401, "denied".to_owned());
        assert!(
            matches!(
                e,
                ProviderError::Auth {
                    status: Some(401),
                    ..
                }
            ),
            "{e:?}"
        );
    }

    #[test]
    fn an_auth_error_the_crate_writes_carries_no_status() {
        let e = ProviderError::auth_local("ANTHROPIC_API_KEY is not set".to_owned());
        assert!(
            matches!(e, ProviderError::Auth { status: None, .. }),
            "{e:?}"
        );
    }

    #[test]
    fn auth_with_an_http_status_does_not_display_the_server_body() {
        let err = ProviderError::Auth {
            message: "sk-ant-MARKER-401".into(),
            status: Some(401),
        };
        assert_eq!(err.to_string(), "auth error 401");
    }

    #[test]
    fn auth_without_an_http_status_displays_the_crate_message() {
        let err = ProviderError::Auth {
            message: "unknown model alias".into(),
            status: None,
        };
        assert_eq!(err.to_string(), "auth error: unknown model alias");
    }

    // `Debug` follows the same rule as `Display`:
    // text a server chose travels only as its length; text the crate wrote is shown.
    #[test]
    fn auth_debug_with_an_http_status_shows_the_message_length_not_the_text() {
        let err = ProviderError::Auth {
            message: "sk-ant-MARKER-401".into(),
            status: Some(401),
        };
        let dbg = format!("{err:?}");
        assert!(!dbg.contains("MARKER"), "{dbg}");
        assert_eq!(dbg, "Auth { message_len: 17, status: Some(401) }");
    }

    #[test]
    fn the_context_variant_never_displays_its_body() {
        let e = ProviderError::ContextLengthExceeded {
            status: 400,
            body: "SECRET-MARKER".into(),
        };
        let shown = e.to_string();
        assert_eq!(shown, "context length exceeded (http 400)");
        assert!(!shown.contains("SECRET-MARKER"));
    }

    // `Debug` carries the body's length, never its text.
    #[test]
    fn the_context_variant_debug_shows_the_body_length_not_the_text() {
        let e = ProviderError::ContextLengthExceeded {
            status: 400,
            body: "SECRET-MARKER".into(),
        };
        let dbg = format!("{e:?}");
        assert!(!dbg.contains("SECRET-MARKER"), "{dbg}");
        assert_eq!(dbg, "ContextLengthExceeded { status: 400, body_len: 13 }");
    }

    #[test]
    fn auth_debug_without_an_http_status_shows_the_crate_message() {
        let err = ProviderError::Auth {
            message: "unknown model alias".into(),
            status: None,
        };
        assert_eq!(
            format!("{err:?}"),
            r#"Auth { message: "unknown model alias", status: None }"#
        );
    }

    /// A server-chosen Retry-After value reaches the typed field, never the text.
    #[test]
    fn an_unintelligible_retry_after_keeps_its_text_out_of_the_display_and_in_its_field() {
        const MARKER: &str = "SECRET-RETRY-AFTER-MARKER";
        let err = ProviderError::RetryAbandoned {
            reason: AbandonReason::RetryAfterUnintelligible {
                raw: MARKER.to_string(),
            },
            attempts: 2,
        };
        let text = err.to_string();
        assert!(
            !text.contains(MARKER),
            "the Display carries the server's header text: {text}"
        );
        assert!(
            text.contains(&format!(
                "unintelligible Retry-After ({} bytes)",
                MARKER.len()
            )),
            "{text}"
        );
        assert!(
            text.contains("2 attempt(s)"),
            "the attempt count stays: {text}"
        );
        assert!(
            matches!(&err, ProviderError::RetryAbandoned { reason: AbandonReason::RetryAfterUnintelligible { raw }, .. } if raw == MARKER)
        );
    }

    /// The body a server chose is not printed by Debug either: only its length is.
    #[test]
    fn the_debug_of_an_http_error_shows_the_body_length_not_its_text() {
        const MARKER: &str = "SECRET-BODY-MARKER-sk-0123456789";
        const RA_ONE: &str = "SECRET-RETRY-AFTER-ONE";
        const RA_TWO: &str = "later-SECRET-RETRY-AFTER-TWO";
        let err = ProviderError::Http {
            status: 500,
            body: MARKER.to_string(),
            retry_after_raw: vec![RA_ONE.to_string(), RA_TWO.to_string()],
            received_at: None,
        };
        let length = format!("body_len: {}", MARKER.len());
        let header_length = format!("retry_after_raw_len: {}", RA_ONE.len() + RA_TWO.len());
        for (form, text) in [
            ("{:?}", format!("{err:?}")),
            ("{:#?}", format!("{err:#?}")),
            (
                "MagiError {:?}",
                format!("{:?}", MagiError::Provider(err.clone())),
            ),
        ] {
            assert!(
                !text.contains(MARKER),
                "{form} prints the server's body: {text}"
            );
            assert!(
                text.contains(&length),
                "{form} must show the body's length: {text}"
            );
            assert!(
                !text.contains(RA_ONE) && !text.contains(RA_TWO),
                "{form} prints the server's Retry-After values: {text}"
            );
            assert!(
                text.contains(&header_length),
                "{form} must show the Retry-After total length: {text}"
            );
            assert!(
                text.contains("Http"),
                "{form} must still name the variant: {text}"
            );
            assert!(
                text.contains("500"),
                "{form} must still show the status: {text}"
            );
        }
        assert!(
            matches!(&err, ProviderError::Http { body, retry_after_raw, .. }
                if body == MARKER && retry_after_raw.len() == 2),
            "the text stays in the typed fields"
        );
    }

    /// A server-chosen Retry-After value is not printed by Debug, through the error or on its own.
    #[test]
    fn the_debug_of_an_unintelligible_retry_after_shows_its_length_not_its_text() {
        const MARKER: &str = "SECRET-RETRY-AFTER-MARKER";
        let reason = AbandonReason::RetryAfterUnintelligible {
            raw: MARKER.to_string(),
        };
        let err = ProviderError::RetryAbandoned {
            reason: reason.clone(),
            attempts: 2,
        };
        let length = format!("raw_len: {}", MARKER.len());
        for (form, text) in [
            ("reason {:?}", format!("{reason:?}")),
            ("error {:?}", format!("{err:?}")),
            ("error {:#?}", format!("{err:#?}")),
        ] {
            assert!(
                !text.contains(MARKER),
                "{form} prints the server's header text: {text}"
            );
            assert!(
                text.contains(&length),
                "{form} must show the header's length: {text}"
            );
            assert!(
                text.contains("RetryAfterUnintelligible"),
                "{form} must still name the reason: {text}"
            );
        }
        assert!(
            format!("{err:?}").contains("attempts: 2"),
            "the attempt count stays in the Debug"
        );
    }

    /// Every arm the hand-written Debug and Display do not shorten prints exactly what the derive printed
    /// (and, for the two numeric abandon reasons, what `{reason:?}` put in the Display).
    #[test]
    fn the_hand_written_debug_and_display_keep_the_derived_text_for_every_untouched_arm() {
        use std::time::Duration;
        let too_long = AbandonReason::RetryAfterTooLong {
            requested: Duration::from_secs(600),
            cap: Duration::from_secs(300),
        };
        let budget = AbandonReason::OperationBudgetExhausted {
            elapsed: Duration::from_secs(601),
            budget: Duration::from_secs(450),
        };
        let telemetry = crate::provider::CompletionTelemetry::unmeasured();
        let cases: Vec<(String, String)> = vec![
            (format!("{:?}", ProviderError::Network { message: "m".into() }), r#"Network { message: "m" }"#.into()),
            (format!("{:?}", ProviderError::Timeout { message: "t".into() }), r#"Timeout { message: "t" }"#.into()),
            (format!("{:?}", ProviderError::Auth { message: "a".into(), status: None }), r#"Auth { message: "a", status: None }"#.into()),
            (
                format!("{:?}", ProviderError::Process { exit_code: Some(2), stderr: "e".into() }),
                r#"Process { exit_code: Some(2), stderr: "e" }"#.into(),
            ),
            (format!("{:?}", ProviderError::NestedSession), "NestedSession".into()),
            (
                format!("{:?}", ProviderError::external("x", ExternalErrorKind::Other)),
                r#"External { message: "x", kind: Other }"#.into(),
            ),
            (
                format!(
                    "{:?}",
                    ProviderError::ResponseContract { reason: ResponseContractCause::Unreadable, detail: "d".into() }
                ),
                r#"ResponseContract { reason: Unreadable, detail: "d" }"#.into(),
            ),
            (format!("{:?}", ProviderError::ResponseTooLarge { limit: 7 }), "ResponseTooLarge { limit: 7 }".into()),
            (
                format!("{:?}", ProviderError::EmptyCompletion { telemetry: telemetry.clone(), cap: 7 }),
                format!("EmptyCompletion {{ telemetry: {telemetry:?}, cap: 7 }}"),
            ),
            (format!("{:?}", ProviderError::NoGeneration { done_reason: None }), "NoGeneration { done_reason: None }".into()),
            (format!("{too_long:?}"), "RetryAfterTooLong { requested: 600s, cap: 300s }".into()),
            (format!("{budget:?}"), "OperationBudgetExhausted { elapsed: 601s, budget: 450s }".into()),
            (
                format!("{:?}", ProviderError::RetryAbandoned { reason: budget.clone(), attempts: 2 }),
                "RetryAbandoned { reason: OperationBudgetExhausted { elapsed: 601s, budget: 450s }, attempts: 2 }".into(),
            ),
            (
                ProviderError::RetryAbandoned { reason: too_long, attempts: 1 }.to_string(),
                "retry abandoned after 1 attempt(s): RetryAfterTooLong { requested: 600s, cap: 300s }".into(),
            ),
            (
                ProviderError::RetryAbandoned { reason: budget, attempts: 2 }.to_string(),
                "retry abandoned after 2 attempt(s): OperationBudgetExhausted { elapsed: 601s, budget: 450s }".into(),
            ),
        ];
        let wrong: Vec<String> = cases
            .iter()
            .filter(|(got, want)| got != want)
            .map(|(got, want)| format!("want {want:?}, got {got:?}"))
            .collect();
        assert!(
            wrong.is_empty(),
            "a hand-written arm no longer prints what the derive printed: {wrong:#?}"
        );
    }

    /// ProviderError::Network includes message in Display.
    #[test]
    fn test_provider_error_network_display_contains_message() {
        let err = ProviderError::Network {
            message: "connection refused".to_string(),
        };
        let display = format!("{err}");
        assert!(
            display.contains("connection refused"),
            "Display should contain message"
        );
    }

    /// ProviderError::Timeout includes message in Display.
    #[test]
    fn test_provider_error_timeout_display_contains_message() {
        let err = ProviderError::Timeout {
            message: "exceeded 30s".to_string(),
        };
        let display = format!("{err}");
        assert!(
            display.contains("exceeded 30s"),
            "Display should contain message"
        );
    }

    /// ProviderError::Auth includes message in Display.
    #[test]
    fn test_provider_error_auth_display_contains_message() {
        let err = ProviderError::Auth {
            message: "invalid api key".to_string(),
            status: None,
        };
        let display = format!("{err}");
        assert!(
            display.contains("invalid api key"),
            "Display should contain message"
        );
    }

    /// ProviderError::Process includes exit_code and stderr in Display.
    #[test]
    fn test_provider_error_process_display_includes_exit_code_and_stderr() {
        let err = ProviderError::Process {
            exit_code: Some(1),
            stderr: "segfault".to_string(),
        };
        let display = format!("{err}");
        assert!(display.contains("1"), "Display should contain exit code");
        assert!(
            display.contains("segfault"),
            "Display should contain stderr"
        );
    }

    /// ProviderError::Process with no exit code still displays stderr.
    #[test]
    fn test_provider_error_process_display_none_exit_code() {
        let err = ProviderError::Process {
            exit_code: None,
            stderr: "killed".to_string(),
        };
        let display = format!("{err}");
        assert!(display.contains("killed"), "Display should contain stderr");
    }

    /// ProviderError::NestedSession has a meaningful Display.
    #[test]
    fn test_provider_error_nested_session_display() {
        let err = ProviderError::NestedSession;
        let display = format!("{err}");
        assert!(!display.is_empty(), "Display should not be empty");
    }

    // -- v2.0: Http carries Retry-After; RetryAbandoned reports its reason --

    /// Http carries the raw `Retry-After` header values and the receipt instant.
    #[test]
    fn test_http_variant_carries_retry_after_and_receipt() {
        let now = std::time::Instant::now();
        let err = ProviderError::Http {
            status: 429,
            body: "rate limited".to_string(),
            retry_after_raw: vec!["12".to_string()],
            received_at: Some(now),
        };
        match err {
            ProviderError::Http {
                retry_after_raw, ..
            } => {
                assert_eq!(retry_after_raw, vec!["12".to_string()]);
            }
            _ => panic!("expected Http variant"),
        }
    }

    /// RetryAbandoned's Display names the attempt count (budget exhaustion).
    #[test]
    fn test_retry_abandoned_reports_budget_exhaustion() {
        let err = ProviderError::RetryAbandoned {
            reason: AbandonReason::OperationBudgetExhausted {
                elapsed: std::time::Duration::from_secs(600),
                budget: std::time::Duration::from_secs(600),
            },
            attempts: 2,
        };
        let msg = err.to_string();
        assert!(
            msg.contains('2'),
            "message must name the attempt count: {msg}"
        );
    }

    /// RetryAbandoned's Display mentions retry for a too-long `Retry-After`.
    #[test]
    fn test_retry_abandoned_reports_retry_after_too_long() {
        let err = ProviderError::RetryAbandoned {
            reason: AbandonReason::RetryAfterTooLong {
                requested: std::time::Duration::from_secs(600),
                cap: std::time::Duration::from_secs(300),
            },
            attempts: 1,
        };
        assert!(err.to_string().contains("retry"), "{err}");
    }

    // -- MagiError Display tests --

    /// MagiError::Validation contains descriptive message.
    #[test]
    fn test_magi_error_validation_contains_message() {
        let err = MagiError::Validation("confidence out of range".to_string());
        let display = format!("{err}");
        assert!(
            display.contains("confidence out of range"),
            "Display should contain validation message"
        );
    }

    /// MagiError::InsufficientAgents formats succeeded and required in Display.
    #[test]
    fn test_magi_error_insufficient_agents_formats_counts() {
        let err = MagiError::InsufficientAgents {
            succeeded: 1,
            required: 2,
            partial: Box::default(),
        };
        let display = format!("{err}");
        assert!(
            display.contains("1"),
            "Display should contain succeeded count"
        );
        assert!(
            display.contains("2"),
            "Display should contain required count"
        );
    }

    /// MagiError::InputTooLarge formats size and max in Display.
    #[test]
    fn test_magi_error_input_too_large_formats_size_and_max() {
        let err = MagiError::InputTooLarge {
            size: 2_000_000,
            max: 1_048_576,
        };
        let display = format!("{err}");
        assert!(
            display.contains("2000000"),
            "Display should contain actual size"
        );
        assert!(
            display.contains("1048576"),
            "Display should contain max size"
        );
    }

    // -- From impls --

    /// From<ProviderError> for MagiError wraps correctly into Provider variant.
    #[test]
    fn test_from_provider_error_wraps_into_magi_error_provider() {
        let pe = ProviderError::Timeout {
            message: "timed out".to_string(),
        };
        let me: MagiError = pe.into();
        assert!(
            matches!(me, MagiError::Provider(_)),
            "Should wrap into Provider variant"
        );
    }

    /// From<serde_json::Error> for MagiError produces Deserialization variant.
    #[test]
    fn test_from_serde_json_error_produces_deserialization_variant() {
        let result: Result<String, _> = serde_json::from_str("not json");
        let serde_err = result.unwrap_err();
        let me: MagiError = serde_err.into();
        assert!(
            matches!(me, MagiError::Deserialization(_)),
            "Should produce Deserialization variant"
        );
    }

    /// From<std::io::Error> for MagiError produces Io variant.
    #[test]
    fn test_from_io_error_produces_io_variant() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "missing");
        let me: MagiError = io_err.into();
        assert!(matches!(me, MagiError::Io(_)), "Should produce Io variant");
    }

    // -- external provider errors (Eje C) --

    fn external_message(err: &ProviderError) -> String {
        match err {
            ProviderError::External { message, .. } => message.clone(),
            other => panic!("expected External, got {other:?}"),
        }
    }

    #[test]
    fn a_short_external_message_survives_untouched() {
        let err = ProviderError::external("backend unreachable", ExternalErrorKind::Network);
        assert_eq!(external_message(&err), "backend unreachable");
        assert!(
            !err.to_string().contains("truncated"),
            "nothing was cut, so nothing may claim it was"
        );
    }

    #[test]
    fn an_oversized_external_message_is_cut_and_says_so() {
        let err = ProviderError::external(
            "x".repeat(MAX_EXTERNAL_MESSAGE_BYTES * 2),
            ExternalErrorKind::Other,
        );
        let message = external_message(&err);
        assert!(
            message.len() <= MAX_EXTERNAL_MESSAGE_BYTES,
            "a cap its own marker can push past is a cap that lies about its name: {}",
            message.len()
        );
        assert!(
            message.contains("truncated"),
            "a cut message must never read as a complete one"
        );
    }

    #[test]
    fn truncation_never_splits_a_multibyte_character() {
        // The cut lands mid-character unless it is moved to a boundary — and slicing a `String`
        // there panics. Three-byte characters do not divide the cap evenly, which is the point.
        let err = ProviderError::external(
            "\u{4f60}".repeat(MAX_EXTERNAL_MESSAGE_BYTES),
            ExternalErrorKind::ServerError,
        );
        let message = external_message(&err);
        assert!(message.len() <= MAX_EXTERNAL_MESSAGE_BYTES);
        assert!(message.contains("truncated"));
    }

    #[test]
    fn a_message_of_exactly_the_cap_is_kept_whole() {
        // The boundary the comparison turns on. One byte either way changes the answer, and an
        // off-by-one here would either truncate a message that fit or let one through that did
        // not — the two failures a cap exists to prevent, in opposite directions.
        for (len, truncated) in [
            (MAX_EXTERNAL_MESSAGE_BYTES - 1, false),
            (MAX_EXTERNAL_MESSAGE_BYTES, false),
            (MAX_EXTERNAL_MESSAGE_BYTES + 1, true),
        ] {
            let err = ProviderError::external("x".repeat(len), ExternalErrorKind::Other);
            let message = external_message(&err);
            assert!(
                message.len() <= MAX_EXTERNAL_MESSAGE_BYTES,
                "a {len}-byte message must never exceed the cap"
            );
            assert_eq!(
                message.contains("truncated"),
                truncated,
                "a {len}-byte message against a {MAX_EXTERNAL_MESSAGE_BYTES}-byte cap"
            );
        }
    }

    #[test]
    fn truncation_never_splits_a_four_byte_character() {
        // Four-byte characters divide the budget differently from three-byte ones, and an
        // implementation that walked back a fixed number of bytes would pass the three-byte case
        // and split this one. Emoji are the common carrier of them in real diagnostic text.
        let err = ProviderError::external(
            "\u{1f600}".repeat(MAX_EXTERNAL_MESSAGE_BYTES),
            ExternalErrorKind::ServerError,
        );
        let message = external_message(&err);
        assert!(message.len() <= MAX_EXTERNAL_MESSAGE_BYTES);
        assert!(message.contains("truncated"));
        // The real assertion: the surviving prefix is still valid text. A split codepoint would
        // have panicked at the slice, so reaching here with intact characters is the guarantee.
        assert!(message.chars().any(|c| c == '\u{1f600}'));
    }

    #[test]
    fn the_kind_reaches_the_rendered_message() {
        // The shape is diagnostic: a reader of `failed_agents` must be able to tell an auth
        // failure from an outage without the third party having spelled it out in prose.
        let err = ProviderError::external("nope", ExternalErrorKind::Auth);
        assert!(err.to_string().contains("Auth"), "{err}");
    }
    // ---------------------------------------------------------------------
    // Task 14 — the empty-completion error names the budget that cut it.
    // ---------------------------------------------------------------------

    #[test]
    fn the_empty_completion_error_carries_its_own_fix() {
        // A-4. Until `4.0.0` an operator saw "transport" here and went to look at a
        // network that had answered HTTP 200 perfectly. The message has to name the
        // number that cut the completion AND say that the number is theirs to change,
        // or it diagnoses without being actionable.
        let e = ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(crate::provider::FinishReason::Length),
            cap: 16_384,
        };
        let s = e.to_string();
        assert!(s.contains("16384"), "it must name the cap that cut it: {s}");
        assert!(
            s.contains("max_tokens"),
            "and that the cap is configurable: {s}"
        );
        assert!(
            !s.to_lowercase().contains("http"),
            "it is not an HTTP failure, and saying so would send the reader to the wrong place: {s}"
        );
    }

    #[test]
    fn a_genuine_empty_and_a_budget_empty_read_differently() {
        // The two need opposite remedies — raise the budget, or look at the model —
        // so a message that renders them identically has diagnosed nothing.
        let a = ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(crate::provider::FinishReason::Stop),
            cap: 16_384,
        };
        let b = ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(crate::provider::FinishReason::Length),
            cap: 16_384,
        };
        assert_ne!(a.to_string(), b.to_string());
    }

    #[test]
    fn a_contract_failure_can_still_say_which_endpoint_it_happened_on() {
        // The property `3.1.0` spent a milestone establishing: a redacted URL must still name the
        // endpoint that failed. Deleting the synthetic HTTP status took its `body` with it, and
        // one of the cases routed to the replacement is a redirect-policy failure — where WHICH
        // endpoint refused is the entire diagnostic. Review caught it going silently missing.
        let with = ProviderError::ResponseContract {
            reason: ResponseContractCause::RedirectRefused,
            detail: "POST https://api.example.com/v1?key=[REDACTED]: too many redirects".into(),
        };
        let rendered = with.to_string();
        assert!(rendered.contains("api.example.com"), "{rendered}");
        assert!(rendered.contains("redirect"), "{rendered}");

        // And a cause that describes itself adds no punctuation for a detail it does not have.
        let without = ProviderError::ResponseContract {
            reason: ResponseContractCause::NoMessage,
            detail: String::new(),
        };
        assert!(
            !without.to_string().contains("()"),
            "an empty detail must not render as empty parentheses: {without}"
        );
    }

    #[test]
    fn the_shipped_messages_carry_no_space_runs_from_a_joined_source_line() {
        // A run of interior spaces is the fingerprint of a source string that was
        // wrapped across lines and re-joined without the indentation being stripped:
        // the SOURCE reads fine and the RENDERED message does not. These strings reach
        // `failed_agents` and the serialized report — the most-shared, least-inspected
        // channel this crate has — so the defect ships even though nothing fails.
        //
        // Asserted over the rendered text of the variants this milestone added rather
        // than by scanning the source: a scan would have to reproduce Rust's literal
        // rules to avoid flagging ordinary indentation, and a check that is harder to
        // read than the thing it guards is the one that gets deleted.
        let rendered = [
            ProviderError::EmptyCompletion {
                telemetry: crate::provider::CompletionTelemetry::unmeasured()
                    .with_finish(crate::provider::FinishReason::Length),
                cap: 16_384,
            }
            .to_string(),
            ProviderError::NoGeneration {
                done_reason: Some(crate::provider::FinishReason::Load),
            }
            .to_string(),
            ProviderError::ResponseContract {
                reason: ResponseContractCause::NoMessage,
                detail: String::new(),
            }
            .to_string(),
        ];
        for s in rendered {
            assert!(
                !s.contains("   "),
                "a rendered message must not carry a run of spaces: {s:?}"
            );
        }
    }
    /// The detail is BOUNDED, and not merely documented as bounded.
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    #[test]
    fn a_contract_detail_is_capped_at_the_declared_length() {
        let long = "x".repeat(MAX_CONTRACT_DETAIL_CHARS * 4);
        let err = ProviderError::response_contract(ResponseContractCause::RedirectRefused, long);
        let ProviderError::ResponseContract { detail, .. } = &err else {
            panic!("the constructor must build its own variant");
        };
        assert_eq!(detail.chars().count(), MAX_CONTRACT_DETAIL_CHARS);
    }

    /// A shorter detail is kept whole: the cap truncates, it does not pad or normalise.
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    #[test]
    fn a_contract_detail_under_the_cap_is_untouched() {
        let err = ProviderError::response_contract(
            ResponseContractCause::RedirectRefused,
            "redirect refused by policy for https://gw.example.com/v1",
        );
        let ProviderError::ResponseContract { detail, .. } = &err else {
            panic!("the constructor must build its own variant");
        };
        assert_eq!(
            detail,
            "redirect refused by policy for https://gw.example.com/v1"
        );
    }

    /// Truncation lands on a CHARACTER boundary and never panics.
    ///
    /// A composed message can carry a redacted endpoint with non-ASCII in its path, and cutting
    /// by byte offset there is a panic, not a truncation. This crate has already shipped one
    /// release for a slicing bug of exactly that shape.
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    #[test]
    fn a_multi_byte_contract_detail_is_cut_without_panicking() {
        let long = "é".repeat(MAX_CONTRACT_DETAIL_CHARS * 2);
        let err = ProviderError::response_contract(ResponseContractCause::Unreadable, long);
        let ProviderError::ResponseContract { detail, .. } = &err else {
            panic!("the constructor must build its own variant");
        };
        assert_eq!(detail.chars().count(), MAX_CONTRACT_DETAIL_CHARS);
        assert!(detail.chars().all(|c| c == 'é'));
    }

    // ---------------------------------------------------------------------
    // Task 1 (R-11) — a single implementation of marker truncation.
    // ---------------------------------------------------------------------

    #[test]
    fn mark_within_cap_cuts_on_a_char_boundary_and_reserves_the_marker() {
        // Multi-byte on purpose: the historical defect was slicing mid-codepoint.
        let text = "áéíóú".repeat(50);
        let out = mark_within_cap(&text, 20);
        assert!(
            out.len() <= 20,
            "output must fit the cap, got {}",
            out.len()
        );
        assert!(out.ends_with(TRUNCATION_MARKER));
        assert!(text.starts_with(out.trim_end_matches(TRUNCATION_MARKER)));
    }

    #[test]
    fn mark_within_cap_marks_even_when_the_text_fits() {
        // THE HELPER HAS NO EARLY-RETURN, and this test is where that decision is pinned.
        // An earlier version asserted `== text` -- meaning it returned the input
        // intact when it fit-- and that CONTRADICTED the corrected contract: `mark_truncated`
        // needs the marker whether it fits or not, because it marks a PARTIAL read, not a cut
        // by cap. With the early-return inside the helper, that site lost the signal.
        //
        // The three call sites that DO want the intact input keep their own `if`
        // before calling; the helper has ONE single semantics.
        let text = "short";
        let out = mark_within_cap(text, 4096);
        assert_eq!(out, format!("{text}{TRUNCATION_MARKER}"));
        assert!(out.len() <= 4096);
    }

    #[test]
    fn mark_within_cap_survives_a_cap_smaller_than_the_marker() {
        // The helper is NEW and generic: its four call sites today have constants
        // that make this impossible, but the next caller brings its own cap. Subtracting
        // the marker length from a smaller cap would underflow.
        let text = "some long text that will not fit";
        // THE EXPECTED VALUES OF THIS TEST ARE DERIVED FROM THESE EXACT BYTES. Pinned
        // so that changing the marker fails HERE, with an instruction, instead of
        // failing three asserts below with a mystery. NOT loosening them: a bound
        // is what made the old contract vacuous.
        assert_eq!(
            TRUNCATION_MARKER, " … (truncated)",
            "if the marker changes, RECOMPUTE the expected values below -- do not relax them"
        );
        // THAT IS U+2026 HORIZONTAL ELLIPSIS, ONE codepoint of THREE bytes -- not three
        // ASCII dots (error.rs:470, read). The whole arithmetic below depends on it:
        // with "..." the three dots would be three 1-byte chars and a cut at 2 would
        // yield " ." instead of " ". This is also WHY `floor_char_boundary` is
        // load-bearing here rather than decorative.
        let out = mark_within_cap(text, 2);
        // EXACT VALUE, not a bound. `out.len() <= 2` plus `starts_with` satisfies them
        // BOTH " " AND "" -- meaning the test passed with the correct implementation
        // and with the wrong one, and could not catch the arithmetic error that a version
        // earlier of this contract had written.
        //
        // MEASURED on the real marker " … (truncated)" (error.rs:470): byte 0 is a
        // space and bytes 1..4 are the SINGLE codepoint U+2026, so `floor_char_boundary(2)`
        // cannot cut inside it, gives 1, and the result is
        // ONE SPACE. Empty only with cap == 0.
        assert_eq!(
            out, " ",
            "cap=2 cuts the `...` in half: only the space survives"
        );
        // The marker trimming also goes through `floor_char_boundary`: a
        // raw `&TRUNCATION_MARKER[..cap]` PANICS, which is the same class of byte-index cut
        // that already cost a release to this project.
    }

    #[test]
    fn mark_within_cap_at_exactly_the_marker_length() {
        // THE boundary: one byte less falls into the case above, one more leaves room for
        // content. Here the budget for text is exactly zero.
        let out = mark_within_cap("some text", TRUNCATION_MARKER.len());
        assert_eq!(out, TRUNCATION_MARKER);
    }

    #[test]
    fn mark_within_cap_returns_empty_for_a_zero_cap() {
        assert_eq!(mark_within_cap("anything", 0), "");
    }

    #[test]
    fn mark_within_cap_marks_an_empty_input_too() {
        // THERE IS NO EMPTY-INPUT CARVE-OUT, and this is the correction of a defect that
        // a previous round of this plan introduced. It said that "" should come out "" without
        // marker -- "nothing to truncate" -- and that CHANGES THE OUTPUT of `mark_truncated`:
        // today, with budget 8176 and a cut of 0, it returns the marker. VERIFIED against
        // the tree, not reasoned.
        //
        // And Task 1 is a REFACTOR whose verification is "the suite stays green", which CANNOT
        // see that change unless there is a test for empty partial body. A
        // output change invisible to its own verification bucket is the worst
        // form of this defect.
        //
        // The other THREE sites are not affected: each keeps its own
        // `if len <= cap { return the input untouched }` -- `ProviderError::external`,
        // `compose_transport_message` and `truncate_diagnostic` -- so an empty input never
        // reaches the helper. Named rather than located: a function name survives an edit,
        // a line offset does not.
        assert_eq!(mark_within_cap("", 4096), TRUNCATION_MARKER);
    }

    // -- Step 4: the three boundary cases the helper's own tests above do not pivot on --

    #[test]
    fn mark_within_cap_at_budget_minus_one_stays_uncut() {
        // Pivot is `budget = cap - TRUNCATION_MARKER.len()`, NOT `cap`: with no early-return,
        // a text of length `budget - 1` is one byte SHORT OF THE BUDGET the marker reserves,
        // not "one byte from the cap" -- so it survives whole and the output lands at
        // `cap - 1`, not `cap`.
        let cap = 50;
        let budget = cap - TRUNCATION_MARKER.len();
        let text = "x".repeat(budget - 1);
        let out = mark_within_cap(&text, cap);
        assert_eq!(out, format!("{text}{TRUNCATION_MARKER}"), "must not be cut");
        assert_eq!(out.len(), cap - 1);
    }

    #[test]
    fn mark_within_cap_at_the_budget_stays_uncut() {
        // Exactly at the budget: still no cut, and the output now lands at `cap` exactly.
        let cap = 50;
        let budget = cap - TRUNCATION_MARKER.len();
        let text = "x".repeat(budget);
        let out = mark_within_cap(&text, cap);
        assert_eq!(out, format!("{text}{TRUNCATION_MARKER}"), "must not be cut");
        assert_eq!(out.len(), cap);
    }

    #[test]
    fn mark_within_cap_one_over_the_budget_cuts_by_one_byte() {
        // One byte past the budget is where the cut finally starts, one byte at a time --
        // not at `cap`, which the two tests above already occupy without triggering it.
        let cap = 50;
        let budget = cap - TRUNCATION_MARKER.len();
        let text = "x".repeat(budget + 1);
        let out = mark_within_cap(&text, cap);
        assert_eq!(
            out,
            format!("{}{TRUNCATION_MARKER}", &text[..budget]),
            "must be cut by exactly one byte"
        );
        assert_eq!(out.len(), cap);
    }

    // -- Step 4: the call-site test observable only from error.rs's own guard --

    #[test]
    fn an_empty_external_message_is_kept_empty() {
        // The call site's OWN guard decides this, not the helper: `external` keeps its
        // `if raw.len() <= MAX_EXTERNAL_MESSAGE_BYTES` before ever calling `mark_within_cap`,
        // so an empty message never reaches the helper and comes back untouched -- unlike
        // `mark_truncated`, which has no such guard and would mark even this.
        let err = ProviderError::external("", ExternalErrorKind::Other);
        assert_eq!(external_message(&err), "");
        assert!(!err.to_string().contains("truncated"));
    }

    // ---- the partial run carried by the errors that cut a run short ----

    use crate::rotation::Lineage;
    use crate::schema::AgentName;

    #[test]
    fn with_partial_fills_the_variants_that_carry_one_and_leaves_the_rest_alone() {
        let mut partial = PartialRun::default();
        partial.not_dispatched.insert(AgentName::Melchior);
        // `with_partial` leaves the counts alone
        let down = MagiError::EndpointDown {
            lineages: Vec::new(),
            succeeded: 1,
            required: 3,
            partial: Box::default(),
        }
        .with_partial(partial.clone());
        assert!(matches!(
            down,
            MagiError::EndpointDown { succeeded: 1, required: 3, partial: ref p, .. } if **p == partial
        ));
        let defect = MagiError::CrateDefect {
            observation: "o".into(),
            hypothesis: "h",
            agent: AgentName::Caspar,
            model: "m".into(),
            joined_before_abort: Vec::new(),
            partial: Box::default(),
        }
        .with_partial(partial.clone());
        assert!(matches!(defect, MagiError::CrateDefect { partial: ref p, .. } if **p == partial));
        let short = MagiError::InsufficientAgents {
            succeeded: 0,
            required: 2,
            partial: Box::default(),
        }
        .with_partial(partial.clone());
        assert!(
            matches!(short, MagiError::InsufficientAgents { partial: ref p, .. } if **p == partial)
        );
        let other = MagiError::InvalidInput { reason: "r".into() }.with_partial(partial);
        assert!(
            matches!(other, MagiError::InvalidInput { .. }),
            "any other variant comes back untouched"
        );
    }

    #[test]
    fn with_partial_also_fills_account_refused() {
        let mut partial = PartialRun::default();
        partial.not_dispatched.insert(AgentName::Caspar);
        // the literal names the five fields of the final shape.
        let err = MagiError::AccountRefused {
            endpoints: vec!["https://a.example:443".to_string()],
            lineages: vec![],
            succeeded: 0,
            required: 2,
            partial: Box::default(),
        }
        .with_partial(partial.clone());
        assert!(matches!(err, MagiError::AccountRefused { partial: ref p, .. } if **p == partial));
    }

    #[test]
    fn endpoint_down_and_crate_defect_display_is_unchanged_by_the_partial_run() {
        let mut partial = PartialRun::default();
        partial.not_dispatched.insert(AgentName::Balthasar);
        // the counts stay out of the text too
        let down = MagiError::EndpointDown {
            lineages: vec![Lineage::from("a")],
            succeeded: 1,
            required: 2,
            partial: Box::new(partial.clone()),
        };
        assert_eq!(down.to_string(), "endpoint down: no lineage reachable (a)");
        let defect = MagiError::CrateDefect {
            observation: "obs".into(),
            hypothesis: "hyp",
            agent: AgentName::Caspar,
            model: "m".into(),
            joined_before_abort: Vec::new(),
            partial: Box::new(partial),
        };
        assert_eq!(
            defect.to_string(),
            "defect in magi-core, run aborted: obs; hyp (agent Caspar, model m)"
        );
    }

    #[test]
    fn insufficient_agents_display_is_unchanged_by_the_partial_run() {
        let mut partial = PartialRun::default();
        partial.not_dispatched.insert(AgentName::Balthasar);
        let err = MagiError::InsufficientAgents {
            succeeded: 0,
            required: 2,
            partial: Box::new(partial),
        };
        assert_eq!(
            err.to_string(),
            "insufficient agents: 0 succeeded, 2 required"
        );
    }

    #[test]
    fn a_partial_run_serializes_its_undispatched_seats_in_lowercase() {
        let mut partial = PartialRun::default();
        partial.not_dispatched.insert(AgentName::Melchior);
        partial.not_dispatched.insert(AgentName::Balthasar);
        let json = serde_json::to_value(&partial).unwrap();
        assert_eq!(
            json["not_dispatched"],
            serde_json::json!(["balthasar", "melchior"])
        );
    }

    /// Every struct-like variant of `ProviderError` is pinned by a `compile_fail,E0639` doctest in
    /// this file that names it. A variant added without one could lose its `#[non_exhaustive]`
    /// with nothing turning red, because rustdoc only runs the doctests that exist. `lines()`
    /// drops a trailing `\r`, so the scan does not depend on the checkout's line endings.
    #[test]
    fn every_struct_variant_of_provider_error_has_a_compile_fail_doctest() {
        const SOURCE: &str = include_str!("error.rs");
        let mut variants = Vec::new();
        let mut in_enum = false;
        for line in SOURCE.lines() {
            if line.starts_with("pub enum ProviderError {") {
                in_enum = true;
            } else if in_enum && line.starts_with('}') {
                break;
            } else if in_enum
                // `split_once`, not `strip_suffix(" {")`: rustfmt puts a short variant on one line
                // (`    InvalidConfig { message: String },`) and that line must count too.
                && let Some((name, _)) = line.strip_prefix("    ").and_then(|l| l.split_once(" {"))
                && name.starts_with(|c: char| c.is_ascii_uppercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric())
            {
                variants.push(name.to_owned());
            }
        }
        let mut doctests: Vec<String> = Vec::new();
        let mut current: Option<String> = None;
        for line in SOURCE.lines() {
            let Some(text) = line.trim_start().strip_prefix("///").map(str::trim_start) else {
                continue;
            };
            if let Some(body) = current.as_mut() {
                if text.starts_with("```") {
                    doctests.push(std::mem::take(body));
                    current = None;
                } else {
                    body.push_str(text);
                    body.push('\n');
                }
            } else if text.starts_with("```compile_fail,E0639") {
                current = Some(String::new());
            }
        }
        // An enum header that moved finds no variant; that must not read as "all covered".
        assert!(
            variants.len() >= 11,
            "found {} struct-like variants: the enum header moved",
            variants.len()
        );
        let missing: Vec<&String> = variants
            .iter()
            .filter(|v| {
                !doctests
                    .iter()
                    .any(|d| d.contains(&format!("ProviderError::{v} {{")))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "struct-like ProviderError variants with no compile_fail,E0639 doctest: {missing:?}"
        );
    }
}
