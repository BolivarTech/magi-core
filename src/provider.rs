// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

use crate::backoff::RetryClass;
use crate::error::{AbandonReason, ExternalErrorKind, ProviderError, ResponseContractCause};
use crate::schema::Mode;
use std::sync::Arc;
use std::time::Duration;

/// What the caller wants done with a backend's separate reasoning channel.
///
/// `#[non_exhaustive]` because a token budget for that channel is the obvious
/// next variant, and it must not cost another major.
///
/// # Wire format
///
/// Serialized with `#[serde(rename_all = "kebab-case")]` — `"default"`, `"disabled"`,
/// `"enabled"` — because this type travels inside a serialized
/// [`crate::reporting::MagiReport`] via [`crate::reporting::CompletionRecord::control`], and the
/// casing of a public enum freezes the moment the first report carrying it is written.
///
/// An unknown tag is a deserialization **error**, not a silent fallback to
/// [`ReasoningControl::Default`]: the neighbouring
/// [`crate::reporting::CompletionRecord::reasoning`] field is a [`ReasoningState`] with no
/// catch-all of its own, so a record carrying a control this version does not know would still
/// fail on that field — and mapping the unknown tag to `Default` would turn "a control this
/// version does not know" into "the caller asked for `Default`", a hidden and false claim.
/// Forward-compatibility for [`crate::reporting::CompletionRecord`] as a whole is one decision,
/// deferred to a future major rather than taken field by field.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasoningControl {
    /// Say nothing on the wire — the backend's own default applies.
    ///
    /// This must mean exactly that, never "send `think: true`": a crate that
    /// started asserting a control nobody asked for would change behaviour for
    /// every existing consumer who never mentioned reasoning.
    ///
    /// This is **not** [`ReasoningControl::Enabled`]: it is the provider's own position, which
    /// can change without notice — to fix it, use `Enabled`.
    #[default]
    Default,
    /// Ask the backend to skip its reasoning channel.
    ///
    /// Effective on the native Ollama wire (`think: false`). On the OpenAI-compatible wire the
    /// vocabulary differs by backend, and this crate never guesses it: `think: false` itself is
    /// measured inert there (evidence run G: accepted with HTTP 200, no effect), but a
    /// *declared* `ReasoningSpelling` can honour it. Measured 2026-09-20:
    /// `reasoning_effort: "none"` switches reasoning off on Ollama's `/v1` endpoint (4 of 4
    /// measurable models) and on OpenRouter (3 of 3); `gpt-oss` did not switch off on either.
    /// See `OpenAiCompatibleProvider::with_reasoning_spelling` for the full measured table and
    /// its run-wide 400 warning.
    Disabled,
    /// Ask the backend to force its reasoning channel on.
    ///
    /// Forces the channel where the model has one and the backend honours the control. On a
    /// model with no reasoning channel it does nothing, and the provider says so through
    /// [`ReasoningState::Unsupported`] rather than silently reporting [`ReasoningState::Measured`]
    /// for a channel that never fired.
    ///
    /// # Examples
    ///
    /// ```
    /// use magi_core::provider::{CompletionConfig, ReasoningControl};
    ///
    /// let config = CompletionConfig::default().with_reasoning(ReasoningControl::Enabled);
    /// assert_eq!(config.reasoning, ReasoningControl::Enabled);
    /// ```
    Enabled,
}

/// Configuration for LLM completion requests.
///
/// Controls parameters like token limits and sampling temperature.
/// Marked `#[non_exhaustive]` to allow adding fields in future versions
/// without breaking downstream crates.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct CompletionConfig {
    /// Maximum number of tokens in the LLM response.
    ///
    /// Defaults to `32_768` since `4.2.0` — the second raise in this field's history. `4.0.0`
    /// took it from `4096` to `16_384` because that number was cutting verdicts a model had
    /// genuinely produced: with the real system prompt on a 62 k-token bundle, `glm-5.2`
    /// demanded **10 686** completion tokens. `4.2.0` raises it again as a declared bet on the
    /// pool of models measured converging somewhere between `16_384` and `32_768` tokens rather
    /// than inside the old ceiling — not a guarantee. The reasoning-channel character count that
    /// now rides in the [`ProviderError::EmptyCompletion`] message is what confirms or refutes
    /// that bet, run by run. Raising the cap alone is not free: [`DEFAULT_CLIENT_TIMEOUT`],
    /// [`RetryConfig::operation_budget`](RetryConfig::operation_budget) and
    /// [`MagiConfig::timeout`](crate::orchestrator::MagiConfig::timeout) moved with it in the
    /// same release, because a cap the client timeout cannot reach turns every cut into an
    /// opaque `Timeout` instead of a diagnosable [`ProviderError::EmptyCompletion`].
    ///
    /// # What the raise does NOT buy
    ///
    /// A model that spends its whole budget in a reasoning channel is not rescued by a bigger
    /// budget: `deepseek-v4-pro` was measured returning nothing at `16_384` **and** at `32_768`.
    /// That is what [`ReasoningControl`] is for. Reading this number as the fix repeats the first
    /// hypothesis the reporters measured until it broke.
    ///
    /// # One backend takes this value verbatim, and can reject it
    ///
    /// `ClaudeProvider` passes `max_tokens` straight
    /// through without comparing it against the model's own output ceiling, and asking for more
    /// than that ceiling is a **400 from Anthropic**, not a degraded answer. It is deliberately
    /// not clamped silently: a silent clamp would be exactly the quiet no-op this crate refuses
    /// elsewhere. The way to lower the cap for one model is to declare its ceiling, which is
    /// visible: see [`LlmProvider::output_ceiling`]. Inside a run, each attempt then asks for
    /// `min(max_tokens, ceiling)` and the report records that value.
    ///
    /// The three aliases this crate resolves — `sonnet`, `opus`, `haiku` — were measured live
    /// against the Anthropic Models API on 2026-09-20: `claude-sonnet-4-6` and `claude-opus-4-7`
    /// both publish a **128K** output ceiling, `claude-haiku-4-5-20251001` **64K** — the tightest
    /// of the three, but still **2x** this default, not merely "far above" it. A `POST
    /// /v1/messages` at `max_tokens: 32_768` against all three returned `200`/`end_turn`. A
    /// consumer on the default configuration cannot hit the 400 this section warns about. What
    /// can: pinning a **literal pre-4.x model id** through the passthrough and never setting
    /// `max_tokens`. Set it explicitly if you do that.
    ///
    /// This check is a snapshot, not a guarantee: the alias table can repoint an alias
    /// to a narrower model in a future release, and the day it does, this comparison needs
    /// re-measuring against the Models API rather than trusted from memory.
    pub max_tokens: u32,
    /// Sampling temperature (0.0 = deterministic).
    pub temperature: f64,
    /// What to do with the backend's reasoning channel, if it has one.
    ///
    /// Defaults to [`ReasoningControl::Default`] — say nothing on the wire.
    pub reasoning: ReasoningControl,
    /// Whether the report should carry the reasoning trace's TEXT, not just its length.
    ///
    /// Opt-in, `false` by default. **Additive, never a replacement**: with `false` the report
    /// still carries the trace's length; `true` adds the text on top. The length never
    /// disappears, so no consumer loses information by leaving this off — and no report grows by
    /// surprise, since the default changes nothing.
    ///
    /// Named `reasoning_trace` and not `reasoning`, because
    /// [`AgentOutput::reasoning`](crate::schema::AgentOutput::reasoning) is one of the seven
    /// verdict keys and is **always** present. That is the model reasoning *inside* its verdict;
    /// this is the provider's own channel, *before* it. Two different things under one name in
    /// the same output would be a defect, not a shortcut.
    ///
    /// # Turning this on accepts four things, and they are named here rather than pointed at
    ///
    /// 1. **The text is the model's**, not this crate's. Nothing here authored it and nothing
    ///    here vouches for it.
    /// 2. **It does not pass the `Validator`.** The verdict and the findings do — length limits,
    ///    invisible-codepoint stripping, NaN rejection. This does not.
    /// 3. **It is not redacted.** It is one more channel of text this crate did not author,
    ///    alongside the message of an external provider's error, the body of a 401 or 403 carried
    ///    by an authentication error, and the `stderr` of a CLI process. A secret a model repeats
    ///    back lands in the report verbatim.
    /// 4. **It has no cap, and how big it gets is a formula, not a number.** Every completion is
    ///    recorded, so a seat that rotates accumulates one trace per model: worst case
    ///    `(1 + max_rotations) x calls_per_model` traces **per agent**, times three agents —
    ///    **up to 18 per run** once a pool **or a probe** is declared, and **6** with neither,
    ///    since rotation does not engage at all then. Traces of **~141 000 characters per
    ///    agent** have been measured, which is a **measured reference and not a ceiling**:
    ///    another model reasons more and the number grows.
    ///
    /// The absence of a cap is deliberate. A truncated trace reads as a complete shorter one,
    /// and whoever turns this on to find out why a model spent its budget needs the **end** of
    /// it, which is where convergence shows. Truncating would hand over the half that does not
    /// help. If a cap is ever needed it is additive and costs no major.
    ///
    /// # Which providers can fill it
    ///
    /// | provider | trace channel |
    /// |---|---|
    /// | `OllamaProvider` (feature `ollama`) | `message.thinking` |
    /// | `OpenAiCompatibleProvider` (feature `openai-compat`) | `message.reasoning` |
    /// | `ClaudeProvider` (feature `claude-api`) | `thinking` and `redacted_thinking` blocks |
    /// | `ClaudeCliProvider` (feature `claude-cli`) | none — it reports [`ReasoningState::NotMeasured`] |
    ///
    /// **The Claude HTTP provider is not an exception to the hazards above.** This table said it
    /// had no channel, which was simply wrong: extended thinking returns `thinking` blocks, and
    /// with `reasoning_trace` on, that text reaches the report unvalidated and unredacted like
    /// any other backend's.
    ///
    /// `NotMeasured` there, never `Measured { chars: 0 }`, which would claim a look that never
    /// happened. It is a different question from [`ReasoningState::Unsupported`], which is about
    /// the [`ReasoningControl`]: a backend that cannot switch reasoning off still reasons, so
    /// that variant reports the length it saw anyway — the trace coming back is the proof the
    /// control had no effect, and its size is what a consumer wants from that proof.
    pub reasoning_trace: bool,
}

impl Default for CompletionConfig {
    fn default() -> Self {
        Self {
            max_tokens: 32_768,
            temperature: 0.0,
            reasoning: ReasoningControl::default(),
            reasoning_trace: false,
        }
    }
}

impl CompletionConfig {
    /// Sets how the backend's reasoning channel should be handled.
    ///
    /// # Parameters
    ///
    /// * `r` — the control to request.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain. A builder because [`CompletionConfig`] is
    /// `#[non_exhaustive]` and cannot be constructed with a struct literal from
    /// outside this crate.
    pub fn with_reasoning(mut self, r: ReasoningControl) -> Self {
        self.reasoning = r;
        self
    }

    /// Opts into carrying the reasoning trace's text in the report, in addition
    /// to its length.
    ///
    /// # Parameters
    ///
    /// * `on` — `true` to include the text; `false` (the default) to keep only
    ///   the length.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    pub fn with_reasoning_trace(mut self, on: bool) -> Self {
        self.reasoning_trace = on;
        self
    }
}

/// Maximum number of **characters** kept in [`FinishReason::Other`].
///
/// Characters, not bytes: the cut lands on a character boundary so a multi-byte
/// value cannot panic or produce invalid UTF-8.
const MAX_FINISH_REASON_CHARS: usize = 64;

/// Why the model stopped generating.
///
/// `#[non_exhaustive]` **and** carrying [`FinishReason::Other`]: the captured
/// corpus observed three values — `stop`, `length` and `load` — and `load`
/// appeared in no documentation the project had, so the space is not closed. A
/// plain `String` would force consumers to compare text; a closed enum would
/// break on the next value a backend invents.
///
/// # Wire format
///
/// Serialized as a plain string and deserialized through [`FinishReason::from_wire`],
/// so a report round-trip and a wire parse take the same code path and cannot
/// drift.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinishReason {
    /// The turn ended on terms the backend named, and the output budget was not
    /// one of them.
    ///
    /// Wider than "the model finished its answer", and it always was: `tool_use`
    /// has mapped here since the wire translation existed, and a turn that stops to
    /// call a tool has not finished anything. `refusal`, `pause_turn`,
    /// `content_filter`, `tool_calls` and `stop_sequence` join it. What they share
    /// is the only property anything downstream asks of them -- the reply is not
    /// short because it ran out of room -- so the remedy for an empty one is never
    /// to raise the cap.
    ///
    /// # What the fold costs, said plainly
    ///
    /// This variant does not carry the word that produced it, so a report of a
    /// refusal reads `Stop` and the fact that the model REFUSED is gone from it.
    /// A real loss, chosen rather than overlooked: the alternatives were a variant
    /// per vendor word -- which does not scale past two vendors -- or a payload
    /// here, which would touch every construction and match of a type nothing
    /// outside the crate needs the payload from. **Every consumer of this value
    /// consumes exactly one property.** The day one needs the word, the fix is a NEW
    /// variant -- additive, this enum being `#[non_exhaustive]` -- and **not** a payload
    /// here: adding a field to a unit variant is a break, so that route costs another
    /// major and this one costs none.
    Stop,
    /// The output budget ran out before the model finished.
    ///
    /// **A declared boundary: this value covers two causes with opposite remedies.**
    /// The OpenAI-compatible wire reports `finish_reason: "length"` both for hitting
    /// `max_tokens` and for running past the model's context window, carrying nothing
    /// that separates them. The Anthropic wire *does* separate them, and its
    /// `model_context_window_exceeded` is mapped here **on purpose**, so that one
    /// condition does not read as two different things depending on which backend
    /// answered. This crate does not guess between the two -- it reports what the
    /// backend said -- so a completion cut by an oversized PROMPT arrives here
    /// indistinguishable from one cut by an undersized budget.
    /// The remedies differ (shrink the input versus raise the cap), and telling them
    /// apart needs `prompt_tokens` against the measured window, which
    /// [`crate::reporting::CompletionRecord`] carries for exactly that comparison --
    /// **the report is where that distinction survives, not this value.** Folding
    /// `model_context_window_exceeded` in here means this variant no longer separates
    /// the two even on the wire that separates them, which is the price of one condition
    /// reading the same way whichever backend answered.
    Length,
    /// The backend answered without generating, while loading the model.
    Load,
    /// A value this crate does not know, kept verbatim up to 64 characters.
    ///
    /// The cap is `MAX_FINISH_REASON_CHARS`, which stays private: it is a bound
    /// on wire-sourced text, not a knob, and nothing outside the crate consumes
    /// it. The number is written out here because a doc link to a private item
    /// does not resolve, and CI denies rustdoc warnings.
    Other(String),
}

// Serde is written by hand, and this is not gold-plating: a plain
// `#[derive(Deserialize)]` would be wrong in a way that only shows up on the
// wire. With `rename_all`, the unit variants read `"stop"` fine, but the newtype
// variant would expect `{"Other": "brand_new"}`. A bare unknown string — exactly
// the case `Other` exists for, since the capture campaign found `load` in no
// documentation the project had — would FAIL to deserialize instead of landing
// in `Other`.
impl serde::Serialize for FinishReason {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            Self::Stop => "stop",
            Self::Length => "length",
            Self::Load => "load",
            Self::Other(o) => o,
        })
    }
}

impl<'de> serde::Deserialize<'de> for FinishReason {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(Self::from_wire(&raw))
    }
}

impl FinishReason {
    /// Maps a wire value to a reason.
    ///
    /// # Parameters
    ///
    /// * `raw` — the value the backend sent, on any wire this crate speaks: the
    ///   OpenAI-compatible `finish_reason`, Anthropic's `stop_reason`, or the native
    ///   Ollama `done_reason`.
    ///
    /// # Returns
    ///
    /// The matching known variant, or [`FinishReason::Other`] holding `raw`
    /// **truncated at 64 characters** (`MAX_FINISH_REASON_CHARS`) — characters, not
    /// bytes, cut on a character boundary, so it never panics on multi-byte
    /// input.
    ///
    /// # Complexity
    ///
    /// `O(n)` in the length of `raw`, single pass, no allocation for a known
    /// value.
    ///
    /// # Why capped at all, and why 64
    ///
    /// This is text **from the wire** landing in public, serialized telemetry,
    /// and this crate caps everything else that comes from outside. 64 is
    /// generous for any real label — the three known ones are 4 to 6 characters —
    /// and far below what a hostile backend could send.
    ///
    /// # Why truncating is right here and wrong for a reasoning trace
    ///
    /// A clipped label still identifies the reason; a clipped trace loses its
    /// END, which is exactly where convergence shows. Same operation, opposite
    /// verdict, because what survives the cut is different.
    ///
    /// # What a consumer sees
    ///
    /// A truncated value is **not marked**: adding an ellipsis would make the
    /// string differ from the wire's for reasons of ours. A consumer comparing
    /// against a known label of 64 characters or fewer is unaffected.
    ///
    /// # Errors
    ///
    /// None — the mapping is total.
    ///
    /// ```
    /// # use magi_core::provider::FinishReason;
    /// assert_eq!(FinishReason::from_wire("length"), FinishReason::Length);
    /// assert_eq!(
    ///     FinishReason::from_wire("brand_new"),
    ///     FinishReason::Other("brand_new".to_string())
    /// );
    /// ```
    pub fn from_wire(raw: &str) -> Self {
        match raw {
            // The union of every wire's published not-the-budget vocabulary. It is ONE
            // table on purpose: `Other` is documented in four places as "a value no vendor
            // publishes", and that was only true per-wire while each provider kept half the
            // list -- an Anthropic word arriving on the compat wire fell through to `Other`
            // and the message then claimed the budget could not be told. The bleed cannot
            // change an answer, because every word here carries the same bearing on every
            // wire; it can only reach a correct answer by a route nobody planned.
            "stop" | "content_filter" | "tool_calls" | "function_call" | "end_turn"
            | "stop_sequence" | "tool_use" | "refusal" | "pause_turn" => Self::Stop,
            // The budget half of the same union. `max_tokens` is Anthropic's word for it
            // and `model_context_window_exceeded` is Anthropic's out-of-room response --
            // read as `Length` because that is what it is, and the same condition the
            // compat wire reports as `"length"`, so ONE condition does not read as two
            // things depending on which backend answered. Leaving these two behind while
            // moving the not-the-budget words was worse than not merging at all: it made
            // `Other` mean "unpublished" for the words nobody was arguing about and
            // "published but untranslated" for the two the 4.0.0 changes are about.
            "length" | "max_tokens" | "model_context_window_exceeded" => Self::Length,
            "load" => Self::Load,
            other => {
                let cut = other
                    .char_indices()
                    .nth(MAX_FINISH_REASON_CHARS)
                    .map_or(other.len(), |(i, _)| i);
                Self::Other(other[..cut].to_string())
            }
        }
    }
}

/// Whether the provider could honour the reasoning control, and what it measured.
///
/// A typed state, not an `Option`: `None` would be ambiguous between "the backend
/// cannot do this" and "it can and the model did not reason", and a consumer who
/// needs to branch would be left matching on text.
///
/// # The variants are constructible on purpose, and that has a price
///
/// The enum carries `#[non_exhaustive]` but its **variants deliberately do not**, unlike every
/// struct-like variant of [`ProviderError`]. The attribute would forbid construction from
/// another crate, and an external [`LlmProvider`] has to be able to report what it measured —
/// which is the whole reason `complete` returns a [`Completion`] rather than a `String`. Closing
/// them would re-create, one level down, the `E0639` trap that left `ProviderError`
/// unconstructible from outside this crate across six published releases before a consumer
/// reported it.
///
/// The price is real and is stated rather than hidden: **adding a field to a variant here is a
/// breaking change**, where adding one to a `ProviderError` variant is not. `4.0.0` already paid
/// it once — `Unsupported` gained `chars` and `text` while it was being built — so treat the
/// shape as not yet settled, and prefer a new variant over a new field where the two would
/// serve equally.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReasoningState {
    /// **Nobody measured.** NOT `Measured { chars: 0 }`, which would assert that
    /// something looked and saw zero. It is the same criterion that makes the
    /// completion counters `Option`, and that made input telemetry an `Option`
    /// instead of a struct of zeros — a zero meaning "could not measure" is
    /// indistinguishable from a real zero.
    NotMeasured,
    /// The backend cannot honour the reasoning control at all, and says so
    /// instead of ignoring it in silence.
    ///
    /// `String`, **not `&'static str`** — and the reason is mechanical, not
    /// stylistic: this type travels inside the serialized report, which is
    /// **deserialized**, and no `Deserialize` impl can produce a `&'static str`
    /// from borrowed input.
    ///
    /// # It carries what came back anyway, and that is the point
    ///
    /// A backend that cannot switch reasoning off still reasons, and the trace it returns is
    /// the **proof** the control had no effect. Discarding its length would throw away the
    /// operator's actual question in a mixed trio — *how much is the seat that cannot honour
    /// this still spending?* — and would quietly break the contract that the length travels
    /// either way.
    Unsupported {
        /// The backend that cannot honour it, so a human reading the report knows
        /// which seat is unaffected by the control it set.
        backend: String,
        /// Length of the reasoning trace that came back regardless, in characters — when it
        /// could be measured at all.
        ///
        /// `Option` because the three backends that report this state can each reach it without
        /// a number to give: a wire with no separate reasoning channel has nothing to read, a
        /// compatibility body can omit the field entirely, and an Anthropic response can carry a
        /// `redacted_thinking` block that proves the channel FIRED while carrying nothing
        /// countable. All three used to report `0`, and the sentence here used to say that zero
        /// was a real zero — which turned "we could not read it" into "the model did not
        /// reason", and on this variant that reads as though the control had worked, when the
        /// variant exists to declare that it did not.
        ///
        /// `Some(0)` therefore keeps its meaning and is worth having: the channel was read and
        /// was empty. It is the same distinction [`crate::reporting::MagiReport::input_size`]
        /// draws with its own `Option`, for the same reason.
        chars: Option<usize>,
        /// The trace itself, present only when the consumer opted in — the same rule
        /// [`ReasoningState::Measured`] follows.
        text: Option<String>,
    },
    /// The backend honoured the control and measured the reasoning channel.
    Measured {
        /// Length of the reasoning trace in characters. Zero here is a real zero:
        /// the backend looked and the model did not reason.
        chars: usize,
        /// The trace itself, present only when the consumer opted in.
        text: Option<String>,
    },
}

/// One completion, with whatever the provider could measure about producing it.
///
/// Returned instead of a bare `String` because a completion's diagnosis does not
/// fit in its text: how the model stopped, what it spent, and whether the
/// reasoning channel was even observable are all facts a caller needs and a
/// `String` throws away.
///
/// `#[non_exhaustive]` plus a builder, not a fixed-arity constructor: the
/// attribute forbids literal construction from another crate, so a `new` taking
/// every field would break every external implementor the first time a field is
/// added — which is the trap the builder exists to avoid.
///
/// ```
/// # use magi_core::provider::Completion;
/// // The one-line migration for an external provider that measures nothing.
/// let c: Completion = "verdict text".to_string().into();
/// assert_eq!(c.telemetry.completion_tokens, None);
/// ```
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct Completion {
    /// The text the model produced.
    pub text: String,
    /// What the provider could measure. See [`CompletionTelemetry::unmeasured`]
    /// for the honest default.
    pub telemetry: CompletionTelemetry,
}

impl Completion {
    /// Builds a completion from its text alone, with telemetry set to
    /// **unmeasured**.
    ///
    /// # Parameters
    ///
    /// * `text` — the completion text.
    ///
    /// # Returns
    ///
    /// A completion whose telemetry asserts nothing, since nothing was measured.
    /// Add measurements with [`Completion::with_telemetry`].
    pub fn new(text: String) -> Self {
        Self {
            text,
            telemetry: CompletionTelemetry::unmeasured(),
        }
    }

    /// Attaches measured telemetry, replacing whatever was there.
    ///
    /// # Parameters
    ///
    /// * `t` — the telemetry the provider measured.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    pub fn with_telemetry(mut self, t: CompletionTelemetry) -> Self {
        self.telemetry = t;
        self
    }
}

impl From<String> for Completion {
    /// The one-line migration path for an external provider: `Ok(text.into())`.
    ///
    /// Equivalent to [`Completion::new`] — telemetry says **not measured**, never
    /// zeros.
    fn from(t: String) -> Self {
        Self::new(t)
    }
}

/// What a provider could measure about one completion.
///
/// Every field is optional or a typed state, and that is the point: a `0` meaning
/// "could not measure" is indistinguishable from a real zero, so this type never
/// reports one. An external provider that measures nothing produces
/// [`CompletionTelemetry::unmeasured`], which says exactly that.
///
/// `#[non_exhaustive]` plus builders, for the same reason as [`Completion`]: a
/// constructor taking every field would break external implementors the first
/// time one is added, leaving them unable to report telemetry they hold.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct CompletionTelemetry {
    /// Why the model stopped, when the backend said.
    pub finish: Option<FinishReason>,
    /// Tokens the completion itself consumed, when the backend counted them.
    pub completion_tokens: Option<u32>,
    /// Tokens the prompt consumed, when the backend counted them.
    pub prompt_tokens: Option<u32>,
    /// Whether the reasoning control was honoured, and what was measured.
    pub reasoning: ReasoningState,
}

impl CompletionTelemetry {
    /// The honest starting point: **nothing was measured**.
    ///
    /// # Returns
    ///
    /// Telemetry whose every field declares absence of measurement, including the
    /// reasoning one. Putting `Measured { chars: 0 }` there would have made the
    /// one type that exists to distinguish the three reasoning states report the
    /// wrong one by default.
    pub fn unmeasured() -> Self {
        Self {
            finish: None,
            completion_tokens: None,
            prompt_tokens: None,
            reasoning: ReasoningState::NotMeasured,
        }
    }

