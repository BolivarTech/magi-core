// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Per-agent lineage rotation: a dead model **rotates** to another lineage
//! instead of degrading the run.
//!
//! When a mage's model fails — transport, schema, or timeout — the orchestrator
//! rotates it to the next eligible fallback [`Lineage`] rather than dropping to a
//! degraded consensus. A [`Lineage`] is a **declared** model-family label, never
//! inferred from a model name or response.
//!
//! # `RotationPolicy` — pure and total
//!
//! `RotationPolicy::next_model` is the eligibility decision: given a mage's
//! per-attempt state it returns the first eligible fallback in declared order, or
//! `None`. It performs **no I/O, never `await`s, never panics, and never returns
//! `Err`** — the probe-derived window/digest data it reads was gathered once in the
//! preflight (`run_preflight`) and cached in a `ModelCapability` map.
//!
//! # `LineageRegistry` — concurrency invariants
//!
//! Run-wide rotation state lives behind **exactly one** `tokio::sync::Mutex`, and
//! it is **never held across an `await`**. Therefore deadlock is impossible by
//! construction and there is no second lock to order against.
//! `LineageRegistry::claim_next` does the whole read-decide-commit under that
//! single lock; its postcondition is strict: `Some` → the mage's active entry was
//! **replaced**; `None` → the registry is left **intact**. Its digest re-propose
//! loop terminates because each rejection grows `digest_collisions` (which
//! `next_model` excludes) over a finite pool. Slot cleanup runs on **every** mage
//! exit — success, error, panic, and cancellation — via the succeeded-flag guard
//! (`AgentSlotGuard`): a valid verdict keeps the lineage; anything else releases
//! it.
//!
//! # Scope asymmetry — why the failure class matters
//!
//! A **transport** failure condemns the lineage **run-wide** (every mage then
//! avoids it); a **schema** failure is **mage-local** (only that mage stops
//! retrying it). A panic **never** rotates. Worked example: pool `[A, B, C]`,
//! Caspar rotates `A → B`, then Melchior fails. `B` is in play, so Melchior takes
//! **C** if `A` was condemned run-wide (transport), but takes **A** if `A` only
//! schema-failed for Caspar (mage-local, freed once Caspar moved on). The naive
//! "A already failed, avoid it" intuition is wrong for the schema path.
//!
//! # Digest verify — fail-OPEN
//!
//! To catch *ensemble collapse* (two lineages that are secretly the same weights),
//! `claim_next` compares model digests. The rule is
//! **fail-open**: a candidate is rejected ONLY on a *proven* collision — its
//! **resolvable** digest equals a **resolvable** active mage's digest. An
//! unresolvable (`None`) digest — because a probe is down or a provider has no
//! probe — is **trusted by the declared lineage** and never collides (user
//! decision 2026-07-26). The operator's lineage labels are therefore load-bearing:
//! two identical models mislabeled as distinct are caught **only if** their digests
//! resolve, so a provider without a [`ProviderProbe`] gets no ensemble-collapse
//! protection. The architecture↔lineage check (`family_verdict`) is out of scope
//! here.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Mutex;

use crate::error::ProviderError;
use crate::provider::{EndpointId, LlmProvider};
use crate::schema::AgentName;

/// A declared model-family lineage label (e.g. `"alibaba"`, `"deepseek"`).
///
/// A `Lineage` is a **declared** identity — never inferred from a model name or
/// response. It is the primary diversity key for rotation: two live mages never
/// share a lineage. Backed by `Cow<'static, str>` so a `&'static str` literal is
/// zero-alloc (`Borrowed`) while a runtime `String` is `Owned`.
///
/// # Normalization
///
/// All constructors **trim** leading/trailing whitespace. Construction is
/// infallible: an empty result (`""`, or all-whitespace) is a valid `Lineage`
/// *value*; it is rejected as invalid input later, at `MagiBuilder::build()`.
///
/// ```
/// use magi_core::rotation::Lineage;
/// assert_eq!(Lineage::new(" alibaba ").as_str(), "alibaba");
/// assert_eq!(Lineage::new("deepseek"), Lineage::from("deepseek"));
/// ```
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Serialize, serde::Deserialize,
)]
pub struct Lineage(Cow<'static, str>);

impl Lineage {
    /// Creates a `Lineage`, trimming surrounding whitespace.
    ///
    /// Accepts anything convertible into `Cow<'static, str>` — a `&'static str`
    /// stays `Borrowed` (zero-alloc), a `String` is `Owned`.
    pub fn new(s: impl Into<Cow<'static, str>>) -> Self {
        Self(trim_cow(s.into()))
    }

    /// Returns the lineage label as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Trims a `Cow<'static, str>` while preserving its variant: a `Borrowed`
/// `&'static str` stays borrowed (a trimmed `&'static str` is still `'static`),
/// and an already-trimmed `Owned` string is not re-allocated.
fn trim_cow(c: Cow<'static, str>) -> Cow<'static, str> {
    match c {
        Cow::Borrowed(s) => Cow::Borrowed(s.trim()),
        Cow::Owned(s) => {
            let trimmed = s.trim();
            if trimmed.len() == s.len() {
                Cow::Owned(s)
            } else {
                Cow::Owned(trimmed.to_owned())
            }
        }
    }
}

impl From<&'static str> for Lineage {
    fn from(s: &'static str) -> Self {
        Self(Cow::Borrowed(s.trim()))
    }
}

impl From<String> for Lineage {
    fn from(s: String) -> Self {
        Self(trim_cow(Cow::Owned(s)))
    }
}

impl fmt::Display for Lineage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A resolved fallback candidate the [`RotationPolicy`] may select.
///
/// `provider_ix` indexes into the owning `FallbackPool`'s provider list; `model`
/// is the candidate's model-id (from `provider.model()`). No `is_cloud`: the
/// digest verify is fail-open on an unresolvable digest, so provider kind is
/// irrelevant to eligibility.
#[derive(Clone)]
pub(crate) struct Candidate {
    pub(crate) provider_ix: usize,
    pub(crate) lineage: Lineage,
    pub(crate) model: String,
    /// The endpoint the candidate's provider reports, read by filter condition 7.
    pub(crate) endpoint: Option<EndpointId>,
    /// The output ceiling the candidate's provider declares, read by filter condition 6.
    pub(crate) output_ceiling: Option<u32>,
}

/// The run-wide exclusions the candidate filter reads: lineages condemned by a transport
/// failure (condition 3), endpoints that refused the account (condition 7) and models that
/// rejected the request size (condition 8).
///
/// Grouped so the filter keeps one parameter per kind of state (per-seat, run-wide, live). The
/// three sets live in the [`LineageRegistry`] and only grow during a run.
pub(crate) struct RunWideExclusions<'a> {
    pub(crate) lineages: &'a BTreeSet<Lineage>,
    pub(crate) endpoints: &'a BTreeSet<EndpointId>,
    /// Models that rejected the request size, each on its endpoint (condition 8).
    pub(crate) models: &'a BTreeSet<ModelKey>,
}

impl<'a> RunWideExclusions<'a> {
    /// Bundles the three run-wide exclusion sets.
    pub(crate) fn new(
        lineages: &'a BTreeSet<Lineage>,
        endpoints: &'a BTreeSet<EndpointId>,
        models: &'a BTreeSet<ModelKey>,
    ) -> Self {
        Self {
            lineages,
            endpoints,
            models,
        }
    }
}

/// A model served on one endpoint: the key of the run-wide set of models that rejected the
/// request size.
///
/// The endpoint is part of the key because the same tag served elsewhere (a cloud endpoint and
/// a local server, say) can have another context window: a rejection on one endpoint leaves the
/// other eligible. A provider that reports no endpoint gives `None`, and then every provider
/// without an endpoint that serves the same tag shares the key: deliberately, since without an
/// endpoint the crate has nothing better than the tag to tell two servers apart, and the same
/// tag usually means the same window. The endpoint carries its
/// credential fingerprint, so the same tag on the same host under another key is another
/// entry.
///
/// Built from [`LlmProvider::endpoint`] and [`LlmProvider::model`], so a wrapper around a
/// provider has to forward both, or its rejections are keyed wrongly.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct ModelKey {
    pub(crate) endpoint: Option<EndpointId>,
    pub(crate) model: String,
}

impl ModelKey {
    /// The key of `model` on `endpoint`. Every key is built here or through
    /// [`ModelKey::of`], so a mark and a lookup can never be built two different ways.
    pub(crate) fn new(endpoint: Option<&EndpointId>, model: &str) -> ModelKey {
        ModelKey {
            endpoint: endpoint.cloned(),
            model: model.to_string(),
        }
    }

    /// The key of the model `provider` runs, on the endpoint it reports.
    pub(crate) fn of(provider: &dyn LlmProvider) -> ModelKey {
        ModelKey::new(provider.endpoint().as_ref(), provider.model())
    }
}

/// Pure, total rotation policy: given a mage's per-attempt state it returns the
/// first eligible fallback [`Candidate`] in declared order, or `None`.
///
/// It performs no I/O, never `await`s, never panics, and never returns `Err`.
/// Every condition, including the window and digest ones (5 and 6), reads either the
/// arguments of [`RotationPolicy::next_model`] or the capabilities and window settings fixed
/// when the policy is built.
pub(crate) struct RotationPolicy {
    fallback: Vec<Candidate>,
    max_rotations: u32,
    /// Probe-derived capabilities, keyed by model-id. Read zero-I/O by the window
    /// pre-filter (cond 6) and the digest lookup — the probe ran in the preflight.
    capabilities: BTreeMap<String, ModelCapability>,
    strict_context_guard: bool,
    min_window_tokens: usize,
    /// The run's `max_tokens` when condition 6 counts the output, `None` when it does not.
    output_cap: Option<u32>,
}

impl RotationPolicy {
    /// Builds a policy over an ordered fallback list, a per-mage rotation cap
    /// (`max_rotations = 0` disables rotation entirely), and the preflight-derived
    /// `capabilities` map plus the window pre-filter config (`strict_context_guard`,
    /// `min_window_tokens`, `output_cap`). The policy performs no I/O — it only reads this
    /// cached capability data.
    ///
    /// `output_cap` is the run's `max_tokens` when condition 6 counts the output and `None`
    /// when it does not. The orchestrator passes `Some` only with the strict context guard on.
    pub fn new(
        fallback: Vec<Candidate>,
        max_rotations: u32,
        capabilities: BTreeMap<String, ModelCapability>,
        strict_context_guard: bool,
        min_window_tokens: usize,
        output_cap: Option<u32>,
    ) -> Self {
        Self {
            fallback,
            max_rotations,
            capabilities,
            strict_context_guard,
            min_window_tokens,
            output_cap,
        }
    }

    /// Test-only shim: a probe-free policy (empty capabilities, non-strict, zero
    /// min-window) that preserves the pure 4-condition behavior. Keeps the many
    /// probe-agnostic tests on ONE call so future arg growth touches only this shim.
    #[cfg(test)]
    pub(crate) fn for_tests_no_probe(fallback: Vec<Candidate>, max_rotations: u32) -> Self {
        Self::new(fallback, max_rotations, BTreeMap::new(), false, 0, None)
    }

    /// Returns the first eligible candidate in declared order, or `None`.
    ///
    /// Total: no I/O, no `await`, no panic, no `Err`. `digest_collisions`
    /// (condition #5) is honored from the start so a later re-propose loop
    /// cannot spin. Deterministic in its arguments.
    ///
    /// # Condition 7: the endpoint refused the account
    ///
    /// A candidate whose provider reports an endpoint in `run_wide.endpoints` is skipped: that
    /// endpoint answered `401` or `402` to the same credential earlier in the run, so asking
    /// again would cost a request and get the same answer. The check compares the whole
    /// identity, origin and credential, so another key on the same host stays eligible. A
    /// candidate that reports no endpoint is never excluded by it. Condition 7 does not touch
    /// the lineage: a refused seat may rotate to its own lineage on another endpoint.
    ///
    /// # Complexity
    ///
    /// O(pool · log E) per call, with E the number of condemned endpoints: each candidate
    /// costs one ordered-set lookup per condition. Pools are a handful of entries, and the
    /// call happens once per rotation.
    pub fn next_model(
        &self,
        failed_lineages: &BTreeSet<Lineage>,
        run_wide: &RunWideExclusions<'_>,
        lineages_in_play: &BTreeSet<Lineage>,
        used: &BTreeSet<String>,
        digest_collisions: &BTreeMap<String, &'static str>,
        rotations_done: u32,
    ) -> Option<&Candidate> {
        // Gate first: `max_rotations` reached (or 0 = disabled) → no candidate.
        if rotations_done >= self.max_rotations {
            return None;
        }
        // First eligible candidate in declared order. Conditions 1-4 are the pure
        // core; #5 (`digest_collisions`) is empty without a probe but honored so the
        // digest re-propose loop cannot spin; #6 (window) reads the cached probe
        // capabilities (a model without a capability entry — no probe — passes,
        // preserving no-probe behavior).
        self.fallback.iter().find(|c| {
            !lineages_in_play.contains(&c.lineage)          // 1: another live mage has this lineage
                && !failed_lineages.contains(&c.lineage)    // 2: this mage schema-failed it
                && !run_wide.lineages.contains(&c.lineage) // 3: condemned run-wide (transport)
                && !used.contains(&c.model)                 // 4: this mage already ran this model
                && !digest_collisions.contains_key(&c.model) // 5: proven digest collision with an active mage
                && self.window_admits(c) // 6: context window large enough (or unknown)
                // 7: endpoint refused the account
                && !c.endpoint.as_ref().is_some_and(|e| run_wide.endpoints.contains(e))
                // 8: this model on this endpoint rejected the request size
                && !run_wide.models.contains(&ModelKey::new(c.endpoint.as_ref(), &c.model))
        })
    }

    /// Condition #6: the candidate's measured context window is large enough,
    /// or (unmeasured) is admitted unless `strict_context_guard`. A model with no
    /// capability entry (non-probing provider) has `window: None` → admitted
    /// (non-strict), preserving no-probe behavior.
    ///
    /// "Large enough" is [`window_need`]: the coarse input estimate, plus the candidate's
    /// effective output cap when `output_cap` is `Some` (the strict guard is on). With
    /// `output_cap = None` this is exactly the 4.2.0 condition. A window equal to the need is
    /// admitted.
    ///
    /// # What the condition does not see
    ///
    /// - **The input side is a coarse estimate.** `min_window_tokens` is `chars/4` of the user
    ///   prompt, whose measured error against real tokenizers is −16 % to −22 %. A window that
    ///   passes by a few hundred tokens may still be too small.
    /// - **What happens past the window depends on the backend.** Some backends reject an
    ///   oversized request, others truncate it. The comparison is the one that matters for the
    ///   rejecting kind; for a truncating backend it is only advice.
    /// - **Reserve candidates only.** The filter runs when a seat rotates. A seat's configured
    ///   primary is never filtered by its window, so a primary whose window is too small still
    ///   runs.
    /// - **Ollama can apply a smaller context than it reports.** The measured window is the
    ///   model's `context_length` from `/api/show`. This crate does not send `num_ctx`, so the
    ///   server applies its own effective context, which can be smaller, and it truncates the
    ///   input without an error. This condition cannot see that case.
    fn window_admits(&self, c: &Candidate) -> bool {
        let window = self.capabilities.get(&c.model).and_then(|cap| cap.window);
        let need = window_need(self.min_window_tokens, self.output_cap, c.output_ceiling);
        window_ok(window, need, self.strict_context_guard)
    }

    /// The digest cached for `model` by the preflight, or `None` when unresolved
    /// (probe down, or a non-probing provider). Read by the digest verify.
    pub(crate) fn digest_of(&self, model: &str) -> Option<String> {
        self.capabilities.get(model).and_then(|c| c.digest.clone())
    }
}

/// Why a fallback candidate was **not eligible** for a seat.
///
/// **Eight conditions, NINE variants**: one per condition of the rotation policy's
/// candidate filter except the seventh and the eighth, plus the gate the filter applies
/// *before* them ([`RotationBudgetExhausted`](Self::RotationBudgetExhausted)), plus the split
/// of the window condition — it turns a candidate down for **three** different reasons:
/// a measured window below the input estimate, a measured window that covers the input
/// but not the input plus the output cap (strict guard only), and an unmeasured window
/// under a strict guard. A consumer diagnosing an inert pool needs to know which.
/// Merging them would report "window" for a candidate nobody ever measured, or blame the
/// input for what the output cap took.
///
/// The seventh condition, an endpoint that refused the account during the run, has no
/// variant. Nothing could produce it: the function that computes the snapshot does not read
/// the refused endpoints, and the snapshot is taken before dispatch, when no endpoint has
/// refused anything yet. A variant that no code constructs is not shipped. To see a refusal,
/// read `rotations`, where it shows up as [`RotationKind::AccountRefused`].
///
/// The eighth condition, a model that rejected the request size on its endpoint during the
/// run, has no variant for the same reason: the snapshot does not read the excluded models,
/// and none is excluded before dispatch. To see a rejection, read `rotations`, where it shows
/// up as [`RotationKind::ContextLengthExceeded`].
///
/// # Why the variants this crate never emits are here anyway
///
/// Three of the nine are unreachable from `analyze()` (see below), and the
/// standing rule is that a public variant ships only when something that exists
/// uses it — a test does not count. They ship regardless, and the reason is that
/// the subject of this enum is the **filter**, not the snapshot: every condition
/// the filter applies has a cause, or the snapshot reports six of nine without
/// saying which three it dropped — which is the failure this snapshot's report-every-
/// cause rule exists to prevent, one level up.
///
/// Recorded as a decision rather than left to be re-litigated: the asymmetry runs
/// the other way here, since a variant added later is free on a `#[non_exhaustive]`
/// enum while one removed later breaks every consumer that matched it.
///
/// # THREE of these never appear in the pre-dispatch snapshot
///
/// [`LineageFailedForThisMage`](Self::LineageFailedForThisMage),
/// [`LineageCondemnedRunWide`](Self::LineageCondemnedRunWide) and
/// [`DigestCollision`](Self::DigestCollision) are filled **during** a run, and the
/// snapshot is taken **before** dispatch, so their inputs are empty there and this
/// crate never emits them. They exist because the function that computes the
/// snapshot is **pure** and reads that per-seat state through a parameter, so a
/// caller that supplies real per-seat state does produce them. To see what happened
/// *during* a run, read `rotations` instead.
///
/// Saying so is the point. Left unsaid, a consumer would look for three variants
/// in a report that can never carry them, with no way to tell "nothing failed"
/// from "this field does not report it".
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
// `snake_case` like `RotationKind`, its closest sibling: both are rotation causes and
// both land in the same report, so a consumer reading `"kind": "empty_completion"`
// beside `"causes": ["LineageHeldByAnotherMage"]` would be reading one convention in
// two spellings. Fixed here because the casing freezes at tag time.
#[serde(rename_all = "snake_case")]
pub enum IneligibilityCause {
    /// The rotation budget is spent, so no candidate is claimable at all.
    ///
    /// The gate the filter applies **before** its eight conditions. With a pool
    /// declared and `max_rotations` at zero, every candidate would otherwise be
    /// reported eligible for a run in which none can ever be claimed — an inert
    /// pool described as a healthy one, which is the failure this telemetry exists
    /// to make visible.
    #[non_exhaustive]
    RotationBudgetExhausted {
        /// How many rotations the seat has already made.
        rotations_done: u32,
        /// The cap it is measured against. `0` means rotation is disabled.
        max_rotations: u32,
    },
    /// Condition #1: another live mage is already running this lineage.
    LineageHeldByAnotherMage,
    /// Condition #2: this mage already failed this lineage.
    ///
    /// **Never in the pre-dispatch snapshot** — the set is empty until a seat has
    /// failed something. Named for *this mage* rather than plain "already failed"
    /// because [`LineageCondemnedRunWide`](Self::LineageCondemnedRunWide) is also a
    /// prior failure, and the two differ only in how far the condemnation reaches.
    LineageFailedForThisMage,
    /// Condition #3: the lineage was condemned run-wide by a transport failure.
    ///
    /// **Never in the pre-dispatch snapshot**, for the same reason as #2.
    LineageCondemnedRunWide,
    /// Condition #4: this mage already ran this model.
    ModelAlreadyUsedByThisMage,
    /// Condition #5: the candidate's digest **provably** collided with an active
    /// mage's.
    ///
    /// **Never in the pre-dispatch snapshot**: the map is populated inside
    /// `claim_next`, which runs during dispatch.
    DigestCollision,
    /// Condition #6a: the candidate's **measured** window is below the payload's
    /// coarse lower bound.
    ///
    /// `estimated_need` is `chars/4` (`CHARS_PER_TOKEN_EST`), a **pre-filter and
    /// not a token count** — the same crude estimate whose −16/−22 % error made a
    /// consumer refuse to predict it downstream. The name carries "coarse" for
    /// that reason: `WindowTooSmall` would assert a measurement nobody performed.
    #[non_exhaustive]
    WindowBelowCoarseEstimate {
        /// The window the probe measured for this candidate, in tokens.
        measured_window: usize,
        /// The coarse lower bound the payload implies, in `chars/4` units.
        estimated_need: usize,
    },
    /// Condition #6b: the candidate has **no measured window** and the strict
    /// context guard rejects what it cannot measure.
    ///
    /// Distinct from [`WindowBelowCoarseEstimate`](Self::WindowBelowCoarseEstimate)
    /// on purpose: nothing here was compared, so there is no size to report.
    WindowUnmeasuredUnderStrictGuard,
    /// Condition #6c: the candidate's **measured** window covers the estimated input but
    /// not the input plus the candidate's effective output cap.
    ///
    /// Only with the strict context guard on: the guard asks that nothing be admitted that
    /// cannot be shown to fit, and the answer has to fit too. With the guard off this cause
    /// never appears. A window that does not cover even the input is reported as
    /// [`WindowBelowCoarseEstimate`](Self::WindowBelowCoarseEstimate), never as this one, so
    /// one candidate never carries both.
    ///
    /// Four limits, said here so a reader does not take the comparison for more than it is:
    /// the input side is `chars/4`, a coarse estimate with a measured error of −16 % to −22 %;
    /// what happens past the window depends on the backend (some reject, some truncate); the
    /// condition filters reserve candidates only, never a seat's configured primary; and with
    /// Ollama the measured window (`context_length`) can be larger than the context the
    /// server applies, since this crate does not send `num_ctx`, so a request this condition
    /// admits can still be truncated without an error.
    #[non_exhaustive]
    WindowBelowInputPlusCap {
        /// The window the probe measured for this candidate, in tokens.
        measured_window: usize,
        /// The coarse input estimate, in `chars/4` units: the same value
        /// [`WindowBelowCoarseEstimate`](Self::WindowBelowCoarseEstimate) reports as
        /// `estimated_need`.
        estimated_input: usize,
        /// The candidate's **effective** output cap, `min(max_tokens, ceiling)` with the
        /// ceiling its provider declares through `LlmProvider::output_ceiling`. It equals the
        /// run's `max_tokens` only when the candidate declares no smaller ceiling.
        effective_cap: u32,
    },
}

