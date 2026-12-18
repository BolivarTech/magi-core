// Author: Julian Bolivar
// Version: 4.2.0
// Date: 2026-09-21

//! OpenAI Chat Completions-compatible provider.
//!
//! Implements [`OpenAiCompatibleProvider`], which speaks the OpenAI Chat
//! Completions wire format (`POST /chat/completions`). A single configurable
//! `base_url` makes the provider work with:
//!
//! - **OpenAI cloud** (`https://api.openai.com/v1`) — pass `api_key`.
//! - **Ollama** (`http://localhost:11434/v1`) — `api_key = None`.
//! - **LocalAI / vLLM / LM Studio** — any http/https base URL.
//!
//! Feature-gated behind `openai-compat`; pulls in `reqwest` as an optional
//! dependency (shared with `claude-api`).

use crate::error::{
    ProviderError, ResponseContractCause, STATUS_BAD_REQUEST, STATUS_FORBIDDEN, STATUS_UNAUTHORIZED,
};
use crate::provider::{
    Completion, CompletionConfig, CompletionTelemetry, DEFAULT_CLIENT_TIMEOUT, EndpointId,
    FinishReason, ReasoningControl, ReasoningState,
};
use crate::providers::provider_url::{HttpClient, ProviderUrl, build_client};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

/// HTTP request body for the OpenAI Chat Completions endpoint
/// (`POST /chat/completions`). Non-streaming; no `stream` field.
///
/// `pub(crate)` — internal HTTP plumbing, not part of the public contract.
///
/// Field order is load-bearing: serde emits in declaration order, and the test
/// `the_default_body_carries_max_completion_tokens_byte_for_byte` pins the default body
/// byte-for-byte, and `the_max_tokens_dialect_keeps_the_4_2_0_body_byte_for_byte` pins the
/// classic one. The cap sits after `messages`, `temperature` stays last.
#[derive(Debug, Serialize)]
pub(crate) struct OpenAiRequest {
    pub(crate) model: String,
    pub(crate) messages: Vec<OpenAiMessage>,
    /// Flattened so the variant's key appears inline, in this position, as the cap field.
    #[serde(flatten)]
    pub(crate) cap: TokenCap,
    pub(crate) temperature: f64,
    /// The reasoning key, under whatever spelling the consumer declared — or no key at all.
    ///
    /// Last, so a body built with no declared spelling stays byte-identical to the body of its
    /// dialect (equal to `4.2.0` under [`Dialect::MaxTokens`]): flattening a `None` emits nothing,
    /// and every field ahead of this one keeps its position.
    #[serde(flatten)]
    pub(crate) reasoning: Option<ReasoningField>,
}

/// The generation cap, under exactly one of the two field names a [`Dialect`] selects.
///
/// An enum rather than two `Option`s with `skip_serializing_if`: with two options, a
/// construction path that fills neither would emit a body **without any cap** — no error, no
/// warning, the consumer's budget silently ignored. The enum makes that state unrepresentable,
/// so the guarantee is the type's, not a discipline at the construction site.
///
/// Externally tagged, so `#[serde(flatten)]` on the owning field emits `{"max_tokens": n}` or
/// `{"max_completion_tokens": n}` inline. `#[serde(untagged)]` would be wrong here: an untagged
/// newtype serializes as the bare number, and a bare number cannot be flattened into a map, so
/// serialization fails outright (`can only flatten structs and maps`) and no request is sent.
///
/// `PartialEq` is consumed by the request-shape tests, which compare the field directly.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) enum TokenCap {
    #[serde(rename = "max_tokens")]
    MaxTokens(u32),
    #[serde(rename = "max_completion_tokens")]
    MaxCompletionTokens(u32),
}

/// A single message in the OpenAI Chat Completions `messages` array.
///
/// `pub(crate)` — internal HTTP plumbing, not part of the public contract.
#[derive(Debug, Serialize)]
pub(crate) struct OpenAiMessage {
    pub(crate) role: String,
    pub(crate) content: String,
}

/// Top-level response from the OpenAI Chat Completions endpoint.
///
/// Every field a backend may omit is `#[serde(default)]`: this wire format is spoken by OpenAI
/// cloud, LocalAI, vLLM, LM Studio and llama.cpp-server, and they do not agree on which optional
/// members they send. A server that omits one must still parse.
#[derive(Debug, Deserialize)]
pub(crate) struct OpenAiResponse {
    choices: Vec<OpenAiChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

/// A single completion choice returned by the endpoint.
#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiRespMessage,
    /// Why the model stopped. Until `4.0.0` this field was **not deserialized at all**, and that
    /// single omission is the head of the causal chain this release exists for: without it, "the
    /// model burned its whole budget reasoning" and "the server sent nothing" are the same opaque
    /// error, and the operator goes looking at a network that answered HTTP 200 perfectly.
    #[serde(default)]
    finish_reason: Option<FinishReason>,
}

/// The assistant message inside a completion choice.
///
/// `content` is optional so that an **absent** or **null** field deserializes instead of failing
/// the whole parse with an opaque message: those cases mean "the server sent no content", which is
/// a contract failure worth naming, not a malformed document.
#[derive(Debug, Deserialize)]
struct OpenAiRespMessage {
    #[serde(default)]
    content: Option<String>,
    /// The provider-side reasoning channel, under either spelling in the wild.
    ///
    /// `Option<String>`, not `String`: absent and empty are different claims, and collapsing them
    /// would report that the model did not reason when the backend simply did not say.
    #[serde(default, alias = "reasoning_content")]
    reasoning: Option<String>,
}

/// The token counters, when the backend keeps them.
///
/// Both `Option`: a compatible server that reports a partial `usage` object must not force a zero,
/// and a zero meaning "nobody counted" is indistinguishable from a real one.
#[derive(Debug, Deserialize, Default)]
struct OpenAiUsage {
    #[serde(default)]
    completion_tokens: Option<u32>,
    #[serde(default)]
    prompt_tokens: Option<u32>,
}

impl OpenAiResponse {
    /// Converts a parsed response into a [`Completion`], or into the contract failure it turned
    /// out to be.
    ///
    /// # Parameters
    ///
    /// - `cap` — the output budget in force, carried into the error so an empty completion names
    ///   the number that cut it instead of leaving the caller to guess.
    /// - `trace` — whether the consumer opted in to carrying the reasoning text itself. The
    ///   **length** travels either way; the flag is additive, never substitutive.
    /// - `control` — the reasoning control the consumer asked for.
    /// - `attempted` — whether [`reasoning_field`] actually put a key on the wire for `control`
    ///   under this provider's declared [`ReasoningSpelling`]. Without a declared spelling (or
    ///   under a spelling with no "on" position, such as [`ReasoningSpelling::EffortNone`] asked
    ///   for `Enabled`) the control was never attempted, and the response decides nothing.
    ///
    /// # Errors
    ///
    /// - [`ProviderError::ResponseContract`] with [`ResponseContractCause::NoMessage`] when the
    ///   body parsed but carried no choice to read.
    /// - [`ProviderError::EmptyCompletion`] when the choice carried no usable content.
    ///
    /// # Complexity
    ///
    /// O(n) in the length of the reasoning trace, which is counted once for its character length.
    pub(crate) fn into_completion(
        self,
        cap: u32,
        trace: bool,
        control: ReasoningControl,
        attempted: bool,
    ) -> Result<Completion, ProviderError> {
        let usage = self.usage.unwrap_or_default();
        let choice = self
            .choices
            .into_iter()
            .next()
            .ok_or(ProviderError::ResponseContract {
                reason: ResponseContractCause::NoMessage,
                detail: String::new(),
            })?;
        let OpenAiChoice {
            message,
            finish_reason,
        } = choice;
        let OpenAiRespMessage { content, reasoning } = message;
        let content = content.unwrap_or_default();

        // Assembled BEFORE the empty-content branch, deliberately. `resp-C.json` -- the capture
        // this milestone is named after -- is an EMPTY completion whose `reasoning` field holds
        // the whole budget the model burned. Building the telemetry after the branch dropped
        // exactly that, so the report named the cut and lost its cause.
        //
        // `Default` always resolves through the shared table, regardless of `attempted`: this
        // wire's backends differ on whether they report the channel at all, so an absent field
        // under `Default` stays ambiguous (`ChannelAbsence::MeansUnknown`) rather than a measured
        // zero, exactly as it did before this provider had a declared spelling.
        //
        // `Disabled`/`Enabled` route through the shared table ONLY when `attempted` is true --
        // when this provider's declared spelling actually put a key on the wire for this control.
        // Without that, the request never asked the backend for anything, so the response cannot
        // be read as an answer to a question that was never sent: the declaration falls back to
        // the arm this wire has always used, `Unsupported` regardless of what came back.
        let reasoning = match control {
            ReasoningControl::Default => crate::provider::resolve_reasoning(
                control,
                reasoning,
                trace,
                COMPAT_BACKEND_NAME,
                crate::provider::ChannelAbsence::MeansUnknown,
            ),
            ReasoningControl::Disabled | ReasoningControl::Enabled if attempted => {
                crate::provider::resolve_reasoning(
                    control,
                    reasoning,
                    trace,
                    COMPAT_BACKEND_NAME,
                    crate::provider::ChannelAbsence::MeansUnknown,
                )
            }
            ReasoningControl::Disabled | ReasoningControl::Enabled => ReasoningState::Unsupported {
                backend: COMPAT_BACKEND_NAME.to_string(),
                // Absent field means the body never reported the channel; only a
                // PRESENT one is a measurement, even when it is empty.
                chars: reasoning.as_ref().map(|s| s.chars().count()),
                text: trace.then_some(reasoning).flatten(),
            },
        };

        let mut telemetry = CompletionTelemetry::unmeasured().with_reasoning(reasoning);
        if let Some(f) = finish_reason.clone() {
            telemetry = telemetry.with_finish(f);
        }
        if let Some(n) = usage.completion_tokens {
            telemetry = telemetry.with_completion_tokens(n);
        }
        if let Some(n) = usage.prompt_tokens {
            telemetry = telemetry.with_prompt_tokens(n);
        }

        if content.trim().is_empty() {
            // Absent, null, empty and blank all mean the same thing: the server sent no content.
            //
            // `NoGeneration` is deliberately NOT considered here. Its discriminant is a set of
            // NATIVE wire fields that do not exist in this format, so there is no way to assert
            // the defect is ours — and this crate takes the reversible route when it cannot tell.
            // Aborting a run on a guess is the failure this release exists to stop making.
            return Err(ProviderError::EmptyCompletion { telemetry, cap });
        }
        Ok(Completion::new(content).with_telemetry(telemetry))
    }
}

