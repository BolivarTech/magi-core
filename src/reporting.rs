// Author: Julian Bolivar
// Version: 4.2.0
// Date: 2026-09-20

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fmt::Write;

use crate::consensus::{Condition, ConsensusResult, DedupFinding, Dissent};
use crate::provider::{CompletionTelemetry, FinishReason, ReasoningControl, ReasoningState};
use crate::rotation::{AgentRotation, CandidateEligibility};
use crate::schema::{AgentName, AgentOutput, Mode};
use crate::verdict_markers::ExtractionFailureCause;

/// Error returned by `ReportConfig::new_checked` when validation fails.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReportError {
    /// An `agent_titles` value contains non-ASCII characters.
    ///
    /// The field name is either `"display_name"` or `"title"`,
    /// and `agent` identifies which agent's entry failed validation.
    #[non_exhaustive]
    NonAsciiTitle {
        /// The agent whose title failed validation.
        agent: AgentName,
        /// Which field: `"display_name"` or `"title"`.
        field: &'static str,
        /// The invalid value.
        value: String,
    },
    /// `banner_width` is below the minimum required for meaningful rendering.
    ///
    /// The minimum is 8: one `|` border + 6 content bytes + one `|` border.
    #[non_exhaustive]
    BannerTooSmall {
        /// The requested (invalid) width.
        requested: usize,
        /// The minimum accepted width.
        minimum: usize,
    },
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReportError::NonAsciiTitle {
                agent,
                field,
                value,
            } => write!(
                f,
                "agent_titles[{:?}].{} contains non-ASCII characters: {:?}",
                agent, field, value
            ),
            ReportError::BannerTooSmall { requested, minimum } => write!(
                f,
                "banner_width {requested} is below the minimum of {minimum}"
            ),
        }
    }
}

/// Default total width of the ASCII banner in bytes, including the two border `|` characters.
///
/// Equals [`BANNER_INNER`] + 2. Assumes ASCII content for correct visual alignment.
pub const BANNER_WIDTH: usize = 52;

/// Default inner width of the ASCII banner in bytes (between the two border `|` characters).
///
/// Equals [`BANNER_WIDTH`] - 2. All content lines are padded or truncated to exactly this width.
pub const BANNER_INNER: usize = BANNER_WIDTH - 2;

/// Left-justified width of the severity icon column (e.g., `[!!!]`, `[!!]`, `[i]`).
const FINDING_MARKER_WIDTH: usize = 5;

/// Fits `content` into exactly `width` bytes, preserving `preserve_suffix` when truncating.
///
/// # Preconditions (ASCII-only input)
///
/// - `content` and `preserve_suffix` must be ASCII.
///   `debug_assert!(content.is_ascii() && preserve_suffix.is_ascii())`
/// - `width > 0`.
///   `debug_assert!(width > 0)`
/// - `width >= 4`, so one character plus the ellipsis can fit.
///   `debug_assert!(width >= 4, ...)` — see `# Post-condition` for what a smaller width
///   produces (it is defined, just wider than `width`).
/// - `content` should end with `preserve_suffix` when Step 3 runs. This one is **checked at
///   runtime, in every profile**, by `strip_suffix` — not asserted: a violation logs a
///   `tracing::warn!` and degrades to the Step 2 tail cut, so the result is always a
///   truncation of the real input and never carries a suffix the input lacked.
///
/// # Post-condition
///
/// The byte length of the result is:
/// - `content.len()` when `content.len() <= width` (no truncation).
/// - `<= width` when `width >= 4` and truncation occurs. When `content` is ASCII the result is
///   exactly `width` bytes; for non-ASCII input `floor_char_boundary` may snap the cutoff to a
///   slightly smaller value (graceful degradation, no panic).
/// - May exceed `width` when `width < 4` (documented edge case: cannot fit one char + `"..."`).
///   Callers should ensure `width >= 4` for sensible truncation.
///
/// # Algorithm
///
/// 1. If `content.len() <= width`, return `content` unchanged.
/// 2. Fallback (tail-cut) applies when `preserve_suffix` is empty or
///    `preserve_suffix.len() + 3 >= width`:
///    `cutoff = max(1, width.saturating_sub(3))`, return `content[..cutoff] + "..."`.
/// 3. Otherwise prefix-truncate with suffix protected:
///    `prefix_budget = width - 3 - preserve_suffix.len()`,
///    return `prefix_source[..prefix_budget] + "..." + preserve_suffix`.
///
/// # Panics
///
/// **Never from its own slicing, in any profile.** Every cut goes through
/// `floor_char_boundary` or `strip_suffix`, so no byte offset can land inside a codepoint,
/// and a broken Step 3 precondition degrades to the Step 2 tail cut with a
/// `tracing::warn!` — it does not panic and it does not invent text.
///
/// The **three** `debug_assert!`s at the top *are* panics, but only in **debug**, and only
/// for the presentation preconditions (ASCII input, `width > 0`, `width >= 4`). They exist
/// to catch a wrong caller during development; release compiles them out and it stays total.
/// So: a caller bug is loud in dev and degrades gracefully in production, which is the
/// intended split — it is not the same thing as "this function can panic".
///
/// *(`3.0.0` shipped with this section claiming a panic in release when the Step 3
/// precondition was broken. MAGI flagged that a `debug_assert!` leaves release builds
/// unguarded, so that guard became a real one.)*
fn fit_content(content: &str, width: usize, preserve_suffix: &str) -> String {
    debug_assert!(content.is_ascii() && preserve_suffix.is_ascii());
    debug_assert!(width > 0);
    debug_assert!(
        width >= 4,
        "fit_content requires width >= 4 for sensible truncation; got {}",
        width
    );

    const ELLIPSIS: &str = "...";

    // Step 1: no truncation needed
    if content.len() <= width {
        return content.to_string();
    }

    // Step 2: fallback tail-cut when no suffix or suffix + ellipsis fills width
    if preserve_suffix.is_empty() || preserve_suffix.len() + ELLIPSIS.len() >= width {
        return tail_cut(content, width, ELLIPSIS);
    }

    // Step 3: prefix-truncate with suffix protected.
    //
    // `strip_suffix` is what enforces the precondition — NOT a `debug_assert!`, which is
    // what this used to be. The old form lopped `preserve_suffix.len()` bytes off the tail
    // unconditionally, so a release build with the invariant broken would **fabricate**:
    // append a suffix the content never carried. Slicing at that offset could also land
    // inside a codepoint and panic — in a formatter, on the report that IS the product.
    // Degrading to Step 2's tail-cut is honest about what it dropped, and total.
    let Some(prefix_source) = content.strip_suffix(preserve_suffix) else {
        tracing::warn!(
            target: "magi_core::reporting",
            suffix = preserve_suffix,
            "fit_content: content does not end with preserve_suffix; \
             falling back to a tail cut rather than inventing the suffix"
        );
        return tail_cut(content, width, ELLIPSIS);
    };
    let prefix_budget = width - ELLIPSIS.len() - preserve_suffix.len();
    let safe_prefix_budget = prefix_source.floor_char_boundary(prefix_budget);
    format!(
        "{}{}{}",
        &prefix_source[..safe_prefix_budget],
        ELLIPSIS,
        preserve_suffix
    )
}

/// Truncates `content` from the tail and appends `ellipsis`, cutting only on a char
/// boundary.
///
/// Extracted because [`fit_content`] reaches it from two places — Step 2, and Step 3's
/// precondition fallback — and two copies of a truncation rule is one copy too many: the
/// day one grows a guard the other silently keeps the old behavior.
///
/// Declared BELOW [`fit_content`] on purpose. Sitting above it, this doc block wedged
/// itself between that function's `# Preconditions` / `# Post-condition` / `# Algorithm`
/// sections and the function they describe, so rustdoc attached the whole contract to
/// THIS helper instead
///
/// Total: `floor_char_boundary` cannot return an offset inside a codepoint, and the
/// `max(1)` keeps the cut positive when `width < ellipsis.len()`.
fn tail_cut(content: &str, width: usize, ellipsis: &str) -> String {
    let cutoff = (width.saturating_sub(ellipsis.len())).max(1);
    let safe_cutoff = content.floor_char_boundary(cutoff);
    format!("{}{}", &content[..safe_cutoff], ellipsis)
}

/// Left-justified width of the markdown severity label column (e.g., `**[CRITICAL]**`).
///
/// `**[CRITICAL]**` = 14 chars (fits exactly).
/// `**[WARNING]**`  = 13 chars (1 trailing space added by padding).
/// `**[INFO]**`     = 10 chars (4 trailing spaces added by padding).
const FINDING_SEVERITY_WIDTH: usize = 14;

/// Configuration for the report formatter.
///
/// Controls banner width and agent display names/titles.
///
/// # ASCII Constraint
///
/// The fixed-width banner guarantee (`banner_width` bytes per line) assumes
/// all displayed content is ASCII. Agent titles, verdict labels, and consensus
/// strings are ASCII by default, and the checked constructors reject a
/// non-ASCII display name or title with [`ReportError::NonAsciiTitle`], so
/// the byte count and the display width of a banner line cannot drift apart
/// through this configuration. The assumption is stated because the width is
/// measured in bytes: only ASCII makes one byte one display column.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct ReportConfig {
    /// Total width of the ASCII banner in bytes, including border characters
    /// (default: 52). Equals character count for ASCII content.
    pub banner_width: usize,
    /// Maps agent name to (display_name, title) for report display.
    /// Values should be ASCII for correct banner alignment.
    pub agent_titles: BTreeMap<AgentName, (String, String)>,
}

/// Formats consensus results into ASCII banners and markdown reports.
///
/// Generates fixed-width ASCII banners (exactly 52 **bytes** per line — the unit the
/// invariant is enforced in; it equals the character count only for ASCII content, which
/// [`ReportConfig`] documents as the assumption) and full markdown reports from agent
/// outputs and consensus results.
/// The reporting module is pure string formatting -- no async, no I/O.
pub struct ReportFormatter {
    config: ReportConfig,
    banner_inner: usize,
}

/// Bytes assumed per token by the input-size estimate.
///
/// Four is the conventional rule of thumb for English prose in byte-pair encodings. It is a
/// convention, not a measurement — see [`estimate_tokens`] for what that costs.
pub const TOKENS_PER_BYTE_DIVISOR: usize = 4;

/// Estimates the token count of `content` as `content.len() / 4`, in **bytes**.
///
/// # Parameters
/// - `content`: the analysis input, exactly as passed to `analyze`.
///
/// # Returns
/// A heuristic token estimate. Never fails, never panics.
///
/// # This is a heuristic, and the error is not small
///
/// It **underestimates** non-ASCII text, where one character occupies 2–4 bytes — CJK or emoji
/// can come in at a fraction of the real count. It **overestimates** dense source code, which
/// tokenizes into shorter pieces than prose. Use it for **orders of magnitude**: "is this input
/// closer to 1k or 100k tokens". Do **not** use it to decide whether a payload fits a context
/// window — for that, ask the tokenizer that model actually uses.
///
/// Saying this plainly matters more than the number: someone will otherwise budget a window
/// with it, and a silent 4× underestimate on non-ASCII input is exactly how that goes wrong.
///
/// # Why bytes and not characters
///
/// `.len()` is O(1); `.chars().count()` is O(n) and this runs on every `analyze()`. Paying a
/// linear scan for a number that is admittedly approximate would buy precision the estimate
/// does not have anyway.
pub fn estimate_tokens(content: &str) -> usize {
    content.len() / TOKENS_PER_BYTE_DIVISOR
}

/// How large the analysis input was, and how that compared to the configured warning threshold.
///
/// Telemetry, never a gate: exceeding the threshold marks this struct and emits a warning, and
/// the run proceeds. The hard bound is [`MagiConfig::max_input_len`], which is unrelated to this
/// and is enforced elsewhere.
///
/// [`MagiConfig::max_input_len`]: crate::orchestrator::MagiConfig::max_input_len
///
/// # Why a struct and not a bare number
///
/// The threshold is configurable, so an estimate on its own is **uninterpretable**: a reader
/// holding someone else's report cannot know what it was compared against, nor what that
/// version of the crate defaulted to. The report has to state it, not force a reconstruction.
///
/// `#[non_exhaustive]` like every public struct since 1.0.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InputSize {
    /// The heuristic estimate — see [`estimate_tokens`] for its accuracy.
    pub estimated_tokens: usize,
    /// The threshold it was compared against **on this run**.
    pub warn_threshold: usize,
    /// `estimated_tokens > warn_threshold`.
    pub exceeded: bool,
}