/// What one seat has already spent and ruled out, for a snapshot taken mid-run.
///
/// Every field is at its **fresh** value before dispatch — which for `used_models`
/// means `None`, i.e. "the configured model and nothing else", not an empty set. The
/// orchestrator passes no `SeatProgress` at all, so every seat reads as fresh. It
/// exists so the function models the whole candidate
/// filter rather than the five conditions that happen to be reachable pre-dispatch:
/// a caller holding real per-seat state — the classifier-and-snapshot test does — gets the
/// other three, and a variant nothing can construct is a promise the code does not
/// keep.
#[derive(Debug, Default, Clone)]
pub(crate) struct SeatProgress {
    /// Lineages this seat gave up on (condition #2).
    pub failed_lineages: BTreeSet<Lineage>,
    /// Models this seat already ran (condition #4).
    ///
    /// `None` means **not stated**, and the seat's configured model is taken as the
    /// one in use — which is what the real `used` set holds before dispatch. An
    /// `Option` rather than an empty set because the two are different claims: a
    /// caller that states an empty set is saying the seat has run nothing, and
    /// collapsing that into "not stated" would silently restore an exclusion it
    /// asked to drop.
    pub used_models: Option<BTreeSet<String>>,
    /// Models this seat turned down over a proven digest collision (condition #5).
    ///
    /// The keys of [`AgentRotationState::digest_collisions`]; only membership is
    /// read, so the reason string does not travel.
    pub digest_collisions: BTreeSet<String>,
    /// How many rotations this seat has already made.
    pub rotations_done: u32,
}

/// Everything [`pool_eligibility_snapshot`] reads.
///
/// A named struct rather than eight positional parameters: the call site reads as
/// the conditions it models, and nothing has to be silenced to build it.
pub(crate) struct EligibilityInputs<'a> {
    /// Each seat's lineage and model. The OUTER loop runs over this.
    pub seats: &'a BTreeMap<AgentName, ActiveEntry>,
    /// Per-seat state; a seat absent from the map is treated as fresh.
    pub progress: &'a BTreeMap<AgentName, SeatProgress>,
    /// Lineages condemned run-wide (condition #3).
    pub run_failed_lineages: &'a BTreeSet<Lineage>,
    /// What the preflight measured, keyed by model.
    pub capabilities: &'a BTreeMap<String, ModelCapability>,
    /// The shared pool every seat draws from.
    pub candidates: &'a [FallbackCandidate],
    /// The per-seat rotation cap. `0` disables rotation entirely.
    pub max_rotations: u32,
    /// The payload's coarse lower bound, in `chars/4` units.
    pub min_window_tokens: usize,
    /// Whether a candidate whose window could not be measured is refused.
    pub strict_context_guard: bool,
    /// The run's `max_tokens` when condition 6 counts the output, `None` when it does not.
    pub output_cap: Option<u32>,
}

/// One candidate's eligibility for one seat, computed **before** dispatch.
///
/// No builder, unlike `Completion` and `CompletionTelemetry`: those are constructed
/// by an **external** implementor, whom `#[non_exhaustive]` forbids from using a
/// literal. This one is built only by the crate, so the literal works and a builder
/// would be ceremony with no consumer.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CandidateEligibility {
    /// The **same string** `rotations` uses — `provider.model()`, which is also the
    /// key of the capability map and of `digest_of`. It is what lets a consumer
    /// cross the two report fields.
    pub model: String,
    /// EVERY failing condition, not the first. **Empty means eligible.**
    ///
    /// A recalculation rather than a capture of the filter, which short-circuits:
    /// reporting "ruled out by the first condition that failed" would name an
    /// arbitrary one of several true reasons.
    pub causes: Vec<IneligibilityCause>,
}

/// Which pool candidates each seat could and could not have rotated into, as of
/// **before dispatch**.
///
/// # Complexity
///
/// `O(A² · C)` — every seat against every candidate, and the lineage-in-play check
/// scans the seats again inside that loop. Left quadratic in `A` on purpose: `A` is
/// the trio, and a lookup table to make it `O(A · C)` would trade a measurable
/// nothing for a structure to keep in step. It does **not** short-circuit either:
/// evaluating every condition is what buys reporting every cause.
///
/// # It returns no `Result`, and an inconsistent input is a CAUSE, not an error
///
/// A candidate with no entry in the capability map is not a failure of this
/// function: it is an **unmeasured** candidate, which is one of the very causes
/// this snapshot exists to name. Returning `Err` would hand the caller half a run
/// to reason about, and the caller is `analyze()`, which must not abort over
/// telemetry.
///
/// # A seat with nothing to reject gets an EMPTY list, never a missing one
///
/// The outer loop is over `seats`, not over the candidates: iterating candidates
/// would silently omit a seat whose pool is empty, and that omission reads as
/// "the snapshot was not computed". Absent means exactly one thing.
pub(crate) fn pool_eligibility_snapshot(
    inputs: &EligibilityInputs<'_>,
) -> BTreeMap<AgentName, Vec<CandidateEligibility>> {
    let mut out = BTreeMap::new();
    let fresh = SeatProgress::default();
    for (seat, entry) in inputs.seats {
        let progress = inputs.progress.get(seat).unwrap_or(&fresh);
        let rows = inputs
            .candidates
            .iter()
            .map(|c| {
                let model = c.provider.model().to_string();
                let mut causes = Vec::new();
                // Condition #0 — the gate `next_model` applies BEFORE any of the eight,
                // and the reason it is modelled: with a pool declared and this cap at
                // zero, every candidate is filterable but unclaimable, and a snapshot
                // reporting them all eligible would describe an inert pool as a healthy
                // one. That is the failure this axis exists to make visible.
                if progress.rotations_done >= inputs.max_rotations {
                    causes.push(IneligibilityCause::RotationBudgetExhausted {
                        rotations_done: progress.rotations_done,
                        max_rotations: inputs.max_rotations,
                    });
                }
                if inputs
                    .seats
                    .iter()
                    .any(|(other, e)| other != seat && e.lineage == c.lineage)
                {
                    causes.push(IneligibilityCause::LineageHeldByAnotherMage);
                }
                if progress.failed_lineages.contains(&c.lineage) {
                    causes.push(IneligibilityCause::LineageFailedForThisMage);
                }
                if inputs.run_failed_lineages.contains(&c.lineage) {
                    causes.push(IneligibilityCause::LineageCondemnedRunWide);
                }
                let already_used = match &progress.used_models {
                    Some(used) => used.contains(&model),
                    None => entry.model == model,
                };
                if already_used {
                    causes.push(IneligibilityCause::ModelAlreadyUsedByThisMage);
                }
                if progress.digest_collisions.contains(&model) {
                    causes.push(IneligibilityCause::DigestCollision);
                }
                let ceiling = c.provider.output_ceiling();
                let cap = effective_output_cap(inputs.output_cap, ceiling);
                let need = window_need(inputs.min_window_tokens, inputs.output_cap, ceiling);
                match (inputs.capabilities.get(&model).and_then(|m| m.window), cap) {
                    (Some(w), _) if w < inputs.min_window_tokens => {
                        causes.push(IneligibilityCause::WindowBelowCoarseEstimate {
                            measured_window: w,
                            estimated_need: inputs.min_window_tokens,
                        });
                    }
                    (Some(w), Some(effective_cap)) if w < need => {
                        causes.push(IneligibilityCause::WindowBelowInputPlusCap {
                            measured_window: w,
                            estimated_input: inputs.min_window_tokens,
                            effective_cap,
                        });
                    }
                    (None, _) if inputs.strict_context_guard => {
                        causes.push(IneligibilityCause::WindowUnmeasuredUnderStrictGuard);
                    }
                    _ => {}
                }
                CandidateEligibility { model, causes }
            })
            .collect();
        out.insert(*seat, rows);
    }
    out
}

/// The only reason a model lands in `digest_collisions`, so the call site does not
/// restate it.
///
/// Nothing reads the value — only membership — so a `BTreeSet` would do. The map
/// stays because `next_model` is `pub` and takes it by that type; narrowing it is a
/// public signature change with no consumer asking for it, which is out of scope
/// here rather than an oversight.
pub(crate) const DIGEST_COLLISION_REASON: &str = "digest_collision";

/// Number of DISTINCT connection-failing lineages that trips the run-wide
/// endpoint-down fast-fail.
pub(crate) const ENDPOINT_DOWN_LINEAGE_THRESHOLD: usize = 2;

/// What each ACTIVE mage is running — carries `model` (not just `lineage`) so the
/// digest verify can look up its digest.
#[derive(Clone)]
pub(crate) struct ActiveEntry {
    pub(crate) lineage: Lineage,
    pub(crate) model: String,
}

/// Mutable run-wide rotation state, guarded by the registry's single lock.
struct RegistryInner {
    active: BTreeMap<AgentName, ActiveEntry>,
    run_failed: BTreeSet<Lineage>,
    connection_failed: BTreeSet<Lineage>,
    endpoint_down_signalled: bool,
    crate_defect: Option<CrateDefectRecord>,
    condemned_endpoints: BTreeSet<EndpointId>,
    refused_by_seat: BTreeMap<AgentName, BTreeSet<EndpointId>>,
    excluded_models: BTreeSet<ModelKey>,
}

/// What the registry keeps about a defect of THIS crate, so the run can be aborted from the
/// join loop rather than from inside one agent's task.
///
/// It does **not** carry `responded`: the registry does not know which seats answered — the
/// ORCHESTRATOR does, because it is the one joining them. Filling that here would mean writing
/// an empty vector meaning "not yet" into a field that reads as "none", which is the class of
/// lie this crate refuses to tell.
#[derive(Clone, Debug)]
pub(crate) struct CrateDefectRecord {
    /// What was measured, with no causal claim attached.
    pub observation: String,
    /// The known cause, offered as a hypothesis. This crate's text, never the wire's.
    pub hypothesis: &'static str,
    /// The seat that hit it.
    pub agent: AgentName,
    /// The model in force when it happened.
    pub model: String,
}

/// Shared run-wide rotation state behind **a single** `tokio::sync::Mutex`.
///
/// # Concurrency invariants
///
/// There is exactly ONE lock, and it is **never held across an `await`** (every
/// method locks, does synchronous work, and drops the guard). Therefore deadlock
/// is impossible by construction and there is no second lock to order against.
/// `register_transport_failure` registers a condemned lineage and decides the
/// endpoint-down latch **atomically under the lock** — reading the count in a
/// separate call would be a TOCTOU race.
pub(crate) struct LineageRegistry {
    lock: Mutex<RegistryInner>,
}

impl LineageRegistry {
    /// Builds a registry seeded with the trio's active `(lineage, model)` entries.
    pub fn new(initial: BTreeMap<AgentName, ActiveEntry>) -> Self {
        Self {
            lock: Mutex::new(RegistryInner {
                active: initial,
                run_failed: BTreeSet::new(),
                connection_failed: BTreeSet::new(),
                endpoint_down_signalled: false,
                crate_defect: None,
                condemned_endpoints: BTreeSet::new(),
                refused_by_seat: BTreeMap::new(),
                excluded_models: BTreeSet::new(),
            }),
        }
    }

    /// Snapshot of the lineages held by every OTHER live mage (excludes `exclude`).
    ///
    /// Test-only: production computes `in_play` inline inside `claim_next` (it
    /// already holds the lock, so it cannot re-lock through this accessor).
    #[cfg(test)]
    pub(crate) async fn lineages_in_play(&self, exclude: AgentName) -> BTreeSet<Lineage> {
        let g = self.lock.lock().await;
        g.active
            .iter()
            .filter(|(a, _)| **a != exclude)
            .map(|(_, e)| e.lineage.clone())
            .collect()
    }

    /// Snapshot copy of the run-wide condemned lineages. Test-only (production reads
    /// `run_failed` directly under the `claim_next` lock).
    #[cfg(test)]
    pub(crate) async fn run_failed_lineages(&self) -> BTreeSet<Lineage> {
        self.lock.lock().await.run_failed.clone()
    }

    /// Connection-level condemned lineages — used to populate `EndpointDown`.
    pub async fn connection_failed_lineages(&self) -> Vec<Lineage> {
        self.lock
            .lock()
            .await
            .connection_failed
            .iter()
            .cloned()
            .collect()
    }

    /// Condemns `lineage` run-wide and, atomically, decides the endpoint-down
    /// fast-fail. Returns `true` for **exactly one** caller — the one whose
    /// connection failure crosses [`ENDPOINT_DOWN_LINEAGE_THRESHOLD`] distinct
    /// connection lineages (the latch fires once). A non-connection failure
    /// (`connection = false`, e.g. `Http 5xx`/timeout) condemns but never counts
    /// toward the latch and always returns `false`.
    pub async fn register_transport_failure(&self, lineage: Lineage, connection: bool) -> bool {
        let mut g = self.lock.lock().await;
        g.run_failed.insert(lineage.clone());
        if !connection {
            return false;
        }
        g.connection_failed.insert(lineage);
        if g.connection_failed.len() < ENDPOINT_DOWN_LINEAGE_THRESHOLD {
            return false;
        }
        if g.endpoint_down_signalled {
            return false;
        }
        g.endpoint_down_signalled = true;
        true
    }

    /// Condemns `endpoint` for the rest of the run after it refused the account (`401`/`402`).
    ///
    /// Touches neither `run_failed` nor `connection_failed`: a refusal condemns the endpoint
    /// with this credential, never a lineage, and it is no evidence that the endpoint is down,
    /// so it never feeds the endpoint-down latch. Idempotent.
    ///
    /// # The set only grows
    ///
    /// There is no way to take an endpoint out. Once condemned, filter condition 7 and the
    /// pre-attempt skip of the rotating dispatch see it until the run ends. The registry is
    /// built per `analyze()` call, so a condemnation never outlives the run.
    ///
    /// # The second site
    ///
    /// A run without a fallback pool has no registry and keeps the same fact in the `refused`
    /// set of the orchestrator's `PlainCollector`, which skips a later serial seat on a refused
    /// endpoint. Only one of the two lives in a run. A change of meaning here (normalisation, an
    /// exemption, the cause text) goes to that set in the same change.
    pub(crate) async fn register_account_refusal(&self, endpoint: EndpointId) {
        self.lock.lock().await.condemned_endpoints.insert(endpoint);
    }

    /// `true` iff `endpoint` already refused the account during this run.
    ///
    /// Compares the whole identity, origin and credential fingerprint. Read by the
    /// pre-attempt skip of the rotating dispatch before every attempt.
    pub(crate) async fn is_endpoint_refused(&self, endpoint: &EndpointId) -> bool {
        self.lock
            .lock()
            .await
            .condemned_endpoints
            .contains(endpoint)
    }

    /// Excludes the model `key` names for the rest of the run.
    ///
    /// Condemns neither the model's lineage nor its endpoint, and adds no cause to the
    /// pool-eligibility snapshot: the exclusion is a fact of this run, not a property of the
    /// candidate. The path without a pool keeps its own set (`PlainCollector`), because it has
    /// no registry.
    pub(crate) async fn exclude_model(&self, key: ModelKey) {
        self.lock.lock().await.excluded_models.insert(key);
    }

    /// `true` iff the model `key` names already rejected the request size during this run.
    pub(crate) async fn is_model_excluded(&self, key: &ModelKey) -> bool {
        self.lock.lock().await.excluded_models.contains(key)
    }

    /// Records that `seat` saw `endpoint` refuse the account during this run.
    ///
    /// Called when the refusal happens (received, or a request skipped because the endpoint
    /// had already refused), next to [`LineageRegistry::register_account_refusal`]. That one
    /// condemns the endpoint for every seat; this one only remembers who saw it, so the
    /// quorum error can tell a refusal that cost a seat its verdict from one the seat recovered
    /// from. Condemns nothing by itself. The record lives for one run and only grows.
    pub(crate) async fn note_seat_refusal(&self, seat: AgentName, endpoint: EndpointId) {
        self.lock
            .lock()
            .await
            .refused_by_seat
            .entry(seat)
            .or_default()
            .insert(endpoint);
    }

    /// The endpoints that refused the account to a seat NOT in `with_verdict`.
    ///
    /// The run's quorum error reads it with the seats absorbed with a verdict: a refusal counts
    /// until its seat produces a verdict, whatever order the seats are absorbed in.
    ///
    /// O(seats · log E), E the refused endpoints.
    pub(crate) async fn refused_by_seats_without_verdict(
        &self,
        with_verdict: &BTreeSet<AgentName>,
    ) -> BTreeSet<EndpointId> {
        self.lock
            .lock()
            .await
            .refused_by_seat
            .iter()
            .filter(|(seat, _)| !with_verdict.contains(seat))
            .flat_map(|(_, endpoints)| endpoints.iter().cloned())
            .collect()
    }

    /// Releases a mage's active slot. Idempotent — releasing an absent agent is a
    /// no-op.
    pub async fn release(&self, agent: AgentName) {
        self.lock.lock().await.active.remove(&agent);
    }

    /// `true` iff endpoint-down was already signalled (for lost-signal recovery).
    pub async fn endpoint_down_signalled(&self) -> bool {
        self.lock.lock().await.endpoint_down_signalled
    }

    /// Records a defect of this crate, so the join loop can abort the run.
    ///
    /// # Set-once, and idempotent
    ///
    /// If two seats hit it concurrently the result is **the same abort**, not two: the first to
    /// take the lock wins and the others find the latch already set. No state depends on which
    /// arrived first, which is what makes "it aborts" a complete answer rather than one that
    /// leaves the concurrent case open.
    ///
    /// # Returns
    ///
    /// `true` when THIS call set it, so a test can observe that the second caller did not.
    pub async fn latch_crate_defect(&self, record: CrateDefectRecord) -> bool {
        let mut inner = self.lock.lock().await;
        if inner.crate_defect.is_some() {
            return false;
        }
        inner.crate_defect = Some(record);
        true
    }

    /// The latched defect, if one was recorded.
    pub async fn crate_defect(&self) -> Option<CrateDefectRecord> {
        self.lock.lock().await.crate_defect.clone()
    }
}

/// Maximum length, in Unicode scalar values, of a [`RotationEvent`]'s `detail`.
///
/// # Sizing (2026-09-20)
///
/// Raised from `256`: at that size, [`crate::error::ProviderError::EmptyCompletion`]'s
/// rendered message -- the one case this bound exists to carry, since a rotation is most
/// often caused by exactly that error -- was cut before its own remedy sentence finished,
/// independently of the reasoning-channel clause the message gained afterward. The shortest
/// combination this crate produces (no prompt-token count, an unrecognised termination) is
/// already past `250` characters before that clause is appended, so `256` left no room for
/// what the type was introduced to preserve. `600` clears every combination measured for this
/// message -- the longest observed pairs a five-digit token count with the longest known
/// backend name (`openai-compatible`) and a six-digit reasoning-channel count -- with margin
/// to spare, while still bounding what an untrusted error body can put into a telemetry
/// record.
const MAX_ROTATION_DETAIL_CHARS: usize = 600;

/// Why a mage left a model — the cause that triggered a rotation hop.
///
/// Each variant condemns what failed at one scope: **run-wide** (the lineage,
/// for every mage in the pool), **endpoint-wide**, **model-wide** or
/// **mage-local** (only the reporting mage stops using it) — each variant's doc
/// says which, and [`RotationKind::scope`] answers it in code. `#[non_exhaustive]` so a future cause
/// gains its own variant instead of riding a `detail` string prefix, the way
/// `3.1.0` had to smuggle `OversizedResponse`/`ExternalFailure` into
/// `Transport`'s `detail` before this type had room for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RotationKind {
    /// Connection refused, an HTTP transport error, or `RetryProvider`
    /// exhausted. **Run-wide**: a transport fault says nothing about which
    /// lineage misbehaved, so every mage avoids it for the rest of the run.
    Transport,
    /// The attempt timed out. **Run-wide**, for the same reason as
    /// `Transport`: the crate cannot tell whether a slow endpoint is bad for
    /// only this mage's request.
    Timeout,
    /// The endpoint refused this account: HTTP 401 (the credential was rejected) or 402 (the
    /// account cannot pay) from a provider that reports its endpoint. **Endpoint-wide**: the
    /// lineage is not condemned; every candidate behind the same endpoint and credential is,
    /// for every seat, because the same request with the same key would be refused again. The
    /// same lineage behind another endpoint stays available.
    ///
    /// A provider that reports no endpoint keeps the `Transport` route for a 401 or a 402. A
    /// 403 is never this cause.
    AccountRefused,
    /// The server said the prompt does not fit the model's context window. **Model-wide**: that
    /// model, on that endpoint, leaves the run for every seat; its lineage stays available.
    ///
    /// A later seat whose next model was already excluded records this kind too, without
    /// sending the request; its `detail` then starts with `not attempted: this model already
    /// rejected the request size in this run`.
    ContextLengthExceeded,
    /// The model's response failed the verdict schema (after the corrective
    /// retry). **Mage-local**: the model answered — just not in the right
    /// shape — which says nothing about a DIFFERENT mage's completion from
    /// the same lineage.
    Schema,
    /// The response body exceeded the configured size cap. **Mage-local**:
    /// the endpoint answered; only this mage's request was too large for it.
    OversizedResponse,
    /// A third-party [`crate::provider::LlmProvider`] implementation reported
    /// its own failure via `ProviderError::external`. **Mage-local**: this
    /// crate cannot know whether an external provider's failure says anything
    /// about the lineages the OTHER seats are using.
    ExternalFailure,
    /// The completion returned no usable content — commonly, the model spent
    /// its entire output budget reasoning and emitted nothing. **Mage-local**:
    /// the endpoint answered with HTTP 200; the model simply produced no
    /// output for this mage's request.
    EmptyCompletion,
    /// The endpoint's response violated the response contract — an unreadable
    /// body, or a message the contract requires that never arrived.
    /// **Mage-local**, and the reason is that a lineage is not an endpoint: in
    /// the usual deployment all three mages reach the SAME backend with
    /// DIFFERENT lineages, so condemning one lineage run-wide would not shield
    /// the others from a misbehaving endpoint. It would pay the cost of the
    /// condemnation without buying its protection. Where the scope of a fault
    /// is in doubt, this crate condemns mage-local.
    ResponseContract,
    /// A provider could not be built from the configuration it was given (a base URL that does
    /// not parse or names an unsupported scheme, or an HTTP client that cannot be built).
    /// **Mage-local**: no request was sent, so it says nothing about the lineage, the endpoint or
    /// the model the other seats use. Serialized as `"invalid_config"`.
    InvalidConfig,
}

impl RotationKind {
    /// `true` when this cause condemns the lineage only for the reporting mage, exactly when
    /// [`RotationKind::scope`] is [`CondemnationScope::Mage`].
    ///
    /// `false` does not say WHAT is condemned run-wide: a lineage for `Transport` and `Timeout`,
    /// an endpoint for `AccountRefused`, a model on its endpoint for `ContextLengthExceeded`.
    /// Call [`RotationKind::scope`] to tell them apart.
    ///
    /// Exists because `#[non_exhaustive]` forces every downstream `match` on
    /// `RotationKind` to carry a catch-all arm — and a catch-all is exactly
    /// where a future mage-local cause would get silently miscounted as
    /// run-wide (or vice versa). Calling this instead of hand-rolling the
    /// split keeps that classification in one place.
    pub fn is_mage_local(&self) -> bool {
        self.scope() == CondemnationScope::Mage
    }

