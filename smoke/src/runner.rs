// Author: Julian Bolivar
// Version: 4.2.0
// Date: 2026-09-21

//! The shared-run executor, and the contract between runs and scenarios.
//!
//! **One run, many assertions.** Runs are the expensive thing here — each one
//! calls `analyze()` against a real backend — so scenarios do not each get their
//! own. A handful of runs execute once, and every scenario READS one of them.
//!
//! That is cheap only if it is also honest, which is what [`RunContext`] is for:
//! an assertion sees everything a run produced and nothing it did not, and has
//! no way to reach the network on its own.
//!
//! # Two of this task's specified tests live elsewhere, deliberately
//!
//! The plan lists five tests here, two of which assert over a `render_rows`
//! function that renders the results TABLE. That function belongs to the
//! reporting layer, not to the executor, and building it here would have put the
//! table in two places. They are implemented with the report module instead; a
//! reader looking for them here has not found a regression.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::alias::magi_core::consensus::ConsensusConfig;
use crate::alias::magi_core::error::{MagiError, ProviderError};
use crate::alias::magi_core::orchestrator::{
    DispatchMode, Magi, MagiBuilder, MagiConfig, SerialOrder,
};
use crate::alias::magi_core::prompts;
use crate::alias::magi_core::provider::{
    CompletionConfig, CompletionTelemetry, LlmProvider, ReasoningControl, RetryConfig,
    DEFAULT_CLIENT_TIMEOUT,
};
use crate::alias::magi_core::providers::ollama::OllamaProvider;
use crate::alias::magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};
use crate::alias::magi_core::reporting::MagiReport;
use crate::alias::magi_core::rotation::{FallbackPool, Lineage, DEFAULT_PREFLIGHT_TIMEOUT};
use crate::alias::magi_core::schema::{AgentName, Mode};
use crate::config::{Config, Fallback, RunId, Seat};
use crate::external;
use crate::outcome::{run_catching, RunOutcome, ScenarioState};
use crate::payload::{self, Payload, PayloadError};
use crate::proxy::{Injection, RequestRecord, SpyProxy};

/// How long a reader of the proxy's records waits, after `analyze()` returned, for the last
/// record to land.
///
/// It does not bound the completion, which has already ended for the client. What may still be
/// pending is the proxy seeing the end of a body the client already read in full, so the value
/// is slack over that, not over the length of a completion, and is not derived from the run's
/// budget.
///
/// What running short costs: [`SpyProxy::settle`] returns `false`, the runner marks the run
/// `proxy_degraded` and `records_unsettled`, and its scenarios SKIP — exit 2, inconclusive,
/// re-run — never PASS and never FAIL. A certifying run needs PASS, so a false SKIP cannot pass
/// for green. If a real run skips for this reason, record it and raise it before touching the
/// value.
const RECORD_SETTLE_TIMEOUT: Duration = Duration::from_secs(5);

/// One assertion's result, with the sentence it was asserting.
///
/// A scenario returns a **vector** of these rather than a single state: one of
/// them has four, and collapsing four into one state would make a red row unable
/// to say WHICH property failed — the one thing that row exists to distinguish.
#[derive(Debug, Clone)]
pub struct Assertion {
    /// The property, written as a sentence a reader can check against the code.
    pub name: &'static str,
    /// Whether it held, could not be tested, or was out of scope.
    pub state: ScenarioState,
    /// What a failing assertion saw, so a red row can be attributed. Only
    /// [`assert_that_with`] fills it, and only on a failure; `None` everywhere else.
    pub detail: Option<String>,
}

impl Assertion {
    /// The assertion could not be tested, and says why.
    ///
    /// # Parameters
    ///
    /// * `name` — the property that went untested.
    /// * `reason` — what prevented it, in terms an operator can act on.
    pub fn skip(name: &'static str, reason: impl Into<String>) -> Self {
        Assertion {
            name,
            state: ScenarioState::Skip(reason.into()),
            detail: None,
        }
    }

    /// This invocation never asked the question.
    ///
    /// # The line between this and [`Assertion::skip`], which decides the exit code
    ///
    /// `Skip` means *I tried and could not test* — exit 2, a fault of ours that
    /// somebody should look at. `OutOfScope` means *this run was not asked to*
    /// — exit 0, nothing to look at.
    ///
    /// Four scenarios here assert what happens when a preflight STAGE fails, and
    /// one asserts what the feature matrix does; none of those events occurs
    /// unless the invocation induces it. Reporting them as `Skip` made every
    /// healthy run exit 2 over faults that did not happen, which meant exit 0
    /// was unreachable by construction and "the harness is green" could not be
    /// demonstrated by running it.
    ///
    /// **It carries no reason, and `Skip` does, deliberately.** A skip's reason
    /// is the only field an operator can act on and it differs every time; an
    /// out-of-scope row always says the same thing — this invocation did not ask
    /// — so a per-call string would be ceremony that can drift from the truth.
    ///
    /// # Parameters
    ///
    /// * `name` — the property this run was not asked to check.
    pub fn out_of_scope(name: &'static str) -> Self {
        Assertion {
            name,
            state: ScenarioState::OutOfScope,
            detail: None,
        }
    }
}

/// Builds a `Pass`/`Fail` assertion from a condition.
///
/// There is deliberately no `From<bool>` anywhere near this: naming the property
/// at the call site is what makes a red row readable.
///
/// # Parameters
///
/// * `name` — the property being asserted.
/// * `held` — whether it held.
pub fn assert_that(name: &'static str, held: bool) -> Assertion {
    Assertion {
        name,
        state: if held {
            ScenarioState::Pass
        } else {
            ScenarioState::Fail
        },
        detail: None,
    }
}

/// Like [`assert_that`], but a failure carries what it saw.
///
/// # Parameters
///
/// * `name` — the property being asserted.
/// * `held` — whether it held.
/// * `detail` — renders the evidence; called only when `held` is false.
pub fn assert_that_with(
    name: &'static str,
    held: bool,
    detail: impl FnOnce() -> String,
) -> Assertion {
    let mut assertion = assert_that(name, held);
    if !held {
        assertion.detail = Some(detail());
    }
    assertion
}

/// Which of the two things a typed failure from `analyze()` can mean.
///
/// The distinction exists because both arrive as an `Err` from the same call and
/// only the variant tells them apart: the crate breaking is a verdict about the
/// crate, while the crate reporting that its backend died is the crate working.
/// Collapsing them costs an exit code in one direction or the other, and both
/// directions have already been paid for once — see
/// `scenarios::e1`'s `analyze_produced_a_report`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    /// The crate's own logic produced the failure. A verdict, exit 1.
    CrateFailure,
    /// The crate correctly REPORTED a failure of the environment around it —
    /// no reachable endpoint, or too few seats left standing. Not a verdict.
    Environment,
}

/// The time budget as the crate SHIPS it, plus what it derives to.
///
/// Not "as this session configured it": `worst_case_per_seat` comes from the built trio, but the
/// rest are read from `MagiConfig::default()`, `RetryConfig::default()` and the standalone
/// `DEFAULT_CLIENT_TIMEOUT`. Saying otherwise
/// would promise something the code does not do.
///
/// # Why a struct and not seven fields on `RunContext`
///
/// They are one subject read together by one axis's scenarios, and seven separate fields would
/// have to be threaded through every context literal individually.
///
/// # Why the names differ from the crate's
///
/// `rotations_configured` is what the trio these `Timings` were read FROM has in its pool — zero,
/// because `shipped_timings` builds its own poolless trio against the external stub. It is NOT a
/// claim about the harness in general: `build_magi_against` does register the configured
/// fallbacks for the runs that talk to a backend. The crate's own count lives on the fallback
/// POOL rather than on `MagiConfig`, so naming this field after the crate's would claim it reads
/// one it does not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timings {
    /// `Magi::worst_case_per_seat()` for the trio this session built.
    pub worst_case_per_seat: Duration,
    /// Rotation candidates THIS harness put in the pool.
    pub rotations_configured: u32,
    /// Whether the corrective schema retry is on, which doubles the calls per model.
    pub schema_retry: bool,
    /// The per-agent ceiling the crate SHIPS (`MagiConfig::default().timeout`), not one this
    /// session set — `timings_of` reads it from the defaults.
    pub agent_ceiling: Duration,
    /// The three values the chain-vs-ceiling arithmetic needs. Two are `RetryConfig` fields;
    /// `retry_client_timeout` is NOT — `client_timeout` belongs to each provider's HTTP client
    /// and is read from the standalone `DEFAULT_CLIENT_TIMEOUT`. That invisibility from
    /// `RetryConfig` is the premise the crate's own budget-window guard rests on, so naming it a
    /// field here would contradict the thing this milestone is built around.
    pub retry_client_timeout: Duration,
    /// How many retries a limited class gets.
    pub retry_limited_max: u32,
    /// The flat backoff between two attempts of a limited class.
    pub retry_base_delay: Duration,
}

/// What ONE direct completion left behind: the cap the request carried and the
/// crate's own reading of what came back.
///
/// Read from the product's telemetry, never from the wire. A run that asks one
/// provider for one completion cannot leave a `MagiReport` — a report is what
/// `analyze()` builds from a trio — so the telemetry travels here instead,
/// **the same type** `MagiReport.completions` records per attempt. It is filled
/// from a successful completion and from the crate's own empty-completion
/// classification alike: a completion cut to nothing is still a measured cut,
/// and the classification carries the whole telemetry precisely so that it is.
#[derive(Debug, Clone)]
pub struct CompletionEvidence {
    /// The output budget the request carried — what the run asked for.
    pub cap: u32,
    /// What the crate measured about the answer.
    pub telemetry: CompletionTelemetry,
}

/// What the invalid-key run read off the crate's typed error: by VARIANT, never by text.
///
/// The harness cannot build the error variants it reads (they are `#[non_exhaustive]`), so it
/// keeps its own plain record of what each one said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RefusalReading {
    /// Whether the error is `MagiError::AccountRefused`.
    pub refused: bool,
    /// The redacted endpoints that variant names; empty for any other.
    pub endpoints: Vec<String>,
    /// The per-seat causes the error carries, in seat order.
    pub causes: Vec<String>,
    /// How many seats the error says were never dispatched.
    pub not_dispatched: usize,
    /// The endpoint the run configured its providers with, rendered as the error renders it.
    pub configured_endpoint: Option<String>,
}

/// Why the invalid-key run did not ask the vendor its question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VendorProbeBlock {
    /// The credential-free probe got no HTTP answer; carries the transport error text.
    NoAnswer(String),
    /// The credential-free probe got a server error; carries the status.
    ServerError(u16),
}

/// What a scenario gets to look at: everything a run produced, and NOTHING it
/// did not.
///
/// An assertion cannot reach the network on its own, which is what makes "one
/// run, many assertions" cheap AND honest.
pub struct RunContext<'a> {
    /// Which shared run fed this assertion.
    pub run: RunId,
    /// The body the LIVE backend returned to a deliberately malformed request.
    ///
    /// `None` when the probe did not run — under `--no-backend`, or when the request could not
    /// be sent. A scenario reading it SKIPS in that case: a probe that did not run says nothing
    /// about whether the footprint still matches.
    pub erosion_probe_body: Option<&'a [u8]>,
    /// The status that came with it, kept beside the body for the same reason the transparency
    /// probe keeps its own: half a probe compares against a term that is not there.
    pub erosion_probe_status: Option<u16>,
    /// `None` when the run produced no report. Read it TOGETHER with `error`
    /// and `error_class`: `None` + `Some(error)` is a typed failure, whose
    /// CLASS decides whether it is a verdict about the crate (FAIL) or the
    /// crate correctly reporting its environment (SKIP); `None` + `None` is a
    /// run that never happened (SKIP).
    ///
    /// **The split is implemented, not merely described.** It states the exit
    /// code a scenario must produce, and three scenarios skipped both cases —
    /// so the crate failing in a typed way, which is what this harness came to
    /// find, left with exit 2, "a fault of ours". `scenarios::e1`'s
    /// `analyze_produced_a_report` is the shared implementation, and it explains
    /// why the verdict rides as its own row instead of turning the property
    /// assertions red: [`ScenarioState::Fail`] carries no text, and the error is
    /// the only thing an operator can act on.
    pub report: Option<&'a MagiReport>,
    /// A typed failure from `analyze()`, rendered.
    ///
    /// **Only ever the crate's**, by the time a scenario reads it.
    /// `main::evaluate` intercepts every other reason a report can be absent
    /// before the assertion runs — a run that could not START becomes a skip
    /// naming our own configuration fault, a run out of time becomes a TIME
    /// row, and either panic outcome carries no error at all. Without that
    /// interception this field was ambiguous, and a configuration fault was
    /// once read as though `analyze()` had returned it.
    pub error: Option<&'a str>,
    /// How `error` must be READ. `Some` exactly when `error` is.
    pub error_class: Option<ErrorClass>,
    /// `true` exactly when `error` is the crate's `MagiError::EndpointDown` — the one
    /// typed abort a scenario asserts BY VARIANT.
    ///
    /// `error_class` says how to read the error and deliberately not which environment
    /// failure it was: until the endpoint scenarios, no reader needed to tell
    /// `EndpointDown` from `InsufficientAgents`, and both are read the same way. `S-R5b`
    /// does need to — a regression that stopped aborting early would wait every seat out
    /// and leave with `InsufficientAgents`, which is `Environment` too. Derived from the
    /// same `MagiError` as `error`, where it still exists as a type, never from the
    /// rendered text.
    pub reported_endpoint_down: bool,
    /// What the invalid-key run read off its typed failure, by variant and never by text.
    /// `Some` only on that run, and only when `analyze()` returned an error.
    pub account_refusal: Option<&'a RefusalReading>,
    /// Why the invalid-key run did not ask its question: the vendor never answered a
    /// credential-free probe, or answered it with a server error. `Some` only on that run.
    pub vendor_probe_blocked: Option<&'a VendorProbeBlock>,
    /// Everything the proxy saw on the wire during THIS run.
    pub records: &'a [RequestRecord],
    /// Whether the PROXY is degraded — a latch, not a fact about this run.
    ///
    /// It sits beside `records`, which IS windowed to this run, and the asymmetry is
    /// deliberate rather than an oversight. Degradation is set when a lock is found poisoned,
    /// and a poisoned lock never heals: once any run trips it, every later run really is
    /// served by a proxy whose own bookkeeping cannot be trusted. Windowing it per run would
    /// report `false` for run 3 while run 3 was genuinely being served by a broken spy.
    ///
    /// So the value is right and the NAME reads wrong: it says "this run degraded" where it
    /// means "the proxy has been degraded since some run at or before this one". A reader
    /// attributing it to the run in hand would be looking for a fault in the wrong place.
    ///
    /// One input IS about this run: it also turns true when this run's records did not settle
    /// within [`RECORD_SETTLE_TIMEOUT`], so every scenario that already skips on a degraded
    /// proxy skips on unsettled records too. That part does not latch; `records_unsettled`
    /// says which of the two causes it was.
    pub proxy_degraded: bool,
    /// Whether a proxy record was still unresolved when [`RECORD_SETTLE_TIMEOUT`] ran out.
    ///
    /// `proxy_degraded` also turns true in that case, so every scenario already reading it
    /// skips; this field keeps the CAUSE, so a scenario can say why its records are not
    /// evidence instead of blaming a degraded proxy.
    pub records_unsettled: bool,
    /// `Some` only when the run hit its time cap: the cap itself, so a reader
    /// can tell a TIME failure from an assertion failure and knows which number
    /// to raise. Never an overrun — the run was cut, so no overrun was measured.
    pub budget_exceeded: Option<Duration>,
    /// The response to the DIRECT half of the transparency probe — the term of
    /// comparison. `None` on every run but the one that primed it.
    pub direct_probe_body: Option<&'a [u8]>,
    /// The HTTP STATUS the direct half got back, the second term of comparison.
    ///
    /// It travels beside the body because transparency is a claim about both:
    /// a proxy that relayed the right bytes under a different status would have
    /// satisfied a body-only comparison while changing what the crate sees.
    pub direct_probe_status: Option<u16>,
    /// The record of the probe request that went THROUGH the proxy.
    ///
    /// It travels separately rather than inside `records` because the probe runs
    /// BEFORE the first run — before the first `mark()` — so `records_since`
    /// never contains it. A scenario looking for it there would have searched a
    /// slice where, by construction, it cannot be.
    pub probe_record: Option<&'a RequestRecord>,
    /// The EXACT body the probe sent, so the comparison is like with like
    /// instead of a guess at what the crate's own probe puts on the wire.
    pub probe_sent_body: Option<&'a str>,
    /// WHICH agent was injected during this run, when one was.
    ///
    /// A scenario needs it to assert that the seat that failed is the one that
    /// was asked to fail — "some seat failed" would also pass if the failure
    /// were real.
    pub injected_agent: Option<AgentName>,
    /// `(feature combination, what happened)` for the four combinations. `None`
    /// unless the feature matrix was built, in which case the scenario that
    /// reads it SKIPs naming the flag — never passes.
    pub build_matrix: Option<&'a [(String, BuildOutcome)]>,
    /// `git status` as it stood BEFORE any run started.
    ///
    /// The no-trace scenario needs a baseline, not an absolute: asserting the
    /// tree is clean blames the harness for whatever was already uncommitted —
    /// an operator running it over work in progress would get a red naming the
    /// harness for their own edits. What the scenario can honestly claim is that
    /// it added nothing.
    pub repo_status_before: Option<&'a str>,
    /// The time budget as the crate SHIPS it, and what it derives to.
    ///
    /// `None` when nothing built a trio — under `--no-backend` the session still constructs one
    /// to read these off it, so the axis-F scenarios, which are all construction properties, do
    /// run there. A scenario reading `None` SKIPS: with no trio there is nothing to read.
    pub timings: Option<Timings>,
    /// What a single-completion run measured. `Some` only for the runs that ask one provider
    /// for one completion instead of running a trio; `None` beside a `report` for every
    /// other run, and `None` beside an `error` when the completion failed before anything
    /// could be measured.
    pub completion: Option<&'a CompletionEvidence>,
}