/// Final output struct returned by the orchestrator's `analyze()` method.
///
/// Contains all analysis data plus the formatted report string.
/// Serializes to JSON matching the Python original format.
///
/// **v0.4.0:** added `#[derive(Deserialize)]` for backward-compatible
/// loading of v0.3.x JSON (the missing `retried_agents` key defaults to
/// `BTreeSet::new()`).
///
/// **v1.0.0:** marked `#[non_exhaustive]` so downstream crates cannot
/// exhaustively match or construct this struct directly; new fields may
/// be added in minor versions without breaking changes.
///
/// # Text this crate did not write
///
/// The failure reasons in [`MagiReport::failed_agents`], and the `detail` of a rotation, are
/// error messages, and two kinds of them carry text written outside this crate: the message of a
/// [`ProviderError::External`](crate::error::ProviderError::External) (from a provider you
/// implemented) and the `stderr` of a
/// [`ProviderError::Process`](crate::error::ProviderError::Process). Both are capped; neither is
/// redacted. The body of an HTTP error is not part of any of them: see
/// [`ProviderError::Http`](crate::error::ProviderError::Http) for where it goes. Neither is the
/// body a server sends with a 401 or 403: a
/// [`ProviderError::Auth`](crate::error::ProviderError::Auth) that carries a status shows as
/// `auth error {status}`, and its `message` reaches the text only when there is no status, in
/// which case the message is text this crate wrote (an unknown model alias, for example).
#[non_exhaustive]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MagiReport {
    /// The successful agent outputs used in analysis.
    pub agents: Vec<AgentOutput>,
    /// The computed consensus result. Read its label through
    /// [`ConsensusResult::consensus`], which states the `(a-b)` order.
    pub consensus: ConsensusResult,
    /// The ASCII banner string.
    pub banner: String,
    /// The full markdown report string.
    pub report: String,
    /// True if fewer than 3 agents succeeded.
    pub degraded: bool,
    /// Agents that failed, mapped to their failure reason
    /// (e.g., `"parse: no valid JSON"`, `"validation: confidence out of range"`).
    ///
    /// The reason is built from the error's `Display`. It can contain text written outside this
    /// crate: the message of an external provider's error and the `stderr` of a CLI process, both
    /// capped and neither redacted. An authentication error with a status shows as
    /// `auth error {status}`, without the body the server sent; only one without a status shows
    /// its message, which this crate wrote. It never contains the body of an HTTP error, which
    /// shows here as `http error {status}`; and that body is not kept anywhere else either. When
    /// a seat fails in a run that still reaches its quorum, no field of this report and no error
    /// returned by `analyze()` carries it. To keep it, wrap the provider in an `LlmProvider` of
    /// your own that reads `ProviderError::Http { body, .. }` from the error `complete` returns.
    pub failed_agents: BTreeMap<AgentName, String>,
    /// Agents whose first attempt failed schema/parse validation and that
    /// were retried at least once on some model. Included in JSON only if
    /// non-empty.
    ///
    /// **This flag predates per-agent rotation** (v2.1.0) — it was added for
    /// Python parity with `run_magi.py:485, 631-632` (v2.2.0 telemetry),
    /// from before a retry and a model change were two different events. It
    /// is set once per agent and never reset across models, so on its own it
    /// only means "this agent was retried on some model at some point" — it
    /// does not say the retry is what produced the agent's eventual output.
    ///
    /// It used to compose with `failed_agents` for two derived cohorts, and
    /// one of them no longer holds now that agents can rotate:
    /// - `retried_agents - failed_agents.keys()` does **not** mean the retry
    ///   recovered anything: an agent whose retry failed on its original
    ///   model and then rotated to a different model and succeeded ends up
    ///   in this set too. Check `rotations` — its `chain` is non-empty
    ///   exactly when the agent rotated — to see what actually happened.
    /// - `retried_agents ∩ failed_agents.keys()` still means "retry also
    ///   failed": an agent in both sets never produced a usable output, on
    ///   the retried model or on any rotation target.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub retried_agents: BTreeSet<AgentName>,

    /// per-agent rotation telemetry, populated for EVERY agent (successful
    /// or failed). Each entry carries `model_configured`/`model_used` and the ordered
    /// `chain` of hops (empty when the agent did not rotate). Always present in JSON.
    ///
    /// **Accepted limitation — telemetry on panic after rotation.** If an agent
    /// rotated one or more times and then its task **panicked** (or was cancelled),
    /// its entry shows the pre-seed (empty `chain`, `model_used == model_configured`),
    /// NOT the hops it made before panicking — that in-flight chain lived on the
    /// panicked task's stack and is unrecoverable. Capturing it would require a
    /// shared mutable telemetry sink (a second lock outside the registry), which the
    /// single-lock concurrency design deliberately forbids. The panic itself is the
    /// headline (it surfaces in `failed_agents`); the exact pre-panic rotation trail
    /// of a *failed* mage is a minor diagnostic loss, accepted by design.
    #[serde(default)]
    pub rotations: BTreeMap<AgentName, AgentRotation>,

    /// per-agent record of every output rejected before it could enter
    /// consensus, in the order the attempts happened.
    ///
    /// # Always present, seeded for every dispatched agent
    ///
    /// An empty `Vec` means that seat was clean, and saying so is the point: the field's
    /// job is to **certify** that all three agents adhered to the verdict-marker
    /// contract. A certificate that disappears exactly when everything went well is not
    /// a certificate — it is the absence of a claim. Hence `#[serde(default)]` with **no**
    /// `skip_serializing_if`, unlike `retried_agents`, which it resembles structurally
    /// but not in purpose.
    ///
    /// # Read it JOINED with `rotations`, on `AgentName`
    ///
    /// The two are halves of one story: *why* a mage suffered, and *where* it ended up.
    /// Together they answer a question neither rotation nor extraction telemetry can
    /// answer alone
    /// — *did this seat fail extraction, rotate because of it, and which model did it
    /// finish on?* That join is why both fields follow the same presence rule.
    ///
    /// # Records, not counts — because the model is the actionable dimension
    ///
    /// A `BTreeMap<cause, usize>` would say *"Caspar had two `MissingMarkers`"*, but with
    /// rotation that seat may have tried two or three different models. The question that
    /// decides something is **which MODEL fails to adhere**, because that is what gets
    /// dropped from the pool. Counts erase exactly that attribution, and per-seat or
    /// per-cause totals are trivially derivable from these records anyway.
    ///
    /// # An empty `Vec` means "no EXTRACTION failure", not "no failure"
    ///
    /// Read alone, an empty vector looks like a clean seat. It is narrower than that: it
    /// certifies only that nothing failed *extraction*. A mage that panicked, timed out,
    /// or died on transport never produced output to extract from, so its vector is empty
    /// while the run is degraded. `failed_agents` is what says whether the seat produced a
    /// verdict at all; this field says why the text it produced was rejected, if it was.
    /// Both are needed, and reading either in isolation gives a confident wrong answer.
    ///
    #[serde(default)]
    pub extraction_failures: BTreeMap<AgentName, Vec<ExtractionFailure>>,

    /// How large the input was, and whether it crossed the warning threshold.
    ///
    /// # `None` means "produced before this measurement existed"
    ///
    /// Every report this version produces carries `Some`, including for tiny inputs. So `None`
    /// can only mean the report came from a crate older than 3.1.0 — never "3.1.0 declined to
    /// measure".
    ///
    /// The `Option` is load-bearing rather than decorative. A bare `InputSize` with
    /// `#[serde(default)]` would need `InputSize: Default`, and that default reads
    /// `estimated_tokens: 0` — which is not a neutral value but the false claim that the input
    /// measured zero tokens, **indistinguishable from a real, tiny input**. A field whose job is
    /// to certify a measurement must not fabricate the one it lacks.
    #[serde(default)]
    pub input_size: Option<InputSize>,

    /// Per-agent record of EVERY completion attempt, in the order the attempts happened.
    ///
    /// # What it costs, said out loud
    ///
    /// Because every attempt is recorded and not only the cut ones, this map is **not empty in a
    /// normal run**: about **3 entries (~400 B)** on a clean three-seat run, and up to **~18
    /// (~2.5 KB)** when every seat rotates and takes its corrective retry. That is the price of
    /// not being blind until the first cut, and it is stated rather than discovered.
    ///
    /// Those figures assume `reasoning_trace` is off, which is its default. Turn it on and a
    /// record also carries the trace text, whose size is the model's to choose: traces of
    /// ~141 k characters have been measured, so a run that keeps them is orders of magnitude
    /// larger than the numbers above. See `reasoning_trace` for what enabling it accepts.
    ///
    /// # An ABSENT key means one thing, and it is not "nothing was measured"
    ///
    /// A seat that completed leaves at least one record, because an attempt is recorded
    /// whether it succeeded or failed. **A seat whose task PANICKED leaves none** — it lands in
    /// `failed_agents` with a `panic:` reason and no key here, deliberately, since seeding an
    /// empty vector would claim a seat that attempted twice attempted nothing. So do not index
    /// this map by every name in `failed_agents`.
    ///
    /// A report this crate returns is nonetheless never empty here — below `min_agents` it
    /// returns `InsufficientAgents` instead — so `skip_serializing_if` never fires on one.
    ///
    /// What it does serve is the other direction: a report produced BEFORE `4.0.0` has no such
    /// key, and `#[serde(default)]` reads it back as an empty map. An absent key therefore
    /// means *this report predates the field*, never *this run measured nothing* — which is
    /// what an `Option` would have been needed to distinguish had both states been reachable.
    ///
    /// Note the deliberate asymmetry with its sibling: `extraction_failures` IS pre-seeded with
    /// an empty list per agent, because there an empty list is a **certificate** — "we looked
    /// and there were none" — a claim an absent key cannot make. Here presence carries no such
    /// claim, so seeding would add a key that says nothing.
    ///
    /// # One entry per ATTEMPT, which is not the same as per model
    ///
    /// The corrective schema retry is a second call by the orchestrator against the **same**
    /// model, so it leaves a second entry with the same model string. A transport retry is not:
    /// it happens inside [`RetryProvider`](crate::provider::RetryProvider), which hands back a
    /// single result, so a hung-then-recovered attempt is one entry.
    ///
    /// # Read it JOINED with `rotations`, on `AgentName`
    ///
    /// `rotations` says where a seat ended up; this says what each hop actually spent. Neither
    /// answers *"was the cap the binding constraint?"* alone.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub completions: BTreeMap<AgentName, Vec<CompletionRecord>>,

    /// Which pool candidates each seat could and could not have rotated into,
    /// as of **before dispatch**.
    ///
    /// # It is a snapshot, and it does NOT see what changes during the run
    ///
    /// Taken once, before any seat is dispatched. A lineage that fails halfway
    /// through stops being eligible for the rotations that follow, and **that does
    /// not appear here** — for what actually happened during the run, read
    /// [`rotations`](Self::rotations).
    ///
    /// Saying so is not a footnote. The field is called "eligibility", and a
    /// reader would otherwise take it for the truth of the whole run; a claim that
    /// covers less than its name suggests is worse than none, because nobody goes
    /// looking for the part that is missing.
    ///
    /// # What it costs
    ///
    /// One row per seat per pool candidate, `causes` empty for an eligible one, so a
    /// report carries `seats × candidates` rows — **15 with the shipped trio and a
    /// five-candidate pool**, tens of bytes each. Stated rather than left to be
    /// discovered: it is the same discipline the completion telemetry follows, and the
    /// shape is `O(seats · candidates)` in a value that ships inside every serialized
    /// report.
    ///
    /// # Crossing it with `rotations`
    ///
    /// A candidate is identified by the **same model string** the rotation events
    /// carry — `provider.model()`, which is also the key of the capability map. It
    /// is what lets a consumer answer "the candidate skipped for its window, is it
    /// the one the seat later rotated into?".
    ///
    /// **No `skip_serializing_if`, unlike `retried_agents` or `completions`.** An
    /// absent map and a map where every candidate is eligible mean different
    /// things — "not computed" and "computed, nothing to reject" — and a
    /// consumer has to be able to tell them apart. Same reason
    /// `extraction_failures` does not carry it either: its emptiness certifies.
    ///
    /// `#[serde(default)]` is for READING documents this crate never wrote — a
    /// report serialized before the field existed. On the way out it is always
    /// emitted, so on any document this crate produces, absent is not a state that
    /// occurs. Reading an older one back does collapse "not computed" into an
    /// empty map, and that loss is in the old document, not in this field.
    #[serde(default)]
    pub pool_eligibility: BTreeMap<AgentName, Vec<CandidateEligibility>>,
}

/// One completion ATTEMPT, with whatever the provider could measure about it.
///
/// # Every completion, not only the ones that were cut
///
/// Recording only the notable attempts leaves the consumer blind until the FIRST cut, which is
/// precisely the blindness this release exists to end: the old 4096-token default did not fail all
/// at once, it had been scraping by. Knowing how close an attempt came is what makes the next cap
/// a decision instead of a reaction.
///
/// # Records, not counters
///
/// A count would say *"Caspar was cut twice"*. With rotation those two cuts may be two different
/// models, and **which model** is the question that decides what leaves the pool. Per-seat and
/// per-cause totals are trivially derivable from these records; the attribution is not derivable
/// from the totals.
///
/// # Not an extraction failure
///
/// This and [`MagiReport::extraction_failures`] are **disjoint**. An attempt that was cut and
/// still produced a valid verdict belongs here and nowhere else — putting it there would assert a
/// failure that did not happen, and a consumer counting that list to gate a run would start seeing
/// failures where extraction went perfectly.
///
/// # Examples
///
/// ```
/// use magi_core::prelude::{CompletionRecord, FinishReason};
///
/// let r = CompletionRecord::new("glm-5.2".to_string(), 16_384)
///     .with_finish(FinishReason::Length)
///     .with_completion_tokens(16_384);
/// assert_eq!(r.cap, 16_384);
/// assert_eq!(r.finish, Some(FinishReason::Length));
/// // Never measured, never invented: the prompt side stays absent.
/// assert_eq!(r.prompt_tokens, None);
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRecord {
    /// The model that served the attempt. With rotation a seat may use several, and this is the
    /// dimension that makes the record actionable.
    pub model: String,
    /// The output budget **requested** for the attempt. Set by the caller, never read off the
    /// response — a provider does not know what it was given.
    ///
    /// [`ProviderError::EmptyCompletion`] carries a `cap` too, and the two answer different
    /// questions on purpose: this is what was ASKED FOR, so it is the number a consumer edits;
    /// the error's is what was in force when the completion came back empty, so it is the
    /// number that belongs in the message. They are the same value by construction, and giving
    /// one of them ownership is what keeps them from being reconciled by guesswork later.
    ///
    /// [`ProviderError::EmptyCompletion`]: crate::error::ProviderError::EmptyCompletion
    pub cap: u32,
    /// Why the model stopped, when the backend said.
    pub finish: Option<FinishReason>,
    /// Tokens the completion consumed, when the backend counted them.
    pub completion_tokens: Option<u32>,
    /// Tokens the prompt consumed, when the backend counted them.
    pub prompt_tokens: Option<u32>,
    /// Whether the reasoning control was honoured, and what was measured.
    pub reasoning: ReasoningState,
    /// The reasoning control the caller asked for on this attempt.
    ///
    /// `#[serde(default)]`: a report written by `4.1.0` has no `control` key at all, and the
    /// only honest value for "nobody recorded it" is the crate's own default control — the same
    /// reasoning [`CompletionConfig`](crate::provider::CompletionConfig) uses for the field it
    /// mirrors. This is what lets the `## Completions` section's trigger tell an attempt that
    /// was run under `Disabled`/`Enabled` apart from one that never asked anything of the
    /// channel.
    #[serde(default)]
    pub control: ReasoningControl,
}

impl CompletionRecord {
    /// A record of an attempt, with **nothing measured yet**.
    ///
    /// # Parameters
    ///
    /// - `model` — the model that served the attempt.
    /// - `cap` — the output budget in force.
    ///
    /// # Returns
    ///
    /// A record whose every measurable field declares absence, including the reasoning one.
    /// Zeros are not used: a zero meaning "nobody counted" is indistinguishable from a real one.
    /// `control` starts at [`ReasoningControl::Default`]; set it with [`Self::with_control`].
    ///
    /// Fixed-arity on purpose over the two values the caller **always** knows; everything a
    /// backend may or may not report arrives through a `with_*`, so a field added later costs one
    /// more method and breaks nobody.
    pub fn new(model: String, cap: u32) -> Self {
        Self {
            model,
            cap,
            finish: None,
            completion_tokens: None,
            prompt_tokens: None,
            reasoning: ReasoningState::NotMeasured,
            control: ReasoningControl::Default,
        }
    }

    /// Records why the model stopped.
    #[must_use]
    pub fn with_finish(mut self, reason: FinishReason) -> Self {
        self.finish = Some(reason);
        self
    }

    /// Records the tokens the completion consumed.
    #[must_use]
    pub fn with_completion_tokens(mut self, n: u32) -> Self {
        self.completion_tokens = Some(n);
        self
    }

    /// Records the tokens the prompt consumed.
    #[must_use]
    pub fn with_prompt_tokens(mut self, n: u32) -> Self {
        self.prompt_tokens = Some(n);
        self
    }

    /// Records what the provider could say about the reasoning channel.
    #[must_use]
    pub fn with_reasoning(mut self, state: ReasoningState) -> Self {
        self.reasoning = state;
        self
    }

    /// Records the reasoning control the caller asked for on this attempt.
    ///
    /// # Parameters
    ///
    /// - `control` — what was requested, unrelated to what the backend honoured. Whether it took
    ///   effect is what [`Self::reasoning`] answers.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    ///
    /// # Examples
    ///
    /// ```
    /// use magi_core::prelude::CompletionRecord;
    /// use magi_core::provider::ReasoningControl;
    ///
    /// let r = CompletionRecord::new("glm-5.2".to_string(), 16_384)
    ///     .with_control(ReasoningControl::Disabled);
    /// assert_eq!(r.control, ReasoningControl::Disabled);
    /// ```
    #[must_use]
    pub fn with_control(mut self, control: ReasoningControl) -> Self {
        self.control = control;
        self
    }

    /// The one conversion from what a provider measured into what the report keeps.
    ///
    /// # Parameters
    ///
    /// - `model` and `cap` come from the **orchestrator**: a provider knows neither which budget
    ///   it was handed nor which seat it served.
    /// - `telemetry` — everything the provider did measure, copied across field for field.
    ///
    /// # Returns
    ///
    /// A record that asserts exactly what was measured and nothing more.
    ///
    /// Written here and nowhere else: two places building this record is how the two start
    /// disagreeing about what "not measured" means.
    ///
    /// # Complexity
    ///
    /// O(n) in the length of a carried reasoning trace, which is cloned; O(1) otherwise.
    #[must_use]
    pub fn from_telemetry(model: String, cap: u32, telemetry: &CompletionTelemetry) -> Self {
        let mut record = Self::new(model, cap).with_reasoning(telemetry.reasoning.clone());
        if let Some(f) = telemetry.finish.clone() {
            record = record.with_finish(f);
        }
        if let Some(n) = telemetry.completion_tokens {
            record = record.with_completion_tokens(n);
        }
        if let Some(n) = telemetry.prompt_tokens {
            record = record.with_prompt_tokens(n);
        }
        record
    }
}

/// U+2014 EM DASH, used for absent values.
const EM_DASH: &str = "—";

/// Section title for the completions report.
const COMPLETIONS_SECTION_TITLE: &str = "## Completions";

/// Field separator used in each report row.
const ROW_SEPARATOR: &str = " · ";

/// Determines whether a completion record is worth surfacing in the report.
///
/// A record is noteworthy when any of the following holds:
/// - it was cut off (`FinishReason::Length`);
/// - it produced reasoning output (`ReasoningState::Measured` with `chars > 0`);
/// - reasoning was requested but unsupported (`ReasoningState::Unsupported`);
/// - a reasoning control other than the default was requested (`Disabled` or `Enabled`).
///
/// This makes visible seats where a reasoning switch was toggled, even if the
/// resulting measured reasoning is zero.
///
/// # Parameters
///
/// - `record`: the completion record to inspect.
///
/// # Returns
///
/// `true` when the record should appear in the completions section.
pub(crate) fn is_noteworthy(record: &CompletionRecord) -> bool {
    if record.finish == Some(FinishReason::Length) {
        return true;
    }

    match &record.reasoning {
        ReasoningState::Measured { chars, text: _ } if *chars > 0 => return true,
        ReasoningState::Unsupported {
            backend: _,
            chars: _,
            text: _,
        } => return true,
        ReasoningState::Measured { chars: _, text: _ } | ReasoningState::NotMeasured => {}
    }

    match record.control {
        ReasoningControl::Disabled | ReasoningControl::Enabled => true,
        ReasoningControl::Default => false,
    }
}

/// Renders a finish reason as a lowercase label, or an em dash when absent.
///
/// # Parameters
///
/// - `finish`: an optional finish reason.
///
/// # Returns
///
/// `stop`, `length`, `load`, the exact string from `Other`, or `—`.
fn finish_label(finish: Option<&FinishReason>) -> String {
    match finish {
        None => EM_DASH.to_string(),
        Some(FinishReason::Stop) => "stop".to_string(),
        Some(FinishReason::Length) => "length".to_string(),
        Some(FinishReason::Load) => "load".to_string(),
        Some(FinishReason::Other(s)) => s.clone(),
    }
}

/// Renders a token count, or an em dash when it was not recorded.
///
/// # Parameters
///
/// - `n`: an optional token count.
///
/// # Returns
///
/// The count as a decimal string, or `—`.
fn count_or_dash(n: Option<u32>) -> String {
    match n {
        Some(v) => v.to_string(),
        None => EM_DASH.to_string(),
    }
}

/// Renders a reasoning state as a short human-readable description.
///
/// # Parameters
///
/// - `state`: the reasoning state to describe.
///
/// # Returns
///
/// A description such as `measured 5 characters`, `unsupported (not readable)`,
/// or `not measured`.
fn reasoning_label(state: &ReasoningState) -> String {
    match state {
        ReasoningState::Measured { chars, text: _ } => format!("measured {chars} characters"),
        ReasoningState::Unsupported {
            backend: _,
            chars: None,
            text: _,
        } => "unsupported (not readable)".to_string(),
        ReasoningState::Unsupported {
            backend: _,
            chars: Some(n),
            text: _,
        } => format!("unsupported ({n} characters)"),
        ReasoningState::NotMeasured => "not measured".to_string(),
    }
}

/// Renders a reasoning control as its kebab-case serde tag.
///
/// # Parameters
///
/// - `control`: the reasoning control to render.
///
/// # Returns
///
/// `default`, `disabled`, or `enabled`.
fn control_label(control: ReasoningControl) -> &'static str {
    match control {
        ReasoningControl::Default => "default",
        ReasoningControl::Disabled => "disabled",
        ReasoningControl::Enabled => "enabled",
    }
}