    /// How far the condemnation this cause triggers reaches.
    ///
    /// `Transport` and `Timeout` condemn the lineage, `AccountRefused` the endpoint and its
    /// credential, `ContextLengthExceeded` the model on its endpoint, and every other cause only
    /// the reporting seat.
    ///
    /// # Example
    ///
    /// ```
    /// use magi_core::prelude::{CondemnationScope, RotationKind};
    ///
    /// assert_eq!(RotationKind::Transport.scope(), CondemnationScope::Lineage);
    /// assert_eq!(RotationKind::AccountRefused.scope(), CondemnationScope::Endpoint);
    /// assert_eq!(RotationKind::ContextLengthExceeded.scope(), CondemnationScope::Model);
    /// assert_eq!(RotationKind::Schema.scope(), CondemnationScope::Mage);
    /// ```
    pub fn scope(&self) -> CondemnationScope {
        match self {
            RotationKind::Transport | RotationKind::Timeout => CondemnationScope::Lineage,
            RotationKind::AccountRefused => CondemnationScope::Endpoint,
            RotationKind::ContextLengthExceeded => CondemnationScope::Model,
            RotationKind::Schema
            | RotationKind::OversizedResponse
            | RotationKind::ExternalFailure
            | RotationKind::EmptyCompletion
            | RotationKind::ResponseContract
            | RotationKind::InvalidConfig => CondemnationScope::Mage,
        }
    }
}

/// How far a rotation cause condemns what failed: [`CondemnationScope::Mage`] (only the
/// reporting seat), [`CondemnationScope::Lineage`] (the lineage, for every seat) or
/// [`CondemnationScope::Endpoint`] (every candidate behind one endpoint and credential) or
/// [`CondemnationScope::Model`] (one model on one endpoint, for every seat).
///
/// Read it with [`RotationKind::scope`]. It is a closed list rather than a second boolean next
/// to [`RotationKind::is_mage_local`]: two booleans would make "mage-local and endpoint-wide"
/// representable, and no cause is both.
///
/// `#[non_exhaustive]`: a scope added later does not break your `match`, so it needs a
/// fallback arm.
///
/// ```
/// use magi_core::prelude::{CondemnationScope, RotationKind};
///
/// fn reach(kind: RotationKind) -> &'static str {
///     match kind.scope() {
///         CondemnationScope::Mage => "this seat",
///         CondemnationScope::Lineage => "the lineage, for every seat",
///         CondemnationScope::Endpoint => "the endpoint, for every seat",
///         CondemnationScope::Model => "the model on that endpoint, for every seat",
///         _ => "a scope this code does not know yet",
///     }
/// }
///
/// assert_eq!(reach(RotationKind::AccountRefused), "the endpoint, for every seat");
/// ```
///
/// Without the fallback arm the `match` does not compile:
///
/// ```compile_fail,E0004
/// use magi_core::prelude::{CondemnationScope, RotationKind};
///
/// fn reach(kind: RotationKind) -> &'static str {
///     match kind.scope() {
///         CondemnationScope::Mage => "this seat",
///         CondemnationScope::Lineage => "the lineage, for every seat",
///         CondemnationScope::Endpoint => "the endpoint, for every seat",
///         CondemnationScope::Model => "the model on that endpoint, for every seat",
///     }
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CondemnationScope {
    /// Only the reporting seat stops using the lineage.
    Mage,
    /// Every seat stops using the lineage for the rest of the run.
    Lineage,
    /// Every seat stops using every candidate behind the endpoint and credential.
    Endpoint,
    /// Every seat stops using the model, on that endpoint, for the rest of the run. Its lineage
    /// and its endpoint stay available.
    Model,
}

impl fmt::Display for RotationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RotationKind::Transport => "transport",
            RotationKind::Timeout => "timeout",
            RotationKind::AccountRefused => "account_refused",
            RotationKind::ContextLengthExceeded => "context_length_exceeded",
            RotationKind::Schema => "schema",
            RotationKind::OversizedResponse => "oversized_response",
            RotationKind::ExternalFailure => "external_failure",
            RotationKind::EmptyCompletion => "empty_completion",
            RotationKind::ResponseContract => "response_contract",
            RotationKind::InvalidConfig => "invalid_config",
        })
    }
}

/// A single completed rotation hop (`from` → `to`) with its cause and a
/// human-readable diagnostic `detail`.
///
/// Fields are `pub(crate)`: the ONLY construction path is `RotationEvent::new`,
/// which sanitizes and length-caps `detail`, so no unsanitized or oversized string
/// can enter. Read via the accessors; serde serializes the fields directly for JSON.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct RotationEvent {
    pub(crate) from: Lineage,
    pub(crate) to: Lineage,
    pub(crate) model_resolved: String,
    pub(crate) kind: RotationKind,
    pub(crate) detail: String,
}

impl RotationEvent {
    /// Builds a rotation hop, **sanitizing** `detail` (zero-width / control chars
    /// stripped via `clean_title`) and **truncating** it to
    /// [`MAX_ROTATION_DETAIL_CHARS`] on a char boundary. `detail` may carry an
    /// untrusted error body, so this bounds every telemetry record.
    pub(crate) fn new(
        from: Lineage,
        to: Lineage,
        model_resolved: String,
        kind: RotationKind,
        detail: String,
    ) -> Self {
        let cleaned = crate::validate::clean_title(&detail);
        let detail = cleaned.chars().take(MAX_ROTATION_DETAIL_CHARS).collect();
        Self {
            from,
            to,
            model_resolved,
            kind,
            detail,
        }
    }
    /// The lineage the mage rotated away FROM.
    pub fn from(&self) -> &Lineage {
        &self.from
    }
    /// The lineage the mage rotated TO.
    pub fn to(&self) -> &Lineage {
        &self.to
    }
    /// The model-id resolved behind the destination lineage.
    pub fn model_resolved(&self) -> &str {
        &self.model_resolved
    }
    /// The cause of the hop.
    pub fn kind(&self) -> RotationKind {
        self.kind
    }
    /// The sanitized, length-capped human-readable diagnostic.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

/// Per-agent rotation telemetry — populated for EVERY mage (successful OR failed).
/// `model_used` is the last model attempted; `chain` is the ordered list of hops
/// (empty when the mage never rotated).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct AgentRotation {
    pub model_configured: String,
    pub model_used: String,
    pub chain: Vec<RotationEvent>,
    pub ran_unmeasured: bool,
}

impl AgentRotationState {
    /// Produces the always-present [`AgentRotation`] telemetry record from this
    /// state — the FSM's single sink, so a panicked or first-try mage still yields
    /// a present, chain-empty record (never an absent one). Maps the four shared
    /// fields 1:1.
    pub(crate) fn to_rotation(&self) -> AgentRotation {
        AgentRotation {
            model_configured: self.model_configured.clone(),
            model_used: self.model_used.clone(),
            chain: self.chain.clone(),
            ran_unmeasured: self.ran_unmeasured,
        }
    }
}

/// Per-mage, per-run rotation state — **local to each mage, never shared**.
///
/// `used`/`failed_lineages`/`rotations_done` persist across a mage's rotation
/// attempts; `digest_collisions` is cleared at the start of each `claim_next`
/// (dynamic rejections must be re-evaluated). Cleanup is gated by the
/// [`AgentSlotGuard`]'s own succeeded-flag, not by this state.
pub(crate) struct AgentRotationState {
    pub model_configured: String,
    pub model_used: String,
    pub chain: Vec<RotationEvent>,
    pub used: BTreeSet<String>,
    pub failed_lineages: BTreeSet<Lineage>,
    pub digest_collisions: BTreeMap<String, &'static str>,
    pub rotations_done: u32,
    pub ran_unmeasured: bool,
    /// Set once a `claim_next` pass exhausted the pool with every candidate rejected by a
    /// proven digest collision — a backend answering one digest for every model.
    ///
    /// Private, unlike its siblings: it has exactly one writer,
    /// [`record_degenerate_pool`](Self::record_degenerate_pool), and one reader,
    /// [`degenerate_pool`](Self::degenerate_pool). Monotonic for the life of the state,
    /// which is one seat of one run: it starts `false` and is never cleared. Clearing it
    /// per pass — the way `digest_collisions` is — would leave it `false` after a later,
    /// healthy pass, and the warning it feeds answers a question about the run, not
    /// about the last pass.
    degenerate_pool: bool,
}

impl AgentRotationState {
    /// A fresh per-seat state: the configured model is the model in use, already
    /// counted as `used` so rotation never proposes it back, nothing failed, nothing
    /// rotated, and no pass recorded as degenerate.
    pub(crate) fn new(model_configured: String) -> Self {
        Self {
            model_used: model_configured.clone(),
            used: [model_configured.clone()].into_iter().collect(),
            model_configured,
            chain: Vec::new(),
            failed_lineages: BTreeSet::new(),
            digest_collisions: BTreeMap::new(),
            rotations_done: 0,
            ran_unmeasured: false,
            degenerate_pool: false,
        }
    }

    /// Records that `model` was rejected because its digest **provably** collided
    /// with an active mage's.
    ///
    /// A method rather than an `insert` on the field, and the difference is the
    /// point of this rename: a bare `insert` lets the next writer put anything in
    /// there, which is exactly how a map called `window_rejected` came to hold
    /// nothing but collisions. Naming the intention makes the next wrong use read
    /// wrong **at the call site**.
    pub(crate) fn record_digest_collision(&mut self, model: &str) {
        self.digest_collisions
            .insert(model.to_string(), DIGEST_COLLISION_REASON);
    }

    /// Records that a `claim_next` pass found the pool degenerate: it was exhausted, and
    /// a proven digest collision was the only thing that rejected anyone.
    ///
    /// No arguments and no map, for the same reason `record_digest_collision` is a
    /// method: the fact is one boolean per seat, and a bare field write is how a map
    /// named for one thing came to hold another.
    pub(crate) fn record_degenerate_pool(&mut self) {
        self.degenerate_pool = true;
    }

    /// Whether any `claim_next` pass of this seat found the pool degenerate.
    ///
    /// Read by the orchestrator where it already receives `claim_next`'s `None`, so the
    /// warning that names the condition goes through the one-shot gate there — this
    /// module names the shape, the core decides the consequence.
    pub(crate) fn degenerate_pool(&self) -> bool {
        self.degenerate_pool
    }
}

impl LineageRegistry {
    /// Reserve the next eligible fallback for `agent`, committing it under the
    /// single lock (read-decide-commit).
    ///
    /// Postcondition: `Some` → the mage's `active` entry was **replaced** by the
    /// chosen candidate; `None` → the registry is left **intact**. `digest_collisions`
    /// is cleared at entry so a dynamic (digest) rejection is re-evaluated on the
    /// next call.
    ///
    /// Digest verify (**fail-open**): after `next_model` picks a candidate, it
    /// is rejected ONLY on a *proven* collision — its **resolvable** digest equals a
    /// **resolvable** ACTIVE mage's digest (the calling agent is excluded). An
    /// unresolvable (`None`) digest — candidate or active — never collides, so it is
    /// trusted by the declared lineage. A rejected candidate is marked in
    /// `digest_collisions` and the loop re-proposes the next eligible one; the set
    /// only grows over a finite pool, so the loop terminates. The whole
    /// read-decide-commit runs under the single lock (no `await` inside — the probe
    /// ran in the preflight).
    ///
    /// # A degenerate pool is recorded, not returned
    ///
    /// The fail-open rule protects the *unresolvable* digest. A backend that answers the
    /// SAME digest for every model is the opposite case — resolvable, and colliding with
    /// everything — so every candidate is a proven collision, the loop exhausts the pool,
    /// and the seat degrades with nothing naming why. That condition is exact and it is
    /// decided here: the pass **exhausted** the pool (not the short-circuit of a claim),
    /// and a proven collision was the **only** thing that rejected anyone.
    ///
    /// Both numbers come from the exhausting scan itself. `next_model` returning `None`
    /// means its last scan evaluated every candidate in the pool and turned each one
    /// down; a candidate that had collided earlier in this pass is turned down there by
    /// condition #5 and by nothing else, since it passed the other conditions to be
    /// proposed at all. So the pool size is the count of candidates that scan rejected,
    /// and `digest_collisions` — cleared at entry, so it holds this pass only — is the
    /// count of those rejected by a collision. The map is keyed by MODEL NAME, so two
    /// pool entries that share a model collapse into one entry: the count under-reports
    /// whenever that happens, and the safe direction is the one it errs in — the pool is
    /// never called degenerate when it is not. Equal means no other condition rejected
    /// anyone; greater than one excludes the unit pool, where "every rejection was a
    /// collision" holds by vacuity of the plural and says nothing about the backend.
    /// A pass that never scanned (rotation budget spent) records zero collisions against
    /// a non-empty pool and is therefore not degenerate.
    ///
    /// The fact travels through the state and never the return type: its test sites
    /// read this `Option`, and the orchestrator holds the state where it receives the
    /// `None`. Emitting is the core's job — this module names the shape.
    pub async fn claim_next(
        &self,
        agent: AgentName,
        policy: &RotationPolicy,
        state: &mut AgentRotationState,
    ) -> Option<Candidate> {
        let mut g = self.lock.lock().await;
        state.digest_collisions.clear();
        loop {
            let in_play: BTreeSet<Lineage> = g
                .active
                .iter()
                .filter(|(a, _)| **a != agent)
                .map(|(_, e)| e.lineage.clone())
                .collect();
            let Some(chosen) = policy.next_model(
                &state.failed_lineages,
                &RunWideExclusions::new(&g.run_failed, &g.condemned_endpoints, &g.excluded_models),
                &in_play,
                &state.used,
                &state.digest_collisions,
                state.rotations_done,
            ) else {
                let evaluated = policy.fallback.len();
                let collided = state.digest_collisions.len();
                if collided == evaluated && evaluated > 1 {
                    state.record_degenerate_pool();
                }
                return None;
            };
            let chosen = chosen.clone();

            // The candidate is index 0; every OTHER active mage's digest follows.
            // `digest_collision` returning `Some((0, _))` means the candidate's
            // resolvable digest matches a resolvable active's → proven collision.
            let mut digests = vec![policy.digest_of(&chosen.model)];
            for (other, entry) in g.active.iter() {
                if *other == agent {
                    continue; // never compare the calling agent against itself
                }
                digests.push(policy.digest_of(&entry.model));
            }
            if matches!(digest_collision(&digests), Some((0, _))) {
                state.record_digest_collision(&chosen.model);
                continue; // re-propose the next eligible candidate
            }

            g.active.insert(
                agent,
                ActiveEntry {
                    lineage: chosen.lineage.clone(),
                    model: chosen.model.clone(),
                },
            );
            return Some(chosen);
        }
    }
}

/// RAII guard that releases a mage's lineage slot on drop **unless** the mage
/// succeeded or was already released explicitly.
///
/// This is the cancellation-safe cleanup: an explicit `release()` call in the
/// exit branches does NOT run when the task future is dropped mid-`await`
/// (cancellation), but a `Drop` impl DOES — so the guard covers success-skip,
/// normal failure, panic-unwind, AND cancellation-drop. `release` is async and
/// `Drop` is sync, so drop does a best-effort synchronous release via the
/// registry mutex's `try_lock`; if contended, it detaches the cleanup on the
/// current runtime handle. `remove` is idempotent and keyed by `agent`, so a
/// redundant release is harmless and never touches another mage's slot.
///
/// Contended-drop nuance (documented, NOT a defect): on the detached-spawn path
/// the slot frees a scheduling tick later; in a pool-exhausted scenario that can
/// turn a would-be success into an honest `InsufficientAgents`, never an incorrect
/// verdict. The common paths (success/normal-failure via `mark_released`,
/// panic/cancellation via the uncontended `try_lock`) have no gap.
pub(crate) struct AgentSlotGuard {
    reg: Arc<LineageRegistry>,
    agent: AgentName,
    succeeded: bool,
    released: bool,
}
impl AgentSlotGuard {
    pub(crate) fn new(reg: Arc<LineageRegistry>, agent: AgentName) -> Self {
        Self {
            reg,
            agent,
            succeeded: false,
            released: false,
        }
    }
    /// Call the instant a valid verdict is committed — suppresses the release.
    pub(crate) fn mark_succeeded(&mut self) {
        self.succeeded = true;
    }
    /// Call after an explicit release on a normal exit path — suppresses the
    /// Drop fallback (no double-release, no contention window).
    pub(crate) fn mark_released(&mut self) {
        self.released = true;
    }
}
impl Drop for AgentSlotGuard {
    fn drop(&mut self) {
        // Success or an explicit release already handled it → nothing to do.
        if self.succeeded || self.released {
            return;
        }
        let agent = self.agent;
        // Fast path: uncontended (the unwinding/cancelled task holds no registry lock).
        if let Ok(mut g) = self.reg.lock.try_lock() {
            g.active.remove(&agent);
            return;
        }
        // Contended: `Drop` is sync and `release` is async, so detach the cleanup on
        // the current runtime. `remove` is idempotent and keyed by `agent`.
        if let Ok(h) = tokio::runtime::Handle::try_current() {
            let reg = self.reg.clone();
            h.spawn(async move {
                reg.release(agent).await;
            });
        } else {
            // No runtime to schedule on (e.g. runtime shutting down). Benign: the
            // per-run registry is being torn down anyway, so the slot has no observer.
            tracing::warn!(
                agent = agent.display_name(),
                "AgentSlotGuard: could not schedule lineage release on drop (no runtime); \
                 slot left to registry teardown"
            );
        }
    }
}

/// Optional capability trait, separate from [`LlmProvider`]: a provider that can be
/// probed for its context window and weights digest implements it; one that cannot
/// simply does not, and rotation still works (a `None` digest is trusted).
///
/// The preflight (`run_preflight`) calls these once per model **before** dispatch
/// and caches the results in a `ModelCapability` map, so the pure rotation policy
/// reads them with zero I/O. Its only production impl is `OllamaProvider`
/// (feature `ollama`).
///
/// # A probe speaks for ONE model, and it is not the one it was asked about
///
/// Nothing in these two methods takes a model, and that is not an oversight: an
/// implementation is expected to be **bound to a single model** and to answer about
/// that one. The caching key comes from elsewhere — the model reported by the
/// **completions provider** registered alongside this probe.
///
/// While one object served both roles, the two could not disagree. Since they can be
/// declared apart ([`FallbackPoolBuilder::push_with_probe`] and
/// [`MagiBuilder::with_agent_and_probe`](crate::orchestrator::MagiBuilder::with_agent_and_probe)),
/// keeping them in agreement is the **caller's** responsibility, and the consequence of
/// breaking it is documented on those constructors — briefly: the measurement is filed
/// under the other model's name, and because the same key also feeds the digest collision
/// check, a mis-pointed probe can reject a candidate that was healthy.
///
/// An implementation should therefore never guess: answer for the model it was
/// constructed with, and return `None` rather than a value it is unsure of.
///
/// `None` is a valid answer, but the two fields degrade differently and the difference
/// matters when choosing what to return. An unresolved **digest** is always trusted. An
/// unmeasured **window** is admitted only while the consumer leaves `strict_context_guard`
/// off; with it on, the window pre-filter rejects the candidate — so a probe that answers
/// `None` for every window under a strict guard filters the whole pool out, which is the
/// state the run warns about. `None` is still better than a guessed number: it degrades a
/// candidate, whereas a wrong one can be trusted.
#[async_trait::async_trait]
pub trait ProviderProbe: Send + Sync {
    /// Context window in tokens, or `None` if it cannot be measured.
    async fn window(&self) -> Result<Option<usize>, ProviderError>;
    /// Model weights fingerprint, or `None` if it cannot be resolved.
    async fn digest(&self) -> Result<Option<String>, ProviderError>;

    /// The model this probe speaks for, when the implementation knows it.
    ///
    /// Answering turns the correspondence above from a promise into something the crate
    /// can check: when this disagrees with the model reported by the completions provider
    /// registered alongside, the preflight **warns**. It never rejects — that would
    /// contradict the fail-open discipline the rest of this path follows, and a probe is
    /// not authoritative over which model a provider serves.
    ///
    /// The default is `None`, which means "I do not claim to know" and is checked against
    /// nothing. That keeps every existing implementation valid and makes answering a
    /// strictly additive way to opt into the check.
    ///
    /// The comparison is an exact string match, deliberately. A model id is opaque to this
    /// crate — it is whatever the backend answers to — so normalising case or punctuation
    /// would be inventing equivalences on someone else's namespace, and the failure that
    /// would cause (two genuinely different models treated as one) is worse than the false
    /// warning it would prevent.
    fn declared_model(&self) -> Option<&str> {
        None
    }
}

/// Probe-derived capabilities of one model, cached by the preflight so the pure
/// rotation policy reads them with zero I/O.
#[derive(Debug, Clone)]
pub(crate) struct ModelCapability {
    /// Context window in tokens, `None` if unmeasured.
    pub window: Option<usize>,
    /// Weights fingerprint, `None` if unresolved (trusted by lineage — fail-open).
    pub digest: Option<String>,
}

/// Per-model probe timeout in the preflight. A probe that does not answer within
/// this is treated as unmeasured (window/digest `None`); it never aborts the run.
pub const DEFAULT_PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(30);
/// Max probes hitting the shared endpoint at once (its agent cap is small).
pub(crate) const MAX_PREFLIGHT_CONCURRENCY: usize = 4;

/// Probes every `(model_id, probe)` pair CONCURRENTLY (bounded by
/// `MAX_PREFLIGHT_CONCURRENCY`) and returns `model_id -> ModelCapability`.
///
/// Each probe runs under [`DEFAULT_PREFLIGHT_TIMEOUT`]; a timeout or any probe
/// error degrades that model to `window: None, digest: None` (fail-open) rather
/// than aborting the preflight. A panicked probe task is skipped (no entry). The
/// bounded concurrency avoids both the serial N×timeout latency cliff and
/// overwhelming the shared endpoint's small agent cap.
///
/// **A repeated `model_id` is last-writer-wins, and completion order is not
/// deterministic.** While one object had to serve as both provider and probe, two
/// registrations of the same model implied the same probe and therefore the same
/// answer, so this never mattered. Declared apart, a caller can attach two *different*
/// probes to one model id and get whichever finished last. Register one probe per
/// model; two answers for one name is a contradiction the crate has no way to resolve.
#[cfg(test)]
pub(crate) async fn run_preflight(
    probes: Vec<(String, Arc<dyn ProviderProbe>)>,
) -> BTreeMap<String, ModelCapability> {
    run_preflight_within(probes, DEFAULT_PREFLIGHT_TIMEOUT, MAX_PREFLIGHT_CONCURRENCY).await
}