impl RunContext<'static> {
    /// A context in which NOTHING was observed, for tests that set one field and read one
    /// assertion.
    ///
    /// Lives beside the type rather than inside one scenario module's test block: it started
    /// private to `scenarios::e1`, and the moment a second scenario module needed it the choice
    /// was to hoist it or to copy a fifteen-field literal — and a copied fixture is how two test
    /// suites start disagreeing about what "nothing observed" means.
    ///
    /// # Parameters
    ///
    /// * `run` — which shared run the context claims to describe.
    #[cfg(test)]
    pub(crate) fn blank(run: RunId) -> Self {
        Self {
            run,
            report: None,
            erosion_probe_body: None,
            erosion_probe_status: None,
            error: None,
            error_class: None,
            reported_endpoint_down: false,
            account_refusal: None,
            vendor_probe_blocked: None,
            records: &[],
            proxy_degraded: false,
            records_unsettled: false,
            budget_exceeded: None,
            direct_probe_body: None,
            direct_probe_status: None,
            probe_record: None,
            probe_sent_body: None,
            injected_agent: None,
            build_matrix: None,
            repo_status_before: None,
            timings: None,
            completion: None,
        }
    }
}

/// Where a scenario's assertion reads from.
///
/// **Not every scenario is a run.** Some fire during the preflight and some span
/// the whole session, so forcing them into a run id is what got them
/// mis-assigned twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Reads one shared run.
    Run(RunId),
    /// Reads the preflight's own outcome.
    Preflight,
    /// Reads the WHOLE session, after every run finished.
    Session,
    /// Reads the FEATURE MATRIX, not a run. Its property is a `compile_error!`,
    /// so there is no binary to observe it from — a scenario that runs has
    /// already compiled.
    Build,
}

/// Whether a scenario needs a live backend.
///
/// There is no default: a scenario with no tag is one nobody classified, and
/// under `--no-backend` it would be silently included or silently dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendNeed {
    /// Cannot run without a live backend.
    Required,
    /// Runs with no backend at all.
    None,
}

/// What one feature combination's `cargo check` did.
///
/// **Three states, not two.** A build that FAILED is data — the scenario
/// reading the matrix needs two combinations to fail. A `cargo` that could not
/// be SPAWNED is not data at all, and recording it as "did not build" let a
/// missing toolchain be reported as a verdict about the crate: exit 1 for a
/// fault of ours, which is the one confusion this harness exists to eliminate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildOutcome {
    /// `cargo check` ran and succeeded.
    Built,
    /// `cargo check` ran and rejected the combination. This is the expected
    /// answer for the two combinations that must not compile.
    DidNotBuild,
    /// `cargo` could not be run at all, so nothing was learned either way.
    CouldNotRun,
}

/// One scenario: an id, where it reads from, and what it asserts.
pub struct Scenario {
    /// Stable identifier, printed with every assertion it produces.
    pub id: &'static str,
    /// Where the assertion reads from.
    pub source: Source,
    /// Whether it needs a live backend.
    ///
    /// **Not an `Option`.** It was one, with all twelve scenarios writing
    /// `Some(..)`, so the `None` layer had no consumer and the "no default, on
    /// purpose" it was meant to express was a runtime assertion over a case
    /// nothing produced. Making the field mandatory says the same thing at
    /// compile time, which is strictly stronger.
    pub backend_tag: BackendNeed,
    /// Returns a VECTOR of assertions, never a single state.
    pub assert_fn: fn(&RunContext<'_>) -> Vec<Assertion>,
}

/// Which provider backs a run's seats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    /// The normal path: one `OllamaProvider` per seat, pointed at the proxy.
    Ollama,
    /// The outside implementation in `external.rs`. Used by the run whose
    /// failure comes from the provider rather than from the wire.
    ExternalStub,
    /// A genuinely HETEROGENEOUS trio: every seat but the last on `OllamaProvider`, the last on
    /// `OpenAiCompatibleProvider`.
    ///
    /// The property it exists for cannot be observed any other way. The reasoning control is set
    /// ONCE, for the whole run, and one of these providers can honour it while the other cannot
    /// — so a homogeneous trio can only ever show one half of the contract. Two runs would not
    /// do either: what must hold is that the two coexist in the SAME run without breaking it.
    Mixed,
    /// No trio at all: ONE `OpenAiCompatibleProvider` speaking the given dialect, asked for ONE
    /// completion directly through the crate's public `complete()`.
    ///
    /// The property it exists for is per completion, not per trio — which spelling of the
    /// output cap the request carries, and what the backend does with it — and a trio cannot
    /// carry it: the builder always dispatches three mages, a cap low enough to cut every
    /// answer leaves no verdict for any of them, and `analyze()` then returns
    /// `InsufficientAgents` with the completion telemetry gone. One direct completion keeps
    /// the telemetry, costs a third of the prompt and none of the corrective retries.
    SingleCompletion(Dialect),
    /// No trio either: ONE `OllamaProvider` speaking the NATIVE wire, asked for ONE completion
    /// directly, with the run's own [`RunSpec::reasoning`] on the wire.
    ///
    /// The property `S-EE8` and `S-EE10` read is per completion, on the native path
    /// specifically: whether a given model actually honours `think:false` / `think:true`, which
    /// [`ReasoningState::Unsupported`](crate::alias::magi_core::provider::ReasoningState) exists
    /// to declare when it does not. The OpenAI-compatible wire cannot exercise this — it speaks
    /// a different spelling of the control — so this variant, and the model it runs against,
    /// are fixed on the [`RunSpec`] rather than read from the configured seats: the property is
    /// per MODEL, not per profile.
    SingleCompletionNative,
    /// The trio pointed straight at the vendor's OpenAI-compatible endpoint with a key that is
    /// invalid on purpose; built by [`build_invalid_key_magi`], never by the proxy-bound
    /// builder.
    RemoteInvalidKey,
}

/// One shared run's configuration.
pub struct RunSpec {
    /// Which run this is.
    pub id: RunId,
    /// The seats to build the trio from.
    pub seats: Vec<Seat>,
    /// The content to analyse.
    pub payload: Payload,
    /// What injection the proxy applies DURING this run.
    ///
    /// Without this field there is no path at all between a run's configuration
    /// and the proxy: the rotation and degradation scenarios need a specific
    /// model to fail, and nothing was telling the proxy so.
    pub injection: Option<Injection>,
    /// The rotation candidates available to every seat during this run.
    pub fallbacks: Vec<Fallback>,
    /// Which provider backs the seats.
    pub providers: ProviderKind,
    /// What this run asks the backend to do with its reasoning channel.
    ///
    /// Per RUN and not per harness, because the property worth measuring is a COMPARISON: the
    /// same payload against the same model converges with the channel off and burns its whole
    /// budget with it on. A single global setting could only ever show one side of that.
    pub reasoning: ReasoningControl,
    /// Whether this run asks for the reasoning trace's TEXT, not just its length.
    ///
    /// Per RUN for the same reason as [`RunSpec::reasoning`]: the property is a COMPARISON
    /// — with the flag off the report carries the length alone, with it on it carries both
    /// — and a single global setting shows one side of that and calls it certified.
    pub trace: bool,
    /// How the crate dispatches this run's seats: all at once, or one after another.
    pub dispatch: DispatchMode,
}

/// Everything one shared run produced.
pub struct RunResult {
    /// Which run this was.
    pub run: RunId,
    /// How it ended.
    pub outcome: RunOutcome,
    /// The report, when the run produced one.
    pub report: Option<MagiReport>,
    /// A typed failure from `analyze()`.
    ///
    /// **`report: None` alone is ambiguous** — it cannot distinguish "the crate
    /// failed in a typed way" (FAIL) from "the run never happened" (SKIP), and
    /// collapsing those two buries crate defects under a SKIP nobody reads.
    pub error: Option<String>,
    /// How `error` must be read. `Some` exactly when `error` is, and derived
    /// from the SAME failure, so the two cannot disagree about one run.
    pub error_class: Option<ErrorClass>,
    /// `true` exactly when `error` is `MagiError::EndpointDown`, derived from the same
    /// failure as the two fields above — see [`RunContext::reported_endpoint_down`].
    pub reported_endpoint_down: bool,
    /// What the invalid-key run read off its typed failure — see
    /// [`RunContext::account_refusal`].
    pub account_refusal: Option<RefusalReading>,
    /// Why the invalid-key run never asked its question — see
    /// [`RunContext::vendor_probe_blocked`].
    pub vendor_probe_blocked: Option<VendorProbeBlock>,
    /// Everything the proxy saw during this run.
    pub records: Vec<RequestRecord>,
    /// Whether the PROXY is degraded — a latch, not a fact about this run.
    ///
    /// It sits beside `records`, which IS windowed to this run, and the asymmetry is
    /// deliberate rather than an oversight. Degradation is set when a lock is found poisoned,
    /// and a poisoned lock never heals: once any run trips it, every later run really is
    /// served by a proxy whose own bookkeeping cannot be trusted. Windowing it per run would
    /// report `false` for run 3 while run 3 was genuinely being served by a broken spy.
    ///
    /// So the value is right and the NAME reads wrong: it says "this run degraded" where it
    /// means "the proxy has been degraded since some run at or before this one". A reader
    /// attributing it to the run in hand would be looking for a fault in the wrong place.
    ///
    /// One input IS about this run: it also turns true when this run's records did not settle
    /// within [`RECORD_SETTLE_TIMEOUT`], so every scenario that already skips on a degraded
    /// proxy skips on unsettled records too. That part does not latch; `records_unsettled`
    /// says which of the two causes it was.
    pub proxy_degraded: bool,
    /// Whether a proxy record was still unresolved when [`RECORD_SETTLE_TIMEOUT`] ran out —
    /// see [`RunContext::records_unsettled`].
    pub records_unsettled: bool,
    /// How many attempts were spent. At most two, and two only for an
    /// inconclusive first attempt.
    pub attempts: u32,
    /// `Some` only when the run hit its time cap: the cap itself, never an
    /// overrun — the run was cut before it finished, so none was measured.
    pub budget_exceeded: Option<Duration>,
    /// WHICH seat this run injected a failure into, when it injected one.
    ///
    /// Derived from the injection's model rather than carried alongside it, so
    /// the two cannot disagree: a scenario asserting that the injected seat
    /// failed needs the seat, and the injection only names a model.
    pub injected_agent: Option<AgentName>,
    /// What a single-completion run measured — see [`RunContext::completion`].
    pub completion: Option<CompletionEvidence>,
    /// The wall clock the dispatch loop measured for this run, BOTH attempts included when it
    /// was retried: what the run cost, the same span the cost ledger bills for a backend run.
    ///
    /// `None` when the run did not go through the dispatch loop — no constructor measures it,
    /// the loop stamps it. A `TIMEOUT` carries its clock (what it spent up to the cut); the
    /// field says nothing about the verdict.
    pub wall_clock: Option<Duration>,
}

impl RunResult {
    /// The run never happened for a reason that is OURS — a bad config, or a
    /// provider that would not build.
    ///
    /// Assertions reading it SKIP, and it is **not retried**: retrying a
    /// configuration fault reproduces it exactly.
    ///
    /// # Parameters
    ///
    /// * `run` — which run could not be attempted.
    /// * `reason` — what stopped it, in terms an operator can act on.
    pub fn cannot_test(run: RunId, reason: String) -> RunResult {
        RunResult {
            run,
            outcome: RunOutcome::CannotTest,
            report: None,
            error: Some(reason),
            // Never read by a scenario: `main::evaluate` intercepts
            // `CannotTest` before one sees it. Classed all the same, so the
            // "`Some` exactly when `error` is" invariant holds everywhere.
            error_class: Some(ErrorClass::Environment),
            reported_endpoint_down: false,
            account_refusal: None,
            vendor_probe_blocked: None,
            records: Vec::new(),
            proxy_degraded: false,
            records_unsettled: false,
            attempts: 1,
            budget_exceeded: None,
            injected_agent: None,
            completion: None,
            wall_clock: None,
        }
    }
}

/// How many attempts a run gets.
///
/// **One retry for anything INCONCLUSIVE; never for a run that produced a
/// verdict.** A deterministic content failure surfaces as a verdict, so retrying
/// it burns a second full run — the most expensive thing this harness does — to
/// arrive at exactly the same place.
///
/// # Parameters
///
/// * `first` — how the first attempt ended.
pub fn attempts_for(first: &RunOutcome) -> u32 {
    if first.is_inconclusive() {
        2
    } else {
        1
    }
}