    /// Records why the model stopped.
    ///
    /// # Parameters
    ///
    /// * `r` — the reason the backend reported.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    pub fn with_finish(mut self, r: FinishReason) -> Self {
        self.finish = Some(r);
        self
    }

    /// Records the tokens the completion consumed.
    ///
    /// # Parameters
    ///
    /// * `n` — the count the backend reported.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    pub fn with_completion_tokens(mut self, n: u32) -> Self {
        self.completion_tokens = Some(n);
        self
    }

    /// Records the tokens the prompt consumed.
    ///
    /// # Parameters
    ///
    /// * `n` — the count the backend reported.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    pub fn with_prompt_tokens(mut self, n: u32) -> Self {
        self.prompt_tokens = Some(n);
        self
    }

    /// Records what happened to the reasoning channel.
    ///
    /// # Parameters
    ///
    /// * `s` — the state observed, including
    ///   [`ReasoningState::Unsupported`] when the backend cannot honour the
    ///   control at all.
    ///
    /// # Returns
    ///
    /// `self`, so calls chain.
    pub fn with_reasoning(mut self, s: ReasoningState) -> Self {
        self.reasoning = s;
        self
    }

    /// What the termination says about the output budget as an explanation for an
    /// empty completion.
    ///
    /// **Three states, not two, and the third is the point.** An earlier form of
    /// this returned a `bool`, which forced every reason the crate does not
    /// recognise onto the "not the budget" side -- asserting a negative from an
    /// uninterpreted string. That is the same defect as the message it was written
    /// to fix, with the sign flipped. A value neither vendor publishes could be
    /// anything at all, a new way of saying the room ran out included, and the crate
    /// has no basis to rule that out. *(The example that first showed this was
    /// `model_context_window_exceeded`, which used to fall through untranslated. It
    /// no longer does -- the published vocabularies were completed, which shrank this
    /// branch to what genuinely belongs in it. The branch is still needed: the
    /// vocabularies grow without asking us.)*
    ///
    /// The `match` is exhaustive on purpose rather than a `matches!`: a variant
    /// added to [`FinishReason`] later must not be able to join a branch silently,
    /// and in-crate exhaustiveness makes it a compile error instead. That is the
    /// same discipline `provider_err_outcome` keeps for its own consequences.
    ///
    /// # Returns
    ///
    /// Which of the three the reported termination supports. An ABSENT termination
    /// is [`BudgetBearing::MayExplain`], because unknown is not evidence that the
    /// budget was untouched.
    pub(crate) fn budget_bearing(&self) -> BudgetBearing {
        match self.finish {
            None | Some(FinishReason::Length) => BudgetBearing::MayExplain,
            Some(FinishReason::Stop) | Some(FinishReason::Load) => BudgetBearing::RuledOut,
            Some(FinishReason::Other(_)) => BudgetBearing::Unknown,
        }
    }
}

impl std::fmt::Debug for ReasoningState {
    /// Renders the state without the trace, marking the elision rather than hiding it.
    ///
    /// `#[derive(Debug)]` printed the opt-in trace: model-authored text that never passes
    /// the `Validator` and is never redacted. Anything composed with `{:?}` therefore
    /// carried it -- a diagnostic in this crate did, and a consumer logging a
    /// [`crate::error::ProviderError`] the same way still would, since that type derives
    /// `Debug` and can hold this one. Composing carefully at each site is a rule someone
    /// eventually applies wrong; at the type there is nothing to apply.
    ///
    /// The elision is **announced**, following the same shape `ClaudeProvider` uses for its
    /// API key: a `Debug` that silently drops a field misleads the developer reading it,
    /// while one that says a field was withheld tells them exactly where to look.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotMeasured => f.write_str("NotMeasured"),
            Self::Unsupported {
                backend,
                chars,
                text,
            } => f
                .debug_struct("Unsupported")
                .field("backend", backend)
                .field("chars", chars)
                .field("text", &elided(text))
                .finish(),
            Self::Measured { chars, text } => f
                .debug_struct("Measured")
                .field("chars", chars)
                .field("text", &elided(text))
                .finish(),
        }
    }
}

/// How a withheld trace is announced inside [`ReasoningState`]'s `Debug`.
///
/// # Parameters
/// * `text` — the trace, when the consumer opted into carrying it.
///
/// # Returns
/// A marker naming the length, never the content.
fn elided(text: &Option<String>) -> String {
    match text {
        Some(t) => format!("<{} chars withheld>", t.chars().count()),
        None => "None".to_string(),
    }
}

/// How to read an ABSENT reasoning channel (`None`) under `ReasoningControl::Default`.
///
/// The two wires disagree, on purpose: on the native Ollama wire the field is present whenever
/// there was reasoning to report, so its absence means the model did not reason — a real zero;
/// on the OpenAI-compatible wire backends differ on whether they report the channel at all, so
/// absence is ambiguous and must not be reported as a measurement.
///
/// Gated: both wires that read it — native (feature `ollama`, which implies this one) and
/// OpenAI-compatible (feature `openai-compat`) — live behind this feature. A default build has
/// neither, and a helper compiled where nothing calls it is dead weight the linter is right to
/// name, same reasoning as [`ReasoningState::measurement`]'s own gate.
#[cfg(feature = "openai-compat")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChannelAbsence {
    /// Absent means "the model did not reason": `Measured { chars: 0 }`.
    ///
    /// Only the native wire passes it, and that wire is behind `ollama`. With `openai-compat`
    /// alone the variant exists for the shared match and its tests, but nothing constructs it.
    #[cfg_attr(
        not(feature = "ollama"),
        allow(
            dead_code,
            reason = "constructed only by the native wire, behind `ollama`"
        )
    )]
    MeansNoReasoning,
    /// Absent means "nobody could tell": `NotMeasured`.
    ///
    /// The native Ollama wire (`ollama_wire.rs`) always passes
    /// [`ChannelAbsence::MeansNoReasoning`]. The OpenAI-compatible wire
    /// (`openai_compat.rs`) passes this variant instead, for the same reason its own
    /// `reasoning` field is `Option<String>` rather than a bare `String`: its backends
    /// disagree on whether they report the channel at all, so an absent field there is
    /// genuinely ambiguous and must not be read as a measured zero.
    MeansUnknown,
}

/// Resolve a reasoning channel into a `ReasoningState`.
///
/// `control` describes what was asked for, `channel` is what came back, `trace` decides whether
/// the raw reasoning text is preserved, `backend` names the backend for `Unsupported`, and
/// `absence` explains how to read a missing channel under `ReasoningControl::Default`.
///
/// Characters are counted once with `s.chars().count()`; complexity is O(n) in the channel length.
///
/// | control    | channel = text                                   | channel = empty                                   | channel = absent                                                                 |
/// |------------|--------------------------------------------------|---------------------------------------------------|----------------------------------------------------------------------------------|
/// | `Default`  | `Measured { chars: n, text: trace.then(s) }`     | `Measured { chars: 0, text: None }`               | `MeansNoReasoning` ⇒ `Measured { chars: 0, text: None }` · `MeansUnknown` ⇒ `NotMeasured` |
/// | `Disabled` | `Unsupported { backend, chars: Some(n), text: trace.then(s) }` — the control was NOT honoured | `Measured { chars: 0, text: None }` — it worked | `Measured { chars: 0, text: None }` — it worked                                  |
/// | `Enabled`  | `Measured { chars: n, text: trace.then(s) }` — it worked | `Unsupported { backend, chars: Some(0), text: None }` — asked, nothing came | `Unsupported { backend, chars: Some(0), text: None }` — asked, nothing came |
///
/// Gated on `openai-compat` for the same reason as [`ChannelAbsence`]: both callers live behind
/// it, so a default build has none.
#[cfg(feature = "openai-compat")]
pub(crate) fn resolve_reasoning(
    control: ReasoningControl,
    channel: Option<String>,
    trace: bool,
    backend: &str,
    absence: ChannelAbsence,
) -> ReasoningState {
    match (control, channel) {
        (ReasoningControl::Default, Some(s)) if !s.is_empty() => {
            let n = s.chars().count();
            ReasoningState::Measured {
                chars: n,
                text: trace.then_some(s),
            }
        }
        (ReasoningControl::Default, Some(_)) => ReasoningState::Measured {
            chars: 0,
            text: None,
        },
        (ReasoningControl::Default, None) => match absence {
            ChannelAbsence::MeansNoReasoning => ReasoningState::Measured {
                chars: 0,
                text: None,
            },
            ChannelAbsence::MeansUnknown => ReasoningState::NotMeasured,
        },
        (ReasoningControl::Disabled, Some(s)) if !s.is_empty() => {
            let n = s.chars().count();
            ReasoningState::Unsupported {
                backend: backend.to_string(),
                chars: Some(n),
                text: trace.then_some(s),
            }
        }
        (ReasoningControl::Disabled, Some(_)) => ReasoningState::Measured {
            chars: 0,
            text: None,
        },
        (ReasoningControl::Disabled, None) => ReasoningState::Measured {
            chars: 0,
            text: None,
        },
        (ReasoningControl::Enabled, Some(s)) if !s.is_empty() => {
            let n = s.chars().count();
            ReasoningState::Measured {
                chars: n,
                text: trace.then_some(s),
            }
        }
        (ReasoningControl::Enabled, Some(_)) => ReasoningState::Unsupported {
            backend: backend.to_string(),
            chars: Some(0),
            text: None,
        },
        (ReasoningControl::Enabled, None) => ReasoningState::Unsupported {
            backend: backend.to_string(),
            chars: Some(0),
            text: None,
        },
    }
}

impl ReasoningState {
    /// The state rendered as a MEASUREMENT, with the trace text left out.
    ///
    /// `Debug` on this type prints the trace when a consumer opted into carrying it, so
    /// any diagnostic composed with `{:?}` would copy model-authored text -- text that
    /// never passes the `Validator` and is never redacted -- into whatever it composes.
    /// One such diagnostic reached [`crate::error::ProviderError::ResponseContract`],
    /// whose own rustdoc promises the opposite. Composing from this instead makes the
    /// promise structural: there is nothing to leak because the text is not rendered.
    ///
    /// # Returns
    ///
    /// A short description naming the state and, where one exists, the length -- never
    /// the trace itself.
    ///
    /// Gated: the Anthropic provider is the only composer of a diagnostic that carries the
    /// reasoning state, and a helper compiled where nothing calls it is dead weight the
    /// linter is right to name.
    #[cfg(feature = "claude-api")]
    pub(crate) fn measurement(&self) -> String {
        match self {
            Self::NotMeasured => "not measured".to_string(),
            Self::Unsupported { backend, chars, .. } => match chars {
                Some(n) => format!("unsupported by {backend}, {n} chars"),
                None => format!("unsupported by {backend}, unmeasured"),
            },
            Self::Measured { chars, .. } => format!("{chars} chars"),
        }
    }
}

/// Helpers shared by the source-scanning guards, which live in several modules.
///
/// They read their own file with `include_str!` to assert properties no behavioural test
/// can see -- that a rule is consulted from one place, that a wire type stayed private.
/// The reading is what needs the care, which is why it is written once.
///
/// Gated on the providers whose guards use it: with neither feature on, the module compiles
/// with no caller and the linter is right to name it. That is not a reason to widen it --
/// the two guards are where the scanning happens.
#[cfg(all(test, any(feature = "claude-api", feature = "openai-compat")))]
pub(crate) mod source_scan {
    /// The half of a source file that ships, with line endings normalized.
    ///
    /// # Two properties, and the second is why this is a function
    ///
    /// **Normalization**: `core.autocrlf` is on for this repo, so a Windows checkout has
    /// CRLF on disk. `include_str!` embeds those bytes verbatim while rustc normalizes a
    /// multi-line marker in source to LF, so a split on one silently found nothing and the
    /// "production half" became the WHOLE file. **The dangerous direction is not the one
    /// that surfaced**: guards whose needle appears in their own message failed loudly,
    /// but a guard whose needle lives only in the production half would have PASSED while
    /// guarding nothing.
    ///
    /// **The split is asserted.** Removing the normalization, renaming the module, or any
    /// other reason the marker stops matching fails HERE, by name, instead of degrading
    /// every caller into a guard over the whole file. A silent fallback is what put this
    /// class in the tree twice.
    ///
    /// # Parameters
    /// * `src` -- the file's own source, from `include_str!`.
    ///
    /// # Returns
    /// Everything before the `#[cfg(test)]` module that opens the test half.
    ///
    /// # Panics
    /// If the marker is absent, which means the split guarded nothing.
    pub(crate) fn production_half(src: &str) -> String {
        let normalized = src.replace("\r\n", "\n");
        let marker = "\n#[cfg(test)]\nmod ";
        assert!(
            normalized.contains(marker),
            "the test-module marker was not found, so every guard built on this would have scanned the whole file and reported success while checking nothing"
        );
        normalized
            .split(marker)
            .next()
            .expect("split always yields at least one part")
            .to_string()
    }
}

/// What a reported termination says about the output budget.
///
/// Internal: it exists so **one** rule decides both whether a provider classifies a
/// contentless reply as an empty completion and whether the resulting message
/// prescribes raising the cap. Two sites branching on two copies of one rule is how
/// they drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BudgetBearing {
    /// The budget could be the explanation: it ran out, or nothing was reported.
    MayExplain,
    /// The backend named a reason, and that reason is not the budget.
    RuledOut,
    /// The backend named a reason this crate does not interpret. Neither direction
    /// is supportable, and saying either would be inventing evidence.
    Unknown,
}

/// Length in bytes of a credential fingerprint: the first 16 bytes (128 bits) of a SHA-256.
///
/// 128 bits make an accidental collision irrelevant for the handful of endpoints a run sees, and
/// a truncated hash cannot be turned back into the credential. Not gated, unlike the functions
/// that compute a fingerprint: it sizes the array [`EndpointId`] carries in every feature set.
pub(crate) const CREDENTIAL_FINGERPRINT_BYTES: usize = 16;

/// Domain separator hashed before the credential material.
///
/// Without it a fingerprint would be a prefix of a plain SHA-256 of the key, which any other
/// system might also log; with it, a hash of the key found elsewhere cannot be matched against
/// one of these.
#[cfg(any(
    feature = "claude-api",
    feature = "openai-compat",
    feature = "test-utils",
    test
))]
pub(crate) const CREDENTIAL_FINGERPRINT_DOMAIN: &[u8] = b"magi-core/endpoint-credential/v1\0";

/// A truncated, domain-separated hash of the credential a provider sends.
///
/// It exists so that two credentials on one origin give two endpoint identities without the
/// identity holding the credential itself. It has no `Debug` and no `Display`, and its bytes are
/// private to this module: nothing outside can print or read it, only compare it. No `Hash`
/// either: every set that holds an identity is ordered, so `Ord` is the one it needs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CredentialFingerprint([u8; CREDENTIAL_FINGERPRINT_BYTES]);

impl CredentialFingerprint {
    /// Fingerprints `material`, the parts of a credential in a fixed order.
    ///
    /// # Returns
    /// `None` when every part is empty: an empty credential authenticates nothing, so it counts
    /// as no credential at all, on purpose. Otherwise the first
    /// [`CREDENTIAL_FINGERPRINT_BYTES`] bytes of
    /// `SHA-256(CREDENTIAL_FINGERPRINT_DOMAIN ‖ len(part) ‖ part ‖ …)`, each length as a
    /// big-endian `u64`, so that `("ab", "c")` and `("a", "bc")` hash differently.
    ///
    /// Linear in the total length of `material`.
    #[cfg(any(
        feature = "claude-api",
        feature = "openai-compat",
        feature = "test-utils",
        test
    ))]
    pub(crate) fn of(material: &[&[u8]]) -> Option<CredentialFingerprint> {
        use sha2::{Digest, Sha256};
        if material.iter().all(|part| part.is_empty()) {
            return None;
        }
        let mut hasher = Sha256::new();
        hasher.update(CREDENTIAL_FINGERPRINT_DOMAIN);
        for part in material {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part);
        }
        let digest = hasher.finalize();
        let mut bytes = [0u8; CREDENTIAL_FINGERPRINT_BYTES];
        bytes.copy_from_slice(&digest[..CREDENTIAL_FINGERPRINT_BYTES]);
        Some(CredentialFingerprint(bytes))
    }

    /// Fingerprints the credential a provider sends: a header value and a URL's userinfo.
    ///
    /// The **only** way from a credential to a fingerprint. Every caller hashes the same three
    /// parts in the same order (header, user name, password), with an absent part as empty, so
    /// a test double holding the key `k` and a provider sending the key `k` get the same
    /// fingerprint. Hashing the key on its own would give a different one, because the length
    /// prefixes of the empty parts count.
    ///
    /// # Parameters
    /// - `header`: the credential sent in a header (an API key or a bearer token), if any.
    /// - `username`, `password`: the userinfo of the base URL, which the HTTP client turns into
    ///   an `Authorization` header when it sends.
    ///
    /// # Returns
    /// `None` when all three are empty, as for [`CredentialFingerprint::of`].
    #[cfg(any(
        feature = "claude-api",
        feature = "openai-compat",
        feature = "test-utils",
        test
    ))]
    pub(crate) fn from_parts(
        header: Option<&str>,
        username: &str,
        password: Option<&str>,
    ) -> Option<CredentialFingerprint> {
        Self::of(&[
            header.unwrap_or("").as_bytes(),
            username.as_bytes(),
            password.unwrap_or("").as_bytes(),
        ])
    }
}

/// The identity of the endpoint a provider talks to: its origin plus the credential it sends.
///
/// A provider reports it through `LlmProvider::endpoint`. When an endpoint refuses an account
/// (HTTP 401 or 402), this crate stops trying every candidate that reports the same identity;
/// candidates elsewhere stay eligible.
///
/// # What is the identity, and what is not
///
/// - **The origin**: scheme and host in lower case, and the port, with the scheme's default
///   made explicit (`https://h` and `https://h:443` are one endpoint).
/// - **The credential**, as a truncated hash. Two keys against one host are two endpoints, so a
///   refusal for an exhausted key never takes out a valid one. The hash is never shown.
/// - **Not the path or the query.** Two routes behind one origin, used with the same
///   credential, are one endpoint: an account without credit is without credit on both. A
///   gateway that bills each route to a different account needs a different credential per
///   route to be told apart.
/// - **Channels count.** The same key sent as a header and as URL userinfo gives two
///   identities: this crate cannot know that a userinfo and a bearer are the same credential.
///
/// # What it shows
///
/// `Display` gives `scheme://host:port` and `Debug` gives `EndpointId("scheme://host:port")`.
/// Neither shows the user info, the path, the query, the credential or its hash, so two keys on
/// one host print the same text: the reader learns which door, never which key. `Debug` is
/// written by hand because a derived one would print the hash.
///
/// # Why no `#[non_exhaustive]`, `Hash` or `Serialize`
///
/// Every field is private, so code outside the crate can neither build one nor take one apart;
/// the attribute would add nothing. It has no public constructor either: only a provider of
/// this crate can report `Some`. Every set that holds one is ordered, so it needs `Ord`, not
/// `Hash`. Errors carry its text, never the value, so nothing serializes it.
// The field order is part of the contract: the fingerprint comes LAST, so the derived `Ord`
// sorts by origin first and identities sharing an origin are adjacent (a sorted list of origins
// is deduplicated by comparing neighbours).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EndpointId {
    scheme: String,
    host: String,
    port: u16,
    credential: Option<CredentialFingerprint>,
}

impl EndpointId {
    /// Builds an identity from parts already validated by the URL parser.
    ///
    /// Lowercases `scheme` and `host` (ASCII); validates nothing else. Gated like its callers:
    /// the URL authority, which exists only with an HTTP provider, and the test doubles.
    #[cfg(any(
        feature = "claude-api",
        feature = "openai-compat",
        feature = "test-utils",
        test
    ))]
    pub(crate) fn new(
        scheme: &str,
        host: &str,
        port: u16,
        credential: Option<CredentialFingerprint>,
    ) -> EndpointId {
        EndpointId {
            scheme: scheme.to_ascii_lowercase(),
            host: host.to_ascii_lowercase(),
            port,
            credential,
        }
    }
}

/// `scheme://host:port`, and nothing else.
impl std::fmt::Display for EndpointId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}://{}:{}", self.scheme, self.host, self.port)
    }
}

/// `EndpointId("scheme://host:port")`: the same text as `Display`, never the credential hash.
impl std::fmt::Debug for EndpointId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "EndpointId(\"{self}\")")
    }
}

/// Abstraction for LLM backends.
///
/// Any LLM provider (Claude, Gemini, OpenAI, local models) implements this
/// trait. Uses `async-trait` because native async traits in Rust do not yet
/// support `dyn Trait` dispatch, which is required for `Arc<dyn LlmProvider>`
/// with `tokio::spawn`.
///
/// The `Send + Sync` bounds are required because `Arc<dyn LlmProvider>` is
/// shared across `tokio::spawn` tasks.
///
/// # Implementing this outside `magi-core` — a supported extension point
///
/// ## Report failures with [`ProviderError::external`]
///
/// It is the **only** constructor reachable from another crate, and that is deliberate rather
/// than an accident of visibility. Every variant of [`ProviderError`] is `#[non_exhaustive]`, so
/// none can be built with a struct expression from outside; the transport variants stay closed
/// because their fields decide which model **lineages get condemned**, which is a run-level
/// consequence an external crate should not be able to reach for.
///
/// ```
/// # use magi_core::prelude::*;
/// let err = ProviderError::external("backend unreachable", ExternalErrorKind::Network);
/// assert!(err.to_string().contains("unreachable"));
/// ```
///
/// ## The `kind` names a shape; it does not choose a consequence
///
/// You declare *what kind* of failure happened. Whether it is retried, and how far its
/// condemnation reaches, is decided here — see [`ExternalErrorKind`]. In particular
/// `ExternalErrorKind::Network` never feeds the endpoint-down latch: this crate has no way to
/// verify what a third-party backend's outage implies about the lineages the **other** agents are
/// using, and aborting a whole run on that inference is not recoverable.
///
/// ## Your message is not redacted
///
/// It travels into the report like any other failure text. It is size-capped, but this crate
/// cannot clean it — recognising a secret inside arbitrary prose is not something a library can
/// do. **Do not put credentials in it.**
///
/// A complete implementation lives in `examples/external_provider.rs`.
///
/// [`ProviderError::external`]: crate::error::ProviderError::external
/// [`ExternalErrorKind`]: crate::error::ExternalErrorKind
#[async_trait::async_trait]
pub trait LlmProvider: Send + Sync {
    /// Sends a completion request to the LLM provider.
    ///
    /// # Parameters
    /// - `system_prompt`: The system-level instruction for the LLM.
    /// - `user_prompt`: The user's input content.
    /// - `config`: Completion parameters (max_tokens, temperature).
    ///
    /// # Returns
    /// The LLM's text response.
    ///
    /// # Errors
    ///
    /// Any [`ProviderError`]. Which variant depends on who implements this:
    ///
    /// - **Implementations in this crate** use the transport variants — `Network`, `Timeout`,
    ///   `Auth`, `Http`, `ResponseTooLarge`, `Process`, `NestedSession` — whose fields drive retry
    ///   classification and lineage condemnation.
    /// - **Implementations outside this crate** use [`ProviderError::external`], the only
    ///   constructor reachable from another crate. It names the SHAPE of the failure; the
    ///   consequences stay here.
    ///
    /// [`ProviderError::external`]: crate::error::ProviderError::external
    ///
    /// # Migrating from 3.x
    ///
    /// Two changes, and only two: the **signature** (`Result<String, _>` becomes
    /// `Result<Completion, _>`) and the **return** (`Ok(text)` becomes `Ok(text.into())`) —
    /// plus any helper of your own that returns the old type.
    ///
    /// An implementor that measures nothing gets [`CompletionTelemetry::unmeasured`], which
    /// **says so** rather than reporting zeros. That distinction is the point of the break: a
    /// zero token count that means "nobody looked" is indistinguishable from one that means
    /// "the model emitted nothing", and this crate spent a release learning the difference.
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError>;

    /// Returns the provider's name (e.g., "claude", "claude-cli", "openai").
    fn name(&self) -> &str;

    /// Returns the model identifier (e.g., "claude-sonnet-4-6").
    fn model(&self) -> &str;

    /// The endpoint this provider talks to, if this crate knows it.
    ///
    /// With `Some`, an account refusal (HTTP 401 or 402) seen through this provider condemns
    /// that endpoint for the rest of the run: no candidate reporting the same identity is tried
    /// again, and rotation moves to another endpoint. With `None`, the default, those statuses
    /// keep the route they had in 4.2.0.
    ///
    /// The HTTP providers of this crate return `Some` (`ClaudeProvider`,
    /// `OpenAiCompatibleProvider`, `OllamaProvider`); `ClaudeCliProvider` returns `None`, since
    /// it has no URL, so with the CLI a 401 or 402 keeps the 4.2.0 route.
    ///
    /// # For an implementation outside this crate
    ///
    /// Leave the default. There is no public constructor of [`EndpointId`], so an external
    /// provider cannot return `Some`: it names the shape of a failure, and this crate decides
    /// the consequence.
    ///
    /// # Contract for the implementations in this crate
    ///
    /// - **Constant for the life of the provider.** The value is read on every attempt and
    ///   compared across seats; one that changed after construction would condemn or skip the
    ///   wrong endpoint. Rotating a credential (a secrets manager, say) means building a new
    ///   provider; a run already under way keeps the fingerprint of the old one.
    /// - **Every credential the provider sends enters the fingerprint**: header key, bearer and
    ///   URL userinfo, and a query credential too if a provider ever authenticates that way (the
    ///   URL authority's `endpoint_id` then gains a parameter). Leaving one out merges two
    ///   accounts into one identity, and nothing else would notice.
    fn endpoint(&self) -> Option<EndpointId> {
        None
    }

    /// The output ceiling of the model this provider serves, in tokens, if one was declared.
    ///
    /// When this returns `Some(ceiling)`, the orchestrator asks this provider for
    /// `min(max_tokens, ceiling)` on every attempt, the corrective retry included, and the
    /// report's [`CompletionRecord::cap`](crate::reporting::CompletionRecord::cap) and
    /// [`ProviderError::EmptyCompletion`] carry that value. With `None`, the default, every
    /// attempt asks for [`CompletionConfig::max_tokens`] unchanged, exactly as in 4.2.0.
    ///
    /// A model whose own output ceiling is below `max_tokens` answers a request above it with an
    /// HTTP 400, and a 400 is a transport failure that condemns the model's lineage for all three
    /// seats. Declaring the ceiling avoids sending that request at all.
    ///
    /// The HTTP providers of this crate declare one with `with_output_ceiling`
    /// (`ClaudeProvider`, `OpenAiCompatibleProvider`, `OllamaProvider`). `ClaudeCliProvider`
    /// declares none: the CLI does not expose the output cap, so it keeps the default.
    ///
    /// # Contract for implementations
    ///
    /// - **The ceiling of the model this provider serves**, in tokens.
    /// - **Constant for the life of the provider.** The orchestrator reads it on every attempt;
    ///   a value that changed after construction would cap one attempt and not the next.
    /// - **It only lowers the cap.** A ceiling above `max_tokens` never raises the request.
    /// - **`Some(0)` is not a valid ceiling.** The providers of this crate cannot return it
    ///   (`with_output_ceiling` takes a `NonZeroU32`); an implementation that does breaks this
    ///   contract and makes every attempt ask for `max_tokens = 0`.
    /// - **Every wrapper forwards it** to the provider it wraps, as [`RetryProvider`] does. A
    ///   wrapper that keeps this default hides the ceiling, and the 400 it exists to avoid comes
    ///   back.
    /// - **The provider does not trim on its own.** The orchestrator is the one place that
    ///   applies the ceiling; a caller that invokes [`complete`](Self::complete) directly gets
    ///   the `max_tokens` it passed.
    /// - **The rotation window check uses the same rule.** With the strict context guard on,
    ///   a fallback candidate's measured window has to cover the input estimate plus
    ///   `min(max_tokens, ceiling)`, computed by `window_need` in the rotation module. If the
    ///   meaning of the ceiling changes, the per-attempt cap and that check change together.
    fn output_ceiling(&self) -> Option<u32> {
        None
    }
}