/// The backend name this provider reports when it cannot honour a reasoning control.
const COMPAT_BACKEND_NAME: &str = "openai-compatible";

/// The `error.code` the OpenAI API sends with a `400` when the prompt does not fit the model's
/// context window.
pub(crate) const OPENAI_CONTEXT_LENGTH_EXCEEDED_CODE: &str = "context_length_exceeded";

/// Whether `body` is an OpenAI context-length rejection.
///
/// True only when the body parses as JSON, its root holds an `error` object, and that object's
/// `code` is the string [`OPENAI_CONTEXT_LENGTH_EXCEEDED_CODE`]. Nothing else counts: not the
/// `message` text, not a `code` at the root, not a numeric `code` such as the `400` some gateways
/// send. A body that does not parse, including one cut short by the error-body cap, is `false`,
/// so the error keeps the plain [`ProviderError::Http`] route.
///
/// # Complexity
///
/// O(n) in the length of `body`, which is parsed once.
pub(crate) fn is_context_length_exceeded(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return false;
    };
    value
        .get("error")
        .and_then(serde_json::Value::as_object)
        .and_then(|error| error.get("code"))
        .and_then(serde_json::Value::as_str)
        == Some(OPENAI_CONTEXT_LENGTH_EXCEEDED_CODE)
}

/// The name of the request field that caps generation — the one thing that varies between
/// backends speaking this same wire format.
///
/// The two spellings cannot be sent together — strict backends reject unknown fields — so the
/// caller declares which one its backend wants.
///
/// The default is [`Dialect::MaxCompletionTokens`], the field OpenAI documents for its current
/// models. It became the default once measurement showed that Ollama's `/v1`, which used to
/// discard it, honours it too:
///
/// | Backend | `max_completion_tokens` | `max_tokens` | Measured |
/// |---|---|---|---|
/// | Ollama `/v1` | discarded without an error (2026-09); honoured (2026-12-17, Ollama 0.40.22) | honoured | smoke harness, cap 16 |
/// | OpenRouter | honoured | honoured | 2026-12-17, cap 16: `finish_reason: length`, 16 completion tokens with either spelling |
/// | OpenAI | documented for its current models | not measured | OpenAI API reference |
/// | vLLM, llama.cpp-server, LM Studio, LocalAI | **not measured** | not measured | — |
///
/// The 2026-09 discard was measured against `qwen2.5vl:7b`: 692 tokens generated against 16
/// requested, `finish_reason: stop`, no error. A backend that ignores the field leaves the
/// consumer's budget unenforced with nothing to say so. If a server still does (an older Ollama,
/// or one of the unmeasured servers above that turns out to), declare the classic field with
/// [`OpenAiCompatibleProvider::with_dialect`] and [`Dialect::MaxTokens`]: it sends exactly the
/// body every release up to `4.2.0` sent by default.
///
/// `#[non_exhaustive]`: a third spelling is additive. Inside this crate the `match` over it is
/// exhaustive on purpose, so adding a variant fails to compile until its wire field is decided.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dialect {
    /// Sends `max_tokens`, the classic field. The default up to `4.2.0`; declare it for a server
    /// that ignores `max_completion_tokens`.
    MaxTokens,
    /// Sends `max_completion_tokens`, the spelling OpenAI documents for its current models. The
    /// default.
    #[default]
    MaxCompletionTokens,
}

/// Consumer-declared spelling for the reasoning control channel.
///
/// The consumer declares the spelling **its** backend was measured to honour; this crate never
/// guesses it. A spelling the model rejects returns HTTP 400, and that 400 is `Transport`: it
/// condemns the lineage for all three seats and feeds rotation — verify the spelling against the
/// pinned model before declaring it.
///
/// Measurements (2026-09-20):
///
/// | Backend | Measured honouring spelling |
/// |---|---|
/// | Ollama `/v1` | `reasoning_effort: "none"` |
/// | OpenRouter | `reasoning_effort: "none"` and `reasoning: { "enabled": bool }` |
/// | gpt-5 | `reasoning_effort: "minimal"` (rejects `"none"`) |
/// | gpt-5.4 / gpt-5.6 | `reasoning_effort: "none"` (reject `"minimal"`) |
/// | gpt-6 | neither (`"low"` is its floor) |
/// | gpt-4.x | rejects the field entirely |
///
/// `gpt-oss` is the measured exception to both entries above: on OpenRouter it **rejects**
/// `reasoning_effort: "none"` with `400 "Reasoning is mandatory for this endpoint and cannot be
/// disabled"`, and on Ollama `/v1` it **ignores** the same field — the channel keeps coming back,
/// so the resolution table reports `Unsupported` instead of a measured zero.
///
/// Example: declaring `EffortNone` against `gpt-5-nano` returns
/// `400 unsupported_value: "does not support 'none' with this model. Supported values are:
/// 'minimal', 'low', 'medium', and 'high'"`.
///
/// # Examples
///
/// ```
/// use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
/// use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider, ReasoningSpelling};
///
/// // OpenRouter honoured `reasoning_effort: "none"` in the 2026-09-20 measurement.
/// let provider = OpenAiCompatibleProvider::with_dialect(
///     "https://openrouter.ai/api/v1",
///     "z-ai/glm-5.2",
///     Some("sk-...".into()),
///     Dialect::MaxTokens,
///     DEFAULT_CLIENT_TIMEOUT,
/// )
/// .expect("valid url")
/// .with_reasoning_spelling(ReasoningSpelling::EffortNone);
/// ```
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningSpelling {
    /// `reasoning_effort: "none"` switches reasoning off. Measured on Ollama `/v1`, OpenRouter,
    /// and OpenAI gpt-5.4 / gpt-5.6. This spelling has no "on" position.
    EffortNone,
    /// `reasoning_effort: "minimal"` switches reasoning off on OpenAI gpt-5 (pre-5.1), which
    /// rejects `"none"` with HTTP 400. This spelling has no "on" position.
    EffortMinimal,
    /// `reasoning: { "enabled": bool }` — OpenRouter's object form; the only measured spelling
    /// with both positions (`false` off, `true` on).
    ReasoningEnabledObject,
}

const EFFORT_NONE: &str = "none";
const EFFORT_MINIMAL: &str = "minimal";

/// Inner object for the `reasoning` key, emitted by `#[serde(flatten)]`.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct ReasoningObject {
    pub(crate) enabled: bool,
}

/// Serialized form of exactly one reasoning key on the wire.
///
/// An enum is used because a state with no key is represented by `None` of the outer
/// `Option<ReasoningField>`, never by an empty struct. With `#[serde(flatten)]`, the variant
/// key (`reasoning_effort` or `reasoning`) is emitted inline into the surrounding request body.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) enum ReasoningField {
    #[serde(rename = "reasoning_effort")]
    Effort(&'static str),
    #[serde(rename = "reasoning")]
    Reasoning(ReasoningObject),
}

/// Decide what reasoning field, if any, goes on the wire.
///
/// `spelling` is the consumer's declared backend spelling, and `control` is the desired
/// reasoning behaviour. Returns `Some(ReasoningField)` when a key must be emitted, or `None`
/// when the request body should remain unchanged.
///
/// | spelling declared | `Default` | `Disabled` | `Enabled` |
/// |---|---|---|---|
/// | `None` | `None` | `None` | `None` |
/// | `EffortNone` | `None` | `Effort("none")` | `None` — this spelling has no "on" |
/// | `EffortMinimal` | `None` | `Effort("minimal")` | `None` — this spelling has no "on" |
/// | `ReasoningEnabledObject` | `None` | `Reasoning({enabled:false})` | `Reasoning({enabled:true})` |
///
/// Without a declared spelling nothing goes on the wire for any control, so the 4.0.0 body
/// stays byte-identical.
pub(crate) fn reasoning_field(
    spelling: Option<ReasoningSpelling>,
    control: ReasoningControl,
) -> Option<ReasoningField> {
    match (spelling, control) {
        (None, ReasoningControl::Default) => None,
        (None, ReasoningControl::Disabled) => None,
        (None, ReasoningControl::Enabled) => None,
        (Some(ReasoningSpelling::EffortNone), ReasoningControl::Default) => None,
        (Some(ReasoningSpelling::EffortNone), ReasoningControl::Disabled) => {
            Some(ReasoningField::Effort(EFFORT_NONE))
        }
        (Some(ReasoningSpelling::EffortNone), ReasoningControl::Enabled) => None,
        (Some(ReasoningSpelling::EffortMinimal), ReasoningControl::Default) => None,
        (Some(ReasoningSpelling::EffortMinimal), ReasoningControl::Disabled) => {
            Some(ReasoningField::Effort(EFFORT_MINIMAL))
        }
        (Some(ReasoningSpelling::EffortMinimal), ReasoningControl::Enabled) => None,
        (Some(ReasoningSpelling::ReasoningEnabledObject), ReasoningControl::Default) => None,
        (Some(ReasoningSpelling::ReasoningEnabledObject), ReasoningControl::Disabled) => {
            Some(ReasoningField::Reasoning(ReasoningObject {
                enabled: false,
            }))
        }
        (Some(ReasoningSpelling::ReasoningEnabledObject), ReasoningControl::Enabled) => {
            Some(ReasoningField::Reasoning(ReasoningObject { enabled: true }))
        }
    }
}