/// Builds a `Magi` whose every provider points at the PROXY, never at the
/// backend.
///
/// All traffic must be observable, and a seat wired straight to the endpoint
/// would be invisible on the wire.
///
/// `OllamaProvider` and not `OpenAiCompatibleProvider`: it is the only one that
/// also probes, and a scenario reads that probe.
///
/// # Parameters
///
/// * `base_url` — the proxy's address, never the backend's.
/// * `seats` — the trio to register.
/// * `fallbacks` — the rotation candidates, registered as the crate's shared
///   fallback pool. **Without them a seat whose model fails has nowhere to
///   rotate to**, so the run that exists to exercise rotation becomes
///   indistinguishable from the one that exercises degradation, and the scenario
///   reading it can only report that it could not be tested.
/// * `kind` — which provider backs them.
/// * `reasoning` — what the run asks the backend to do with its reasoning channel.
/// * `trace` — whether the run asks for the reasoning trace's text.
/// * `dispatch` — whether the crate launches the seats together or one after another.
///
/// # Errors
///
/// `Result<_, String>` and not `MagiError`: the three failure sources here are
/// `ProviderError`, a seat name that is not a mage, and `MagiError`, and
/// flattening them at the boundary keeps the caller from needing three `From`
/// impls for a message it only ever prints.
pub fn build_magi_against(
    base_url: &str,
    seats: &[Seat],
    fallbacks: &[Fallback],
    kind: ProviderKind,
    reasoning: ReasoningControl,
    trace: bool,
    dispatch: DispatchMode,
) -> Result<Magi, String> {
    let first = seats.first().ok_or("no seats configured")?;
    // The dispatch is on the BUILDER call, not on an erased Arc, because the two
    // registration doors are not interchangeable: `with_probing_agent` is
    // generic over `LlmProvider + ProviderProbe` and cannot take an
    // `Arc<dyn LlmProvider>`.
    match kind {
        ProviderKind::Ollama => {
            // `MagiBuilder::new` wants a DEFAULT provider that the `with_*` calls
            // below then use for no seat at all — it is not a fourth mage. One is
            // built and reused as that default.
            let default =
                Arc::new(OllamaProvider::new(base_url, &first.model).map_err(|e| e.to_string())?);
            let mut builder = MagiBuilder::new(Arc::clone(&default) as Arc<dyn LlmProvider>);
            for seat in seats {
                let provider = Arc::new(
                    OllamaProvider::new(base_url, &seat.model).map_err(|e| e.to_string())?,
                );
                // The probing door: one object cannot disagree with itself about
                // which model it measures, and the window and digest it resolves
                // are what a scenario reads.
                let name = seat.agent_name().map_err(|e| e.to_string())?;
                builder =
                    builder.with_probing_agent(name, provider, Lineage::new(seat.lineage.clone()));
            }
            // The pool is shared by every seat, so it is built once and pushed
            // once — it belongs to the run, not to a mage.
            let mut pool = FallbackPool::builder();
            for candidate in fallbacks {
                let provider = Arc::new(
                    OllamaProvider::new(base_url, &candidate.model).map_err(|e| e.to_string())?,
                );
                pool = pool.push_probing(provider, Lineage::new(candidate.lineage.clone()));
            }
            builder
                .with_fallback_pool(pool.build())
                .with_dispatch_mode(dispatch)
                // The control reaches the seats ONLY through here. A run that wants reasoning
                // disabled and does not set it would still converge often enough to look
                // configured, which is why the run declares it and the scenario reads what came
                // back rather than what was asked for.
                .with_completion_config(
                    CompletionConfig::default()
                        .with_reasoning(reasoning)
                        .with_reasoning_trace(trace),
                )
                .build()
                .map_err(|e| e.to_string())
        }
        ProviderKind::Mixed => {
            // Every seat but the last speaks the native path; the last one speaks the
            // OpenAI-compatible one, which cannot honour a reasoning control and must therefore
            // DECLARE that rather than ignore it.
            let default =
                Arc::new(OllamaProvider::new(base_url, &first.model).map_err(|e| e.to_string())?);
            let mut builder = MagiBuilder::new(Arc::clone(&default) as Arc<dyn LlmProvider>);
            let last = seats.len().saturating_sub(1);
            for (i, seat) in seats.iter().enumerate() {
                let name = seat.agent_name().map_err(|e| e.to_string())?;
                let lineage = Lineage::new(seat.lineage.clone());
                if i == last {
                    // `with_agent`, not `with_probing_agent`: this provider is no `ProviderProbe`,
                    // and that asymmetry is the point — a consumer really does mix them.
                    let compat = Arc::new(
                        OpenAiCompatibleProvider::with_dialect(
                            format!("{base_url}/v1"),
                            &seat.model,
                            None,
                            crate::alias::magi_core::providers::openai_compat::Dialect::MaxTokens,
                            crate::alias::magi_core::provider::DEFAULT_CLIENT_TIMEOUT,
                        )
                        .map_err(|e| e.to_string())?,
                    );
                    builder = builder.with_agent(name, compat as Arc<dyn LlmProvider>, lineage);
                } else {
                    let provider = Arc::new(
                        OllamaProvider::new(base_url, &seat.model).map_err(|e| e.to_string())?,
                    );
                    builder = builder.with_probing_agent(name, provider, lineage);
                }
            }
            builder
                .with_dispatch_mode(dispatch)
                .with_completion_config(
                    CompletionConfig::default()
                        .with_reasoning(reasoning)
                        .with_reasoning_trace(trace),
                )
                .build()
                .map_err(|e| e.to_string())
        }
        ProviderKind::ExternalStub => {
            // No probe, deliberately: the outside provider declares none, and the
            // run that uses it feeds no scenario that reads one.
            let stub: Arc<dyn LlmProvider> = Arc::new(external::AlwaysFailsExternally);
            let mut builder = MagiBuilder::new(Arc::clone(&stub));
            for seat in seats {
                let name = seat.agent_name().map_err(|e| e.to_string())?;
                builder =
                    builder.with_agent(name, Arc::clone(&stub), Lineage::new(seat.lineage.clone()));
            }
            builder
                .with_dispatch_mode(dispatch)
                .build()
                .map_err(|e| e.to_string())
        }
        // Not a configuration fault of the run but a routing fault of the CALLER: this kind
        // builds no trio by definition, and `Runner::run_once` dispatches it before reaching
        // here. Refused rather than given a trio it never asked for, so a caller that
        // misroutes it reads "could not test" with the reason instead of a run that
        // measured the wrong thing.
        ProviderKind::RemoteInvalidKey => Err(
            "the invalid-key run builds its own trio against the vendor, never through the proxy"
                .to_string(),
        ),
        ProviderKind::SingleCompletion(_) | ProviderKind::SingleCompletionNative => Err(
            "a single-completion run builds no trio; it is dispatched to one direct \
             completion, never to the builder"
                .to_string(),
        ),
    }
}

/// The time budget of a run dispatched in serial mode: `worst_case_per_seat × seats + probes ×
/// DEFAULT_PREFLIGHT_TIMEOUT`. [`timed_region_cap`] adds the settle wait on top, as it does for
/// every run.
///
/// DERIVED, never configured: a serial run lasts the SUM of its seats, so a cap taken from the
/// parallel budgets would cut a legitimate serial run with a `TIMEOUT` that says nothing about
/// the crate.
///
/// # Preconditions it rests on, as an upper bound
///
/// * `worst_case_per_seat` bounds a seat's whole wall clock **including its rotations**
///   (`timeout × calls_per_model × (1 + max_rotations)`) and **excludes** the probes, which
///   this function adds apart. So the caller passes the `worst_case_per_seat()` of the `Magi`
///   built with the SAME fallbacks the run uses, not one of a trio without a pool.
/// * The preflight sends **exactly one** probe per target (seats plus fallbacks), and each
///   lasts at most [`DEFAULT_PREFLIGHT_TIMEOUT`], because that bound is per probe. If the number
///   of probes or how each is bounded changes, this formula changes in the same commit, or the
///   cap falls short and a legitimate serial run times out.
///
/// # The settle wait is not in it
///
/// The record-settle wait runs inside every run's timed region, so it is added once, for every
/// run, by `timed_region_cap`. A caller that times a serial run wraps this budget with that
/// function rather than using it bare.
///
/// # Not clamped to the configured ceiling
///
/// The four-hour ceiling on configured budgets (`MAX_BUDGET_SECS` in `config.rs`) validates what
/// an operator types, so a typo cannot pass for a cap. This budget is not typed by anyone: it is
/// the crate's own worst case, and clamping it would cut a run the crate is allowed to finish.
///
/// The transparency and erosion probes are NOT inside it: they run once, before the first run
/// and outside every measured one, under their own window.
///
/// # Saturation
///
/// Every step saturates, the count conversions included: a count that does not fit in `u32`
/// becomes `u32::MAX`, never a truncation (`(1 << 32) as u32` is 0). An absurd input gives an
/// absurd cap, never a small one.
///
/// # Parameters
///
/// * `worst_case_per_seat` — the crate's worst case for one seat, rotations included.
/// * `seats` — how many seats the run dispatches.
/// * `probes` — how many probes its preflight sends.
///
/// # Complexity
///
/// `O(1)`.
pub fn serial_dispatch_budget(
    worst_case_per_seat: Duration,
    seats: usize,
    probes: usize,
) -> Duration {
    let seats = u32::try_from(seats).unwrap_or(u32::MAX);
    let probes = u32::try_from(probes).unwrap_or(u32::MAX);
    worst_case_per_seat
        .saturating_mul(seats)
        .saturating_add(DEFAULT_PREFLIGHT_TIMEOUT.saturating_mul(probes))
}

/// The cap of one attempt's timed region: the run's budget plus [`RECORD_SETTLE_TIMEOUT`].
///
/// After the run returns, the runner waits up to [`RECORD_SETTLE_TIMEOUT`] for the proxy's last
/// record, inside the same `tokio::time::timeout`. Adding that wait here, once and for every
/// run, keeps the budget for the run's own work: a configured budget and a derived serial budget
/// both mean the same thing, and neither is eaten by the wait.
///
/// The wait is usually instant ([`SpyProxy::settle`] returns at once when nothing is pending),
/// so the cap grows by at most [`RECORD_SETTLE_TIMEOUT`] and only a run whose last record is late
/// spends any of it.
///
/// # Parameters
///
/// * `run_budget` — the run's own budget, configured or derived.
///
/// # Returns
///
/// `run_budget + RECORD_SETTLE_TIMEOUT`, saturating at `Duration::MAX`.
///
/// # Complexity
///
/// `O(1)`.
pub fn timed_region_cap(run_budget: Duration) -> Duration {
    run_budget.saturating_add(RECORD_SETTLE_TIMEOUT)
}

/// The ids [`RunSpec::all`] produces, without generating a payload.
///
/// It exists because the cost announcement is printed by the PREFLIGHT, before
/// any spec is built, and announcing a cost means naming the runs about to
/// happen. A second hand-written list of run ids would be one more thing that
/// can drift out of step with `all` in silence — which is exactly what
/// happened twice, once in each direction: it first summed the large-payload
/// run's budget for a run nothing launched, and then, when `S10` made that run
/// real, it omitted the budget of a run that now takes the longest of them all.
/// Both times the paired test is what said so.
///
/// `the_announced_runs_are_the_runs_this_stage_actually_launches` compares this
/// against what `all` really returns, so the two cannot disagree
/// without a red test.
///
/// # Parameters
///
/// * `no_backend` — the partition flag, with the same meaning it has in
///   [`RunSpec::all`].
///
/// # Complexity
///
/// `O(1)`: it allocates a fixed-size list and reads nothing.
pub fn stage_e1_run_ids(no_backend: bool) -> Vec<RunId> {
    if no_backend {
        return vec![RunId::NoBackend];
    }
    vec![
        RunId::HappySmall,
        RunId::Rotation,
        RunId::Degradation,
        RunId::Large62kNoReasoning,
        RunId::PoolEligibility,
        RunId::MixedTrio,
        RunId::Large62k,
        RunId::CrateDefect,
        RunId::EndpointBlip,
        RunId::EndpointDown,
        RunId::DialectMaxTokens,
        RunId::DialectMaxCompletionTokens,
        RunId::NativeReasoningDisabled,
        RunId::NativeReasoningEnabled,
        RunId::SerialDispatch,
        RunId::AccountRefusedInvalidKey,
        RunId::NoBackend,
    ]
}

/// The one captured body of a request the backend ACCEPTED and did not generate from: HTTP
/// 200, `done_reason: "load"`, empty content, and — the discriminant — token counters
/// **absent** rather than zero.
///
/// Embedded rather than fetched: no healthy backend produces this shape on request, and the
/// classification it drives ABORTS a run, so the only honest way to exercise the abort is to
/// replay the artifact that was actually captured.
const CRATE_DEFECT_BODY: &str = include_str!("../../tests/fixtures/ec/native-E-malformed.json");