/// Maps an [`ExtractionFailureCause`] to a short human label for the
/// `## Extraction Failures` section.
///
/// `Other` is the enum's own catch-all for a cause a NEWER crate version produced — never
/// constructed here — and `"other"` is the truthful label for something this version
/// cannot name. The match is exhaustive on purpose: `#[non_exhaustive]` forces a wildcard
/// on consumers of other crates, not on this one, and without a `_` arm a new cause does
/// not compile until it has a label of its own instead of being rendered as `"other"` in
/// silence.
fn cause_label(cause: ExtractionFailureCause) -> &'static str {
    match cause {
        ExtractionFailureCause::MissingMarkers => "missing markers",
        ExtractionFailureCause::Unterminated => "unterminated block",
        ExtractionFailureCause::Ambiguous => "ambiguous markers",
        ExtractionFailureCause::InvalidJson => "invalid JSON",
        ExtractionFailureCause::MalformedObject => "malformed object",
        ExtractionFailureCause::Schema => "schema mismatch",
        ExtractionFailureCause::EchoedExample => "echoed example",
        ExtractionFailureCause::AgentIdentity => "agent identity mismatch",
        ExtractionFailureCause::Other => "other",
    }
}

/// One rejected agent output, attributed to the **model** that produced it.
///
/// `#[non_exhaustive]` like every public struct since 1.0.0: it can gain fields
/// in a minor without breaking consumers.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractionFailure {
    /// The model id that produced the rejected output — **not** the declared lineage.
    ///
    /// Recorded from the agent's rotation state **at the moment of the failure**, before
    /// any rotation mutates it. Reading it later would attribute a pre-rotation failure
    /// to the model that had not run yet, i.e. the telemetry would say the opposite of
    /// the truth about the only question it exists to answer.
    pub model: String,
    /// `1` for the first attempt with **this model**, `2` for the corrective retry with
    /// the **same** model.
    ///
    /// It **restarts at 1 after a rotation**: the retry-then-rotate cycle is per-model, so
    /// a seat that fails twice on `M1`, rotates, and fails once on `M2` yields
    /// `[{M1,1}, {M1,2}, {M2,1}]` — never `{M2,3}`. A global counter would make the
    /// reading *"this model failed on its very first attempt"* unrecoverable, and that
    /// reading is what the field is for.
    pub attempt: u8,
    /// Why the output was rejected.
    pub cause: ExtractionFailureCause,
}

impl ReportConfig {
    /// Minimum `banner_width` accepted by [`ReportConfig::new_checked`].
    ///
    /// Allows `|` + 6 content bytes + `|` = 8 bytes minimum for any meaningful banner.
    pub const MIN_BANNER_WIDTH: usize = 8;

    /// Creates a `ReportConfig` with validated `banner_width` and ASCII `agent_titles`.
    ///
    /// Returns `Err(ReportError::BannerTooSmall)` if `banner_width < 8`.
    /// Returns `Err(ReportError::NonAsciiTitle)` if any display name or title in
    /// `agent_titles` contains non-ASCII characters.
    ///
    /// This allows `fit_content` to assume ASCII without run-time panic and
    /// ensures the banner is at least minimally renderable.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let mut titles = BTreeMap::new();
    /// titles.insert(AgentName::Melchior, ("Melchior".to_string(), "Scientist".to_string()));
    /// let config = ReportConfig::new_checked(52, titles)?;
    /// ```
    pub fn new_checked(
        banner_width: usize,
        agent_titles: BTreeMap<AgentName, (String, String)>,
    ) -> Result<Self, ReportError> {
        Self::check_parts(banner_width, &agent_titles)?;
        Ok(Self {
            banner_width,
            agent_titles,
        })
    }

    /// THE validity rule for a report config — one definition, two callers.
    ///
    /// [`ReportConfig::new_checked`] and [`ReportFormatter::with_config`] used to carry
    /// byte-identical copies of this. Two copies of a validation rule is one too many:
    /// the day one grows a check, the other keeps accepting what the first now rejects,
    /// and the gap shows up as a malformed banner rather than an error.
    ///
    /// # Errors
    ///
    /// [`ReportError::BannerTooSmall`] when `banner_width < MIN_BANNER_WIDTH`;
    /// [`ReportError::NonAsciiTitle`] when any display name or title is not ASCII —
    /// the banner's byte-per-line invariant assumes ASCII content.
    pub(crate) fn check_parts(
        banner_width: usize,
        agent_titles: &BTreeMap<AgentName, (String, String)>,
    ) -> Result<(), ReportError> {
        if banner_width < Self::MIN_BANNER_WIDTH {
            return Err(ReportError::BannerTooSmall {
                requested: banner_width,
                minimum: Self::MIN_BANNER_WIDTH,
            });
        }
        for (agent, (display_name, title)) in agent_titles {
            if !display_name.is_ascii() {
                return Err(ReportError::NonAsciiTitle {
                    agent: *agent,
                    field: "display_name",
                    value: display_name.clone(),
                });
            }
            if !title.is_ascii() {
                return Err(ReportError::NonAsciiTitle {
                    agent: *agent,
                    field: "title",
                    value: title.clone(),
                });
            }
        }
        Ok(())
    }
}

impl Default for ReportConfig {
    fn default() -> Self {
        let mut agent_titles = BTreeMap::new();
        agent_titles.insert(
            AgentName::Melchior,
            ("Melchior".to_string(), "Scientist".to_string()),
        );
        agent_titles.insert(
            AgentName::Balthasar,
            ("Balthasar".to_string(), "Pragmatist".to_string()),
        );
        agent_titles.insert(
            AgentName::Caspar,
            ("Caspar".to_string(), "Critic".to_string()),
        );
        Self {
            banner_width: 52,
            agent_titles,
        }
    }
}

impl ReportFormatter {
    /// Internal infallible constructor — assumes `config` is already validated.
    fn from_valid_config(config: ReportConfig) -> Self {
        let banner_inner = config.banner_width - 2;
        Self {
            config,
            banner_inner,
        }
    }

    /// Creates a new formatter with default configuration.
    ///
    /// Infallible because [`ReportConfig::default`] always produces a valid
    /// configuration with an 8-byte-or-larger banner width and ASCII agent titles.
    pub fn new() -> Self {
        Self::from_valid_config(ReportConfig::default())
    }

    /// Creates a new formatter with a validated custom configuration.
    ///
    /// Re-runs the same ASCII and minimum-width checks as
    /// [`ReportConfig::new_checked`], so callers who mutate a `ReportConfig`
    /// after construction (e.g., via `default()` + field assignment) cannot
    /// bypass validation.
    ///
    /// # Errors
    ///
    /// Returns [`ReportError::BannerTooSmall`] if `config.banner_width < 8`.
    /// Returns [`ReportError::NonAsciiTitle`] if any agent title contains
    /// non-ASCII characters.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let cfg = ReportConfig::default();
    /// let fmt = ReportFormatter::with_config(cfg).expect("default config is valid");
    /// ```
    pub fn with_config(config: ReportConfig) -> Result<Self, ReportError> {
        // One definition of validity, shared with `ReportConfig::new_checked` — see
        // `check_parts` for why this is not duplicated here.
        ReportConfig::check_parts(config.banner_width, &config.agent_titles)?;
        Ok(Self::from_valid_config(config))
    }

    /// Generates the fixed-width ASCII verdict banner with column-aligned agent labels.
    ///
    /// Every line is exactly `banner_width` (52) **bytes**; that is also the character
    /// count only when the content is ASCII, as [`ReportConfig`] requires. Agent labels are
    /// left-justified to the same width (`max_label_len`), so verdict suffixes
    /// start at the same column for all agents. When content overflows the inner
    /// width, the label is ellipsized while the verdict suffix is preserved intact.
    ///
    /// Structure:
    /// ```text
    /// +==================================================+
    /// |          MAGI SYSTEM -- VERDICT                  |
    /// +==================================================+
    /// |  Melchior (Scientist):  APPROVE (90%)            |
    /// |  Balthasar (Pragmatist): APPROVE (85%)           |
    /// |  Caspar (Critic):        APPROVE (78%)           |
    /// +==================================================+
    /// |  CONSENSUS: GO WITH CAVEATS (2-1)                |
    /// +==================================================+
    /// ```
    pub fn format_banner(&self, agents: &[AgentOutput], consensus: &ConsensusResult) -> String {
        let mut out = String::new();
        let sep = self.format_separator();

        // Step 1: compute per-agent labels and max label length
        let labels: Vec<String> = agents
            .iter()
            .map(|a| {
                let (display_name, title) = self.agent_display(&a.agent);
                format!("{} ({}):", display_name, title)
            })
            .collect();
        let max_label_len = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);

        writeln!(out, "{}", sep).ok();
        writeln!(
            out,
            "{}",
            self.format_line("        MAGI SYSTEM -- VERDICT")
        )
        .ok();
        writeln!(out, "{}", sep).ok();

        // Step 2: render each agent line with aligned label
        for (agent, label) in agents.iter().zip(labels.iter()) {
            let pct = (agent.confidence * 100.0).round() as u32;
            let verdict_suffix = format!(" {} ({}%)", agent.verdict, pct);
            let content = format!("  {:<max_label_len$}{}", label, verdict_suffix);
            let fitted = fit_content(&content, self.banner_inner, &verdict_suffix);
            writeln!(out, "|{:<width$}|", fitted, width = self.banner_inner).ok();
        }

        // Step 3: consensus line (no suffix protection)
        writeln!(out, "{}", sep).ok();
        let consensus_content = format!("  CONSENSUS: {}", consensus.consensus);
        let fitted_consensus = fit_content(&consensus_content, self.banner_inner, "");
        writeln!(
            out,
            "|{:<width$}|",
            fitted_consensus,
            width = self.banner_inner
        )
        .ok();
        write!(out, "{}", sep).ok();