/// LLM provider for any endpoint that speaks the OpenAI Chat Completions wire
/// format.
///
/// Holds one pooled HTTP client (the crate's `HttpClient`), created at
/// construction time and reused across all requests.
///
/// Feature-gated behind `openai-compat`.
///
/// # Examples
///
/// ```no_run
/// use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
/// use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};
///
/// // A server measured to ignore `max_completion_tokens`: declare the classic field.
/// let local = OpenAiCompatibleProvider::with_dialect(
///     "http://localhost:8000/v1",
///     "phi4-mini",
///     None,
///     Dialect::MaxTokens,
///     DEFAULT_CLIENT_TIMEOUT,
/// )
/// .expect("valid url");
///
/// // OpenAI cloud: its API documents `max_completion_tokens` for its current models.
/// let cloud = OpenAiCompatibleProvider::with_dialect(
///     "https://api.openai.com/v1",
///     "gpt-4o",
///     Some("sk-...".into()),
///     Dialect::MaxCompletionTokens,
///     DEFAULT_CLIENT_TIMEOUT,
/// )
/// .expect("valid url");
/// ```
///
/// The endpoint identity is the origin, never the path, the query or the key:
///
/// ```
/// use magi_core::provider::{DEFAULT_CLIENT_TIMEOUT, LlmProvider};
/// use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};
///
/// let provider = OpenAiCompatibleProvider::with_dialect(
///     "https://API.Example.com/v1?tenant=a",
///     "gpt-5",
///     Some("sk-...".into()),
///     Dialect::MaxCompletionTokens,
///     DEFAULT_CLIENT_TIMEOUT,
/// )
/// .expect("valid url");
/// let endpoint = provider.endpoint().expect("an HTTP provider knows its endpoint");
/// assert_eq!(endpoint.to_string(), "https://api.example.com:443");
/// ```
pub struct OpenAiCompatibleProvider {
    client: HttpClient,
    /// The URL authority. **Never a `String`**: a secret must not be storable as plain text, so
    /// that no future `derive(Debug)`, `format!` or log statement can print it.
    base_url: ProviderUrl,
    /// The identity `endpoint()` reports, computed once from `base_url` and the bearer.
    endpoint_id: EndpointId,
    model: String,
    api_key: Option<String>,
    /// Which field name carries the generation cap on the wire. The one place that puts it on
    /// the wire is [`Self::build_request_body`]; `fmt::Debug` also reads it, but only to print
    /// it back — the rest of the provider does not know a dialect exists.
    dialect: Dialect,
    /// The reasoning spelling this backend was measured to honour, if the consumer declared one.
    /// `None` — the default — puts nothing on the wire for any [`ReasoningControl`], byte-
    /// identical to `4.0.0`. Set with [`Self::with_reasoning_spelling`].
    reasoning_spelling: Option<ReasoningSpelling>,
    /// The output ceiling declared with `with_output_ceiling`, if any.
    output_ceiling: Option<NonZeroU32>,
}

impl fmt::Debug for OpenAiCompatibleProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAiCompatibleProvider")
            // `ProviderUrl`'s own Debug is redacted, so this field cannot leak.
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"[REDACTED]")
            .field("dialect", &self.dialect)
            .field("reasoning_spelling", &self.reasoning_spelling)
            .finish()
    }
}

impl OpenAiCompatibleProvider {
    /// Creates a provider for any OpenAI-compatible endpoint. `base_url` is
    /// validated eagerly (`reqwest::Url`, scheme restricted to http/https) and
    /// normalized (trailing `/` stripped); an invalid URL or scheme returns
    /// `ProviderError::Network`. `api_key = None` omits the `Authorization`
    /// header (e.g., Ollama).
    ///
    /// Speaks [`Dialect::MaxTokens`], the default up to `4.2.0`. Deprecated in favour of
    /// [`Self::with_dialect`], which states the dialect and the timeout explicitly;
    /// it keeps working until the next major release removes it.
    //
    // `new` keeps delegating to `with_timeout` once both are deprecated, and the `allow` is
    // a declaration rather than a silence: the two constructors are removed TOGETHER in the
    // next major, so this deprecated call is not debt that outlives anything -- it is the
    // shared lifetime of a pair already scheduled to go. Without it the crate would warn at
    // itself, and the gate's `-D warnings` makes that an error.
    #[allow(deprecated)]
    #[deprecated(
        since = "4.1.0",
        note = "still works and speaks the `max_tokens` dialect, but is removed in the next \
                major release; use `with_dialect(base_url, model, api_key, \
                Dialect::MaxTokens, DEFAULT_CLIENT_TIMEOUT)` instead"
    )]
    pub fn new(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Result<Self, ProviderError> {
        Self::with_timeout(base_url, model, api_key, DEFAULT_CLIENT_TIMEOUT)
    }

    /// Same as [`Self::new`] with an explicit **total** request timeout.
    ///
    /// The timeout covers the entire request, from send to the last body byte
    /// ([`reqwest::ClientBuilder::timeout`]) — this is what makes
    /// `ProviderError::Timeout` reachable against a model that hangs while
    /// generating. Pass `Duration::MAX` for "no timeout" (dangerous: a hung
    /// model would hang forever).
    ///
    /// Speaks [`Dialect::MaxTokens`], like [`Self::new`]. Deprecated in
    /// favour of [`Self::with_dialect`], which takes the same timeout plus the dialect; it
    /// keeps working until the next major release removes it.
    #[deprecated(
        since = "4.1.0",
        note = "still works and speaks the `max_tokens` dialect, but is removed in the next \
                major release; use `with_dialect(base_url, model, api_key, \
                Dialect::MaxTokens, timeout)` instead"
    )]
    pub fn with_timeout(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        Self::with_dialect(base_url, model, api_key, Dialect::MaxTokens, timeout)
    }

    /// Creates a provider that speaks the given request [`Dialect`], with an explicit
    /// **total** request timeout.
    ///
    /// This is the one constructor that states every choice: which field carries the
    /// generation cap and how long a request may take. The deprecated [`Self::new`] and
    /// [`Self::with_timeout`] are the same call with `Dialect::MaxTokens` passed explicitly —
    /// not `Dialect::default()` — so their promise to keep speaking that dialect held by
    /// construction when the type's default moved to `max_completion_tokens`; `new` also fills in
    /// [`DEFAULT_CLIENT_TIMEOUT`].
    ///
    /// # Parameters
    /// - `base_url`: validated eagerly (scheme restricted to http/https) and normalized
    ///   (trailing `/` stripped).
    /// - `model`: passed through verbatim; no alias resolution.
    /// - `api_key`: `None` omits the `Authorization` header (e.g., Ollama).
    /// - `dialect`: the name of the field that caps generation. Choose it for the backend,
    ///   never from the model name. A backend that ignores the field it receives answers
    ///   without an error and leaves the cap unenforced in silence; see [`Dialect`] for the
    ///   dated measurements and the servers that are not measured.
    /// - `timeout`: the **total** request timeout, covering the whole exchange from send
    ///   to the last body byte ([`reqwest::ClientBuilder::timeout`]); pass
    ///   [`DEFAULT_CLIENT_TIMEOUT`] to keep the default.
    ///
    /// # Errors
    /// [`ProviderError::Network`] on an invalid URL or scheme, or if the HTTP client cannot
    /// be built.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
    /// use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};
    ///
    /// // OpenAI cloud: its API documents `max_completion_tokens` for its current models.
    /// let cloud = OpenAiCompatibleProvider::with_dialect(
    ///     "https://api.openai.com/v1",
    ///     "gpt-5",
    ///     Some("sk-...".into()),
    ///     Dialect::MaxCompletionTokens,
    ///     DEFAULT_CLIENT_TIMEOUT,
    /// )
    /// .expect("valid url");
    ///
    /// // A server measured to ignore `max_completion_tokens`: declare the classic field.
    /// let local = OpenAiCompatibleProvider::with_dialect(
    ///     "http://localhost:8000/v1",
    ///     "phi4-mini",
    ///     None,
    ///     Dialect::MaxTokens,
    ///     DEFAULT_CLIENT_TIMEOUT,
    /// )
    /// .expect("valid url");
    /// ```
    pub fn with_dialect(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
        dialect: Dialect,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        // Parsing, scheme validation and normalisation all live in the URL authority.
        let base_url = ProviderUrl::parse(&base_url.into())?;
        Self::from_authority(base_url, model, api_key, dialect, timeout)
    }

    /// Builds a provider from an already-parsed URL authority.
    ///
    /// # Parameters
    /// - `base_url`: the authority, derived rather than re-parsed.
    /// - `model`, `api_key`, `dialect`, `timeout`: as in [`with_dialect`](Self::with_dialect).
    ///
    /// # Errors
    /// [`ProviderError::Network`] if the HTTP client cannot be built.
    ///
    /// # Why an in-crate provider must use this and not the string constructors
    ///
    /// Rendering an existing authority back to a string goes through `Display`, which is the
    /// **redacted** form: real credentials come back as the placeholder, and the normalising
    /// trailing slash doubles the separator. Passing the authority itself has neither failure mode
    /// available to it.
    pub(crate) fn from_authority(
        base_url: ProviderUrl,
        model: impl Into<String>,
        api_key: Option<String>,
        dialect: Dialect,
        timeout: Duration,
    ) -> Result<Self, ProviderError> {
        let client = build_client(timeout)?;
        let endpoint_id = base_url.endpoint_id(api_key.as_deref());
        Ok(Self {
            client,
            base_url,
            endpoint_id,
            model: model.into(),
            api_key,
            dialect,
            reasoning_spelling: None,
            output_ceiling: None,
        })
    }

    /// Declares the [`ReasoningSpelling`] this backend was measured to honour.
    ///
    /// Without a call to this method, [`ReasoningControl::Disabled`] and
    /// [`ReasoningControl::Enabled`] put nothing on the wire and the telemetry declares
    /// [`ReasoningState::Unsupported`] — this crate never guesses a backend's vocabulary.
    ///
    /// # Parameters
    /// - `spelling`: the grammar this provider's pinned model was measured to accept.
    ///
    /// # Returns
    /// `self`, so calls chain.
    ///
    /// # A wrong declaration condemns the lineage for all three seats
    ///
    /// A spelling the pinned model rejects returns HTTP 400, which this crate reads as `Http` —
    /// `Transport`, run-wide — the same class of failure as a network outage. It is not
    /// negotiated or retried under another spelling: verify the declaration against the model
    /// before making it. See [`ReasoningSpelling`] for the measured table and a worked 400.
    ///
    /// # Examples
    ///
    /// ```
    /// use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
    /// use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider, ReasoningSpelling};
    ///
    /// let provider = OpenAiCompatibleProvider::with_dialect(
    ///     "http://localhost:11434/v1",
    ///     "glm-5.2:cloud",
    ///     None,
    ///     Dialect::MaxTokens,
    ///     DEFAULT_CLIENT_TIMEOUT,
    /// )
    /// .expect("valid url")
    /// .with_reasoning_spelling(ReasoningSpelling::EffortNone);
    /// ```
    pub fn with_reasoning_spelling(mut self, spelling: ReasoningSpelling) -> Self {
        self.reasoning_spelling = Some(spelling);
        self
    }

    /// Declares the output ceiling of the model this provider serves, in tokens.
    ///
    /// Inside a run, every attempt against this provider asks for `min(max_tokens, ceiling)`,
    /// and the report records that value; see [`LlmProvider::output_ceiling`] for the contract.
    /// The ceiling only lowers the cap. The provider itself does not trim: a direct call to
    /// `complete` sends the `max_tokens` it is given.
    ///
    /// # Parameters
    /// - `ceiling`: the model's output ceiling. A `NonZeroU32`, so a zero ceiling cannot be
    ///   declared.
    ///
    /// # Returns
    /// `self`, so calls chain.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::num::NonZeroU32;
    ///
    /// use magi_core::provider::{DEFAULT_CLIENT_TIMEOUT, LlmProvider};
    /// use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};
    ///
    /// let ceiling = NonZeroU32::new(16_384).expect("non-zero");
    /// let provider = OpenAiCompatibleProvider::with_dialect(
    ///     "https://openrouter.ai/api/v1",
    ///     "vendor/model",
    ///     Some("sk-...".into()),
    ///     Dialect::MaxCompletionTokens,
    ///     DEFAULT_CLIENT_TIMEOUT,
    /// )
    /// .expect("valid url")
    /// .with_output_ceiling(ceiling);
    /// assert_eq!(provider.output_ceiling(), Some(16_384));
    /// ```
    pub fn with_output_ceiling(mut self, ceiling: NonZeroU32) -> Self {
        self.output_ceiling = Some(ceiling);
        self
    }

    /// Provider name for diagnostics/telemetry.
    pub fn name(&self) -> &str {
        "openai-compat"
    }

    /// Configured model identifier (pass-through; no alias resolution).
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Returns the `Authorization` header tuple when an API key is configured,
    /// or `None` for keyless endpoints (e.g., local Ollama).
    ///
    /// The first element is the static header name `"Authorization"`; the second
    /// is `"Bearer <key>"`.
    pub(crate) fn auth_header(&self) -> Option<(&'static str, String)> {
        self.api_key
            .as_ref()
            .map(|k| ("Authorization", format!("Bearer {k}")))
    }

    /// Maps an HTTP status code to a [`ProviderError`].
    ///
    /// 401 / 403 → [`ProviderError::Auth`]; a 400 whose body
    /// [`is_context_length_exceeded`] → [`ProviderError::ContextLengthExceeded`]; all other codes
    /// → [`ProviderError::Http`] (preserving `status`, `body`, and the raw `Retry-After` header
    /// for the retry policy to interpret). The context code under any status other than 400
    /// stays `Http`.
    pub(crate) fn map_status_to_error(
        status: u16,
        body: &str,
        retry_after_raw: Vec<String>,
        received_at: Option<Instant>,
    ) -> ProviderError {
        match status {
            // 401/403 -> Auth: no header carried (not a rate-limit path).
            STATUS_UNAUTHORIZED | STATUS_FORBIDDEN => ProviderError::Auth {
                message: body.to_string(),
                status: Some(status),
            },
            STATUS_BAD_REQUEST if is_context_length_exceeded(body) => {
                ProviderError::ContextLengthExceeded {
                    status,
                    body: body.to_string(),
                }
            }
            _ => ProviderError::Http {
                status,
                body: body.to_string(),
                retry_after_raw,
                received_at,
            },
        }
    }

    /// Builds the JSON request body for the Chat Completions endpoint.
    ///
    /// Constructs a non-streaming [`OpenAiRequest`] with a two-message
    /// conversation: a `system` message followed by a `user` message.
    /// Token limit and temperature are taken from `config`; the field name
    /// that carries the token limit is the provider's [`Dialect`].
    ///
    /// `pub(crate)` — consumed by `complete()`.
    pub(crate) fn build_request_body(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> OpenAiRequest {
        // The ONE place the dialect is read. Exhaustive on purpose: a new variant must fail
        // to compile until its wire field is decided, never fall through to a default.
        let cap = match self.dialect {
            Dialect::MaxTokens => TokenCap::MaxTokens(config.max_tokens),
            Dialect::MaxCompletionTokens => TokenCap::MaxCompletionTokens(config.max_tokens),
        };
        OpenAiRequest {
            model: self.model.clone(),
            messages: vec![
                OpenAiMessage {
                    role: "system".to_string(),
                    content: system_prompt.to_string(),
                },
                OpenAiMessage {
                    role: "user".to_string(),
                    content: user_prompt.to_string(),
                },
            ],
            cap,
            temperature: config.temperature,
            reasoning: reasoning_field(self.reasoning_spelling, config.reasoning),
        }
    }
}