/// The preflight, with the per-candidate budget injected.
///
/// The test-only `run_preflight` delegates here with the default budget and concurrency; the budget is a
/// parameter of this function so a test can inject a short one.
///
/// It exists because the budget has to be injectable to be TESTED: at the fixed 30 s a
/// test asserting what survives a timeout either takes 30 s or cannot be written.
///
/// # Parameters
/// - `probes`: the `(model_id, probe)` targets. With `concurrency <= 1` they are probed in
///   this order.
/// - `budget`: the deadline of ONE probe, taken when that probe starts and shared by its two
///   halves. It is never a deadline for the whole preflight.
/// - `concurrency`: how many probes may run at once. `0` is treated as `1`, never as a
///   semaphore with no permits. With `1` the probes run one at a time and each probe's
///   `window` then `digest` run in series, so no two probe calls are ever in flight; with a
///   larger value the probes run concurrently and so do the two halves of each.
///
/// # Serial cost
/// With `concurrency <= 1` the wall clock is at most the number of probes times `budget`,
/// since a probe's halves share one deadline. A `window` that uses its whole deadline leaves
/// the `digest` unmeasured, so a digest collision with that model cannot be detected and its
/// declared lineage is trusted; the preflight logs a warning naming the model. The half that
/// answered inside the deadline is kept either way.
///
/// Serial probes run one spawned task at a time: a probe that panics leaves its model
/// unmeasured, as in parallel, and dropping the caller's future aborts the probe in flight.
pub(crate) async fn run_preflight_within(
    probes: Vec<(String, Arc<dyn ProviderProbe>)>,
    budget: Duration,
    concurrency: usize,
) -> BTreeMap<String, ModelCapability> {
    if concurrency <= SERIAL_PREFLIGHT_CONCURRENCY {
        return run_preflight_in_series(probes, budget).await;
    }
    let sem = Arc::new(tokio::sync::Semaphore::new(concurrency));
    let mut set = tokio::task::JoinSet::new();

    for (model_id, probe) in probes {
        let id = model_id;
        let sem = Arc::clone(&sem);
        set.spawn(async move {
            let unmeasured = ModelCapability {
                window: None,
                digest: None,
            };
            let Ok(_permit) = sem.acquire_owned().await else {
                return (id, unmeasured);
            };
            // ONE deadline, TWO independent expiries. The worst case for the pair stays
            // `budget` and does not double, while each half resolves on its own -- so the
            // one that answered is kept even when its sibling never does.
            //
            // `timeout(join!(..))` does NOT work and is not a style preference: `timeout`
            // drops the future it wraps, `join!` is a single future, so expiry cancels
            // BOTH branches and throws away the completed measurement -- the very defect
            // being fixed. `select!` is wrong for the mirror reason: it cancels the loser.
            //
            // `checked_add`, never `+`: `Instant + Duration` PANICS on an absurd budget,
            // and `Duration::MAX` is exactly what a boundary test passes. Without a
            // ceiling `Instant::now()` stands in and the preflight expires at once, which
            // is the safe direction. Same saturating arithmetic, and the same reason, as
            // `warn_threshold_is_unreachable`.
            //
            // Computed AFTER the permit, not before: the semaphore serialises candidates
            // beyond `MAX_PREFLIGHT_CONCURRENCY`, so a deadline taken before queuing would
            // hand a queued candidate whatever was left -- possibly nothing. Today's
            // per-candidate budget is preserved exactly; what is now shared is the pair.
            let deadline = deadline_after(budget);
            // Concurrent, so the two compete for the same backend and a loaded daemon may
            // answer both more slowly than it answered each alone. A failure from
            // contention is treated as NOT MEASURED -- `None` -- never as an answer, which
            // is the direction fail-open already takes. The claim here is not that
            // measuring concurrently gives the same result as measuring in series; it is
            // that keeping the half that answered beats throwing both away, and that holds
            // either way.
            let (window, digest) = tokio::join!(
                tokio::time::timeout_at(deadline, probe.window()),
                tokio::time::timeout_at(deadline, probe.digest()),
            );
            let cap = ModelCapability {
                window: window.ok().and_then(|r| r.ok()).flatten(),
                digest: digest.ok().and_then(|r| r.ok()).flatten(),
            };
            (id, cap)
        });
    }

    let mut capabilities = BTreeMap::new();
    while let Some(joined) = set.join_next().await {
        if let Ok((id, cap)) = joined {
            capabilities.insert(id, cap);
        }
    }
    capabilities
}

/// The concurrency at or below which the preflight probes one call at a time.
///
/// `0` is treated like `1`: a semaphore with no permits would never admit a probe.
pub(crate) const SERIAL_PREFLIGHT_CONCURRENCY: usize = 1;

/// The warning the serial preflight logs when a probe's window used up the whole deadline, so
/// its digest never ran and a digest collision with that model cannot be detected (the
/// declared lineage is trusted instead).
const DIGEST_STARVED_WARNING: &str = "probe digest unmeasured: the window probe used the whole \
     preflight deadline, so a digest collision with this model cannot be detected and its \
     declared lineage is trusted";

/// The instant `budget` from now.
///
/// `checked_add`, never `+`: `Instant + Duration` panics on an absurd budget, and
/// `Duration::MAX` is what a boundary test passes. Without a ceiling `Instant::now()` stands
/// in and the probe expires at once, which is the safe direction.
fn deadline_after(budget: Duration) -> tokio::time::Instant {
    tokio::time::Instant::now()
        .checked_add(budget)
        .unwrap_or_else(tokio::time::Instant::now)
}

/// Probes the targets one call at a time, in the order given.
///
/// Each probe takes its own deadline when it starts, so a slow probe takes nothing from the
/// next one, and its two halves (`window`, then `digest`) share that deadline: there is never
/// more than one probe call in flight. The half that answered inside the deadline is kept even
/// when the other does not. When the window uses up the whole deadline the digest never gets
/// its turn, and [`DIGEST_STARVED_WARNING`] says so once for that model.
///
/// Each probe runs in its own spawned task, one task at a time, held by a [`JoinSet`] of one.
/// That gives the serial preflight the same two properties the parallel one has: a probe that
/// panics stays inside its task and leaves its model unmeasured (no entry, as in parallel)
/// instead of unwinding out of `Magi::analyze`, and dropping this future drops the set, which
/// aborts the probe in flight.
///
/// Complexity: O(probes) sequential calls, at most `budget * probes` of wall clock.
///
/// [`JoinSet`]: tokio::task::JoinSet
async fn run_preflight_in_series(
    probes: Vec<(String, Arc<dyn ProviderProbe>)>,
    budget: Duration,
) -> BTreeMap<String, ModelCapability> {
    let mut capabilities = BTreeMap::new();
    for (model_id, probe) in probes {
        let mut one = tokio::task::JoinSet::new();
        let id = model_id.clone();
        one.spawn(async move { probe_in_series(&id, probe.as_ref(), budget).await });
        // `Err` is a panicked (or aborted) probe: left unmeasured, exactly as in parallel.
        if let Some(Ok(cap)) = one.join_next().await {
            capabilities.insert(model_id, cap);
        }
    }
    capabilities
}

/// Measures one model with its `window` then its `digest`, both under one deadline of `budget`
/// taken when the probe starts.
///
/// The half that answered inside the deadline is kept; an error or an expired half is `None`.
/// When the `window` uses the whole deadline the `digest` is not attempted and
/// [`DIGEST_STARVED_WARNING`] is logged for `model_id`.
async fn probe_in_series(
    model_id: &str,
    probe: &dyn ProviderProbe,
    budget: Duration,
) -> ModelCapability {
    let deadline = deadline_after(budget);
    let window = tokio::time::timeout_at(deadline, probe.window()).await;
    let digest = match &window {
        Ok(_) => tokio::time::timeout_at(deadline, probe.digest())
            .await
            .ok()
            .and_then(|r| r.ok())
            .flatten(),
        Err(_) => {
            tracing::warn!(model = %model_id, "{}", DIGEST_STARVED_WARNING);
            None
        }
    };
    ModelCapability {
        window: window.ok().and_then(|r| r.ok()).flatten(),
        digest,
    }
}

/// Returns the first index pair `(i, j)` with `i < j` whose digests are BOTH
/// `Some(_)` and EQUAL — a proven weights collision. `None` is non-comparable and
/// never collides (not even with another `None`); returns `None` when no proven
/// collision exists. Pure, total.
///
/// The digest check in [`LineageRegistry::claim_next`] is **fail-open**: only a
/// `Some((0, _))` (the candidate, placed at index 0, matching a *resolvable*
/// active digest) rejects a rotation. An unresolvable (`None`) digest — on the
/// candidate or on an active mage — never collides, so it is trusted by the
/// declared lineage.
pub(crate) fn digest_collision(digests: &[Option<String>]) -> Option<(usize, usize)> {
    for (i, di) in digests.iter().enumerate() {
        let Some(di) = di else {
            continue;
        };
        for (j, dj) in digests.iter().enumerate().skip(i + 1) {
            if dj.as_deref() == Some(di.as_str()) {
                return Some((i, j));
            }
        }
    }
    None
}

/// The output cap a candidate gets when condition 6 counts the output: the run's cap lowered
/// to the candidate's ceiling, `None` when the output is not counted.
///
/// The same `min` the orchestrator's `effective_config` applies to each attempt, so the window
/// check counts the cap the candidate would actually be asked for. O(1).
fn effective_output_cap(output_cap: Option<u32>, candidate_ceiling: Option<u32>) -> Option<u32> {
    output_cap.map(|out| candidate_ceiling.map_or(out, |ceiling| out.min(ceiling)))
}

/// The window a candidate needs under condition 6, in tokens.
///
/// `min_window_tokens` when `output_cap` is `None`. Otherwise `min_window_tokens` plus the
/// candidate's effective output cap, `min(output_cap, candidate_ceiling)`, added with
/// saturation so a huge cap reads as "no window is enough" instead of overflowing.
///
/// It does not look at `strict_context_guard`: it counts the output whenever `output_cap` is
/// `Some`. The orchestrator passes `Some` only with the strict guard on, so the combination
/// "not strict, output counted" does not occur in production; `RotationPolicy` is
/// `pub(crate)`, so no caller outside this crate builds one.
///
/// The cap side mirrors the orchestrator's `effective_config`, which lowers `max_tokens` to
/// the provider's `LlmProvider::output_ceiling` for each attempt. If the meaning of the
/// ceiling changes, both change, and `output_ceiling`'s contract names this function.
///
/// The filter ([`RotationPolicy`]'s condition 6) and the pre-dispatch snapshot
/// ([`pool_eligibility_snapshot`]) both call it, so the two readings of the rule cannot drift.
///
/// # Complexity
///
/// O(1).
fn window_need(
    min_window_tokens: usize,
    output_cap: Option<u32>,
    candidate_ceiling: Option<u32>,
) -> usize {
    match effective_output_cap(output_cap, candidate_ceiling) {
        None => min_window_tokens,
        Some(cap) => min_window_tokens.saturating_add(usize::try_from(cap).unwrap_or(usize::MAX)),
    }
}

/// Window pre-filter: a KNOWN window passes iff it is at least `min_window`;
/// an UNKNOWN window (`None`) is eligible UNLESS `strict` (then rejected). Pure.
fn window_ok(window: Option<usize>, min_window: usize, strict: bool) -> bool {
    match window {
        Some(w) => w >= min_window,
        None => !strict,
    }
}

/// `true` when a strict context guard can admit **no** candidate at all, so rotation is
/// declared but inert. Pure and total.
///
/// [`window_ok`] rejects an unmeasured window under a strict guard, so if nothing was
/// measured the pre-filter turns every candidate down and the pool never produces one —
/// with no error and, until this predicate existed, no warning either. A consumer whose
/// completions provider cannot also probe lands here by default, which is exactly how the
/// case was reported.
///
/// Two states are deliberately NOT inert. An **empty** pool means "no rotation configured",
/// which is a choice rather than a silent failure. A guard that is **off** admits unmeasured
/// candidates, so nothing is being filtered away.
///
/// Presence in `capabilities` is not enough: a probe that ran and degraded fail-open leaves
/// an entry whose `window` is `None`, which is the same dead end as never having probed. The
/// check is on the measured window, never on the key.
///
/// **Scope, so the name is not read as broader than the check.** This detects one route to an
/// ineligible pool — nothing measured. A pool where every candidate IS measured but every
/// window falls below the run's minimum is equally ineligible and equally quiet, and this
/// returns `false` for it. That case is not the reported one and its diagnosis would be
/// different (the inputs are too large for these models, not "declare a probe"), so it is
/// deliberately out of scope rather than overlooked.
pub(crate) fn strict_guard_is_inert(
    strict: bool,
    candidate_models: &[String],
    capabilities: &BTreeMap<String, ModelCapability>,
) -> bool {
    strict
        && !candidate_models.is_empty()
        && !candidate_models
            .iter()
            .any(|m| capabilities.get(m).and_then(|c| c.window).is_some())
}

/// A fallback entry: the provider, its declared lineage, and an OPTIONAL probe —
/// present when registered through either probing door, absent for a plain `push`.
pub(crate) struct FallbackCandidate {
    pub(crate) provider: Arc<dyn LlmProvider>,
    pub(crate) lineage: Lineage,
    pub(crate) probe: Option<Arc<dyn ProviderProbe>>,
}

/// Default per-mage rotation cap when the builder does not set one.
pub const DEFAULT_MAX_ROTATIONS: u32 = 2;

/// Immutable, encapsulated fallback pool shared run-wide. Built via
/// [`FallbackPool::builder`]; construction is infallible (an empty pool is valid,
/// duplicate lineages only warn: diversity never blocks the run).
pub struct FallbackPool {
    candidates: Vec<FallbackCandidate>,
    max_rotations: u32,
}

impl FallbackPool {
    /// Starts a [`FallbackPoolBuilder`] seeded with [`DEFAULT_MAX_ROTATIONS`].
    ///
    /// # Example
    ///
    /// ```
    /// use magi_core::rotation::FallbackPool;
    /// let pool = FallbackPool::builder().max_rotations(2).build();
    /// assert!(pool.is_empty()); // an empty pool is valid — it means "no rotation"
    /// ```
    pub fn builder() -> FallbackPoolBuilder {
        FallbackPoolBuilder {
            candidates: vec![],
            max_rotations: DEFAULT_MAX_ROTATIONS,
        }
    }
    /// Number of fallback candidates.
    pub fn len(&self) -> usize {
        self.candidates.len()
    }
    /// `true` iff the pool has no candidates (equivalent to "no rotation").
    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }
    pub(crate) fn candidate(&self, i: usize) -> &FallbackCandidate {
        &self.candidates[i]
    }
    pub(crate) fn max_rotations(&self) -> u32 {
        self.max_rotations
    }
    pub(crate) fn candidates(&self) -> &[FallbackCandidate] {
        &self.candidates
    }
    /// Resolve the pool into the `Vec<Candidate>` fed to [`RotationPolicy::new`].
    /// `provider_ix` indexes into `candidates`, `model` comes from
    /// `provider.model()`. (No `is_cloud`: the digest verify is fail-open on an
    /// unresolvable digest, so provider kind is irrelevant to eligibility.)
    pub(crate) fn to_candidates(&self) -> Vec<Candidate> {
        self.candidates
            .iter()
            .enumerate()
            .map(|(i, fc)| Candidate {
                provider_ix: i,
                lineage: fc.lineage.clone(),
                model: fc.provider.model().to_string(),
                endpoint: fc.provider.endpoint(),
                output_ceiling: fc.provider.output_ceiling(),
            })
            .collect()
    }
}

/// Builder for [`FallbackPool`]. `build` is **infallible**.
pub struct FallbackPoolBuilder {
    candidates: Vec<FallbackCandidate>,
    max_rotations: u32,
}

impl FallbackPoolBuilder {
    /// Appends a non-probing fallback (no digest/window; trusted by lineage).
    pub fn push(mut self, provider: Arc<dyn LlmProvider>, lineage: Lineage) -> Self {
        self.candidates.push(FallbackCandidate {
            provider,
            lineage,
            probe: None,
        });
        self
    }
    /// Appends a probing fallback, declaring the completion provider and the probe as
    /// the same object. `Arc<P>` is coerced to both an `Arc<dyn LlmProvider>` and an
    /// `Arc<dyn ProviderProbe>`, so the capability is declared here rather than
    /// discovered by downcast.
    ///
    /// This is the recommended door for the common case: because a single object
    /// cannot disagree with itself, the key/measured-model agreement that
    /// [`push_with_probe`](Self::push_with_probe)'s contract asks the caller to
    /// maintain holds automatically here. Delegates to that method.
    pub fn push_probing<P: LlmProvider + ProviderProbe + 'static>(
        self,
        p: Arc<P>,
        lineage: Lineage,
    ) -> Self {
        let provider: Arc<dyn LlmProvider> = p.clone();
        let probe: Arc<dyn ProviderProbe> = p;
        self.push_with_probe(provider, lineage, probe)
    }
    /// Appends a fallback whose probe is declared separately from its completion view,
    /// for a consumer whose completions provider cannot also probe — the capability
    /// must not dictate which provider serves completions.
    ///
    /// # Contract
    ///
    /// The `probe` must measure the same model as `provider.model()`. The preflight
    /// keys a candidate's measured capability by `provider.model()` while the value
    /// comes from `probe`; when the two are the same object that agreement is
    /// automatic, but declared separately it becomes the caller's responsibility.
    ///
    /// If `probe` measures a different model than `provider.model()` reports, two
    /// things go wrong. First, the context window ends up filed under the wrong
    /// model, so the rotation window pre-filter admits or rejects this candidate on a
    /// number that belongs to something else. Second, and less obviously, the same
    /// key also feeds the digest collision check, so a mis-pointed probe can make a
    /// healthy candidate be rejected over a collision that does not actually exist —
    /// the only fail-closed direction in this subsystem.
    ///
    /// Register **one probe per model**. The preflight keys by model across primaries and
    /// pool candidates alike, so the same model declared twice with two different probes
    /// keeps whichever answered last, in nondeterministic order. That could not happen
    /// while one object played both roles.
    pub fn push_with_probe(
        mut self,
        provider: Arc<dyn LlmProvider>,
        lineage: Lineage,
        probe: Arc<dyn ProviderProbe>,
    ) -> Self {
        self.candidates.push(FallbackCandidate {
            provider,
            lineage,
            probe: Some(probe),
        });
        self
    }
    /// Sets the per-mage rotation cap (default [`DEFAULT_MAX_ROTATIONS`]).
    ///
    /// `0` turns off rotation: no seat ever claims a candidate. It does not turn off the
    /// skip of an endpoint that already refused the account during the run. A seat whose
    /// primary sits on such an endpoint sends nothing and, with rotation off, fails without
    /// a verdict. A skipped attempt counts against this cap like a refusal that was received.
    pub fn max_rotations(mut self, n: u32) -> Self {
        self.max_rotations = n;
        self
    }
    /// Builds the pool. Infallible: an empty pool is valid; duplicate lineages
    /// only emit a `tracing::warn!` (diversity never blocks the run).
    pub fn build(self) -> FallbackPool {
        let mut seen = BTreeSet::new();
        for c in &self.candidates {
            if !seen.insert(c.lineage.clone()) {
                tracing::warn!(
                    lineage = c.lineage.as_str(),
                    "duplicate lineage in fallback pool (redundant, not fatal)"
                );
            }
        }
        FallbackPool {
            candidates: self.candidates,
            max_rotations: self.max_rotations,
        }
    }
}

/// Run-wide rotation configuration assembled by the builder: the trio's declared
/// primary lineages (+ any declared primary probes) and the shared fallback pool.
/// `None` on the orchestrator means rotation is disabled (2.0.x behavior).
pub(crate) struct RotationConfig {
    pub(crate) primary_lineages: BTreeMap<AgentName, Lineage>,
    pub(crate) primary_probes: BTreeMap<AgentName, Arc<dyn ProviderProbe>>,
    pub(crate) pool: FallbackPool,
    /// When set, a candidate whose context window cannot be measured is REJECTED
    /// by the window pre-filter. Default `false` (unknown windows are
    /// eligible — the definitive probe decides later).
    pub(crate) strict_context_guard: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Completion;

    /// Extracts the source text of a single item declaration (e.g.
    /// `"enum RotationKind"`) from a file's full source: from any attribute
    /// lines immediately above the declaration line, through the declaration's
    /// matching closing brace.
    ///
    /// Used only by text-based tests that need to assert something the type
    /// system cannot observe from *inside* the defining crate — e.g. that an
    /// enum carries `#[non_exhaustive]`, whose only effect is on a
    /// **downstream** crate's exhaustive `match`.
    ///
    /// # Panics
    /// Panics if `needle` is not found in `src`, or if the declaration's
    /// opening brace has no matching close. This is deliberate: a search that
    /// finds nothing must NEVER fall back to the whole file or an empty
    /// string, either of which would let a caller's `.contains(..)` assertion
    /// pass without having found the declaration it claims to check.
    fn extract_item(src: &str, needle: &str) -> String {
        let lines: Vec<&str> = src.lines().collect();
        let decl_idx = lines
            .iter()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("extract_item: `{needle}` not found in source"));

        let mut start_idx = decl_idx;
        while start_idx > 0 && lines[start_idx - 1].trim_start().starts_with('#') {
            start_idx -= 1;
        }

        let mut depth: i32 = 0;
        let mut seen_open = false;
        let mut end_idx = None;
        for (offset, line) in lines[decl_idx..].iter().enumerate() {
            for ch in line.chars() {
                match ch {
                    '{' => {
                        depth += 1;
                        seen_open = true;
                    }
                    '}' => depth -= 1,
                    _ => {}
                }
            }
            if seen_open && depth == 0 {
                end_idx = Some(decl_idx + offset);
                break;
            }
        }
        let end_idx = end_idx
            .unwrap_or_else(|| panic!("extract_item: `{needle}` has no matching closing brace"));