/// Resolves a short Claude model alias to a full model identifier.
///
/// Used by both `ClaudeProvider` (HTTP) and `ClaudeCliProvider` (subprocess).
/// Other providers (Gemini, OpenAI) should implement their own alias resolvers.
///
/// # Aliases
///
/// - `"sonnet"` → `"claude-sonnet-4-6"`
/// - `"opus"` → `"claude-opus-4-7"`
/// - `"haiku"` → `"claude-haiku-4-5-20251001"`
/// - Any string containing `"claude-"` passes through as-is
///
/// # This is what `CompletionConfig::max_tokens` measures its ceiling claim against
///
/// The rustdoc of [`CompletionConfig::max_tokens`] states, with a date, that the three ids
/// above all publish an output ceiling at or above the crate's `32_768` default. That is a
/// snapshot of the Models API on 2026-09-20, tied to THESE THREE ids — moving any one of them
/// to a narrower model reopens that comparison; it is not re-verified automatically here.
///
/// # Errors
///
/// Returns `ProviderError::Auth` if the alias is unknown.
#[cfg(any(test, feature = "claude-api", feature = "claude-cli"))]
pub(crate) fn resolve_claude_alias(model: &str) -> Result<String, ProviderError> {
    match model {
        "sonnet" => Ok("claude-sonnet-4-6".to_string()),
        "opus" => Ok("claude-opus-4-7".to_string()),
        "haiku" => Ok("claude-haiku-4-5-20251001".to_string()),
        m if m.contains("claude-") => Ok(m.to_string()),
        _ => Err(ProviderError::auth_local(format!(
            "unknown model alias: {model}"
        ))),
    }
}

/// Resolves the default model short-name (`"opus"`, `"sonnet"`, `"haiku"`)
/// recommended for the given analysis mode.
///
/// Mirrors Python's `MODE_DEFAULT_MODELS` (MAGI@v2.2.8 `models.py:58-62`).
/// As of v0.4.0 all three modes default to `"opus"` per Python parity.
/// The Claude providers turn the alias into the full model id themselves:
///
/// ```
/// use magi_core::provider::default_model_for_mode;
/// use magi_core::schema::Mode;
///
/// assert_eq!(default_model_for_mode(Mode::Analysis), "opus");
/// ```
///
/// # Arguments
///
/// * `mode` — The analysis mode whose default model alias to return.
///
/// # Returns
///
/// The short alias name (always `"opus"` in v0.4.0). Future versions may
/// route different modes to different defaults without breaking this API.
pub fn default_model_for_mode(mode: Mode) -> &'static str {
    match mode {
        Mode::CodeReview => "opus",
        Mode::Design => "opus",
        Mode::Analysis => "opus",
    }
}

/// The range `operation_budget` must sit in to keep the HANG property this crate promises.
///
/// Derived rather than hardcoded: `[602, 1203)` is only what it gives for the shipped
/// `client_timeout = 600` and `base_delay = 1` (it was `[302, 603)` before `4.2.0` raised the
/// client timeout from 300 s). Writing those literals would make the guard lie for anyone who
/// moves either value — which is the defect this function exists to prevent.
///
/// **This window is about the HANG case only.** A `Retry-After` chain runs on a different clock
/// — `retry_after_cap`, not `client_timeout` — so it is bounded separately; see the test-only
/// `retry_after_hops_within`. Before `4.2.0`, `client_timeout` and `retry_after_cap` happened
/// to both be `300 s`, which made the ceiling LOOK like it also bounded the `Retry-After` path.
/// It never did: that was a coincidence of two independent knobs sharing a value, and it broke
/// the moment only one of them moved.
///
/// - **Floor, `ct + bd + 1`:** the budget is checked AFTER the first attempt. That attempt costs
///   `ct`, and the flat backoff of `Timeout`/`Network` adds `bd`, so the check lands near
///   `ct + bd`. The `+1` makes the comparison strict rather than being a magic number. Below the
///   floor the check cuts there and the **second attempt never starts**, losing the determinism
///   the per-class count was chosen for.
/// - **Ceiling, `2*ct + 2*bd + 1`:** above it the budget would still be standing after a THIRD
///   hang's worth of clock — clock the attempt count already makes unreachable, since a hang
///   chain ends after its second attempt regardless of how much budget is left. A budget past
///   this ceiling costs wall clock the hang case cannot spend.
///
/// It lives in production, not in the test module: reimplementing it beside the tests would give
/// two formulas that can diverge, and the tests would stay green while the guard did something
/// else.
pub(crate) fn budget_window(
    client_timeout: Duration,
    base_delay: Duration,
) -> std::ops::Range<Duration> {
    // Saturating: `base_delay` is a `Duration` a consumer sets directly, so both terms are
    // reachable from a public field. Panicking inside a WARNING path would take down the
    // consumer's process for our own arithmetic.
    let floor = client_timeout
        .saturating_add(base_delay)
        .saturating_add(WINDOW_STRICTNESS_MARGIN);
    let ceiling = client_timeout
        .saturating_mul(2)
        .saturating_add(base_delay.saturating_mul(2))
        .saturating_add(WINDOW_STRICTNESS_MARGIN);
    floor..ceiling.max(floor)
}

/// The `+ 1` of the window formula: what makes the floor comparison strict rather than exact.
///
/// A whole second on a scale of hundreds, so it never competes with the terms it guards.
const WINDOW_STRICTNESS_MARGIN: Duration = Duration::from_secs(1);

/// How many honoured `Retry-After` waits `budget` admits before its reactive check cuts the
/// chain, on a chain made ENTIRELY of honoured waits.
///
/// # This is a SEPARATE axis from [`budget_window`], not a restatement of it
///
/// A `Retry-After` chain's cadence runs on `retry_after_cap`, never on `client_timeout`: each
/// honoured wait REPLACES that attempt's normal backoff rather than adding to it (see
/// `next_backoff` in `crate::backoff`), and is bounded above by
/// `retry_after_cap + crate::backoff::RETRY_AFTER_JITTER`. `base_delay` is not literally what
/// bounds a honoured wait — [`crate::backoff::RETRY_AFTER_JITTER`] is, and it happens to equal
/// the shipped `base_delay` (both `1 s`) — but this function is a derivation PIN over the same
/// `RetryConfig` fields [`budget_window`] already takes, in the same style: informative, never
/// read at request time, and cheap to re-check when either input moves.
///
/// # Parameters
///
/// * `budget` — the operation budget the chain must stay under.
/// * `retry_after_cap` — the ceiling a single honoured wait is held to.
/// * `base_delay` — the per-hop margin, standing in for the jitter a real honoured wait adds; see
///   above.
///
/// # Returns
///
/// The number of full hops (`retry_after_cap + base_delay` each) that fit inside `budget`,
/// by integer division: `budget / (retry_after_cap + base_delay)`. `budget == Duration::MAX`
/// returns `u32::MAX` rather than overflowing the division; a `retry_after_cap + base_delay`
/// that rounds to zero whole seconds also returns `u32::MAX`, since a zero-length hop would
/// otherwise divide by zero.
///
/// With the shipped `4.2.0` defaults (`900 s` / `300 s` / `1 s`) this is `2`; with the `4.0.0`
/// triple (`450 s` / `300 s` / `1 s`) it was `1`. The count grew when `4.2.0` doubled the budget
/// alongside `client_timeout` while `retry_after_cap` stayed — the two hop counts used to
/// coincide only because `client_timeout` and `retry_after_cap` were both `300 s`.
//
// `#[cfg(test)]`: its one and only consumer is, by design,
// `the_budget_now_admits_two_honoured_retry_after_waits_not_one` below — same reasoning as
// `MIN_MEASURED_TOK_S`. Nothing in production code needs the hop count at request time; the
// test is the caller, in the same crate, and removing it fails loudly.
#[cfg(test)]
pub(crate) fn retry_after_hops_within(
    budget: Duration,
    retry_after_cap: Duration,
    base_delay: Duration,
) -> u32 {
    if budget == Duration::MAX {
        return u32::MAX;
    }
    let hop_secs = retry_after_cap.saturating_add(base_delay).as_secs();
    if hop_secs == 0 {
        return u32::MAX;
    }
    u32::try_from(budget.as_secs() / hop_secs).unwrap_or(u32::MAX)
}

/// Named default values (no magic numbers).
const DEFAULT_MAX_RETRIES: u32 = 3;
/// Retries for a class in `limited_retry_classes`, giving two attempts in total.
///
/// One rather than zero: a `Timeout` condemns the lineage run-wide, so rotating on the first
/// hang takes that lineage from the other two mages over a transient spike. The second retry
/// buys almost nothing — an endpoint that hung twice is not having a spike.
const DEFAULT_LIMITED_MAX_RETRIES: u32 = 1;
const DEFAULT_BASE_DELAY: Duration = Duration::from_secs(1);
const DEFAULT_CAP: Duration = Duration::from_secs(60);
const DEFAULT_RETRY_AFTER_CAP: Duration = Duration::from_secs(300);
/// The retry chain's BACKSTOP, not its operating limit.
///
/// # Why 900 and not any other number
///
/// With the per-class attempt count binding (see `DEFAULT_LIMITED_MAX_RETRIES`), the count cuts
/// the chain before this budget does: its only check lands at roughly 601 s and does not fire on
/// the normal path. It exists so that if something escapes the count, the abandonment is TYPED
/// (`AbandonReason::OperationBudgetExhausted`) rather than an opaque timeout cut.
///
/// # The hang property lives in a window; the `Retry-After` path is a SEPARATE axis
///
/// `[602, 1203)` — [`budget_window`] for the shipped `client_timeout` of `600 s` (it was
/// `[302, 603)` against a `300 s` client timeout before `4.2.0` raised both together) — is the
/// range that keeps the HANG property:
///
/// - **Floor (602):** the check after the first attempt must NOT cut, so the second attempt of a
///   hang actually runs. That is the determinism the attempt count was chosen for.
/// - **Ceiling (1203):** bounds a third hang's worth of clock, which the attempt count already
///   makes unreachable for the hang case — a budget past it costs nothing there.
///
/// **The `Retry-After` path does NOT run on this window** — its cadence is `retry_after_cap`
/// (unchanged at `300 s`), independent of `client_timeout`; see the test-only
/// `retry_after_hops_within`. Each honoured wait REPLACES that attempt's normal backoff rather
/// than adding to it, bounded above by `retry_after_cap + jitter` ≈ `301 s`, so this budget's
/// reactive check lands near `k × 301 s` for the `k`-th honoured wait. At `900 s` that admits
/// TWO honoured waits and cuts at the THIRD check (~903 s); before `4.2.0` the `450 s` budget
/// admitted only ONE and cut at the SECOND check (~604 s) — the count grew because
/// `client_timeout` doubled while `retry_after_cap` did not, and the two hop counts used to
/// coincide only because both knobs happened to equal `300 s`.
///
/// A value below the floor costs the second attempt, silently. Above the ceiling costs wall
/// clock the hang case cannot spend, and separately moves the `Retry-After` cut later by one
/// hop each time the gap between `client_timeout` and `retry_after_cap` widens further — real,
/// but not silent: it shows up as a slower abandonment, never as a lost property.
///
/// **Only the floor is reported.** Losing the second attempt is silent and irreversible within a
/// run; being above the ceiling costs wall clock and is exactly what raising `client_timeout`
/// produces — which the local-deployment guidance prescribes as step one. A notice that fires on
/// a configuration the crate's own documentation instructs gets filtered, taking the real case
/// with it.
const DEFAULT_OPERATION_BUDGET: Duration = Duration::from_secs(900);

/// Default **total** request timeout for the HTTP providers.
///
/// Total, not connect or read: the failure mode that matters — a model that
/// accepts the connection, returns headers, and then **hangs generating** — is
/// caught by no connect-timeout, and a read-timeout resets on each byte.
///
/// # Who this covers, at the raised `32_768`-token default (`4.2.0`)
///
/// 600 s covers every measured model at `>= 55` token/s (`glm-5.2` at 72, `qwen3.5:397b` at 77,
/// `kimi-k3` at 95, `deepseek-v4-pro`/`minimax-m3` above 140) — see
/// `MIN_MEASURED_TOK_S`, the derivation pin this value is checked against. It does **not**
/// cover `kimi-k2.6`, measured at 36-51 tok/s on the real prompt: at that speed the default cap
/// alone needs 650-910 s, above this timeout. That is declared, not silently accepted — two
/// remedies, both measured on that model: raise this provider's own timeout via
/// `with_timeout`, or set [`ReasoningControl::Disabled`], which closed the same seat in ~12 000
/// completion tokens and ~270 s by moving it out of the slow, verbose reasoning channel
/// entirely.
///
/// Generous for an LLM completion regardless; who needs more uses the provider's
/// `with_timeout` constructor. `Duration::MAX` means "no timeout".
pub const DEFAULT_CLIENT_TIMEOUT: Duration = Duration::from_secs(600);

/// The slowest measured generation speed (tokens/second) the shipped [`DEFAULT_CLIENT_TIMEOUT`]
/// is declared to cover at the shipped [`CompletionConfig::max_tokens`] default of `32_768`.
///
/// # This is a derivation PIN, dated 2026-09-20 — it is NOT a runtime guard
///
/// The crate cannot know a model's generation speed before it runs, so this constant is never
/// read at request time; it exists only so that raising the cap or lowering the client timeout
/// without re-checking this relation goes RED in
/// `the_client_timeout_covers_the_default_cap_at_the_measured_floor_speed`, instead of shipping
/// a cap the client timeout cannot reach. Raising `max_tokens` without that test turning red is
/// what `4.1.0` almost did.
///
/// `kimi-k2.6`, measured at 36-51 tok/s on a real system prompt and payload, sits below this
/// floor and is a KNOWN, DECLARED gap — see [`DEFAULT_CLIENT_TIMEOUT`] for its two remedies.
/// This pin covers the rest of the measured pool, not every model that might ever be configured.
//
// `#[cfg(test)]`: its one and only consumer is, by design,
// `the_client_timeout_covers_the_default_cap_at_the_measured_floor_speed` below — nothing in
// production code reads a speed pin that exists to be checked at compile-review time, never at
// request time. Gating it out of non-test builds is not hiding a missing caller; the test IS the
// caller, in the same crate, and `cargo test --all-features` fails loudly if it is ever removed.
#[cfg(test)]
pub(crate) const MIN_MEASURED_TOK_S: u64 = 55;

/// Retry configuration for [`RetryProvider`].
///
/// Set **only at construction** and then immutable: there is no public way to
/// mutate it afterwards, so that the dangerous-configuration warnings cannot be
/// evaded.
///
/// `RetryConfig` is `#[non_exhaustive]`: build it from [`Default`] and then
/// adjust fields (the struct-literal `RetryConfig { .. }` does not compile
/// outside the crate — that is the 2.0 migration pattern).
///
/// # The COUNT is the operating limit; this budget is a backstop
///
/// This inverts what an earlier reading of these fields suggested, so it is said plainly rather
/// than left to be inferred.
///
/// [`limited_retry_classes`] caps the attempts for the classes that can each burn a whole client
/// timeout, and that count cuts the chain **before** [`operation_budget`] does: with the shipped
/// defaults the budget's only check lands at roughly 301 s and **does not fire** on the normal
/// path. The budget exists so that if something escapes the count, the abandonment is **typed**
/// (`AbandonReason::OperationBudgetExhausted`) instead of an opaque cut — not to be the thing
/// that ends an ordinary chain.
///
/// Reading it the other way round leads to tuning the budget expecting the attempt count to
/// follow, which it will not.
///
/// # Layering against the per-agent timeout — the defaults DO satisfy it
///
/// The ceiling must cover the worst case of one chain:
///
/// ```text
/// MagiConfig::timeout >= (1 + limited_max_retries) * client_timeout + backoffs
/// ```
///
/// Which the defaults meet for a HOMOGENEOUS limited-class chain: `2 * 600 + 1 = 1201 s` against
/// a `1320 s` ceiling (`4.2.0` re-derived both together from `601 s`/`660 s` when the client
/// timeout doubled from 300 s). A pure `Retry-After` chain runs a different, SEPARATE check —
/// see `DEFAULT_OPERATION_BUDGET`'s own rustdoc — and at the shipped budget cuts at ~903 s,
/// comfortably under this ceiling too.
///
/// **A MIXED chain does not fit, and the ceiling cuts first.** A `429` is not attempt-limited, so
/// it keeps the general count and each honoured `Retry-After` runs in full. The bound is
///
/// ```text
/// operation_budget + max(client_timeout, retry_after_cap + jitter)
/// ```
///
/// = `1500 s` with the shipped values (`900 + max(600, 301)`). **The binding term is whichever
/// of the two is larger**, and either can be: raising `retry_after_cap` past `client_timeout`
/// flips which one binds, so writing it as `budget + client_timeout` would name the wrong
/// parameter for that consumer. At the SHIPPED values it is no longer a close call the way it
/// was before `4.2.0`: `client_timeout` (600 s) clearly exceeds `retry_after_cap + jitter`
/// (301 s), where the two used to sit close enough (300 s vs 301 s) to look tied. Above the
/// ceiling either way, so the outer timeout ends it and the abandonment is opaque rather than
/// the typed `AbandonReason::OperationBudgetExhausted`. That trade is deliberate — see
/// [`MagiConfig::timeout`] — and is stated rather than left as an implied guarantee.
///
/// **The older form — `operation_budget + client_timeout <= MagiConfig::timeout` — is
/// deliberately NOT satisfied** (`900 + 600 = 1500 > 1320`), and that is not an oversight. It was
/// written when this budget was the binding limit; adding a backstop to a worst case it cannot
/// reach would charge about 50 minutes per seat of ceiling the chain can never use (the same
/// waste that was ~25 minutes before `4.2.0` doubled every term in this relation together).
///
/// Said here as well as on [`MagiConfig::timeout`] deliberately: whoever tunes retries does not
/// necessarily read the orchestrator's config, and a layering rule documented on one side only is
/// a rule that gets broken from the other.
///
/// [`MagiConfig::timeout`]: crate::orchestrator::MagiConfig::timeout
/// [`limited_retry_classes`]: RetryConfig::limited_retry_classes
/// [`operation_budget`]: RetryConfig::operation_budget
///
/// ```
/// use magi_core::prelude::*;
/// use std::time::Duration;
///
/// let mut cfg = RetryConfig::default();
/// cfg.max_retries = 5;
/// cfg.cap = Duration::from_secs(30);
///
/// assert_eq!(cfg.max_retries, 5);
/// assert_eq!(cfg.cap, Duration::from_secs(30));
/// // The rest of the defaults still apply.
/// assert_eq!(cfg.base_delay, Duration::from_secs(1));
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RetryConfig {
    /// Maximum retries after the first failure.
    pub max_retries: u32,
    /// Base wait. `ZERO` disables **both the pause and the jitter** — see warnings.
    pub base_delay: Duration,
    /// Ceiling for our own backoff. Mandatory: there is no "no ceiling".
    pub cap: Duration,
    /// Maximum `Retry-After` we accept obeying; exceeding it abandons.
    ///
    /// The `Retry-After` header is parsed in **whole seconds** (RFC 7231
    /// delta-seconds), so this cap is compared at whole-second granularity: a
    /// **sub-second** `retry_after_cap` (e.g. 500 ms) rounds down to 0 s, which
    /// makes **every** positive `Retry-After` (>= 1 s) exceed it and abandon.
    /// Use whole-second values; `ZERO` is the explicit "ignore the header" opt-out.
    pub retry_after_cap: Duration,
    /// Hard cap on the total retry time. `Duration::MAX` disables it.
    ///
    /// `Duration::ZERO` is **not** the opt-out: since the check is reactive
    /// (`elapsed >= budget` before each attempt), a zero budget is already met
    /// on the first check and yields **zero retries** — it behaves like
    /// `max_retries = 0`, not "start now". It is legitimate but almost always a
    /// mistake. It now DOES warn — the floor guard added in `4.0.0` names this field
    /// directly, since `0` is below any floor — where before the symptom only showed up
    /// at runtime. For "no cap" use `Duration::MAX`, which the guard skips.
    ///
    /// # The floor this value must respect
    ///
    /// ```text
    /// operation_budget >= client_timeout + base_delay + 1
    /// ```
    ///
    /// With the shipped `client_timeout` of 600 s and `base_delay` of 1 s that is **602 s**, and
    /// the shipped `900` clears it. Below the floor the budget's first check cuts before the
    /// second attempt of a hang starts, losing the determinism the per-class attempt count exists
    /// for — silently, which is why the crate warns.
    ///
    /// **The warning computes that floor from the SHIPPED client timeout.** It cannot see yours:
    /// `client_timeout` belongs to each provider's HTTP client, not to this type. If you raised
    /// it, substitute your own value into the formula above — your real floor is higher, and the
    /// guard will not tell you.
    ///
    /// There is no upper bound worth warning about: a budget above the window lets a `Retry-After`
    /// chain run one check longer, which costs wall clock — and, on a mixed chain, can push the
    /// total past the agent ceiling, where the abandonment stops being typed. That is a real
    /// consequence rather than "nothing else", but it is not a silent one: it shows up as a
    /// timeout, and it is what raising `client_timeout` produces, so warning on it would fire on
    /// the configuration this crate's own guidance prescribes.
    pub operation_budget: Duration,
    /// Classes that use **flat** backoff instead of exponential.
    pub flat_classes: Vec<RetryClass>,
    /// Classes whose attempt count is [`limited_max_retries`] instead of [`max_retries`].
    ///
    /// Default: `[Timeout, Network]` — the two classes that can consume a whole client timeout
    /// per attempt. `Timeout` does so by definition: the model accepted the connection and kept
    /// generating. `Network` does so in its pathological case — a packet dropped in silence
    /// (firewall drop, host down), as opposed to the immediate refusal — so it belongs here too.
    /// Leaving it out would leave an undeclared hybrid regime: deterministic for one, time-bound
    /// for the other.
    ///
    /// # Orthogonal to [`flat_classes`], which is why a class can be in both
    ///
    /// That one governs the SHAPE of the backoff; this one governs HOW MANY attempts happen.
    /// `Timeout` appearing in both is expected rather than a conflict.
    ///
    /// # A `Vec`, not a map
    ///
    /// [`RetryClass`] derives neither `Ord` nor `Hash`, so a `BTreeMap`/`HashMap` key would
    /// require adding derives to a public type for a granularity nobody has asked for. It is
    /// also `#[non_exhaustive]`: a list with a fallback to the general count absorbs future
    /// classes without a further rule.
    ///
    /// [`limited_max_retries`]: RetryConfig::limited_max_retries
    /// [`max_retries`]: RetryConfig::max_retries
    /// [`flat_classes`]: RetryConfig::flat_classes
    pub limited_retry_classes: Vec<RetryClass>,
    /// Retries allowed for a class in [`limited_retry_classes`]. Default `1`, giving 2 attempts.
    ///
    /// # Why one and not zero
    ///
    /// A `Timeout` condemns the lineage run-wide, so rotating on the first hang takes that
    /// lineage away from the OTHER two mages over a transient load spike. One retry buys that
    /// second chance for one client timeout; a second buys almost nothing, because an endpoint
    /// that hung twice in a row is not having a spike.
    ///
    /// # Zero is legitimate and is not rejected
    ///
    /// "Do not retry, rotate straight away" is a valid choice. This crate imposes no artificial
    /// ceilings on the consumer's deployment.
    ///
    /// # It cannot usefully exceed [`max_retries`]
    ///
    /// The retry loop is bounded by `0..=max_retries`, so a larger value here is capped there and
    /// the limited classes get `max_retries + 1` attempts rather than the number asked for.
    /// The crate reports that through its dangerous-configuration warnings rather than clamping
    /// it: silently correcting a consumer's configuration is what this type refuses to do.
    ///
    /// [`max_retries`]: RetryConfig::max_retries
    ///
    /// [`limited_retry_classes`]: RetryConfig::limited_retry_classes
    pub limited_max_retries: u32,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: DEFAULT_MAX_RETRIES,
            base_delay: DEFAULT_BASE_DELAY,
            cap: DEFAULT_CAP,
            retry_after_cap: DEFAULT_RETRY_AFTER_CAP,
            operation_budget: DEFAULT_OPERATION_BUDGET,
            flat_classes: vec![RetryClass::Timeout, RetryClass::Network],
            limited_retry_classes: vec![RetryClass::Timeout, RetryClass::Network],
            limited_max_retries: DEFAULT_LIMITED_MAX_RETRIES,
        }
    }
}

impl RetryConfig {
    /// Returns the detected dangerous combinations, in human-readable text.
    ///
    /// **We warn, we do not correct**: bounding the consumer's configuration
    /// "for their own good" would change behavior silently — exactly the problem
    /// we want to avoid.
    pub(crate) fn dangerous_settings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.base_delay.is_zero() {
            out.push(format!(
                "base_delay = 0: {} consecutive retries with no pause and NO JITTER",
                self.max_retries
            ));
        }
        if self.retry_after_cap.is_zero() {
            // Same principle as the other two zeros: it SILENTLY disables honoring
            // `Retry-After` entirely — not even an unintelligible header aborts.
            // Legitimate (it is the explicit opt-out) but almost always a mistake.
            out.push(
                "retry_after_cap = 0: the `Retry-After` header is ignored entirely".to_string(),
            );
        }
        if self.cap.is_zero() {
            out.push("cap = 0: every wait is zero, no pause and NO JITTER".to_string());
        }
        if self.retry_after_cap >= self.operation_budget {
            // ONE honoured wait consuming the whole budget is the misconfiguration; a CHAIN of
            // them being cut by the budget is the design (that is what the budget's window is
            // for), so comparing the accumulated chain here would fire on this crate's own
            // defaults and be silenced on day one.
            //
            // What actually happens, pinned by `test_honored_retry_after_can_overrun_a_small_budget`:
            // the budget is checked at the TOP of an iteration and the honoured sleep runs at the
            // BOTTOM, so the wait is never interrupted. A wait at least as long as the budget
            // therefore RUNS IN FULL, overruns the budget by up to `cap - budget`, and the chain
            // abandons at the NEXT check — so the chain gets at most one of them.
            //
            // `>=` rather than `>` because equality already produces that.
            out.push(format!(
                "retry_after_cap ({:?}) >= operation_budget ({:?}): one honored Retry-After runs in full and overruns the budget, so the chain gets at most one of them before abandoning",
                self.retry_after_cap, self.operation_budget
            ));
        }
        // The budget's window. Everything it needs is here EXCEPT the client timeout, which
        // belongs to each provider's HTTP client and is not visible from this struct, so the
        // shipped default is the reference.
        //
        // That assumption travels in the MESSAGE, not in this comment. A consumer who raised
        // their own client timeout — which the local-deployment guidance tells them to do FIRST
        // — would otherwise get a window computed for a timeout they no longer use: a false
        // negative for the genuinely broken case, and a false positive for a correct one. The
        // formula is spelled out for the same reason: `budget_window` is `pub(crate)`, so
        // pointing the reader at it would name an item they cannot reach.
        let ct = DEFAULT_CLIENT_TIMEOUT;
        let bd = self.base_delay;
        let window = budget_window(ct, bd);
        let budget = self.operation_budget;
        // Only the FLOOR is reported, and that asymmetry is the point.
        //
        // Below it, the budget cuts before the second attempt of a hang starts — a silent loss of
        // the determinism the per-class count exists for.
        //
        // ABOVE the ceiling costs wall clock — and on a mixed chain can push the total past the
        // agent ceiling, where the abandonment stops being typed. Real, but not silent: it shows
        // up as a timeout. And it is exactly what raising the
        // client timeout produces — which the local-deployment guidance tells the consumer to do
        // FIRST. Warning there fires on the configuration this crate's own rustdoc prescribes,
        // and a notice that is noisy on correct configurations gets filtered, taking the genuinely
        // broken case with it. That is the pattern F-10 was rewritten to remove; reintroducing it
        // one guard later would be the same mistake.
        if self.operation_budget != Duration::MAX && budget < window.start {
            out.push(format!(
                "operation_budget ({budget:?}) is below {:?}, the floor for the DEFAULT client timeout of {ct:?}: the budget cuts before the second attempt of a hang starts. If you set a different client timeout ct, your floor is ct + {bd:?} + {WINDOW_STRICTNESS_MARGIN:?}",
                window.start
            ));
        }
        if self.limited_max_retries > self.max_retries {
            // The retry loop is bounded by `0..=max_retries`, so a larger limited count is capped
            // there and the consumer gets fewer attempts than they asked for, with nothing saying
            // so. Reported rather than clamped: correcting a consumer's configuration silently is
            // what this type's own rustdoc refuses to do.
            out.push(format!(
                "limited_max_retries ({}) is above max_retries ({}): the retry loop is bounded by max_retries, so the limited classes get {} attempts rather than the {} asked for",
                self.limited_max_retries,
                self.max_retries,
                self.max_retries.saturating_add(1),
                self.limited_max_retries.saturating_add(1)
            ));
        }
        out
    }

    // NOTE: there is no `dangerous_settings_with_timeout`. See the retry loop:
    // the "budget < timeout" condition is detected by its **runtime symptom**,
    // not by comparing config (the trait does not expose the wrapped timeout).
}