use crate::provider::LlmProvider;

#[async_trait::async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    /// Sends a chat completion request to the configured endpoint and returns
    /// the assistant's reply.
    ///
    /// # Errors
    /// - `Timeout` if the request exceeds the **total** client timeout (600 s by
    ///   default, or the value passed to [`Self::with_dialect`]) — it fires even
    ///   when the server returns headers and then hangs on the body.
    /// - `Network` on connection failures (and on a malformed `base_url`/client).
    /// - [`ProviderError::ContextLengthExceeded`] on a 400 whose body carries the OpenAI
    ///   `error.code` `"context_length_exceeded"`: the prompt does not fit the model's window.
    /// - `Auth` on 401/403; `Http` on any other non-2xx — and `Http` now carries
    ///   **only real HTTP statuses**. The synthetic `Http { status: 0 }` this method
    ///   used to return for a malformed body is gone: a contract failure wearing an
    ///   HTTP error's clothes inherited run-wide lineage condemnation, which is the
    ///   defect `4.0.0` is named for.
    /// - [`ProviderError::ResponseTooLarge`] when the body exceeds the cap derived from
    ///   `max_tokens`. It fails rather than truncating: a cut body loses its closing marker.
    /// - [`ProviderError::ResponseContract`] when the response did not meet the contract —
    ///   `Unreadable` for a body serde cannot parse, `NoMessage` when no choice carries a
    ///   message, `RedirectRefused` when the transport gave up following redirects, in which
    ///   case no body was received at all.
    /// - [`ProviderError::EmptyCompletion`] when the model produced no usable content,
    ///   carrying the termination reason and the budget that was in force. Both are
    ///   **mage-local**: the endpoint answered, so no lineage is condemned run-wide.
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        let body = self.build_request_body(system_prompt, user_prompt, config);
        // Read off the body that is actually going on the wire, rather than recomputing
        // `reasoning_field` a second time: the two must never be able to drift apart, and a
        // single source of truth makes that structural rather than a discipline at two call
        // sites.
        let attempted = body.reasoning.is_some();
        let mut req = self
            .base_url
            .request(
                &self.client,
                reqwest::Method::POST,
                &["chat", "completions"],
            )
            .json(&body);
        if let Some((name, value)) = self.auth_header() {
            req = req.header(name, value);
        }
        // `send` returns an already-composed, redacted error: this file never builds one.
        let response = req.send().await?;
        // C3.1 epoch: capture the receipt instant when the HEADERS arrive (the
        // `send` future resolves on headers; the body is read below), and the raw
        // `Retry-After`, in the same place the status is read.
        let received_at = Instant::now();
        let status = response.status();
        let retry_after_raw = response.retry_after_raw();
        if !(200..300).contains(&status) {
            // Error branch: the body is DIAGNOSTIC text, so it truncates and says so. Dropping a
            // 500's body whole would discard the only reason that error gets read.
            let response_body = response.read_diagnostic_body().await;
            return Err(Self::map_status_to_error(
                status,
                &response_body,
                retry_after_raw,
                Some(received_at),
            ));
        }
        // Success branch: the body carries the VERDICT, so over the cap it fails rather than
        // truncating — a cut body loses its closing marker and the parser would blame the model
        // for a cut this reader made, with a retry that could never fix it.
        //
        // The total timeout can also fire while reading (headers arrive, then the server hangs);
        // the shared mapper classifies that as `Timeout`, not `Network`.
        let response_body = response.read_verdict_body(config.max_tokens).await?;
        // One parse, one place that decides. The conversion owns the whole reading of this wire —
        // the termination reason, the counters and the reasoning channel — so that nothing is
        // decided twice in two spots that can drift apart.
        let parsed: OpenAiResponse =
            serde_json::from_str(&response_body).map_err(|_| ProviderError::ResponseContract {
                reason: ResponseContractCause::Unreadable,
                detail: String::new(),
            })?;
        parsed.into_completion(
            config.max_tokens,
            config.reasoning_trace,
            config.reasoning,
            attempted,
        )
    }

    fn name(&self) -> &str {
        "openai-compat"
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn endpoint(&self) -> Option<EndpointId> {
        Some(self.endpoint_id.clone())
    }

    fn output_ceiling(&self) -> Option<u32> {
        self.output_ceiling.map(NonZeroU32::get)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENAI_CONTEXT_BODY: &str = r#"{"error":{"message":"This model's maximum context length is 128000 tokens.","type":"invalid_request_error","param":"messages","code":"context_length_exceeded"}}"#;

    #[test]
    fn only_the_openai_context_code_is_recognised() {
        let cases: &[(&str, bool)] = &[
            (OPENAI_CONTEXT_BODY, true),
            // OpenAI max_tokens over the ceiling: generic code, NOT classified (the declared output ceiling covers it).
            (
                r#"{"error":{"message":"max_tokens is too large","type":"invalid_request_error","param":"max_tokens","code":"invalid_value"}}"#,
                false,
            ),
            // OpenRouter: numeric code that repeats the status.
            (
                r#"{"error":{"message":"This endpoint's maximum context length is 128000 tokens.","code":400,"metadata":{"provider_name":null}}}"#,
                false,
            ),
            // Ollama /v1: code null.
            (
                r#"{"error":{"message":"The prompt is too long","type":"invalid_request_error","param":null,"code":null}}"#,
                false,
            ),
            // Anthropic: prose only.
            (
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long: 472527 tokens > 200000 maximum"}}"#,
                false,
            ),
            // Ollama native: a bare string.
            (
                r#"{"error":"The prompt is too long: 213832, model maximum context length: 131072"}"#,
                false,
            ),
            // The code at the root, or nested, or in another case, is not the OpenAI shape.
            (r#"{"code":"context_length_exceeded"}"#, false),
            (
                r#"{"error":{"metadata":{"code":"context_length_exceeded"}}}"#,
                false,
            ),
            (r#"{"error":{"code":"Context_Length_Exceeded"}}"#, false),
            // `type` and `param` are not part of the contract: the code alone
            // decides, with the type absent or different.
            (r#"{"error":{"code":"context_length_exceeded"}}"#, true),
            (
                r#"{"error":{"message":"m","type":"server_error","param":null,"code":"context_length_exceeded"}}"#,
                true,
            ),
            // Not JSON, empty, truncated by the diagnostic reader.
            ("context_length_exceeded", false),
            ("", false),
            (r#"{"error":{"code":"context_length_exceeded""#, false),
        ];
        for (body, expected) in cases {
            assert_eq!(is_context_length_exceeded(body), *expected, "{body}");
        }
    }

    #[test]
    fn a_400_with_the_context_code_maps_to_its_own_variant() {
        let err =
            OpenAiCompatibleProvider::map_status_to_error(400, OPENAI_CONTEXT_BODY, vec![], None);
        assert!(
            matches!(err, ProviderError::ContextLengthExceeded { status: 400, ref body } if body == OPENAI_CONTEXT_BODY),
            "{err:?}"
        );
    }

    #[test]
    fn the_context_code_under_any_other_status_keeps_the_http_route() {
        for status in [413u16, 422, 500] {
            let err = OpenAiCompatibleProvider::map_status_to_error(
                status,
                OPENAI_CONTEXT_BODY,
                vec![],
                None,
            );
            assert!(
                matches!(err, ProviderError::Http { status: s, .. } if s == status),
                "{err:?}"
            );
        }
    }

    #[test]
    fn a_400_without_the_code_stays_http() {
        let err = OpenAiCompatibleProvider::map_status_to_error(
            400,
            r#"{"error":{"code":"invalid_value"}}"#,
            vec![],
            None,
        );
        assert!(
            matches!(err, ProviderError::Http { status: 400, .. }),
            "{err:?}"
        );
    }

    #[test]
    fn openai_compat_provider_reports_its_declared_output_ceiling() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "https://api.example.com/v1",
            "m",
            None,
            Dialect::MaxTokens,
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(p.output_ceiling(), None);
        assert_eq!(
            p.with_output_ceiling(NonZeroU32::new(16_384).unwrap())
                .output_ceiling(),
            Some(16_384)
        );
    }

    /// The provider never trims on its own: the orchestrator is the one place that applies the ceiling, so
    /// a consumer calling `complete` directly gets exactly what it asked for, as in 4.2.0.
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn a_declared_ceiling_never_rewrites_the_body_inside_the_provider() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "https://api.example.com/v1",
            "m",
            None,
            Dialect::MaxTokens,
            Duration::from_secs(30),
        )
        .unwrap()
        .with_output_ceiling(NonZeroU32::new(16_384).unwrap());
        let mut config = CompletionConfig::default();
        config.max_tokens = 65_536;
        let body = serde_json::to_value(p.build_request_body("s", "u", &config)).unwrap();
        assert_eq!(body["max_tokens"], 65_536);
    }

    #[test]
    fn openai_compat_reports_its_base_url_as_endpoint() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://LOCALHOST:11434/v1",
            "m",
            None,
            Dialect::MaxTokens,
            DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        assert_eq!(p.endpoint().unwrap().to_string(), "http://localhost:11434");
    }

    #[test]
    fn openai_compat_endpoint_depends_on_its_bearer() {
        let mk = |k: Option<&str>| {
            OpenAiCompatibleProvider::with_dialect(
                "https://h/v1",
                "m",
                k.map(str::to_string),
                Dialect::MaxTokens,
                DEFAULT_CLIENT_TIMEOUT,
            )
            .unwrap()
            .endpoint()
            .unwrap()
        };
        assert_ne!(mk(Some("sk-a")), mk(Some("sk-b")));
        assert_ne!(mk(Some("sk-a")), mk(None));
        assert_eq!(mk(Some("sk-a")), mk(Some("sk-a")));
    }

    /// `chars` and `text` cannot disagree on this wire either.
    ///
    /// The Anthropic provider let them diverge because a boolean decided one and a string the
    /// other; the fix made both come from a single value. This wire already had that shape —
    /// both derive from `seen` — but "already correct" and "verified" are different claims, and
    /// a reviewer asking which one this was is asking the right question.
    #[test]
    fn the_two_reasoning_fields_cannot_disagree_on_the_compat_wire() {
        // `seen` present-and-empty: BOTH say present-and-empty.
        let body = r#"{"choices":[{"message":{"content":"x","reasoning":""},
                                   "finish_reason":"stop"}]}"#;
        let r: OpenAiResponse = serde_json::from_str(body).expect("parses");
        let out = r
            .into_completion(4096, true, ReasoningControl::Disabled, false)
            .expect("content makes this a success");
        match out.telemetry.reasoning {
            ReasoningState::Unsupported { chars, text, .. } => {
                assert_eq!(chars, Some(0), "an empty-but-present channel WAS measured");
                assert_eq!(
                    text.as_deref(),
                    Some(""),
                    "and its text agrees with its count"
                );
            }
            other => panic!("expected Unsupported, got {other:?}"),
        }

        // `seen` ABSENT: both say nothing was measured.
        let bare = r#"{"choices":[{"message":{"content":"x"},"finish_reason":"stop"}]}"#;
        let r: OpenAiResponse = serde_json::from_str(bare).expect("parses");
        let out = r
            .into_completion(4096, true, ReasoningControl::Disabled, false)
            .expect("content makes this a success");
        match out.telemetry.reasoning {
            ReasoningState::Unsupported { chars, text, .. } => {
                assert_eq!(chars, None, "an absent field is not a measurement");
                assert_eq!(text, None, "and there is no text to offer for it");
            }
            other => panic!("expected Unsupported, got {other:?}"),
        }
    }

    /// C-9. This provider must never acquire the native routing that
    /// `OllamaProvider` uses — it stays the documented path for OpenAI cloud,
    /// LocalAI, vLLM, LM Studio and llama.cpp-server (ADR 006). The only thing
    /// Task 11 adds here is C-8's declaration.
    ///
    /// Scans only the PRODUCTION half of this file, split at the `#[cfg(test)]`
    /// marker that opens this very module: `include_str!` embeds the whole
    /// file, test source included, and this assertion's own literal would
    /// otherwise make the file "contain" the needle it is checking for.
    #[test]
    fn the_openai_compatible_provider_never_acquires_native_routing() {
        let production =
            crate::provider::source_scan::production_half(include_str!("openai_compat.rs"));
        // BOTH spellings, because the crate does not use the one this guard used to check.
        // `OllamaProvider` addresses the native endpoint as a SEGMENT LIST -- `&["api",
        // "chat"]` (ollama.rs) -- so the literal `/api/chat` never appears in routing code and
        // a copy of that idiom into this file would have walked straight past the assertion.
        // A guard that reports success while guarding nothing is the defect class this
        // milestone has already paid for nine times.
        assert!(
            !production.contains("/api/chat"),
            "the compat provider must keep speaking the OpenAI wire format only"
        );
        assert!(
            !production.contains("\"api\""),
            "no native path segment may appear here: the crate routes with segment lists, so this is the spelling a real regression would wear"
        );
    }

    #[test]
    fn test_valid_url_ok_and_model_passthrough() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://127.0.0.1:11434/v1",
            "phi4-mini",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .expect("valid url constructs");
        assert_eq!(p.model(), "phi4-mini");
        assert_eq!(p.name(), "openai-compat");
    }

    #[test]
    fn test_invalid_url_returns_network_error() {
        let result = OpenAiCompatibleProvider::with_dialect(
            "notaurl",
            "m",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        );
        assert!(matches!(result, Err(ProviderError::Network { .. })));
    }

    #[test]
    fn test_non_http_scheme_returns_network_error() {
        let result = OpenAiCompatibleProvider::with_dialect(
            "file:///etc/passwd",
            "m",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        );
        assert!(matches!(result, Err(ProviderError::Network { .. })));
    }

    #[test]
    fn test_cloud_with_key_passthrough() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "https://api.openai.com/v1",
            "gpt-4o",
            Some("sk-x".into()),
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .expect("valid url constructs");
        assert_eq!(p.model(), "gpt-4o");
    }

    #[test]
    fn test_debug_redacts_api_key() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://h/v1",
            "m",
            Some("sk-super-secret".into()),
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .expect("constructs");
        let dbg = format!("{p:?}");
        assert!(
            !dbg.contains("sk-super-secret"),
            "Debug must not leak key, got: {dbg}"
        );
    }

    #[test]
    fn test_build_request_body_shape() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://h/v1",
            "phi4-mini",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        let cfg = CompletionConfig::default();
        let body = p.build_request_body("S", "U", &cfg);
        assert_eq!(body.model, "phi4-mini");
        assert_eq!(body.cap, TokenCap::MaxTokens(32_768));
        assert!((body.temperature - 0.0).abs() < f64::EPSILON);
        assert_eq!(body.messages.len(), 2);
        assert_eq!(body.messages[0].role, "system");
        assert_eq!(body.messages[0].content, "S");
        assert_eq!(body.messages[1].role, "user");
        assert_eq!(body.messages[1].content, "U");
    }

    #[test]
    fn test_build_request_body_has_no_stream_field() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://h/v1",
            "m",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        let body = p.build_request_body("S", "U", &CompletionConfig::default());
        let json = serde_json::to_string(&body).unwrap();
        assert!(
            !json.contains("stream"),
            "request must not carry a stream field"
        );
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)] // CompletionConfig is #[non_exhaustive]; struct literal unavailable
    fn test_build_request_body_carries_config_values() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://h/v1",
            "m",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        let mut cfg = CompletionConfig::default();
        cfg.max_tokens = 256;
        cfg.temperature = 0.7;
        let body = p.build_request_body("S", "U", &cfg);
        assert_eq!(body.cap, TokenCap::MaxTokens(256));
        assert!((body.temperature - 0.7).abs() < f64::EPSILON);
    }

    #[test]
    fn test_auth_header_some_when_key_present() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://h/v1",
            "m",
            Some("sk-x".into()),
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        assert_eq!(
            p.auth_header(),
            Some(("Authorization", "Bearer sk-x".to_string()))
        );
    }

    #[test]
    fn test_auth_header_none_when_key_absent() {
        let p = OpenAiCompatibleProvider::with_dialect(
            "http://h/v1",
            "m",
            None,
            Dialect::MaxTokens,
            crate::provider::DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        assert_eq!(p.auth_header(), None);
    }

    // The reading of this wire moved out of a `parse_response` that returned a bare `String` and
    // into `OpenAiResponse::into_completion`, which returns the telemetry with it. The tests below
    // moved with it rather than being dropped: what they pin — first choice wins, text comes back
    // whole, an unusable body names its own cause — is unchanged, only the door is.

    #[test]
    fn the_named_cause_travels_with_an_unusable_body() {
        for body in [
            r#"{"choices":[{"message":{}}]}"#,
            r#"{"choices":[{"message":{"content":null}}]}"#,
            r#"{"choices":[{"message":{"content":""}}]}"#,
        ] {
            let r: OpenAiResponse = serde_json::from_str(body).expect("valid JSON");
            let err = r
                .into_completion(4096, false, ReasoningControl::Default, false)
                .expect_err("no content is a failure");
            assert!(
                err.to_string().contains("no content"),
                "it says WHAT was wrong, not 'failed to parse': {err}"
            );
            assert!(
                err.to_string().contains("4096"),
                "and it names the budget in force, which is the actionable half: {err}"
            );
        }
    }

    #[test]
    fn content_with_text_is_returned() {
        let body = r#"{"choices":[{"message":{"role":"assistant","content":"hello"}}]}"#;
        let r: OpenAiResponse = serde_json::from_str(body).expect("valid JSON");
        let c = r
            .into_completion(4096, false, ReasoningControl::Default, false)
            .expect("parses");
        assert_eq!(c.text, "hello");
    }

    // Endpoint construction moved to the URL authority, and its coverage GREW rather than
    // shrank: the two tests that lived here (append, trailing slash) are now three, adding
    // query and fragment preservation — cases the old string-concatenation implementation
    // could not even express, since it produced `…/v1?key=X/chat/completions`.
    // See `provider_url::tests::join_path_*`.

    #[test]
    fn the_first_choice_is_the_one_that_is_read() {
        let json = r#"{"choices":[{"message":{"content":"a"}},{"message":{"content":"b"}}]}"#;
        let r: OpenAiResponse = serde_json::from_str(json).expect("valid JSON");
        let c = r
            .into_completion(4096, false, ReasoningControl::Default, false)
            .expect("parses");
        assert_eq!(c.text, "a");
    }

    #[test]
    fn test_map_status_401_403_to_auth() {
        assert!(matches!(
            OpenAiCompatibleProvider::map_status_to_error(401, "x", vec![], None),
            ProviderError::Auth { .. }
        ));
        assert!(matches!(
            OpenAiCompatibleProvider::map_status_to_error(403, "x", vec![], None),
            ProviderError::Auth { .. }
        ));
    }

    #[test]
    fn test_map_status_429_500_404_to_http() {
        for s in [429u16, 500, 404] {
            match OpenAiCompatibleProvider::map_status_to_error(s, "b", vec![], None) {
                ProviderError::Http { status, body, .. } => {
                    assert_eq!(status, s);
                    assert_eq!(body, "b");
                }
                other => panic!("expected Http for {s}, got {other}"),
            }
        }
    }

    #[tokio::test]
    async fn test_usable_as_dyn_llm_provider() {
        use crate::provider::LlmProvider;
        use std::sync::Arc;
        let p: Arc<dyn LlmProvider> = Arc::new(
            OpenAiCompatibleProvider::with_dialect(
                "http://h/v1",
                "phi4-mini",
                None,
                Dialect::MaxTokens,
                crate::provider::DEFAULT_CLIENT_TIMEOUT,
            )
            .unwrap(),
        );
        assert_eq!(p.name(), "openai-compat");
        assert_eq!(p.model(), "phi4-mini");
    }
    // ---------------------------------------------------------------------
    // Task 12 — the compat wire read COMPLETE: `finish_reason`, the reasoning
    // channel and `usage`, plus the conversion that puts them in the telemetry.
    // ---------------------------------------------------------------------

    /// A `/v1` capture whose model burned its whole budget reasoning: HTTP 200,
    /// `finish_reason: "length"`, empty content, 15 409 chars of reasoning.
    /// This exact shape is the head of the causal chain this release exists for.
    const FIX_C: &str = include_str!("../../tests/fixtures/ec/resp-C.json");

    /// The same model against a small payload: it converges, so content is
    /// present, `finish_reason` is `stop`, and the reasoning channel is non-empty.
    const FIX_H: &str = include_str!("../../tests/fixtures/ec/resp-H.json");

    /// Every termination the OpenAI API publishes, and one it does not.
    ///
    /// The translation was widened to cover `content_filter`, `tool_calls` and
    /// `function_call` because leaving them untranslated made the empty-completion message
    /// claim the budget "cannot be told" about values the vendor documents. That widening
    /// shipped with **no test**: deleting the three literals left the whole suite green,
    /// which is the same state the Anthropic side of this decision was in for three rounds.
    #[test]
    fn the_published_openai_vocabulary_is_translated_and_the_rest_is_not() {
        use crate::provider::{BudgetBearing, CompletionTelemetry};

        // (wire value, what it reads as, what that says about the budget)
        let table: [(&str, FinishReason, BudgetBearing); 8] = [
            ("stop", FinishReason::Stop, BudgetBearing::RuledOut),
            (
                "content_filter",
                FinishReason::Stop,
                BudgetBearing::RuledOut,
            ),
            ("tool_calls", FinishReason::Stop, BudgetBearing::RuledOut),
            ("function_call", FinishReason::Stop, BudgetBearing::RuledOut),
            ("length", FinishReason::Length, BudgetBearing::MayExplain),
            ("load", FinishReason::Load, BudgetBearing::RuledOut),
            (
                "brand_new_reason",
                FinishReason::Other("brand_new_reason".to_string()),
                BudgetBearing::Unknown,
            ),
            (
                "another_unpublished_one",
                FinishReason::Other("another_unpublished_one".to_string()),
                BudgetBearing::Unknown,
            ),
        ];

        for (raw, expected, bearing) in table {
            let got = FinishReason::from_wire(raw);
            assert_eq!(got, expected, "{raw} must translate to {expected:?}");
            assert_eq!(
                CompletionTelemetry::unmeasured()
                    .with_finish(got)
                    .budget_bearing(),
                bearing,
                "{raw} must bear {bearing:?} on the budget question"
            );
        }
    }

    /// The advice an operator reads, driven from a whole compat-wire body.
    ///
    /// The table above pins the translation; this pins what the translation is FOR. A
    /// `content_filter` reply that came back empty must not be answered with "raise your
    /// output budget", which is what an untranslated value produced.
    #[test]
    fn a_filtered_reply_is_not_answered_with_raise_your_budget() {
        for raw in ["content_filter", "tool_calls", "function_call"] {
            let body = format!(
                r#"{{"choices":[{{"message":{{"content":""}},"finish_reason":"{raw}"}}]}}"#
            );
            let r: OpenAiResponse = serde_json::from_str(&body).expect("parses");
            let rendered = match r.into_completion(16_384, false, ReasoningControl::Default, false)
            {
                Err(e) => e.to_string(),
                other => panic!("{raw} with empty content must be an empty completion: {other:?}"),
            };
            assert!(
                rendered.contains(crate::error::REMEDY_RULED_OUT),
                "{raw} is a reason the vendor named and it is not the budget: {rendered}"
            );
            assert!(
                !rendered.contains(crate::error::REMEDY_UNKNOWN),
                "{raw} is published; claiming it is uninterpretable is the defect: {rendered}"
            );
        }
    }

    #[test]
    fn finish_reason_is_read_where_today_it_is_silently_dropped() {
        // The response side used to deserialize ONLY `message`. That single
        // omission is the head of the whole causal chain: without it, "the model
        // burned its budget reasoning" and "the server sent nothing" are the same
        // opaque error.
        let r: OpenAiResponse = serde_json::from_str(FIX_C).expect("fixture parses");
        assert_eq!(r.choices[0].finish_reason, Some(FinishReason::Length));
    }

    #[test]
    fn the_reasoning_channel_is_read_and_its_absence_is_not_an_error() {
        let with: OpenAiResponse = serde_json::from_str(FIX_H).expect("fixture parses");
        assert!(with.choices[0].message.reasoning.is_some());
        // Literal rather than a fixture: no captured body OMITS the field, and the
        // point of the assertion is precisely that a backend which never sends it
        // must still parse. `Option`, not `String`: absent and empty are different
        // claims, and collapsing them would say the model did not reason when the
        // backend merely did not report.
        let without: OpenAiResponse =
            serde_json::from_str(r#"{"choices":[{"message":{"content":"hi"}}]}"#)
                .expect("a body without the field still parses");
        assert!(without.choices[0].message.reasoning.is_none());
    }

    #[test]
    fn the_reasoning_channel_is_also_read_under_its_other_spelling() {
        // Some compatible servers call it `reasoning_content`. One alias, because
        // both spellings are in the wild and a body using the other one would
        // otherwise report `NotMeasured` — a measurement that never happened.
        let r: OpenAiResponse = serde_json::from_str(
            r#"{"choices":[{"message":{"content":"hi","reasoning_content":"abc"}}]}"#,
        )
        .expect("parses");
        assert_eq!(r.choices[0].message.reasoning.as_deref(), Some("abc"));
    }

    #[test]
    #[should_panic(expected = "the test-module marker was not found")]
    fn a_split_that_finds_nothing_fails_instead_of_scanning_the_whole_file() {
        // The assertion inside the helper was PRESENT but not EXERCISED: deleting it left
        // the suite green, so the durable form of the CRLF fix was itself revertible. This
        // is the whole point of the helper -- a guard that silently widens to the whole file
        // reports success while checking nothing, which is the class this milestone has now
        // met in three different disguises.
        let _ = crate::provider::source_scan::production_half(
            "fn ships() {}
",
        );
    }

    #[test]
    fn the_production_half_is_found_whatever_the_checkout_did_to_line_endings() {
        // Pins the property independently of how THIS repo happens to be cloned. Without
        // it the fix is one revert from disarming again, and CI -- which runs on LF --
        // could never see it.
        let crlf = "fn ships() {}\r\n#[cfg(test)]\r\nmod tests {\r\n    fn hidden() {}\r\n}\r\n";
        let half = crate::provider::source_scan::production_half(crlf);
        assert!(
            half.contains("ships"),
            "the production half must survive: {half}"
        );
        assert!(
            !half.contains("hidden"),
            "the test half must be cut off even on a CRLF checkout: {half}"
        );
    }

    #[test]
    fn the_response_structs_stay_private() {
        // A-3: they are wire plumbing. `OpenAiRequest`/`OpenAiMessage` are already
        // `pub(crate)`; the response side must not become public by accident, the
        // way `ClaudeRequest`/`ClaudeMessage` did before 1.0.0 had to demote them.
        //
        // Scans only the PRODUCTION half, split at the `#[cfg(test)]` that opens
        // this module: `include_str!` embeds the test source too, so this literal
        // would otherwise make the file "contain" the needle it checks for.
        let production =
            crate::provider::source_scan::production_half(include_str!("openai_compat.rs"));
        for needle in [
            "pub struct OpenAiResponse",
            "pub struct OpenAiChoice",
            "pub struct OpenAiRespMessage",
            "pub struct OpenAiUsage",
        ] {
            assert!(
                !production.contains(needle),
                "the response side is wire plumbing and stays private: {needle}"
            );
        }
    }

    // E-10c, the half that does not need `ReasoningSpelling` yet.
    /// Without a declared spelling `Enabled` is exactly `Disabled`: nothing on the wire, and
    /// `Unsupported` declared — the provider never asked, so it cannot claim the control took.
    #[test]
    fn enabled_without_a_declared_spelling_is_declared_unsupported_like_disabled() {
        let r: OpenAiResponse = serde_json::from_str(FIX_H).expect("fixture parses");
        let c = r
            .into_completion(16_384, false, ReasoningControl::Enabled, false)
            .expect("content is present");
        assert!(matches!(
            c.telemetry.reasoning,
            ReasoningState::Unsupported { ref backend, chars: Some(3535), .. }
                if backend == "openai-compatible"
        ));
    }

    #[test]
    fn into_completion_carries_the_telemetry_of_a_real_success() {
        let r: OpenAiResponse = serde_json::from_str(FIX_H).expect("fixture parses");
        let c = r
            .into_completion(16_384, false, ReasoningControl::Default, false)
            .expect("content is present");
        assert!(!c.text.is_empty());
        assert_eq!(c.telemetry.finish, Some(FinishReason::Stop));
        // `usage` was read by no task before this one, so both counters would have
        // stayed `None` for EVERY compat provider — half of the telemetry A-5
        // promises.
        assert_eq!(c.telemetry.completion_tokens, Some(1280));
        assert_eq!(c.telemetry.prompt_tokens, Some(569));
        assert_eq!(
            c.telemetry.reasoning,
            ReasoningState::Measured {
                chars: 3535,
                text: None
            }
        );
    }

    #[test]
    fn the_trace_is_carried_only_when_the_consumer_opted_in() {
        let r: OpenAiResponse = serde_json::from_str(FIX_H).expect("fixture parses");
        let c = r
            .into_completion(16_384, true, ReasoningControl::Default, false)
            .expect("content is present");
        match c.telemetry.reasoning {
            ReasoningState::Measured { chars, text } => {
                assert_eq!(chars, 3535);
                // Additive, never substitutive: the length is there in both modes.
                assert_eq!(text.map(|t| t.chars().count()), Some(3535));
            }
            other => panic!("expected a measured trace, got {other:?}"),
        }
    }

    #[test]
    fn an_empty_completion_names_the_budget_that_cut_it() {
        let r: OpenAiResponse = serde_json::from_str(FIX_C).expect("fixture parses");
        let err = r
            .into_completion(4096, false, ReasoningControl::Default, false)
            .expect_err("no content is a failure");
        let ProviderError::EmptyCompletion { telemetry, cap } = &err else {
            panic!("expected EmptyCompletion, got {err:?}");
        };
        assert_eq!(*cap, 4096, "the cap that cut it travels with the error");
        assert_eq!(telemetry.finish, Some(FinishReason::Length));
        // THE POINT OF THE FIXTURE. `resp-C` is an empty completion whose `reasoning` field
        // holds the entire budget the model burned; reporting the cut without it leaves the
        // operator with "empty, budget 4096" and no evidence of where the budget went. This
        // assertion fails if the measurement is ever dropped on the way out again.
        assert_eq!(telemetry.completion_tokens, Some(4096));
        match &telemetry.reasoning {
            ReasoningState::Measured { chars, .. } => assert!(
                *chars > 10_000,
                "the burned reasoning must survive the empty path, got {chars}"
            ),
            other => panic!("expected a measured trace on the empty path, got {other:?}"),
        }
    }

    #[test]
    fn a_body_without_choices_is_a_contract_failure_named_for_what_is_missing() {
        let r: OpenAiResponse = serde_json::from_str(r#"{"choices":[]}"#).expect("valid JSON");
        let err = r
            .into_completion(4096, false, ReasoningControl::Default, false)
            .expect_err("no choices is a failure");
        assert!(
            matches!(
                err,
                ProviderError::ResponseContract {
                    reason: ResponseContractCause::NoMessage,
                    ..
                }
            ),
            "valid JSON that does not carry what the contract promises: {err:?}"
        );
    }

    #[test]
    fn the_compat_path_never_claims_our_own_defect() {
        // `NoGeneration`'s discriminant is a set of NATIVE wire fields that do not
        // exist here. With no way to assert the defect is ours, the reversible
        // route is the only honest one — an aborted run on a guess is the failure
        // this release exists to stop making.
        for body in [
            r#"{"choices":[{"message":{}}]}"#,
            r#"{"choices":[{"message":{"content":null}}]}"#,
            r#"{"choices":[{"message":{"content":""}}]}"#,
            r#"{"choices":[{"message":{"content":"   "}}]}"#,
        ] {
            let r: OpenAiResponse = serde_json::from_str(body).expect("valid JSON");
            let err = r
                .into_completion(4096, false, ReasoningControl::Default, false)
                .expect_err("no usable content is a failure");
            assert!(
                matches!(err, ProviderError::EmptyCompletion { .. }),
                "mage-local and reversible, never NoGeneration: {err:?}"
            );
        }
    }

    #[test]
    fn a_control_that_cannot_be_honoured_is_declared_even_when_reasoning_came_back() {
        // ORDER: the control resolves BEFORE the trace. A provider asked for
        // `Disabled` that cannot honour it declares `Unsupported` even though the
        // body carries `message.reasoning` — in fact ESPECIALLY then, because the
        // reasoning being present is the proof the control had no effect.
        // Resolving it the other way round overwrote C-8's declaration in silence.
        let r: OpenAiResponse = serde_json::from_str(FIX_H).expect("fixture parses");
        let c = r
            .into_completion(16_384, false, ReasoningControl::Disabled, false)
            .expect("content is present");
        // And it carries the length of the trace that came back ANYWAY — 3 535 characters on
        // this fixture. That number IS the proof the control had no effect, and it is the
        // operator's question in a mixed trio: how much is the seat that cannot honour this
        // still spending? Reporting the declaration without it answers half.
        assert_eq!(
            c.telemetry.reasoning,
            ReasoningState::Unsupported {
                backend: "openai-compatible".to_string(),
                chars: Some(3535),
                text: None,
            }
        );
    }

    #[test]
    fn absent_usage_leaves_the_counters_unmeasured_rather_than_zero() {
        let r: OpenAiResponse =
            serde_json::from_str(r#"{"choices":[{"message":{"content":"hi"}}]}"#).expect("parses");
        let c = r
            .into_completion(4096, false, ReasoningControl::Default, false)
            .expect("content is present");
        // A zero meaning "nobody counted" is indistinguishable from a real zero.
        assert_eq!(c.telemetry.completion_tokens, None);
        assert_eq!(c.telemetry.prompt_tokens, None);
        assert_eq!(c.telemetry.finish, None);
        assert_eq!(c.telemetry.reasoning, ReasoningState::NotMeasured);
    }

    // ---- Request dialect ------------------------------------------------------------------
    //
    // The scaffolding the two dialect tests share. `https`, because the constructor validates
    // the scheme and a rejected URL would fail the `expect` for the wrong reason. The prompts
    // are literals: what is under test is the FIELD that carries the cap, not the messages.

    /// The test `base_url`.
    fn url() -> &'static str {
        "https://h/v1"
    }

    /// The test model, the same literal the rest of this module uses.
    const MODEL: &str = "m";

    /// The completion config: the default, so the cap comes from the default and not from a
    /// value chosen here.
    fn cfg() -> CompletionConfig {
        CompletionConfig::default()
    }

    const SYSTEM_PROMPT: &str = "S";
    const USER_PROMPT: &str = "U";

    /// The number of top-level keys a request body carries: `model`, `messages`, the cap
    /// field, `temperature`. Counted EXACTLY, never `>= N`: a key too many is as much a defect
    /// as one too few, because a field added upstream reaches the wire without review.
    const EXPECTED_BODY_KEYS: usize = 4;

    /// The body the current default config serializes for `SYSTEM_PROMPT` / `USER_PROMPT`.
    /// GENERATED on the untouched tree by an ephemeral test that printed
    /// `serde_json::to_string` of `build_request_body(...)`, then pasted here and the test
    /// deleted; not written by hand, because a hand-written baseline is what one BELIEVES the
    /// code emits, and this constant exists precisely so as not to trust that.
    ///
    /// Regenerated for `4.2.0`: the only byte that moved is `max_tokens`, `16384` before this
    /// release, `32768` since `CompletionConfig::max_tokens` raised its default. Everything else
    /// — key set, order, the cap's position — is unchanged since `4.0.0`.
    const BODY_AS_OF_4_2_0: &str = r#"{"model":"m","messages":[{"role":"system","content":"S"},{"role":"user","content":"U"}],"max_tokens":32768,"temperature":0.0}"#;

    #[test]
    fn the_provider_completes_against_the_dialect_its_backend_demands() {
        let provider = OpenAiCompatibleProvider::with_dialect(
            url(),
            MODEL,
            None,
            Dialect::MaxCompletionTokens,
            DEFAULT_CLIENT_TIMEOUT,
        )
        .expect("a valid https base_url builds");
        let req = provider.build_request_body(SYSTEM_PROMPT, USER_PROMPT, &cfg());
        let body: serde_json::Value = serde_json::to_value(req).unwrap();
        let obj = body.as_object().unwrap();

        assert!(obj.contains_key("max_completion_tokens"));
        assert!(!obj.contains_key("max_tokens"));
        assert_eq!(obj.len(), EXPECTED_BODY_KEYS);
    }

    /// The default body since `5.0.0`: the `4.2.0` body with the cap under
    /// `max_completion_tokens`, in the same position. Every other byte is unchanged.
    const DEFAULT_BODY_AS_OF_5_0_0: &str = r#"{"model":"m","messages":[{"role":"system","content":"S"},{"role":"user","content":"U"}],"max_completion_tokens":32768,"temperature":0.0}"#;

    /// Serializes the body a provider speaking `dialect` builds for the shared prompts.
    fn body_for(dialect: Dialect) -> String {
        let provider = OpenAiCompatibleProvider::with_dialect(
            url(),
            MODEL,
            None,
            dialect,
            DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        let req = provider.build_request_body(SYSTEM_PROMPT, USER_PROMPT, &cfg());
        serde_json::to_string(&req).unwrap()
    }

    #[test]
    fn the_default_dialect_is_max_completion_tokens() {
        assert_eq!(Dialect::default(), Dialect::MaxCompletionTokens);
    }

    #[test]
    fn the_default_body_carries_max_completion_tokens_byte_for_byte() {
        let body = body_for(Dialect::default());
        // The byte-identical check holds because serde emits in DECLARATION order and the
        // struct keeps the positions (the cap after `messages`, `temperature` last). A
        // structural assertion ("has max_completion_tokens") would pass just the same with
        // the order altered and with extra keys.
        //
        // THE DISTINCTION IS MECHANICAL, not a judgement call: the first two assertions
        // separate the failure modes the byte-identical check conflates into one.
        //
        //   - If either of the first two fails, the default dialect sends the wrong field.
        //     That is a PRODUCT REGRESSION.
        //   - If they pass and the last fails, the key is right and what changed is its
        //     POSITION: `#[serde(flatten)]` emits the variant elsewhere. That is serde, not
        //     us -- measured for the current version but not contractual, and a
        //     `cargo update` within `1.x` can move it. The triage lives in `Cargo.toml`, next
        //     to `serde`, and its first rule is that RE-GENERATING THE BASELINE IS NOT THE
        //     FIRST ANSWER.
        assert!(
            body.contains("\"max_completion_tokens\":"),
            "the default dialect stopped emitting `max_completion_tokens`: product regression"
        );
        assert!(
            !body.contains("\"max_tokens\":"),
            "the default dialect still emits `max_tokens`: product regression"
        );
        assert_eq!(
            body, DEFAULT_BODY_AS_OF_5_0_0,
            "byte-identical to the default"
        );
    }

    #[test]
    fn the_max_tokens_dialect_keeps_the_4_2_0_body_byte_for_byte() {
        // The way back for a server that ignores `max_completion_tokens`: declaring the
        // classic dialect must reproduce the body every release up to `4.2.0` sent by default.
        assert_eq!(
            body_for(Dialect::MaxTokens),
            BODY_AS_OF_4_2_0,
            "the classic dialect must send exactly the 4.2.0 default body"
        );
    }

    // ---- Task 3 (4.2.0): a declared reasoning spelling, and the wire it puts it on ----------

    fn provider_with(spelling: Option<ReasoningSpelling>) -> OpenAiCompatibleProvider {
        let p = OpenAiCompatibleProvider::with_dialect(
            url(),
            MODEL,
            None,
            Dialect::default(),
            DEFAULT_CLIENT_TIMEOUT,
        )
        .unwrap();
        match spelling {
            Some(s) => p.with_reasoning_spelling(s),
            None => p,
        }
    }

    fn body_with(
        spelling: Option<ReasoningSpelling>,
        control: ReasoningControl,
    ) -> serde_json::Value {
        let req = provider_with(spelling).build_request_body(
            SYSTEM_PROMPT,
            USER_PROMPT,
            &cfg().with_reasoning(control),
        );
        serde_json::to_value(&req).unwrap()
    }

    /// The four keys of 4.1.0 plus AT MOST one reasoning key — counted exactly, never `>= N`.
    /// One key too many is as much a defect as one too few.
    #[test]
    fn the_declared_spelling_puts_exactly_its_key_on_the_wire_and_default_puts_none() {
        use ReasoningControl::*;
        use ReasoningSpelling::*;
        const BASE_KEYS: usize = 4; // model, messages, the cap field, temperature

        // E-9: Disabled under each spelling.
        let b = body_with(Some(EffortNone), Disabled);
        assert_eq!(b["reasoning_effort"], "none");
        assert_eq!(b.as_object().unwrap().len(), BASE_KEYS + 1);

        let b = body_with(Some(EffortMinimal), Disabled);
        assert_eq!(b["reasoning_effort"], "minimal");
        assert_eq!(b.as_object().unwrap().len(), BASE_KEYS + 1);

        let b = body_with(Some(ReasoningEnabledObject), Disabled);
        assert_eq!(b["reasoning"]["enabled"], false);
        assert_eq!(b.as_object().unwrap().len(), BASE_KEYS + 1);

        // R-10 (c): Enabled under the one spelling that has an "on".
        let b = body_with(Some(ReasoningEnabledObject), Enabled);
        assert_eq!(b["reasoning"]["enabled"], true);
        assert_eq!(b.as_object().unwrap().len(), BASE_KEYS + 1);

        // E-10d: the effort spellings have NO "on" — Enabled puts nothing on the wire.
        for s in [EffortNone, EffortMinimal] {
            let b = body_with(Some(s), Enabled);
            assert!(
                b.get("reasoning_effort").is_none() && b.get("reasoning").is_none(),
                "{b}"
            );
            assert_eq!(b.as_object().unwrap().len(), BASE_KEYS);
        }

        // Default: nothing, whatever the declared spelling.
        for s in [EffortNone, EffortMinimal, ReasoningEnabledObject] {
            assert_eq!(
                body_with(Some(s), Default).as_object().unwrap().len(),
                BASE_KEYS
            );
        }
    }

    /// E-9c / E-10c: without a declaration the three controls produce the SAME bytes as the
    /// unadorned default.
    #[test]
    fn without_a_declared_spelling_no_control_changes_the_wire() {
        for control in [
            ReasoningControl::Default,
            ReasoningControl::Disabled,
            ReasoningControl::Enabled,
        ] {
            let req = provider_with(None).build_request_body(
                SYSTEM_PROMPT,
                USER_PROMPT,
                &cfg().with_reasoning(control),
            );
            assert_eq!(
                serde_json::to_string(&req).unwrap(),
                DEFAULT_BODY_AS_OF_5_0_0,
                "{control:?}"
            );
        }
    }

    /// E-9b: with a spelling on the wire the answer decides — absent or empty means the
    /// control worked, text means it did not.
    #[test]
    fn with_a_declared_spelling_the_response_decides_whether_the_control_took() {
        let bodies = [
            (
                r#"{"choices":[{"message":{"content":"x"},"finish_reason":"stop"}]}"#,
                0usize,
                false,
            ),
            (
                r#"{"choices":[{"message":{"content":"x","reasoning":""},"finish_reason":"stop"}]}"#,
                0,
                false,
            ),
            (
                r#"{"choices":[{"message":{"content":"x","reasoning":"texto"},"finish_reason":"stop"}]}"#,
                5,
                true,
            ),
        ];
        for (body, chars, unsupported) in bodies {
            let r: OpenAiResponse = serde_json::from_str(body).unwrap();
            let c = r
                .into_completion(4096, false, ReasoningControl::Disabled, true)
                .unwrap();
            match (unsupported, c.telemetry.reasoning) {
                (false, ReasoningState::Measured { chars: got, .. }) => assert_eq!(got, chars),
                (
                    true,
                    ReasoningState::Unsupported {
                        chars: Some(got),
                        ref backend,
                        ..
                    },
                ) => {
                    assert_eq!(got, chars);
                    assert_eq!(backend, "openai-compatible");
                }
                (_, other) => panic!("{body}: got {other:?}"),
            }
        }
    }

    /// E-10, compat half: with a declared spelling and `Enabled` attempted, the response
    /// decides the opposite way from `Disabled` — text means the control worked, absent or
    /// empty means it was asked for and nothing came.
    #[test]
    fn enabled_with_a_declared_spelling_reads_text_as_measured_and_silence_as_unsupported() {
        let bodies = [
            (
                r#"{"choices":[{"message":{"content":"x"},"finish_reason":"stop"}]}"#,
                0usize,
                true,
            ),
            (
                r#"{"choices":[{"message":{"content":"x","reasoning":""},"finish_reason":"stop"}]}"#,
                0,
                true,
            ),
            (
                r#"{"choices":[{"message":{"content":"x","reasoning":"texto"},"finish_reason":"stop"}]}"#,
                5,
                false,
            ),
        ];
        for (body, chars, unsupported) in bodies {
            let r: OpenAiResponse = serde_json::from_str(body).unwrap();
            let c = r
                .into_completion(4096, false, ReasoningControl::Enabled, true)
                .unwrap();
            match (unsupported, c.telemetry.reasoning) {
                (false, ReasoningState::Measured { chars: got, .. }) => assert_eq!(got, chars),
                (
                    true,
                    ReasoningState::Unsupported {
                        chars: Some(got),
                        ref backend,
                        ..
                    },
                ) => {
                    assert_eq!(got, chars);
                    assert_eq!(backend, "openai-compatible");
                }
                (_, other) => panic!("{body}: got {other:?}"),
            }
        }
    }

    /// E-9c / E-10c / E-10d, telemetry half: nothing attempted ⇒ `Unsupported`, both controls,
    /// with the length of whatever came back — byte-identical to 4.1.0's declaration.
    #[test]
    fn a_control_that_was_never_put_on_the_wire_is_declared_unsupported() {
        for control in [ReasoningControl::Disabled, ReasoningControl::Enabled] {
            let r: OpenAiResponse = serde_json::from_str(FIX_H).unwrap();
            let c = r.into_completion(16_384, false, control, false).unwrap();
            assert!(
                matches!(
                    c.telemetry.reasoning,
                    ReasoningState::Unsupported { chars: Some(3535), ref backend, .. } if backend == "openai-compatible"
                ),
                "{control:?}"
            );
        }
    }

    /// `Default` never attempts anything: absent stays NotMeasured on this wire.
    #[test]
    fn default_on_the_compat_wire_keeps_not_measured_for_an_absent_channel() {
        let r: OpenAiResponse = serde_json::from_str(
            r#"{"choices":[{"message":{"content":"x"},"finish_reason":"stop"}]}"#,
        )
        .unwrap();
        let c = r
            .into_completion(4096, false, ReasoningControl::Default, false)
            .unwrap();
        assert_eq!(c.telemetry.reasoning, ReasoningState::NotMeasured);
    }

    #[test]
    fn status_401_maps_to_auth_carrying_401() {
        let err = OpenAiCompatibleProvider::map_status_to_error(401, "bad key", vec![], None);
        assert!(
            matches!(
                err,
                ProviderError::Auth {
                    status: Some(401),
                    ..
                }
            ),
            "{err:?}"
        );
    }

    #[test]
    fn status_403_maps_to_auth_carrying_403() {
        let err = OpenAiCompatibleProvider::map_status_to_error(403, "no access", vec![], None);
        assert!(
            matches!(
                err,
                ProviderError::Auth {
                    status: Some(403),
                    ..
                }
            ),
            "{err:?}"
        );
    }

    #[test]
    fn status_402_stays_http_402() {
        let err = OpenAiCompatibleProvider::map_status_to_error(402, "credits", vec![], None);
        assert!(
            matches!(err, ProviderError::Http { status: 402, .. }),
            "{err:?}"
        );
    }
}