impl RunSpec {
    /// Every run the harness launches.
    ///
    /// # The large-payload run is now among them, and the reason it was not is what changed
    ///
    /// It used to be excluded because *no assertion read it*, so launching the most expensive
    /// run twice per cycle bought nobody anything. `S10` reads it: the whole point of raising
    /// the default output budget is that the 62 k bundle stops costing a seat, and a small
    /// payload cannot observe that — evidence run H passes clean against the same model and the
    /// same budget that run C fails. **A harness that only exercises small inputs certifies
    /// exactly what never breaks.**
    ///
    /// The function was called `all` while it was the E1 run set. It no longer is:
    /// the run it returns exists for an E2 scenario, and a name promising otherwise is the
    /// defect this project keeps closing.
    ///
    /// # Parameters
    ///
    /// * `cfg` — the loaded configuration.
    /// * `repo_root` — the tree the payload is generated from. Passed in rather
    ///   than resolved here so the function stays testable against a temporary.
    /// * `no_backend` — when true, only the run that needs no backend is
    ///   returned.
    ///
    /// # Errors
    ///
    /// Propagates a payload generation failure: without content there is no run
    /// to specify.
    ///
    /// # Complexity
    ///
    /// One payload generation, then `O(r)` in the number of runs.
    pub fn all(
        cfg: &Config,
        repo_root: &Path,
        no_backend: bool,
    ) -> Result<Vec<RunSpec>, PayloadError> {
        let small = payload::generate(repo_root, cfg.run_payload_bytes)?;
        let no_backend_spec = RunSpec {
            id: RunId::NoBackend,
            seats: cfg.seats.clone(),
            fallbacks: cfg.fallbacks.clone(),
            payload: small.clone(),
            injection: None,
            providers: ProviderKind::ExternalStub,
            reasoning: ReasoningControl::Default,
            trace: false,
            dispatch: DispatchMode::Parallel,
        };
        if no_backend {
            return Ok(vec![no_backend_spec]);
        }
        let injected_seat = cfg
            .seats
            .last()
            .map(|s| s.model.clone())
            .unwrap_or_default();
        let injected_seat_defect = injected_seat.clone();
        let small_for_defect = small.clone();
        let small_for_mixed = small.clone();
        // The eligibility snapshot is PRE-DISPATCH, so the cheapest payload serves:
        // nothing about it has to make a seat rotate.
        let small_for_eligibility = small.clone();
        // The two endpoint runs are about the WIRE, not the content: a cut connection
        // costs the same whatever the payload, so the cheapest one serves.
        let small_for_blip = small.clone();
        let small_for_down = small.clone();
        // The two dialect runs are about ONE REQUEST FIELD: the same content under each
        // spelling of the cap, so the cheapest payload serves and both must send the same one.
        let small_for_legacy_dialect = small.clone();
        let small_for_modern_dialect = small.clone();
        // The two native-reasoning-control runs are about ONE MODEL each, not about the
        // content: the cheapest payload serves, and the real system prompt is what the
        // request already carries via `system_prompt_for`.
        let small_for_reasoning_disabled = small.clone();
        let small_for_reasoning_enabled = small.clone();
        // The happy run's shape exactly, so its wall clock is the one this run is read against.
        let small_for_serial = small.clone();
        // The invalid-key run is about the verdict of a vendor on one key, not the content: the
        // cheapest payload serves.
        let small_for_invalid_key = small.clone();
        let large_no_reasoning = payload::generate(repo_root, cfg.payload_target_bytes)?;
        Ok(vec![
            RunSpec {
                id: RunId::HappySmall,
                seats: cfg.seats.clone(),
                fallbacks: cfg.fallbacks.clone(),
                payload: small.clone(),
                injection: None,
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::Rotation,
                seats: cfg.seats.clone(),
                fallbacks: cfg.fallbacks.clone(),
                payload: small.clone(),
                injection: Some(Injection::FailModel {
                    model: injected_seat.clone(),
                    status: INJECTED_FAILURE_STATUS,
                }),
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::Degradation,
                seats: cfg.seats.clone(),
                // DELIBERATELY EMPTY, and this is what separates this run from
                // the rotation one. Both inject the same failure; the difference
                // is whether the seat has anywhere to go. With a pool it rotates
                // and RECOVERS, so the run is not degraded and the scenario that
                // asserts honest degradation has nothing to observe — which is
                // exactly what happened the first time both runs shared a pool.
                fallbacks: Vec::new(),
                payload: small,
                injection: Some(Injection::FailModel {
                    model: injected_seat,
                    status: INJECTED_FAILURE_STATUS,
                }),
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::Large62kNoReasoning,
                seats: cfg.seats.clone(),
                fallbacks: cfg.fallbacks.clone(),
                payload: large_no_reasoning,
                injection: None,
                providers: ProviderKind::Ollama,
                // The reproduction of the one run that proves the C axis works. It cannot share
                // the other large run: that one needs the channel ON — `S10` reads a completion
                // spending more than the old default, and `S11` reads a trace — and this one
                // needs it OFF. The two properties are opposites on the same payload, so the
                // payload is paid for twice.
                reasoning: ReasoningControl::Disabled,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::PoolEligibility,
                seats: cfg.seats.clone(),
                // ONE extra candidate, built to be ineligible for two reasons at once,
                // which is the property the scenarios read.
                //
                // Derived rather than written down: it takes the FIRST seat's lineage
                // and the SECOND seat's model, so the second seat sees both that the
                // lineage is already held by another mage and that the model is one it
                // already runs. Any config produces it; none has to declare it.
                //
                // Both halves name things the backend already holds, so the candidate
                // costs no completion: it is ineligible for the second seat, and with
                // nothing injected in this run nobody rotates, so it is never dispatched.
                //
                // It lives on the RUN and not in the config on purpose. The harness
                // preflight rejects a CONFIG fallback that shares a seat's lineage —
                // rightly, since rotating to it would reach the lineage the run was
                // leaving — and this candidate exists precisely to be rejected by the
                // crate, not to be rotated into.
                // A config with fewer than two seats builds no candidate and this run's
                // scenarios go RED rather than SKIP. Left that way on purpose: every
                // other check here assumes the trio the harness is built around, and a
                // silent skip would be the one outcome that says nothing.
                fallbacks: {
                    let mut f = cfg.fallbacks.clone();
                    if let (Some(first), Some(second)) = (cfg.seats.first(), cfg.seats.get(1)) {
                        f.push(Fallback {
                            model: second.model.clone(),
                            lineage: first.lineage.clone(),
                        });
                    }
                    f
                },
                payload: small_for_eligibility,
                injection: None,
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::MixedTrio,
                seats: cfg.seats.clone(),
                // No pool: a rotation would replace the seat whose declaration this run exists
                // to read, and the scenario would then be reading a different provider's answer.
                fallbacks: Vec::new(),
                payload: small_for_mixed,
                injection: None,
                providers: ProviderKind::Mixed,
                // Asked ONCE, for the whole run. One seat honours it and one cannot, which is
                // the entire property.
                reasoning: ReasoningControl::Disabled,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::Large62k,
                seats: cfg.seats.clone(),
                fallbacks: cfg.fallbacks.clone(),
                // The one run sized from `payload_target_bytes` rather than
                // `run_payload_bytes`: it exists to reproduce the large-input case, and the
                // other runs exist to exercise paths cheaply.
                payload: payload::generate(repo_root, cfg.payload_target_bytes)?,
                injection: None,
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                // The ONE run that asks for the trace text, and the one where it is worth
                // having: a model burning a large budget is the case somebody turns this on
                // to understand. On a small run it would only show the field is not empty.
                trace: true,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::CrateDefect,
                seats: cfg.seats.clone(),
                // NO fallbacks, and this is the assertion rather than a saving: a defect of ours
                // must not rotate, and a run with nowhere to rotate to could not tell whether it
                // refused or merely had no option. The pool is present so the refusal is a
                // choice — see the `fallbacks` line below.
                fallbacks: cfg.fallbacks.clone(),
                payload: small_for_defect,
                injection: Some(Injection::ReplayBody {
                    model: injected_seat_defect,
                    status: 200,
                    body: CRATE_DEFECT_BODY.as_bytes().to_vec(),
                }),
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::EndpointBlip,
                seats: cfg.seats.clone(),
                // The full pool, and the run needs at least `BLIP_SEATS` candidates in it.
                // The cut seats rotate concurrently, and the crate lets a lineage be held by
                // one live mage at a time, so with fewer candidates one seat has nowhere to
                // go and the run degrades where `S-R5a` asserts a full trio. The preflight
                // refuses such a config in its config step — a section short in a TOML file
                // is a fault of ours, not a red row about the crate — and guarantees the
                // candidates' lineages are distinct from every seat's and from each other's.
                fallbacks: cfg.fallbacks.clone(),
                payload: small_for_blip,
                // The FIRST connection of the first two seats is cut; everything after it —
                // including those seats' rotated attempts — is forwarded. Two seats because
                // the latch needs two distinct lineages to arm, and the property under test
                // is that an armed latch does not abort a run that recovered. The third seat
                // is left alone so the trio can complete.
                injection: Some(Injection::drop_connection(
                    cfg.seats.iter().take(BLIP_SEATS).map(|s| s.model.clone()),
                    1,
                )),
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::EndpointDown,
                seats: cfg.seats.clone(),
                // The pool is PRESENT on purpose: a dead endpoint has to abort the run even
                // when every seat still has candidates to try, or the assertion would only
                // hold for a trio with nowhere to rotate. Every candidate is cut too, below.
                fallbacks: cfg.fallbacks.clone(),
                payload: small_for_down,
                // EVERY connection of EVERY model the run can dispatch, seats and
                // candidates alike, with the always-budget: no seat can ever succeed, so the
                // quorum becomes unreachable at the second join and the run must abort with
                // the typed `EndpointDown` rather than wait the rest out.
                injection: Some(Injection::drop_connection(
                    cfg.seats
                        .iter()
                        .map(|s| s.model.clone())
                        .chain(cfg.fallbacks.iter().map(|f| f.model.clone())),
                    u32::MAX,
                )),
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            // The two dialect runs differ in NOTHING but the spelling of the cap: same seat,
            // same payload, same cap, nothing injected, nowhere to rotate. One direct
            // completion each, never a trio — see `ProviderKind::SingleCompletion` for why a
            // trio cannot carry this property.
            RunSpec {
                id: RunId::DialectMaxTokens,
                seats: cfg.seats.clone(),
                fallbacks: Vec::new(),
                payload: small_for_legacy_dialect,
                injection: None,
                providers: ProviderKind::SingleCompletion(Dialect::MaxTokens),
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::DialectMaxCompletionTokens,
                seats: cfg.seats.clone(),
                fallbacks: Vec::new(),
                payload: small_for_modern_dialect,
                injection: None,
                providers: ProviderKind::SingleCompletion(Dialect::MaxCompletionTokens),
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            // The two native-reasoning-control runs, one completion each, on the model the
            // property was measured against — never a configured seat. See
            // `native_reasoning_seat` for why the seat is fixed here rather than read from
            // `cfg.seats`.
            RunSpec {
                id: RunId::NativeReasoningDisabled,
                seats: vec![native_reasoning_seat(NATIVE_REASONING_DISABLED_MODEL)],
                fallbacks: Vec::new(),
                payload: small_for_reasoning_disabled,
                injection: None,
                providers: ProviderKind::SingleCompletionNative,
                reasoning: ReasoningControl::Disabled,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            RunSpec {
                id: RunId::NativeReasoningEnabled,
                seats: vec![native_reasoning_seat(NATIVE_REASONING_ENABLED_MODEL)],
                fallbacks: Vec::new(),
                payload: small_for_reasoning_enabled,
                injection: None,
                providers: ProviderKind::SingleCompletionNative,
                reasoning: ReasoningControl::Enabled,
                trace: false,
                dispatch: DispatchMode::Parallel,
            },
            // `S-D1` reads it: the happy run's shape, with the seats dispatched one after
            // another in the crate's default order. Its seats come from the config, which the
            // preflight already refuses unless it holds exactly `REQUIRED_SEATS`.
            RunSpec {
                id: RunId::SerialDispatch,
                seats: cfg.seats.clone(),
                fallbacks: cfg.fallbacks.clone(),
                payload: small_for_serial,
                injection: None,
                providers: ProviderKind::Ollama,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Serial(SerialOrder::default()),
            },
            // `S-AR1` reads it: the trio against the real vendor with a key that is invalid on
            // purpose. Serial, because with every seat required the quorum cut then stops the
            // run after the first rejected request. The seats come from the config only to
            // satisfy the shape of a spec; this run reads none of them.
            RunSpec {
                id: RunId::AccountRefusedInvalidKey,
                seats: cfg.seats.clone(),
                fallbacks: Vec::new(),
                payload: small_for_invalid_key,
                injection: None,
                providers: ProviderKind::RemoteInvalidKey,
                reasoning: ReasoningControl::Default,
                trace: false,
                dispatch: DispatchMode::Serial(SerialOrder::default()),
            },
            no_backend_spec,
        ])
    }
}

/// How many seats the endpoint-blip run cuts.
///
/// Two, because the endpoint-down latch arms on two DISTINCT lineages failing at the
/// connection level, and the run exists to show an armed latch does not abort a run that
/// recovered. `pub(crate)` so the scenario that counts the rotations back reads the same
/// number the run cut, rather than a copy that would keep agreeing with itself after this
/// one moved.
pub(crate) const BLIP_SEATS: usize = 2;

/// The output cap the two dialect runs carry.
///
/// Low enough that any verdict-shaped answer exceeds it — the JSON envelope alone is longer —
/// so the default dialect, which `S-R7a` verifies, MUST come back cut, and a completion that is
/// not cut can only mean the cap never reached the backend or the backend discarded it. It is
/// the value the evidence campaign measured with: 16 requested, 692 generated when the field
/// was ignored.
/// Not lower, because a cap of one token leaves nothing for the backend to count as
/// generation; not higher, because every token above it is paid for and buys nothing.
///
/// `pub(crate)` for the same reason as [`BLIP_SEATS`]: the scenario reads the cap back from
/// the evidence, and the cost announcement prices the run by it — one number, not a copy in
/// each that keeps agreeing with itself after this one moves.
pub(crate) const DIALECT_PROBE_CAP: u32 = 16;

/// The model `S-EE8` measures: it accepted `think:false` and reasoned anyway (208 characters,
/// stable across three repetitions against the real system prompts).
const NATIVE_REASONING_DISABLED_MODEL: &str = "gpt-oss:120b-cloud";

/// The model `S-EE10` measures: it reasons only when the control asks for it (0 characters
/// unasked, 328 with `think:true`, against the real system prompts).
const NATIVE_REASONING_ENABLED_MODEL: &str = "gemma4:cloud";

/// A seat for one of the two native-reasoning-control runs: the model the property was
/// MEASURED against, never a configured one — the property is per model, not per profile seat.
///
/// The agent name exists only to pick a system prompt through [`system_prompt_for`]; neither run
/// reads a seat identity back, so any of the three mages would do. `"caspar"` is fixed rather
/// than borrowed from the config, for the same reason the model is: a profile substitution must
/// not silently change which prompt these two runs measure against.
///
/// # Parameters
///
/// * `model` — the model tag the run exists to measure.
fn native_reasoning_seat(model: &str) -> Seat {
    Seat {
        agent: "caspar".to_string(),
        model: model.to_string(),
        lineage: "reasoning-control-probe".to_string(),
        supports_reasoning_control: true,
    }
}

/// The status the proxy injects when a run wants a model to fail.
///
/// A server error rather than a client one: the crate must read it as the
/// backend failing, not as a request it built wrongly.
///
/// `pub(crate)` because the scenario that asserts no completion carried it read
/// the number from a copy of its own. Two spellings of one wire fact drift in
/// silence: the copy would keep asserting `500` after this one moved, and the
/// assertion would go on passing while checking nothing.
pub(crate) const INJECTED_FAILURE_STATUS: u16 = 500;

/// The OpenAI-compatible completions path `OllamaProvider` speaks in `3.2.0`
/// (the native `/api/chat` path arrives with the EC major, out of scope for
/// this stage).
///
/// Here rather than in a scenario because this module is what puts completions
/// on the wire, and every reader of that traffic has to name the same path to
/// find it.
///
/// # One copy is still outside this seam, and it is named rather than implied
///
/// `preflight.rs` now imports THIS constant instead of keeping its own. It used to keep a
/// private copy, and the note here predicted the failure exactly: *"the two can still drift,
/// and the symptom would be a probe aimed at a path no scenario reads"*. That is what happened
/// when the crate moved to the native endpoint — both copies were left pointing at a path
/// nothing calls any more. One definition removes the drift rather than describing it.
pub(crate) const COMPLETIONS_PATH: &str = "/api/chat";

/// The OpenAI-compatible completions path, which `4.0.0` removed from `OllamaProvider` but which
/// an `OpenAiCompatibleProvider` seat still speaks — the mixed trio has one.
pub(crate) const COMPAT_COMPLETIONS_PATH: &str = "/v1/chat/completions";

/// Every path that carries a COMPLETION, as opposed to a capability probe.
///
/// Enumerated rather than inferred by excluding the probe paths, because the two directions fail
/// differently: a completions path missing from this list means an injection silently does not
/// apply, and the scenario asserting the injected failure reached the wire then FAILS loudly. A
/// probe path leaking in would inject the crate's own window measurement and be diagnosed as a
/// model fault — which is the defect this list exists to prevent.
pub(crate) const COMPLETION_PATHS: [&str; 2] = [COMPLETIONS_PATH, COMPAT_COMPLETIONS_PATH];

/// What the erosion probe left behind.
///
/// Separate from [`TransparencyProbe`] because it answers a different question against a
/// different request: transparency asks whether the proxy changed anything, and this asks
/// whether the BACKEND still produces the footprint a classification depends on.
#[derive(Default)]
pub struct ErosionProbe {
    /// The live backend's body, verbatim.
    pub response: Option<Vec<u8>>,
    /// The status it came with.
    pub status: Option<u16>,
}

/// What the transparency probe left behind.
///
/// It lives on the [`Runner`] and not in a [`RunResult`] because it runs before
/// the first run — it belongs to none of them.
#[derive(Default)]
pub struct TransparencyProbe {
    /// The exact body sent, identical down both halves.
    pub sent_body: Option<String>,
    /// The record of the half that went through the proxy.
    pub record: Option<RequestRecord>,
    /// The body the direct half got back, as the term of comparison.
    pub direct_response: Option<Vec<u8>>,
    /// The STATUS the direct half got back, the second term of comparison.
    ///
    /// Set together with [`direct_response`](TransparencyProbe::direct_response)
    /// and never on its own: half a probe compares against a term that is not
    /// there, which says nothing about transparency.
    pub direct_status: Option<u16>,
}

/// The executor. **Owner of the proxy and of the probe**: scenarios only READ,
/// so anything an assertion can look at has to have passed through here.
pub struct Runner {
    config: Config,
    proxy: SpyProxy,
    probe: TransparencyProbe,
    erosion: ErosionProbe,
}

impl Runner {
    /// Builds a runner over an already-started proxy.
    ///
    /// # Parameters
    ///
    /// * `config` — the loaded configuration, which owns the time budgets.
    /// * `proxy` — the started spy proxy every provider will point at.
    pub fn new(config: Config, proxy: SpyProxy) -> Self {
        Runner {
            config,
            proxy,
            probe: TransparencyProbe::default(),
            erosion: ErosionProbe::default(),
        }
    }

    /// What the transparency probe left, for the evaluation step to copy into a
    /// [`RunContext`].
    /// What the erosion probe left, for the evaluation step to copy into a context.
    pub fn erosion(&self) -> &ErosionProbe {
        &self.erosion
    }

    pub fn probe(&self) -> &TransparencyProbe {
        &self.probe
    }

    /// Sends one request down BOTH paths — through the proxy and straight at the
    /// backend — so a scenario can compare what the proxy relayed against what
    /// the backend actually received and returned.
    ///
    /// This is the one deliberate exception to "every request goes through the
    /// proxy": the direct half IS the term of comparison, and without it the
    /// transparency claim has nothing to be checked against.
    ///
    /// Runs ONCE, before the first run. **A failure leaves the fields `None`,
    /// which makes the scenario that reads them SKIP — never FAIL.** A probe
    /// that could not run says nothing about whether the proxy is transparent.
    ///
    /// # Parameters
    ///
    /// * `backend` — the real endpoint, bypassed straight for the direct half.
    /// * `runs` — the runs this invocation will execute. When none of them uses
    ///   the backend, nothing is sent at all: `--no-backend` promises the
    ///   harness reaches no network, and priming unconditionally broke that
    ///   promise with the one request that does not even go through the proxy.
    pub async fn prime_transparency_probe(&mut self, backend: &str, runs: &[RunId]) {
        if !probe_is_in_scope(runs) {
            return;
        }
        let window = probe_window(&self.config);
        let body = format!("{{\"model\":\"{}\"}}", PROBE_MODEL);
        let mark = self.proxy.mark();
        // Through the proxy first, so its record exists before the direct half
        // can influence anything.
        let through = show_request(&self.proxy.base_url(), &body, window).await;
        let direct = show_request(backend, &body, window).await;
        let (Ok(_), Ok((direct_status, direct_body))) = (through, direct) else {
            // Deliberately leaves every field None. Half a probe is worse than
            // none: a scenario comparing against a missing term would report a
            // difference that says nothing about transparency.
            return;
        };
        // A record still unresolved is half a probe too: leaving every field `None` makes `S2b`
        // skip, never judge a comparison whose proxied term may be missing.
        if !self.proxy.settle(RECORD_SETTLE_TIMEOUT).await {
            return;
        }
        self.probe.sent_body = Some(body);
        self.probe.record = self.proxy.records_since(mark).into_iter().next();
        self.probe.direct_response = Some(direct_body);
        self.probe.direct_status = Some(direct_status);
    }

    /// Asks the LIVE backend, directly, whether the footprint a run-aborting classification
    /// depends on still holds.
    ///
    /// # Why a fixture is not enough, and this is not a duplicate of `S9`
    ///
    /// `S9` replays a CAPTURED body, so it certifies that OUR classification is right — and it
    /// would stay green forever even if the backend changed its API, because the fixture does
    /// not change. This is the only thing that detects **erosion**: the day the backend reports
    /// `eval_count: 0` instead of omitting it, the footprint stops matching and the protection
    /// disappears in silence, degrading to the reversible route with nobody told.
    ///
    /// # Declared scope: a WARM backend
    ///
    /// It does not cover a cold start, which is the most plausible way to see this footprint
    /// without anyone having written a bad request. Saying so is the point: claiming coverage
    /// this does not have would be worse than the gap.
    ///
    /// # Parameters
    ///
    /// * `backend` — the real endpoint. Bypassed straight, like the transparency probe's direct
    ///   half, because a proxy in the path would be a second thing that could explain a change.
    /// * `runs` — the runs this invocation will execute; nothing is sent when none of them uses
    ///   the backend, so `--no-backend` keeps its promise to reach no network.
    pub async fn prime_erosion_probe(&mut self, backend: &str, runs: &[RunId]) {
        if !probe_is_in_scope(runs) {
            return;
        }
        let window = probe_window(&self.config);
        // A REAL model, and this is the correction that matters: an earlier version reused
        // `PROBE_MODEL`, a name chosen precisely BECAUSE it does not exist — which is right for
        // the transparency probe, since that one compares two halves against each other rather
        // than against a correct answer. Here it produced a `404` error envelope, and the
        // scenario then read a body it should never have been handed.
        let Some(model) = self.config.seats.first().map(|s| s.model.clone()) else {
            return;
        };
        // Deliberately missing `messages` — the one request shape measured to produce the
        // footprint. Written out here rather than derived, so what is being asked stays visible.
        let body = format!("{{\"model\":\"{model}\",\"stream\":false}}");
        let Ok((status, response)) = chat_request(backend, &body, window).await else {
            // Leaves both fields None, which makes the scenario SKIP. A probe that could not run
            // says nothing about whether the footprint eroded.
            return;
        };
        self.erosion.response = Some(response);
        self.erosion.status = Some(status);
    }

    /// Executes one run, with a single retry for an inconclusive first attempt.
    ///
    /// # Parameters
    ///
    /// * `spec` — the run to execute.
    pub async fn execute_one(&mut self, spec: &RunSpec) -> RunResult {
        // The injection is applied BEFORE and cleared AFTER, pass or fail.
        // Leaving the clearing to a comment — as an earlier draft did — let the
        // rotation run's injected failure leak into the degradation run, which
        // executes afterwards over the SAME proxy: the second run would have
        // failed because of the first run's injection, and the scenario would
        // have blamed the crate.
        self.proxy.set_injection(spec.injection.clone());
        let first = self.attempt(spec).await;
        let result = if attempts_for(&first.outcome) > 1 {
            let mut retried = self.attempt(spec).await;
            retried.attempts = 2;
            retried
        } else {
            first
        };
        self.proxy.set_injection(None);
        result
    }

    /// One attempt, bounded by this run's time budget.
    ///
    /// The cap is enforced HERE and nowhere else: a scenario cannot enforce it
    /// (it only sees the result), and leaving it to the crate's own timeouts
    /// would mean the harness has no cap of its own — a run would last as long
    /// as the crate allows.
    async fn attempt(&mut self, spec: &RunSpec) -> RunResult {
        // The cap is the ONLY duration in scope, and deliberately so: the clock
        // reading that used to sit beside it was what the timeout arm reported,
        // and a reading taken when `tokio::time::timeout` fires IS the cap —
        // presented as an overrun it claimed a run had taken twice its budget.
        let cap = timed_region_cap(if spec.id == RunId::SerialDispatch {
            self.serial_cap(spec)
        } else {
            self.config.budget(spec.id)
        });
        match tokio::time::timeout(cap, run_catching(Self::run_once(&mut self.proxy, spec))).await {
            // The run finished within its cap and did not panic.
            Ok(Ok(result)) => result,
            // It panicked. `run_catching` already attributed the panic to the
            // crate or to the harness; the attribution is what the outcome
            // carries.
            Ok(Err(outcome)) => RunResult {
                run: spec.id,
                outcome,
                report: None,
                error: None,
                error_class: None,
                reported_endpoint_down: false,
                account_refusal: None,
                vendor_probe_blocked: None,
                records: Vec::new(),
                proxy_degraded: false,
                records_unsettled: false,
                attempts: 1,
                budget_exceeded: None,
                injected_agent: injected_agent(spec),
                completion: None,
                wall_clock: None,
            },
            // It ran out of time. A TIME failure is NOT a verdict about the
            // crate: it says the deployment is slower than the cap someone chose.
            Err(_) => timed_out(spec.id, cap, injected_agent(spec)),
        }
    }

    /// The cap of the serial run, derived from the `Magi` that run builds.
    ///
    /// Built with the same proxy URL and arguments as `run_once`, so the worst case that fixes
    /// the cap belongs to the trio that runs; building does no I/O. A trio that will not build
    /// gets the configured budget instead: `run_once` then fails at once with "cannot test",
    /// and no cap is ever reached.
    ///
    /// # Parameters
    ///
    /// * `spec` — the serial run.
    fn serial_cap(&self, spec: &RunSpec) -> Duration {
        match build_magi_against(
            &self.proxy.base_url(),
            &spec.seats,
            &spec.fallbacks,
            spec.providers,
            spec.reasoning,
            spec.trace,
            spec.dispatch.clone(),
        ) {
            Ok(magi) => serial_dispatch_budget(
                magi.worst_case_per_seat(),
                spec.seats.len(),
                spec.seats.len().saturating_add(spec.fallbacks.len()),
            ),
            Err(_) => self.config.budget(spec.id),
        }
    }

    /// Does the work of one attempt: builds the `Magi` pointed at the proxy,
    /// calls `analyze()`, and collects everything the assertions will read.
    ///
    /// Takes the proxy rather than `&mut self` so the future it returns borrows
    /// only what it uses, which is what lets the caller wrap it in the
    /// panic-catching bridge.
    async fn run_once(proxy: &mut SpyProxy, spec: &RunSpec) -> RunResult {
        // Taken BEFORE the run so `records` below holds THIS run's traffic only.
        let mark = proxy.mark();
        // A single-completion run never reaches the trio builder: it asks one provider for
        // one completion and keeps the crate's reading of it, which a trio would lose.
        if let ProviderKind::SingleCompletion(dialect) = spec.providers {
            return Self::complete_once(proxy, spec, dialect, mark).await;
        }
        if spec.providers == ProviderKind::SingleCompletionNative {
            return Self::complete_once_native(proxy, spec, mark).await;
        }
        // The one run that never touches the proxy: it talks to the real vendor directly.
        if spec.providers == ProviderKind::RemoteInvalidKey {
            return Self::run_invalid_key(spec).await;
        }
        let magi = match build_magi_against(
            &proxy.base_url(),
            &spec.seats,
            &spec.fallbacks,
            spec.providers,
            spec.reasoning,
            spec.trace,
            spec.dispatch.clone(),
        ) {
            Ok(m) => m,
            // A build failure is a CONFIG fault of ours, not a verdict: it must
            // not be retried and must not read as the crate misbehaving.
            Err(e) => return RunResult::cannot_test(spec.id, e),
        };
        // An `Err` from analyze() is a run that COMPLETED and produced a typed
        // failure — a verdict about the crate, not a crash. Conflating the two
        // would retry a deterministic failure and burn a second full run.
        //
        // **The error is KEPT.** Dropping it would leave a scenario unable to
        // tell "the crate returned a typed failure" from "the run never
        // happened", so a real crate defect would be reported as a SKIP — green
        // by omission with extra steps.
        let (report, error, error_class, reported_endpoint_down) =
            match magi.analyze(&Mode::Design, &spec.payload.text).await {
                Ok(r) => (Some(r), None, None, false),
                Err(e) => (
                    None,
                    Some(render_error(&e)),
                    Some(classify_error(&e)),
                    is_endpoint_down(&e),
                ),
            };
        // The crate has returned, so it sends nothing more; what may still be pending is the
        // proxy noticing the end of a body the client already read.
        let settled = proxy.settle(RECORD_SETTLE_TIMEOUT).await;
        RunResult {
            run: spec.id,
            outcome: RunOutcome::Complete,
            report,
            error,
            error_class,
            reported_endpoint_down,
            account_refusal: None,
            vendor_probe_blocked: None,
            records: proxy.records_since(mark),
            proxy_degraded: proxy.is_degraded() || !settled,
            records_unsettled: !settled,
            attempts: 1,
            budget_exceeded: None,
            injected_agent: injected_agent(spec),
            completion: None,
            wall_clock: None,
        }
    }

    /// One direct completion through an `OpenAiCompatibleProvider` speaking `dialect`,
    /// pointed at the proxy, carrying [`DIALECT_PROBE_CAP`] as its output budget.
    ///
    /// # Which seat, and which prompt
    ///
    /// The LAST configured seat — the one the mixed trio already hands to this provider, so
    /// the cheap profile's "which model speaks the compatible path" decision serves both
    /// runs — with that seat's own system prompt from the crate's public `prompts` and the
    /// run's payload as the user prompt. The real prompt, because the property needs the
    /// model to want MORE than the cap: a verdict-shaped answer always does, while a
    /// one-line prompt might be answered in fewer tokens than the cap and turn the row red
    /// over nothing.
    ///
    /// # What becomes evidence
    ///
    /// A completion the crate returned, AND a completion the crate classified as empty: the
    /// classification carries the whole telemetry precisely so a cut to nothing is still a
    /// measured cut — a reasoning model given sixteen tokens spends them in its reasoning
    /// channel and returns no content, and that is the cut this run is looking for. Any
    /// other failure — transport, contract, `ResponseTooLarge`, or anything else
    /// `complete()` can return — is a reading not made: it travels as the error, and the
    /// scenario skips naming it rather than guessing at the dialect from no evidence.
    ///
    /// # `ErrorClass::Environment` here does NOT mean "the backend died"
    ///
    /// Every such failure is labelled `Environment`, and that label is doing a NARROWER job
    /// here than it does for the trio runs. There, [`classify_error`] splits `analyze()`'s
    /// two failure modes for real: `Environment` means the crate correctly reported the
    /// world around it failing, `CrateFailure` means the crate broke. Here there is no such
    /// split — a genuine crate defect surfacing as, say, `ResponseContract` gets the SAME
    /// label as a transport error, because the only question this run asks is "did the
    /// dialect's cap reach the backend", and neither kind of failure answers it. The label
    /// says "not this run's subject", not "not the crate's fault". The crate's own
    /// CrateFailure/Environment split for a single completion's failures is exercised by the
    /// trio runs, not here — reproducing it would duplicate `classify_error`'s judgment over
    /// a different error type for a distinction none of `S-R7a`/`S-R7b`'s assertions reads.
    ///
    /// # Parameters
    ///
    /// * `proxy` — the spy every request goes through.
    /// * `spec` — the run: its seats, payload and reasoning settings.
    /// * `dialect` — the spelling of the cap this run sends.
    /// * `mark` — the proxy mark taken before the run, so `records` is this run's traffic.
    async fn complete_once(
        proxy: &mut SpyProxy,
        spec: &RunSpec,
        dialect: Dialect,
        mark: usize,
    ) -> RunResult {
        let Some(seat) = spec.seats.last() else {
            return RunResult::cannot_test(spec.id, "no seats configured".to_string());
        };
        let name = match seat.agent_name() {
            Ok(n) => n,
            Err(e) => return RunResult::cannot_test(spec.id, e.to_string()),
        };
        let provider = match OpenAiCompatibleProvider::with_dialect(
            format!("{}/v1", proxy.base_url()),
            &seat.model,
            None,
            dialect,
            DEFAULT_CLIENT_TIMEOUT,
        ) {
            Ok(p) => p,
            Err(e) => return RunResult::cannot_test(spec.id, e.to_string()),
        };
        let mut config = CompletionConfig::default()
            .with_reasoning(spec.reasoning)
            .with_reasoning_trace(spec.trace);
        config.max_tokens = DIALECT_PROBE_CAP;
        let (completion, error, error_class) = match provider
            .complete(system_prompt_for(name), &spec.payload.text, &config)
            .await
        {
            Ok(c) => (
                Some(CompletionEvidence {
                    cap: DIALECT_PROBE_CAP,
                    telemetry: c.telemetry,
                }),
                None,
                None,
            ),
            Err(ProviderError::EmptyCompletion { telemetry, cap, .. }) => {
                (Some(CompletionEvidence { cap, telemetry }), None, None)
            }
            // `Environment` here means "not this run's subject", not "the backend is
            // down" — see the doc comment above. A crate defect surfacing through this
            // one completion is not distinguished from a transport failure, on purpose.
            Err(e) => (None, Some(e.to_string()), Some(ErrorClass::Environment)),
        };
        // Same wait as `run_once`: the record of the completion's body may land a moment after
        // the client read its last byte.
        let settled = proxy.settle(RECORD_SETTLE_TIMEOUT).await;
        RunResult {
            run: spec.id,
            outcome: RunOutcome::Complete,
            report: None,
            error,
            error_class,
            reported_endpoint_down: false,
            account_refusal: None,
            vendor_probe_blocked: None,
            records: proxy.records_since(mark),
            proxy_degraded: proxy.is_degraded() || !settled,
            records_unsettled: !settled,
            attempts: 1,
            budget_exceeded: None,
            injected_agent: None,
            completion,
            wall_clock: None,
        }
    }

    /// One direct completion through the NATIVE Ollama wire, pointed at the proxy, carrying
    /// this run's [`RunSpec::reasoning`] and the crate's default output cap — `S-EE8` and
    /// `S-EE10` read whether the model measured honoured the control, never a cut.
    ///
    /// # Which seat, and why it is fixed rather than read from the config
    ///
    /// The LAST seat of [`RunSpec::seats`], which for these two runs is a single seat this
    /// module builds with the model the property was MEASURED against
    /// ([`native_reasoning_seat`]) — never a configured one. The property is per model: a
    /// profile that swaps its cheap seats for cheaper ones must not silently start measuring a
    /// different model's behaviour under a name that still says `S-EE8`.
    ///
    /// # What becomes evidence
    ///
    /// The same two cases as [`Self::complete_once`]: a completion the crate returned, and one
    /// it classified as empty, both carrying the whole telemetry. Any other failure travels as
    /// the error and the scenario skips naming it.
    ///
    /// # Parameters
    ///
    /// * `proxy` — the spy every request goes through.
    /// * `spec` — the run: its fixed seat, payload and reasoning control.
    /// * `mark` — the proxy mark taken before the run, so `records` is this run's traffic.
    async fn complete_once_native(proxy: &mut SpyProxy, spec: &RunSpec, mark: usize) -> RunResult {
        let Some(seat) = spec.seats.last() else {
            return RunResult::cannot_test(spec.id, "no seats configured".to_string());
        };
        let name = match seat.agent_name() {
            Ok(n) => n,
            Err(e) => return RunResult::cannot_test(spec.id, e.to_string()),
        };
        let provider = match OllamaProvider::with_timeout(
            proxy.base_url(),
            &seat.model,
            DEFAULT_CLIENT_TIMEOUT,
        ) {
            Ok(p) => p,
            Err(e) => return RunResult::cannot_test(spec.id, e.to_string()),
        };
        let config = CompletionConfig::default()
            .with_reasoning(spec.reasoning)
            .with_reasoning_trace(spec.trace);
        let (completion, error, error_class) = match provider
            .complete(system_prompt_for(name), &spec.payload.text, &config)
            .await
        {
            Ok(c) => (
                Some(CompletionEvidence {
                    cap: config.max_tokens,
                    telemetry: c.telemetry,
                }),
                None,
                None,
            ),
            Err(ProviderError::EmptyCompletion { telemetry, cap, .. }) => {
                (Some(CompletionEvidence { cap, telemetry }), None, None)
            }
            // Same narrower `Environment` label as `complete_once`: the only question this
            // run asks is whether the control reached the backend, and neither a transport
            // failure nor a genuine crate defect answers it.
            Err(e) => (None, Some(e.to_string()), Some(ErrorClass::Environment)),
        };
        // Same wait as `run_once`: the record of the completion's body may land a moment after
        // the client read its last byte.
        let settled = proxy.settle(RECORD_SETTLE_TIMEOUT).await;
        RunResult {
            run: spec.id,
            outcome: RunOutcome::Complete,
            report: None,
            error,
            error_class,
            reported_endpoint_down: false,
            account_refusal: None,
            vendor_probe_blocked: None,
            records: proxy.records_since(mark),
            proxy_degraded: proxy.is_degraded() || !settled,
            records_unsettled: !settled,
            attempts: 1,
            budget_exceeded: None,
            injected_agent: None,
            completion,
            wall_clock: None,
        }
    }

    /// The invalid-key run: probes the vendor without a credential, then sends the trio's one
    /// request carrying a key that is invalid on purpose.
    ///
    /// # Why it bypasses the proxy
    ///
    /// This is the harness's second deliberate exception to "every request goes through the
    /// proxy" (the first is the direct half of the transparency probe). The proxy forwards to
    /// ONE upstream, the local Ollama daemon, which signs with its own session and never
    /// relays a bearer; a second upstream for one request that costs no credit would be new
    /// code in the most delicate piece of the harness, to observe something the scenario does
    /// not read. `S-AR1` judges what `analyze()` returned and the causes the crate wrote,
    /// never the wire, so `records` stays empty for this run.
    ///
    /// # Parameters
    ///
    /// * `spec` — the run: its payload and dispatch mode.
    async fn run_invalid_key(spec: &RunSpec) -> RunResult {
        run_invalid_key_against(
            REMOTE_OPENAI_COMPAT_BASE_URL,
            &spec.payload.text,
            spec.dispatch.clone(),
        )
        .await
    }
}

/// The crate's own system prompt for a seat, for the run that speaks to one provider
/// directly and so has no `Agent` to supply it.
///
/// # Parameters
///
/// * `name` — the seat.
fn system_prompt_for(name: AgentName) -> &'static str {
    match name {
        AgentName::Melchior => prompts::melchior_prompt(),
        AgentName::Balthasar => prompts::balthasar_prompt(),
        AgentName::Caspar => prompts::caspar_prompt(),
    }
}

/// The model the transparency probe asks about.
///
/// Any model name works — the probe compares the two halves against each other,
/// not against a correct answer — so this one is a constant rather than
/// configuration nobody would ever change.
const PROBE_MODEL: &str = "smoke-transparency-probe";

/// ONE `POST /api/show`, sent verbatim, returning the STATUS and the raw body so
/// a scenario can compare both.
///
/// The status travels with the body because the transparency claim covers it:
/// bytes relayed faithfully under a different status are not the answer the
/// backend gave.
///
/// # Parameters
///
/// * `base` — the address to send to: the proxy for one half, the backend for
///   the other.
/// * `body` — the body to send, THE SAME for both halves.
///
/// # Errors
///
/// Any transport failure. The caller turns it into "the probe did not run",
/// which is a SKIP rather than a failure.
/// Whether the transparency probe has anything to say about this invocation.
///
/// Derived from the runs that are about to execute, never from the flag that
/// selected them. `RunSpec::all` already returns only the offline run
/// under `--no-backend`, so reading the specs cannot disagree with what is
/// executed, while a second reading of the flag can — and this decides whether
/// the harness's one deliberate bypass of the proxy is used at all.
///
/// # Parameters
///
/// * `runs` — the ids of the runs this invocation will execute.
///
/// # Complexity
///
/// `O(n)` in `runs.len()`.
fn probe_is_in_scope(runs: &[RunId]) -> bool {
    runs.iter().any(|r| r.uses_backend())
}

/// The window a single probe half is given before it is abandoned.
///
/// `Config::probe_timeout` rather than a constant of its own: it is the value
/// an operator already sets for *how long a trivial request may take before the
/// harness stops waiting on this endpoint*, and the transparency probe asks
/// exactly that question of the same endpoint. A second knob would let the two
/// drift apart with nothing to say which one an operator meant.
///
/// # Parameters
///
/// * `cfg` — the loaded configuration.
fn probe_window(cfg: &Config) -> Duration {
    cfg.probe_timeout()
}

async fn show_request(
    base: &str,
    body: &str,
    within: Duration,
) -> Result<(u16, Vec<u8>), reqwest::Error> {
    let response = reqwest::Client::builder()
        .referer(false)
        .timeout(within)
        .build()?
        .post(format!("{base}/api/show"))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await?;
    // Read BEFORE consuming the response into its body, which takes ownership.
    let status = response.status().as_u16();
    response.bytes().await.map(|b| (status, b.to_vec()))
}

/// Sends one request to the native completions endpoint and returns its status and body.
///
/// Sibling of [`show_request`] rather than a generalisation of it: the two hit different paths
/// and one of them is deliberately malformed, so a shared helper taking a path would invite the
/// malformed body to be sent somewhere it was never measured against.
///
/// # Parameters
///
/// * `base` — the endpoint root.
/// * `body` — the request body, verbatim.
/// * `within` — the timeout for the whole exchange.
///
/// # Errors
///
/// Any transport failure, which the caller reads as "the probe did not run".
async fn chat_request(
    base: &str,
    body: &str,
    within: Duration,
) -> Result<(u16, Vec<u8>), reqwest::Error> {
    let response = reqwest::Client::builder()
        .referer(false)
        .timeout(within)
        .build()?
        .post(format!("{base}/api/chat"))
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .await?;
    // Read BEFORE consuming the response into its body, which takes ownership.
    let status = response.status().as_u16();
    response.bytes().await.map(|b| (status, b.to_vec()))
}

/// The result of a run that reached its time cap.
///
/// # Parameters
///
/// * `run` — which run ran out of time.
/// * `cap` — the budget it was given.
/// * `injected_agent` — the seat this run injected into, if any.
fn timed_out(run: RunId, cap: Duration, injected_agent: Option<AgentName>) -> RunResult {
    RunResult {
        run,
        outcome: RunOutcome::TimedOut,
        budget_exceeded: Some(cap),
        report: None,
        error: None,
        error_class: None,
        reported_endpoint_down: false,
        account_refusal: None,
        vendor_probe_blocked: None,
        records: Vec::new(),
        proxy_degraded: false,
        records_unsettled: false,
        attempts: 1,
        injected_agent,
        completion: None,
        wall_clock: None,
    }
}

/// Which seat a run injected into, resolved from the injection's model.
///
/// Returns `None` when the run injected nothing, and also when the injected
/// model matches no seat — which is a configuration mistake, not an agent.
///
/// **And `None` when the run injected MORE THAN ONE model.** The field answers
/// "which seat", and the two endpoint runs cut two seats or every model there is,
/// so there is no single honest answer: naming the first would be a half-truth
/// about a run that a reader could act on. No scenario reading those runs asks
/// the question — their evidence is the report and the typed error — so the
/// field stays what its name promises for the runs that do.
///
/// # The match is EXACT on both sides, and it has to stay that way
///
/// This resolves the seat by `s.model == model`, and the proxy decides which
/// requests to fail by comparing the same name against the `"model"` field it
/// parses out of the body — also with `==`, never containment. Two configured
/// models where one name is a PREFIX or SUBSTRING of the other are therefore
/// still told apart, and the current trio would be fine even if they were not.
///
/// It is written down because the two comparisons live in different modules
/// and neither mentions the other. If either ever loosened to `contains`, the
/// injection would knock out more seats than the scenario asked for while this
/// function kept attributing the failure to one of them — a degradation run
/// that took out two seats, reported against one, and read as the crate
/// degrading badly rather than as the harness over-injecting.
fn injected_agent(spec: &RunSpec) -> Option<AgentName> {
    // `Injection::models` is the one exhaustive enumeration of what each variant names; a
    // variant added without a model has to say so THERE, not be attributed to none here.
    let mut models = spec.injection.as_ref()?.models();
    let model = models.next()?;
    if models.next().is_some() {
        return None;
    }
    spec.seats
        .iter()
        .find(|s| s.model == model)
        .and_then(|s| s.agent_name().ok())
}

/// Renders a crate error for a scenario to read.
///
/// Kept as one function so every run renders a failure the same way, rather than
/// each call site choosing its own wording.
fn render_error(e: &MagiError) -> String {
    e.to_string()
}

/// Whether a typed failure is the crate's endpoint-down abort — see
/// [`RunContext::reported_endpoint_down`] for why the class alone cannot say.
///
/// # Parameters
///
/// * `e` — the failure `analyze()` returned.
fn is_endpoint_down(e: &MagiError) -> bool {
    matches!(e, MagiError::EndpointDown { .. })
}

/// The vendor endpoint the invalid-key run talks to: Ollama's OpenAI-compatible API, reached
/// directly and never through the proxy.
pub(crate) const REMOTE_OPENAI_COMPAT_BASE_URL: &str = "https://ollama.com/v1";

/// The key the invalid-key run sends. Invalid on purpose and legible as such: it is not a
/// secret, it is never replaced by a real key, and it is never read from the environment or
/// the configuration. If a vendor ever accepted it, `S-AR1` says so (`OBSERVED`) rather than
/// hiding it.
pub(crate) const DELIBERATELY_INVALID_API_KEY: &str = "magi-smoke-deliberately-invalid-key";

/// The model the invalid-key run names, in the vendor's own spelling (no `-cloud` suffix,
/// which belongs to the local daemon). It does not decide the verdict: any answer other than
/// 401 or 402 is recorded as an observation.
pub(crate) const INVALID_KEY_MODEL: &str = "gpt-oss:120b";

/// One lineage per seat of the invalid-key trio. The trio has no rotation pool, so they only
/// satisfy the builder's contract.
pub(crate) const INVALID_KEY_LINEAGES: [&str; 3] =
    ["invalid-key-a", "invalid-key-b", "invalid-key-c"];

/// How the crate renders an `Auth` error that carries a status: `auth error {status}`.
const AUTH_ERROR_MARKER: &str = "auth error ";

/// How the crate renders an `Http` error: `http error {status}`.
const HTTP_ERROR_MARKER: &str = "http error ";

/// How many digits an HTTP status has.
const STATUS_DIGITS: usize = 3;

/// The longest the credential-free probe waits for the vendor before reporting no answer.
pub(crate) const VENDOR_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Reads what a typed failure said, by variant and never by its rendered text.
///
/// The causes and the not-dispatched count come from the `partial` of the four variants that
/// carry one; any other error reads as empty. `configured_endpoint` is left `None`: only the
/// run knows which endpoint it configured.
///
/// # Parameters
///
/// * `e` — the failure `analyze()` returned.
fn refusal_reading_of(e: &MagiError) -> RefusalReading {
    let (refused, endpoints, partial) = match e {
        MagiError::AccountRefused {
            endpoints, partial, ..
        } => (true, endpoints.clone(), Some(partial)),
        MagiError::InsufficientAgents { partial, .. }
        | MagiError::EndpointDown { partial, .. }
        | MagiError::CrateDefect { partial, .. } => (false, Vec::new(), Some(partial)),
        _ => (false, Vec::new(), None),
    };
    RefusalReading {
        refused,
        endpoints,
        causes: partial
            .map(|p| p.causes.values().cloned().collect())
            .unwrap_or_default(),
        not_dispatched: partial.map_or(0, |p| p.not_dispatched.len()),
        configured_endpoint: None,
    }
}

/// The HTTP status a per-seat cause carries, when the crate wrote one.
///
/// Finds the FIRST occurrence (lowest position, whichever marker) of `auth error ` or
/// `http error ` and returns the three ASCII digits right after it, provided the text then ends
/// or continues with a non-digit. Anything else is `None`: a number elsewhere in the text, a
/// four-digit run, or an `Auth` error without a status (`auth error: …`, crate-authored text).
///
/// # Parameters
///
/// * `cause` — one per-seat cause, as the crate rendered it.
///
/// # Complexity
///
/// `O(n)` in the length of `cause`.
pub(crate) fn http_status_in(cause: &str) -> Option<u16> {
    let (at, marker) = [AUTH_ERROR_MARKER, HTTP_ERROR_MARKER]
        .into_iter()
        .filter_map(|marker| cause.find(marker).map(|at| (at, marker)))
        .min_by_key(|(at, _)| *at)?;
    let rest = &cause.as_bytes()[at + marker.len()..];
    let digits = rest.get(..STATUS_DIGITS)?;
    if !digits.iter().all(u8::is_ascii_digit)
        || rest.get(STATUS_DIGITS).is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// One provider speaking to the vendor with the invalid key.
///
/// Shared by [`build_invalid_key_magi`] and [`invalid_key_endpoint`], so the endpoint the
/// error names and the endpoint the run configured come from one construction.
///
/// # Errors
///
/// The provider's own failure to build (bad URL), rendered.
fn invalid_key_provider(base_url: &str, model: &str) -> Result<OpenAiCompatibleProvider, String> {
    OpenAiCompatibleProvider::with_dialect(
        base_url,
        model,
        Some(DELIBERATELY_INVALID_API_KEY.to_string()),
        Dialect::MaxTokens,
        DEFAULT_CLIENT_TIMEOUT,
    )
    .map_err(|e| e.to_string())
}

/// Builds the invalid-key trio: three `OpenAiCompatibleProvider`s, one per seat, each carrying
/// [`DELIBERATELY_INVALID_API_KEY`] as its bearer, with no rotation pool and no retry wrapper.
///
/// `min_agents` equals the number of seats, so the quorum is unreachable after the first seat
/// that answers without a verdict: with the seats dispatched serially the run sends ONE request
/// while the vendor refuses the key (401, 402, 403, 400, 429, 5xx or a network failure: the
/// count is `0 + 2 < 3`). If the vendor accepted the key and answered, the quorum would stay
/// reachable and all three seats would be dispatched, up to six requests when a successful
/// answer is malformed and triggers the corrective retry.
///
/// That count rests on a second fact: a provider error (401/402/403/5xx/network) does not
/// trigger the seat's corrective retry, which only runs after a successful but malformed
/// answer. If that changed, a vendor answering 5xx would cost two requests.
///
/// # Parameters
///
/// * `base_url` — the vendor's OpenAI-compatible base URL; tests point it at a local stub.
/// * `model` — the model every seat names.
/// * `dispatch` — how the seats are dispatched; the run uses serial.
///
/// # Errors
///
/// A provider that does not build, or a builder that refuses the trio, rendered.
pub fn build_invalid_key_magi(
    base_url: &str,
    model: &str,
    dispatch: DispatchMode,
) -> Result<Magi, String> {
    let default: Arc<dyn LlmProvider> = Arc::new(invalid_key_provider(base_url, model)?);
    let mut builder = MagiBuilder::new(default);
    let seats = [AgentName::Melchior, AgentName::Balthasar, AgentName::Caspar];
    for (name, lineage) in seats.into_iter().zip(INVALID_KEY_LINEAGES) {
        let provider: Arc<dyn LlmProvider> = Arc::new(invalid_key_provider(base_url, model)?);
        builder = builder.with_agent(name, provider, Lineage::new(lineage));
    }
    let mut consensus = ConsensusConfig::default();
    consensus.min_agents = INVALID_KEY_LINEAGES.len();
    builder
        .with_dispatch_mode(dispatch)
        .with_consensus_config(consensus)
        .build()
        .map_err(|e| e.to_string())
}

/// The endpoint the invalid-key providers render as: the `Display` of the `EndpointId` the
/// error will name, so the expected origin comes from the configured URL and is never retyped.
///
/// # Parameters
///
/// * `base_url` — the vendor's base URL, as configured.
/// * `model` — the model the providers name.
///
/// # Errors
///
/// A provider that does not build, rendered.
pub fn invalid_key_endpoint(base_url: &str, model: &str) -> Result<Option<String>, String> {
    Ok(invalid_key_provider(base_url, model)?
        .endpoint()
        .map(|endpoint| endpoint.to_string()))
}

/// What a credential-free probe's answer means for the invalid-key question.
///
/// Only silence and server errors block it: any status below 500 (a 401, a 404, a redirect)
/// proves the vendor is up.
///
/// # Parameters
///
/// * `probe` — the probe's result: `Ok(status)` for any HTTP answer, `Err(text)` for none.
pub(crate) fn vendor_probe_block(probe: Result<u16, String>) -> Option<VendorProbeBlock> {
    match probe {
        Ok(status) if status < SERVER_ERROR_FLOOR => None,
        Ok(status) => Some(VendorProbeBlock::ServerError(status)),
        Err(text) => Some(VendorProbeBlock::NoAnswer(text)),
    }
}

/// The first HTTP status that is a server error.
const SERVER_ERROR_FLOOR: u16 = 500;

/// One `GET` to the vendor's base URL with no credential, no body and no redirect following.
///
/// It asks whether the HOST answers, not whether the completions route works.
///
/// # Parameters
///
/// * `base_url` — the vendor's base URL.
///
/// # Errors
///
/// The transport failure, rendered: no connection, a timeout, a TLS failure.
async fn probe_vendor(base_url: &str) -> Result<u16, String> {
    let client = reqwest::Client::builder()
        .referer(false)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(VENDOR_PROBE_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    client
        .get(base_url)
        .send()
        .await
        .map(|response| response.status().as_u16())
        .map_err(|e| e.to_string())
}

/// A finished run that never touched the proxy: nothing recorded, nothing read yet.
///
/// # Parameters
///
/// * `run` — which run this is.
fn unproxied_result(run: RunId) -> RunResult {
    RunResult {
        outcome: RunOutcome::Complete,
        error: None,
        error_class: None,
        ..RunResult::cannot_test(run, String::new())
    }
}

/// The invalid-key run against `base_url`: probe the vendor without a credential, then (only if
/// it answered below 500) ask once with the invalid key.
///
/// A vendor that did not answer the probe is never sent the key: the run returns at once with
/// `vendor_probe_blocked` set and an environment error naming why. Otherwise the trio runs and
/// the typed failure is kept, with the endpoint the providers were configured with, so the
/// scenario can compare it against the one the error names.
///
/// # Parameters
///
/// * `base_url` — the vendor's base URL; tests point it at a local stub.
/// * `payload` — the content to analyse.
/// * `dispatch` — how the seats are dispatched.
async fn run_invalid_key_against(
    base_url: &str,
    payload: &str,
    dispatch: DispatchMode,
) -> RunResult {
    let run = RunId::AccountRefusedInvalidKey;
    if let Some(block) = vendor_probe_block(probe_vendor(base_url).await) {
        let detail = match &block {
            VendorProbeBlock::NoAnswer(text) => text.clone(),
            VendorProbeBlock::ServerError(status) => format!("server error {status}"),
        };
        return RunResult {
            error: Some(format!("vendor probe: {detail}")),
            error_class: Some(ErrorClass::Environment),
            vendor_probe_blocked: Some(block),
            ..unproxied_result(run)
        };
    }
    let configured_endpoint = match invalid_key_endpoint(base_url, INVALID_KEY_MODEL) {
        Ok(endpoint) => endpoint,
        Err(e) => return RunResult::cannot_test(run, e),
    };
    let magi = match build_invalid_key_magi(base_url, INVALID_KEY_MODEL, dispatch) {
        Ok(magi) => magi,
        Err(e) => return RunResult::cannot_test(run, e),
    };
    match magi.analyze(&Mode::Design, payload).await {
        Ok(report) => RunResult {
            report: Some(report),
            ..unproxied_result(run)
        },
        Err(e) => {
            let mut reading = refusal_reading_of(&e);
            reading.configured_endpoint = configured_endpoint;
            RunResult {
                error: Some(render_error(&e)),
                error_class: Some(classify_error(&e)),
                reported_endpoint_down: is_endpoint_down(&e),
                account_refusal: Some(reading),
                ..unproxied_result(run)
            }
        }
    }
}

/// Which of the two things a typed failure means — see [`ErrorClass`].
///
/// # The two that are NOT the crate's, and nothing else
///
/// `EndpointDown` and `InsufficientAgents` are the crate reporting, correctly,
/// that the world around it failed: no lineage was reachable, or too few seats
/// survived to reach consensus. A backend that dies AFTER the preflight is a
/// limitation this harness declares in its own README, so reading either as a
/// verdict sends whoever ran it into the crate to find nothing.
///
/// # Why the catch-all is `CrateFailure` and not the other way round
///
/// `MagiError` is `#[non_exhaustive]`, so this match needs a default, and the
/// two defaults are not symmetric. Defaulting to `Environment` would let a
/// variant added later — one that really is the crate breaking — leave as a
/// skip nobody investigates, which is the failure this split was written to
/// close. Defaulting here costs at worst one investigation that finds the
/// classification, not the crate, to be out of date.
///
/// # Parameters
///
/// * `e` — the failure `analyze()` returned.
fn classify_error(e: &MagiError) -> ErrorClass {
    match e {
        MagiError::EndpointDown { .. }
        | MagiError::InsufficientAgents { .. }
        | MagiError::AccountRefused { .. } => ErrorClass::Environment,
        _ => ErrorClass::CrateFailure,
    }
}

/// Builds a `Magi` whose time relations are ABSURD — a one-second agent ceiling against a
/// five-minute client timeout, the relation F-3 declares broken — so a scenario can assert that
/// NO time value makes construction fail.
///
/// Uses the same external stub as the `NoBackend` run: it touches no network.
///
/// # Parameters
///
/// * `ceiling` — the agent ceiling to impose, however unreasonable.
pub fn build_with_absurd_timings(ceiling: Duration) -> Result<Magi, String> {
    MagiBuilder::new(Arc::new(external::AlwaysFailsExternally) as Arc<dyn LlmProvider>)
        .with_timeout(ceiling)
        .build()
        .map_err(|e| e.to_string())
}

/// Reads the time budget off a built `Magi` plus the SHIPPED defaults.
///
/// # Why the defaults and not this session's retry config
///
/// The harness does NOT wrap its providers in `RetryProvider`, so no `RetryConfig` participates
/// in its runs. What the axis-F scenarios check is a property of the values the crate SHIPS, and
/// reading them from `Default` says exactly that rather than implying a configuration this
/// session made.
pub fn shipped_timings() -> Option<Timings> {
    // Built against the external stub, which touches no network: what the axis-F scenarios check
    // is a property of the values the crate SHIPS, so the trio only has to exist to be read.
    // The harness configures no fallback pool, hence zero rotations.
    let magi = MagiBuilder::new(Arc::new(external::AlwaysFailsExternally) as Arc<dyn LlmProvider>)
        .build()
        .ok()?;
    Some(timings_of(&magi))
}

/// See [`shipped_timings`], its only caller. Private: a `pub` helper with one in-crate caller
/// is surface without a consumer.
fn timings_of(magi: &Magi) -> Timings {
    let r = RetryConfig::default();
    Timings {
        worst_case_per_seat: magi.worst_case_per_seat(),
        // The trio `shipped_timings` builds has no fallback pool — unlike the ones
        // `build_magi_against` makes for the backend runs — so there is nothing to rotate to.
        rotations_configured: 0,
        schema_retry: MagiConfig::default().retry_on_schema_error,
        agent_ceiling: MagiConfig::default().timeout,
        retry_client_timeout: DEFAULT_CLIENT_TIMEOUT,
        retry_limited_max: r.limited_max_retries,
        retry_base_delay: r.base_delay,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Too few seats left to reach consensus is the crate telling the truth about the
    // world around it, not `analyze()` breaking; reading it as a crate failure sends
    // whoever runs this into the crate over a backend that died. The variant can no
    // longer be built by literal outside the crate, so a real run produces it, as the
    // test after this one does for its sibling `EndpointDown`.
    #[tokio::test]
    async fn a_real_insufficient_agents_is_an_environment_failure() {
        let stub: Arc<dyn LlmProvider> = Arc::new(crate::external::AlwaysFailsExternally);
        let magi = MagiBuilder::new(Arc::clone(&stub)).build().unwrap();
        let err = magi
            .analyze(&Mode::CodeReview, "fn main() {}")
            .await
            .unwrap_err();
        assert!(matches!(err, MagiError::InsufficientAgents { .. }));
        assert_eq!(classify_error(&err), ErrorClass::Environment);
    }

    /// The sibling of the test above. A dead endpoint is the crate reporting the world, not
    /// failing: built the way the `EndpointDown` run builds it (the default trio and pool on
    /// `OllamaProvider`), against a port that refuses every connection at once.
    #[tokio::test]
    async fn a_real_endpoint_down_is_an_environment_failure() {
        let cfg = Config::default();
        let magi = build_magi_against(
            "http://127.0.0.1:1",
            &cfg.seats,
            &cfg.fallbacks,
            ProviderKind::Ollama,
            ReasoningControl::Default,
            false,
            DispatchMode::Parallel,
        )
        .expect("the default trio builds");
        let err = magi
            .analyze(&Mode::CodeReview, "fn main() {}")
            .await
            .unwrap_err();
        assert!(is_endpoint_down(&err), "expected EndpointDown, got {err}");
        assert_eq!(classify_error(&err), ErrorClass::Environment);
    }

    /// A backend that refuses the account (HTTP 402 out of credits) is the world, not the
    /// crate: built against a local stub that answers `402` to everything, with an empty pool
    /// so the run takes the rotating path that reports the refusal.
    #[tokio::test]
    async fn an_account_refusal_is_an_environment_failure() {
        let stub = crate::testkit::stub_that_answers_status(402).await;
        let mk = |model: &str| -> Arc<dyn LlmProvider> {
            Arc::new(
                OpenAiCompatibleProvider::with_dialect(
                    stub.url(),
                    model,
                    None,
                    Dialect::MaxTokens,
                    DEFAULT_CLIENT_TIMEOUT,
                )
                .expect("the stub URL is valid"),
            )
        };
        let magi = MagiBuilder::new(mk("d"))
            .with_agent(AgentName::Melchior, mk("m"), Lineage::new("alibaba"))
            .with_agent(AgentName::Balthasar, mk("b"), Lineage::new("moonshot"))
            .with_agent(AgentName::Caspar, mk("c"), Lineage::new("deepseek"))
            .with_fallback_pool(FallbackPool::builder().build())
            .build()
            .unwrap();
        let err = magi
            .analyze(&Mode::CodeReview, "fn main() {}")
            .await
            .unwrap_err();
        assert!(matches!(err, MagiError::AccountRefused { .. }), "{err:?}");
        assert_eq!(classify_error(&err), ErrorClass::Environment);
    }

    #[test]
    fn everything_else_is_the_crate_s_own_failure() {
        // The other side of the same split, and the DEFAULT for a variant added
        // later: `MagiError` is `#[non_exhaustive]`, so an unrecognised failure
        // must land where somebody looks at it.
        assert_eq!(
            classify_error(&MagiError::Validation("bad input".to_string())),
            ErrorClass::CrateFailure
        );
        assert_eq!(
            classify_error(&MagiError::Deserialization("not json".to_string())),
            ErrorClass::CrateFailure
        );
    }

    #[test]
    fn the_transparency_probe_is_out_of_scope_when_no_run_uses_the_backend() {
        // `--no-backend` promises the harness reaches no network. The probe was
        // primed unconditionally, so that invocation sent two requests — one
        // through the proxy, one STRAIGHT at the endpoint, which is the one
        // deliberate bypass in the whole harness — at exactly the moment the
        // operator asked for none.
        //
        // Derived from the SPECS rather than from the flag: `all`
        // already returns only the offline run under `--no-backend`, so reading
        // the specs cannot disagree with what is about to be executed, while a
        // second reading of the flag can.
        let offline_only = [RunId::NoBackend];
        let with_backend = [RunId::NoBackend, RunId::HappySmall];
        assert!(
            !probe_is_in_scope(&offline_only),
            "no run touches the backend, so there is nothing for a transparency probe to \
             compare and no reason to send its two requests"
        );
        assert!(
            probe_is_in_scope(&with_backend),
            "a run that uses the backend needs the probe, or the scenario reading it can only \
             report that it could not be tested"
        );
    }

    #[tokio::test]
    async fn the_transparency_probe_gives_up_instead_of_waiting_forever() {
        // `reqwest` applies NO timeout unless one is set, so the probe's two
        // requests had no bound of their own. A backend that accepts the
        // connection and never answers would hang them, and this runs BEFORE
        // the first run — so it is outside every per-run budget, which is the
        // only other thing that would have cut it.
        let stub = crate::testkit::stub_that_is_always_slow().await;
        let started = std::time::Instant::now();
        let answered = show_request(&stub.url(), "{}", Duration::from_millis(50)).await;
        assert!(
            answered.is_err(),
            "a backend slower than the window must leave the probe with nothing, which makes \
             the scenario reading it SKIP"
        );
        assert!(
            started.elapsed() < Duration::from_millis(400),
            "the probe waited {:?}, so its own bound is not what stopped it",
            started.elapsed()
        );
    }

    #[test]
    fn a_timed_out_run_reports_its_cap_verbatim() {
        // `tokio::time::timeout` fires AT the cap, so an elapsed-time reading
        // taken when it fires IS the budget, give or take scheduling noise —
        // and rendered as an overrun it read as a run that took twice its
        // budget. Nobody measured that: the run was cut before it finished, so
        // how far past its cap it would have gone is unknowable. The cap is what
        // is known, so the cap is what travels.
        //
        // **What this pins and what it does not.** It pins that the value is
        // carried through untransformed. That the CALL SITE hands it the cap and
        // not a clock reading is structural rather than asserted here: `attempt`
        // no longer takes an `Instant`, so `cap` is the only `Duration` in scope
        // to pass. Observing the call site would mean driving a real run against
        // a stub past its budget, which costs more than the property is worth.
        let cap = Duration::from_secs(300);
        let result = timed_out(RunId::Large62k, cap, None);
        assert_eq!(
            result.budget_exceeded,
            Some(cap),
            "the cap must arrive unchanged, not scaled or re-derived"
        );
    }

    #[test]
    fn an_inconclusive_run_is_retried_exactly_once() {
        // Two attempts, never three: a second retry doubles the cost of the most
        // expensive thing the harness does for a third identical answer.
        assert_eq!(attempts_for(&RunOutcome::TimedOut), 2);
        assert_eq!(attempts_for(&RunOutcome::PanickedInHarness), 2);
    }

    #[test]
    fn a_run_that_produced_a_verdict_is_never_retried() {
        // A deterministic content failure surfaces as a verdict; retrying it
        // burns a second full run to arrive at the same place.
        assert_eq!(attempts_for(&RunOutcome::Complete), 1);
    }

    #[test]
    fn a_panic_in_the_crate_is_a_verdict_and_is_not_retried_either() {
        // The crate broke, and that is exactly what the harness came to find.
        // Retrying it is the same waste as retrying a completed run.
        assert_eq!(attempts_for(&RunOutcome::PanickedInCrate), 1);
    }

    #[test]
    fn a_run_that_could_not_start_is_never_retried() {
        // The bug this pins: `cannot_test` reported `Crashed`, which IS
        // inconclusive, so `execute_one` retried a configuration fault that
        // reproduces identically. Its own rustdoc said the opposite.
        assert_eq!(attempts_for(&RunOutcome::CannotTest), 1);
    }

    #[test]
    fn each_run_carries_a_declared_time_budget_with_its_measured_origin() {
        // These are CAPS, not predictions: a run that reaches one reports a TIME
        // failure, never a verdict about the crate.
        let c = Config::default();
        assert_eq!(c.budget(RunId::HappySmall), Duration::from_secs(120));
        assert_eq!(c.budget(RunId::Large62k), Duration::from_secs(300));
        assert_eq!(c.budget(RunId::Rotation), Duration::from_secs(180));
        assert_eq!(c.budget(RunId::NoBackend), Duration::from_secs(30));
    }

    #[test]
    fn cannot_test_is_a_skip_with_a_reason_not_a_silent_empty_result() {
        let r = RunResult::cannot_test(RunId::HappySmall, "no seats configured".into());
        assert!(r.report.is_none());
        assert_eq!(r.error.as_deref(), Some("no seats configured"));
        assert_eq!(
            r.attempts, 1,
            "a config fault reproduces exactly; never retry it"
        );
        // Asserted on the value the CONSTRUCTOR produces, not on the policy in
        // the abstract. The first version of this test checked only the
        // hardcoded `attempts` field, so it stayed green while `cannot_test`
        // reported `Crashed` — an inconclusive outcome that `execute_one`
        // dutifully retried, contradicting this constructor's own rustdoc.
        assert!(
            !r.outcome.is_inconclusive(),
            "cannot_test must not report an outcome the retry rule retries"
        );
        assert_eq!(attempts_for(&r.outcome), 1);
    }

    #[test]
    fn the_no_backend_run_is_the_only_one_returned_when_the_backend_is_off() {
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, true).expect("payload generation");
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].id, RunId::NoBackend);
        assert_eq!(specs[0].providers, ProviderKind::ExternalStub);
        assert!(
            specs[0].injection.is_none(),
            "a run with no backend has no wire to inject on"
        );
    }

    #[test]
    fn the_large_payload_run_is_not_part_of_this_stage() {
        // Launching it would pay for the harness's most expensive run twice per
        // cycle for an assertion nobody has written yet.
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        // It used to be excluded, and the exclusion expired the moment an assertion read it:
        // `S10` certifies that the raised output budget stops costing a seat on the 62 k
        // bundle, and only the large payload can show that.
        assert!(specs.iter().any(|s| s.id == RunId::Large62k));
    }

    #[test]
    fn the_announced_runs_are_the_runs_this_stage_actually_launches() {
        // `stage_e1_run_ids` exists so the preflight can name the runs before a
        // spec is built, and a second hand-written list is precisely what drifts
        // out of step in silence — the announcement used to sum the
        // large-payload run's budget for a run that never launches. This is the
        // comparison that makes the two fail together instead.
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        for no_backend in [false, true] {
            let real: Vec<RunId> = RunSpec::all(&cfg, root, no_backend)
                .expect("payload generation")
                .iter()
                .map(|s| s.id)
                .collect();
            assert_eq!(
                stage_e1_run_ids(no_backend),
                real,
                "the announced run list must BE the launched one, in the same order \
                 (no_backend = {no_backend})"
            );
        }
    }

    #[test]
    fn the_rotation_run_has_somewhere_to_rotate_to() {
        // Without a fallback pool the rotation run is crate-identical to the
        // degradation run: a seat's model fails and nothing takes its place, so
        // the scenario that exists to observe rotation can only report that it
        // could not be tested. It did exactly that until this was wired.
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let rotation = specs
            .iter()
            .find(|s| s.id == RunId::Rotation)
            .expect("the rotation run is part of this stage");
        assert!(
            !rotation.fallbacks.is_empty(),
            "rotation with an empty pool tests nothing"
        );
        for candidate in &rotation.fallbacks {
            assert!(
                cfg.seats.iter().all(|s| s.lineage != candidate.lineage),
                "candidate {:?} shares a lineage with a seat, so rotating to it reaches \
                 the same lineage the run was trying to leave",
                candidate.model
            );
        }
    }

    #[test]
    fn the_degradation_run_has_no_pool_so_the_seat_actually_degrades() {
        // The two injected runs differ ONLY in whether a fallback exists. Give
        // both a pool and the degraded run recovers by rotating, so every
        // assertion about honest degradation reads a run that never degraded.
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let degradation = specs
            .iter()
            .find(|s| s.id == RunId::Degradation)
            .expect("the degradation run is part of this stage");
        assert!(
            degradation.fallbacks.is_empty(),
            "a seat with somewhere to rotate to does not degrade"
        );
        assert!(
            degradation.injection.is_some(),
            "without an injection nothing fails and there is no degradation either"
        );
    }

    #[test]
    fn the_injected_runs_name_a_model_that_is_actually_in_the_trio() {
        // An injection naming a model no seat uses would fire on nothing, and
        // the rotation scenario would pass by never being exercised.
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let injected: Vec<(RunId, &Injection)> = specs
            .iter()
            .filter_map(|s| s.injection.as_ref().map(|i| (s.id, i)))
            .collect();
        assert_eq!(
            injected.len(),
            5,
            "rotation, degradation, the crate-defect run and both endpoint runs inject"
        );
        for (run, inj) in injected {
            for model in inj.models() {
                let is_seat = cfg.seats.iter().any(|s| s.model == model);
                // ONE run may name a candidate, and only alongside every seat: the
                // dead-endpoint run cuts the candidates too, or a seat could rotate its way
                // out of a dead endpoint. Every other injection names a seat, or it would
                // fire on nothing — and a candidate admitted there would be exactly that,
                // since nobody rotates INTO the failed model.
                let is_candidate_of_the_dead_run =
                    run == RunId::EndpointDown && cfg.fallbacks.iter().any(|f| f.model == model);
                assert!(
                    is_seat || is_candidate_of_the_dead_run,
                    "{} injects model {model:?}, which is in no seat",
                    run.as_str()
                );
            }
        }
    }

    /// The blip run cuts exactly `BLIP_SEATS` seats, once each, and the dead-endpoint run
    /// cuts every seat AND every candidate, always.
    ///
    /// The counts are read back from the injection rather than assumed from the spec's
    /// comment: a `take(1)` where `take(2)` belongs would leave the latch unarmed — one
    /// lineage never arms it — and `S-R5a` would pass over a run that tested nothing.
    #[test]
    fn the_endpoint_runs_cut_what_their_scenarios_count_on() {
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let injection_of = |id: RunId| {
            specs
                .iter()
                .find(|s| s.id == id)
                .and_then(|s| s.injection.as_ref())
                .unwrap_or_else(|| panic!("{} injects", id.as_str()))
        };

        let Injection::DropConnection {
            drop_first_n,
            dropped,
        } = injection_of(RunId::EndpointBlip)
        else {
            panic!("the blip run cuts connections");
        };
        assert_eq!(*drop_first_n, 1, "one cut per seat, then forwarded");
        assert_eq!(dropped.len(), BLIP_SEATS);
        assert!(
            dropped
                .keys()
                .all(|m| cfg.seats.iter().any(|s| &s.model == m)),
            "the blip cuts seats, never candidates: {dropped:?}"
        );

        let Injection::DropConnection {
            drop_first_n,
            dropped,
        } = injection_of(RunId::EndpointDown)
        else {
            panic!("the dead-endpoint run cuts connections");
        };
        assert_eq!(*drop_first_n, u32::MAX, "always");
        assert_eq!(
            dropped.len(),
            cfg.seats.len() + cfg.fallbacks.len(),
            "every seat and every candidate: {dropped:?}"
        );

        // And neither run names a single seat as "the" injected one.
        for id in [RunId::EndpointBlip, RunId::EndpointDown] {
            let spec = specs
                .iter()
                .find(|s| s.id == id)
                .expect("both endpoint runs are launched");
            assert_eq!(
                injected_agent(spec),
                None,
                "{} injects several models, so no one seat is the injected one",
                id.as_str()
            );
        }
    }

    /// The two dialect runs are launched, one direct completion each, over the small payload,
    /// with nothing injected and nowhere to rotate — and each names its dialect.
    ///
    /// Read back from the specs rather than from the announcement: the announced list and
    /// the launched one are compared by their own test, so this one only has to pin what the
    /// launched runs ARE. A dialect run given a pool or an injection would be a different
    /// run — the property is what one request carries, and nothing else may vary between
    /// the two.
    #[test]
    fn the_dialect_runs_are_one_direct_completion_each_and_differ_only_in_dialect() {
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let spec_of = |id: RunId| {
            specs
                .iter()
                .find(|s| s.id == id)
                .unwrap_or_else(|| panic!("{} is launched", id.as_str()))
        };
        let legacy = spec_of(RunId::DialectMaxTokens);
        let modern = spec_of(RunId::DialectMaxCompletionTokens);
        assert_eq!(
            legacy.providers,
            ProviderKind::SingleCompletion(Dialect::MaxTokens)
        );
        assert_eq!(
            modern.providers,
            ProviderKind::SingleCompletion(Dialect::MaxCompletionTokens)
        );
        for spec in [legacy, modern] {
            assert!(
                spec.injection.is_none(),
                "{} measures a request, not a failure",
                spec.id.as_str()
            );
            assert!(
                spec.fallbacks.is_empty(),
                "{} has one provider and nowhere to rotate",
                spec.id.as_str()
            );
            assert_eq!(
                spec.payload.bytes, legacy.payload.bytes,
                "both runs send the same payload, or the comparison is not like with like"
            );
            assert!(
                !crate::preflight::is_large_payload(spec.id),
                "the small payload: the property is per completion and the size buys nothing"
            );
        }
    }

    #[test]
    fn an_assertion_that_could_not_be_tested_carries_its_reason() {
        let a = Assertion::skip("the window was measured", "the probe never answered");
        match a.state {
            ScenarioState::Skip(reason) => assert!(reason.contains("probe")),
            other => panic!("expected a Skip carrying its reason, got {other:?}"),
        }
    }

    #[test]
    fn assert_that_names_the_property_on_both_sides() {
        assert_eq!(assert_that("it held", true).state, ScenarioState::Pass);
        assert_eq!(assert_that("it did not", false).state, ScenarioState::Fail);
    }

    /// The settle wait is added once, by [`timed_region_cap`], for every run alike; the serial
    /// formula counting it as well would add it twice.
    #[test]
    fn the_serial_budget_is_every_seat_ceiling_plus_every_probe() {
        assert_eq!(
            serial_dispatch_budget(Duration::from_secs(2_640), 3, 5),
            Duration::from_secs(2_640 * 3 + 5 * 30)
        );
    }

    /// The settle wait runs inside the same `tokio::time::timeout` as the run, configured or
    /// derived, so every cap carries it on top of the run's own budget.
    #[test]
    fn every_run_cap_adds_the_record_settle_wait_to_its_budget() {
        assert_eq!(
            timed_region_cap(Duration::from_secs(120)),
            Duration::from_secs(120) + RECORD_SETTLE_TIMEOUT
        );
    }

    #[test]
    fn the_run_cap_saturates_instead_of_wrapping() {
        assert_eq!(timed_region_cap(Duration::MAX), Duration::MAX);
    }

    #[test]
    fn the_serial_budget_saturates_instead_of_wrapping() {
        assert_eq!(serial_dispatch_budget(Duration::MAX, 3, 5), Duration::MAX);
    }

    /// A count that does not fit in `u32` must saturate, never truncate: `(1 << 32) as u32` is 0,
    /// which would turn an absurd configuration into a budget that reads as safe.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_serial_budget_never_shrinks_when_a_count_exceeds_u32() {
        let huge = usize::try_from(u64::from(u32::MAX) + 1).expect("64-bit target");
        let floor = Duration::from_secs(u64::from(u32::MAX));
        assert!(serial_dispatch_budget(Duration::from_secs(1), huge, 0) >= floor);
        assert!(serial_dispatch_budget(Duration::ZERO, 0, huge) >= floor);
    }

    #[test]
    fn the_serial_run_is_announced_and_launched() {
        assert!(stage_e1_run_ids(false).contains(&RunId::SerialDispatch));
    }

    /// S-D1 skips below `REQUIRED_SEATS` completions, so the serial run must carry exactly that
    /// many seats: one source of truth for the count the scenario expects.
    #[test]
    fn the_serial_dispatch_run_has_the_seats_s_d1_counts() {
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let serial = specs
            .iter()
            .find(|s| s.id == RunId::SerialDispatch)
            .expect("the serial run is specified");
        assert_eq!(serial.seats.len(), crate::preflight::REQUIRED_SEATS);
    }

    #[test]
    fn http_status_in_reads_both_crate_formats_and_nothing_else() {
        let cases: [(&str, Option<u16>); 8] = [
            ("auth error 401", Some(401)),
            ("agent caspar failed: auth error 403", Some(403)),
            ("http error 402", Some(402)),
            ("http error 503", Some(503)),
            ("network error: connection reset after 401 ms", None),
            ("auth error: unknown model alias", None), // `Auth { status: None }`: crate-authored text
            ("http error 4021", None),                 // not exactly three digits
            ("", None),
        ];
        for (cause, want) in cases {
            assert_eq!(http_status_in(cause), want, "{cause:?}");
        }
    }

    #[test]
    fn the_invalid_key_run_is_announced_serial_and_needs_the_network() {
        assert!(RunId::AccountRefusedInvalidKey.uses_backend());
        assert!(stage_e1_run_ids(false).contains(&RunId::AccountRefusedInvalidKey));
        assert!(!stage_e1_run_ids(true).contains(&RunId::AccountRefusedInvalidKey));
        // **: `spec_of` was a local closure of other tests, not a helper; built here the same way.
        let cfg = Config::default();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the manifest dir always has a parent");
        let specs = RunSpec::all(&cfg, root, false).expect("payload generation");
        let spec = specs
            .iter()
            .find(|s| s.id == RunId::AccountRefusedInvalidKey)
            .expect("the invalid-key run is specified");
        assert_eq!(spec.providers, ProviderKind::RemoteInvalidKey);
        assert!(matches!(spec.dispatch, DispatchMode::Serial(_)));
        assert!(spec.fallbacks.is_empty());
        assert!(spec.injection.is_none());
    }

    #[tokio::test]
    async fn a_401_ends_the_invalid_key_trio_in_account_refused_after_one_request() {
        let stub = crate::testkit::stub_that_answers_status(401).await;
        let base = format!("{}/v1", stub.url());
        let magi = build_invalid_key_magi(
            &base,
            INVALID_KEY_MODEL,
            DispatchMode::Serial(SerialOrder::default()),
        )
        .expect("the invalid-key trio builds");
        let err = magi
            .analyze(&Mode::Design, "fn main() {}")
            .await
            .expect_err("an invalid key cannot produce a report");
        let reading = refusal_reading_of(&err);
        assert_eq!(
            stub.received(),
            1,
            "the early quorum cut with min_agents = every seat cuts after the first seat"
        );
        assert_eq!(
            stub.authorizations(),
            vec![format!("Bearer {DELIBERATELY_INVALID_API_KEY}")],
            "the key travels as a bearer, and only once"
        );
        assert!(reading.refused, "{err}");
        assert_eq!(reading.endpoints, vec![stub.url()]);
        // the expected origin comes from the configured URL, rendered by the
        // same `Display` the error uses, so it matches what the error names.
        assert_eq!(
            invalid_key_endpoint(&base, INVALID_KEY_MODEL),
            Ok(Some(stub.url()))
        );
        assert_eq!(reading.not_dispatched, 2);
        assert_eq!(classify_error(&err), ErrorClass::Environment);
    }

    // Drift anchor of the "http error" branch of `http_status_in`, as the 403
    // test below is for "auth error": the cause is text the real crate rendered for a 402, not a literal written here.
    #[tokio::test]
    async fn a_402_ends_the_invalid_key_trio_in_account_refused_and_its_cause_parses() {
        let stub = crate::testkit::stub_that_answers_status(402).await;
        let magi = build_invalid_key_magi(
            &format!("{}/v1", stub.url()),
            INVALID_KEY_MODEL,
            DispatchMode::Serial(SerialOrder::default()),
        )
        .expect("the invalid-key trio builds");
        let err = magi
            .analyze(&Mode::Design, "fn main() {}")
            .await
            .expect_err("a 402 cannot produce a report");
        let reading = refusal_reading_of(&err);
        assert_eq!(stub.received(), 1);
        assert!(reading.refused, "{err}");
        assert_eq!(reading.causes.len(), 1, "{:?}", reading.causes);
        assert_eq!(
            http_status_in(&reading.causes[0]),
            Some(402),
            "{:?}",
            reading.causes
        );
    }

    #[tokio::test]
    async fn a_403_ends_the_invalid_key_trio_without_account_refused_after_one_request() {
        let stub = crate::testkit::stub_that_answers_status(403).await;
        let magi = build_invalid_key_magi(
            &format!("{}/v1", stub.url()),
            INVALID_KEY_MODEL,
            DispatchMode::Serial(SerialOrder::default()),
        )
        .expect("the invalid-key trio builds");
        let err = magi
            .analyze(&Mode::Design, "fn main() {}")
            .await
            .expect_err("a 403 cannot produce a report");
        let reading = refusal_reading_of(&err);
        assert_eq!(
            stub.received(),
            1,
            "a vendor answering 403 still costs one request"
        );
        assert!(!reading.refused, "403 keeps the 4.2.0 route: {err}");
        assert_eq!(reading.causes.len(), 1, "{:?}", reading.causes);
        assert_eq!(
            http_status_in(&reading.causes[0]),
            Some(403),
            "{:?}",
            reading.causes
        );
        assert_eq!(reading.not_dispatched, 2);
    }

    // The probe blocks the question only when the vendor
    // gave no HTTP answer or a server error; any status below 500 (a 401, a 404, even a redirect) proves it is up.
    #[test]
    fn vendor_probe_block_reads_only_silence_and_server_errors_as_blocking() {
        let cases: [(Result<u16, String>, Option<VendorProbeBlock>); 8] = [
            (Ok(200), None),
            (Ok(301), None),
            (Ok(401), None),
            (Ok(404), None),
            (Ok(499), None),
            (Ok(500), Some(VendorProbeBlock::ServerError(500))),
            (Ok(503), Some(VendorProbeBlock::ServerError(503))),
            (
                Err("timed out".to_string()),
                Some(VendorProbeBlock::NoAnswer("timed out".to_string())),
            ),
        ];
        for (probe, want) in cases {
            assert_eq!(vendor_probe_block(probe.clone()), want, "{probe:?}");
        }
    }

    // A vendor answering the probe with a server error is never sent the key: one request, with no credential, and the
    // run says why it did not ask.
    #[tokio::test]
    async fn a_vendor_answering_the_probe_with_503_is_never_sent_the_key() {
        let stub = crate::testkit::stub_that_answers_status(503).await;
        let result = run_invalid_key_against(
            &format!("{}/v1", stub.url()),
            "fn main() {}",
            DispatchMode::Serial(SerialOrder::default()),
        )
        .await;
        assert_eq!(stub.received(), 1, "only the probe reached the vendor");
        assert_eq!(
            stub.authorizations(),
            vec![String::new()],
            "the probe carries no credential"
        );
        assert_eq!(
            result.vendor_probe_blocked,
            Some(VendorProbeBlock::ServerError(503))
        );
        assert!(result.account_refusal.is_none() && result.report.is_none());
        assert!(
            result.error.as_deref().is_some_and(|e| e.contains("503")),
            "{:?}",
            result.error
        );
    }

    // A vendor answering the probe below 500 is then asked, once, with the invalid key.
    #[tokio::test]
    async fn a_vendor_answering_the_probe_below_500_is_then_asked_with_the_invalid_key() {
        let stub = crate::testkit::stub_that_answers_status(401).await;
        let result = run_invalid_key_against(
            &format!("{}/v1", stub.url()),
            "fn main() {}",
            DispatchMode::Serial(SerialOrder::default()),
        )
        .await;
        assert_eq!(
            stub.received(),
            2,
            "the probe, then one request with the invalid key"
        );
        assert_eq!(
            stub.authorizations(),
            vec![
                String::new(),
                format!("Bearer {DELIBERATELY_INVALID_API_KEY}")
            ]
        );
        assert_eq!(result.vendor_probe_blocked, None);
        assert!(
            result.account_refusal.as_ref().is_some_and(|r| r.refused),
            "{:?}",
            result.account_refusal
        );
    }
}