/// Opt-in retry wrapper for any `LlmProvider`.
///
/// # Concurrency
///
/// Shared across tasks via `Arc` and `complete` takes `&self`: it has **no
/// interior mutable state** — no RNG, no counters. All per-attempt state lives
/// on the stack. *Putting the RNG in a field would force a `Mutex` and serialize
/// concurrent callers exactly where the jitter exists to make them independent.*
///
/// Implements `LlmProvider` itself, making it transparent to consumers.
pub struct RetryProvider {
    inner: Arc<dyn LlmProvider>,
    config: RetryConfig,
}

impl RetryProvider {
    /// Creates a `RetryProvider` with the default configuration.
    ///
    /// # Parameters
    /// - `inner`: The provider to wrap with retry logic.
    pub fn new(inner: Arc<dyn LlmProvider>) -> Self {
        Self::with_config(inner, RetryConfig::default())
    }

    /// Creates a `RetryProvider` with explicit configuration.
    ///
    /// Emits a `tracing` warning if the combination is dangerous (an internal
    /// `dangerous_settings` check). The warning is emitted **once per
    /// constructed provider**: since the config is immutable, no `AtomicBool` or
    /// rate-limit is needed.
    ///
    /// # Parameters
    /// - `inner`: The provider to wrap with retry logic.
    /// - `config`: The retry configuration.
    pub fn with_config(inner: Arc<dyn LlmProvider>, config: RetryConfig) -> Self {
        for warning in config.dangerous_settings() {
            tracing::warn!(target: "magi_core::retry", "{warning}");
        }
        Self { inner, config }
    }

    /// Read-only access to the effective configuration.
    pub fn config(&self) -> &RetryConfig {
        &self.config
    }
}

/// Determines whether a `ProviderError` is transient and should be retried.
///
/// Retryable errors:
/// - `Timeout`: Provider did not respond in time.
/// - `Network`: DNS, connection refused, etc.
/// - `Http` with a status in [`TRANSIENT_STATUSES`]: the 5xx family covers local server
///   cold-start, `408` is a server-side request timeout, and `529` is Anthropic's
///   documented `overloaded_error`, retryable with backoff. The prose deliberately
///   carries no count of the entries — a count is a transcription of the table, and
///   single-sourcing it is the point.
/// - `External` whose `kind` its own arm admits, and `ResponseContract` whose cause its own arm
///   admits. These two are listed because they are the classes [`is_mage_local`] also answers
///   true for, and the guarantee that an abandoned retry of a mage-local class returns its
///   original error bites only where both predicates do — the kinds and causes are
///   deliberately not transcribed here, for the same reason the status list is not.
///
/// Non-retryable errors:
/// - `Auth`: Invalid credentials won't become valid on retry.
/// - `Process`: CLI subprocess failure.
/// - `NestedSession`: Structural environment issue.
/// - `Http` with any other status code (e.g., 400, 403, 404).
/// - `InvalidConfig`: the same configuration fails the same way.
/// - `RetryAbandoned`: the retry chain has already ended.
/// - `ResponseTooLarge`, `EmptyCompletion`, `NoGeneration` and `ContextLengthExceeded`: a second
///   attempt sends the same request and gets the same answer.
/// - `External` and `ResponseContract` whose kind or cause their arm does not admit.
///
/// The match below is exhaustive with no catch-all, so it is the authority; this list follows it.
#[deny(clippy::wildcard_enum_match_arm)]
pub(crate) fn is_retryable(error: &ProviderError) -> bool {
    match error {
        ProviderError::Timeout { .. } | ProviderError::Network { .. } => true,
        ProviderError::Http { status, .. } => TRANSIENT_STATUSES.contains(status),
        // Exhaustive on purpose — the catch-all this replaced would have silently classified any
        // new variant as "never retry", which for a transient shape is the wrong answer and would
        // fail no test. A new variant must now break the build until someone decides.
        ProviderError::Auth { .. }
        | ProviderError::Process { .. }
        | ProviderError::NestedSession
        | ProviderError::RetryAbandoned { .. }
        // A server that sent an oversized body will send it again: retrying spends budget the
        // rotation needs to try a DIFFERENT lineage.
        | ProviderError::ResponseTooLarge { .. } => false,
        // The third party named a SHAPE; the decision is made here. `Other` is deliberately not
        // retryable: the escape hatch must not become a way to buy retries by declining to
        // classify.
        //
        // An explicit match with NO catch-all, for the same reason the outer one has none. A
        // `matches!` reads as exhaustive and is not: it is an `_ => false` wearing better
        // clothes, so a new shape would arrive classified as non-retryable in silence — the
        // precise defect `4.0.0` removed one level up. Inside the crate that defines it,
        // `#[non_exhaustive]` does not block exhaustiveness, so this costs nothing and makes the
        // compiler demand a decision.
        ProviderError::External { kind, .. } => match kind {
            ExternalErrorKind::Network
            | ExternalErrorKind::Timeout
            | ExternalErrorKind::RateLimit
            | ExternalErrorKind::ServerError => true,
            ExternalErrorKind::Auth | ExternalErrorKind::Other => false,
        },
        // Retrying an empty completion reproduces it by construction — same request, same
        // budget, same nothing — and that is measured, not assumed. `NoGeneration` is OUR bad
        // request: four identical attempts would only delay the diagnosis while burning the
        // chain the rotation needs.
        ProviderError::EmptyCompletion { .. } | ProviderError::NoGeneration { .. } => false,
        ProviderError::ContextLengthExceeded { .. } => false,
        // The same configuration fails the same way: nothing a second attempt could change.
        ProviderError::InvalidConfig { .. } => false,
        // The two contract causes split, and they split on whether asking again can return
        // something different. It can for a body that arrived unreadable — a cut connection, a
        // proxy that clipped the response — and it cannot for a body that parsed fine and
        // deliberately carried no message.
        ProviderError::ResponseContract { reason, .. } => match reason {
            ResponseContractCause::Unreadable => true,
            // Neither of these changes on a second try: one carried no message on purpose, and
            // the other follows the same redirect chain to the same refusal.
            ResponseContractCause::NoMessage | ResponseContractCause::RedirectRefused => false,
        },
    }
}

/// Upper bound for a composed transport error message, in bytes.
// Serves the HTTP providers only. Gated with them rather than left ungated: with no HTTP
// provider compiled in there is nothing to compose an error for, and an item that is dead
// under a supported feature set is a warning the default gate run reports.
#[cfg(any(feature = "claude-api", feature = "openai-compat"))]
pub(crate) const MAX_TRANSPORT_MESSAGE_BYTES: usize = 2000;

/// Builds a provider error message from parts this crate controls.
///
/// # Why compose instead of interpolating the client's error
///
/// An HTTP client's error text embeds the URL it was given, which may carry credentials. Composing
/// from an already-redacted rendering plus the *causes* keeps every bit of diagnostic value and
/// drops exactly the part that can leak.
///
/// # Why the order matters
///
/// Operation and endpoint come first, so when the cap bites it eats the tail of the cause chain —
/// the least critical part — and never the endpoint, which is the first thing a reader needs.
#[cfg(any(feature = "claude-api", feature = "openai-compat"))]
pub(crate) fn compose_transport_message(op: &str, redacted_url: &str, cause_chain: &str) -> String {
    let head = format!("{op} for {redacted_url}");
    // ONE cap, applied to whatever was composed. Returning the head early when there is no cause
    // chain skipped the bound entirely, so a pathological URL produced an unbounded message — the
    // cap held only on the path that happened to have a suffix.
    let full = if cause_chain.is_empty() {
        head
    } else {
        format!("{head}: {cause_chain}")
    };
    if full.len() <= MAX_TRANSPORT_MESSAGE_BYTES {
        return full;
    }
    crate::error::mark_within_cap(&full, MAX_TRANSPORT_MESSAGE_BYTES)
}

/// Joins an error's `source()` chain, **starting at the first source**.
///
/// The top-level error is skipped on purpose: an HTTP client's `Display` interpolates the URL. Its
/// causes (transport, I/O) describe the failure without it.
///
/// Lives here rather than in the provider-URL module because it takes `&dyn Error` and touches no
/// HTTP type; that module's transport mappers call it. Duplicating it would put two definitions on
/// the one path that produces error text.
#[cfg(any(feature = "claude-api", feature = "openai-compat"))]
pub(crate) fn cause_chain(e: &dyn std::error::Error) -> String {
    let mut parts = Vec::new();
    let mut cur = e.source();
    while let Some(c) = cur {
        parts.push(c.to_string());
        cur = c.source();
    }
    parts.join(": ")
}

/// Whether a failure condemns only the seat that saw it, or the lineage run-wide.
///
/// It lives here, beside [`is_retryable`], and not with the type: this crate's classifiers
/// over `&ProviderError` all live with their consumer, while `impl ProviderError` holds only
/// constructors. It answers a question about CONSEQUENCE, and consequences are the core's to
/// decide.
///
/// Its one production caller is `abandon`, which asks whether wrapping this error would cost
/// the core information it needs. The orchestrator's outcome mapper does NOT call it: it
/// encodes the same rule in its own exhaustive match, deliberately, so a new variant still
/// breaks compilation there. Two writings of one rule, held together by the consistency test
/// over the characterization rows rather than by a shared call.
///
/// # Why an exhaustive `match` and never `matches!`
///
/// A `matches!` carries an implicit catch-all, so adding a variant to `ProviderError` would
/// leave this returning `false` **without breaking compilation** — the exact defect `4.0.0`
/// removed from the outcome mapper, reintroduced for ergonomics. Written out, a thirteenth
/// variant does not compile until someone decides its consequence, and that is the whole
/// mechanism.
///
/// # Declared limit
///
/// The `External` and `ResponseContract` arms are deliberately wide on their inner cause, so a
/// seventh `ExternalErrorKind` or a fourth `ResponseContractCause` compiles silently and
/// inherits the mage-local answer. For `External` that inheritance is correct — the reason
/// holds for every kind — but it is an inherited decision, not one the compiler forces. What
/// does force the edit is the characterization apparatus's `enumerated`, whose inner matches
/// are exhaustive over both causes: a seventh kind does not compile until someone opens it.
/// The row ceiling beside it is weaker than that and says so in its own comment.
#[deny(clippy::wildcard_enum_match_arm)]
pub(crate) fn is_mage_local(err: &ProviderError) -> bool {
    match err {
        ProviderError::External { .. } => true,
        ProviderError::ResponseContract { .. } => true,
        ProviderError::ResponseTooLarge { .. } => true,
        ProviderError::EmptyCompletion { .. } => true,
        // No request was sent, so it says nothing about the lineage or the endpoint the other
        // seats use.
        ProviderError::InvalidConfig { .. } => true,
        ProviderError::Http { .. } => false,
        ProviderError::Network { .. } => false,
        ProviderError::Timeout { .. } => false,
        ProviderError::Auth { .. } => false,
        ProviderError::Process { .. } => false,
        ProviderError::NestedSession => false,
        ProviderError::RetryAbandoned { .. } => false,
        ProviderError::NoGeneration { .. } => false,
        ProviderError::ContextLengthExceeded { .. } => false,
        // The FOURTEEN variants, enumerated. No `_`.
    }
}

/// The ONLY site in this crate that constructs [`ProviderError::RetryAbandoned`].
///
/// A mage-local class comes back **unwrapped**, so the core classifies it by its own row and
/// condemns one seat instead of the lineage. Every other class keeps the typed abandonment,
/// where the reason IS the diagnosis.
///
/// This is not new behaviour so much as a symmetry: the loop's retries-exhausted exit already
/// returns the original error. What this closes is the asymmetry between exits of the same
/// loop. (No offset is quoted on purpose — an offset is a checkable claim that goes stale on
/// the next edit, and this one already had.)
///
/// `orig` is an `Option` because the budget exit runs at the TOP of the iteration, before the
/// attempt, where the live error is `last_error`.
///
/// # The text channel this widens
///
/// A mage-local class comes back carrying its own text, and for `External` that text was
/// written by somebody else's provider implementation. Before this, it left through
/// `RetryAbandoned`, which carries none. The channel is **bounded at construction** — the
/// `external` constructor caps it — and nothing here re-expands it; a test pins that.
///
/// `ResponseContract.detail` is not a second such channel: this crate authors it, it arrives
/// already redacted, and it is capped by character count.
///
/// # The `None` case
///
/// Unreachable by construction — `attempt > 0` implies a previous attempt, and every failure
/// assigns `last_error` — but it is **not taken silently**. Were it taken, a class this
/// function promises is mage-local would exit wrapped and condemn the lineage run-wide, which
/// is the defect it exists to prevent: the fallback points in the dangerous direction. It is
/// signalled in the same form the post-loop already uses for the same impossibility — a
/// `debug_assert!` so it is loud in development and an honest degradation in release, since a
/// library does not bring down its consumer's process over its own bug — plus a `warn!`,
/// because unlike the post-loop this fallback CHANGES the consequence for a lineage.
fn abandon(orig: Option<ProviderError>, reason: AbandonReason, attempts: u32) -> ProviderError {
    // Captured BEFORE the `match`, which consumes `orig`: a `debug_assert!` over a variable is
    // an expression, while one over `false` is a constant, and that is what clippy rejects.
    let orig_was_some = orig.is_some();
    match orig {
        Some(e) if is_mage_local(&e) => e,
        // Every variant is listed, because the guard above does not count towards
        // exhaustiveness: a new `ProviderError` variant stops the build here and has to decide
        // how an abandoned chain that ended on it is reported.
        Some(
            ProviderError::Http { .. }
            | ProviderError::Network { .. }
            | ProviderError::Timeout { .. }
            | ProviderError::Auth { .. }
            | ProviderError::Process { .. }
            | ProviderError::NestedSession
            | ProviderError::ResponseTooLarge { .. }
            | ProviderError::RetryAbandoned { .. }
            | ProviderError::External { .. }
            | ProviderError::ResponseContract { .. }
            | ProviderError::EmptyCompletion { .. }
            | ProviderError::NoGeneration { .. }
            | ProviderError::ContextLengthExceeded { .. }
            | ProviderError::InvalidConfig { .. },
        ) => ProviderError::RetryAbandoned { reason, attempts },
        None => {
            debug_assert!(
                orig_was_some,
                "abandon() without original error: can make a mage-local class run-wide"
            );
            tracing::warn!(
                target: "magi_core::retry",
                attempts,
                "abandoning with no original error: run-wide by fallback, not by classification"
            );
            ProviderError::RetryAbandoned { reason, attempts }
        }
    }
}

/// HTTP statuses considered transient (worth retrying).
const TRANSIENT_STATUSES: &[u16] = &[408, 429, 500, 502, 503, 504, 529];

/// Maps a [`ProviderError`] to its [`RetryClass`].
///
/// # Compiler-enforced synchronization
///
/// The `match` is exhaustive on purpose. `ProviderError` is `#[non_exhaustive]`
/// for external consumers, but **not within the crate**: adding a variant
/// **breaks compilation here** until it is mapped. Without this, a new class
/// would silently fall into the wrong backoff path.
pub(crate) fn classify(err: &ProviderError) -> RetryClass {
    match err {
        ProviderError::Timeout { .. } => RetryClass::Timeout,
        ProviderError::Network { .. } => RetryClass::Network,
        ProviderError::Http { .. } => RetryClass::Http,
        ProviderError::Auth { .. } => RetryClass::Auth,
        ProviderError::Process { .. } => RetryClass::Process,
        ProviderError::NestedSession => RetryClass::NestedSession,
        ProviderError::RetryAbandoned { .. } => RetryClass::RetryAbandoned,
        ProviderError::ResponseTooLarge { .. } => RetryClass::ResponseTooLarge,
        // One class per variant, as this enum's contract says — NOT a mapping of `kind` onto the
        // existing classes. Folding `ExternalErrorKind::Network` into `RetryClass::Network` would
        // let a third party inherit whatever backoff policy is configured for this crate's own
        // network failures, which is exactly the ownership the design keeps here.
        ProviderError::External { .. } => RetryClass::External,
        ProviderError::ResponseContract { .. } => RetryClass::ResponseContract,
        ProviderError::EmptyCompletion { .. } => RetryClass::EmptyCompletion,
        ProviderError::NoGeneration { .. } => RetryClass::NoGeneration,
        ProviderError::ContextLengthExceeded { .. } => RetryClass::ContextLengthExceeded,
        ProviderError::InvalidConfig { .. } => RetryClass::InvalidConfig,
    }
}

#[async_trait::async_trait]
impl LlmProvider for RetryProvider {
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        let started = std::time::Instant::now();
        let mut last_error: Option<ProviderError> = None;

        for attempt in 0..=self.config.max_retries {
            // Reactive budget check, before each new attempt.
            if attempt > 0 {
                let elapsed = started.elapsed();
                if elapsed >= self.config.operation_budget {
                    // WHAT THIS DETECTS, and just as importantly what it does NOT.
                    //
                    // DETECTS: a budget smaller than ONE attempt plus its backoff. If the budget
                    // is already exhausted at the first check, a single attempt consumed it
                    // whole -- usually `operation_budget < provider timeout`. Detected by
                    // SYMPTOM rather than by comparing config, because the `LlmProvider` trait
                    // does not expose the wrapped timeout, so a construction-time comparison
                    // would be unreachable code.
                    //
                    // DOES NOT DETECT: an agent ceiling smaller than `budget + client_timeout`.
                    // This fires at `attempt == 1`, so it needs the chain to REACH a second
                    // attempt. When the orchestrator's outer `tokio::timeout` cancels the call
                    // first -- which is the shape of the layering defect -- the loop never
                    // reaches `attempt == 1` and NOTHING is emitted here. That case is silent
                    // and is addressed elsewhere: `Magi::worst_case_per_seat` shows the number
                    // the consumer actually bought.
                    //
                    // A guard that appears to cover more than it does is worse than none,
                    // because nobody goes looking for the one that is missing.
                    if attempt == 1 {
                        tracing::warn!(
                            target: "magi_core::retry",
                            ?elapsed,
                            budget = ?self.config.operation_budget,
                            "operation_budget exhausted by a SINGLE attempt: no retry will ever happen. Is the budget smaller than one attempt plus its backoff (e.g. the provider timeout)?"
                        );
                    }
                    tracing::warn!(
                        target: "magi_core::retry",
                        ?elapsed,
                        budget = ?self.config.operation_budget,
                        attempts = attempt,
                        "operation budget exhausted; abandoning retries"
                    );
                    return Err(abandon(
                        last_error.take(),
                        AbandonReason::OperationBudgetExhausted {
                            elapsed,
                            budget: self.config.operation_budget,
                        },
                        attempt,
                    ));
                }
            }

            let err = match self
                .inner
                .complete(system_prompt, user_prompt, config)
                .await
            {
                Ok(response) => return Ok(response),
                Err(e) => e,
            };

            if !is_retryable(&err) || attempt == self.config.max_retries {
                return Err(err);
            }

            // Interpret the Retry-After HERE: the only point that knows the
            // configured cap. A present but non-honorable header ABANDONS.
            let retry_after = match &err {
                ProviderError::Http {
                    retry_after_raw,
                    received_at,
                    ..
                } => match crate::backoff::parse_retry_after(
                    retry_after_raw.as_slice(),
                    self.config.retry_after_cap,
                ) {
                    crate::backoff::RetryAfter::Absent => None,
                    crate::backoff::RetryAfter::Honor(asked) => {
                        // Discount the time elapsed since the headers were
                        // received, with SATURATING subtraction (never negative).
                        Some(match received_at {
                            Some(t) => asked.saturating_sub(t.elapsed()),
                            None => asked,
                        })
                    }
                    crate::backoff::RetryAfter::TooLong { requested } => {
                        tracing::warn!(
                            target: "magi_core::retry",
                            ?requested,
                            cap = ?self.config.retry_after_cap,
                            "server asked to wait longer than retry_after_cap; abandoning"
                        );
                        return Err(abandon(
                            Some(err),
                            AbandonReason::RetryAfterTooLong {
                                requested,
                                cap: self.config.retry_after_cap,
                            },
                            attempt + 1,
                        ));
                    }
                    crate::backoff::RetryAfter::Unintelligible { raw } => {
                        tracing::warn!(
                            target: "magi_core::retry",
                            raw_len = raw.len(),
                            "Retry-After present but uninterpretable; abandoning"
                        );
                        return Err(abandon(
                            Some(err),
                            AbandonReason::RetryAfterUnintelligible { raw },
                            attempt + 1,
                        ));
                    }
                },
                // Only an HTTP response can carry a `Retry-After`. The variants are listed
                // instead of matched with `_` so that a new one has to decide here whether it
                // carries a delay the server asked for.
                ProviderError::Network { .. }
                | ProviderError::Timeout { .. }
                | ProviderError::Auth { .. }
                | ProviderError::Process { .. }
                | ProviderError::NestedSession
                | ProviderError::ResponseTooLarge { .. }
                | ProviderError::RetryAbandoned { .. }
                | ProviderError::External { .. }
                | ProviderError::ResponseContract { .. }
                | ProviderError::EmptyCompletion { .. }
                | ProviderError::NoGeneration { .. }
                | ProviderError::ContextLengthExceeded { .. }
                | ProviderError::InvalidConfig { .. } => None,
            };

            // The effective attempt cap depends on the class of the error that JUST happened,
            // not on the one that started the chain. A chain can open with a `429` — four
            // attempts — and meet a `Timeout` on the second; the cap that governs is the one for
            // what IS happening. Resolving the class once on entry would give four, and that is
            // the defect this check exists to prevent.
            let limit = if self.config.limited_retry_classes.contains(&classify(&err)) {
                self.config.limited_max_retries
            } else {
                self.config.max_retries
            };
            if attempt >= limit {
                // Leaves through the same path as exhausting `max_retries`: the last error is
                // recorded and the post-loop code turns it into the caller's result. Returning
                // a different error here would make an attempt-capped chain distinguishable
                // from an exhausted one for no reason the consumer can act on.
                //
                // VERIFIED, not asserted — `the_attempt_cap_and_an_exhausted_chain_agree` pins
                // it. Two reviewers read this as sitting BEFORE the `Retry-After` abandonment
                // decision and therefore changing the final error type. It does not: that match
                // is above, and its `TooLong`/`Unintelligible` arms return before reaching here.
                // With the SHIPPED `limited_retry_classes` the two cannot interact either: that
                // match is on `ProviderError::Http`, which is not in the default list, so no
                // error reaching this break carries a `Retry-After` to discard. That list is
                // CONFIGURABLE, though — a consumer who puts `Http` in it makes the two meet.
                // `a_present_retry_after_meets_the_attempt_cap_for_a_configured_http_class` pins
                // BOTH directions of that meeting on a non-empty header: an honoured wait still
                // stops where this cap says, and a `TooLong` one abandons above instead. Its
                // sibling `the_two_exits_agree_for_a_configured_http_class` sends an EMPTY header,
                // so it crosses the two exits without ever crossing the header — it was cited
                // here as the pin for this interaction and could not have been.
                last_error = Some(err);
                break;
            }

            let mut rand = || fastrand::f64();
            let wait = crate::backoff::next_backoff(
                attempt,
                classify(&err),
                self.config.base_delay,
                self.config.cap,
                &self.config.flat_classes,
                retry_after,
                &mut rand,
            );

            tracing::debug!(
                target: "magi_core::retry",
                attempt,
                ?wait,
                honored_retry_after = retry_after.is_some(),
                "transient error; backing off before retry"
            );
            last_error = Some(err);
            tokio::time::sleep(wait).await;
        }

        // Unreachable by construction: the loop is only left AFTER at least one
        // failed attempt, and every failure assigns `last_error`. The
        // `debug_assert!` makes it visible in dev if someone restructures the
        // loop; in release it degrades to an honest error rather than panicking,
        // because a library must not tear down the consumer's process for its own
        // bug (§Error handling: `panic!` only for the unrecoverable).
        debug_assert!(
            last_error.is_some(),
            "the loop exited without recording any error: check the exit condition"
        );
        Err(last_error.unwrap_or(ProviderError::Network {
            message: "retry loop ended without an attempt".to_string(),
        }))
    }

    fn name(&self) -> &str {
        self.inner.name()
    }

    fn model(&self) -> &str {
        self.inner.model()
    }

    fn endpoint(&self) -> Option<EndpointId> {
        self.inner.endpoint()
    }

    fn output_ceiling(&self) -> Option<u32> {
        self.inner.output_ceiling()
    }
}

#[cfg(test)]
mod message_composition_tests {
    use super::*;

    #[test]
    fn an_oversized_response_is_not_retryable_and_has_its_own_class() {
        let e = ProviderError::ResponseTooLarge { limit: 1024 };
        assert!(
            !is_retryable(&e),
            "a server that sent 1 MiB will send it again"
        );
        assert_eq!(classify(&e), RetryClass::ResponseTooLarge);
    }

    #[test]
    fn a_context_rejection_is_not_retried_and_has_its_own_class() {
        let e = ProviderError::ContextLengthExceeded {
            status: 400,
            body: String::new(),
        };
        assert!(!is_retryable(&e));
        assert!(!is_mage_local(&e));
        assert_eq!(classify(&e), RetryClass::ContextLengthExceeded);
    }

    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn compose_puts_operation_and_url_first_and_truncates_the_cause_tail() {
        let long_cause = "x".repeat(MAX_TRANSPORT_MESSAGE_BYTES * 2);
        let msg = compose_transport_message("request failed", "http://h/v1", &long_cause);
        assert!(
            msg.len() <= MAX_TRANSPORT_MESSAGE_BYTES,
            "capped: {}",
            msg.len()
        );
        assert!(msg.starts_with("request failed"), "operation first: {msg}");
        assert!(
            msg.contains("http://h/v1"),
            "endpoint survives truncation: {msg}"
        );
        assert!(msg.contains("truncated"), "the cut is announced: {msg}");
    }