        out
    }

    /// Generates the pre-analysis initialization banner.
    ///
    /// Shows mode, model, and timeout in a fixed-width ASCII box.
    pub fn format_init_banner(&self, mode: &Mode, model: &str, timeout_secs: u64) -> String {
        let mut out = String::new();
        let sep = self.format_separator();

        writeln!(out, "{}", sep).ok();
        writeln!(
            out,
            "{}",
            self.format_line("        MAGI SYSTEM -- INITIALIZING")
        )
        .ok();
        writeln!(out, "{}", sep).ok();
        writeln!(
            out,
            "{}",
            self.format_line(&format!("  Mode:     {}", mode))
        )
        .ok();
        writeln!(
            out,
            "{}",
            self.format_line(&format!("  Model:    {}", model))
        )
        .ok();
        writeln!(
            out,
            "{}",
            self.format_line(&format!("  Timeout:  {}s", timeout_secs))
        )
        .ok();
        write!(out, "{}", sep).ok();

        out
    }

    /// Generates the full markdown report (banner + all sections).
    ///
    /// Concatenates sections in order: banner, key findings, dissenting opinion,
    /// conditions for approval, recommended actions.
    /// Optional sections are omitted entirely when their data is absent.
    pub fn format_report(&self, agents: &[AgentOutput], consensus: &ConsensusResult) -> String {
        // Delegates to the rotation-aware assembler with NO rotation data, so the
        // output is byte-identical to the pre-MS2 format (empty rotations →
        // `## Model Rotations` omitted; `estimated == false` → no note).
        self.format_report_with_rotations(agents, consensus, &BTreeMap::new(), false)
    }

    /// Like [`format_report`](Self::format_report) but inserts the rotation
    /// telemetry sections after the banner: `## Model Rotations` (when any agent
    /// rotated) and the run-level "estimated" honesty note (when `estimated`). The
    /// ENTIRE report is assembled here in the formatter, so callers never couple to
    /// the banner/section layout (no external string-splicing). Additive:
    /// `format_report` is unchanged and delegates here with empty inputs.
    pub fn format_report_with_rotations(
        &self,
        agents: &[AgentOutput],
        consensus: &ConsensusResult,
        rotations: &BTreeMap<AgentName, AgentRotation>,
        estimated: bool,
    ) -> String {
        // Delegates with no extraction telemetry, so its own signature stays untouched.
        // MS2 established this shape when `format_report` began delegating here; adding a
        // parameter instead would be a second public break in a release whose only
        // intended one is the prompt guard.
        self.format_report_with_telemetry(agents, consensus, rotations, estimated, &BTreeMap::new())
    }

    /// like [`format_report_with_rotations`](Self::format_report_with_rotations)
    /// but also renders `## Extraction Failures`.
    ///
    /// Each telemetry section is empty when there is nothing to report, so a clean run
    /// still produces byte-identical output to a report from before either feature
    /// existed. The whole report is assembled here, so callers never couple to the
    /// section layout by splicing strings themselves.
    pub fn format_report_with_telemetry(
        &self,
        agents: &[AgentOutput],
        consensus: &ConsensusResult,
        rotations: &BTreeMap<AgentName, AgentRotation>,
        estimated: bool,
        extraction_failures: &BTreeMap<AgentName, Vec<ExtractionFailure>>,
    ) -> String {
        // Delegates with no input measurement, for the same reason this method exists: adding a
        // parameter to a published signature is a break, and the whole point of 3.1.0 is that it
        // is additive.
        self.format_report_with_input_size(
            agents,
            consensus,
            rotations,
            estimated,
            extraction_failures,
            None,
        )
    }

    /// Like [`format_report_with_telemetry`](Self::format_report_with_telemetry) but also renders
    /// `## Input Size`.
    ///
    /// The fourth link in the delegation chain that starts at
    /// [`format_report`](Self::format_report). Each link exists because its predecessor was
    /// already published: growing the chain keeps every earlier signature intact, at the cost of
    /// one more parameter each time. Delegates to
    /// [`format_report_with_completions`](Self::format_report_with_completions), the link that
    /// now does the assembling, with an empty completions map — so this signature's output stays
    /// exactly what it was before that link existed.
    ///
    /// # Parameters
    /// - `agents`, `consensus`, `rotations`, `estimated`, `extraction_failures`: as in
    ///   [`format_report_with_telemetry`](Self::format_report_with_telemetry).
    /// - `input_size`: the run's input measurement, or `None` for a report that has none.
    ///
    /// Passing `None`, or a measurement that stayed under its threshold, produces text
    /// byte-identical to a report from before this feature existed.
    pub fn format_report_with_input_size(
        &self,
        agents: &[AgentOutput],
        consensus: &ConsensusResult,
        rotations: &BTreeMap<AgentName, AgentRotation>,
        estimated: bool,
        extraction_failures: &BTreeMap<AgentName, Vec<ExtractionFailure>>,
        input_size: Option<&InputSize>,
    ) -> String {
        self.format_report_with_completions(
            agents,
            consensus,
            rotations,
            estimated,
            extraction_failures,
            input_size,
            &BTreeMap::new(),
        )
    }

    /// Like [`format_report_with_input_size`](Self::format_report_with_input_size) but also
    /// renders `## Completions`.
    ///
    /// The fifth and outermost link in the delegation chain that starts at
    /// [`format_report`](Self::format_report), and the one that now assembles the whole report —
    /// every earlier link delegates here with an empty completions map, so their published
    /// output stays untouched.
    ///
    /// # Parameters
    /// - `agents`, `consensus`, `rotations`, `estimated`, `extraction_failures`, `input_size`: as
    ///   in [`format_report_with_input_size`](Self::format_report_with_input_size).
    /// - `completions`: per-seat completion records, in the order they should render. See
    ///   [`format_completions`](Self::format_completions) for when the section they produce
    ///   renders at all.
    ///
    /// # Section order
    ///
    /// `## Completions` renders right after the rotation block — `## Model Rotations` and the
    /// estimated-window note both belong to it — and before `## Extraction Failures`. An empty
    /// map produces text byte-identical to a report from before this feature existed.
    ///
    /// `#[allow(too_many_arguments)]`: each parameter belongs to an already-published
    /// predecessor link in this same chain, so collapsing them into a struct would still need
    /// every one of those callers touched — the chain grows this way on purpose (see the
    /// module-level delegation comments above each link).
    #[allow(clippy::too_many_arguments)]
    pub fn format_report_with_completions(
        &self,
        agents: &[AgentOutput],
        consensus: &ConsensusResult,
        rotations: &BTreeMap<AgentName, AgentRotation>,
        estimated: bool,
        extraction_failures: &BTreeMap<AgentName, Vec<ExtractionFailure>>,
        input_size: Option<&InputSize>,
        completions: &BTreeMap<AgentName, Vec<CompletionRecord>>,
    ) -> String {
        let mut out = String::new();

        // 1. Banner
        out.push_str(&self.format_banner(agents, consensus));
        out.push('\n');

        // 1b. MS2 rotation sections (after the banner, before Key Findings). Each is
        //     empty when there was no rotation / no estimated model, preserving the
        //     byte-identical 2.0.x output on a plain run.
        out.push_str(&self.format_model_rotations(rotations));
        out.push_str(&self.format_estimated_note(estimated));
        out.push_str(&self.format_completions(completions));
        out.push_str(&self.format_extraction_failures(extraction_failures));
        out.push_str(&self.format_input_size(input_size));

        // 2. Key Findings (optional)
        if !consensus.findings.is_empty() {
            out.push_str(&self.format_findings(&consensus.findings));
        }

        // 3. Dissenting Opinion (optional)
        if !consensus.dissent.is_empty() {
            out.push_str(&self.format_dissent(&consensus.dissent));
        }

        // 4. Conditions for Approval (optional)
        if !consensus.conditions.is_empty() {
            out.push_str(&self.format_conditions(&consensus.conditions));
        }

        // 5. Recommended Actions
        out.push_str(&self.format_recommendations(&consensus.recommendations));

        out
    }

    /// Formats the `## Extraction Failures` section, or returns an empty string when every
    /// dispatched agent's `Vec` is empty (every seat's verdict was extracted cleanly).
    ///
    /// Renders one line per rejected attempt, in `failures`' `BTreeMap` order (i.e.
    /// [`AgentName`] order) and then `Vec` order within an agent — that order is
    /// chronological (first attempt, corrective retry, then any post-rotation attempts) and
    /// must be preserved, since it is what lets a reader see *when* a model stopped
    /// adhering, not merely that it did:
    ///
    /// ```text
    /// ## Extraction Failures
    ///
    /// ✗ Caspar: deepseek (attempt 1) — missing markers
    /// ✗ Caspar: deepseek (attempt 2) — unterminated block
    /// ✗ Caspar: glm (attempt 1) — schema mismatch
    /// ```
    ///
    /// Before this section existed, an agent whose corrective retry recovered showed up in
    /// `retried_agents` with the cause invisible — a reader knew a seat had struggled, not
    /// why or with which model. Attributing by `model` rather than merely by seat is the
    /// point: with per-agent rotation a single seat can burn through several models, and the
    /// question that decides whether a model stays in the pool is *"which MODEL fails to
    /// adhere?"*, not *"which seat suffered?"*.
    ///
    /// Returning an empty string on a clean run keeps the output byte-identical to a
    /// pre-sentinel report, mirroring
    /// [`format_model_rotations`](Self::format_model_rotations)'s rule. Note the map is
    /// ALWAYS populated with one entry per agent, so `failures.is_empty()` would be the
    /// wrong test — an empty `Vec` is a present, positive certificate.
    pub fn format_extraction_failures(
        &self,
        failures: &BTreeMap<AgentName, Vec<ExtractionFailure>>,
    ) -> String {
        let has_failures = failures.values().any(|v| !v.is_empty());
        if !has_failures {
            return String::new();
        }

        let mut out = String::new();
        writeln!(out, "## Extraction Failures\n").ok();
        for (agent, agent_failures) in failures {
            for failure in agent_failures {
                writeln!(
                    out,
                    "\u{2717} {}: {} (attempt {}) \u{2014} {}",
                    self.agent_display(agent).0,
                    failure.model,
                    failure.attempt,
                    cause_label(failure.cause)
                )
                .ok();
            }
        }
        writeln!(out).ok();
        out
    }

    /// Renders the `## Completions` section.
    ///
    /// ```text
    /// ## Completions
    ///
    /// Caspar · model · length · 16384 / 16384 · prompt — · reasoning measured 0 characters · control default
    /// ```
    ///
    /// Renders only when at least one record is noteworthy — cut off, produced
    /// reasoning output, requested a control the backend did not honour, or
    /// asked for a non-default control at all — the same conditional-rendering
    /// rule `## Input Size` already follows.
    ///
    /// Its rows use non-ASCII separators — `—` for an absent value, ` · ` between fields — and
    /// are therefore outside the 52-byte ASCII banner invariant documented on [`ReportConfig`].
    ///
    /// # Parameters
    ///
    /// - `completions`: per-seat ordered completion records.
    ///
    /// # Returns
    ///
    /// The formatted section, or an empty string when nothing is noteworthy.
    ///
    /// # Complexity
    ///
    /// `O(seats × records)` — at most `(1 + max_rotations) × calls_per_model × 3`
    /// = 18 records with the defaults, iterated flat with no index on purpose.
    ///
    /// # Future options
    ///
    /// A `ReportConfig` knob (`completions: Always | WhenNoteworthy`, default the second) would
    /// let a consumer opt into always rendering the section. Not implemented here — recorded so
    /// the shape is settled if it is ever needed.
    pub fn format_completions(
        &self,
        completions: &BTreeMap<AgentName, Vec<CompletionRecord>>,
    ) -> String {
        let any_noteworthy = completions
            .values()
            .flat_map(|records| records.iter())
            .any(is_noteworthy);
        if !any_noteworthy {
            return String::new();
        }

        let mut out = String::new();
        writeln!(out, "{COMPLETIONS_SECTION_TITLE}\n").ok();
        for (agent, records) in completions {
            for record in records {
                let agent = self.agent_display(agent).0;
                let model = &record.model;
                let cap = record.cap;
                let finish = finish_label(record.finish.as_ref());
                let completion = count_or_dash(record.completion_tokens);
                let prompt = count_or_dash(record.prompt_tokens);
                let reasoning = reasoning_label(&record.reasoning);
                let control = control_label(record.control);
                writeln!(
                    out,
                    "{agent}{ROW_SEPARATOR}{model}{ROW_SEPARATOR}{finish}{ROW_SEPARATOR}\
                     {completion} / {cap}{ROW_SEPARATOR}prompt {prompt}{ROW_SEPARATOR}\
                     reasoning {reasoning}{ROW_SEPARATOR}control {control}"
                )
                .ok();
            }
        }
        writeln!(out).ok();
        out
    }

    /// Formats the `## Model Rotations` section, or returns an empty string
    /// when no agent rotated (every `AgentRotation.chain` is empty).
    ///
    /// Renders one line per completed rotation hop, in `agents`' `BTreeMap`
    /// order (i.e. [`AgentName`] order) and then chain order within an agent:
    ///
    /// ```text
    /// ## Model Rotations
    ///
    /// ⟲ Caspar rotated: deepseek → glm (transport)
    /// ```
    ///
    /// Returning an empty string when nothing rotated keeps `format_report`'s
    /// output byte-identical to pre-rotation (2.0.x) reports for the common
    /// case where no fallback was ever needed.
    pub fn format_model_rotations(&self, rotations: &BTreeMap<AgentName, AgentRotation>) -> String {
        let has_rotation = rotations.values().any(|rot| !rot.chain.is_empty());
        if !has_rotation {
            return String::new();
        }

        let mut out = String::new();
        writeln!(out, "## Model Rotations\n").ok();
        for (agent, rot) in rotations {
            for event in &rot.chain {
                writeln!(
                    out,
                    "\u{27F2} {} rotated: {} \u{2192} {} ({})",
                    self.agent_display(agent).0,
                    event.from(),
                    event.to(),
                    event.kind()
                )
                .ok();
            }
        }
        writeln!(out).ok();
        out
    }

    /// Formats the `## Input Size` section, or returns an empty string when the input stayed
    /// under its threshold — or was never measured at all.
    ///
    /// ```text
    /// ## Input Size
    ///
    /// Estimated 200000 tokens, above the configured warning threshold of 150000.
    /// This is an ESTIMATE (bytes/4) and a warning only - the analysis ran to completion.
    /// ```
    ///
    /// # Parameters
    /// - `input_size`: the run's measurement, or `None` when there is none.
    ///
    /// # Why it disappears when nothing is wrong
    ///
    /// Same rule as [`format_model_rotations`](Self::format_model_rotations): a run with nothing
    /// to report produces text byte-identical to the previous version, so diffing two reports
    /// shows only what actually changed. A section that always renders would make every report
    /// differ from every older one, for no information.
    ///
    /// Note this is the opposite rule from the `input_size` **field**, which is always present.
    /// The two are not inconsistent: the field's job is to certify that a measurement happened,
    /// and prose has no such duty — nobody reads a report to learn that nothing was wrong.
    pub fn format_input_size(&self, input_size: Option<&InputSize>) -> String {
        let Some(size) = input_size else {
            return String::new();
        };
        if !size.exceeded {
            return String::new();
        }

        let mut out = String::new();
        writeln!(out, "## Input Size\n").ok();
        writeln!(
            out,
            "Estimated {} tokens, above the configured warning threshold of {}.",
            size.estimated_tokens, size.warn_threshold
        )
        .ok();
        writeln!(
            out,
            "This is an ESTIMATE (bytes/4) and a warning only - the analysis ran to completion."
        )
        .ok();
        writeln!(out).ok();
        out
    }

    /// Run-level honesty disclosure: when any surviving mage ran on an
    /// ESTIMATED (unmeasured) context window, returns a one-line note; otherwise
    /// `""`. The word "estimated" is the auditable signal.
    pub fn format_estimated_note(&self, estimated: bool) -> String {
        if estimated {
            "> Note: at least one surviving model ran on an estimated (unmeasured) \
             context window.\n\n"
                .to_string()
        } else {
            String::new()
        }
    }

    /// Generates the separator line: `+` + `=` * inner + `+`.
    fn format_separator(&self) -> String {
        format!("+{}+", "=".repeat(self.banner_inner))
    }

    /// Generates a content line: `|` + content padded to inner width + `|`.
    ///
    /// Content is left-aligned. If content exceeds inner width, it is truncated.
    fn format_line(&self, content: &str) -> String {
        if content.len() > self.banner_inner {
            let boundary = content.floor_char_boundary(self.banner_inner);
            format!(
                "|{:<width$}|",
                &content[..boundary],
                width = self.banner_inner
            )
        } else {
            format!("|{:<width$}|", content, width = self.banner_inner)
        }
    }

    /// Returns `(display_name, title)` for the given agent.
    ///
    /// Looks up in `config.agent_titles` first, falls back to
    /// `AgentName::display_name()` and `AgentName::title()`.
    fn agent_display(&self, name: &AgentName) -> (&str, &str) {
        if let Some((display_name, title)) = self.config.agent_titles.get(name) {
            (display_name.as_str(), title.as_str())
        } else {
            (name.display_name(), name.title())
        }
    }

    /// Formats the key findings section.
    ///
    /// Renders one line per finding in the Python MAGI reference layout:
    /// ```text
    /// {marker:<5} {severity_label:<14} {title} _(from {sources})_
    /// ```
    /// The `detail` field is intentionally excluded from the markdown output.
    /// It remains accessible via the `ConsensusResult::findings[].detail` field
    /// in the JSON-serialized `MagiReport`.
    fn format_findings(&self, findings: &[DedupFinding]) -> String {
        let mut out = String::new();
        writeln!(out, "\n## Key Findings\n").ok();
        for finding in findings {
            let sources = finding
                .sources
                .iter()
                .map(|s| self.agent_display(s).0)
                .collect::<Vec<_>>()
                .join(", ");
            let severity_label = format!("**[{}]**", finding.severity);
            writeln!(
                out,
                "{:<marker_w$} {:<sev_w$} {} _(from {})_",
                finding.severity.icon(),
                severity_label,
                finding.title,
                sources,
                marker_w = FINDING_MARKER_WIDTH,
                sev_w = FINDING_SEVERITY_WIDTH,
            )
            .ok();
        }
        writeln!(out).ok();
        out
    }

    /// Formats the dissenting opinion section.
    ///
    /// Emits one line per dissenter: `**Name (Title)**: <summary>`.
    /// The `reasoning` field is intentionally excluded — it is preserved
    /// in the JSON output (`Dissent` struct) but not rendered in the report.
    fn format_dissent(&self, dissent: &[Dissent]) -> String {
        let mut out = String::new();
        writeln!(out, "\n## Dissenting Opinion\n").ok();
        for d in dissent {
            let (name, title) = self.agent_display(&d.agent);
            writeln!(out, "**{} ({})**: {}", name, title, d.summary).ok();
        }
        writeln!(out).ok();
        out
    }

    /// Formats the conditions for approval section.
    fn format_conditions(&self, conditions: &[Condition]) -> String {
        let mut out = String::new();
        writeln!(out, "\n## Conditions for Approval\n").ok();
        for c in conditions {
            let (display_name, _) = self.agent_display(&c.agent);
            writeln!(out, "- **{}**: {}", display_name, c.condition).ok();
        }
        writeln!(out).ok();
        out
    }

    /// Formats the recommended actions section.
    fn format_recommendations(&self, recommendations: &BTreeMap<AgentName, String>) -> String {
        let mut out = String::new();
        writeln!(out, "\n## Recommended Actions\n").ok();
        for (name, rec) in recommendations {
            let (display_name, title) = self.agent_display(name);
            writeln!(out, "- **{}** ({}): {}", display_name, title, rec).ok();
        }
        out
    }
}

impl Default for ReportFormatter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod input_size_tests {
    use super::*;

    #[test]
    fn the_estimate_divides_bytes_and_never_counts_characters() {
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(
            estimate_tokens("ñ"),
            0,
            "2 bytes / 4 — byte-based on purpose, and this is the underestimate the rustdoc warns about"
        );
    }

    #[test]
    fn the_serialized_field_carries_both_numbers_not_just_the_estimate() {
        // The struct exists so a reader can interpret the number without knowing this version's
        // default; serializing only the estimate would silently defeat that.
        let s = InputSize {
            estimated_tokens: 42,
            warn_threshold: 150_000,
            exceeded: false,
        };
        let json = serde_json::to_string(&s).expect("serializes");
        assert!(
            json.contains("42") && json.contains("150000"),
            "both numbers present: {json}"
        );
        assert!(json.contains("exceeded"), "and the verdict they produced");
    }

    #[test]
    fn a_report_from_the_previous_version_deserializes_as_none_not_zero() {
        // The distinction the `Option` exists for: absent must not become a fabricated
        // zero-token measurement, which a real tiny input would be indistinguishable from.
        //
        // The pre-3.1.0 document is derived by REMOVING the key from a real one rather than
        // hand-written. A hand-written fixture pins this test to today's shape of every OTHER
        // field, so an unrelated schema change breaks it with a misleading message — which is
        // exactly what happened while writing it.
        let report = super::tests::report_with_no_telemetry();
        let current = serde_json::to_string(&report).expect("serializes");
        assert!(
            current.contains("\"input_size\""),
            "this version always states the measurement: {current}"
        );

        let previous = current.replace(",\"input_size\":null", "");
        assert!(
            !previous.contains("input_size"),
            "the older document must genuinely lack the key, or this test proves nothing"
        );

        let r: MagiReport = serde_json::from_str(&previous).expect("round-trips");
        assert!(
            r.input_size.is_none(),
            "absent must stay absent, not become a measurement nobody took"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consensus::*;
    use crate::rotation::{Lineage, RotationEvent, RotationKind};
    use crate::schema::*;

    /// Helper: build a minimal AgentOutput for testing.
    fn make_agent(
        name: AgentName,
        verdict: Verdict,
        confidence: f64,
        summary: &str,
        reasoning: &str,
        recommendation: &str,
    ) -> AgentOutput {
        AgentOutput {
            agent: name,
            verdict,
            confidence,
            summary: summary.to_string(),
            reasoning: reasoning.to_string(),
            findings: vec![],
            recommendation: recommendation.to_string(),
        }
    }

    #[test]
    fn test_no_rotation_report_section_is_empty() {
        // S16
        let f = ReportFormatter::new();
        let mut rots = std::collections::BTreeMap::new();
        rots.insert(
            AgentName::Caspar,
            AgentRotation {
                model_configured: "deepseek".into(),
                model_used: "deepseek".into(),
                chain: vec![],
                ran_unmeasured: false,
            },
        );
        let out = f.format_model_rotations(&rots);
        assert!(out.is_empty());
        assert!(!out.contains("## Model Rotations"));
    }

    #[test]
    fn test_single_hop_rotation_line_format() {
        // S15
        let f = ReportFormatter::new();
        let mut rots = std::collections::BTreeMap::new();
        rots.insert(
            AgentName::Caspar,
            AgentRotation {
                model_configured: "deepseek".into(),
                model_used: "glm".into(),
                chain: vec![RotationEvent::new(
                    Lineage::new("deepseek"),
                    Lineage::new("glm"),
                    "glm".into(),
                    RotationKind::Transport,
                    String::new(),
                )],
                ran_unmeasured: false,
            },
        );
        let out = f.format_model_rotations(&rots);
        assert!(out.contains("## Model Rotations"));
        assert!(
            out.contains("\u{27F2} Caspar rotated: deepseek \u{2192} glm (transport)"),
            "got: {out}"
        );
    }

    #[test]
    fn test_multi_hop_two_lines_in_order() {
        // S17
        let f = ReportFormatter::new();
        let mut rots = std::collections::BTreeMap::new();
        rots.insert(
            AgentName::Caspar,
            AgentRotation {
                model_configured: "deepseek".into(),
                model_used: "nemotron".into(),
                chain: vec![
                    RotationEvent::new(
                        Lineage::new("deepseek"),
                        Lineage::new("gpt-oss"),
                        "gpt-oss".into(),
                        RotationKind::Schema,
                        String::new(),
                    ),
                    RotationEvent::new(
                        Lineage::new("gpt-oss"),
                        Lineage::new("nemotron"),
                        "nemotron".into(),
                        RotationKind::Transport,
                        String::new(),
                    ),
                ],
                ran_unmeasured: false,
            },
        );
        let out = f.format_model_rotations(&rots);
        let idx1 = out.find("deepseek \u{2192} gpt-oss").expect("first hop");
        let idx2 = out.find("gpt-oss \u{2192} nemotron").expect("second hop");
        assert!(idx1 < idx2, "hops must be in chain order");
    }

    /// Helper: build a minimal ConsensusResult for testing.
    fn make_consensus(
        label: &str,
        verdict: Verdict,
        confidence: f64,
        score: f64,
        agents: &[&AgentOutput],
    ) -> ConsensusResult {
        let mut votes = BTreeMap::new();
        let mut recommendations = BTreeMap::new();
        for a in agents {
            votes.insert(a.agent, a.verdict);
            recommendations.insert(a.agent, a.recommendation.clone());
        }

        let majority_summary = agents
            .iter()
            .filter(|a| a.effective_verdict() == verdict.effective())
            .map(|a| format!("{}: {}", a.agent.display_name(), a.summary))
            .collect::<Vec<_>>()
            .join(" | ");

        // `majority_summary` is deprecated in favour of the rename in the next
        // major; this helper builds the struct the formatter renders, so it
        // keeps filling the field on purpose until then.
        #[allow(deprecated)]
        let result = ConsensusResult {
            consensus: label.to_string(),
            consensus_verdict: verdict,
            confidence,
            score,
            agent_count: agents.len(),
            votes,
            majority_summary,
            dissent: vec![],
            findings: vec![],
            conditions: vec![],
            recommendations,
        };
        result
    }

    // -- BDD Scenario 15: banner width --

    /// All banner lines are exactly 52 bytes wide — `len()` counts bytes, and bytes are
    /// what the banner guarantees; the two coincide only because the content is ASCII.
    #[test]
    fn test_banner_lines_are_exactly_52_bytes_wide() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Rec",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Conditional,
            0.85,
            "Ok",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Reject, 0.78, "Bad", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus(
            "GO WITH CAVEATS",
            Verdict::Approve,
            0.85,
            0.33,
            &[&m, &b, &c],
        );

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        for line in banner.lines() {
            if !line.is_empty() {
                assert_eq!(line.len(), 52, "Line is not 52 bytes: '{}'", line);
            }
        }
    }

    /// Banner with long consensus label still fits 52 bytes.
    #[test]
    fn test_banner_with_long_content_fits_52_bytes() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Approve, 0.95, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        for line in banner.lines() {
            if !line.is_empty() {
                assert_eq!(line.len(), 52, "Line is not 52 bytes: '{}'", line);
            }
        }
    }