        lines[start_idx..=end_idx].join("\n")
    }

    #[test]
    fn test_lineage_equality_and_display() {
        assert_eq!(Lineage::new("alibaba"), Lineage::from("alibaba"));
        assert_ne!(Lineage::new("alibaba"), Lineage::new("moonshot"));
        assert_eq!(format!("{}", Lineage::new("glm")), "glm");
        assert_eq!(Lineage::new("glm").as_str(), "glm");
    }

    #[test]
    fn test_lineage_from_static_is_borrowed_zero_alloc() {
        // A &'static str constructs a Borrowed Cow (no heap alloc).
        let l = Lineage::from("alibaba");
        assert!(matches!(l.0, std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn test_lineage_from_owned_string_is_owned() {
        let s = String::from("run-time");
        assert!(matches!(Lineage::from(s).0, std::borrow::Cow::Owned(_)));
    }

    #[test]
    fn test_lineage_ord_for_btree_keys() {
        use std::collections::BTreeSet;
        let mut s = BTreeSet::new();
        s.insert(Lineage::new("b"));
        s.insert(Lineage::new("a"));
        assert_eq!(s.iter().next().unwrap().as_str(), "a"); // Ord works
    }

    #[test]
    fn test_lineage_new_trims_whitespace() {
        // Constructors normalize.
        assert_eq!(Lineage::new(" alibaba ").as_str(), "alibaba");
        assert_eq!(Lineage::from("  glm\t").as_str(), "glm");
        assert_eq!(
            Lineage::from(String::from("\n moonshot ")).as_str(),
            "moonshot"
        );
        // A trimmed &'static str stays Borrowed (zero-alloc preserved).
        assert!(matches!(
            Lineage::new(" alibaba ").0,
            std::borrow::Cow::Borrowed(_)
        ));
        // Empty / all-whitespace trims to "" — a VALID Lineage value here; rejected at build.
        assert_eq!(Lineage::new("   ").as_str(), "");
    }

    // ---- RotationPolicy::next_model (4 pure conditions) ----

    fn pool(pairs: &[(&'static str, &str)]) -> Vec<Candidate> {
        pairs
            .iter()
            .enumerate()
            .map(|(i, (lin, m))| Candidate {
                provider_ix: i,
                lineage: Lineage::from(*lin),
                model: m.to_string(),
                endpoint: None,
                output_ceiling: None,
            })
            .collect()
    }
    fn out_cand(model: &str, lineage: &str, ceiling: Option<u32>) -> Candidate {
        Candidate {
            provider_ix: 0,
            lineage: Lineage::new(lineage.to_string()),
            model: model.into(),
            endpoint: None,
            output_ceiling: ceiling,
        }
    }
    fn out_caps(model: &str, window: Option<usize>) -> BTreeMap<String, ModelCapability> {
        BTreeMap::from([(
            model.to_string(),
            ModelCapability {
                window,
                digest: None,
            },
        )])
    }
    fn out_policy(
        c: Candidate,
        window: Option<usize>,
        strict: bool,
        min: usize,
        out: Option<u32>,
    ) -> RotationPolicy {
        let model = c.model.clone();
        RotationPolicy::new(vec![c], 2, out_caps(&model, window), strict, min, out)
    }
    fn out_pick(p: &RotationPolicy) -> Option<String> {
        let none = BTreeSet::new();
        p.next_model(
            &none,
            &RunWideExclusions::new(&none, &BTreeSet::new(), &BTreeSet::new()),
            &none,
            &BTreeSet::new(),
            &BTreeMap::new(),
            0,
        )
        .map(|c| c.model.clone())
    }

    #[test]
    fn counting_output_refuses_a_window_that_fits_the_input_but_not_input_plus_cap() {
        let p = out_policy(
            out_cand("x", "l", None),
            Some(20_000),
            true,
            5_000,
            Some(16_384),
        );
        assert_eq!(out_pick(&p), None);
    }

    #[test]
    fn counting_output_admits_a_window_exactly_equal_to_input_plus_cap() {
        let p = out_policy(
            out_cand("x", "l", None),
            Some(21_384),
            true,
            5_000,
            Some(16_384),
        );
        assert_eq!(out_pick(&p).as_deref(), Some("x"));
    }

    #[test]
    fn the_effective_cap_uses_the_candidate_ceiling_not_max_tokens() {
        // max_tokens 65 536 would need 70 536; the ceiling of 8 192 makes the need 13 192.
        let p = out_policy(
            out_cand("x", "l", Some(8_192)),
            Some(13_192),
            true,
            5_000,
            Some(65_536),
        );
        assert_eq!(out_pick(&p).as_deref(), Some("x"));
    }

    // The other direction: a ceiling ABOVE max_tokens leaves the cap at max_tokens. A rule that
    // took the ceiling alone would need 5 000 + 65 536 and refuse a window that fits 13 192.
    #[test]
    fn a_ceiling_above_max_tokens_leaves_the_cap_at_max_tokens() {
        let p = out_policy(
            out_cand("x", "l", Some(65_536)),
            Some(13_192),
            true,
            5_000,
            Some(8_192),
        );
        assert_eq!(out_pick(&p).as_deref(), Some("x"));
        let tight = out_policy(
            out_cand("x", "l", Some(65_536)),
            Some(13_191),
            true,
            5_000,
            Some(8_192),
        );
        assert_eq!(out_pick(&tight), None);
    }

    #[test]
    fn without_counting_output_the_window_condition_is_the_4_2_0_one() {
        for (window, strict, admitted) in [
            (Some(5_000), false, true),
            (Some(4_999), false, false),
            (None, false, true),
            (None, true, false),
            (Some(20_000), true, true),
        ] {
            let p = out_policy(out_cand("x", "l", None), window, strict, 5_000, None);
            assert_eq!(
                out_pick(&p).is_some(),
                admitted,
                "window {window:?} strict {strict}"
            );
        }
    }

    #[test]
    fn an_unmeasured_window_under_counting_keeps_the_strict_rule() {
        assert_eq!(
            out_pick(&out_policy(
                out_cand("x", "l", None),
                None,
                true,
                5_000,
                Some(16_384)
            )),
            None
        );
    }

    #[test]
    fn a_huge_cap_does_not_overflow_the_need() {
        assert_eq!(
            window_need(usize::MAX - 1, Some(u32::MAX), None),
            usize::MAX
        );
    }

    fn empty() -> BTreeSet<Lineage> {
        BTreeSet::new()
    }
    fn empty_s() -> BTreeSet<String> {
        BTreeSet::new()
    }
    fn empty_wr() -> BTreeMap<String, &'static str> {
        BTreeMap::new()
    }

    #[test]
    fn test_next_model_returns_first_eligible_in_declared_order() {
        let p = RotationPolicy::for_tests_no_probe(pool(&[("a", "ma"), ("b", "mb")]), 5);
        assert_eq!(
            p.next_model(
                &empty(),
                &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                &empty(),
                &empty_s(),
                &empty_wr(),
                0
            )
            .unwrap()
            .lineage
            .as_str(),
            "a"
        );
    }

    #[test]
    fn test_next_model_skips_in_play_failed_runfailed_used_and_windowrejected() {
        let p = RotationPolicy::for_tests_no_probe(
            pool(&[("a", "ma"), ("b", "mb"), ("c", "mc"), ("d", "md")]),
            5,
        );
        let in_play: BTreeSet<_> = [Lineage::from("a")].into();
        let failed: BTreeSet<_> = [Lineage::from("b")].into();
        let runf: BTreeSet<_> = [Lineage::from("c")].into();
        // a in_play, b mage-failed, c run-failed → first eligible = d
        assert_eq!(
            p.next_model(
                &failed,
                &RunWideExclusions::new(&runf, &BTreeSet::new(), &BTreeSet::new()),
                &in_play,
                &empty_s(),
                &empty_wr(),
                0
            )
            .unwrap()
            .lineage
            .as_str(),
            "d"
        );
        // 'md' in digest_collisions (cond #5) → d skipped → None (the loop can terminate)
        let wr: BTreeMap<String, &'static str> = [("md".to_string(), "digest_collision")].into();
        assert!(
            p.next_model(
                &failed,
                &RunWideExclusions::new(&runf, &BTreeSet::new(), &BTreeSet::new()),
                &in_play,
                &empty_s(),
                &wr,
                0
            )
            .is_none()
        );
        // 'md' in used → None
        let used2: BTreeSet<_> = ["md".to_string()].into();
        assert!(
            p.next_model(
                &failed,
                &RunWideExclusions::new(&runf, &BTreeSet::new(), &BTreeSet::new()),
                &in_play,
                &used2,
                &empty_wr(),
                0
            )
            .is_none()
        );
    }

    #[test]
    fn test_max_rotations_gate() {
        let p = RotationPolicy::for_tests_no_probe(pool(&[("a", "ma")]), 2);
        assert!(
            p.next_model(
                &empty(),
                &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                &empty(),
                &empty_s(),
                &empty_wr(),
                2
            )
            .is_none()
        ); // done==max
        assert!(
            p.next_model(
                &empty(),
                &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                &empty(),
                &empty_s(),
                &empty_wr(),
                1
            )
            .is_some()
        );
        let p0 = RotationPolicy::for_tests_no_probe(pool(&[("a", "ma")]), 0); // 0 disables
        assert!(
            p0.next_model(
                &empty(),
                &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                &empty(),
                &empty_s(),
                &empty_wr(),
                0
            )
            .is_none()
        );
    }

    #[test]
    fn test_empty_pool_and_all_ineligible_return_none() {
        assert!(
            RotationPolicy::for_tests_no_probe(vec![], 3)
                .next_model(
                    &empty(),
                    &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                    &empty(),
                    &empty_s(),
                    &empty_wr(),
                    0
                )
                .is_none()
        );
    }

    #[test]
    fn test_next_model_is_deterministic() {
        let p = RotationPolicy::for_tests_no_probe(pool(&[("a", "ma"), ("b", "mb")]), 5);
        let a = p
            .next_model(
                &empty(),
                &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                &empty(),
                &empty_s(),
                &empty_wr(),
                0,
            )
            .unwrap()
            .lineage
            .clone();
        let b = p
            .next_model(
                &empty(),
                &RunWideExclusions::new(&empty(), &BTreeSet::new(), &BTreeSet::new()),
                &empty(),
                &empty_s(),
                &empty_wr(),
                0,
            )
            .unwrap()
            .lineage
            .clone();
        assert_eq!(a, b);
    }

    // ---- Account refusal: the registry condemns the endpoint, never a lineage ----

    #[tokio::test]
    async fn an_account_refusal_condemns_the_endpoint_and_never_a_lineage() {
        use crate::provider::CredentialFingerprint;
        let r = LineageRegistry::new(BTreeMap::new());
        r.register_account_refusal(EndpointId::new("https", "a.example", 443, None))
            .await;
        assert!(r.run_failed_lineages().await.is_empty());
        assert!(r.connection_failed_lineages().await.is_empty());
        assert!(!r.endpoint_down_signalled().await);
        assert!(
            r.is_endpoint_refused(&EndpointId::new("HTTPS", "A.EXAMPLE", 443, None))
                .await
        );
        assert!(
            !r.is_endpoint_refused(&EndpointId::new(
                "https",
                "a.example",
                443,
                CredentialFingerprint::of(&[b"other-key"])
            ))
            .await
        );
    }

    // The per-seat record answers "which refusals did a seat WITHOUT a
    // verdict see" at any moment, whatever order the seats are absorbed in. A seat leaves the answer only once it
    // produces a verdict.
    #[tokio::test]
    async fn a_refusal_counts_until_its_seat_produces_a_verdict() {
        let a = EndpointId::new("https", "a.example", 443, None);
        let b = EndpointId::new("https", "b.example", 443, None);
        let r = LineageRegistry::new(BTreeMap::new());
        r.note_seat_refusal(AgentName::Caspar, a.clone()).await;
        r.note_seat_refusal(AgentName::Melchior, b.clone()).await;
        assert_eq!(
            r.refused_by_seats_without_verdict(&BTreeSet::new()).await,
            BTreeSet::from([a.clone(), b.clone()])
        );
        assert_eq!(
            r.refused_by_seats_without_verdict(&BTreeSet::from([AgentName::Caspar]))
                .await,
            BTreeSet::from([b])
        );
        assert!(
            r.refused_by_seats_without_verdict(&BTreeSet::from([
                AgentName::Caspar,
                AgentName::Melchior
            ]))
            .await
            .is_empty()
        );
        // Noting a refusal never condemns a lineage nor the endpoint by itself: that is `register_account_refusal`.
        assert!(!r.is_endpoint_refused(&a).await);
    }

    // ---- LineageRegistry (state, in_play, latch, release) ----

    use std::sync::Arc;

    fn ae(lin: &'static str, model: &str) -> ActiveEntry {
        ActiveEntry {
            lineage: Lineage::from(lin),
            model: model.into(),
        }
    }
    fn reg() -> Arc<LineageRegistry> {
        let init: BTreeMap<_, _> = [
            (AgentName::Melchior, ae("a", "ma")),
            (AgentName::Balthasar, ae("b", "mb")),
            (AgentName::Caspar, ae("c", "mc")),
        ]
        .into();
        Arc::new(LineageRegistry::new(init))
    }

    #[tokio::test]
    async fn test_in_play_excludes_self() {
        let r = reg();
        let ip = r.lineages_in_play(AgentName::Melchior).await;
        assert!(!ip.contains(&Lineage::from("a"))); // self excluded
        assert!(ip.contains(&Lineage::from("b")) && ip.contains(&Lineage::from("c")));
    }

    #[tokio::test]
    async fn test_register_transport_condemns_run_wide() {
        let r = reg();
        let _ = r
            .register_transport_failure(Lineage::from("a"), false)
            .await;
        assert!(r.run_failed_lineages().await.contains(&Lineage::from("a")));
    }

    #[tokio::test]
    async fn test_endpoint_down_latch_exactly_one_true_concurrent() {
        let r = reg();
        // Two DISTINCT connection lineages failing concurrently → exactly ONE true.
        let (r1, r2) = (r.clone(), r.clone());
        let h1 = tokio::spawn(async move {
            r1.register_transport_failure(Lineage::from("a"), true)
                .await
        });
        let h2 = tokio::spawn(async move {
            r2.register_transport_failure(Lineage::from("b"), true)
                .await
        });
        let trues = [h1.await.unwrap(), h2.await.unwrap()]
            .iter()
            .filter(|b| **b)
            .count();
        assert_eq!(trues, 1, "latch must fire exactly once at threshold");
    }

    #[tokio::test]
    async fn test_5xx_does_not_count_toward_endpoint_down() {
        let r = reg();
        // connection=false (5xx/timeout) → condemns but NEVER returns true
        assert!(
            !r.register_transport_failure(Lineage::from("a"), false)
                .await
        );
        assert!(
            !r.register_transport_failure(Lineage::from("b"), false)
                .await
        );
    }

    #[tokio::test]
    async fn test_release_is_idempotent() {
        let r = reg();
        r.release(AgentName::Melchior).await;
        r.release(AgentName::Melchior).await; // no panic, no error
        assert!(
            !r.lineages_in_play(AgentName::Balthasar)
                .await
                .contains(&Lineage::from("a"))
        );
    }

    // ---- claim_next + AgentSlotGuard ----

    fn state(configured: &str) -> AgentRotationState {
        AgentRotationState::new(configured.into())
    }
    fn policy() -> RotationPolicy {
        RotationPolicy::for_tests_no_probe(pool(&[("d", "md"), ("e", "me")]), 3)
    }

    #[tokio::test]
    async fn test_claim_next_reserves_and_replaces_active() {
        let r = reg();
        let p = policy();
        let mut s = state("mc");
        let c = r.claim_next(AgentName::Caspar, &p, &mut s).await.unwrap();
        assert_eq!(c.lineage.as_str(), "d");
        assert!(
            r.lineages_in_play(AgentName::Melchior)
                .await
                .contains(&Lineage::from("d"))
        );
    }

    #[tokio::test]
    async fn test_claim_next_none_leaves_registry_intact() {
        let init: BTreeMap<_, _> = [(AgentName::Caspar, ae("d", "md"))].into();
        let r = Arc::new(LineageRegistry::new(init));
        let p = RotationPolicy::for_tests_no_probe(pool(&[("d", "md")]), 3);
        let mut s = state("md");
        assert!(
            r.claim_next(AgentName::Melchior, &p, &mut s)
                .await
                .is_none()
        );
        // Registry intact: Caspar still holds "d". Query with a DIFFERENT exclude
        // (Melchior) so Caspar's lineage is visible (`in_play` excludes its argument).
        assert!(
            r.lineages_in_play(AgentName::Melchior)
                .await
                .contains(&Lineage::from("d"))
        ); // intact
    }

    #[tokio::test]
    async fn test_two_mages_same_free_lineage_exactly_one_reserves() {
        let init: BTreeMap<_, _> = [(AgentName::Melchior, ae("x", "mx"))].into();
        let r = Arc::new(LineageRegistry::new(init));
        let mk = || RotationPolicy::for_tests_no_probe(pool(&[("d", "md")]), 3);
        let (r1, r2) = (r.clone(), r.clone());
        let h1 = tokio::spawn(async move {
            let mut s = state("b");
            r1.claim_next(AgentName::Balthasar, &mk(), &mut s)
                .await
                .map(|c| c.lineage)
        });
        let h2 = tokio::spawn(async move {
            let mut s = state("c");
            r2.claim_next(AgentName::Caspar, &mk(), &mut s)
                .await
                .map(|c| c.lineage)
        });
        let got: Vec<_> = [h1.await.unwrap(), h2.await.unwrap()]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(
            got.len(),
            1,
            "exactly one mage reserves the single free lineage"
        );
    }

    #[tokio::test]
    async fn test_concurrent_claims_never_double_reserve_stress() {
        // 200× two-mage concurrent claim over TWO free lineages; distinct, no deadlock.
        for _ in 0..200 {
            let init: BTreeMap<_, _> = [(AgentName::Melchior, ae("x", "mx"))].into();
            let r = Arc::new(LineageRegistry::new(init));
            let mk = || RotationPolicy::for_tests_no_probe(pool(&[("d", "md"), ("e", "me")]), 3);
            let (r1, r2) = (r.clone(), r.clone());
            let h1 = tokio::spawn(async move {
                let mut s = state("b");
                r1.claim_next(AgentName::Balthasar, &mk(), &mut s)
                    .await
                    .map(|c| c.lineage)
            });
            let h2 = tokio::spawn(async move {
                let mut s = state("c");
                r2.claim_next(AgentName::Caspar, &mk(), &mut s)
                    .await
                    .map(|c| c.lineage)
            });
            let got: Vec<_> = [h1.await.unwrap(), h2.await.unwrap()]
                .into_iter()
                .flatten()
                .collect();
            assert_eq!(got.len(), 2, "both reserve (two free lineages)");
            assert_ne!(
                got[0], got[1],
                "concurrent claims must NEVER double-reserve the same lineage"
            );
        }
    }

    #[tokio::test]
    async fn test_slot_guard_releases_on_drop_unless_succeeded() {
        let r = reg();
        {
            let mut g = AgentSlotGuard::new(r.clone(), AgentName::Melchior);
            g.mark_succeeded();
        } // drop with succeeded → NOT released
        assert!(
            r.lineages_in_play(AgentName::Balthasar)
                .await
                .contains(&Lineage::from("a"))
        );
        {
            let _g = AgentSlotGuard::new(r.clone(), AgentName::Melchior);
        } // drop without success → released
        assert!(
            !r.lineages_in_play(AgentName::Balthasar)
                .await
                .contains(&Lineage::from("a"))
        );
    }

    #[tokio::test]
    async fn test_slot_guard_releases_on_cancellation() {
        // Cancellation cleanup, deterministic sync via oneshot READY.
        let r = reg();
        let r2 = r.clone();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            let _g = AgentSlotGuard::new(r2, AgentName::Melchior); // never mark_succeeded
            let _ = ready_tx.send(());
            std::future::pending::<()>().await; // park until aborted (guard still held)
        });
        ready_rx
            .await
            .expect("task must reach the park point with the guard held");
        handle.abort();
        let _ = handle.await;
        assert!(
            !r.lineages_in_play(AgentName::Balthasar)
                .await
                .contains(&Lineage::from("a")),
            "cancellation must release the slot via the guard's Drop"
        );
    }

    #[tokio::test]
    async fn test_slot_guard_contended_drop_releases_via_spawn() {
        // CONTENDED Drop: hold the lock while the guard drops → detached-spawn path.
        let r = reg();
        let held = r.lock.lock().await; // hold the mutex → guard.try_lock() fails
        {
            let _g = AgentSlotGuard::new(r.clone(), AgentName::Melchior);
        } // drop under contention → schedules a detached release task
        drop(held);
        let mut released = false;
        for _ in 0..100 {
            if !r
                .lineages_in_play(AgentName::Balthasar)
                .await
                .contains(&Lineage::from("a"))
            {
                released = true;
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(
            released,
            "contended Drop must release the slot via the detached spawn once the lock frees"
        );
    }

    #[tokio::test]
    async fn test_slot_guard_mark_released_suppresses_drop() {
        // `mark_released` signals the slot was already released explicitly → Drop skips.
        let r = reg();
        {
            let mut g = AgentSlotGuard::new(r.clone(), AgentName::Melchior);
            g.mark_released();
        } // drop is a no-op (released) — we did NOT actually release here, so "a" stays in play
        assert!(
            r.lineages_in_play(AgentName::Balthasar)
                .await
                .contains(&Lineage::from("a"))
        );
    }

    // ---- FallbackPool builder ----

    use crate::error::ProviderError;
    use crate::provider::{CompletionConfig, LlmProvider};

    struct MockProvider {
        name: String,
        model: String,
        resp: String,
    }
    impl MockProvider {
        fn new(name: &str, model: &str, resp: &str) -> Self {
            Self {
                name: name.into(),
                model: model.into(),
                resp: resp.into(),
            }
        }
    }
    #[async_trait::async_trait]
    impl LlmProvider for MockProvider {
        async fn complete(
            &self,
            _s: &str,
            _u: &str,
            _c: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            Ok(Completion::new(self.resp.clone()))
        }
        fn name(&self) -> &str {
            &self.name
        }
        fn model(&self) -> &str {
            &self.model
        }
    }

    /// A mock that is BOTH an `LlmProvider` and a `ProviderProbe`.
    struct MockProbe {
        model: String,
    }
    impl MockProbe {
        fn new(model: &str) -> Self {
            Self {
                model: model.into(),
            }
        }
    }
    #[async_trait::async_trait]
    impl LlmProvider for MockProbe {
        async fn complete(
            &self,
            _s: &str,
            _u: &str,
            _c: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            Ok(Completion::new(String::new()))
        }
        fn name(&self) -> &str {
            "mock-probe"
        }
        fn model(&self) -> &str {
            &self.model
        }
    }
    #[async_trait::async_trait]
    impl ProviderProbe for MockProbe {
        async fn window(&self) -> Result<Option<usize>, ProviderError> {
            Ok(Some(200_000))
        }
        async fn digest(&self) -> Result<Option<String>, ProviderError> {
            Ok(Some(format!("sha:{}", self.model)))
        }
    }

    #[test]
    fn test_empty_pool_is_valid_and_keeps_max_rotations() {
        let p = FallbackPool::builder().max_rotations(0).build();
        assert_eq!(p.len(), 0);
        assert!(p.is_empty());
        assert_eq!(p.max_rotations(), 0);
    }

    #[test]
    fn test_push_probing_stores_both_views() {
        let mp = Arc::new(MockProbe::new("m1"));
        let pool = FallbackPool::builder()
            .push_probing(mp, Lineage::new("ollama"))
            .build();
        assert!(pool.candidate(0).probe.is_some()); // probe view stored
        assert_eq!(pool.candidate(0).provider.model(), "m1"); // llm view usable
    }

    #[test]
    fn test_push_without_probe_has_none() {
        let pool = FallbackPool::builder()
            .push(
                Arc::new(MockProvider::new("c", "m1", "r")),
                Lineage::new("cloud"),
            )
            .build();
        assert!(pool.candidate(0).probe.is_none());
    }

    #[test]
    fn test_push_with_probe_accepts_a_provider_that_cannot_probe() {
        let provider: Arc<dyn LlmProvider> = Arc::new(MockProvider::new("c", "m1", "r"));
        let probe: Arc<dyn ProviderProbe> = Arc::new(MockProbe::new("m1"));
        let pool = FallbackPool::builder()
            .push_with_probe(provider, Lineage::new("cloud"), probe)
            .build();
        assert!(pool.candidate(0).probe.is_some()); // the whole point: probe declared apart
        assert_eq!(pool.candidate(0).provider.model(), "m1"); // llm view stays usable
        assert_eq!(pool.candidate(0).lineage, Lineage::new("cloud")); // lineage survives
        assert_eq!(pool.len(), 1);
    }

    #[tokio::test]
    async fn test_push_with_probe_matches_push_probing_for_the_same_object() {
        let pool_a = FallbackPool::builder()
            .push_probing(Arc::new(MockProbe::new("m1")), Lineage::new("ollama"))
            .build();

        let both = Arc::new(MockProbe::new("m1"));
        let provider: Arc<dyn LlmProvider> = both.clone();
        let probe: Arc<dyn ProviderProbe> = both;
        let pool_b = FallbackPool::builder()
            .push_with_probe(provider, Lineage::new("ollama"), probe)
            .build();

        assert_eq!(
            pool_a.candidate(0).provider.model(),
            pool_b.candidate(0).provider.model()
        );
        assert_eq!(pool_a.candidate(0).lineage, pool_b.candidate(0).lineage);

        // Asking the stored probe what it ANSWERS, not merely whether one is present: a
        // delegation that stored the wrong probe would still be `Some`, so presence alone
        // cannot tell the two doors apart. The digest is model-derived here, so equal
        // answers mean both doors kept the probe that belongs to this candidate.
        let a = pool_a.candidate(0).probe.as_ref().expect("probe stored");
        let b = pool_b.candidate(0).probe.as_ref().expect("probe stored");
        let da = a.digest().await.expect("mock never errors");
        let db = b.digest().await.expect("mock never errors");
        assert_eq!(da, db);
        assert_eq!(da.as_deref(), Some("sha:m1"));
    }

    #[test]
    fn test_push_with_probe_mixes_with_plain_push_in_declared_order() {
        let provider: Arc<dyn LlmProvider> = Arc::new(MockProvider::new("c", "m1", "r"));
        let probe: Arc<dyn ProviderProbe> = Arc::new(MockProbe::new("m1"));
        let pool = FallbackPool::builder()
            .push_with_probe(provider, Lineage::new("cloud"), probe)
            .push(
                Arc::new(MockProvider::new("c2", "m2", "r")),
                Lineage::new("other"),
            )
            .build();
        assert_eq!(pool.len(), 2);
        assert!(pool.candidate(0).probe.is_some()); // decoupled candidate keeps its probe
        assert!(pool.candidate(1).probe.is_none()); // plain candidate stays probeless
        assert_eq!(pool.candidate(0).provider.model(), "m1");
        assert_eq!(pool.candidate(1).provider.model(), "m2"); // declared order preserved
    }

    #[test]
    fn test_duplicate_lineage_warns_but_builds() {
        // duplicate lineage → build still succeeds (a WARNING only). Assert len=2.
        let pool = FallbackPool::builder()
            .push(
                Arc::new(MockProvider::new("a", "m1", "r")),
                Lineage::new("dup"),
            )
            .push(
                Arc::new(MockProvider::new("b", "m2", "r")),
                Lineage::new("dup"),
            )
            .build();
        assert_eq!(pool.len(), 2);
    }

    #[test]
    fn test_to_candidates_resolves_ix_and_model() {
        let pool = FallbackPool::builder()
            .push(
                Arc::new(MockProvider::new("a", "ma", "r")),
                Lineage::new("x"),
            )
            .push(
                Arc::new(MockProvider::new("b", "mb", "r")),
                Lineage::new("y"),
            )
            .build();
        assert_eq!(pool.candidates().len(), 2);
        let cands = pool.to_candidates();
        assert_eq!(cands[0].provider_ix, 0);
        assert_eq!(cands[0].model, "ma");
        assert_eq!(cands[0].lineage.as_str(), "x");
        assert_eq!(cands[1].provider_ix, 1);
        assert_eq!(cands[1].model, "mb");
    }

    // ---- telemetry types ----

    #[test]
    fn test_rotation_kind_display() {
        assert_eq!(RotationKind::Transport.to_string(), "transport");
        assert_eq!(RotationKind::Schema.to_string(), "schema");
        assert_eq!(RotationKind::Timeout.to_string(), "timeout");
        assert_eq!(
            RotationKind::OversizedResponse.to_string(),
            "oversized_response"
        );
        assert_eq!(
            RotationKind::ExternalFailure.to_string(),
            "external_failure"
        );
        assert_eq!(
            RotationKind::EmptyCompletion.to_string(),
            "empty_completion"
        );
        assert_eq!(
            RotationKind::ResponseContract.to_string(),
            "response_contract"
        );
    }

    // ---- RotationKind's per-cause variants ----

    #[test]
    fn the_enum_becomes_non_exhaustive_so_the_next_cause_needs_no_further_major() {
        // The same move 2.0.0 made for ProviderError. Today RotationKind is
        // pub, in the prelude and NOT non_exhaustive, so a new variant breaks every
        // consumer's exhaustive match — which is precisely why 3.1.0 had to smuggle
        // the distinction into a `detail` string.
        let src = include_str!("rotation.rs");
        let decl = extract_item(src, "enum RotationKind");
        assert!(decl.contains("#[non_exhaustive]"));
    }

    #[test]
    fn the_invalid_config_rotation_kind_is_mage_local_and_serializes_snake_case() {
        let kind = RotationKind::InvalidConfig;
        assert!(kind.is_mage_local());
        assert_eq!(kind.scope(), CondemnationScope::Mage);
        assert_eq!(kind.to_string(), "invalid_config");
        assert_eq!(
            serde_json::to_string(&kind).expect("serializes"),
            "\"invalid_config\""
        );
    }

    #[test]
    fn each_cause_has_its_own_variant_instead_of_riding_a_detail_prefix() {
        // This test deliberately does NOT use `is_mage_local()`, which has tests of its
        // own below. What it pins is the VARIANTS, proved by an EXHAUSTIVE match with no
        // `_ =>`: if someone collapsed
        // two causes into one, or added one without deciding its consequence, this
        // stops compiling. Same property `provider_err_outcome` keeps, same reason.
        let all = [
            RotationKind::Transport,
            RotationKind::Timeout,
            RotationKind::AccountRefused,
            RotationKind::Schema,
            RotationKind::OversizedResponse,
            RotationKind::ExternalFailure,
            RotationKind::EmptyCompletion,
            RotationKind::ResponseContract,
            RotationKind::ContextLengthExceeded,
            RotationKind::InvalidConfig,
        ];
        assert_eq!(
            all.len(),
            10,
            "TEN causes: family 1 is mage-local too, an account refusal is its own, and so are a \
             context-length rejection and a configuration error"
        );
        for k in all {
            match k {
                RotationKind::Transport | RotationKind::Timeout | RotationKind::AccountRefused => {}
                RotationKind::ContextLengthExceeded => {}
                RotationKind::InvalidConfig => {}
                RotationKind::Schema
                | RotationKind::OversizedResponse
                | RotationKind::ExternalFailure
                | RotationKind::EmptyCompletion
                | RotationKind::ResponseContract => {}
            }
        }
    }

    #[test]
    fn rotation_kind_serializes_to_snake_case_for_every_variant() {
        // Pins the wire form of EVERY variant — including the three that predate
        // the typed per-cause variants — as exact strings. The array is local, so a new
        // variant must be added here by hand; the length check below ties it to the
        // exhaustive list in `each_cause_has_its_own_variant_instead_of_riding_a_detail_prefix`. This is what guarantees a
        // future `rename_all` change cannot silently alter an existing variant's
        // serialized form: `lowercase` and `snake_case` agree on
        // Transport/Schema/Timeout (single words) and diverge only on the
        // multi-word variants added here.
        let cases = [
            (RotationKind::Transport, "\"transport\""),
            (RotationKind::Timeout, "\"timeout\""),
            (RotationKind::AccountRefused, "\"account_refused\""),
            (RotationKind::Schema, "\"schema\""),
            (RotationKind::OversizedResponse, "\"oversized_response\""),
            (RotationKind::ExternalFailure, "\"external_failure\""),
            (RotationKind::EmptyCompletion, "\"empty_completion\""),
            (RotationKind::ResponseContract, "\"response_contract\""),
            (
                RotationKind::ContextLengthExceeded,
                "\"context_length_exceeded\"",
            ),
            (RotationKind::InvalidConfig, "\"invalid_config\""),
        ];
        assert_eq!(cases.len(), 10, "one row per RotationKind variant");
        for (kind, expected) in cases {
            assert_eq!(serde_json::to_string(&kind).unwrap(), expected);
        }
    }

    // ---- is_mage_local() ----

    #[test]
    fn the_consumer_does_not_have_to_memorise_which_variant_is_which() {
        // Without the accessor, a non_exhaustive enum forces every consumer to write
        // a catch-all — and a catch-all is exactly where a future mage-local cause
        // gets silently counted as run-wide, which is the bug being fixed.
        //
        // BOTH directions, not just one: an accessor hardcoded to `true` (or
        // `false`) for everything would pass a one-sided test.
        for k in [
            RotationKind::OversizedResponse,
            RotationKind::ExternalFailure,
            RotationKind::EmptyCompletion,
            RotationKind::ResponseContract,
            RotationKind::Schema,
            RotationKind::InvalidConfig,
        ] {
            assert!(k.is_mage_local());
        }
        // The run-wide causes are proved EXPLICITLY, not by omission.
        for k in [
            RotationKind::Transport,
            RotationKind::Timeout,
            RotationKind::AccountRefused,
            RotationKind::ContextLengthExceeded,
        ] {
            assert!(
                !k.is_mage_local(),
                "{k:?} means the run was condemned; confusing it is the defect this axis fixes"
            );
        }
    }

    #[test]
    fn account_refused_is_not_mage_local_and_renders_snake_case() {
        assert!(!RotationKind::AccountRefused.is_mage_local());
        assert_eq!(RotationKind::AccountRefused.to_string(), "account_refused");
        assert_eq!(
            serde_json::to_string(&RotationKind::AccountRefused).unwrap(),
            "\"account_refused\""
        );
    }

    // The scope is a closed list, one entry per variant,
    // written out by hand so a reclassification cannot pass by agreeing with itself.
    // The table is an EXHAUSTIVE match, not an array plus an assertion on its
    // own length: inside the defining crate `#[non_exhaustive]` does not apply, so a ninth variant is E0004 here until
    // someone writes its expected scope and its row number. `ALL_KINDS` is checked against the row numbers, so a
    // variant left out of the iteration is red too.
    // That last guarantee holds only under one convention, which whoever adds a variant keeps in the same
    // change: row numbers are contiguous from 0, one per variant, and `SCOPE_ROWS` equals the number of
    // variants. A new variant gets row `SCOPE_ROWS`, `SCOPE_ROWS` goes up by one, and the variant joins
    // `ALL_KINDS` (the `[_; SCOPE_ROWS]` length then forces the entry). Giving it row 8
    // while leaving `SCOPE_ROWS` at 8 and `ALL_KINDS` untouched keeps this test green with the new scope unchecked.
    const SCOPE_ROWS: usize = 10;
    fn expected_scope(kind: &RotationKind) -> (usize, CondemnationScope) {
        match kind {
            RotationKind::Transport => (0, CondemnationScope::Lineage),
            RotationKind::Timeout => (1, CondemnationScope::Lineage),
            RotationKind::AccountRefused => (2, CondemnationScope::Endpoint),
            RotationKind::Schema => (3, CondemnationScope::Mage),
            RotationKind::OversizedResponse => (4, CondemnationScope::Mage),
            RotationKind::ExternalFailure => (5, CondemnationScope::Mage),
            RotationKind::EmptyCompletion => (6, CondemnationScope::Mage),
            RotationKind::ResponseContract => (7, CondemnationScope::Mage),
            RotationKind::ContextLengthExceeded => (8, CondemnationScope::Model),
            RotationKind::InvalidConfig => (9, CondemnationScope::Mage),
        }
    }
    const ALL_KINDS: [RotationKind; SCOPE_ROWS] = [
        RotationKind::Transport,
        RotationKind::Timeout,
        RotationKind::AccountRefused,
        RotationKind::Schema,
        RotationKind::OversizedResponse,
        RotationKind::ExternalFailure,
        RotationKind::EmptyCompletion,
        RotationKind::ResponseContract,
        RotationKind::ContextLengthExceeded,
        RotationKind::InvalidConfig,
    ];

    #[test]
    fn every_rotation_kind_names_its_condemnation_scope() {
        let rows: std::collections::BTreeSet<usize> =
            ALL_KINDS.iter().map(|k| expected_scope(k).0).collect();
        assert_eq!(
            rows,
            (0..SCOPE_ROWS).collect(),
            "ALL_KINDS must list every variant exactly once"
        );
        for kind in ALL_KINDS {
            let (_, scope) = expected_scope(&kind);
            assert_eq!(
                kind.scope(),
                scope,
                "{kind} must condemn at {scope:?} scope"
            );
        }
    }

    #[test]
    fn is_mage_local_is_exactly_the_mage_scope() {
        for kind in ALL_KINDS {
            assert_eq!(
                kind.is_mage_local(),
                kind.scope() == CondemnationScope::Mage,
                "{kind}"
            );
        }
    }

    #[tokio::test]
    async fn excluding_a_model_condemns_neither_its_lineage_nor_its_endpoint() {
        let reg = LineageRegistry::new(BTreeMap::new());
        let key = ModelKey {
            endpoint: Some(EndpointId::new("https", "a.example", 443, None)),
            model: "big".into(),
        };
        reg.exclude_model(key.clone()).await;
        assert!(reg.is_model_excluded(&key).await);
        assert!(
            !reg.is_endpoint_refused(key.endpoint.as_ref().unwrap())
                .await
        );
        assert!(reg.run_failed_lineages().await.is_empty());
        assert!(reg.connection_failed_lineages().await.is_empty());
        let other_endpoint = ModelKey {
            endpoint: Some(EndpointId::new("https", "b.example", 443, None)),
            ..key
        };
        assert!(
            !reg.is_model_excluded(&other_endpoint).await,
            "same tag, other endpoint"
        );
    }

    #[test]
    fn an_account_refusal_is_not_read_as_a_lost_lineage() {
        assert_ne!(
            RotationKind::AccountRefused.scope(),
            CondemnationScope::Lineage
        );
        assert_ne!(RotationKind::Transport.scope(), CondemnationScope::Endpoint);
    }

    #[test]
    fn test_agent_rotation_serializes_with_chain() {
        let ar = AgentRotation {
            model_configured: "mc".into(),
            model_used: "mc".into(),
            chain: vec![],
            ran_unmeasured: false,
        };
        let j = serde_json::to_string(&ar).unwrap();
        assert!(j.contains("model_used") && j.contains("chain"));
    }

    #[test]
    fn test_state_to_rotation_preserves_empty_chain() {
        // Panicked/first-try agent → present, chain-empty record.
        let s = state("deepseek");
        let ar = s.to_rotation();
        assert_eq!(ar.model_configured, "deepseek");
        assert_eq!(ar.model_used, "deepseek");
        assert!(ar.chain.is_empty());
    }

    #[test]
    fn test_rotation_event_new_sanitizes_detail() {
        // A zero-width char in `detail` is stripped by clean_title.
        let ev = RotationEvent::new(
            Lineage::from("a"),
            Lineage::from("b"),
            "mb".into(),
            RotationKind::Transport,
            "http\u{200B}503".into(),
        );
        assert_eq!(ev.detail(), "http503");
    }

    #[test]
    fn test_rotation_event_new_truncates_long_detail() {
        // A 10 000-char detail comes out at or below the bound, on a char boundary (no panic).
        let long = "x".repeat(10_000);
        let ev = RotationEvent::new(
            Lineage::from("a"),
            Lineage::from("b"),
            "mb".into(),
            RotationKind::Transport,
            long,
        );
        assert!(ev.detail().chars().count() <= MAX_ROTATION_DETAIL_CHARS);
    }

    // ---- run_preflight (concurrent, timeout, fail-open) ----

    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A probe whose calls always error — exercises the fail-open degradation.
    struct FailingProbe;
    #[async_trait::async_trait]
    impl ProviderProbe for FailingProbe {
        async fn window(&self) -> Result<Option<usize>, ProviderError> {
            Err(ProviderError::Network {
                message: "down".into(),
            })
        }
        async fn digest(&self) -> Result<Option<String>, ProviderError> {
            Err(ProviderError::Network {
                message: "down".into(),
            })
        }
    }

    /// A probe that records the maximum number of concurrently in-flight probes
    /// via a shared counter + a rendezvous barrier (deterministic, no timing).
    struct OverlapProbe {
        inflight: Arc<AtomicUsize>,
        max_overlap: Arc<AtomicUsize>,
        barrier: Arc<tokio::sync::Barrier>,
    }
    #[async_trait::async_trait]
    impl ProviderProbe for OverlapProbe {
        async fn window(&self) -> Result<Option<usize>, ProviderError> {
            let cur = self.inflight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_overlap.fetch_max(cur, Ordering::SeqCst);
            self.barrier.wait().await; // all probes rendezvous → guaranteed overlap
            self.inflight.fetch_sub(1, Ordering::SeqCst);
            Ok(Some(8000))
        }
        async fn digest(&self) -> Result<Option<String>, ProviderError> {
            Ok(Some("d".into()))
        }
    }

    #[tokio::test]
    async fn test_preflight_builds_capabilities_from_probes() {
        let probe: Arc<dyn ProviderProbe> = Arc::new(MockProbe::new("m1"));
        let caps = run_preflight(vec![("m1".to_string(), probe)]).await;
        let c = caps.get("m1").expect("m1 capability present");
        assert_eq!(c.window, Some(200_000));
        assert_eq!(c.digest.as_deref(), Some("sha:m1"));
    }

    #[tokio::test]
    async fn test_probe_failure_yields_none_and_does_not_abort() {
        // A probe error degrades to unmeasured (None/None); preflight returns.
        let probe: Arc<dyn ProviderProbe> = Arc::new(FailingProbe);
        let caps = run_preflight(vec![("bad".to_string(), probe)]).await;
        let c = caps
            .get("bad")
            .expect("entry present even on probe failure");
        assert_eq!(c.window, None);
        assert_eq!(c.digest, None);
    }

    /// A probe whose `window` panics: `ProviderProbe` is public, so a consumer's probe can.
    struct PanickingProbe;
    #[async_trait::async_trait]
    impl ProviderProbe for PanickingProbe {
        async fn window(&self) -> Result<Option<usize>, ProviderError> {
            panic!("probe panic")
        }
        async fn digest(&self) -> Result<Option<String>, ProviderError> {
            Ok(Some("d".into()))
        }
    }

    #[tokio::test]
    async fn a_panicking_probe_is_unmeasured_in_series_and_in_parallel() {
        for concurrency in [SERIAL_PREFLIGHT_CONCURRENCY, MAX_PREFLIGHT_CONCURRENCY] {
            let caps = run_preflight_within(
                vec![
                    (
                        "boom".to_string(),
                        Arc::new(PanickingProbe) as Arc<dyn ProviderProbe>,
                    ),
                    (
                        "ok".to_string(),
                        Arc::new(MockProbe::new("ok")) as Arc<dyn ProviderProbe>,
                    ),
                ],
                DEFAULT_PREFLIGHT_TIMEOUT,
                concurrency,
            )
            .await;
            assert!(
                caps.get("boom")
                    .is_none_or(|c| c.window.is_none() && c.digest.is_none()),
                "a panicking probe must leave its model unmeasured (concurrency {concurrency})"
            );
            assert_eq!(
                caps.get("ok").and_then(|c| c.window),
                Some(200_000),
                "the probe after the panic must still be measured (concurrency {concurrency})"
            );
        }
    }

    #[tokio::test]
    async fn test_probes_run_concurrently_via_overlap_counter() {
        // Overlap-counter, NOT wall-clock (CI-stable): two probes rendezvous at a
        // barrier, so both are in-flight at once → observed overlap >= 2.
        let inflight = Arc::new(AtomicUsize::new(0));
        let max_overlap = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let mk = |m: &str| -> (String, Arc<dyn ProviderProbe>) {
            (
                m.to_string(),
                Arc::new(OverlapProbe {
                    inflight: Arc::clone(&inflight),
                    max_overlap: Arc::clone(&max_overlap),
                    barrier: Arc::clone(&barrier),
                }) as Arc<dyn ProviderProbe>,
            )
        };
        let _ = run_preflight(vec![mk("m1"), mk("m2")]).await;
        assert!(
            max_overlap.load(Ordering::SeqCst) >= 2,
            "preflight must run probes concurrently (observed overlap >= 2)"
        );
    }

    // ---- window pre-filter + fail-open digest check ----

    /// The window floor the filter compares against.
    ///
    /// Module level, not inside a test: all three half-kept-probe tests read it, and a `const` in a
    /// function body is visible only there. Any value the measured window clears will do —
    /// what these tests assert is whether the candidate gets filtered, not the threshold.
    const MIN: usize = 1;

    /// The target's key. `run_preflight` returns a map indexed BY MODEL, not positionally.
    const MODEL: &str = "m1";

    /// A probe whose two halves answer after a settable delay.
    ///
    /// `test_support::MockProbe` fixes window and digest by constructor and has **no
    /// delay**, which is precisely the variable these tests are about: the defect is that a slow
    /// `digest()` used to discard an already-returned `window()`.
    struct InstrumentedProbe {
        window_after: Duration,
        digest_after: Duration,
    }

    impl InstrumentedProbe {
        fn new() -> Self {
            Self {
                window_after: Duration::ZERO,
                digest_after: Duration::ZERO,
            }
        }
        fn window_after(mut self, d: Duration) -> Self {
            self.window_after = d;
            self
        }
        fn digest_after(mut self, d: Duration) -> Self {
            self.digest_after = d;
            self
        }
        fn into_arc(self) -> Arc<dyn ProviderProbe> {
            Arc::new(self)
        }
    }

    #[async_trait::async_trait]
    impl ProviderProbe for InstrumentedProbe {
        async fn window(&self) -> Result<Option<usize>, ProviderError> {
            tokio::time::sleep(self.window_after).await;
            Ok(Some(4096))
        }
        async fn digest(&self) -> Result<Option<String>, ProviderError> {
            tokio::time::sleep(self.digest_after).await;
            Ok(Some("d".repeat(64)))
        }
    }

    /// A measurement already paid for survives its sibling's timeout.
    ///
    /// The two calls used to sit inside ONE `timeout`, and its `Err` arm threw both away:
    /// a slow `/api/tags` left the entry wholly unmeasured even though `window()` had
    /// answered in milliseconds. With the strict guard that filters the candidate out, so a
    /// slow tags endpoint silently disabled rotation for candidates whose window HAD been
    /// measured.
    #[tokio::test]
    async fn the_preflight_keeps_what_it_did_measure() {
        let probe = InstrumentedProbe::new()
            .window_after(Duration::from_millis(10))
            .digest_after(Duration::from_secs(60))
            .into_arc();

        let caps = run_preflight_within(
            vec![(MODEL.to_string(), probe)],
            Duration::from_secs(1),
            MAX_PREFLIGHT_CONCURRENCY,
        )
        .await;

        let cap = &caps[MODEL];
        assert!(
            cap.window.is_some(),
            "a paid measurement must survive its sibling's timeout"
        );
        assert!(cap.digest.is_none());
        assert!(
            window_ok(cap.window, MIN, true),
            "and under the strict guard the candidate must NOT be filtered out"
        );
    }

    /// The symmetric direction, and it is not ceremony.
    ///
    /// With only the test above, "a paid measurement survives" is demonstrated for `window`
    /// and ASSUMED for `digest`: an implementation that kept the window and threw the
    /// digest away passes it green. This is the mutation rule applied to the DATA — pick
    /// the least favourable case, which here is the one its sibling does not look at.
    #[tokio::test]
    async fn the_preflight_keeps_the_other_half_too() {
        let probe = InstrumentedProbe::new()
            .window_after(Duration::from_secs(60))
            .digest_after(Duration::from_millis(10))
            .into_arc();

        let caps = run_preflight_within(
            vec![(MODEL.to_string(), probe)],
            Duration::from_secs(1),
            MAX_PREFLIGHT_CONCURRENCY,
        )
        .await;

        let cap = &caps[MODEL];
        assert!(
            cap.digest.is_some(),
            "the paid measurement is the digest this time"
        );
        assert!(cap.window.is_none());

        // And HERE the candidate IS filtered out, which is the opposite of its sibling and
        // is correct: `window_ok(None, _, true)` is false by design. Asserted so nobody
        // "fixes" that asymmetry believing it an oversight — the probe keeps what was measured,
        // it does not promise that what survived is enough to pass the filter.
        assert!(
            !window_ok(cap.window, MIN, true),
            "an unmeasured window is still filtered out; the fix keeps data, it does not admit \
             candidates"
        );
    }

    /// An absurd budget does not panic.
    ///
    /// `Instant + Duration` panics on overflow, and `Duration::MAX` is the value a boundary
    /// test passes — so the shorter spelling turns a nonsensical configuration into a crash
    /// instead of a degradation. `checked_add` falls back to now, which expires the
    /// preflight immediately: unmeasured, which is the safe direction.
    #[tokio::test]
    async fn an_absurd_preflight_budget_does_not_panic() {
        let probe = InstrumentedProbe::new().into_arc();
        let caps = run_preflight_within(
            vec![(MODEL.to_string(), probe)],
            Duration::MAX,
            MAX_PREFLIGHT_CONCURRENCY,
        )
        .await;
        assert!(caps.contains_key(MODEL), "it answers rather than panicking");
    }

    // ---- Serial preflight: pacing, order, per-probe deadline ----

    use crate::orchestrator::EventLog; // re-exported; the test module stays private
    use std::sync::Mutex;

    /// Counts probe calls in flight and remembers the peak.
    #[derive(Default)]
    struct GaugeForTest {
        now: AtomicUsize,
        max: AtomicUsize,
    }

    impl GaugeForTest {
        fn enter(&self) {
            let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
            self.max.fetch_max(n, Ordering::SeqCst);
        }
        fn leave(&self) {
            self.now.fetch_sub(1, Ordering::SeqCst);
        }
        fn max(&self) -> usize {
            self.max.load(Ordering::SeqCst)
        }
    }

    /// A probe that logs each half when it starts and holds it for a short while.
    struct RecordingProbe {
        model: String,
        log: Arc<Mutex<Vec<String>>>,
        gauge: Arc<GaugeForTest>,
    }

    impl RecordingProbe {
        fn new(model: &str, log: &Arc<Mutex<Vec<String>>>, gauge: &Arc<GaugeForTest>) -> Arc<Self> {
            Arc::new(Self {
                model: model.to_string(),
                log: Arc::clone(log),
                gauge: Arc::clone(gauge),
            })
        }

        async fn half(&self, half: &str) {
            self.log
                .lock()
                .unwrap()
                .push(format!("{half}:{}", self.model));
            self.gauge.enter();
            tokio::time::sleep(Duration::from_millis(25)).await;
            self.gauge.leave();
        }
    }

    #[async_trait::async_trait]
    impl ProviderProbe for RecordingProbe {
        async fn window(&self) -> Result<Option<usize>, ProviderError> {
            self.half("window").await;
            Ok(Some(4096))
        }
        async fn digest(&self) -> Result<Option<String>, ProviderError> {
            self.half("digest").await;
            Ok(Some("d".repeat(64)))
        }
    }

    /// The probe targets, the shared start log and the in-flight gauge.
    type RecordedProbes = (
        Vec<(String, Arc<dyn ProviderProbe>)>,
        Arc<Mutex<Vec<String>>>,
        Arc<GaugeForTest>,
    );

    fn recording_probes(models: &[&str]) -> RecordedProbes {
        let log = Arc::new(Mutex::new(Vec::new()));
        let gauge = Arc::new(GaugeForTest::default());
        let probes = models
            .iter()
            .map(|m| {
                (
                    m.to_string(),
                    RecordingProbe::new(m, &log, &gauge) as Arc<dyn ProviderProbe>,
                )
            })
            .collect();
        (probes, log, gauge)
    }

    #[tokio::test(start_paused = true)]
    async fn a_concurrency_of_one_runs_one_probe_call_at_a_time_in_the_given_order() {
        let (probes, log, gauge) = recording_probes(&["a", "b", "c"]);
        let caps = run_preflight_within(probes, Duration::from_secs(5), 1).await;
        assert_eq!(caps.len(), 3);
        assert_eq!(gauge.max(), 1);
        assert_eq!(
            *log.lock().unwrap(),
            [
                "window:a", "digest:a", "window:b", "digest:b", "window:c", "digest:c"
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_zero_concurrency_preflight_still_probes_every_target() {
        let (probes, _log, _gauge) = recording_probes(&["a"]);
        let caps = tokio::time::timeout(
            Duration::from_secs(5),
            run_preflight_within(probes, Duration::from_secs(5), 0),
        )
        .await
        .expect("a zero concurrency must not deadlock");
        assert_eq!(caps.len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_default_concurrency_keeps_probes_concurrent() {
        let (probes, _log, gauge) = recording_probes(&["a", "b", "c", "d"]);
        run_preflight_within(probes, Duration::from_secs(5), MAX_PREFLIGHT_CONCURRENCY).await;
        assert!(
            gauge.max() >= 2,
            "4.2.0 ran probes concurrently and parallel mode must still"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn in_series_a_window_that_answered_survives_a_digest_that_timed_out() {
        let probe = InstrumentedProbe::new()
            .window_after(Duration::from_millis(10))
            .digest_after(Duration::from_secs(60))
            .into_arc();
        let caps =
            run_preflight_within(vec![(MODEL.to_string(), probe)], Duration::from_secs(1), 1).await;
        assert!(
            caps[MODEL].window.is_some(),
            "the paid half survives in series too"
        );
        assert!(caps[MODEL].digest.is_none());
    }

    /// The cost accepted for serial probing, pinned so nobody reads it as a regression: in
    /// series a window that consumes the whole deadline leaves the digest no time to run.
    #[tokio::test(start_paused = true)]
    async fn in_series_a_window_that_eats_the_deadline_leaves_the_digest_unmeasured() {
        let probe = InstrumentedProbe::new()
            .window_after(Duration::from_secs(60))
            .digest_after(Duration::from_millis(10))
            .into_arc();
        let caps =
            run_preflight_within(vec![(MODEL.to_string(), probe)], Duration::from_secs(1), 1).await;
        assert!(caps[MODEL].window.is_none());
        assert!(
            caps[MODEL].digest.is_none(),
            "the digest shares the one deadline and never got its turn"
        );
    }

    // `set_default` installs a thread-local subscriber: these tests only see events because
    // `start_paused` already forces the current-thread runtime. Do not switch them to
    // `multi_thread`.

    const STARVED: &str = "window probe used the whole preflight deadline";

    fn starved_lines(log: &EventLog) -> Vec<String> {
        log.lines()
            .into_iter()
            .filter(|l| l.contains(STARVED))
            .collect()
    }

    #[tokio::test(start_paused = true)]
    async fn in_series_a_digest_starved_by_its_window_is_warned_by_name() {
        let log = EventLog::default();
        let _guard = tracing::subscriber::set_default(log.clone());
        let probe = InstrumentedProbe::new()
            .window_after(Duration::from_secs(60))
            .into_arc();
        let caps = run_preflight_within(
            vec![("m-slow".to_string(), probe)],
            Duration::from_secs(1),
            1,
        )
        .await;
        assert!(
            caps["m-slow"].digest.is_none(),
            "the digest never got its turn"
        );
        let lines = starved_lines(&log);
        assert_eq!(
            lines.len(),
            1,
            "one warning per starved probe: {:?}",
            log.lines()
        );
        assert!(
            lines[0].starts_with("WARN") && lines[0].contains("m-slow"),
            "{lines:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_digest_that_ran_is_not_warned_as_starved() {
        let log = EventLog::default();
        let _guard = tracing::subscriber::set_default(log.clone());
        // In series, the window answers and the digest STARTS but runs out the deadline: it
        // ran, it was not starved.
        let late_digest = InstrumentedProbe::new()
            .window_after(Duration::from_millis(10))
            .digest_after(Duration::from_secs(60))
            .into_arc();
        let caps = run_preflight_within(
            vec![("m-late".to_string(), late_digest)],
            Duration::from_secs(1),
            1,
        )
        .await;
        assert!(caps["m-late"].digest.is_none(), "the digest did time out");
        // In parallel the halves run together: a hung window takes nothing from the digest.
        let hung_window = InstrumentedProbe::new()
            .window_after(Duration::from_secs(60))
            .into_arc();
        run_preflight_within(
            vec![("m-hung".to_string(), hung_window)],
            Duration::from_secs(1),
            MAX_PREFLIGHT_CONCURRENCY,
        )
        .await;
        assert!(starved_lines(&log).is_empty(), "{:?}", log.lines());
    }

    /// In series each probe gets its own deadline: a probe whose window eats its whole
    /// budget takes nothing from the next one, which still measures both halves and is not
    /// warned as starved. A single deadline for the whole preflight would starve every later
    /// probe.
    #[tokio::test(start_paused = true)]
    async fn in_series_each_probe_gets_its_own_deadline() {
        let log = EventLog::default();
        let _guard = tracing::subscriber::set_default(log.clone());
        let slow = InstrumentedProbe::new()
            .window_after(Duration::from_secs(60))
            .into_arc();
        let fast = InstrumentedProbe::new()
            .window_after(Duration::from_millis(10))
            .digest_after(Duration::from_millis(10))
            .into_arc();
        let probes = vec![("m-slow".to_string(), slow), ("m-fast".to_string(), fast)];
        let caps = run_preflight_within(probes, Duration::from_secs(1), 1).await;
        assert!(
            caps["m-slow"].window.is_none(),
            "the slow window ran out its own deadline"
        );
        assert!(
            caps["m-fast"].window.is_some(),
            "the next probe got a fresh deadline for its window"
        );
        assert!(caps["m-fast"].digest.is_some(), "and for its digest");
        let lines = starved_lines(&log);
        assert_eq!(
            lines.len(),
            1,
            "only the slow probe is starved: {:?}",
            log.lines()
        );
        assert!(
            lines[0].contains("m-slow") && !lines[0].contains("m-fast"),
            "{lines:?}"
        );
    }

    /// A candidate whose digest is absent ROTATES; it is not discarded.
    ///
    /// The two tests above assert on `window_ok`, a PURE predicate: they prove the window
    /// filter admits the candidate, not that rotation claims it. Between the predicate and
    /// the outcome sits the digest verify, the only fail-closed direction in this
    /// subsystem, and that is what this covers. An absent digest is an UNRESOLVABLE digest,
    /// which the fail-open digest check trusts by the declared lineage — the crate's existing
    /// decision, said out loud here so the half-kept probe does not reinvent it.
    #[tokio::test]
    async fn a_candidate_with_a_measured_window_and_no_digest_still_rotates() {
        let caps: BTreeMap<String, ModelCapability> =
            [("md".to_string(), cap_with_window(Some(4096), None))].into();
        let p = policy_with_caps(&[("d", "md")], caps, true, MIN);
        let r = reg();
        let mut st = state("mc");

        let claimed = r
            .claim_next(AgentName::Caspar, &p, &mut st)
            .await
            .expect("a measured window with an unresolvable digest is eligible");
        assert_eq!(claimed.model, "md");
        assert_eq!(claimed.lineage.as_str(), "d");
    }

    /// A capability with BOTH halves settable.
    ///
    /// `cap` fixed `window: None` with no parameter, so "measured window" was impossible to
    /// build and the third half-kept-probe test could not state its own precondition. It is a
    /// SIBLING rather than a widened `cap`: `cap` has five positional callers in this module, and
    /// adding a parameter breaks all five for nothing.
    fn cap_with_window(window: Option<usize>, digest: Option<&str>) -> ModelCapability {
        ModelCapability {
            window,
            digest: digest.map(String::from),
        }
    }
    fn cap(digest: Option<&str>) -> ModelCapability {
        cap_with_window(None, digest)
    }

    /// A policy that actually CARRIES capabilities, plus the guard and the window floor.
    ///
    /// `policy()` goes through `for_tests_no_probe`, which hardcodes an empty capability
    /// map, so a `caps` built beside it never reaches the filter — the value would sit
    /// there dead, and under `-D warnings` an unused binding is a build error. Without
    /// this, a test claiming to exercise a measured window passes for another reason
    /// entirely: an empty map admits by default.
    fn policy_with_caps(
        cand: &[(&'static str, &str)],
        caps: BTreeMap<String, ModelCapability>,
        strict: bool,
        min_window: usize,
    ) -> RotationPolicy {
        RotationPolicy::new(pool(cand), 3, caps, strict, min_window, None)
    }
    fn caps_map(pairs: &[(&str, Option<&str>)]) -> BTreeMap<String, ModelCapability> {
        pairs
            .iter()
            .map(|(m, d)| (m.to_string(), cap(*d)))
            .collect()
    }

    /// Registry with ONE active mage (Melchior), a policy carrying `caps`, and a
    /// fresh Caspar state — Caspar is the mage rotating.
    fn digest_case(
        active_model: &str,
        active_digest: Option<&str>,
        cand: &[(&'static str, &str)],
        caps: Vec<(&str, Option<&str>)>,
    ) -> (Arc<LineageRegistry>, RotationPolicy, AgentRotationState) {
        let init: BTreeMap<_, _> = [(
            AgentName::Melchior,
            ActiveEntry {
                lineage: Lineage::from("mel-lin"),
                model: active_model.into(),
            },
        )]
        .into();
        let mut cm = caps_map(&caps);
        cm.insert(active_model.to_string(), cap(active_digest));
        let policy = RotationPolicy::new(pool(cand), 3, cm, false, 0, None);
        (Arc::new(LineageRegistry::new(init)), policy, state("cas"))
    }

    /// Registry with TWO active mages (Melchior, Balthasar) — for the dynamic digest
    /// re-evaluation test.
    fn digest_case_two_active(
        mel: &str,
        mel_d: Option<&str>,
        bal: &str,
        bal_d: Option<&str>,
        cand: &[(&'static str, &str)],
        caps: Vec<(&str, Option<&str>)>,
    ) -> (Arc<LineageRegistry>, RotationPolicy, AgentRotationState) {
        let init: BTreeMap<_, _> = [
            (
                AgentName::Melchior,
                ActiveEntry {
                    lineage: Lineage::from("mel-lin"),
                    model: mel.into(),
                },
            ),
            (
                AgentName::Balthasar,
                ActiveEntry {
                    lineage: Lineage::from("bal-lin"),
                    model: bal.into(),
                },
            ),
        ]
        .into();
        let mut cm = caps_map(&caps);
        cm.insert(mel.to_string(), cap(mel_d));
        cm.insert(bal.to_string(), cap(bal_d));
        let policy = RotationPolicy::new(pool(cand), 3, cm, false, 0, None);
        (Arc::new(LineageRegistry::new(init)), policy, state("cas"))
    }

    /// Registry where the CALLING agent (Caspar) is itself active with `self_digest`
    /// — for the calling-agent exclusion test.
    fn digest_case_self(
        self_digest: &str,
        cand: &[(&'static str, &str)],
        caps: Vec<(&str, Option<&str>)>,
    ) -> (Arc<LineageRegistry>, RotationPolicy, AgentRotationState) {
        let self_model = "cas-self";
        let init: BTreeMap<_, _> = [(
            AgentName::Caspar,
            ActiveEntry {
                lineage: Lineage::from("cas-lin"),
                model: self_model.into(),
            },
        )]
        .into();
        let mut cm = caps_map(&caps);
        cm.insert(self_model.to_string(), cap(Some(self_digest)));
        let policy = RotationPolicy::new(pool(cand), 3, cm, false, 0, None);
        (
            Arc::new(LineageRegistry::new(init)),
            policy,
            state("cas-other"),
        )
    }

    #[test]
    fn test_digest_collision_table_including_none() {
        assert_eq!(
            digest_collision(&[Some("a".into()), Some("b".into()), Some("a".into())]),
            Some((0, 2))
        );
        assert_eq!(digest_collision(&[None, None]), None); // None never collides
        assert_eq!(
            digest_collision(&[Some("a".into()), None, Some("b".into())]),
            None
        );
        assert_eq!(digest_collision(&[]), None);
        assert_eq!(
            digest_collision(&[Some("a".into()), Some("a".into())]),
            Some((0, 1))
        );
    }

    #[test]
    fn test_strict_guard_is_inert_when_guard_off_and_candidate_unmeasured() {
        let candidates = vec!["mageA".to_string()];
        let capabilities: BTreeMap<String, ModelCapability> = BTreeMap::new();
        let result = strict_guard_is_inert(false, &candidates, &capabilities);
        assert!(!result); // not strict: an unmeasured candidate is still admitted
    }

    #[test]
    fn test_strict_guard_is_inert_when_no_candidates_declared() {
        let candidates: Vec<String> = Vec::new();
        let capabilities: BTreeMap<String, ModelCapability> = BTreeMap::new();
        let result = strict_guard_is_inert(true, &candidates, &capabilities);
        assert!(!result); // empty pool is a configuration choice, not a silent failure
    }

    #[test]
    fn test_strict_guard_is_inert_when_one_candidate_has_a_measured_window() {
        let candidates = vec!["mageA".to_string(), "mageB".to_string()];
        let mut capabilities: BTreeMap<String, ModelCapability> = BTreeMap::new();
        capabilities.insert(
            "mageA".to_string(),
            ModelCapability {
                window: Some(200_000),
                digest: None,
            },
        );
        capabilities.insert(
            "mageB".to_string(),
            ModelCapability {
                window: None,
                digest: None,
            },
        );
        let result = strict_guard_is_inert(true, &candidates, &capabilities);
        assert!(!result); // at least one candidate can still be admitted
    }

    #[test]
    fn test_strict_guard_is_inert_when_no_candidate_was_ever_probed() {
        let candidates = vec!["mageA".to_string(), "mageB".to_string()];
        let capabilities: BTreeMap<String, ModelCapability> = BTreeMap::new();
        let result = strict_guard_is_inert(true, &candidates, &capabilities);
        assert!(result); // strict, and no candidate has an entry at all: the pool is dead
    }

    #[test]
    fn test_strict_guard_is_inert_when_all_candidates_probed_but_window_unmeasurable() {
        // Not redundant with the "never probed" case above: here every candidate IS
        // present in the capabilities map (a probe ran for each), but every probe
        // degraded fail-open to `window: None`. Presence in the map is not the same as
        // having a window — a naive `contains_key` check would call this admitted when
        // it is the same dead end as never having been probed at all.
        let candidates = vec!["mageA".to_string(), "mageB".to_string()];
        let mut capabilities: BTreeMap<String, ModelCapability> = BTreeMap::new();
        for m in &candidates {
            capabilities.insert(
                m.clone(),
                ModelCapability {
                    window: None,
                    digest: None,
                },
            );
        }
        let result = strict_guard_is_inert(true, &candidates, &capabilities);
        assert!(result); // measured-and-unmeasurable is the same dead end as never-probed
    }

    #[test]
    fn test_window_ok_rejects_too_small_and_unknown_eligible_unless_strict() {
        assert!(!window_ok(Some(100), 1000, false)); // too small
        assert!(window_ok(None, 1000, false)); // unknown → eligible (non-strict)
        assert!(!window_ok(None, 1000, true)); // unknown → rejected (strict)
        assert!(window_ok(Some(2000), 1000, true)); // big enough
    }

    #[tokio::test]
    async fn test_claim_next_rejects_proven_digest_collision_and_reproposes() {
        // A proven digest collision is rejected; the next unique candidate reserved.
        let (r, p, mut s) = digest_case(
            "mx",
            Some("sha:a"),
            &[("d", "md"), ("e", "me")],
            vec![("md", Some("sha:a")), ("me", Some("sha:b"))],
        );
        let got = r.claim_next(AgentName::Caspar, &p, &mut s).await.unwrap();
        assert_eq!(got.model, "me"); // d (proven collision) rejected, e reserved
        assert!(s.digest_collisions.contains_key("md"));
    }

    /// The inputs a test varies, with everything else at its neutral value.
    ///
    /// A helper rather than eight fields per call: a test that has to restate six
    /// irrelevant values buries the one it is about.
    fn inputs<'a>(
        seats: &'a BTreeMap<AgentName, ActiveEntry>,
        caps: &'a BTreeMap<String, ModelCapability>,
        candidates: &'a [FallbackCandidate],
        min_window_tokens: usize,
        strict_context_guard: bool,
    ) -> EligibilityInputs<'a> {
        EligibilityInputs {
            seats,
            progress: EMPTY_PROGRESS.get_or_init(BTreeMap::new),
            run_failed_lineages: EMPTY_LINEAGES.get_or_init(BTreeSet::new),
            capabilities: caps,
            candidates,
            // Two, the shipped default: zero would make every candidate ineligible
            // for the rotation budget and mask what each test is actually about.
            max_rotations: 2,
            min_window_tokens,
            strict_context_guard,
            output_cap: None,
        }
    }

    static EMPTY_PROGRESS: std::sync::OnceLock<BTreeMap<AgentName, SeatProgress>> =
        std::sync::OnceLock::new();
    static EMPTY_LINEAGES: std::sync::OnceLock<BTreeSet<Lineage>> = std::sync::OnceLock::new();

    fn seat(agent: AgentName, lineage: &str, model: &str) -> (AgentName, ActiveEntry) {
        (
            agent,
            ActiveEntry {
                lineage: Lineage::new(lineage.to_string()),
                model: model.to_string(),
            },
        )
    }

    fn cand(lineage: &str, model: &str) -> FallbackCandidate {
        FallbackCandidate {
            provider: Arc::new(MockProvider::new("p", model, "r")),
            lineage: Lineage::new(lineage.to_string()),
            probe: None,
        }
    }

    /// One seat (Melchior, lineage `"seat"`, model `"seat-model"`) against one candidate
    /// (model `"x"`, lineage `"l"`, the given ceiling) with the given measured window; returns
    /// the causes of the only row.
    fn snapshot_one_candidate(
        window: Option<usize>,
        strict: bool,
        min: usize,
        output_cap: Option<u32>,
        ceiling: Option<u32>,
    ) -> Vec<IneligibilityCause> {
        let seats: BTreeMap<AgentName, ActiveEntry> =
            [seat(AgentName::Melchior, "seat", "seat-model")].into();
        let provider = match ceiling {
            Some(c) => crate::test_support::ScriptProvider::with_ceiling("x", vec![], c),
            None => crate::test_support::ScriptProvider::new("x", vec![]),
        };
        let candidates = [FallbackCandidate {
            provider,
            lineage: Lineage::new("l"),
            probe: None,
        }];
        let caps = out_caps("x", window);
        let snap = pool_eligibility_snapshot(&EligibilityInputs {
            seats: &seats,
            progress: &BTreeMap::new(),
            run_failed_lineages: &BTreeSet::new(),
            capabilities: &caps,
            candidates: &candidates,
            max_rotations: 2,
            min_window_tokens: min,
            strict_context_guard: strict,
            output_cap,
        });
        snap[&AgentName::Melchior][0].causes.clone()
    }

    #[test]
    fn the_snapshot_names_window_below_input_plus_cap_with_its_three_numbers() {
        let rows = snapshot_one_candidate(Some(20_000), true, 5_000, Some(16_384), None);
        assert_eq!(
            rows,
            vec![IneligibilityCause::WindowBelowInputPlusCap {
                measured_window: 20_000,
                estimated_input: 5_000,
                effective_cap: 16_384,
            }]
        );
    }

    // The variant's `effective_cap` is the candidate's effective cap, which differs from the
    // run's `max_tokens` only when the candidate declares a smaller ceiling; the test above uses
    // no ceiling, so it cannot tell the two values apart.
    #[test]
    fn the_snapshot_reports_the_candidate_effective_cap_not_the_run_cap() {
        let rows = snapshot_one_candidate(Some(10_000), true, 5_000, Some(16_384), Some(8_192));
        assert_eq!(
            rows,
            vec![IneligibilityCause::WindowBelowInputPlusCap {
                measured_window: 10_000,
                estimated_input: 5_000,
                effective_cap: 8_192,
            }]
        );
    }

    // The ceiling above the run's cap: the reported cap is the run's, not the ceiling.
    #[test]
    fn the_snapshot_reports_the_run_cap_when_the_ceiling_is_higher() {
        let rows = snapshot_one_candidate(Some(10_000), true, 5_000, Some(8_192), Some(65_536));
        assert_eq!(
            rows,
            vec![IneligibilityCause::WindowBelowInputPlusCap {
                measured_window: 10_000,
                estimated_input: 5_000,
                effective_cap: 8_192,
            }]
        );
    }

    #[test]
    fn a_window_below_the_input_alone_keeps_its_own_cause_under_counting() {
        let rows = snapshot_one_candidate(Some(4_000), true, 5_000, Some(16_384), None);
        assert_eq!(
            rows,
            vec![IneligibilityCause::WindowBelowCoarseEstimate {
                measured_window: 4_000,
                estimated_need: 5_000,
            }]
        );
    }

    /// Filter and snapshot are two readings of one rule: over a table of inputs, a candidate is
    /// eligible to the filter exactly when the snapshot reports no cause for it. Every cause this
    /// table can produce is a window cause (one seat, one candidate, no digest, no lineage in
    /// play), so "no cause" and "no window cause" coincide here; a non-window cause showing up
    /// would flag a change outside this test's subject.
    #[test]
    fn the_snapshot_and_the_filter_agree_on_the_output_condition() {
        for window in [None, Some(4_000), Some(20_000), Some(21_384), Some(200_000)] {
            for ceiling in [None, Some(8_192), Some(65_536)] {
                for out in [None, Some(16_384)] {
                    let filter = out_pick(&out_policy(
                        out_cand("x", "l", ceiling),
                        window,
                        true,
                        5_000,
                        out,
                    ))
                    .is_some();
                    let causes = snapshot_one_candidate(window, true, 5_000, out, ceiling);
                    assert_eq!(
                        filter,
                        causes.is_empty(),
                        "w {window:?} ceil {ceiling:?} out {out:?}"
                    );
                }
            }
        }
    }

    /// It reports EVERY failing condition, not only the first.
    ///
    /// Being a recalculation and not a capture, it evaluates the conditions
    /// independently instead of short-circuiting. "First failure wins" is what a
    /// capture of the real filter would give, and it is what this must avoid: a
    /// candidate ruled out by condition #1 never evaluates the window one, so the
    /// consumer would be told an arbitrary member of several true reasons.
    #[test]
    fn it_reports_every_failing_condition_not_only_the_first() {
        let seats = [
            seat(AgentName::Caspar, "zhipu", "mc"),
            seat(AgentName::Melchior, "deepseek", "mm"),
        ]
        .into();
        // The candidate's lineage is held by Melchior AND its measured window is
        // below the coarse bound: two causes, both true.
        let caps = [(
            "md".to_string(),
            ModelCapability {
                window: Some(8_192),
                digest: None,
            },
        )]
        .into();
        let snap = pool_eligibility_snapshot(&inputs(
            &seats,
            &caps,
            &[cand("deepseek", "md")],
            16_000,
            true,
        ));
        let row = &snap[&AgentName::Caspar][0];
        assert_eq!(
            row.causes.len(),
            2,
            "the candidate fails the in-play condition AND the window one: {:?}",
            row.causes
        );
        assert!(
            row.causes
                .contains(&IneligibilityCause::LineageHeldByAnotherMage)
        );
        assert!(
            row.causes
                .iter()
                .any(|c| matches!(c, IneligibilityCause::WindowBelowCoarseEstimate { .. }))
        );
    }

    /// It covers seats that never rotated, which is strictly more than was asked.
    #[test]
    fn it_covers_seats_that_never_rotated() {
        let seats = [
            seat(AgentName::Caspar, "zhipu", "mc"),
            seat(AgentName::Melchior, "alibaba", "mm"),
        ]
        .into();
        let snap = pool_eligibility_snapshot(&inputs(
            &seats,
            &BTreeMap::new(),
            &[cand("deepseek", "md")],
            16_000,
            false,
        ));
        assert_eq!(
            snap.len(),
            2,
            "every seat is reported on, not only the ones that rotated"
        );
        assert_eq!(
            snap[&AgentName::Melchior].len(),
            1,
            "and its row carries the candidate it was measured against"
        );
        assert!(
            snap[&AgentName::Melchior][0].causes.is_empty(),
            "which for this seat is eligible: {:?}",
            snap[&AgentName::Melchior][0].causes
        );
    }

    /// A seat with NO candidates gets an EMPTY entry, never a missing one.
    ///
    /// Empty and absent mean different things, and absent means exactly one:
    /// the snapshot was not computed. It is the whole reason the outer loop runs
    /// over the SEATS and not over the candidates — iterating candidates would
    /// omit a seat with an empty pool, and that omission reads as "not computed".
    #[test]
    fn a_seat_with_no_candidates_gets_an_empty_entry_not_a_missing_one() {
        let seats = [seat(AgentName::Melchior, "alibaba", "mm")].into();
        let snap = pool_eligibility_snapshot(&inputs(&seats, &BTreeMap::new(), &[], 16_000, false));
        assert!(snap.contains_key(&AgentName::Melchior), "present");
        assert!(snap[&AgentName::Melchior].is_empty(), "and empty");
    }

    /// The three causes a mid-run caller produces, which the pre-dispatch call cannot.
    ///
    /// They exist because the function is pure and reads per-seat state through a
    /// parameter. Without this test they are three public variants that nothing in
    /// the crate constructs — a promise the code does not keep, which is the exact
    /// defect a field was renamed to close.
    #[test]
    fn a_caller_holding_real_seat_state_produces_the_three_mid_run_causes() {
        let seats = [seat(AgentName::Caspar, "zhipu", "mc")].into();
        let candidates = [cand("deepseek", "md")];
        let progress = [(
            AgentName::Caspar,
            SeatProgress {
                failed_lineages: [Lineage::new("deepseek")].into(),
                used_models: Some(["md".to_string()].into()),
                digest_collisions: ["md".to_string()].into(),
                rotations_done: 0,
            },
        )]
        .into();
        let snap = pool_eligibility_snapshot(&EligibilityInputs {
            seats: &seats,
            progress: &progress,
            run_failed_lineages: &BTreeSet::new(),
            capabilities: &BTreeMap::new(),
            candidates: &candidates,
            max_rotations: 2,
            min_window_tokens: 0,
            strict_context_guard: false,
            output_cap: None,
        });
        assert_eq!(
            snap[&AgentName::Caspar][0].causes,
            vec![
                IneligibilityCause::LineageFailedForThisMage,
                IneligibilityCause::ModelAlreadyUsedByThisMage,
                IneligibilityCause::DigestCollision,
            ],
            "all three, in filter order, and none of them by accident"
        );
    }

    /// A spent rotation budget makes every candidate ineligible, and says which.
    ///
    /// The gate the filter applies BEFORE its eight conditions. With a pool declared
    /// and the cap at zero, a snapshot that ignored it would report every candidate
    /// eligible for a run in which none can ever be claimed — an inert pool
    /// described as a healthy one.
    #[test]
    fn a_spent_rotation_budget_is_reported_rather_than_read_as_eligible() {
        let seats = [seat(AgentName::Caspar, "zhipu", "mc")].into();
        let candidates = [cand("deepseek", "md")];
        let snap = pool_eligibility_snapshot(&EligibilityInputs {
            seats: &seats,
            progress: &BTreeMap::new(),
            run_failed_lineages: &BTreeSet::new(),
            capabilities: &BTreeMap::new(),
            candidates: &candidates,
            max_rotations: 0,
            min_window_tokens: 0,
            strict_context_guard: false,
            output_cap: None,
        });
        assert_eq!(
            snap[&AgentName::Caspar][0].causes,
            vec![IneligibilityCause::RotationBudgetExhausted {
                rotations_done: 0,
                max_rotations: 0,
            }],
            "rotation disabled is a cause, not silence"
        );
    }

    /// An unmeasured candidate is told apart from a measured-but-small one.
    #[test]
    fn an_unmeasured_candidate_under_a_strict_guard_says_so() {
        let seats = [seat(AgentName::Caspar, "zhipu", "mc")].into();
        let snap = pool_eligibility_snapshot(&inputs(
            &seats,
            &BTreeMap::new(),
            &[cand("deepseek", "md")],
            16_000,
            true,
        ));
        assert_eq!(
            snap[&AgentName::Caspar][0].causes,
            vec![IneligibilityCause::WindowUnmeasuredUnderStrictGuard],
            "nothing was compared, so no size is reported"
        );
    }

    /// Every variant's WIRE FORM is pinned as an exact string, field names included.
    ///
    /// The enum carries `#[serde(rename_all = "snake_case")]` so it reads the same way
    /// as `RotationKind` beside it in the report. Nothing enforced that: delete the
    /// attribute or rename a variant and the whole gate stays green while a format
    /// that becomes immutable at the tag changes underneath. Its sibling has had this
    /// test for exactly that reason.
    ///
    /// **The struct variants round-trip**, because `rename_all` on the enum does not
    /// reach their FIELDS and nothing else covers them.
    ///
    /// **And the SET is pinned, not only the spellings.** The enum's header states a
    /// variant count in prose, and a tenth variant would leave that sentence stale
    /// with every string still correct — the drift that already went unnoticed once in
    /// this file. The exhaustive `match` makes it a compile error instead.
    ///
    /// It also subsumes the coarse-bound naming check this replaced, which asserted the
    /// same thing through a `Debug` string: `window_below_coarse_estimate` cannot
    /// survive a rename to anything that stops saying "coarse", and `WindowTooSmall`
    /// would claim a token count nobody performed.
    #[test]
    fn every_cause_pins_its_wire_form_including_the_struct_variant_fields() {
        let cases = [
            (
                IneligibilityCause::LineageHeldByAnotherMage,
                r#""lineage_held_by_another_mage""#,
            ),
            (
                IneligibilityCause::LineageFailedForThisMage,
                r#""lineage_failed_for_this_mage""#,
            ),
            (
                IneligibilityCause::LineageCondemnedRunWide,
                r#""lineage_condemned_run_wide""#,
            ),
            (
                IneligibilityCause::ModelAlreadyUsedByThisMage,
                r#""model_already_used_by_this_mage""#,
            ),
            (IneligibilityCause::DigestCollision, r#""digest_collision""#),
            (
                IneligibilityCause::WindowUnmeasuredUnderStrictGuard,
                r#""window_unmeasured_under_strict_guard""#,
            ),
        ];
        for (cause, expected) in cases {
            assert_eq!(serde_json::to_string(&cause).unwrap(), expected);
        }

        let budget = IneligibilityCause::RotationBudgetExhausted {
            rotations_done: 1,
            max_rotations: 2,
        };
        assert_eq!(
            serde_json::to_string(&budget).unwrap(),
            r#"{"rotation_budget_exhausted":{"rotations_done":1,"max_rotations":2}}"#
        );
        let window = IneligibilityCause::WindowBelowCoarseEstimate {
            measured_window: 8_192,
            estimated_need: 16_000,
        };
        assert_eq!(
            serde_json::to_string(&window).unwrap(),
            r#"{"window_below_coarse_estimate":{"measured_window":8192,"estimated_need":16000}}"#
        );
        let plus_cap = IneligibilityCause::WindowBelowInputPlusCap {
            measured_window: 20_000,
            estimated_input: 5_000,
            effective_cap: 16_384,
        };
        assert_eq!(
            serde_json::to_string(&plus_cap).unwrap(),
            r#"{"window_below_input_plus_cap":{"measured_window":20000,"estimated_input":5000,"effective_cap":16384}}"#
        );

        // And back, so a report this crate wrote still reads as what it wrote. The
        // struct variants are the ones that can drift asymmetrically, since
        // `rename_all` does not reach their fields.
        for cause in [budget.clone(), window.clone(), plus_cap.clone()] {
            let json = serde_json::to_string(&cause).unwrap();
            assert_eq!(
                serde_json::from_str::<IneligibilityCause>(&json).unwrap(),
                cause
            );
        }

        // THE SET, not only the spellings. The header of this enum asserts "eight
        // conditions, NINE variants" in prose, and pinning the strings does not pin
        // the count: a tenth variant would leave that sentence stale with every test
        // green, which is exactly the defect a previous review found in this file and
        // closed by correcting the number rather than fixing what let it drift.
        //
        // The exhaustive `match` with no `_ =>` is what makes it a COMPILE error: the
        // same property `provider_err_outcome` keeps, for the same reason. The sibling
        // `RotationKind` has both halves; this had only the first.
        let all = [
            IneligibilityCause::RotationBudgetExhausted {
                rotations_done: 0,
                max_rotations: 0,
            },
            IneligibilityCause::LineageHeldByAnotherMage,
            IneligibilityCause::LineageFailedForThisMage,
            IneligibilityCause::LineageCondemnedRunWide,
            IneligibilityCause::ModelAlreadyUsedByThisMage,
            IneligibilityCause::DigestCollision,
            IneligibilityCause::WindowBelowCoarseEstimate {
                measured_window: 0,
                estimated_need: 0,
            },
            IneligibilityCause::WindowUnmeasuredUnderStrictGuard,
            IneligibilityCause::WindowBelowInputPlusCap {
                measured_window: 0,
                estimated_input: 0,
                effective_cap: 0,
            },
        ];
        assert_eq!(all.len(), 9, "the count the enum's own header states");
        for cause in all {
            match cause {
                IneligibilityCause::RotationBudgetExhausted { .. }
                | IneligibilityCause::LineageHeldByAnotherMage
                | IneligibilityCause::LineageFailedForThisMage
                | IneligibilityCause::LineageCondemnedRunWide
                | IneligibilityCause::ModelAlreadyUsedByThisMage
                | IneligibilityCause::DigestCollision
                | IneligibilityCause::WindowBelowCoarseEstimate { .. }
                | IneligibilityCause::WindowUnmeasuredUnderStrictGuard
                | IneligibilityCause::WindowBelowInputPlusCap { .. } => {}
            }
        }
    }

    /// `record_digest_collision` writes into the map that is named after it.
    ///
    /// `window_rejected` promised a record of window rejections and its only
    /// `insert` in the whole crate wrote `"digest_collision"`; condition #6
    /// (`window_admits`) is evaluated inline in `next_model`'s `find` and its
    /// result is DISCARDED. The name stated an intention, and that gap cost a
    /// consumer a deferred requirement. No identifier in this subsystem may
    /// promise a record the code never writes.
    #[test]
    fn record_digest_collision_writes_into_the_collision_map() {
        let mut st = state("m0");
        st.record_digest_collision("m1");
        assert_eq!(st.digest_collisions.len(), 1);
        assert!(st.digest_collisions.contains_key("m1"));
    }

    #[tokio::test]
    async fn test_candidate_without_digest_is_accepted_trusting_lineage() {
        // An unverifiable candidate digest is trusted (fail-open), not rejected.
        let (r, p, mut s) = digest_case("mx", Some("sha:a"), &[("d", "md")], vec![("md", None)]);
        assert!(
            r.claim_next(AgentName::Caspar, &p, &mut s).await.is_some(),
            "an unverifiable candidate digest is trusted, not rejected"
        );
    }

    #[tokio::test]
    async fn test_active_unverifiable_digest_does_not_block_rotation() {
        // An ACTIVE mage's None digest must not block rotation.
        let (r, p, mut s) = digest_case("mx", None, &[("d", "md")], vec![("md", Some("sha:b"))]);
        assert!(
            r.claim_next(AgentName::Caspar, &p, &mut s).await.is_some(),
            "unverifiable ACTIVE digest is trusted; rotation proceeds"
        );
    }

    #[tokio::test]
    async fn test_digest_collisions_cleared_so_dynamic_r5a_reevaluated() {
        // d collides with Melchior (sha:x) in call 1 → e reserved. Melchior
        // departs, e spent → call 2 must RE-EVALUATE d (no longer colliding).
        let (r, p, mut s) = digest_case_two_active(
            "mm",
            Some("sha:x"),
            "mb",
            Some("sha:y"),
            &[("d", "md"), ("e", "me")],
            vec![("md", Some("sha:x")), ("me", Some("sha:e"))],
        );
        let first = r.claim_next(AgentName::Caspar, &p, &mut s).await.unwrap();
        assert_eq!(first.model, "me"); // d rejected (proven collision), e reserved
        r.release(AgentName::Melchior).await; // colliding mage departs
        s.used.insert("me".into());
        s.rotations_done += 1; // e spent; next rotation
        let second = r.claim_next(AgentName::Caspar, &p, &mut s).await;
        assert_eq!(
            second.map(|c| c.model),
            Some("md".into()),
            "d must be re-eligible once the colliding mage departed"
        );
    }

    #[tokio::test]
    async fn test_calling_agent_excluded_from_digest_check() {
        // Caspar's OWN active digest equals its candidate's → must NOT self-collide.
        let (r, p, mut s) =
            digest_case_self("sha:self", &[("d", "md")], vec![("md", Some("sha:self"))]);
        assert!(
            r.claim_next(AgentName::Caspar, &p, &mut s).await.is_some(),
            "calling agent excluded → no spurious self-collision"
        );
    }

    // ---- a degenerate digest pool is named, not silently degraded ----

    /// Every candidate collides with the active mage's digest: the pool is exhausted and
    /// a proven collision is the ONLY thing that rejected anyone. That is a backend
    /// answering one digest for every model, and the fail-open rule cannot see it by
    /// construction — it protects the UNRESOLVED digest, and this one resolves.
    #[tokio::test]
    async fn a_pool_exhausted_by_collisions_alone_is_recorded_as_degenerate() {
        let (r, p, mut s) = digest_case(
            "mx",
            Some("sha:same"),
            &[("d", "md"), ("e", "me")],
            vec![("md", Some("sha:same")), ("me", Some("sha:same"))],
        );
        assert!(!s.degenerate_pool(), "a fresh seat has recorded nothing");
        let got = r.claim_next(AgentName::Caspar, &p, &mut s).await;
        assert!(
            got.is_none(),
            "both candidates collide, so nothing is claimed"
        );
        assert!(
            s.degenerate_pool(),
            "exhausted with every rejection a proven collision: the pool is degenerate"
        );
    }

    /// The MIXED case, and it is the one that separates the condition from a look-alike:
    /// the pool is exhausted, and there WAS a collision, but another condition rejected
    /// the other candidate — here its lineage is already in play. An implementation that
    /// fired on "exhausted and at least one collision" passes every other test and fails
    /// this one.
    #[tokio::test]
    async fn a_pool_exhausted_by_mixed_causes_is_not_degenerate() {
        // `d` carries Melchior's live lineage (`mel-lin`) → rejected by condition 1;
        // `e` collides on digest → rejected by the verify. Exhausted, but not by the digest
        // alone.
        let (r, p, mut s) = digest_case(
            "mx",
            Some("sha:same"),
            &[("mel-lin", "md"), ("e", "me")],
            vec![("md", Some("sha:other")), ("me", Some("sha:same"))],
        );
        let got = r.claim_next(AgentName::Caspar, &p, &mut s).await;
        assert!(
            got.is_none(),
            "the pool must be exhausted for the case to mean anything"
        );
        assert!(
            s.digest_collisions.contains_key("me"),
            "and one rejection must have been a proven collision"
        );
        assert!(
            !s.degenerate_pool(),
            "a lineage rejection means the digest is not the only thing discriminating"
        );
    }

    /// A pool of ONE candidate that collides satisfies "every rejection was a collision"
    /// by vacuity of the plural. Naming that degenerate would call a healthy backend
    /// with a small pool degenerate.
    #[tokio::test]
    async fn a_single_colliding_candidate_is_not_a_degenerate_pool() {
        let (r, p, mut s) = digest_case(
            "mx",
            Some("sha:same"),
            &[("d", "md")],
            vec![("md", Some("sha:same"))],
        );
        let got = r.claim_next(AgentName::Caspar, &p, &mut s).await;
        assert!(got.is_none(), "the only candidate collides");
        assert!(
            !s.degenerate_pool(),
            "one collision says nothing about the backend; two identical ones do"
        );
    }

    /// The flag is monotonic for the life of the seat: a later pass that claims a
    /// candidate does not clear it, because the warning it feeds is about the run.
    #[tokio::test]
    async fn a_recorded_degenerate_pool_survives_a_later_healthy_pass() {
        let mut s = state("mc");
        s.record_degenerate_pool();
        let (r, p, _) = digest_case("mx", Some("sha:a"), &[("d", "md")], vec![("md", None)]);
        assert!(
            r.claim_next(AgentName::Caspar, &p, &mut s).await.is_some(),
            "an unresolved candidate digest is trusted by its lineage"
        );
        assert!(
            s.degenerate_pool(),
            "a healthy pass must not clear the record"
        );
    }
}