    /// The path that had no test, and therefore no cap: with an empty cause chain the composer
    /// returned early and skipped the bound entirely.
    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn compose_caps_the_head_even_with_no_cause_chain() {
        let long_url = format!("http://{}/v1", "h".repeat(MAX_TRANSPORT_MESSAGE_BYTES));
        let msg = compose_transport_message("request failed", &long_url, "");
        assert!(
            msg.len() <= MAX_TRANSPORT_MESSAGE_BYTES,
            "an empty cause chain must not exempt the message from its cap: {} bytes",
            msg.len()
        );
        assert!(
            msg.contains("request failed"),
            "the operation survives the cut"
        );
    }

    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn compose_does_not_truncate_when_under_the_cap() {
        let msg = compose_transport_message("request failed", "http://h/v1", "connection refused");
        assert!(msg.contains("connection refused"));
        assert!(
            !msg.contains("truncated"),
            "no marker when nothing was cut: {msg}"
        );
    }

    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn compose_never_panics_on_multibyte_boundaries() {
        let cause = "ñ".repeat(MAX_TRANSPORT_MESSAGE_BYTES * 2);
        let msg = compose_transport_message("op", "http://h", &cause);
        assert!(msg.len() <= MAX_TRANSPORT_MESSAGE_BYTES);
    }

    // -- the call-site tests only observable at THIS call site --

    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn compose_with_empty_parts_stays_within_cap_untouched() {
        // The closest this call site can get to "empty text": `full` always carries the
        // literal " for " connective, so it can never be truly empty -- but with every
        // part empty it is as short as this composer ever produces, and the guard must
        // still hold: no marker for a message nowhere near the cap.
        let msg = compose_transport_message("", "", "");
        assert_eq!(msg, " for ");
        assert!(!msg.contains("truncated"));
    }

    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn compose_at_exactly_the_cap_is_kept_whole() {
        // The boundary the call site's own guard turns on: a `full` message landing
        // exactly at MAX_TRANSPORT_MESSAGE_BYTES must survive untouched, and one byte
        // over must not.
        let op = "op";
        let url = "http://h";
        let prefix = format!("{op} for {url}: ");
        let cause_len = MAX_TRANSPORT_MESSAGE_BYTES - prefix.len();
        let cause = "x".repeat(cause_len);
        let msg = compose_transport_message(op, url, &cause);
        assert_eq!(msg.len(), MAX_TRANSPORT_MESSAGE_BYTES);
        assert!(!msg.contains("truncated"));

        let cause_over = "x".repeat(cause_len + 1);
        let msg_over = compose_transport_message(op, url, &cause_over);
        assert_eq!(msg_over.len(), MAX_TRANSPORT_MESSAGE_BYTES);
        assert!(msg_over.contains("truncated"));
    }

    #[test]
    #[cfg(any(feature = "claude-api", feature = "openai-compat"))]
    fn cause_chain_skips_the_top_level_error() {
        use std::fmt;

        #[derive(Debug)]
        struct Top;
        #[derive(Debug)]
        struct Inner;
        impl fmt::Display for Top {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "for url (http://u:p@h)")
            }
        }
        impl fmt::Display for Inner {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "connection refused")
            }
        }
        impl std::error::Error for Inner {}
        impl std::error::Error for Top {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                Some(&Inner)
            }
        }

        let chain = cause_chain(&Top);
        assert!(
            chain.contains("connection refused"),
            "sources kept: {chain}"
        );
        assert!(
            !chain.contains("http://u:p@h"),
            "top-level Display excluded: {chain}"
        );
    }
}

#[cfg(test)]
mod tests {
    // -- The endpoint identity and its credential fingerprint --

    #[test]
    fn a_fingerprint_needs_some_material() {
        assert!(CredentialFingerprint::of(&[]).is_none());
        assert!(CredentialFingerprint::of(&[b"", b""]).is_none());
        assert!(CredentialFingerprint::from_parts(None, "", None).is_none());
        assert!(CredentialFingerprint::of(&[b"k"]).is_some());
    }

    #[test]
    fn a_fingerprint_is_deterministic_and_keeps_part_boundaries() {
        assert!(CredentialFingerprint::of(&[b"k"]) == CredentialFingerprint::of(&[b"k"]));
        assert!(
            CredentialFingerprint::of(&[b"ab", b"c"]) != CredentialFingerprint::of(&[b"a", b"bc"])
        );
        assert!(
            CredentialFingerprint::from_parts(Some("u"), "", None)
                != CredentialFingerprint::from_parts(None, "u", None)
        );
    }

    #[test]
    fn a_fingerprint_is_not_a_plain_sha256_of_the_key() {
        use sha2::{Digest, Sha256};
        let fp = CredentialFingerprint::of(&[b"sk-k"]).unwrap();
        let plain = Sha256::digest(b"sk-k");
        assert_ne!(&fp.0[..], &plain[..CREDENTIAL_FINGERPRINT_BYTES]);
        assert_eq!(fp.0.len(), CREDENTIAL_FINGERPRINT_BYTES);
    }

    #[test]
    fn the_fingerprint_enters_equality_but_not_the_origin() {
        let k = CredentialFingerprint::of(&[b"k"]);
        let j = CredentialFingerprint::of(&[b"j"]);
        assert_ne!(
            EndpointId::new("https", "h", 443, k),
            EndpointId::new("https", "h", 443, j)
        );
        assert_ne!(
            EndpointId::new("https", "h", 443, k),
            EndpointId::new("https", "h", 443, None)
        );
        assert_eq!(
            EndpointId::new("https", "h", 443, k),
            EndpointId::new("https", "h", 443, k)
        );
    }

    #[tokio::test]
    async fn retry_provider_forwards_the_inner_endpoint() {
        let inner = crate::test_support::ScriptProvider::with_endpoint(
            "m",
            vec![crate::test_support::Beh::Ok],
            "https",
            "a.example",
            443,
        );
        let wrapped = RetryProvider::new(inner);
        assert_eq!(
            wrapped.endpoint().map(|e| e.to_string()).as_deref(),
            Some("https://a.example:443")
        );
    }

    #[test]
    fn a_provider_that_does_not_override_endpoint_reports_none() {
        // A local provider that implements only the three required methods:
        // `ScriptProvider` overrides `endpoint()` once it gains `with_endpoint`, so it never reached the
        // default body and mutation (i) stayed green.
        struct Bare;
        #[async_trait::async_trait]
        impl LlmProvider for Bare {
            async fn complete(
                &self,
                _s: &str,
                _u: &str,
                _c: &CompletionConfig,
            ) -> Result<Completion, ProviderError> {
                Ok("x".to_string().into())
            }
            fn name(&self) -> &str {
                "bare"
            }
            fn model(&self) -> &str {
                "bare"
            }
        }
        assert_eq!(Bare.endpoint(), None);
    }

    #[tokio::test]
    async fn the_retry_wrapper_passes_the_inner_telemetry_through_untouched() {
        // The contract is NON-ENRICHMENT. Telemetry belongs to the provider that spoke to the
        // backend; a wrapper that added anything would be asserting it measured what only the
        // inner one could see, and a wrapper that dropped anything would hide it. Both are
        // failures of the same kind, so the value is pinned on BOTH sides rather than checking
        // that "something" came back.
        //
        // This never had a Red: the property was already true when the break changed the
        // signature, so it is a PIN against regression, not a cycle. Verified by mutation
        // instead — rebuilding the returned value as `Completion::new(response.text)` turns it
        // red, which is what says the assertions can fail at all.
        struct MeasuringProvider;

        #[async_trait::async_trait]
        impl LlmProvider for MeasuringProvider {
            async fn complete(
                &self,
                _s: &str,
                _u: &str,
                _c: &CompletionConfig,
            ) -> Result<Completion, ProviderError> {
                Ok(Completion::new("inner".to_string()).with_telemetry(
                    CompletionTelemetry::unmeasured()
                        .with_finish(FinishReason::Length)
                        .with_completion_tokens(4096)
                        .with_prompt_tokens(11)
                        .with_reasoning(ReasoningState::Measured {
                            chars: 15_409,
                            text: None,
                        }),
                ))
            }
            fn name(&self) -> &str {
                "measuring"
            }
            fn model(&self) -> &str {
                "m"
            }
        }

        let retry = RetryProvider::new(Arc::new(MeasuringProvider));
        let out = retry
            .complete("sys", "usr", &CompletionConfig::default())
            .await
            .expect("the inner provider always succeeds");

        assert_eq!(out.text, "inner");
        assert_eq!(out.telemetry.finish, Some(FinishReason::Length));
        assert_eq!(out.telemetry.completion_tokens, Some(4096));
        assert_eq!(out.telemetry.prompt_tokens, Some(11));
        assert_eq!(
            out.telemetry.reasoning,
            ReasoningState::Measured {
                chars: 15_409,
                text: None
            }
        );
    }

    // ---- retryability of the three contract variants ----

    #[test]
    fn three_of_the_four_contract_cases_are_not_retryable() {
        // Without this, `RetryProvider` would retry OUR OWN bad request four times and the abort
        // would land after the whole chain had been burned.
        assert!(!is_retryable(&ProviderError::EmptyCompletion {
            telemetry: crate::provider::CompletionTelemetry::unmeasured()
                .with_finish(FinishReason::Length),
            cap: 4096,
        }));
        assert!(!is_retryable(&ProviderError::NoGeneration {
            done_reason: Some(FinishReason::Load),
        }));
        assert!(!is_retryable(&ProviderError::ResponseContract {
            reason: ResponseContractCause::NoMessage,
            detail: String::new(),
        }));

        // The one that IS retryable, and the reason it differs: an unreadable body can be a
        // TRUNCATION IN TRANSIT — a cut connection, a proxy that clipped the response — so asking
        // again can genuinely return something else. The other three cannot: same request, same
        // budget, same answer.
        assert!(is_retryable(&ProviderError::ResponseContract {
            reason: ResponseContractCause::Unreadable,
            detail: String::new(),
        }));
    }

    #[test]
    fn every_contract_variant_has_its_own_retry_class() {
        // `RetryClass` mirrors `ProviderError`'s discriminants one-to-one — that is the enum's
        // stated contract — so that `flat_classes` and the limited-retry list can name any of
        // them without a variant inheriting another's backoff policy.
        let classes = [
            classify(&ProviderError::ResponseContract {
                reason: ResponseContractCause::Unreadable,
                detail: String::new(),
            }),
            classify(&ProviderError::EmptyCompletion {
                telemetry: crate::provider::CompletionTelemetry::unmeasured(),
                cap: 16_384,
            }),
            classify(&ProviderError::NoGeneration { done_reason: None }),
        ];
        assert_eq!(classes[0], RetryClass::ResponseContract);
        assert_eq!(classes[1], RetryClass::EmptyCompletion);
        assert_eq!(classes[2], RetryClass::NoGeneration);
        // Distinct from each other AND from the transport classes they must never inherit.
        assert_ne!(classes[0], RetryClass::Http);
        assert_ne!(classes[1], RetryClass::Http);
    }
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn a_provider_that_does_not_override_output_ceiling_reports_none() {
        let p = MockProvider::new("mock", "m");
        assert_eq!(p.output_ceiling(), None);
    }

    #[test]
    fn retry_provider_forwards_the_inner_output_ceiling() {
        let inner = crate::test_support::ScriptProvider::with_ceiling("m", vec![], 16_384);
        let wrapped = RetryProvider::new(inner as Arc<dyn LlmProvider>);
        assert_eq!(wrapped.output_ceiling(), Some(16_384));
    }

    // -- Test providers for the retry loop --

    /// Always fails with the given error. Counts invocations.
    struct FailingProvider {
        error: ProviderError,
        calls: AtomicUsize,
    }