    // -- BDD Scenario 16: report sections --

    /// Report with mixed consensus contains 4 markdown headers (no Consensus Summary).
    #[test]
    fn test_report_with_mixed_consensus_contains_all_headers() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good code",
            "Solid",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Conditional,
            0.85,
            "Needs work",
            "Issues",
            "Fix first",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Reject,
            0.78,
            "Problems",
            "Risky",
            "Reject",
        );
        let agents = vec![m.clone(), b.clone(), c.clone()];

        let mut consensus = make_consensus(
            "GO WITH CAVEATS",
            Verdict::Approve,
            0.85,
            0.33,
            &[&m, &b, &c],
        );
        consensus.dissent = vec![Dissent {
            agent: AgentName::Caspar,
            summary: "Problems found".to_string(),
            reasoning: "Risk is too high".to_string(),
        }];
        consensus.conditions = vec![Condition {
            agent: AgentName::Balthasar,
            condition: "Fix first".to_string(),
        }];
        consensus.findings = vec![DedupFinding {
            severity: Severity::Warning,
            title: "Test finding".to_string(),
            detail: "Detail here".to_string(),
            sources: vec![AgentName::Melchior, AgentName::Caspar],
            file: None,
            line: None,
            category: Category::Other,
            id: None,
            quote: None,
        }];

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(
            !report.contains("## Consensus Summary"),
            "Consensus Summary must not appear"
        );
        assert!(report.contains("## Key Findings"), "Missing Key Findings");
        assert!(
            report.contains("## Dissenting Opinion"),
            "Missing Dissenting Opinion"
        );
        assert!(
            report.contains("## Conditions for Approval"),
            "Missing Conditions"
        );
        assert!(
            report.contains("## Recommended Actions"),
            "Missing Recommended Actions"
        );
    }

    /// Report does not contain the "## Consensus Summary" heading.
    #[test]
    fn test_report_does_not_contain_consensus_summary_heading() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "Good",
            "R",
            "Merge",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Approve,
            0.95,
            "Good",
            "R",
            "Merge",
        );
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(!report.contains("## Consensus Summary"));
    }

    /// Report section order: banner ("+====") before any optional sections,
    /// with no "## Consensus Summary" between them.
    #[test]
    fn test_report_section_order_banner_then_findings_or_dissent_or_conditions_or_actions() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good code",
            "Solid",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Conditional,
            0.85,
            "Needs work",
            "Issues",
            "Fix first",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Reject,
            0.78,
            "Problems",
            "Risky",
            "Reject",
        );
        let agents = vec![m.clone(), b.clone(), c.clone()];

        let mut consensus = make_consensus(
            "GO WITH CAVEATS",
            Verdict::Approve,
            0.85,
            0.33,
            &[&m, &b, &c],
        );
        consensus.findings = vec![DedupFinding {
            severity: Severity::Warning,
            title: "Test finding".to_string(),
            detail: "Detail here".to_string(),
            sources: vec![AgentName::Melchior],
            file: None,
            line: None,
            category: Category::Other,
            id: None,
            quote: None,
        }];
        consensus.dissent = vec![Dissent {
            agent: AgentName::Caspar,
            summary: "Problems found".to_string(),
            reasoning: "Risk is too high".to_string(),
        }];
        consensus.conditions = vec![Condition {
            agent: AgentName::Balthasar,
            condition: "Fix first".to_string(),
        }];

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        // No Consensus Summary anywhere
        assert!(!report.contains("## Consensus Summary"));

        // Banner border must appear before all section headings
        let banner_pos = report.find("+====").expect("banner border not found");
        let actions_pos = report
            .find("## Recommended Actions")
            .expect("Recommended Actions not found");
        let findings_pos = report
            .find("## Key Findings")
            .expect("Key Findings not found");
        let dissent_pos = report
            .find("## Dissenting Opinion")
            .expect("Dissenting Opinion not found");
        let conditions_pos = report
            .find("## Conditions for Approval")
            .expect("Conditions not found");

        assert!(
            banner_pos < findings_pos,
            "banner must come before Key Findings"
        );
        assert!(
            banner_pos < dissent_pos,
            "banner must come before Dissenting Opinion"
        );
        assert!(
            banner_pos < conditions_pos,
            "banner must come before Conditions"
        );
        assert!(
            banner_pos < actions_pos,
            "banner must come before Recommended Actions"
        );

        // Section order: findings < dissent < conditions < actions
        assert!(
            findings_pos < dissent_pos,
            "Key Findings must come before Dissenting Opinion"
        );
        assert!(
            dissent_pos < conditions_pos,
            "Dissenting Opinion must come before Conditions"
        );
        assert!(
            conditions_pos < actions_pos,
            "Conditions must come before Recommended Actions"
        );
    }

    /// Report without dissent omits "## Dissenting Opinion".
    #[test]
    fn test_report_without_dissent_omits_dissent_section() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "Good",
            "R",
            "Merge",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Approve,
            0.95,
            "Good",
            "R",
            "Merge",
        );
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(!report.contains("## Dissenting Opinion"));
    }

    /// Report without conditions omits "## Conditions for Approval".
    #[test]
    fn test_report_without_conditions_omits_conditions_section() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "Good",
            "R",
            "Merge",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Approve,
            0.95,
            "Good",
            "R",
            "Merge",
        );
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(!report.contains("## Conditions for Approval"));
    }

    /// Report without findings omits "## Key Findings".
    #[test]
    fn test_report_without_findings_omits_findings_section() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "Good",
            "R",
            "Merge",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Approve,
            0.95,
            "Good",
            "R",
            "Merge",
        );
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(!report.contains("## Key Findings"));
    }

    // -- Banner formatting --

    /// format_banner generates correct ASCII art structure.
    #[test]
    fn test_format_banner_has_correct_structure() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(AgentName::Balthasar, Verdict::Reject, 0.7, "S", "R", "Rec");
        let c = make_agent(AgentName::Caspar, Verdict::Reject, 0.8, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("HOLD (2-1)", Verdict::Reject, 0.7, -0.33, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        assert!(banner.contains("MAGI SYSTEM -- VERDICT"));
        assert!(banner.contains("Melchior (Scientist)"));
        assert!(banner.contains("APPROVE"));
        assert!(banner.contains("CONSENSUS:"));
        assert!(banner.contains("HOLD (2-1)"));
    }

    /// format_init_banner shows mode, model, timeout.
    #[test]
    fn test_format_init_banner_shows_mode_model_timeout() {
        let formatter = ReportFormatter::new();
        let banner = formatter.format_init_banner(&Mode::CodeReview, "claude-sonnet", 300);

        assert!(banner.contains("code-review"), "Missing mode");
        assert!(banner.contains("claude-sonnet"), "Missing model");
        assert!(banner.contains("300"), "Missing timeout");

        for line in banner.lines() {
            if !line.is_empty() {
                assert_eq!(line.len(), 52, "Init banner line not 52 bytes: '{}'", line);
            }
        }
    }

    /// Separator line is "+" + "=" * 50 + "+".
    #[test]
    fn test_separator_format() {
        let formatter = ReportFormatter::new();
        let banner = formatter.format_init_banner(&Mode::Analysis, "test", 60);
        let sep = format!("+{}+", "=".repeat(50));

        assert!(banner.contains(&sep), "Missing separator line");
        assert_eq!(sep.len(), 52);
    }

    /// Agent line shows "Name (Title):" aligned to max label width, then " VERDICT (NN%)".
    ///
    /// With default config:
    /// - "Melchior (Scientist):"   = 21 chars → padded to 23 → 2 trailing spaces before verdict
    /// - "Balthasar (Pragmatist):" = 23 chars → max, no padding
    /// - "Caspar (Critic):"        = 17 chars → padded to 23 → 6 trailing spaces before verdict
    ///
    /// Content = "  {label:<23}{verdict_suffix}" where verdict_suffix starts with one space:
    /// - Melchior: "  Melchior (Scientist):   APPROVE (90%)"  (2+21+2 padding+1 from suffix)
    /// - Caspar:   "  Caspar (Critic):         APPROVE (78%)" (2+17+6 padding+1 from suffix)
    #[test]
    fn test_agent_line_format() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Approve, 0.78, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        // "Melchior (Scientist):" = 21 chars, padded to 23 (max): 2 extra spaces.
        // verdict_suffix starts with 1 space → total 3 spaces between colon and APPROVE.
        assert!(banner.contains("Melchior (Scientist):   APPROVE (90%)"));
        // "Caspar (Critic):" = 17 chars, padded to 23: 6 extra spaces.
        // verdict_suffix starts with 1 space → total 7 spaces between colon and APPROVE.
        assert!(banner.contains("Caspar (Critic):        APPROVE (78%)"));
    }

    // -- Report content sections --

    /// Findings section shows icon + severity + title + sources (detail is excluded from markdown).
    #[test]
    fn test_findings_section_format() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let agents = vec![m.clone()];
        let mut consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        consensus.findings = vec![DedupFinding {
            severity: Severity::Critical,
            title: "SQL injection risk".to_string(),
            detail: "User input not sanitized".to_string(),
            sources: vec![AgentName::Melchior, AgentName::Caspar],
            file: None,
            line: None,
            category: Category::Other,
            id: None,
            quote: None,
        }];

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(report.contains("[!!!]"), "Missing critical icon");
        assert!(report.contains("[CRITICAL]"), "Missing severity label");
        assert!(report.contains("SQL injection risk"), "Missing title");
        assert!(report.contains("Melchior"), "Missing source agent");
        assert!(report.contains("Caspar"), "Missing source agent");
        // detail is preserved in JSON but not rendered in markdown
        assert!(
            !report.contains("User input not sanitized"),
            "Detail must not appear in markdown report"
        );
    }

    /// Dissent section shows agent name and summary; reasoning is not rendered.
    #[test]
    fn test_dissent_section_format() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let c = make_agent(
            AgentName::Caspar,
            Verdict::Reject,
            0.8,
            "Bad",
            "Too risky",
            "Reject",
        );
        let agents = vec![m.clone(), c.clone()];
        let mut consensus = make_consensus("GO (1-1)", Verdict::Approve, 0.8, 0.0, &[&m, &c]);
        consensus.dissent = vec![Dissent {
            agent: AgentName::Caspar,
            summary: "Too many issues".to_string(),
            reasoning: "The code has critical flaws".to_string(),
        }];

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(report.contains("Caspar"), "Missing dissenting agent name");
        assert!(report.contains("Critic"), "Missing dissenting agent title");
        assert!(
            report.contains("Too many issues"),
            "Missing dissent summary"
        );
        // Reasoning is preserved in the Dissent struct (JSON) but not rendered in the report.
        assert!(
            !report.contains("The code has critical flaws"),
            "Dissent reasoning must not appear in the rendered report"
        );
    }

    /// Conditions section shows bulleted list with agent names.
    #[test]
    fn test_conditions_section_format() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Conditional,
            0.85,
            "Ok",
            "R",
            "Fix tests",
        );
        let agents = vec![m.clone(), b.clone()];
        let mut consensus =
            make_consensus("GO WITH CAVEATS", Verdict::Approve, 0.85, 0.75, &[&m, &b]);
        consensus.conditions = vec![Condition {
            agent: AgentName::Balthasar,
            condition: "Fix tests first".to_string(),
        }];

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(
            report.contains("- **Balthasar**:"),
            "Missing bullet with agent name"
        );
        assert!(report.contains("Fix tests first"), "Missing condition text");
    }

    /// Recommendations section shows per-agent recommendations.
    #[test]
    fn test_recommendations_section_format() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge immediately",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "Good",
            "R",
            "Ship it",
        );
        let agents = vec![m.clone(), b.clone()];
        let consensus = make_consensus("GO (2-0)", Verdict::Approve, 0.9, 1.0, &[&m, &b]);

        let formatter = ReportFormatter::new();
        let report = formatter.format_report(&agents, &consensus);

        assert!(
            report.contains("Merge immediately"),
            "Missing Melchior recommendation"
        );
        assert!(
            report.contains("Ship it"),
            "Missing Balthasar recommendation"
        );
    }

    /// Agent display falls back to AgentName methods when not in config.
    #[test]
    fn test_agent_display_fallback_to_agent_name_methods() {
        let config = ReportConfig {
            banner_width: 52,
            agent_titles: BTreeMap::new(),
        };
        let formatter = ReportFormatter::with_config(config).unwrap();

        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let agents = vec![m.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);

        let banner = formatter.format_banner(&agents, &consensus);
        assert!(
            banner.contains("Melchior"),
            "Should use AgentName::display_name()"
        );
    }

    // -- MagiReport tests --

    /// A minimal report with every telemetry field empty, for tests that care about the
    /// document's SHAPE rather than its contents.
    pub(super) fn report_with_no_telemetry() -> MagiReport {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        MagiReport {
            agents: vec![m],
            consensus,
            banner: "banner".to_string(),
            report: "report".to_string(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        }
    }

    /// MagiReport serializes to JSON.
    #[test]
    fn test_magi_report_serializes_to_json() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Merge",
        );
        let agents = vec![m.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);

        let report = MagiReport {
            agents,
            consensus,
            banner: "banner".to_string(),
            report: "report".to_string(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };

        let json = serde_json::to_string(&report).expect("serialize");
        assert!(json.contains("\"consensus\""));
        assert!(json.contains("\"agents\""));
        assert!(json.contains("\"degraded\""));
    }

    /// degraded=false when all 3 agents succeed.
    #[test]
    fn test_magi_report_not_degraded_with_three_agents() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Approve, 0.95, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };

        assert!(!report.degraded);
        assert!(report.failed_agents.is_empty());
    }

    // -- T04: retried_agents tests --

    /// Default-constructed MagiReport has empty retried_agents BTreeSet.
    #[test]
    fn test_magi_report_retried_agents_default_empty() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let agents = vec![m.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };
        assert!(report.retried_agents.is_empty());
    }

    /// Empty retried_agents is omitted from JSON serialization.
    #[test]
    fn test_magi_report_skip_serializing_empty_retried_agents() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let agents = vec![m.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(
            !json.contains("retried_agents"),
            "empty retried_agents must be omitted; got: {json}"
        );
    }

    /// Non-empty retried_agents serializes in alphabetical agent-name order.
    #[test]
    fn test_magi_report_serializes_non_empty_retried_agents_alphabetically() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let agents = vec![m.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        let mut retried = BTreeSet::new();
        retried.insert(AgentName::Melchior);
        retried.insert(AgentName::Balthasar);
        retried.insert(AgentName::Caspar);
        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: retried,
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(
            json.contains(r#""retried_agents":["balthasar","caspar","melchior"]"#),
            "alphabetical order required; got: {json}"
        );
    }

    /// BDD-12: `retried_agents` MUST NOT appear in the markdown report
    /// rendered by `format_report` (Python parity: telemetry stays JSON-only).
    /// The current architecture makes this structurally true — `format_report`
    /// only receives `(&[AgentOutput], &ConsensusResult)` and has no
    /// visibility into the telemetry field. This test is a regression guard:
    /// if a future change adds a parameter or threads `retried_agents` into
    /// the formatter, the markdown rendering must continue to omit the
    /// field name and value strings.
    #[test]
    fn test_magi_report_retried_agents_not_rendered_in_markdown() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Approve, 0.95, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let mut retried = BTreeSet::new();
        retried.insert(AgentName::Melchior);
        retried.insert(AgentName::Caspar);

        let formatter = ReportFormatter::new();
        let markdown = formatter.format_report(&agents, &consensus);
        let banner = formatter.format_banner(&agents, &consensus);

        // Build a report so we can also inspect the `report.report` field
        // path (which is what consumers see in stdout/CLI output).
        let report = MagiReport {
            agents,
            consensus,
            banner: banner.clone(),
            report: markdown.clone(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: retried,
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };

        // The field name must NOT leak into the human-facing render. The
        // word "retried" anywhere in the markdown would be a regression.
        assert!(
            !report.report.to_lowercase().contains("retried"),
            "markdown report must NOT contain 'retried' — got:\n{}",
            report.report
        );
        assert!(
            !report.banner.to_lowercase().contains("retried"),
            "banner must NOT contain 'retried' — got:\n{}",
            report.banner
        );
        assert!(
            !markdown.to_lowercase().contains("retried"),
            "format_report output must NOT contain 'retried' — got:\n{markdown}"
        );
    }

    /// `pool_eligibility` is EMITTED even when empty, which is the whole reason it
    /// carries no `skip_serializing_if`.
    ///
    /// The field's contract is that absent means exactly one thing — the snapshot was
    /// not computed — and that holds only while an empty map still reaches the wire.
    /// Add `skip_serializing_if = "BTreeMap::is_empty"` "for consistency with
    /// `completions`" and every other test stays green while the contract dies
    /// silently. This is the one that goes red.
    #[test]
    fn an_empty_pool_eligibility_is_still_written_to_the_wire() {
        let report = report_with_no_telemetry();
        assert!(report.pool_eligibility.is_empty(), "precondition");
        let json = serde_json::to_string(&report).expect("the report serializes");
        assert!(
            json.contains("\"pool_eligibility\""),
            "an empty map must still be emitted, or absent stops meaning 'not computed': {json}"
        );
    }

    /// A report saved before 5.0.0 carries the summary under its old key; it still loads, into the
    /// renamed field, with its content intact.
    #[test]
    fn a_report_carrying_the_pre_5_0_key_still_deserializes_into_the_new_field() {
        let json = include_str!("../tests/fixtures/magi_report_v0_3_1.json");
        assert!(json.contains("\"majority_summary\""));
        let report: MagiReport = serde_json::from_str(json).unwrap();
        let expected = serde_json::from_str::<serde_json::Value>(json).unwrap()["consensus"]
            ["majority_summary"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(report.consensus.emitted_side_summary, expected);
    }

    /// Writing never uses the old key, even for a report that was read with it.
    #[test]
    fn serialization_never_emits_the_pre_5_0_key() {
        let json = include_str!("../tests/fixtures/magi_report_v0_3_1.json");
        let report: MagiReport = serde_json::from_str(json).unwrap();
        let out = serde_json::to_string(&report).unwrap();
        assert!(!out.contains("majority_summary"), "{out}");
        assert!(out.contains("\"emitted_side_summary\""), "{out}");
    }

    /// v0.3.1 JSON fixture (no retried_agents key) deserializes with the
    /// field defaulted to empty. Backward-compatibility contract.
    ///
    /// Fixture capture path: C — constructed from v0.4 with
    /// retried_agents=BTreeSet::new(). The serialized form is NO LONGER
    /// byte-identical to what v0.3.1 produced: `pool_eligibility` is always
    /// emitted, deliberately, so that an absent key keeps meaning "not
    /// computed". What this test pins is the READING direction — an older
    /// document still deserializes — which is the contract that matters here.
    #[test]
    fn v0_3_1_shape_still_defaults_retried_agents() {
        let json = include_str!("../tests/fixtures/magi_report_v0_3_1.json");
        let report: MagiReport = serde_json::from_str(json).unwrap();
        assert!(report.retried_agents.is_empty());
        assert!(report.degraded);
        assert!(!report.failed_agents.is_empty());
        assert_eq!(report.agents.len(), 2);
    }

    /// degraded=true with failed_agents populated when agent fails.
    #[test]
    fn test_magi_report_degraded_with_failed_agents() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let agents = vec![m.clone(), b.clone()];
        let consensus = make_consensus("GO (2-0)", Verdict::Approve, 0.9, 1.0, &[&m, &b]);

        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: true,
            failed_agents: BTreeMap::from([(AgentName::Caspar, "timeout".to_string())]),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };

        assert!(report.degraded);
        assert_eq!(report.failed_agents.len(), 1);
        assert!(report.failed_agents.contains_key(&AgentName::Caspar));
    }

    // -- S07: Dissent rendered as single line (summary-only) --

    /// Two dissenters produce exactly two `**Name (Title)**:` header lines.
    #[test]
    fn test_dissent_shows_one_line_per_dissenter() {
        let formatter = ReportFormatter::new();
        let dissent = vec![
            Dissent {
                agent: AgentName::Caspar,
                summary: "Summary for Caspar".to_string(),
                reasoning: "Reasoning for Caspar that is long and detailed".to_string(),
            },
            Dissent {
                agent: AgentName::Balthasar,
                summary: "Summary for Balthasar".to_string(),
                reasoning: "Reasoning for Balthasar that is very lengthy".to_string(),
            },
        ];

        let output = formatter.format_dissent(&dissent);

        // Count lines matching the "**Name (Title)**:" pattern
        let header_lines: Vec<&str> = output
            .lines()
            .filter(|l| l.starts_with("**") && l.contains(")**:"))
            .collect();
        assert_eq!(
            header_lines.len(),
            2,
            "Expected exactly 2 dissenter header lines, got {}: {:?}",
            header_lines.len(),
            header_lines
        );
    }

    /// Each dissenter line contains the summary text but NOT the reasoning text.
    #[test]
    fn test_dissent_line_contains_summary_not_reasoning() {
        let formatter = ReportFormatter::new();
        let dissent = vec![Dissent {
            agent: AgentName::Caspar,
            summary: "Unique summary text here".to_string(),
            reasoning: "Unique reasoning text should not appear".to_string(),
        }];

        let output = formatter.format_dissent(&dissent);

        assert!(
            output.contains("Unique summary text here"),
            "Output must contain the summary"
        );
        assert!(
            !output.contains("Unique reasoning text should not appear"),
            "Output must NOT contain the reasoning"
        );
    }

    /// The dissent section ends with a blank line after the last dissenter's line.
    #[test]
    fn test_dissent_section_has_blank_line_after() {
        let formatter = ReportFormatter::new();
        let dissent = vec![Dissent {
            agent: AgentName::Caspar,
            summary: "Some summary".to_string(),
            reasoning: "Some reasoning".to_string(),
        }];

        let output = formatter.format_dissent(&dissent);

        // The output must end with "\n\n" (dissenter line + trailing blank line)
        assert!(
            output.ends_with("\n\n"),
            "Dissent section must end with a blank line (\\n\\n), got: {:?}",
            output
        );
    }

    // -- S08: Finding line layout (single line, fixed-width columns, no detail) --

    /// Finding detail text must not appear in the rendered findings section.
    ///
    /// The detail field is preserved in the JSON output (`DedupFinding::detail`)
    /// but is intentionally excluded from the markdown report.
    #[test]
    fn test_findings_line_does_not_contain_detail_text() {
        let formatter = ReportFormatter::new();
        let findings = vec![DedupFinding {
            severity: Severity::Critical,
            title: "SQL injection in query builder".to_string(),
            detail: "UNIQUE_DETAIL_SENTINEL_XYZ".to_string(),
            sources: vec![AgentName::Melchior],
            file: None,
            line: None,
            category: Category::Other,
            id: None,
            quote: None,
        }];

        let output = formatter.format_findings(&findings);

        assert!(
            !output.contains("UNIQUE_DETAIL_SENTINEL_XYZ"),
            "Detail text must not appear in the markdown findings output"
        );
    }

    /// Marker column is exactly 5 characters, left-justified.
    ///
    /// The first token before the separator space must be exactly 5 bytes
    /// (the icon padded to `FINDING_MARKER_WIDTH`).
    #[test]
    fn test_findings_line_marker_column_is_5_chars_left_justified() {
        let formatter = ReportFormatter::new();
        let findings = vec![
            DedupFinding {
                severity: Severity::Critical,
                title: "Critical finding".to_string(),
                detail: "detail".to_string(),
                sources: vec![AgentName::Melchior],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
            DedupFinding {
                severity: Severity::Warning,
                title: "Warning finding".to_string(),
                detail: "detail".to_string(),
                sources: vec![AgentName::Balthasar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
            DedupFinding {
                severity: Severity::Info,
                title: "Info finding".to_string(),
                detail: "detail".to_string(),
                sources: vec![AgentName::Caspar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
        ];

        let output = formatter.format_findings(&findings);

        for line in output.lines() {
            if line.starts_with('[') {
                // The marker column occupies positions 0..5 (5 chars), then a space at index 5.
                let marker_col = &line[..5];
                assert_eq!(
                    marker_col.len(),
                    5,
                    "Marker column must be 5 chars; got {:?} in line {:?}",
                    marker_col,
                    line
                );
                assert_eq!(
                    line.chars().nth(5),
                    Some(' '),
                    "Column 5 must be a space separator; got {:?} in line {:?}",
                    line.chars().nth(5),
                    line
                );
            }
        }
    }

    /// Severity label column is exactly 14 bytes wide (padded with trailing spaces; the
    /// padding counts characters, so the two agree only for ASCII, which the label is).
    ///
    /// The severity label token (bytes 6..20) must be exactly 14 bytes,
    /// with the markdown-decorated label left-justified inside that width.
    #[test]
    fn test_findings_line_severity_label_column_is_14_chars_left_justified() {
        let formatter = ReportFormatter::new();
        let findings = vec![
            DedupFinding {
                severity: Severity::Critical,
                title: "A".to_string(),
                detail: "d".to_string(),
                sources: vec![AgentName::Melchior],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
            DedupFinding {
                severity: Severity::Warning,
                title: "B".to_string(),
                detail: "d".to_string(),
                sources: vec![AgentName::Balthasar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
            DedupFinding {
                severity: Severity::Info,
                title: "C".to_string(),
                detail: "d".to_string(),
                sources: vec![AgentName::Caspar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
        ];

        let output = formatter.format_findings(&findings);

        for line in output.lines() {
            if line.starts_with('[') {
                // Layout: [marker:5] [space] [severity_label:14] [space] ...
                // Positions: 0-4 = marker (5 chars), 5 = space, 6-19 = severity (14 chars), 20 = space
                assert!(
                    line.len() >= 21,
                    "Line too short to contain marker+severity columns: {:?}",
                    line
                );
                let severity_col = &line[6..20];
                assert_eq!(
                    severity_col.len(),
                    14,
                    "Severity label column must be 14 chars; got {:?} in line {:?}",
                    severity_col,
                    line
                );
                assert_eq!(
                    line.chars().nth(20),
                    Some(' '),
                    "Column 20 must be a space separator after severity; got {:?} in line {:?}",
                    line.chars().nth(20),
                    line
                );
            }
        }
    }

    /// Full finding line matches the Python MAGI reference layout byte-for-byte.
    ///
    /// Format: `{marker:<5} {severity_label:<14} {title} _(from {sources})_`
    #[test]
    fn test_findings_line_matches_python_layout_exactly() {
        let formatter = ReportFormatter::new();
        let findings = vec![
            DedupFinding {
                severity: Severity::Critical,
                title: "Test title".to_string(),
                detail: "ignored detail".to_string(),
                sources: vec![AgentName::Melchior, AgentName::Caspar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
            DedupFinding {
                severity: Severity::Warning,
                title: "Missing retry logic".to_string(),
                detail: "ignored detail".to_string(),
                sources: vec![AgentName::Balthasar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
            DedupFinding {
                severity: Severity::Info,
                title: "Consider timeout".to_string(),
                detail: "ignored detail".to_string(),
                sources: vec![AgentName::Caspar],
                file: None,
                line: None,
                category: Category::Other,
                id: None,
                quote: None,
            },
        ];

        let output = formatter.format_findings(&findings);

        // Exact expected lines per Python MAGI reference layout
        let expected_critical = "[!!!] **[CRITICAL]** Test title _(from Melchior, Caspar)_";
        let expected_warning = "[!!]  **[WARNING]**  Missing retry logic _(from Balthasar)_";
        let expected_info = "[i]   **[INFO]**     Consider timeout _(from Caspar)_";

        assert!(
            output.contains(expected_critical),
            "Critical line does not match Python layout.\nExpected: {:?}\nOutput:\n{}",
            expected_critical,
            output
        );
        assert!(
            output.contains(expected_warning),
            "Warning line does not match Python layout.\nExpected: {:?}\nOutput:\n{}",
            expected_warning,
            output
        );
        assert!(
            output.contains(expected_info),
            "Info line does not match Python layout.\nExpected: {:?}\nOutput:\n{}",
            expected_info,
            output
        );
    }

    // -- S10: fit_content helper --

    /// fit_content returns input unchanged when input length <= width.
    #[test]
    fn test_fit_content_returns_input_when_shorter_than_width() {
        assert_eq!(fit_content("hello", 10, ""), "hello");
        assert_eq!(fit_content("hi", 10, "lo"), "hi");
    }

    /// fit_content returns input unchanged when input length exactly equals width.
    #[test]
    fn test_fit_content_returns_input_when_exactly_width() {
        assert_eq!(fit_content("hello", 5, ""), "hello");
        assert_eq!(fit_content("abcde", 5, "lo"), "abcde");
    }

    /// fit_content preserves the suffix and ellipsizes the prefix when prefix overflows.
    #[test]
    fn test_fit_content_preserves_suffix_when_prefix_overflows() {
        // content = "abcdefghij" (10), width = 8, preserve_suffix = "hij"
        // prefix_budget = 8 - 3 - 3 = 2
        // prefix_source = "abcdefg" (content minus last 3 chars)
        // prefix_source[..2] = "ab"
        // result = "ab...hij" (8 chars)
        assert_eq!(fit_content("abcdefghij", 8, "hij"), "ab...hij");
    }

    /// fit_content falls back to tail-cut when no suffix is given.
    #[test]
    fn test_fit_content_falls_back_to_tail_cut_when_no_suffix() {
        // content = "abcdefghij" (10), width = 6, preserve_suffix = ""
        // fallback: cutoff = max(1, 6-3) = 3, result = "abc..."
        assert_eq!(fit_content("abcdefghij", 6, ""), "abc...");
    }

    /// fit_content falls back to tail-cut when suffix + ellipsis >= width.
    #[test]
    fn test_fit_content_falls_back_to_tail_cut_when_suffix_plus_ellipsis_exceeds_width() {
        // preserve_suffix = "xy" (2), ELLIPSIS = 3 bytes, total = 5 = width
        // condition: len(preserve_suffix) + 3 >= width  →  2 + 3 >= 5  → true → fallback
        // cutoff = max(1, 5-3) = 2, result = "ab..."
        assert_eq!(fit_content("abcdefghij", 5, "xy"), "ab...");
    }

    /// fit_content never appends a suffix the content did not carry.
    ///
    /// Step 3's precondition (`content` ends with
    /// `preserve_suffix`) was only a `debug_assert!`, so release builds took the branch
    /// regardless. Two consequences, and the quiet one is worse: it **fabricates** — it
    /// lops `preserve_suffix.len()` bytes off the tail and appends the suffix, so
    /// `("abcdefghij", 9, "xyz")` used to render `abc...xyz`, inventing a `xyz` that was
    /// never in the input. With non-ASCII content that same byte offset can also land
    /// inside a codepoint and panic — in a formatter, on the report that IS the product.
    ///
    /// A library must not invent text. When the invariant does not hold the function
    /// degrades to the same tail-cut Step 2 uses, which is honest about what it dropped.
    #[test]
    fn test_fit_content_does_not_fabricate_a_suffix_the_content_lacks() {
        // width 9: suffix(3) + ellipsis(3) < 9, so Step 2 does not catch it and Step 3
        // runs — with a `preserve_suffix` that is NOT a suffix of `content`.
        let result = fit_content("abcdefghij", 9, "xyz");
        assert!(
            !result.ends_with("xyz"),
            "fit_content invented a suffix absent from the input: {result:?}"
        );
        assert_eq!(result, "abcdef...", "expected the honest tail-cut");
    }

    /// fit_content ellipsis is exactly three dots.
    #[test]
    fn test_fit_content_ellipsis_is_exactly_three_dots() {
        let result = fit_content("abcdefghij", 6, "");
        assert!(
            result.ends_with("..."),
            "Expected ellipsis '...', got: {:?}",
            result
        );
        let ellipsis_start = result.len() - 3;
        assert_eq!(&result[ellipsis_start..], "...");
    }

    /// fit_content resulting byte length equals width when truncation occurs.
    #[test]
    fn test_fit_content_resulting_length_equals_width_when_truncated() {
        // All cases where content.len() > width must produce exactly width bytes
        // (except width < 4 edge case documented below)
        for w in 4..=20usize {
            let content = "a".repeat(w + 5);
            let result = fit_content(&content, w, "");
            assert_eq!(
                result.len(),
                w,
                "Expected result length {w} for width={w}, got {} from {:?}",
                result.len(),
                result
            );
        }
        // With suffix
        let result = fit_content("abcdefghij", 8, "hij");
        assert_eq!(
            result.len(),
            8,
            "Expected 8, got {}: {:?}",
            result.len(),
            result
        );
    }

    /// fit_content boundary at width=1: Python-literal fallback produces "a..." (4 bytes).
    ///
    /// For width < 4, the result length exceeds `width` (cannot fit ellipsis + 1 char).
    /// This is an accepted edge case documented in the spec — a literal port of Python behavior.
    /// Callers should ensure `width >= 4` for sensible truncation.
    ///
    /// Exercised through [`tail_cut`], which is the code that actually implements the
    /// behavior and carries no width assertion — so this runs in **every** profile.
    ///
    /// It used to be `#[cfg(not(debug_assertions))]` on `fit_content`, because that
    /// function's `debug_assert!(width >= 4)` fires first in debug. The effect was a test
    /// that never ran where it mattered: CI builds tests in debug, so the only documented
    /// edge case of this function went unverified on every push. Extracting `tail_cut`
    /// made the behavior reachable without disabling the
    /// assertion that protects real callers.
    #[test]
    fn test_tail_cut_boundary_width_1_exceeds_width_by_design() {
        // width=1: cutoff = max(1, 1.saturating_sub(3)) = max(1, 0) = 1
        // result = "a..." (4 bytes, exceeds width — documented edge case, a literal port
        // of the Python behavior: one char plus the ellipsis cannot fit in 1).
        assert_eq!(tail_cut("abc", 1, "..."), "a...");
    }

    // -- S10: Banner column alignment --

    /// All agent labels are left-aligned to the same column width (max_label_len).
    #[test]
    fn test_banner_labels_are_column_aligned_to_max_label_len() {
        // Default config: Melchior (Scientist): = 21, Balthasar (Pragmatist): = 23, Caspar (Critic): = 17
        // max_label_len = 23
        // After alignment: all verdict suffixes start at the same column
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Approve, 0.78, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus("STRONG GO", Verdict::Approve, 0.9, 1.0, &[&m, &b, &c]);

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        // Find the agent content lines (not separator, not header, not consensus)
        // Each agent line starts with "|  " and contains a verdict.
        // The verdict suffix " APPROVE (NN%)" must start at the same column in all lines.
        let agent_lines: Vec<&str> = banner
            .lines()
            .filter(|l| l.starts_with('|') && l.contains("APPROVE") && !l.contains("CONSENSUS"))
            .collect();

        assert_eq!(agent_lines.len(), 3, "Expected 3 agent lines");

        // Find position of " APPROVE" in each line — must be the same for all
        let verdict_positions: Vec<usize> = agent_lines
            .iter()
            .map(|l| l.find(" APPROVE").expect("APPROVE not found"))
            .collect();

        let first_pos = verdict_positions[0];
        for (i, &pos) in verdict_positions.iter().enumerate() {
            assert_eq!(
                pos, first_pos,
                "Agent line {i} has APPROVE at column {pos}, expected {first_pos}\nLines: {agent_lines:?}"
            );
        }
    }

    /// When a label is so long that the rendered line would overflow, the label is ellipsized
    /// but the verdict suffix is preserved intact.
    #[test]
    fn test_banner_verdict_preserved_when_label_exceeds_width() {
        // Use a very long title that would push the line over banner_inner (50 chars)
        let mut config = ReportConfig::default();
        config.agent_titles.insert(
            AgentName::Balthasar,
            (
                "Balthasar".to_string(),
                "Very Long Pragmatist Title Indeed Here".to_string(),
            ),
        );
        let formatter = ReportFormatter::with_config(config).unwrap();

        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Approve,
            0.85,
            "S",
            "R",
            "Rec",
        );
        let agents = vec![b.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.85, 1.0, &[&b]);

        let banner = formatter.format_banner(&agents, &consensus);

        // All lines must still be exactly 52 bytes (`len()` counts bytes; ASCII content)
        for line in banner.lines() {
            if !line.is_empty() {
                assert_eq!(line.len(), 52, "Line is not 52 bytes: {:?}", line);
            }
        }

        // The verdict suffix must appear intact in the banner
        let verdict_suffix = " APPROVE (85%)";
        assert!(
            banner.contains(verdict_suffix),
            "Verdict suffix {:?} must be preserved in banner:\n{}",
            verdict_suffix,
            banner
        );
    }

    /// The consensus line for GO WITH CAVEATS includes the split count (e.g., "GO WITH CAVEATS (2-1)").
    #[test]
    fn test_banner_consensus_line_includes_split_for_go_with_caveats() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let b = make_agent(AgentName::Balthasar, Verdict::Approve, 0.8, "S", "R", "Rec");
        let c = make_agent(AgentName::Caspar, Verdict::Reject, 0.75, "S", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        // The consensus label must include the split — this is produced by the consensus engine (S05)
        let consensus = make_consensus(
            "GO WITH CAVEATS (2-1)",
            Verdict::Approve,
            0.8,
            0.33,
            &[&m, &b, &c],
        );

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        assert!(
            banner.contains("GO WITH CAVEATS (2-1)"),
            "Banner consensus line must include the split count: {banner}"
        );

        // All lines must be exactly 52 bytes (`len()` counts bytes; ASCII content)
        for line in banner.lines() {
            if !line.is_empty() {
                assert_eq!(line.len(), 52, "Line is not 52 bytes: {:?}", line);
            }
        }
    }

    /// All lines of format_banner output are exactly banner_width (52) bytes.
    ///
    /// Re-verifies the existing invariant after alignment changes.
    #[test]
    fn test_banner_all_lines_are_exactly_banner_width() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "R",
            "Rec",
        );
        let b = make_agent(
            AgentName::Balthasar,
            Verdict::Conditional,
            0.85,
            "Ok",
            "R",
            "Rec",
        );
        let c = make_agent(AgentName::Caspar, Verdict::Reject, 0.78, "Bad", "R", "Rec");
        let agents = vec![m.clone(), b.clone(), c.clone()];
        let consensus = make_consensus(
            "GO WITH CAVEATS (2-1)",
            Verdict::Approve,
            0.85,
            0.33,
            &[&m, &b, &c],
        );

        let formatter = ReportFormatter::new();
        let banner = formatter.format_banner(&agents, &consensus);

        for line in banner.lines() {
            if !line.is_empty() {
                assert_eq!(line.len(), 52, "Line is not 52 bytes: {:?}", line);
            }
        }
    }

    /// Agent names in JSON are lowercase.
    #[test]
    fn test_magi_report_json_agent_names_lowercase() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let agents = vec![m.clone()];
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);

        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };

        let json = serde_json::to_string(&report).expect("serialize");
        assert!(
            json.contains("\"melchior\""),
            "Agent name should be lowercase in JSON"
        );
        assert!(
            !json.contains("\"Melchior\""),
            "Agent name should NOT be capitalized in JSON"
        );
    }

    /// consensus.confidence is rounded to 2 decimals.
    #[test]
    fn test_magi_report_confidence_rounded() {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let agents = vec![m.clone()];
        let mut consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.86, 1.0, &[&m]);
        consensus.confidence = 0.8567;

        let report = MagiReport {
            agents,
            consensus,
            banner: String::new(),
            report: String::new(),
            degraded: false,
            failed_agents: BTreeMap::new(),
            retried_agents: BTreeSet::new(),
            rotations: BTreeMap::new(),
            extraction_failures: BTreeMap::new(),
            input_size: None,
            completions: BTreeMap::new(),
            pool_eligibility: BTreeMap::new(),
        };

        // Confidence rounding is done by the consensus engine, not by MagiReport.
        // Here we verify the field value is preserved as-is during serialization.
        let json = serde_json::to_string(&report).expect("serialize");
        assert!(
            json.contains("0.8567"),
            "Confidence should be serialized as-is (rounding is consensus engine's job)"
        );
    }

    // -- ReportConfig::new_checked tests --

    /// ReportConfig::new_checked accepts all ASCII titles.
    #[test]
    fn test_new_checked_accepts_all_ascii_titles() {
        let mut agent_titles = BTreeMap::new();
        agent_titles.insert(
            AgentName::Melchior,
            ("Melchior".to_string(), "Scientist".to_string()),
        );
        agent_titles.insert(
            AgentName::Balthasar,
            ("Balthasar".to_string(), "Pragmatist".to_string()),
        );
        agent_titles.insert(
            AgentName::Caspar,
            ("Caspar".to_string(), "Critic".to_string()),
        );

        let result = ReportConfig::new_checked(52, agent_titles);
        assert!(result.is_ok(), "Should accept all ASCII titles");
        let config = result.unwrap();
        assert_eq!(config.banner_width, 52);
    }

    /// ReportConfig::new_checked rejects non-ASCII display_name.
    #[test]
    fn test_new_checked_rejects_non_ascii_display_name() {
        let mut agent_titles = BTreeMap::new();
        agent_titles.insert(
            AgentName::Melchior,
            ("Mélchior".to_string(), "Scientist".to_string()),
        );

        let result = ReportConfig::new_checked(52, agent_titles);
        assert!(result.is_err(), "Should reject non-ASCII display_name");
        let err = result.unwrap_err();
        let ReportError::NonAsciiTitle {
            agent,
            field,
            value,
            ..
        } = err
        else {
            panic!("expected NonAsciiTitle, got {err:?}");
        };
        assert_eq!(agent, AgentName::Melchior);
        assert_eq!(field, "display_name");
        assert_eq!(value, "Mélchior");
    }

    /// ReportConfig::new_checked rejects non-ASCII title field.
    #[test]
    fn test_new_checked_rejects_non_ascii_title_field() {
        let mut agent_titles = BTreeMap::new();
        agent_titles.insert(
            AgentName::Balthasar,
            ("Balthasar".to_string(), "Pragmátist".to_string()),
        );

        let result = ReportConfig::new_checked(52, agent_titles);
        assert!(result.is_err(), "Should reject non-ASCII title");
        let err = result.unwrap_err();
        let ReportError::NonAsciiTitle {
            agent,
            field,
            value,
            ..
        } = err
        else {
            panic!("expected NonAsciiTitle, got {err:?}");
        };
        assert_eq!(agent, AgentName::Balthasar);
        assert_eq!(field, "title");
        assert_eq!(value, "Pragmátist");
    }

    // -- ReportConfig::new_checked rejects banner_width too small --

    #[test]
    fn test_new_checked_rejects_banner_width_too_small() {
        let titles = BTreeMap::new();
        for width in [0usize, 1, 4, 7] {
            let result = ReportConfig::new_checked(width, titles.clone());
            assert!(result.is_err(), "banner_width={width} should be rejected");
            assert_eq!(
                result.unwrap_err(),
                ReportError::BannerTooSmall {
                    requested: width,
                    minimum: ReportConfig::MIN_BANNER_WIDTH,
                },
                "wrong error variant for banner_width={width}"
            );
        }
    }

    #[test]
    fn test_new_checked_accepts_banner_width_at_minimum() {
        let titles = BTreeMap::new();
        assert!(
            ReportConfig::new_checked(ReportConfig::MIN_BANNER_WIDTH, titles).is_ok(),
            "banner_width == MIN_BANNER_WIDTH should be accepted"
        );
    }

    // -- ReportFormatter::with_config re-validation tests (Fix 1) --

    /// with_config rejects banner_width below minimum even when set via field mutation.
    #[test]
    fn test_with_config_rejects_banner_width_too_small() {
        // Construct directly to bypass new_checked validation and test that with_config
        // catches the invalid value at formatter construction time.
        let cfg = ReportConfig {
            banner_width: 1,
            ..ReportConfig::default()
        };
        match ReportFormatter::with_config(cfg) {
            Err(ReportError::BannerTooSmall { requested, minimum }) => {
                assert_eq!(requested, 1);
                assert_eq!(minimum, ReportConfig::MIN_BANNER_WIDTH);
            }
            Err(other) => panic!("expected BannerTooSmall, got {other:?}"),
            Ok(_) => panic!("with_config must re-validate banner_width"),
        }
    }

    /// with_config rejects non-ASCII agent title set after default construction.
    #[test]
    fn test_with_config_rejects_non_ascii_agent_title() {
        let mut titles = BTreeMap::new();
        titles.insert(
            AgentName::Melchior,
            ("Ménagère".to_string(), "Scientist".to_string()),
        );
        let cfg = ReportConfig {
            banner_width: 52,
            agent_titles: titles,
        };
        match ReportFormatter::with_config(cfg) {
            Err(ReportError::NonAsciiTitle { agent, field, .. }) => {
                assert_eq!(agent, AgentName::Melchior);
                assert_eq!(field, "display_name");
            }
            Err(other) => panic!("expected NonAsciiTitle, got {other:?}"),
            Ok(_) => panic!("with_config must reject non-ASCII titles"),
        }
    }

    // -- T6: MagiReport non_exhaustive + structured-field guard tests --

    /// Regression guard: format_findings must NOT render file, category, or id
    /// in the markdown output. These are JSON-only telemetry fields.
    ///
    /// If this test fails, format_findings has started leaking structured
    /// fields into the report — fix that before proceeding.
    #[test]
    fn test_report_markdown_omits_structured_finding_fields() {
        let f = DedupFinding {
            severity: Severity::Warning,
            title: "T".into(),
            detail: "D".into(),
            sources: vec![AgentName::Melchior],
            file: Some("src/secret_path.rs".into()),
            line: Some(42),
            category: Category::LogicError,
            id: Some("abc123def4567890".into()),
            quote: None,
        };
        let md = ReportFormatter::new().format_findings(std::slice::from_ref(&f));
        assert!(
            !md.contains("src/secret_path.rs"),
            "format_findings must not render `file` — got:\n{md}"
        );
        assert!(
            !md.contains("category"),
            "format_findings must not render `category` — got:\n{md}"
        );
        assert!(
            !md.contains("abc123def4567890"),
            "format_findings must not render `id` — got:\n{md}"
        );
    }

    /// Backward-compat guard: a v0.3.1-era JSON finding (no file/line/category
    /// keys) deserializes with the new fields at their serde defaults:
    /// `file == None`, `line == None`, `category == Category::Other`.
    ///
    /// Uses an inline JSON snippet rather than the existing fixture (which has
    /// `findings: []`) so we can exercise a non-empty findings array without
    /// modifying the shared fixture.
    #[test]
    fn test_dedup_finding_legacy_json_defaults_structured_fields() {
        // Simulate a DedupFinding serialized by v0.3.1 (no file/line/category/id keys).
        let json = r#"{
            "severity": "warning",
            "title": "Legacy finding",
            "detail": "Some detail",
            "sources": ["melchior"]
        }"#;
        let finding: DedupFinding =
            serde_json::from_str(json).expect("legacy DedupFinding JSON must deserialize cleanly");
        assert_eq!(finding.file, None, "absent `file` must default to None");
        assert_eq!(finding.line, None, "absent `line` must default to None");
        assert_eq!(
            finding.category,
            Category::Other,
            "absent `category` must default to Category::Other"
        );
        assert_eq!(finding.id, None, "absent `id` must default to None");
        assert_eq!(finding.title, "Legacy finding");
    }

    // -- input-size section (Eje B) --

    /// The single-agent, clean-consensus fixture every "nothing to report" test builds on,
    /// extracted so `report_text` and the `## Completions` tests share exactly one
    /// construction of a clean run instead of two that could drift apart.
    fn clean_agents_and_consensus() -> (Vec<AgentOutput>, ConsensusResult) {
        let m = make_agent(AgentName::Melchior, Verdict::Approve, 0.9, "S", "R", "Rec");
        let consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        (vec![m], consensus)
    }

    /// Renders a report with the given input-size telemetry and nothing else going on.
    fn report_text(size: Option<&InputSize>) -> String {
        let (agents, consensus) = clean_agents_and_consensus();
        ReportFormatter::new().format_report_with_input_size(
            &agents,
            &consensus,
            &BTreeMap::new(),
            false,
            &BTreeMap::new(),
            size,
        )
    }

    #[test]
    fn a_clean_run_gains_no_section_at_all() {
        let size = InputSize {
            estimated_tokens: 10,
            warn_threshold: 150_000,
            exceeded: false,
        };
        let out = report_text(Some(&size));
        assert!(
            !out.contains("Input Size"),
            "nothing exceeded, so nothing is announced:\n{out}"
        );
    }

    #[test]
    fn a_report_from_before_this_version_also_gains_nothing() {
        let out = report_text(None);
        assert!(!out.contains("Input Size"));
    }

    #[test]
    fn an_exceeded_run_gains_exactly_one_section_naming_both_numbers() {
        let size = InputSize {
            estimated_tokens: 200_000,
            warn_threshold: 150_000,
            exceeded: true,
        };
        let out = report_text(Some(&size));
        assert_eq!(
            out.matches("## Input Size").count(),
            1,
            "exactly one section:\n{out}"
        );
        assert!(out.contains("200000"), "the estimate is shown:\n{out}");
        assert!(
            out.contains("150000"),
            "and the threshold it was compared against:\n{out}"
        );
    }

    /// Audited with a DIFF, not by eye. "Looks the same" is exactly how a stray blank line
    /// ships: this compares the two strings byte for byte.
    #[test]
    fn a_clean_run_is_byte_identical_to_one_that_never_measured() {
        let below = InputSize {
            estimated_tokens: 10,
            warn_threshold: 150_000,
            exceeded: false,
        };
        assert_eq!(
            report_text(Some(&below)),
            report_text(None),
            "measuring and staying under must leave the text untouched"
        );
    }

    /// And the section is the ONLY difference when it does fire — it must not disturb the
    /// sections around it.
    #[test]
    fn the_section_is_the_only_thing_an_exceeded_run_adds() {
        let over = InputSize {
            estimated_tokens: 200_000,
            warn_threshold: 150_000,
            exceeded: true,
        };
        let with = report_text(Some(&over));
        let without = report_text(None);

        // Cut the section back out, using the section's OWN rendering as the unit of removal —
        // not an offset guessed from the surrounding headings, which silently swallows the
        // newline that separates them. If what remains is not byte-for-byte the clean report,
        // the section did more than insert itself, and no amount of reading would reveal it.
        let section = ReportFormatter::new().format_input_size(Some(&over));
        assert!(!section.is_empty(), "the section must render at all");

        assert_eq!(
            with.replace(&section, ""),
            without,
            "removing the section must restore the untouched report exactly"
        );
    }

    // ---------------------------------------------------------------------
    // Task 6 — `## Completions` in the human report (R-3).
    // ---------------------------------------------------------------------

    fn rec(
        finish: Option<FinishReason>,
        reasoning: ReasoningState,
        control: ReasoningControl,
    ) -> CompletionRecord {
        let mut r = CompletionRecord::new("m".to_string(), 16_384)
            .with_reasoning(reasoning)
            .with_control(control);
        if let Some(f) = finish {
            r = r.with_finish(f);
        }
        r
    }

    #[test]
    fn a_record_is_noteworthy_under_exactly_four_conditions() {
        use ReasoningControl as C;
        use ReasoningState as S;
        let zero = || S::Measured {
            chars: 0,
            text: None,
        };
        // The clean record: nothing to say.
        assert!(!is_noteworthy(&rec(
            Some(FinishReason::Stop),
            zero(),
            C::Default
        )));
        assert!(!is_noteworthy(&rec(None, S::NotMeasured, C::Default)));
        // 1. cut
        assert!(is_noteworthy(&rec(
            Some(FinishReason::Length),
            zero(),
            C::Default
        )));
        // 2. the channel did something
        assert!(is_noteworthy(&rec(
            Some(FinishReason::Stop),
            S::Measured {
                chars: 1,
                text: None
            },
            C::Default
        )));
        // 3. a control was not honoured — with and without a readable length
        assert!(is_noteworthy(&rec(
            Some(FinishReason::Stop),
            S::Unsupported {
                backend: "b".into(),
                chars: None,
                text: None
            },
            C::Default
        )));
        assert!(is_noteworthy(&rec(
            Some(FinishReason::Stop),
            S::Unsupported {
                backend: "b".into(),
                chars: Some(208),
                text: None
            },
            C::Default
        )));
        // 4. a control was asked — even when the answer is a measured zero (E-3c)
        assert!(is_noteworthy(&rec(
            Some(FinishReason::Stop),
            zero(),
            C::Disabled
        )));
        assert!(is_noteworthy(&rec(
            Some(FinishReason::Stop),
            zero(),
            C::Enabled
        )));
    }

    fn completions_for(
        entries: Vec<(AgentName, Vec<CompletionRecord>)>,
    ) -> BTreeMap<AgentName, Vec<CompletionRecord>> {
        entries.into_iter().collect()
    }

    /// The report text with the given completions, everything else fixed and clean. Built on
    /// the same fixtures `report_text` uses, so the ONLY variable is the map.
    fn report_with_completions(c: &BTreeMap<AgentName, Vec<CompletionRecord>>) -> String {
        let (agents, consensus) = clean_agents_and_consensus();
        ReportFormatter::new().format_report_with_completions(
            &agents,
            &consensus,
            &BTreeMap::new(),
            false,
            &BTreeMap::new(),
            None,
            c,
        )
    }

    /// E-3: three cut attempts for Caspar and one clean one for Melchior — all four rows
    /// render, in seat order then attempt order, once anything is noteworthy.
    #[test]
    fn the_completions_section_lists_every_attempt_when_one_is_noteworthy() {
        let cut = |chars: usize| {
            CompletionRecord::new("nemotron".to_string(), 16_384)
                .with_finish(FinishReason::Length)
                .with_completion_tokens(16_384)
                .with_reasoning(ReasoningState::Measured { chars, text: None })
        };
        let clean = CompletionRecord::new("glm".to_string(), 16_384)
            .with_finish(FinishReason::Stop)
            .with_completion_tokens(1_073)
            .with_reasoning(ReasoningState::Measured {
                chars: 0,
                text: None,
            });
        let c = completions_for(vec![
            (
                AgentName::Caspar,
                vec![cut(61_204), cut(58_990), cut(63_112)],
            ),
            (AgentName::Melchior, vec![clean]),
        ]);
        let out = report_with_completions(&c);
        assert_eq!(out.matches("## Completions").count(), 1, "{out}");
        let section = ReportFormatter::new().format_completions(&c);
        let rows: Vec<&str> = section.lines().filter(|l| l.contains(" · ")).collect();
        assert_eq!(rows.len(), 4, "{section}");
        // Row order follows AgentName's Ord (alphabetical: Balthasar < Caspar < Melchior), so
        // Caspar's three rows precede Melchior's one. Assert by content, not by position.
        let caspar_rows: Vec<&&str> = rows.iter().filter(|r| r.contains("nemotron")).collect();
        assert_eq!(caspar_rows.len(), 3);
        for (row, chars) in caspar_rows.iter().zip(["61204", "58990", "63112"]) {
            assert!(
                row.contains("length") && row.contains("16384 / 16384") && row.contains(chars),
                "{row}"
            );
        }
        assert!(
            rows.iter()
                .any(|r| r.contains("glm") && r.contains("stop") && r.contains("1073 / 16384")),
            "{section}"
        );
    }

    /// E-3b: a clean run is byte-identical to a report that carries no completions at all.
    #[test]
    fn a_clean_run_renders_no_completions_section_and_is_byte_identical() {
        let clean = CompletionRecord::new("m".to_string(), 16_384)
            .with_finish(FinishReason::Stop)
            .with_completion_tokens(900)
            .with_reasoning(ReasoningState::Measured {
                chars: 0,
                text: None,
            });
        let c = completions_for(vec![
            (AgentName::Melchior, vec![clean.clone()]),
            (AgentName::Balthasar, vec![clean.clone()]),
            (AgentName::Caspar, vec![clean]),
        ]);
        assert_eq!(
            report_with_completions(&c),
            report_with_completions(&BTreeMap::new())
        );
    }

    /// E-3c: a switch that WORKED is news — a measured zero under `Disabled` renders.
    #[test]
    fn a_disabled_control_with_a_measured_zero_is_reported() {
        let r = CompletionRecord::new("glm".to_string(), 16_384)
            .with_finish(FinishReason::Stop)
            .with_reasoning(ReasoningState::Measured {
                chars: 0,
                text: None,
            })
            .with_control(ReasoningControl::Disabled);
        let c = completions_for(vec![(AgentName::Caspar, vec![r])]);
        let out = report_with_completions(&c);
        assert!(out.contains("## Completions"), "{out}");
        assert!(
            out.contains("disabled") && out.contains("0 characters"),
            "{out}"
        );
    }

    /// Absent counts render as `—`, never as `0`; the three reasoning states are told apart.
    #[test]
    fn absent_counts_render_as_a_dash_and_the_three_states_are_distinguishable() {
        let unsupported = CompletionRecord::new("a".to_string(), 16_384).with_reasoning(
            ReasoningState::Unsupported {
                backend: "ollama".into(),
                chars: Some(208),
                text: None,
            },
        );
        let not_measured =
            CompletionRecord::new("b".to_string(), 16_384).with_finish(FinishReason::Length);
        let c = completions_for(vec![(AgentName::Melchior, vec![unsupported, not_measured])]);
        let section = ReportFormatter::new().format_completions(&c);
        assert!(
            section.contains("— / 16384"),
            "no count rendered as a dash: {section}"
        );
        assert!(
            !section.contains("0 / 16384"),
            "an absent count must never read as zero: {section}"
        );
        assert!(
            section.contains("unsupported") && section.contains("208"),
            "{section}"
        );
        assert!(section.contains("not measured"), "{section}");
    }

    /// The spec fixes the POSITION: after `## Model Rotations`, before `## Extraction
    /// Failures`. Pinned by byte index in a report that carries all three sections — a
    /// section that renders in the wrong place passes every `contains` and fails only here.
    #[test]
    fn the_completions_section_sits_after_model_rotations_and_before_extraction_failures() {
        let (agents, consensus) = clean_agents_and_consensus();
        let mut rotations = BTreeMap::new();
        rotations.insert(
            AgentName::Caspar,
            AgentRotation {
                model_configured: "deepseek".into(),
                model_used: "glm".into(),
                chain: vec![RotationEvent::new(
                    Lineage::new("deepseek"),
                    Lineage::new("zhipu"),
                    "glm".to_string(),
                    RotationKind::EmptyCompletion,
                    "empty completion".to_string(),
                )],
                ran_unmeasured: false,
            },
        );
        let mut failures = BTreeMap::new();
        failures.insert(
            AgentName::Melchior,
            vec![ExtractionFailure {
                model: "m".into(),
                attempt: 1,
                cause: ExtractionFailureCause::MissingMarkers,
            }],
        );
        let cut =
            CompletionRecord::new("deepseek".to_string(), 16_384).with_finish(FinishReason::Length);
        let completions = completions_for(vec![(AgentName::Caspar, vec![cut])]);
        let out = ReportFormatter::new().format_report_with_completions(
            &agents,
            &consensus,
            &rotations,
            false,
            &failures,
            None,
            &completions,
        );
        let rot = out.find("## Model Rotations").expect("rotations render");
        let comp = out.find("## Completions").expect("completions render");
        let ext = out.find("## Extraction Failures").expect("failures render");
        assert!(
            rot < comp && comp < ext,
            "order was rotations@{rot}, completions@{comp}, failures@{ext}:\n{out}"
        );
    }

    /// The section is the ONLY thing a noteworthy run adds: cut it back out and the clean
    /// report remains, byte for byte.
    #[test]
    fn the_completions_section_is_the_only_thing_a_noteworthy_run_adds() {
        let cut = CompletionRecord::new("m".to_string(), 16_384).with_finish(FinishReason::Length);
        let c = completions_for(vec![(AgentName::Caspar, vec![cut])]);
        let with = report_with_completions(&c);
        let section = ReportFormatter::new().format_completions(&c);
        assert!(!section.is_empty());
        assert_eq!(
            with.replace(&section, ""),
            report_with_completions(&BTreeMap::new())
        );
    }

    // ---------------------------------------------------------------------
    // Task 13 — `CompletionRecord` and the `completions` field.
    //
    // The type and the field only. What POPULATES them is Task 13b, so the
    // assertions here are about honesty of construction and about the shape of
    // the serialized document, never about a run.
    // ---------------------------------------------------------------------

    #[test]
    fn a_fresh_record_measures_nothing_and_says_so() {
        // `new` takes only what is ALWAYS known — the model and the cap, both set
        // by the caller, neither read off the response. Everything measurable
        // starts absent, because a zero meaning "nobody counted" is
        // indistinguishable from a real zero.
        let r = CompletionRecord::new("glm-5.2".to_string(), 16_384);
        assert_eq!(r.model, "glm-5.2");
        assert_eq!(r.cap, 16_384);
        assert_eq!(r.finish, None);
        assert_eq!(r.completion_tokens, None);
        assert_eq!(r.prompt_tokens, None);
        assert_eq!(r.reasoning, ReasoningState::NotMeasured);
    }

    #[test]
    fn from_telemetry_invents_nothing_when_nothing_was_measured() {
        let r = CompletionRecord::from_telemetry(
            "m".to_string(),
            4096,
            &CompletionTelemetry::unmeasured(),
        );
        assert_eq!(r.finish, None);
        assert_eq!(r.completion_tokens, None);
        assert_eq!(r.prompt_tokens, None);
        assert_eq!(r.reasoning, ReasoningState::NotMeasured);
        // The two the provider never knows still come from the caller.
        assert_eq!(r.model, "m");
        assert_eq!(r.cap, 4096);
    }

    #[test]
    fn from_telemetry_copies_every_measurement_across() {
        // The ONE conversion from what the provider measured to what the report
        // keeps. Written once because two places building this record is how the
        // two start disagreeing about what "not measured" means.
        let t = CompletionTelemetry::unmeasured()
            .with_finish(FinishReason::Length)
            .with_completion_tokens(4096)
            .with_prompt_tokens(63_926)
            .with_reasoning(ReasoningState::Measured {
                chars: 15_409,
                text: None,
            });
        let r = CompletionRecord::from_telemetry("deepseek-v4-pro".to_string(), 4096, &t);
        assert_eq!(r.finish, Some(FinishReason::Length));
        assert_eq!(r.completion_tokens, Some(4096));
        assert_eq!(r.prompt_tokens, Some(63_926));
        assert_eq!(
            r.reasoning,
            ReasoningState::Measured {
                chars: 15_409,
                text: None
            }
        );
    }

    // ---------------------------------------------------------------------
    // Task 1 (4.2.0) — `CompletionRecord.control` and the forward-compat cliff
    // seen from the RECORD, not just from the enum.
    // ---------------------------------------------------------------------

    /// The cliff at the record level: a report from a newer crate carrying a control this
    /// version does not know fails to parse as a whole record — the decided behaviour, so a
    /// consumer on an older version learns it from a test and not from production.
    #[test]
    fn a_record_with_an_unknown_control_fails_to_parse_as_a_whole() {
        let newer = r#"{"model":"m","cap":16384,"finish":null,"completion_tokens":null,
                        "prompt_tokens":null,"reasoning":"NotMeasured","control":"budgeted"}"#;
        assert!(serde_json::from_str::<CompletionRecord>(newer).is_err());
    }

    #[test]
    fn a_completion_record_carries_the_control_that_was_asked_for() {
        let r =
            CompletionRecord::new("m".to_string(), 16_384).with_control(ReasoningControl::Disabled);
        assert_eq!(r.control, ReasoningControl::Disabled);
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["control"], "disabled");
    }

    /// A report written by `4.1.0` has no `control` key; reading it must not fail, and the
    /// only honest value for "nobody recorded it" is the crate's own default control.
    #[test]
    fn a_record_without_control_reads_back_as_default() {
        let old = r#"{"model":"m","cap":16384,"finish":null,"completion_tokens":null,
                      "prompt_tokens":null,"reasoning":"NotMeasured"}"#;
        let r: CompletionRecord = serde_json::from_str(old).expect("old records still parse");
        assert_eq!(r.control, ReasoningControl::Default);
    }

    #[test]
    fn the_unsupported_declaration_survives_the_conversion() {
        // C-8's declaration is only worth anything if it reaches the report. A
        // conversion that flattened it to `NotMeasured` would turn "this backend
        // cannot do it" back into "nobody looked" — the exact ambiguity the typed
        // state exists to remove.
        let t = CompletionTelemetry::unmeasured().with_reasoning(ReasoningState::Unsupported {
            backend: "openai-compatible".to_string(),
            chars: Some(0),
            text: None,
        });
        let r = CompletionRecord::from_telemetry("m".to_string(), 4096, &t);
        assert_eq!(
            r.reasoning,
            ReasoningState::Unsupported {
                backend: "openai-compatible".to_string(),
                chars: Some(0),
                text: None,
            }
        );
    }

    #[test]
    fn a_report_with_no_completions_at_all_carries_no_key() {
        // `skip_serializing_if` is for the REAL case — zero completions — not for
        // "no cuts": with every completion recorded the map is never empty in a
        // normal run, so the old claim that a clean report gains no bytes is false
        // and is not repeated here.
        let report = report_with_no_telemetry();
        let json = serde_json::to_string(&report).expect("serializes");
        assert!(!json.contains("completions"));
    }

    #[test]
    fn the_completions_field_round_trips_with_its_records() {
        let mut report = report_with_no_telemetry();
        report.completions.insert(
            AgentName::Caspar,
            vec![
                CompletionRecord::new("glm-5.2".to_string(), 16_384)
                    .with_finish(FinishReason::Length)
                    .with_completion_tokens(16_384),
                CompletionRecord::new("kimi-k2.6".to_string(), 16_384)
                    .with_finish(FinishReason::Stop),
            ],
        );
        let json = serde_json::to_string(&report).expect("serializes");
        let back: MagiReport = serde_json::from_str(&json).expect("round-trips");
        let recs = &back.completions[&AgentName::Caspar];
        // Records, not counters: with rotation, WHICH model was cut is the question
        // that decides what leaves the pool, and a count erases exactly that.
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].model, "glm-5.2");
        assert_eq!(recs[0].finish, Some(FinishReason::Length));
        assert_eq!(recs[1].model, "kimi-k2.6");
        assert_eq!(recs[1].finish, Some(FinishReason::Stop));
    }

    #[test]
    fn an_older_report_without_the_field_still_deserializes() {
        // `#[serde(default)]`: a document produced before this version has no
        // `completions` key, and refusing to read it would break every stored
        // report the moment this field shipped.
        let report = report_with_no_telemetry();
        let mut doc: serde_json::Value =
            serde_json::to_value(&report).expect("serializes to a value");
        doc.as_object_mut()
            .expect("an object")
            .remove("completions");
        let back: MagiReport = serde_json::from_value(doc).expect("parses without the field");
        assert!(back.completions.is_empty());
    }

    /// The label of the new cause is user-visible output in `## Extraction Failures`.
    ///
    /// An exhaustive `match` guarantees that an arm EXISTS for the variant, never that
    /// its text is the right one: an arm returning `""` or `"schema mismatch"` compiles
    /// just the same. This test guards the CONTENT, which is the only thing separating
    /// the new cause from its two neighbours, "invalid JSON" and "schema mismatch", in
    /// what an operator reads.
    #[test]
    fn the_new_cause_has_its_own_label() {
        assert_eq!(
            cause_label(ExtractionFailureCause::MalformedObject),
            "malformed object"
        );
    }

    /// The markdown report does not show `quote` in 5.0.0 — a run with quotes renders
    /// the same text as one without them. Printing the field in `format_findings` turns
    /// this test red.
    #[test]
    fn the_markdown_report_is_the_same_with_and_without_quotes() {
        let m = make_agent(
            AgentName::Melchior,
            Verdict::Approve,
            0.9,
            "Good",
            "Solid",
            "Merge",
        );
        let agents = vec![m.clone()];
        let mut consensus = make_consensus("GO (1-0)", Verdict::Approve, 0.9, 1.0, &[&m]);
        let finding = DedupFinding {
            severity: Severity::Warning,
            title: "Test finding".to_string(),
            detail: "Detail here".to_string(),
            sources: vec![AgentName::Melchior],
            file: Some("src/x.rs".to_string()),
            line: Some(42),
            category: Category::Other,
            id: Some("0123456789abcdef".to_string()),
            quote: None,
        };
        consensus.findings = vec![finding.clone()];
        let without = ReportFormatter::new().format_report(&agents, &consensus);
        consensus.findings = vec![DedupFinding {
            quote: Some("    let unique_quote_marker = 1;".to_string()),
            ..finding
        }];
        let with = ReportFormatter::new().format_report(&agents, &consensus);
        assert_eq!(with, without);
        assert!(!with.contains("unique_quote_marker"));
    }
}