    impl FailingProvider {
        fn new(error: ProviderError) -> Self {
            Self {
                error,
                calls: AtomicUsize::new(0),
            }
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for FailingProvider {
        async fn complete(
            &self,
            _s: &str,
            _u: &str,
            _c: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(self.error.clone())
        }
        fn name(&self) -> &str {
            "failing"
        }
        fn model(&self) -> &str {
            "failing"
        }
    }

    /// Like `FailingProvider`, but **delays** before failing: used to exhaust the
    /// `operation_budget` with a controlled number of attempts. Also records the
    /// peak concurrency observed (deterministic, no timing asserts).
    struct SlowFailingProvider {
        delay: Duration,
        calls: AtomicUsize,
        in_flight: AtomicUsize,
        peak_in_flight: AtomicUsize,
    }

    impl SlowFailingProvider {
        fn new(delay: Duration) -> Self {
            Self {
                delay,
                calls: AtomicUsize::new(0),
                in_flight: AtomicUsize::new(0),
                peak_in_flight: AtomicUsize::new(0),
            }
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
        fn peak_in_flight(&self) -> usize {
            self.peak_in_flight.load(Ordering::SeqCst)
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for SlowFailingProvider {
        async fn complete(
            &self,
            _s: &str,
            _u: &str,
            _c: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.peak_in_flight.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(self.delay).await;
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            Err(ProviderError::Network {
                message: "slow fail".to_string(),
            })
        }
        fn name(&self) -> &str {
            "slow-failing"
        }
        fn model(&self) -> &str {
            "slow-failing"
        }
    }

    /// Returns a 429 with the given `Retry-After` headers and, after `fail_times`
    /// failures, responds with success. The only mock that exercises the
    /// `Retry-After` honouring path end to end.
    struct RetryAfterProvider {
        headers: Vec<String>,
        fail_times: usize,
        calls: AtomicUsize,
    }

    impl RetryAfterProvider {
        fn new(headers: Vec<String>, fail_times: usize) -> Self {
            Self {
                headers,
                fail_times,
                calls: AtomicUsize::new(0),
            }
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for RetryAfterProvider {
        async fn complete(
            &self,
            _s: &str,
            _u: &str,
            _c: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            if n >= self.fail_times {
                return Ok(Completion::new("ok".to_string()));
            }
            Err(ProviderError::Http {
                status: 429,
                body: String::new(),
                retry_after_raw: self.headers.clone(),
                received_at: Some(Instant::now()),
            })
        }
        fn name(&self) -> &str {
            "retry-after"
        }
        fn model(&self) -> &str {
            "retry-after"
        }
    }

    // ---- 529 is transient, and the transient table is single-sourced ----
    //
    // `test_is_retryable_covers_the_eight_transient_cases`, which used to live here, is
    // DELETED rather than extended to loop over `TRANSIENT_STATUSES`: for `Http`,
    // `is_retryable` IS `TRANSIENT_STATUSES.contains(status)`, so a test built that way
    // would be a tautology, passing with the table empty or with `400` inside. Its
    // purpose -- enumerating the transient statuses -- is fully covered by
    // `test_transient_statuses_table_is_exact_and_its_complement_is_not_retryable` below,
    // whose exact-content assertion is the only form that can actually fail, plus its
    // complement half, which is what really exercises `is_retryable`.
    //
    // Its two non-`Http` assertions, `Timeout` and `Network`, are not lost either: both are
    // exercised end-to-end elsewhere in this module, which is why the deletion costs no
    // coverage rather than merely costing little. Checked, not assumed.

    #[test]
    fn overloaded_error_529_is_transient() {
        // Anthropic documents 529 `overloaded_error` as retryable with backoff. It is
        // the first-party provider of this crate, so classifying it permanent condemns
        // its lineage for all three seats over a load spike of seconds.
        assert!(is_retryable(&http(529)));
    }

    /// Builds a test `Http`. DO NOT use `..Default::default()`: enum variants
    /// do not support functional-update syntax, so it doesn't compile.
    fn http(status: u16) -> ProviderError {
        ProviderError::Http {
            status,
            body: String::new(),
            retry_after_raw: vec![],
            received_at: None,
        }
    }

    #[test]
    fn test_transient_statuses_table_is_exact_and_its_complement_is_not_retryable() {
        // HALF 1 -- the EXACT content. It's the only half that can fail: for `Http`,
        // `is_retryable` IS `TRANSIENT_STATUSES.contains(status)`, so iterating the
        // constant and asking "is it retryable" would be a TAUTOLOGY -- it would pass with the table
        // empty and with `400` inside. `TRANSIENT_STATUSES` is `&[u16]`, a slice, hence
        // the `&` in the literal.
        assert_eq!(TRANSIENT_STATUSES, &[408u16, 429, 500, 502, 503, 504, 529]);

        // HALF 2 -- the COMPLEMENT, which is the only thing that really exercises is_retryable.
        // Without this the function could return `true` for everything and half 1 would still be green.
        for status in [400u16, 401, 404, 501] {
            assert!(
                !is_retryable(&http(status)),
                "status {status} must not be transient"
            );
        }
    }

    /// Wraps a status sequence into `MockProvider`'s existing scripted-responses shape
    /// (`Vec<Result<Completion, ProviderError>>`, FIFO via `call_count()`), rather than
    /// writing a second `LlmProvider` mock that would duplicate its atomics and locking.
    /// A code of `200` scripts a success; any other code scripts an `Http` failure.
    struct ScriptedHttp {
        inner: MockProvider,
    }

    impl ScriptedHttp {
        fn new(statuses: Vec<u16>) -> Self {
            let responses = statuses
                .into_iter()
                .map(|status| {
                    if status == 200 {
                        Ok(Completion::new("scripted".to_string()))
                    } else {
                        Err(http(status))
                    }
                })
                .collect();
            Self {
                inner: MockProvider::with_responses("scripted-http", "scripted-http", responses),
            }
        }

        fn attempts(&self) -> usize {
            self.inner.call_count() as usize
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for ScriptedHttp {
        async fn complete(
            &self,
            system_prompt: &str,
            user_prompt: &str,
            config: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            self.inner
                .complete(system_prompt, user_prompt, config)
                .await
        }

        fn name(&self) -> &str {
            self.inner.name()
        }

        fn model(&self) -> &str {
            self.inner.model()
        }
    }

    /// The system prompt used by the end-to-end 529 retry test. Any non-empty text.
    const SYS: &str = "system prompt";
    /// The user prompt used by the end-to-end 529 retry test. Any non-empty text.
    const USER: &str = "user prompt";

    /// `CompletionConfig` is `#[non_exhaustive]`, so `default()` is the only stable
    /// construction from outside the type's own module.
    fn cfg() -> CompletionConfig {
        CompletionConfig::default()
    }

    /// The ONLY retry-config helper of the 529 tests -- not to be confused with
    /// `exhausting_cfg()`, which pins `operation_budget` LOW so its test exhausts it.
    /// This one pins it HIGH: this test must REACH its successful second attempt, so a
    /// short budget would abandon first and the attempt count would read 1 for the
    /// wrong reason.
    fn fast_retry_cfg() -> RetryConfig {
        // Struct-literal update over `default()`, not sequential field assignment: the
        // doctest idiom of `RetryConfig` (`let mut cfg = RetryConfig::default(); cfg.x = ...;`)
        // trips `clippy::field_reassign_with_default` under `-D warnings` once it appears
        // in a `#[cfg(test)]` module -- clippy does not lint doctests, which is why the
        // doctest itself gets away with it. Same values, same reasoning, syntax clippy
        // accepts; `..Default::default()` still survives a new field the same way.
        RetryConfig {
            base_delay: Duration::from_millis(1),      // no real backoff
            operation_budget: Duration::from_secs(60), // GENEROUS: must COMPLETE
            limited_retry_classes: Vec::new(),
            max_retries: 5, // PINNED -- attempts()==2 must not depend on the default
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn a_529_is_retried_and_the_second_attempt_succeeds() {
        // End-to-end through the loop -- not the table.
        // The counter lives in the INTERNAL provider, which is the one receiving the calls;
        // `RetryProvider` does not expose it. Keep your own `Arc` BEFORE wrapping it
        // -- calling `attempts()` on the wrapper doesn't compile, and that was the defect of a
        // previous version of this test.
        let inner = Arc::new(ScriptedHttp::new(vec![529, 200]));
        // `with_config`, NOT `new`: `new(inner)` takes ONE argument and uses
        // `RetryConfig::default()`. The two-argument constructor is `with_config`.
        let provider = RetryProvider::with_config(
            Arc::clone(&inner) as Arc<dyn LlmProvider>,
            fast_retry_cfg(),
        );
        let completion = provider
            .complete(SYS, USER, &cfg())
            .await
            .expect("the second attempt must succeed");

        assert_eq!(
            inner.attempts(),
            2,
            "exactly two attempts, not one and not three"
        );
        // `text` is a public FIELD of `Completion`, not a method.
        assert!(!completion.text.is_empty());
    }

    #[test]
    fn test_is_retryable_rejects_non_transient() {
        for status in [400u16, 403, 404] {
            assert!(!is_retryable(&ProviderError::Http {
                status,
                body: String::new(),
                retry_after_raw: vec![],
                received_at: None
            }));
        }
        assert!(!is_retryable(&ProviderError::Auth {
            message: String::new(),
            status: None
        }));
    }

    /// The core decides retryability; the third party only names a shape. Every variant is
    /// listed, so adding one to `ExternalErrorKind` without deciding its consequence leaves a
    /// visible hole here.
    #[test]
    fn the_core_decides_retryability_of_external_failures_not_the_third_party() {
        for kind in [
            ExternalErrorKind::Network,
            ExternalErrorKind::Timeout,
            ExternalErrorKind::RateLimit,
            ExternalErrorKind::ServerError,
        ] {
            assert!(
                is_retryable(&ProviderError::external("x", kind)),
                "{kind:?} is a transient shape"
            );
        }
        for kind in [ExternalErrorKind::Auth, ExternalErrorKind::Other] {
            assert!(
                !is_retryable(&ProviderError::external("x", kind)),
                "{kind:?} must not buy a retry"
            );
        }
    }

    #[test]
    fn every_external_failure_shares_one_retry_class() {
        // The class mirrors the VARIANT, not the declared kind: backoff policy is configured in
        // this crate's vocabulary, and an external crate must not be able to select among the
        // policies meant for our own failures.
        for kind in [ExternalErrorKind::Network, ExternalErrorKind::Auth] {
            assert_eq!(
                classify(&ProviderError::external("x", kind)),
                RetryClass::External
            );
        }
    }

    #[tokio::test]
    async fn test_max_retries_zero_does_not_retry() {
        let inner = Arc::new(FailingProvider::new(ProviderError::Network {
            message: "fail".into(),
        }));
        let p = RetryProvider::with_config(
            inner.clone(),
            RetryConfig {
                max_retries: 0,
                ..Default::default()
            },
        );
        let _ = p.complete("s", "u", &CompletionConfig::default()).await;
        assert_eq!(inner.calls(), 1, "only the initial request");
    }

    #[tokio::test]
    async fn test_base_zero_with_three_retries_emits_exactly_four_requests() {
        // End-to-end: `base_delay = 0` does not sleep, but the burst is
        // BOUNDED to `max_retries + 1`.
        //
        // The error class matters now and did not before: this asserts the count for a class
        // that is NOT attempt-limited. `Http` fails fast, so four attempts cost seconds — which
        // is exactly why it keeps the general count. Its limited counterpart is the test below.
        let inner = Arc::new(FailingProvider::new(ProviderError::Http {
            status: 503,
            body: "err".into(),
            retry_after_raw: vec![],
            received_at: None,
        }));
        let p = RetryProvider::with_config(
            inner.clone(),
            RetryConfig {
                base_delay: Duration::ZERO,
                max_retries: 3,
                ..Default::default()
            },
        );
        let _ = p.complete("s", "u", &CompletionConfig::default()).await;
        assert_eq!(inner.calls(), 4, "1 initial + 3 retries, no infinite loop");
    }

    #[tokio::test]
    async fn a_limited_class_stops_at_its_own_count_not_at_max_retries() {
        // The attempt-limit behaviour, pinned end to end rather than only through
        // the `attempts_for` helper: `Network` is attempt-limited, so `max_retries = 3` does NOT
        // buy four attempts.
        //
        // This test previously asserted 4 with this same error, which is what makes the change
        // observable: a consumer who counted on four requests for a hang gets two.
        let inner = Arc::new(FailingProvider::new(ProviderError::Network {
            message: "fail".into(),
        }));
        let p = RetryProvider::with_config(
            inner.clone(),
            RetryConfig {
                base_delay: Duration::ZERO,
                max_retries: 3,
                ..Default::default()
            },
        );
        let _ = p.complete("s", "u", &CompletionConfig::default()).await;
        assert_eq!(
            inner.calls(),
            2,
            "1 initial + limited_max_retries, not 1 + max_retries"
        );
    }

    #[tokio::test]
    async fn zero_limited_retries_makes_a_hang_rotate_on_the_first_attempt() {
        // The zero case exercised through the real loop, not just the helper: a consumer who
        // wants to reach a different lineage immediately gets exactly one request.
        let inner = Arc::new(FailingProvider::new(ProviderError::Timeout {
            message: "hang".into(),
        }));
        let p = RetryProvider::with_config(
            inner.clone(),
            RetryConfig {
                base_delay: Duration::ZERO,
                limited_max_retries: 0,
                ..Default::default()
            },
        );
        let _ = p.complete("s", "u", &CompletionConfig::default()).await;
        assert_eq!(inner.calls(), 1, "no retry at all, by configuration");
    }

    #[tokio::test]
    async fn test_budget_exhaustion_abandons_with_typed_reason() {
        let inner = Arc::new(SlowFailingProvider::new(Duration::from_millis(50)));
        let p = RetryProvider::with_config(
            inner,
            RetryConfig {
                operation_budget: Duration::from_millis(10),
                base_delay: Duration::ZERO,
                ..Default::default()
            },
        );
        let err = p
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::OperationBudgetExhausted { .. },
                    ..
                }
            ),
            "expected budget abandonment, got: {err}"
        );
    }

    #[tokio::test]
    async fn test_retry_after_beyond_cap_abandons_with_typed_reason() {
        let inner = Arc::new(RetryAfterProvider::new(vec!["600".to_string()], 1));
        let p = RetryProvider::new(inner);
        let err = p
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::RetryAfterTooLong { .. },
                    ..
                }
            ),
            "{err}"
        );
    }

    #[tokio::test]
    async fn test_single_attempt_budget_exhaustion_is_announced() {
        // Budget smaller than one attempt's duration: NEVER a retry.
        let inner = Arc::new(SlowFailingProvider::new(Duration::from_millis(80)));
        let provider = RetryProvider::with_config(
            inner.clone(),
            RetryConfig {
                operation_budget: Duration::from_millis(10),
                ..Default::default()
            },
        );
        let err = provider
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert_eq!(
            inner.calls(),
            1,
            "one attempt: the budget cuts before the second"
        );
        assert!(
            matches!(
                err,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::OperationBudgetExhausted { .. },
                    attempts: 1,
                }
            ),
            "{err}"
        );
    }

    #[tokio::test]
    async fn test_operation_budget_zero_yields_single_attempt() {
        // Exact edge: `operation_budget = ZERO` -> `elapsed >= 0` is met on
        // the first check -> ZERO retries, behaves like `max_retries = 0`.
        let inner = Arc::new(FailingProvider::new(ProviderError::Network {
            message: "x".into(),
        }));
        let provider = RetryProvider::with_config(
            inner.clone(),
            RetryConfig {
                operation_budget: Duration::ZERO,
                ..Default::default()
            },
        );
        let _ = provider
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert_eq!(inner.calls(), 1, "budget ZERO: one attempt, no retries");
    }

    #[tokio::test]
    async fn test_honored_retry_after_can_overrun_a_small_budget() {
        // retry_after_cap (5s) > operation_budget (50ms): the reactive budget does
        // NOT clamp the honored `Retry-After` sleep, so a single honored wait
        // overruns the budget and the NEXT reactive check abandons. Pins the
        // documented "reactive, not a hard cap" behavior (and the config that the
        // new dangerous_settings warning flags).
        let inner = Arc::new(RetryAfterProvider::new(vec!["1".to_string()], 1));
        let cfg = RetryConfig {
            operation_budget: Duration::from_millis(50),
            retry_after_cap: Duration::from_secs(5),
            ..Default::default()
        };
        let p = RetryProvider::with_config(inner, cfg);
        let start = Instant::now();
        let err = p
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        let elapsed = start.elapsed();
        assert!(
            matches!(
                err,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::OperationBudgetExhausted { .. },
                    ..
                }
            ),
            "{err}"
        );
        assert!(
            elapsed >= Duration::from_secs(1),
            "the ~1s honored wait overran the 50ms budget: {elapsed:?}"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_shared_provider_does_not_serialize_callers() {
        // Three concurrent tasks over ONE shared RetryProvider behind Arc. A peak
        // `>= 2` proves it did NOT serialize callers (an internal mutex would give
        // peak 1). Not a formal proof of no interior mutability (that property is structural,
        // held by type review); asserted `>= 2` (robust) not `== 3`.
        let inner_probe = Arc::new(SlowFailingProvider::new(Duration::from_millis(50)));
        let provider = Arc::new(RetryProvider::with_config(
            Arc::clone(&inner_probe) as Arc<dyn LlmProvider>,
            RetryConfig {
                max_retries: 0,
                ..Default::default()
            },
        ));

        let mut handles = Vec::new();
        for _ in 0..3 {
            let p = Arc::clone(&provider);
            handles.push(tokio::spawn(async move {
                let _ = p.complete("s", "u", &CompletionConfig::default()).await;
            }));
        }
        for h in handles {
            h.await.expect("task joined");
        }

        assert!(
            inner_probe.peak_in_flight() >= 2,
            "the shared provider serialized callers: concurrency peak = {}",
            inner_probe.peak_in_flight()
        );
    }

    #[test]
    fn test_retry_config_defaults() {
        let c = RetryConfig::default();
        assert_eq!(c.max_retries, 3);
        assert_eq!(c.base_delay, Duration::from_secs(1));
        assert_eq!(c.cap, Duration::from_secs(60));
        assert_eq!(c.retry_after_cap, Duration::from_secs(300));
        // 450 -> 900: re-derived against the 600 s client timeout so the budget still sits
        // inside its own window. See the constant's rustdoc; the window itself is asserted by
        // `the_backstop_sits_in_the_window_that_preserves_both_properties`.
        assert_eq!(c.operation_budget, Duration::from_secs(900));
        assert_eq!(
            c.flat_classes,
            vec![RetryClass::Timeout, RetryClass::Network]
        );
    }

    #[test]
    fn test_dangerous_config_is_announced_for_zero_base_delay() {
        let cfg = RetryConfig {
            base_delay: Duration::ZERO,
            ..Default::default()
        };
        let warnings = cfg.dangerous_settings();
        assert!(
            warnings.iter().any(|w| w.contains("base_delay")),
            "{warnings:?}"
        );
    }

    #[test]
    fn test_dangerous_config_is_announced_for_zero_cap() {
        let cfg = RetryConfig {
            cap: Duration::ZERO,
            ..Default::default()
        };
        let warnings = cfg.dangerous_settings();
        assert!(warnings.iter().any(|w| w.contains("cap")), "{warnings:?}");
    }

    #[test]
    fn test_dangerous_config_is_announced_for_zero_retry_after_cap() {
        // F2: the THREE zeros that silently disable a protection all warn.
        let cfg = RetryConfig {
            retry_after_cap: Duration::ZERO,
            ..Default::default()
        };
        let warnings = cfg.dangerous_settings();
        assert!(
            warnings.iter().any(|w| w.contains("retry_after_cap")),
            "{warnings:?}"
        );
    }

    #[test]
    fn test_dangerous_config_is_announced_for_retry_after_cap_over_budget() {
        // default retry_after_cap (300s) >= operation_budget here (100s).
        //
        // The wait DOES overrun the budget: the reactive check is at the top of an iteration
        // and the sleep at the bottom, so a honoured wait always runs in full. What the guard
        // reports is that only ONE of them fits before the chain abandons.
        let cfg = RetryConfig {
            operation_budget: Duration::from_secs(100),
            ..Default::default()
        };
        let warnings = cfg.dangerous_settings();
        assert!(
            warnings.iter().any(|w| w.contains("overruns the budget")),
            "{warnings:?}"
        );
    }

    #[test]
    fn test_default_config_is_silent() {
        assert!(RetryConfig::default().dangerous_settings().is_empty());
    }

    /// classify maps every ProviderError variant to its RetryClass.
    #[test]
    fn test_classify_maps_every_variant() {
        assert_eq!(
            classify(&ProviderError::Timeout {
                message: "t".into()
            }),
            RetryClass::Timeout
        );
        assert_eq!(
            classify(&ProviderError::Network {
                message: "n".into()
            }),
            RetryClass::Network
        );
        assert_eq!(
            classify(&ProviderError::Http {
                status: 503,
                body: String::new(),
                retry_after_raw: vec![],
                received_at: None,
            }),
            RetryClass::Http
        );
        assert_eq!(
            classify(&ProviderError::Auth {
                message: "a".into(),
                status: None
            }),
            RetryClass::Auth
        );
        assert_eq!(
            classify(&ProviderError::Process {
                exit_code: Some(1),
                stderr: "p".into(),
            }),
            RetryClass::Process
        );
        assert_eq!(
            classify(&ProviderError::NestedSession),
            RetryClass::NestedSession
        );
        assert_eq!(
            classify(&ProviderError::RetryAbandoned {
                reason: crate::error::AbandonReason::OperationBudgetExhausted {
                    elapsed: Duration::ZERO,
                    budget: Duration::ZERO,
                },
                attempts: 0,
            }),
            RetryClass::RetryAbandoned
        );
        // The two variants `4.0.0` added. The name of this test says "every variant", and it
        // stopped being true the moment they landed — a stale exhaustiveness test is a claim that
        // outlives its evidence.
        assert_eq!(
            classify(&ProviderError::ResponseTooLarge { limit: 1 << 20 }),
            RetryClass::ResponseTooLarge
        );
        assert_eq!(
            classify(&ProviderError::external("x", ExternalErrorKind::Network)),
            RetryClass::External
        );
        // `classify`'s own match is exhaustive in-crate, so a NEW variant breaks the build there
        // before it can reach this test. This pins the mapping; the compiler pins the coverage.
    }

    // -- default_model_for_mode tests --

    /// Default model for code-review mode is opus per Python v2.2.8 MODE_DEFAULT_MODELS.
    #[test]
    fn test_default_model_for_mode_code_review_is_opus() {
        assert_eq!(default_model_for_mode(Mode::CodeReview), "opus");
    }

    /// Default model for design mode is opus per Python v2.2.8 MODE_DEFAULT_MODELS.
    #[test]
    fn test_default_model_for_mode_design_is_opus() {
        assert_eq!(default_model_for_mode(Mode::Design), "opus");
    }

    /// Default model for analysis mode is opus per Python v2.2.8 MODE_DEFAULT_MODELS.
    /// Note: Python v2.2.3 had sonnet here briefly, reverted to opus in v2.2.5
    /// due to output-length structural failures. See `models.py:39-50` in upstream.
    #[test]
    fn test_default_model_for_mode_analysis_is_opus() {
        assert_eq!(default_model_for_mode(Mode::Analysis), "opus");
    }

    /// Pairing with resolve_claude_alias yields the full model id.
    #[test]
    fn test_default_model_for_mode_composes_with_resolve_claude_alias() {
        let alias = default_model_for_mode(Mode::Analysis);
        let id = resolve_claude_alias(alias).expect("opus alias resolves");
        assert_eq!(id, "claude-opus-4-7");
    }

    /// Manual mock provider for testing.
    struct MockProvider {
        provider_name: String,
        provider_model: String,
        responses: std::sync::Mutex<Vec<Result<Completion, ProviderError>>>,
        call_count: AtomicU32,
    }

    impl MockProvider {
        fn new(name: &str, model: &str) -> Self {
            Self {
                provider_name: name.to_string(),
                provider_model: model.to_string(),
                responses: std::sync::Mutex::new(Vec::new()),
                call_count: AtomicU32::new(0),
            }
        }

        fn with_responses(
            name: &str,
            model: &str,
            responses: Vec<Result<Completion, ProviderError>>,
        ) -> Self {
            // Reverse so we can pop from the end (FIFO order)
            let mut reversed = responses;
            reversed.reverse();
            Self {
                provider_name: name.to_string(),
                provider_model: model.to_string(),
                responses: std::sync::Mutex::new(reversed),
                call_count: AtomicU32::new(0),
            }
        }

        fn call_count(&self) -> u32 {
            self.call_count.load(Ordering::SeqCst)
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for MockProvider {
        async fn complete(
            &self,
            _system_prompt: &str,
            _user_prompt: &str,
            _config: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            self.call_count.fetch_add(1, Ordering::SeqCst);
            let mut responses = self.responses.lock().unwrap();
            if let Some(result) = responses.pop() {
                result
            } else {
                Ok(Completion::new("default response".to_string()))
            }
        }

        fn name(&self) -> &str {
            &self.provider_name
        }

        fn model(&self) -> &str {
            &self.provider_model
        }
    }

    // -- CompletionConfig tests --

    /// CompletionConfig::default has max_tokens=32_768, temperature=0.0.
    #[test]
    fn test_completion_config_default_values() {
        let config = CompletionConfig::default();
        assert_eq!(config.max_tokens, 32_768);
        assert!((config.temperature - 0.0).abs() < f64::EPSILON);
    }

    /// CompletionConfig is #[non_exhaustive] — verify Default works and fields accessible.
    #[test]
    fn test_completion_config_is_non_exhaustive() {
        let config = CompletionConfig::default();
        assert_eq!(config.max_tokens, 32_768);
        assert!((config.temperature).abs() < f64::EPSILON);
    }

    // ---- ReasoningControl and reasoning_trace ----

    #[test]
    fn the_default_reasoning_control_leaves_the_wire_untouched() {
        // Default must mean "say nothing", not "say think:true": a crate that starts
        // asserting a control it was never asked for would change behaviour for every
        // consumer that never mentioned reasoning.
        let cfg = CompletionConfig::default();
        assert_eq!(cfg.reasoning, ReasoningControl::Default);
    }

    #[test]
    fn the_control_is_set_through_a_builder_because_the_struct_is_non_exhaustive() {
        let cfg = CompletionConfig::default().with_reasoning(ReasoningControl::Disabled);
        assert_eq!(cfg.reasoning, ReasoningControl::Disabled);
    }

    #[test]
    fn reasoning_trace_defaults_to_false_and_is_set_through_its_own_builder() {
        // Default `false`: with it, behaviour does not change and no report grows by
        // surprise. It is ADDITIVE — the flag adds the text, never replaces the length.
        assert!(!CompletionConfig::default().reasoning_trace);
        assert!(
            CompletionConfig::default()
                .with_reasoning_trace(true)
                .reasoning_trace
        );
    }

    // ---- ReasoningControl::Enabled + its serde tags ----

    /// The casing of a public enum freezes at tag time; `4.0.0` shipped a `rename_all` that no
    /// test looked at. These three literals are the contract a consumer of the report parses.
    #[test]
    fn reasoning_control_serializes_to_its_three_kebab_case_tags() {
        for (control, tag) in [
            (ReasoningControl::Default, "\"default\""),
            (ReasoningControl::Disabled, "\"disabled\""),
            (ReasoningControl::Enabled, "\"enabled\""),
        ] {
            assert_eq!(serde_json::to_string(&control).unwrap(), tag);
            let back: ReasoningControl = serde_json::from_str(tag).unwrap();
            assert_eq!(back, control);
        }
    }

    /// DECIDED, not inherited from the derive: an unknown tag is a deserialization ERROR.
    ///
    /// Forward-compat cliff, stated where the next developer adding a variant will read it:
    /// a `4.3.0` report carrying a control this version does not know fails to parse as a
    /// whole `CompletionRecord`. A `#[serde(other)]` here would be theatre — the neighbouring
    /// field `CompletionRecord.reasoning` is a `ReasoningState` with no catch-all, so the same
    /// record would still fail on it — and mapping unknown to `Default` would turn "a control
    /// this version does not know" into "the caller asked for Default", a hidden rule. The
    /// forward-compat of `CompletionRecord` as a WHOLE is one decision, deferred to the next
    /// major (backlog item: "CompletionRecord forward-compat"), never taken per field.
    #[test]
    fn an_unknown_reasoning_control_tag_is_a_deserialization_error() {
        let err = serde_json::from_str::<ReasoningControl>("\"budgeted\"")
            .expect_err("an unknown tag must not deserialize");
        assert!(err.to_string().contains("budgeted"), "{err}");
    }

    // ---- the shared reasoning resolution table ----
    // Gated with the items under test (`ChannelAbsence`/`resolve_reasoning`, both behind
    // `openai-compat`): a default build has neither the type nor the helper to call.

    #[cfg(feature = "openai-compat")]
    fn cell(
        control: ReasoningControl,
        channel: Option<&str>,
        absence: ChannelAbsence,
    ) -> ReasoningState {
        resolve_reasoning(control, channel.map(str::to_string), false, "wire", absence)
    }

    /// The SIX cells of the resolution table, for each of the two absence policies. The control
    /// resolves BEFORE the trace: what came back is read in the light of what was asked.
    #[cfg(feature = "openai-compat")]
    #[test]
    fn the_resolution_table_has_six_cells_and_the_control_resolves_before_the_trace() {
        use ChannelAbsence::*;
        use ReasoningControl::*;
        let text = Some("abcde");
        for absence in [MeansNoReasoning, MeansUnknown] {
            // Row `Default`, channel with text: measured.
            assert!(matches!(
                cell(Default, text, absence),
                ReasoningState::Measured { chars: 5, .. }
            ));
            // Row `Disabled`: text means the control was NOT honoured; empty means it was.
            assert!(matches!(
                cell(Disabled, text, absence),
                ReasoningState::Unsupported { chars: Some(5), ref backend, .. } if backend == "wire"
            ));
            assert!(matches!(
                cell(Disabled, Some(""), absence),
                ReasoningState::Measured { chars: 0, .. }
            ));
            assert!(matches!(
                cell(Disabled, None, absence),
                ReasoningState::Measured { chars: 0, .. }
            ));
            // Row `Enabled`: text means it worked; nothing came means it was asked and did not come.
            assert!(matches!(
                cell(Enabled, text, absence),
                ReasoningState::Measured { chars: 5, .. }
            ));
            assert!(matches!(
                cell(Enabled, Some(""), absence),
                ReasoningState::Unsupported { chars: Some(0), .. }
            ));
            assert!(matches!(
                cell(Enabled, None, absence),
                ReasoningState::Unsupported { chars: Some(0), .. }
            ));
        }
    }

    /// The asymmetry is DELIBERATE and this test's name says so: on the native wire an absent
    /// channel means "the model did not reason" (a fixture contract), on the compat wire it is
    /// ambiguous. A refactor that "unifies" the two rows must turn this red.
    #[cfg(feature = "openai-compat")]
    #[test]
    fn default_with_an_absent_channel_is_a_measured_zero_natively_and_not_measured_on_compat() {
        assert!(matches!(
            cell(
                ReasoningControl::Default,
                None,
                ChannelAbsence::MeansNoReasoning
            ),
            ReasoningState::Measured {
                chars: 0,
                text: None
            }
        ));
        assert_eq!(
            cell(
                ReasoningControl::Default,
                None,
                ChannelAbsence::MeansUnknown
            ),
            ReasoningState::NotMeasured
        );
        // An EMPTY but present channel is a measurement on both wires — asserted under BOTH
        // absence policies, so the asymmetry is pinned to `None` alone.
        for absence in [
            ChannelAbsence::MeansNoReasoning,
            ChannelAbsence::MeansUnknown,
        ] {
            assert!(matches!(
                cell(ReasoningControl::Default, Some(""), absence),
                ReasoningState::Measured { chars: 0, .. }
            ));
        }
    }

    /// The trace travels only when opted in, and only when there is one.
    #[cfg(feature = "openai-compat")]
    #[test]
    fn the_trace_is_carried_only_when_opted_in() {
        let with = resolve_reasoning(
            ReasoningControl::Disabled,
            Some("t".into()),
            true,
            "wire",
            ChannelAbsence::MeansUnknown,
        );
        assert!(matches!(with, ReasoningState::Unsupported { text: Some(ref t), .. } if t == "t"));
        let without = resolve_reasoning(
            ReasoningControl::Disabled,
            Some("t".into()),
            false,
            "wire",
            ChannelAbsence::MeansUnknown,
        );
        assert!(matches!(
            without,
            ReasoningState::Unsupported { text: None, .. }
        ));
    }

    // -- RetryProvider delegation tests --

    /// RetryProvider wraps inner provider and delegates name().
    #[tokio::test]
    async fn test_retry_provider_delegates_name() {
        let mock = Arc::new(MockProvider::new("test-provider", "test-model"));
        let retry = RetryProvider::new(mock);
        assert_eq!(retry.name(), "test-provider");
    }

    /// RetryProvider wraps inner provider and delegates model().
    #[tokio::test]
    async fn test_retry_provider_delegates_model() {
        let mock = Arc::new(MockProvider::new("test-provider", "test-model"));
        let retry = RetryProvider::new(mock);
        assert_eq!(retry.model(), "test-model");
    }

    // -- RetryProvider retry behavior --

    /// RetryProvider retries on ProviderError::Timeout up to max_retries.
    #[tokio::test]
    async fn test_retry_provider_retries_on_timeout() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![
                Err(ProviderError::Timeout {
                    message: "t1".into(),
                }),
                Err(ProviderError::Timeout {
                    message: "t2".into(),
                }),
                Ok(Completion::new("success".to_string())),
            ],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                // `Timeout` is attempt-limited by default (two attempts), which would end this
                // chain before the third scripted response. Raised here because the property
                // under test is that a transient timeout is RETRIED AND RECOVERS, not how many
                // attempts the shipped policy grants it — that has its own tests.
                limited_max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().text, "success");
        assert_eq!(mock.call_count(), 3);
    }

    /// RetryProvider retries on ProviderError::Http with status 500.
    #[tokio::test]
    async fn test_retry_provider_retries_on_http_500() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![
                Err(ProviderError::Http {
                    status: 500,
                    body: "err".into(),
                    retry_after_raw: vec![],
                    received_at: None,
                }),
                Ok(Completion::new("ok".to_string())),
            ],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_ok());
        assert_eq!(mock.call_count(), 2);
    }

    /// RetryProvider retries on ProviderError::Http with status 429.
    #[tokio::test]
    async fn test_retry_provider_retries_on_http_429() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![
                Err(ProviderError::Http {
                    status: 429,
                    body: "rate limit".into(),
                    retry_after_raw: vec![],
                    received_at: None,
                }),
                Ok(Completion::new("ok".to_string())),
            ],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_ok());
        assert_eq!(mock.call_count(), 2);
    }

    /// RetryProvider retries on ProviderError::Network.
    #[tokio::test]
    async fn test_retry_provider_retries_on_network() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![
                Err(ProviderError::Network {
                    message: "dns".into(),
                }),
                Ok(Completion::new("ok".to_string())),
            ],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_ok());
        assert_eq!(mock.call_count(), 2);
    }

    /// RetryProvider does NOT retry on ProviderError::Auth.
    #[tokio::test]
    async fn test_retry_provider_does_not_retry_on_auth() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![Err(ProviderError::Auth {
                message: "bad key".into(),
                status: None,
            })],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_err());
        assert_eq!(mock.call_count(), 1);
    }

    /// RetryProvider does NOT retry on ProviderError::Process.
    #[tokio::test]
    async fn test_retry_provider_does_not_retry_on_process() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![Err(ProviderError::Process {
                exit_code: Some(1),
                stderr: "fail".into(),
            })],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_err());
        assert_eq!(mock.call_count(), 1);
    }

    /// RetryProvider does NOT retry on ProviderError::NestedSession.
    #[tokio::test]
    async fn test_retry_provider_does_not_retry_on_nested_session() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![Err(ProviderError::NestedSession)],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_err());
        assert_eq!(mock.call_count(), 1);
    }

    /// RetryProvider does NOT retry on ProviderError::Http with 4xx (except 429).
    #[tokio::test]
    async fn test_retry_provider_does_not_retry_on_http_4xx() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![Err(ProviderError::Http {
                status: 403,
                body: "forbidden".into(),
                retry_after_raw: vec![],
                received_at: None,
            })],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_err());
        assert_eq!(mock.call_count(), 1);
    }

    /// RetryProvider returns last error after exhausting retries.
    #[tokio::test]
    async fn test_retry_provider_returns_last_error_after_exhausting_retries() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![
                Err(ProviderError::Timeout {
                    message: "t1".into(),
                }),
                Err(ProviderError::Timeout {
                    message: "t2".into(),
                }),
                Err(ProviderError::Timeout {
                    message: "t3".into(),
                }),
            ],
        ));
        // max_retries=2 means 1 initial + 2 retries = 3 total attempts
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 2,
                // Matched to `max_retries` so the general count governs: this test is about the
                // LAST error surviving an exhausted chain, not about the per-class policy.
                limited_max_retries: 2,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_err());
        assert_eq!(mock.call_count(), 3);
        match result.unwrap_err() {
            ProviderError::Timeout { message } => assert_eq!(message, "t3"),
            other => panic!("expected Timeout, got: {other}"),
        }
    }

    /// RetryProvider returns success on first successful retry.
    #[tokio::test]
    async fn test_retry_provider_returns_success_on_first_retry() {
        let mock = Arc::new(MockProvider::with_responses(
            "p",
            "m",
            vec![
                Err(ProviderError::Timeout {
                    message: "t1".into(),
                }),
                Ok(Completion::new("recovered".to_string())),
            ],
        ));
        let retry = RetryProvider::with_config(
            mock.clone(),
            RetryConfig {
                max_retries: 3,
                base_delay: Duration::from_millis(1),
                ..Default::default()
            },
        );
        let config = CompletionConfig::default();
        let result = retry.complete("sys", "usr", &config).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().text, "recovered");
        assert_eq!(mock.call_count(), 2);
    }

    /// RetryProvider default config: 3 retries, 1s delay.
    #[test]
    fn test_retry_provider_default_config() {
        let mock = Arc::new(MockProvider::new("p", "m"));
        let retry = RetryProvider::new(mock);
        assert_eq!(retry.config().max_retries, 3);
        assert_eq!(retry.config().base_delay, Duration::from_secs(1));
    }

    #[test]
    fn an_unknown_alias_is_auth_without_an_http_status() {
        let err = resolve_claude_alias("unknown").unwrap_err();
        assert!(
            matches!(err, ProviderError::Auth { status: None, .. }),
            "{err:?}"
        );
    }

    /// The three behaviours the function documents: a known alias resolves, a literal
    /// `claude-` id passes through, and anything else is an `Auth` error.
    #[test]
    fn test_resolve_claude_alias_resolves_passes_through_and_rejects() {
        assert_eq!(resolve_claude_alias("opus").unwrap(), "claude-opus-4-7");
        assert_eq!(
            resolve_claude_alias("claude-custom").unwrap(),
            "claude-custom"
        );
        assert!(resolve_claude_alias("unknown").is_err());
    }

    #[test]
    fn test_resolve_claude_alias_opus_returns_claude_opus_4_7() {
        let result = resolve_claude_alias("opus").unwrap();
        assert_eq!(result, "claude-opus-4-7");
    }

    #[test]
    fn test_resolve_claude_alias_sonnet_returns_claude_sonnet_4_6() {
        let result = resolve_claude_alias("sonnet").unwrap();
        assert_eq!(result, "claude-sonnet-4-6");
    }

    #[test]
    fn test_resolve_claude_alias_haiku_returns_claude_haiku_4_5_20251001() {
        let result = resolve_claude_alias("haiku").unwrap();
        assert_eq!(result, "claude-haiku-4-5-20251001");
    }

    /// Consumers who pinned "claude-opus-4-6" from v0.1.x get the string passed through
    /// unchanged — backward compatibility for callers that already resolved the alias.
    #[test]
    fn test_resolve_claude_alias_accepts_literal_claude_opus_4_6_passthrough() {
        // Consumers may have pinned the string "claude-opus-4-6" from v0.1.x;
        // the resolver must pass any string containing "claude-" through unchanged.
        assert_eq!(
            resolve_claude_alias("claude-opus-4-6").unwrap(),
            "claude-opus-4-6"
        );
    }

    #[test]
    fn finish_reason_keeps_an_unknown_wire_value_instead_of_dropping_it() {
        // The capture campaign returned THREE observed values — stop, length and
        // `load` — and `load` appeared in no documentation the project had. The
        // space of wire values is NOT closed.
        let r = FinishReason::from_wire("something_new_2027");
        assert_eq!(r, FinishReason::Other("something_new_2027".into()));
    }

    #[test]
    fn finish_reason_other_is_capped_at_64_chars_on_a_char_boundary() {
        // Wire text entering PUBLIC, SERIALIZED telemetry. The crate caps
        // everything else that comes from outside; a reason is a word.
        let long = "á".repeat(200);
        let FinishReason::Other(s) = FinishReason::from_wire(&long) else {
            panic!("an unknown value must land in Other")
        };
        assert!(s.chars().count() <= 64);
    }

    #[test]
    fn an_external_implementor_can_report_real_telemetry_not_only_unmeasured() {
        // `#[non_exhaustive]` on a STRUCT forbids literal construction from
        // another crate. Without builders, an external provider could only ever
        // say "unmeasured" — even holding the numbers. That would contradict the
        // very argument that made complete() return a richer type.
        let t = CompletionTelemetry::unmeasured()
            .with_finish(FinishReason::Stop)
            .with_completion_tokens(602);
        assert_eq!(t.finish, Some(FinishReason::Stop));
        assert_eq!(t.completion_tokens, Some(602));
    }

    #[test]
    fn from_string_yields_unmeasured_never_zeros() {
        let c: Completion = "hello".to_string().into();
        assert_eq!(
            c.telemetry.completion_tokens, None,
            "a 0 meaning 'could not measure' is the same lie as a zeroed input size"
        );
    }

    #[test]
    fn completion_new_takes_only_the_mandatory_field() {
        // A fixed-arity `new` on a #[non_exhaustive] type breaks with the first
        // new field — exactly the trap the sibling builder exists to avoid.
        let c = Completion::new("text".into());
        assert_eq!(c.text, "text");
    }

    #[test]
    fn unsupported_is_distinguishable_from_measured_zero() {
        // Three states, not two: "the backend cannot", "it can and the model did
        // not reason", "it can and it reasoned". An Option would collapse the
        // first two.
        assert_ne!(
            ReasoningState::Unsupported {
                backend: "anthropic".into(),
                chars: Some(0),
                text: None,
            },
            ReasoningState::Measured {
                chars: 0,
                text: None
            }
        );
    }

    #[test]
    fn the_default_covers_the_largest_measured_demand() {
        // A-7. `glm-5.2` demanded 10 686 completion tokens with the REAL system prompt on the
        // 62k bundle, so 16 384 cut a demand that was measured, not imagined. And in the
        // degraded run `eb-run-1800.json` Caspar's SECOND candidate is measured converging at
        // both 8 192 and 16 384 — with the 4.0.0 default that `degraded 2/3` would have been 3/3.
        //
        // 32 768 raises it further, for the pool of models measured converging somewhere between
        // 16 384 and 32 768 tokens (`4.2.0`). What it does NOT buy is worth pinning in the same
        // breath: `deepseek-v4-pro` converges at no value tried, 32 768 included. The budget was
        // never the whole problem for a pathological reasoner; the reasoning channel is, and
        // that is what `ReasoningControl` is for. Reading either raise as "fixed" repeats the
        // reporter's own first hypothesis, which they measured until it broke.
        assert_eq!(CompletionConfig::default().max_tokens, 32_768);
    }
    // ---------------------------------------------------------------------
    // `reasoning_trace`: the four things activating it accepts.
    // ---------------------------------------------------------------------

    /// The four warnings A-9 makes a REQUIREMENT of this flag, each keyed by a phrase that
    /// cannot survive a rewrite that drops the point.
    ///
    /// Guarded mechanically because the promise already broke once: the flag's own rustdoc said
    /// the four were "documented where the report field it feeds is defined", and that field's
    /// rustdoc did not carry them. A pointer to a document that does not say the thing is worse
    /// than no pointer — the reader follows it and comes back believing they read the warning.
    const TRACE_WARNINGS: [(&str, &str); 4] = [
        ("whose text it is", "model"),
        ("it skips the Validator", "Validator"),
        ("it is not redacted", "redact"),
        ("how big it can get", "max_rotations"),
    ];

    #[test]
    fn debug_never_prints_the_trace_however_it_is_composed() {
        // At the TYPE, not at each call site. The trace is model-authored text that never
        // passes the `Validator` and is never redacted; one diagnostic in this crate carried
        // it through `{:?}` before this impl existed, and a consumer logging a
        // `ProviderError` -- which derives `Debug` and can hold this -- still would.
        //
        // The elision is announced rather than silent, the same shape `ClaudeProvider` uses
        // for its API key: a `Debug` that drops a field misleads whoever reads it.
        let secret = "a private chain of thought";
        for state in [
            ReasoningState::Measured {
                chars: secret.chars().count(),
                text: Some(secret.to_string()),
            },
            ReasoningState::Unsupported {
                backend: "anthropic".to_string(),
                chars: Some(secret.chars().count()),
                text: Some(secret.to_string()),
            },
        ] {
            let rendered = format!("{state:?}");
            assert!(
                !rendered.contains(secret),
                "the trace reached a Debug rendering: {rendered}"
            );
            assert!(
                rendered.contains("withheld"),
                "the elision must be announced, not silent: {rendered}"
            );
            assert!(
                rendered.contains("26"),
                "the length survives, because that is the measurement: {rendered}"
            );
        }

        // And it survives one level up, which is the case that actually reaches a consumer.
        let wrapped = format!(
            "{:?}",
            CompletionTelemetry::unmeasured().with_reasoning(ReasoningState::Measured {
                chars: secret.chars().count(),
                text: Some(secret.to_string()),
            })
        );
        assert!(!wrapped.contains(secret), "{wrapped}");
    }

    #[test]
    fn the_published_wire_vocabularies_are_translated_and_nothing_else_is() {
        // Lives HERE, next to `from_wire`, and NOT only in the provider that motivated it:
        // `openai_compat.rs` is feature-gated, so the per-commit run on the default feature
        // set never compiled the assertion that guards these literals. Deleting them left
        // that gate green -- which is the same shape as every other round of this decision.
        //
        // What lands in `Other` decides what the empty-completion message may claim: an
        // untranslated reason renders as "cannot be told", so a value a vendor publishes
        // that falls through here turns a knowable case into an unknowable one.
        // THREE wires, not two: `from_wire` is also what the native Ollama path reads
        // `done_reason` with. Its published set -- `stop`, `length`, `load` -- is a subset
        // of what is listed here, so the claim "no vendor publishes it" holds for that wire
        // too rather than being scoped away from it.
        let published_and_not_the_budget = [
            // OpenAI-compatible
            "stop",
            "content_filter",
            "tool_calls",
            "function_call",
            // Anthropic
            "end_turn",
            "stop_sequence",
            "tool_use",
            "refusal",
            "pause_turn",
        ];
        for raw in published_and_not_the_budget {
            assert_eq!(
                FinishReason::from_wire(raw),
                FinishReason::Stop,
                "{raw} is published and is not the output budget"
            );
            assert_eq!(
                CompletionTelemetry::unmeasured()
                    .with_finish(FinishReason::from_wire(raw))
                    .budget_bearing(),
                BudgetBearing::RuledOut,
                "{raw} must rule the budget out, not leave it undecided"
            );
        }

        // The budget half: published on one wire or the other, and the message must
        // PRESCRIBE for these rather than say the budget cannot be told.
        for raw in ["length", "max_tokens", "model_context_window_exceeded"] {
            assert_eq!(
                FinishReason::from_wire(raw),
                FinishReason::Length,
                "{raw} is how a wire says the response ran out of room"
            );
            assert_eq!(
                CompletionTelemetry::unmeasured()
                    .with_finish(FinishReason::from_wire(raw))
                    .budget_bearing(),
                BudgetBearing::MayExplain,
                "{raw} is exactly the case the cap can explain"
            );
        }
        assert_eq!(FinishReason::from_wire("load"), FinishReason::Load);

        // And the complement: `Other` is what no vendor publishes, on either wire.
        for raw in ["brand_new_reason", "another_unpublished_one"] {
            assert_eq!(
                FinishReason::from_wire(raw),
                FinishReason::Other(raw.to_string())
            );
            assert_eq!(
                CompletionTelemetry::unmeasured()
                    .with_finish(FinishReason::from_wire(raw))
                    .budget_bearing(),
                BudgetBearing::Unknown
            );
        }
    }

    #[test]
    fn the_trace_flag_names_everything_activating_it_accepts() {
        // A flag that transfers responsibility without naming it does not transfer it: whoever
        // turns it on without knowing what it drags along did not choose, they inherited.
        let src = include_str!("provider.rs");
        let start = src
            .find("pub reasoning_trace: bool,")
            .expect("the flag must exist");
        // The rustdoc sits ABOVE the field, so read back to the previous field's declaration.
        let doc_start = src[..start]
            .rfind("pub reasoning: ReasoningControl,")
            .expect("the preceding field anchors the block");
        let doc = &src[doc_start..start];
        for (what, needle) in TRACE_WARNINGS {
            assert!(
                doc.contains(needle),
                "the rustdoc must say {what} (looked for {needle:?})"
            );
        }
    }

    #[test]
    fn the_provider_trace_and_the_verdict_reasoning_are_different_fields() {
        // T-5.2. `AgentOutput::reasoning` is one of the seven verdict keys and exists ALWAYS;
        // this flag captures the PROVIDER's channel, which is another thing entirely. Naming
        // this one `reasoning` would have put two different things under one name in the same
        // output — which is why it is `reasoning_trace`.
        //
        // Asserted on the TYPES rather than on a run: what must never happen is one field
        // overwriting the other, and that is a structural property, not a runtime one.
        let cfg = CompletionConfig::default().with_reasoning_trace(true);
        assert!(cfg.reasoning_trace);
        // The verdict's own field is untouched by the flag, and carries text of its own.
        let out = crate::schema::AgentOutput {
            agent: crate::schema::AgentName::Caspar,
            verdict: crate::schema::Verdict::Approve,
            confidence: 0.9,
            summary: "s".to_string(),
            reasoning: "the model's own reasoning, inside the verdict".to_string(),
            findings: Vec::new(),
            recommendation: "go".to_string(),
        };
        assert!(!out.reasoning.is_empty());
    }
    // ---------------------------------------------------------------------
    // The synthetic HTTP status is gone from the tree.
    // ---------------------------------------------------------------------

    #[test]
    fn no_synthetic_http_status_survives_anywhere_in_the_crate() {
        // The no-synthetic-status rule, as a MECHANICAL check rather than a reading. The sentinel this looks for was
        // a contract failure wearing an HTTP error's clothes, and that disguise is the root
        // cause of the misdiagnosis the typed failure classes fixed: it inherited run-wide
        // semantics by carrying the wrong type.
        //
        // The needle is BUILT from parts, so this test's own source does not contain it. The
        // same self-reference already made a sibling check pass while guarding nothing.
        let needle = concat!("PARSE_", "FAILURE_STATUS");
        //
        // With it gone, `Http.status` only ever holds a real status -- which makes lineage
        // condemnation honest BY CONSTRUCTION rather than by comment.
        //
        // WALKED, never enumerated. The list used to name four files and omitted
        // `providers/openai_compat.rs` -- the one the sentinel was actually CONSTRUCTED in.
        // All three reviewers found that independently, and it is the same failure the
        // record-site guard had: a hand-maintained allowlist reports success over whatever
        // nobody remembered to add, and this one backs an acceptance criterion.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("src/ must be readable") {
                let path = entry.expect("a readable entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        files.sort();
        assert!(
            files.len() >= 10,
            "the walk found {} files; it is not reaching src/",
            files.len()
        );

        // The SHAPE as well as the name. Deleting the constant and writing the literal back
        // would restore the defect while leaving a name-only check green, so the disguise is
        // searched for as it would actually be worn.
        let shape = concat!("status: ", "0");
        for path in files {
            let file = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            let src = std::fs::read_to_string(&path).expect("a readable source file");
            assert!(
                !src.contains(needle),
                "the disguise is still alive in {file}"
            );
            // CODE only. Documenting where the sentinel went is exactly what a reader coming
            // from `3.2.0` needs, and a guard that forbids naming the thing it removed makes
            // the removal undocumentable — the same correction `check_r0.sh` already took.
            let code: String = src
                .lines()
                .filter(|l| {
                    let t = l.trim_start();
                    !t.starts_with("//")
                })
                .collect::<Vec<_>>()
                .join(
                    "
",
                );
            assert!(
                !code.contains(shape),
                "a synthetic zero status was written back by hand in {file}"
            );
        }
    }

    #[test]
    fn a_refused_redirect_is_mage_local_and_never_retried() {
        // The one site that was NOT a content failure and still used the sentinel. It kept the
        // zero for three properties — never a real status, non-retryable, mage-local — and only
        // the first of those came from the zero itself.
        //
        // It lands in `ResponseContract` because that is where its CONSEQUENCE lives, which is
        // the unit of separation in this error type. What it must never be: `Network`, whose
        // connection class trips the endpoint-down latch and would abort a whole run over a
        // misconfigured redirect chain on one seat.
        let e = ProviderError::ResponseContract {
            reason: ResponseContractCause::RedirectRefused,
            detail: String::new(),
        };
        assert!(!is_retryable(&e));
        // Same chain, same failure, every time: retrying only spends budget.
        assert!(e.to_string().contains("redirect"));
    }

    /// How many attempts a class is allowed: `1 + limited_max_retries` when it is on the limited
    /// list, `1 + max_retries` otherwise.
    ///
    /// Lives beside the field it reads so the two tasks that consume it do not each rewrite it.
    fn attempts_for(cfg: &RetryConfig, class: RetryClass) -> u32 {
        if cfg.limited_retry_classes.contains(&class) {
            1 + cfg.limited_max_retries
        } else {
            1 + cfg.max_retries
        }
    }

    /// The two classes that can burn a whole `client_timeout` get two attempts; everything else
    /// keeps four.
    ///
    /// `Http` covers 429 and the transient 5xx: those fail fast, so four of them cost seconds.
    /// A `Timeout` costs the client timeout each time, which is what the shorter count is for.
    #[test]
    fn a_limited_class_gets_two_attempts_not_four() {
        let cfg = RetryConfig::default();
        assert_eq!(attempts_for(&cfg, RetryClass::Timeout), 2);
        assert_eq!(attempts_for(&cfg, RetryClass::Network), 2);
        assert_eq!(attempts_for(&cfg, RetryClass::Http), 4);
    }

    /// "Do not retry, rotate straight away" is a legitimate choice and is not rejected.
    ///
    /// This crate imposes no artificial ceilings; a consumer who wants to reach a different
    /// lineage on the first hang is entitled to say so.
    #[test]
    fn zero_limited_retries_is_legitimate_and_not_rejected() {
        // `RetryConfig` has no builders by design — fields over `Default`. Inside the crate the
        // struct-update form is available and clippy prefers it; an outside consumer, for whom
        // `#[non_exhaustive]` forbids the literal, assigns the field instead.
        let cfg = RetryConfig {
            limited_max_retries: 0,
            ..Default::default()
        };
        assert_eq!(attempts_for(&cfg, RetryClass::Timeout), 1);
    }

    /// `flat_classes` and `limited_retry_classes` are ORTHOGONAL: one governs the backoff shape,
    /// the other the attempt count. A class appearing in both is expected, not a conflict.
    #[test]
    fn the_two_class_lists_are_orthogonal() {
        let cfg = RetryConfig::default();
        for class in [RetryClass::Timeout, RetryClass::Network] {
            assert!(
                cfg.flat_classes.contains(&class),
                "{class:?} should back off flat"
            );
            assert!(
                cfg.limited_retry_classes.contains(&class),
                "{class:?} should also be attempt-limited; the lists govern different things"
            );
        }
    }

    /// The seven values of the time budget, each pinned by its NUMBER.
    ///
    /// Assertions on the value rather than on a range: a range test passes before the work
    /// starts — the old values fall inside it too — and that is not a Red phase, it is a task
    /// without one.
    ///
    /// The three unchanged ones are asserted as well — `DEFAULT_CLIENT_TIMEOUT`,
    /// `retry_after_cap` and `max_retries`. Without them there is no way to tell "was not
    /// touched" from "was touched by accident" while the other four moved or arrived.
    ///
    /// Six of the seven are here; the seventh is the agent ceiling, which belongs to
    /// `MagiConfig` and is pinned by `the_agent_ceiling_covers_the_worst_case_of_the_chain`.
    #[test]
    fn the_seven_defaults_are_exactly_these() {
        let r = RetryConfig::default();
        // `client_timeout` is not a field of `RetryConfig`: it belongs to each provider's HTTP
        // client, and the shared default is this constant.
        assert_eq!(DEFAULT_CLIENT_TIMEOUT, Duration::from_secs(600)); // 300 -> 600
        assert_eq!(r.retry_after_cap, Duration::from_secs(300)); // unchanged
        assert_eq!(r.max_retries, 3); // unchanged
        assert_eq!(
            r.limited_retry_classes,
            vec![RetryClass::Timeout, RetryClass::Network]
        );
        assert_eq!(r.limited_max_retries, 1);
        assert_eq!(r.operation_budget, Duration::from_secs(900)); // 450 -> 900
        assert_eq!(CompletionConfig::default().max_tokens, 32_768); // 16_384 -> 32_768
    }

    /// The backstop sits in the window `budget_window` derives, which keeps the HANG floor and
    /// caps how much of a third hang's clock the budget can waste.
    ///
    /// The window is DERIVED rather than the literal `[302, 603)`, which was only ever what
    /// `budget_window` gives for the OLD `client_timeout` of 300 s: a literal range would keep
    /// passing after the client timeout moved, describing a window the crate no longer uses.
    /// The budget lets the second attempt of a hang run (determinism) AND does not reach past a
    /// third hang's worth of clock the attempt count already makes moot. This is NOT a claim
    /// about the `Retry-After` path — that path's own cadence runs on `retry_after_cap`,
    /// independent of `client_timeout`; see `retry_after_hops_within`. Moving the budget outside
    /// this window breaks the hang property, silently.
    #[test]
    fn the_backstop_sits_in_the_hang_window_budget_window_derives() {
        let b = RetryConfig::default().operation_budget;
        let window = budget_window(DEFAULT_CLIENT_TIMEOUT, RetryConfig::default().base_delay);
        assert!(
            window.contains(&b),
            "budget {b:?} fell outside {window:?}: the hang property is now broken"
        );
    }

    /// How many honoured `Retry-After` waits the operation budget admits before its reactive
    /// check cuts the chain — governed by `retry_after_cap`, NOT by `client_timeout`.
    ///
    /// `4.2.0` doubled `operation_budget` (450 -> 900) alongside `client_timeout`, but
    /// `retry_after_cap` did not move (still 300 s): the count this admits grew from ONE to TWO,
    /// not by design but as a side effect of two numbers that used to coincide
    /// (`client_timeout == retry_after_cap == 300 s` before `4.2.0`) no longer doing so. Pinned
    /// by value so a future change to either input has to look at this number rather than
    /// inherit a stale claim about which check cuts the chain.
    #[test]
    fn the_budget_now_admits_two_honoured_retry_after_waits_not_one() {
        let r = RetryConfig::default();
        assert_eq!(
            retry_after_hops_within(r.operation_budget, r.retry_after_cap, r.base_delay),
            2,
            "900s / (300s + 1s) must admit exactly two honoured waits"
        );
        // The `4.0.0` triple: only ONE fit, because the budget had not yet been raised.
        assert_eq!(
            retry_after_hops_within(
                Duration::from_secs(450),
                Duration::from_secs(300),
                Duration::from_secs(1)
            ),
            1,
            "the pre-4.2.0 450s budget must still admit exactly one honoured wait"
        );
    }

    /// The re-derived invariant holds with the shipped defaults.
    ///
    /// Everything is derived rather than literal, so the test stays true if someone moves
    /// `base_delay` or the client timeout — which is the same reason the budget window is
    /// expressed as a formula rather than as `[302, 603)` alone.
    ///
    /// The OLD invariant is not asserted. A test demanding that something FAIL breaks the day
    /// someone picks values where it happens to hold — and nothing would be wrong with that — so
    /// it is a maintenance trap over a relation that no longer governs anything. It lives in the
    /// rustdoc, which is where a reader arriving from `3.1.0` will look for it.
    #[test]
    fn the_re_derived_invariant_holds_with_the_shipped_defaults() {
        let r = RetryConfig::default();
        let ceiling = crate::orchestrator::MagiConfig::default().timeout.as_secs();
        // The REAL backoff, not filler: `Timeout` and `Network` are in `flat_classes`, so their
        // wait is FLAT (`base_delay`) rather than exponential, and with one limited retry there
        // is exactly one of them between the two attempts.
        let backoffs = r.limited_max_retries as u64 * r.base_delay.as_secs();
        let chain =
            (1 + r.limited_max_retries as u64) * DEFAULT_CLIENT_TIMEOUT.as_secs() + backoffs;
        assert!(
            chain <= ceiling,
            "the chain's worst case ({chain}s) must fit under the agent ceiling ({ceiling}s)"
        );
    }

    /// The client timeout covers the default cap at the slowest speed the default is declared
    /// to cover. `MIN_MEASURED_TOK_S` is a derivation PIN, not a runtime guard: the crate does
    /// not know a model's speed before it runs. Raising the cap without this test going red is
    /// what `4.1.0` almost did.
    #[test]
    fn the_client_timeout_covers_the_default_cap_at_the_measured_floor_speed() {
        let cap = u64::from(CompletionConfig::default().max_tokens);
        let needed = cap.div_ceil(MIN_MEASURED_TOK_S);
        assert!(
            DEFAULT_CLIENT_TIMEOUT.as_secs() >= needed,
            "{cap} tokens at {MIN_MEASURED_TOK_S} tok/s need {needed}s; the client timeout is {}s",
            DEFAULT_CLIENT_TIMEOUT.as_secs()
        );
    }

    /// One second matters: the ceiling must cover the whole chain, and 1 200 would sit one
    /// second BELOW it (2 × 600 + 1 = 1 201), cutting the second attempt of a hang opaquely.
    #[test]
    fn the_agent_ceiling_is_not_rounded_below_the_chain() {
        let r = RetryConfig::default();
        let ceiling = crate::orchestrator::MagiConfig::default().timeout.as_secs();
        let chain = (1 + u64::from(r.limited_max_retries)) * DEFAULT_CLIENT_TIMEOUT.as_secs()
            + u64::from(r.limited_max_retries) * r.base_delay.as_secs();
        assert!(ceiling >= chain, "{ceiling} < {chain}");
    }

    /// One honoured wait that eats the whole budget is flagged.
    ///
    /// A wait at least as long as the budget runs IN FULL — the check is at the top of an
    /// iteration and the sleep at the bottom, so it is never interrupted — and overruns the
    /// budget, so the chain gets at most one of them before abandoning.
    #[test]
    fn a_single_honoured_wait_that_eats_the_whole_budget_is_flagged() {
        let c = RetryConfig {
            retry_after_cap: Duration::from_secs(500),
            operation_budget: Duration::from_secs(450),
            ..Default::default()
        };
        assert!(
            c.dangerous_settings()
                .iter()
                .any(|w| w.contains("retry_after_cap") && w.contains("operation_budget")),
            "a cap that overruns the whole budget must be reported"
        );
    }

    /// Equality already produces the condition, which is why the comparison is `>=`.
    #[test]
    fn a_wait_exactly_equal_to_the_budget_is_flagged_too() {
        let c = RetryConfig {
            retry_after_cap: Duration::from_secs(450),
            operation_budget: Duration::from_secs(450),
            ..Default::default()
        };
        assert!(
            c.dangerous_settings()
                .iter()
                .any(|w| w.contains("retry_after_cap")),
            "at equality one honoured wait already consumes the whole budget"
        );
    }

    /// The test that makes the one above honest.
    ///
    /// A guard that fires on its own shipped defaults is switched off on day one, and then it
    /// guards nothing. Note this is also why the comparison is not against the ACCUMULATED
    /// chain: `max_retries * retry_after_cap` is `900 s` (`3 * 300 s`) against a `900 s` budget —
    /// equal, not merely close, since `4.2.0` doubled the budget alongside the client timeout —
    /// so that form would fire on every default run — and it would be a false positive, because
    /// the budget cutting a Retry-After chain is the design.
    #[test]
    fn the_crate_defaults_produce_no_retry_after_warning() {
        let c = RetryConfig::default();
        assert!(
            !c.dangerous_settings()
                .iter()
                .any(|w| w.contains("retry_after_cap")),
            "the shipped defaults must not trip their own guard"
        );
    }

    /// The default lands inside its own window.
    ///
    /// An earlier form of this used `(1 + limited_max_retries) * ct + 2` as the floor, giving
    /// 602 — and with that the guard would have fired on the crate's own defaults. The check that
    /// must NOT cut is the FIRST one, not the second.
    #[test]
    fn the_default_budget_lands_inside_its_own_window() {
        let c = RetryConfig::default();
        assert!(budget_window(DEFAULT_CLIENT_TIMEOUT, c.base_delay).contains(&c.operation_budget));
    }

    /// The window MOVES with both of its inputs.
    ///
    /// The second half is what the previous docstring claimed and the body did not do: moving
    /// `base_delay` has to move the window, or the guard lies for anyone who changes it.
    #[test]
    fn the_window_moves_with_client_timeout_and_base_delay() {
        let secs = Duration::from_secs;
        assert_eq!(budget_window(secs(300), secs(1)), secs(302)..secs(603));
        assert_eq!(budget_window(secs(600), secs(1)), secs(602)..secs(1203));
        // A 450 s budget — correct for the PRE-4.2.0 shipped 300 s client timeout — no longer
        // serves a 600 s one, and the guard must say so.
        assert!(!budget_window(secs(600), secs(1)).contains(&secs(450)));
        assert_eq!(budget_window(secs(300), secs(5)), secs(306)..secs(611));
        // And the sub-second term survives instead of collapsing into the zero case.
        assert_eq!(
            budget_window(secs(300), Duration::from_millis(500)).start,
            Duration::from_millis(301_500)
        );
    }

    /// A sub-second `base_delay` MOVES the floor; the guard must not round it away.
    ///
    /// `budget_window` took whole seconds, so a `base_delay` of 500 ms collapsed into the same
    /// window as a `base_delay` of ZERO, and a budget genuinely below the floor drew no warning.
    /// The blind band is under a second wide on a 600 s scale — which is exactly why it would
    /// never be found by reading the output, only by asserting the property.
    #[test]
    fn the_floor_guard_does_not_round_a_sub_second_base_delay_away() {
        // Shipped `ct` of 600 s and a 500 ms base delay put the floor at 601.5 s, so 601 s is
        // below it and must warn. Truncation moves that floor to 601 s and the warning vanishes.
        let c = RetryConfig {
            base_delay: Duration::from_millis(500),
            operation_budget: Duration::from_secs(601),
            ..Default::default()
        };
        assert!(
            c.dangerous_settings()
                .iter()
                .any(|w| w.contains("second attempt")),
            "601s is below the 601.5s floor a 500ms base_delay implies, and must warn"
        );
    }

    /// A budget INSIDE the window says nothing — the crate must not warn about itself.
    #[test]
    fn a_budget_inside_the_window_says_nothing() {
        let c = RetryConfig::default();
        assert!(
            !c.dangerous_settings()
                .iter()
                .any(|w| w.contains("second attempt"))
        );
    }

    /// The guard is WIRED into `dangerous_settings`, not merely defined.
    ///
    /// `budget_window` can be flawless and called by nobody. This crosses the function with its
    /// consumer: without it the window would be a correct function that guards nothing.
    #[test]
    fn the_window_guard_is_wired_into_dangerous_settings() {
        // Both under the floor: one just below it, one far below. Over the CEILING no longer
        // warns, deliberately — that is what a raised client timeout produces, and the guard
        // stopped firing on the configuration its own documentation prescribes.
        for secs in [601u64, 10] {
            let c = RetryConfig {
                operation_budget: Duration::from_secs(secs),
                ..Default::default()
            };
            assert!(
                !c.dangerous_settings().is_empty(),
                "budget {secs}s is below the floor and should have warned"
            );
        }
        // The counterpart — a budget above the window staying silent — is
        // `the_documented_local_recipe_does_not_trip_the_window_guard`, which asserts the same
        // 1800 s case with the reasoning attached. Repeating it here would be a third copy.
    }

    /// The message's printed formula agrees with `budget_window`.
    ///
    /// The message hands the consumer a formula to compute their OWN window with, since the
    /// guard can only assume the shipped client timeout. Nothing related the two before, so
    /// changing `budget_window` would let the printed formula drift silently — the same "text
    /// that outlived its code" class this round exists to remove.
    #[test]
    fn the_window_message_formula_agrees_with_budget_window() {
        // NOT the default `base_delay` of 1 s, and that is the whole point: with `bd = 1` every
        // number the message could hardcode equals the number the function computes, so a message
        // carrying the literals `602`/`1203` would pass this test while calling `budget_window`
        // never — which is precisely the drift it exists to catch.
        let bd = Duration::from_secs(5);
        let c = RetryConfig {
            operation_budget: Duration::from_secs(200), // outside, so the guard fires
            base_delay: bd,
            ..Default::default()
        };
        let msg = c
            .dangerous_settings()
            .into_iter()
            .find(|w| w.contains("second attempt"))
            .expect("the guard fires for a budget under the floor");

        // The FLOOR it printed must be the one the function computes. The message stopped
        // carrying the ceiling when the guard stopped firing above it.
        let shipped = budget_window(DEFAULT_CLIENT_TIMEOUT, bd);
        assert!(
            msg.contains(&format!("below {:?}", shipped.start)),
            "the printed floor must be the one the function computes: {msg}"
        );

        // And the formula it printed must be the one a consumer substitutes their own client
        // timeout into. (That `budget_window` agrees with itself for another `ct` is covered by
        // `the_window_moves_with_client_timeout_and_base_delay`; repeating it here would be the
        // duplication this round removed elsewhere.)
        assert!(
            msg.contains(&format!("ct + {bd:?} + {WINDOW_STRICTNESS_MARGIN:?}")),
            "the message must carry the formula a consumer substitutes into: {msg}"
        );
    }

    /// Following the documented local-deployment recipe must NOT trip the guard.
    ///
    /// The guidance on `MagiConfig::timeout` says to raise `client_timeout` FIRST and then keep
    /// the budget inside ITS window. A consumer who does exactly that — `ct = 1200`, double the
    /// shipped default, budget `1800` — would be warned if the guard compared against the raised
    /// value, because the guard only ever compares against the shipped 600 s. A notice that
    /// fires on the configuration its own documentation prescribes is filtered on day one, taking
    /// the genuinely broken case with it. That is the pattern F-10 was rewritten to remove.
    #[test]
    fn the_documented_local_recipe_does_not_trip_the_window_guard() {
        let c = RetryConfig {
            operation_budget: Duration::from_secs(1_800),
            ..Default::default()
        };
        assert!(
            !c.dangerous_settings()
                .iter()
                .any(|w| w.contains("second attempt")),
            "a budget correct for a raised client timeout must not be reported as broken"
        );
    }

    /// A budget under the floor is still reported — that is the case worth having.
    ///
    /// Below the floor the budget cuts before the second attempt of a hang starts, losing the
    /// determinism the per-class count exists for. Above the ceiling costs wall clock and is what
    /// a legitimately raised client timeout produces, so only the floor is worth a notice.
    #[test]
    fn a_budget_under_the_floor_is_still_reported() {
        let c = RetryConfig {
            operation_budget: Duration::from_secs(200),
            ..Default::default()
        };
        assert!(
            c.dangerous_settings()
                .iter()
                .any(|w| w.contains("second attempt")),
            "losing the second attempt is silent, so it must be announced"
        );
    }

    /// `limited_max_retries` above `max_retries` is capped by the loop, so it must be reported.
    ///
    /// The loop is `0..=max_retries`, so a consumer asking for ten limited retries against three
    /// general ones gets four attempts, not eleven — silently. All three reviewers raised this
    /// independently.
    #[test]
    fn a_limited_count_above_the_general_one_is_reported() {
        let c = RetryConfig {
            max_retries: 3,
            limited_max_retries: 10,
            ..Default::default()
        };
        assert!(
            c.dangerous_settings()
                .iter()
                .any(|w| w.contains("limited_max_retries") && w.contains("max_retries")),
            "a knob that is silently ignored above a threshold must say so"
        );
    }

    /// `budget_window` cannot overflow, however absurd its inputs.
    ///
    /// `base_delay` is a `Duration` a consumer sets directly, so `2 * bd` is reachable from a
    /// public field. Panicking in a warning path would take down the consumer's process for our
    /// own arithmetic.
    #[test]
    fn the_window_saturates_instead_of_overflowing() {
        let w = budget_window(Duration::MAX, Duration::MAX);
        assert!(w.start <= w.end, "a saturated window must stay well-formed");
        // And the guard that calls it must not panic either.
        let c = RetryConfig {
            base_delay: Duration::from_secs(u64::MAX),
            ..Default::default()
        };
        let _ = c.dangerous_settings();
    }

    /// The mixed-class chain does NOT fit under the agent ceiling, and the rustdoc says so.
    ///
    /// A `429` keeps the general count and each honoured `Retry-After` runs in full, so such a
    /// chain is bounded by `operation_budget + client_timeout`, not by the limited-class formula.
    /// Pinned so the prose cannot drift: if someone raises the ceiling past the mixed bound, this
    /// test says the caveat about losing the typed abandonment can go.
    #[test]
    fn the_mixed_class_chain_exceeds_the_ceiling_which_the_rustdoc_states() {
        let r = RetryConfig::default();
        let ceiling = crate::orchestrator::MagiConfig::default().timeout.as_secs();
        let homogeneous = (1 + r.limited_max_retries as u64) * DEFAULT_CLIENT_TIMEOUT.as_secs()
            + r.limited_max_retries as u64 * r.base_delay.as_secs();
        assert!(
            homogeneous <= ceiling,
            "the limited-class chain must fit: {homogeneous} vs {ceiling}"
        );
        // The BINDING term is whichever of the two waits is larger, not `client_timeout`. Before
        // `4.2.0` the shipped values coincided at 300 s, so deriving it from the client timeout
        // alone would have pinned a coincidence and stayed green for a consumer who raised only
        // the cap; with the shipped client timeout now clearly the larger of the two (600 s
        // against 301 s), computing the max explicitly is what keeps this honest either way.
        let longest_wait = DEFAULT_CLIENT_TIMEOUT
            .as_secs()
            .max(r.retry_after_cap.as_secs() + 1); // +1: RETRY_AFTER_JITTER
        let mixed = r.operation_budget.as_secs() + longest_wait;
        assert!(
            mixed > ceiling,
            "if the mixed bound ({mixed}s) now fits under {ceiling}s, the rustdoc caveat about losing the typed abandonment is stale"
        );
        assert!(
            longest_wait >= r.retry_after_cap.as_secs(),
            "the bound must follow retry_after_cap when it exceeds the client timeout"
        );
    }

    /// The floor guard cannot see a raised client timeout, and the blind spot is pinned.
    ///
    /// A consumer who follows step one of the local recipe (`ct = 1200`, double the shipped
    /// default) and leaves the budget at the shipped 900 is genuinely below THEIR floor of
    /// 1 202 — and gets no warning, because the guard computes from the shipped 600. Asserted
    /// deliberately: it is the documented limit of a guard that cannot reach the provider's
    /// client, not an oversight to be found by a consumer.
    #[test]
    fn the_floor_guard_cannot_see_a_raised_client_timeout() {
        let c = RetryConfig::default(); // budget 900, correct for ct = 600
        let real_floor = budget_window(Duration::from_secs(1_200), c.base_delay).start;
        assert!(c.operation_budget < real_floor);
        assert!(
            !c.dangerous_settings()
                .iter()
                .any(|w| w.contains("second attempt")),
            "silent by construction: below the real floor of {real_floor:?} for ct = 1200, and the guard cannot know"
        );
    }

    /// With no fallback pool the worst case is one model, which is what the rustdoc publishes.
    ///
    /// The no-rotation arm was asserted nowhere: every existing case declared a pool.
    #[test]
    fn the_worst_case_with_no_pool_is_one_model() {
        let magi = crate::orchestrator::MagiBuilder::new(crate::test_support::ScriptProvider::new(
            "m-default",
            vec![crate::test_support::Beh::Ok],
        )
            as std::sync::Arc<dyn LlmProvider>)
        .build()
        .expect("the default trio builds");
        assert_eq!(
            magi.worst_case_per_seat(),
            Duration::from_secs(2_640),
            "1320 x 2 x 1: rotation is not engaged without a pool, which MagiConfig::timeout publishes as 44 minutes"
        );
    }

    /// The attempt cap and an exhausted general chain produce the SAME error for the same class.
    ///
    /// The break's "same exit path" was a comment, and the value it governs is consequential:
    /// `ProviderError::Http`'s status drives lineage condemnation, so a divergence here would
    /// change when a run aborts. Two reviewers flagged it as unverified; this is the verification.
    #[tokio::test]
    async fn the_attempt_cap_and_an_exhausted_chain_agree() {
        // Same class, same failure, two routes out: once through the per-class cap, once through
        // the general `attempt == max_retries` return.
        let via_cap = {
            let inner = Arc::new(FailingProvider::new(ProviderError::Timeout {
                message: "hang".into(),
            }));
            let p = RetryProvider::with_config(
                inner,
                RetryConfig {
                    base_delay: Duration::ZERO,
                    max_retries: 5,
                    limited_max_retries: 1, // the cap is what ends it
                    ..Default::default()
                },
            );
            p.complete("s", "u", &CompletionConfig::default())
                .await
                .unwrap_err()
        };
        let via_exhaustion = {
            let inner = Arc::new(FailingProvider::new(ProviderError::Timeout {
                message: "hang".into(),
            }));
            let p = RetryProvider::with_config(
                inner,
                RetryConfig {
                    base_delay: Duration::ZERO,
                    max_retries: 1,
                    limited_max_retries: 5, // the general count is what ends it
                    ..Default::default()
                },
            );
            p.complete("s", "u", &CompletionConfig::default())
                .await
                .unwrap_err()
        };
        assert_eq!(
            classify(&via_cap),
            classify(&via_exhaustion),
            "the two exits must be indistinguishable to a consumer: {via_cap} vs {via_exhaustion}"
        );
        assert!(
            matches!(via_cap, ProviderError::Timeout { .. }),
            "both surface the last raw error, not a synthesised one: {via_cap}"
        );
    }

    /// The floor guard is silent for a LOWERED client timeout too, and the message says why.
    ///
    /// The raised direction is pinned by `the_floor_guard_cannot_see_a_raised_client_timeout`;
    /// this is its mirror. With `ct = 60` the real floor is 62, so the shipped 900 is comfortably
    /// above it and warning would be wrong — the guard cannot see either direction, which is the
    /// premise, and the message now states the assumption rather than implying a verdict.
    #[test]
    fn the_floor_guard_is_also_blind_to_a_lowered_client_timeout() {
        let c = RetryConfig::default();
        let real_floor = budget_window(Duration::from_secs(60), c.base_delay).start;
        assert!(c.operation_budget > real_floor);
        assert!(
            !c.dangerous_settings()
                .iter()
                .any(|w| w.contains("second attempt")),
            "correct for ct = 60 as well; the guard reports only what the shipped default implies"
        );
    }

    /// The two exits agree even when a consumer puts `Http` in the limited list.
    ///
    /// The inline comment said the attempt cap and the `Retry-After` abandonment "cannot
    /// interact" — true of the SHIPPED class list, and `limited_retry_classes` is configurable.
    /// A consumer who adds `Http` makes them meet, so the agreement is asserted rather than
    /// reasoned about, on the value that governs lineage condemnation.
    #[tokio::test]
    async fn the_two_exits_agree_for_a_configured_http_class() {
        let make = |limited: u32, general: u32| {
            let inner = Arc::new(FailingProvider::new(ProviderError::Http {
                status: 503,
                body: "err".into(),
                retry_after_raw: vec![],
                received_at: None,
            }));
            RetryProvider::with_config(
                inner,
                RetryConfig {
                    base_delay: Duration::ZERO,
                    max_retries: general,
                    limited_max_retries: limited,
                    // The consumer's choice, not the shipped one.
                    limited_retry_classes: vec![RetryClass::Http],
                    ..Default::default()
                },
            )
        };
        let via_cap = make(1, 5)
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        let via_exhaustion = make(5, 1)
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert_eq!(
            classify(&via_cap),
            classify(&via_exhaustion),
            "both exits must surface the same class: {via_cap} vs {via_exhaustion}"
        );
        assert!(
            matches!(
                (&via_cap, &via_exhaustion),
                (ProviderError::Http { .. }, ProviderError::Http { .. })
            ),
            "and the same shape, since Http.status drives lineage condemnation"
        );
    }

    /// The attempt cap and a PRESENT `Retry-After` actually meet, which the sibling never made
    /// them do.
    ///
    /// `the_two_exits_agree_for_a_configured_http_class` sends `retry_after_raw: vec![]`, so the
    /// header match resolves to `Absent` and both arms that could preempt the cap are skipped —
    /// the two exits it claims to cross never touch. The guard's own comment cited it as the pin
    /// for exactly this interaction, which made it a test that proved something adjacent to what
    /// it was credited with. Both directions are asserted here on a NON-empty header.
    #[tokio::test]
    async fn a_present_retry_after_meets_the_attempt_cap_for_a_configured_http_class() {
        let make = |raw: &str, cap: Duration| {
            let inner = Arc::new(FailingProvider::new(ProviderError::Http {
                status: 503,
                body: "err".into(),
                retry_after_raw: vec![raw.to_string()],
                received_at: None,
            }));
            let retry = RetryProvider::with_config(
                inner.clone(),
                RetryConfig {
                    max_retries: 5,
                    limited_max_retries: 1,
                    limited_retry_classes: vec![RetryClass::Http],
                    retry_after_cap: cap,
                    ..Default::default()
                },
            );
            (inner, retry)
        };

        // HONOURED: the wait is obeyed and the chain still stops where the LIMITED count says,
        // not where `max_retries` would. Without the cap governing, this would be six attempts.
        let (inner, retry) = make("1", Duration::from_secs(300));
        let honoured = retry
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert_eq!(
            inner.calls(),
            2,
            "the limited count governs a chain whose every failure carries an honourable header"
        );
        assert!(
            matches!(honoured, ProviderError::Http { .. }),
            "and the shape survives, since Http.status drives lineage condemnation: {honoured}"
        );

        // TOO LONG: the abandonment wins over the cap, and that ordering is deliberate — the
        // header match sits ABOVE the `attempt >= limit` break. A server asking for longer than
        // the consumer allows is actionable, so it is named instead of being flattened into the
        // attempt-capped exit. The cost is real and stated: this exit does NOT carry a status.
        let (inner, retry) = make("999", Duration::from_secs(10));
        let too_long = retry
            .complete("s", "u", &CompletionConfig::default())
            .await
            .unwrap_err();
        assert_eq!(inner.calls(), 1, "abandoning happens on the first failure");
        assert!(
            matches!(
                too_long,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::RetryAfterTooLong { .. },
                    ..
                }
            ),
            "the abandonment names the cause rather than deferring to the attempt cap: {too_long}"
        );
    }

    // ---- a retry abandoned on a mage-local class does not condemn run-wide ----

    /// A provider that fails with the same error on every call, counting the calls.
    ///
    /// Written standalone rather than on top of `MockProvider::with_responses`, which takes a
    /// FINITE list: these tests need the failure to repeat for as long as the loop asks, and a
    /// list that runs out would end the run for a reason none of them is about.
    struct AlwaysFails {
        err: ProviderError,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl AlwaysFails {
        fn new(err: ProviderError) -> Self {
            Self {
                err,
                calls: std::sync::atomic::AtomicUsize::new(0),
            }
        }

        fn attempts(&self) -> usize {
            self.calls.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    #[async_trait::async_trait]
    impl LlmProvider for AlwaysFails {
        async fn complete(
            &self,
            _system_prompt: &str,
            _user_prompt: &str,
            _config: &CompletionConfig,
        ) -> Result<Completion, ProviderError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err(self.err.clone())
        }

        fn name(&self) -> &str {
            "always-fails"
        }

        fn model(&self) -> &str {
            "always-fails"
        }
    }

    /// The reason the budget exit carries. Values are irrelevant to what these tests assert:
    /// what they check is whether the abandonment survives, not its numbers.
    fn budget_exhausted() -> AbandonReason {
        AbandonReason::OperationBudgetExhausted {
            elapsed: Duration::from_secs(2),
            budget: Duration::from_secs(1),
        }
    }

    /// Retry config for the abandonment tests: `operation_budget` pinned LOW so they EXHAUST it.
    ///
    /// The mirror of the 529 tests' `fast_retry_cfg`, and deliberately not sharing its name: this
    /// one must abandon on the budget exit, that one must reach a successful second attempt.
    /// `max_retries` is pinned so the attempt count discriminates between the budget exit and
    /// the attempt ceiling instead of depending on the default.
    fn exhausting_cfg() -> RetryConfig {
        RetryConfig {
            base_delay: Duration::from_millis(1),
            operation_budget: Duration::ZERO,
            limited_retry_classes: Vec::new(),
            max_retries: 5,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn an_external_network_failure_stays_mage_local() {
        // THE LEAST FAVORABLE CASE, and it is chosen on purpose: of the mage-local
        // classes, `Network` is the one that most resembles a transport failure, so it is the
        // one a narrowing of the predicate would move first.
        let err = ProviderError::external("connection reset", ExternalErrorKind::Network);
        let out = abandon(Some(err), budget_exhausted(), 3);
        assert!(matches!(out, ProviderError::External { .. }));
        assert!(
            is_mage_local(&out),
            "Network sounds like a connection but is mage-local"
        );
    }

    #[test]
    fn abandon_returns_the_original_error_for_a_mage_local_class() {
        // The mage-local property, isolated from the three exits and from any config.
        let err = ProviderError::external("upstream timed out", ExternalErrorKind::Timeout);
        let out = abandon(Some(err), budget_exhausted(), 3);
        assert!(
            matches!(out, ProviderError::External { .. }),
            "a mage-local class exits WITHOUT wrapping"
        );
        assert!(is_mage_local(&out));
    }

    #[test]
    fn abandon_returns_the_original_error_for_an_unreadable_response_contract() {
        // The second of the two classes that are both mage-local and retryable. The test above
        // covers only the first, and a guarantee verified on one of its two members is verified on
        // half of itself.
        // Struct literal rather than the `response_contract` constructor: that one is gated on
        // the HTTP provider features, so under the default feature set it does not exist and
        // this test would not compile. Inside the crate the literal is equivalent -- the
        // constructor's job is capping a detail this test does not exercise.
        let err = ProviderError::ResponseContract {
            reason: ResponseContractCause::Unreadable,
            detail: "cut body".to_string(),
        };
        let out = abandon(Some(err), budget_exhausted(), 3);
        assert!(
            matches!(out, ProviderError::ResponseContract { .. }),
            "the second mage-local class also exits WITHOUT wrapping"
        );
        assert!(is_mage_local(&out));
    }

    #[test]
    fn abandon_keeps_the_typed_abandonment_for_run_wide_classes() {
        // The guard that stops "no wrapping" from widening until it swallows the typed
        // abandonment where that reason IS the diagnosis.
        let err = ProviderError::Http {
            status: 503,
            body: String::new(),
            retry_after_raw: vec![],
            received_at: None,
        };
        let out = abandon(Some(err), budget_exhausted(), 3);
        assert!(matches!(
            out,
            ProviderError::RetryAbandoned {
                reason: AbandonReason::OperationBudgetExhausted { .. },
                attempts: 3
            }
        ));
        assert!(!is_mage_local(&out));
    }

    // The `None` branch, which no other test touches. It is unreachable by
    // construction, and that is exactly why it is pinned: the fallback points in the
    // dangerous direction -- a class promised to be mage-local would exit wrapped.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "abandon() without original error")]
    fn abandon_without_an_original_error_is_loud_in_debug() {
        let _ = abandon(None, budget_exhausted(), 2);
    }

    #[tokio::test]
    async fn a_mage_local_class_survives_the_attempt_cap_exit_too() {
        // Forces exit 6 -- the per-class ceiling -- which is the only one no other test
        // reaches. The budget is GENEROUS on purpose so it cannot win instead.
        let cfg_retry = RetryConfig {
            base_delay: Duration::from_millis(1),
            operation_budget: Duration::from_secs(60),
            limited_retry_classes: vec![crate::backoff::RetryClass::External],
            limited_max_retries: 1,
            max_retries: 5,
            ..Default::default()
        };
        let inner = Arc::new(AlwaysFails::new(ProviderError::external(
            "upstream timed out",
            ExternalErrorKind::Timeout,
        )));
        let provider =
            RetryProvider::with_config(Arc::clone(&inner) as Arc<dyn LlmProvider>, cfg_retry);
        let err = provider
            .complete(SYS, USER, &cfg())
            .await
            .expect_err("it always fails");
        assert_eq!(
            inner.attempts(),
            2,
            "exit 6 must win, the per-class ceiling"
        );
        assert!(
            matches!(err, ProviderError::External { .. }),
            "the post-loop returns the original: the mage-local class exits unwrapped"
        );
        assert!(is_mage_local(&err));
    }

    #[tokio::test]
    async fn a_mage_local_class_survives_the_retry_loop_unwrapped() {
        // THROUGH THE LOOP, not on `abandon()` directly: what is checked here is what a
        // consumer of `RetryProvider` actually receives.
        assert!(
            is_retryable(&ProviderError::external("x", ExternalErrorKind::Timeout)),
            "E-1d requires a retryable class: without that the count does not discriminate"
        );
        let inner = Arc::new(AlwaysFails::new(ProviderError::external(
            "upstream timed out",
            ExternalErrorKind::Timeout,
        )));
        let provider = RetryProvider::with_config(
            Arc::clone(&inner) as Arc<dyn LlmProvider>,
            exhausting_cfg(),
        );
        let err = provider
            .complete(SYS, USER, &cfg())
            .await
            .expect_err("budget exhausted: there can be no success");
        assert_eq!(
            inner.attempts(),
            1,
            "the BUDGET exit (1) wins, not the attempt ceiling (6)"
        );
        assert!(
            matches!(err, ProviderError::External { .. }),
            "a mage-local class cannot exit the loop wrapped: {err:?}"
        );
        assert!(!matches!(err, ProviderError::RetryAbandoned { .. }));
        assert!(is_mage_local(&err));
    }

    #[tokio::test]
    async fn a_run_wide_class_still_comes_out_wrapped() {
        // The MIRROR of the test above, and the reason "no wrapping" cannot widen quietly.
        assert!(
            is_retryable(&ProviderError::Http {
                status: 503,
                body: String::new(),
                retry_after_raw: vec![],
                received_at: None
            }),
            "E-1e requires that 503 be retryable: without that the count does not discriminate"
        );
        let inner = Arc::new(AlwaysFails::new(ProviderError::Http {
            status: 503,
            body: String::new(),
            retry_after_raw: vec![],
            received_at: None,
        }));
        let provider = RetryProvider::with_config(
            Arc::clone(&inner) as Arc<dyn LlmProvider>,
            exhausting_cfg(),
        );
        let err = provider
            .complete(SYS, USER, &cfg())
            .await
            .expect_err("budget exhausted: there can be no success");
        assert_eq!(
            inner.attempts(),
            1,
            "the BUDGET exit must win, not the attempt ceiling"
        );
        assert!(
            matches!(
                err,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::OperationBudgetExhausted { .. },
                    attempts: 1
                }
            ),
            "a run-wide class must keep the typed abandon AND its count: {err:?}"
        );
        assert!(!is_mage_local(&err));
    }

    #[test]
    fn an_unwrapped_external_message_is_still_capped() {
        // Returning the original error widens ONE channel of text this crate did not author:
        // `External.message`, written by somebody else's provider implementation. Before that
        // change, the text left through `RetryAbandoned`, which does not carry it; now it comes back
        // unwrapped and reaches the report.
        //
        // The channel is BOUNDED at construction -- `ProviderError::external` caps it -- and
        // this pins that `abandon` does not re-expand it. Pinned with an assertion rather than
        // a reading, because a reading does not survive the next refactor.
        //
        // `ResponseContract.detail` is NOT a second such channel, and that was measured rather
        // than assumed: this crate authors it, it arrives already redacted by the URL
        // authority's boundary, and it is capped by character count. One channel, not two.
        let cap = crate::error::MAX_EXTERNAL_MESSAGE_BYTES;
        let over = "x".repeat(cap * 3);
        let err = ProviderError::external(over, ExternalErrorKind::Network);
        let out = abandon(Some(err), budget_exhausted(), 3);
        let ProviderError::External { message, .. } = &out else {
            panic!("a mage-local class must come back unwrapped: {out:?}");
        };
        assert!(
            message.len() <= cap,
            "third-party text stays within its cap after the original error is returned unwrapped: {} bytes",
            message.len()
        );
        assert!(
            message.ends_with(crate::error::TRUNCATION_MARKER),
            "and it still says it was cut"
        );
    }

    #[tokio::test]
    async fn a_retry_after_that_is_too_long_abandons_with_the_incremented_count() {
        // The ONLY coverage of exits 4 and 5, which share one `abandon` call shape and
        // one `attempt + 1` count. Without it, touching either is unobserved.
        let cfg_retry = RetryConfig {
            base_delay: Duration::from_millis(1),
            operation_budget: Duration::from_secs(60),
            retry_after_cap: Duration::from_secs(1),
            max_retries: 5,
            ..Default::default()
        };
        let inner = Arc::new(AlwaysFails::new(ProviderError::Http {
            status: 503,
            body: String::new(),
            retry_after_raw: vec!["3600".to_string()],
            received_at: None,
        }));
        let provider =
            RetryProvider::with_config(Arc::clone(&inner) as Arc<dyn LlmProvider>, cfg_retry);
        let err = provider
            .complete(SYS, USER, &cfg())
            .await
            .expect_err("it always fails");
        assert_eq!(inner.attempts(), 1, "the Retry-After TooLong exit must win");
        assert!(
            matches!(
                err,
                ProviderError::RetryAbandoned {
                    reason: AbandonReason::RetryAfterTooLong { .. },
                    attempts: 1
                }
            ),
            "the Retry-After exit keeps its typed reason and its +1 count: {err:?}"
        );
    }

    #[test]
    fn an_invalid_config_error_is_not_retried_is_mage_local_and_has_its_own_retry_class() {
        let err = ProviderError::InvalidConfig {
            message: "invalid base_url: relative URL without a base".to_owned(),
        };
        assert!(!is_retryable(&err), "{err:?}");
        assert!(is_mage_local(&err), "{err:?}");
        assert_eq!(classify(&err), RetryClass::InvalidConfig);
    }

    #[tokio::test]
    async fn listing_the_invalid_config_class_in_the_retry_lists_changes_nothing() {
        let err = ProviderError::InvalidConfig {
            message: "invalid base_url: relative URL without a base".to_owned(),
        };
        for listed in [false, true] {
            let classes = if listed {
                vec![RetryClass::InvalidConfig]
            } else {
                Vec::new()
            };
            let inner = Arc::new(FailingProvider::new(err.clone()));
            let provider = RetryProvider::with_config(
                Arc::clone(&inner) as Arc<dyn LlmProvider>,
                RetryConfig {
                    base_delay: Duration::from_millis(1),
                    operation_budget: Duration::from_secs(60),
                    max_retries: 5,
                    flat_classes: classes.clone(),
                    limited_retry_classes: classes,
                    limited_max_retries: 3,
                    ..Default::default()
                },
            );
            let got = provider
                .complete(SYS, USER, &cfg())
                .await
                .expect_err("a configuration error must surface");
            assert!(
                matches!(got, ProviderError::InvalidConfig { .. }),
                "listed={listed}: {got:?}"
            );
            assert_eq!(
                inner.calls(),
                1,
                "listed={listed}: a configuration error is never retried"
            );
        }
    }
}
