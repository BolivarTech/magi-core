// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Fuzz entry points for the `fuzz/` crate.
//!
//! **Unstable and outside SemVer.** This module exists only behind the `fuzzing` feature, is
//! hidden from the documentation and from the prelude, and has a single consumer: the `fuzz/`
//! crate in this repository. Its items can change or disappear in any release.
//!
//! Each function wraps one parser that reads text this crate did not write (a model reply, a
//! server body, a header value). The parsers are `pub(crate)` or private, so the fuzz crate cannot
//! reach them directly; these wrappers pin their fixed parameters and take raw bytes.
//!
//! # Contract
//!
//! Every wrapper takes `&[u8]`, returns early with `false` when the bytes are not UTF-8 (except
//! [`parse_retry_after`], which decodes lossily and splits on newlines, mirroring the many header
//! values a response can carry), calls its target, and returns `true` if and only if the target
//! accepted the input. The `bool` exists so that a test can prove each wrapper reaches its
//! target; the fuzz targets discard it. A wrapper never panics by itself: a panic is the
//! target's.
//!
//! # Complexity
//!
//! Each wrapper is `O(n)` in the input length plus the complexity of its target, which is
//! documented on the target.

use std::time::Duration;

use crate::backoff::{self, RetryAfter};
#[cfg(any(
    feature = "claude-api",
    feature = "claude-cli",
    feature = "openai-compat",
    feature = "ollama"
))]
use crate::provider::ReasoningControl;
#[cfg(feature = "claude-api")]
use crate::providers::claude::ClaudeProvider;
#[cfg(feature = "claude-cli")]
use crate::providers::claude_cli;
#[cfg(feature = "ollama")]
use crate::providers::ollama::OllamaProvider;
#[cfg(feature = "ollama")]
use crate::providers::ollama_wire::NativeResponse;
#[cfg(feature = "openai-compat")]
use crate::providers::openai_compat::OpenAiResponse;

/// Output cap handed to the completion parsers: the crate's default `max_tokens`.
#[cfg(any(feature = "claude-api", feature = "openai-compat", feature = "ollama"))]
const FUZZ_MAX_TOKENS: u32 = 32_768;

/// Whether the completion parsers keep the reasoning trace they find.
#[cfg(any(feature = "claude-api", feature = "openai-compat", feature = "ollama"))]
const FUZZ_TRACE: bool = true;

/// Largest `Retry-After` the parser honours before reporting the value as too long.
const FUZZ_RETRY_AFTER_CAP: Duration = Duration::from_secs(600);

/// Model name whose digest the `/api/tags` parser looks for.
#[cfg(feature = "ollama")]
const FUZZ_MODEL: &str = "fuzz-model";

/// Fourth parameter of the OpenAI-compatible `into_completion`: no reasoning shape was declared,
/// so no reasoning key was put on the wire, which is the case of a default-built provider.
#[cfg(feature = "openai-compat")]
const FUZZ_REASONING_ATTEMPTED: bool = false;

/// Fuzzes `verdict_markers::extract`.
pub fn verdict_extract(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    crate::verdict_markers::extract(text).is_ok()
}

/// Fuzzes `orchestrator::parse_agent_response`.
pub fn parse_agent_response(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    crate::orchestrator::parse_agent_response(text).is_ok()
}

/// Fuzzes `ClaudeProvider::parse_completion`.
#[cfg(feature = "claude-api")]
pub fn claude_parse_completion(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    ClaudeProvider::parse_completion(
        text,
        ReasoningControl::default(),
        FUZZ_MAX_TOKENS,
        FUZZ_TRACE,
    )
    .is_ok()
}

/// Fuzzes the CLI envelope parser, `claude_cli::parse_envelope`.
#[cfg(feature = "claude-cli")]
pub fn cli_parse_envelope(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    claude_cli::parse_envelope(text).is_ok()
}

/// Fuzzes the CLI completion parser, `claude_cli::parse_completion`.
#[cfg(feature = "claude-cli")]
pub fn cli_parse_completion(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    claude_cli::parse_completion(text, ReasoningControl::default()).is_ok()
}

/// Fuzzes the OpenAI-compatible body: deserialisation and `OpenAiResponse::into_completion`.
#[cfg(feature = "openai-compat")]
pub fn openai_into_completion(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    let Ok(response) = serde_json::from_str::<OpenAiResponse>(text) else {
        return false;
    };
    response
        .into_completion(
            FUZZ_MAX_TOKENS,
            FUZZ_TRACE,
            ReasoningControl::default(),
            FUZZ_REASONING_ATTEMPTED,
        )
        .is_ok()
}

/// Fuzzes the OpenAI context-length classifier, `openai_compat::is_context_length_exceeded`.
#[cfg(feature = "openai-compat")]
pub fn openai_context_length(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    crate::providers::openai_compat::is_context_length_exceeded(text)
}

/// Fuzzes the native Ollama body: deserialisation and `NativeResponse::into_completion`.
#[cfg(feature = "ollama")]
pub fn native_into_completion(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    let Ok(response) = serde_json::from_str::<NativeResponse>(text) else {
        return false;
    };
    response
        .into_completion(FUZZ_MAX_TOKENS, FUZZ_TRACE, ReasoningControl::default())
        .is_ok()
}

/// Fuzzes `OllamaProvider::parse_show_window`.
#[cfg(feature = "ollama")]
pub fn ollama_show_window(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    OllamaProvider::parse_show_window(text).is_some()
}

/// Fuzzes `OllamaProvider::parse_tags_digest`.
#[cfg(feature = "ollama")]
pub fn ollama_tags_digest(data: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(data) else {
        return false;
    };
    OllamaProvider::parse_tags_digest(text, FUZZ_MODEL).is_some()
}

/// Fuzzes `backoff::parse_retry_after`. Decodes lossily and treats each line as one header
/// value; returns `true` for a valid value, whether honoured or too long.
pub fn parse_retry_after(data: &[u8]) -> bool {
    let text = String::from_utf8_lossy(data);
    let values: Vec<String> = text.split('\n').map(str::to_owned).collect();
    matches!(
        backoff::parse_retry_after(&values, FUZZ_RETRY_AFTER_CAP),
        RetryAfter::Honor(_) | RetryAfter::TooLong { .. }
    )
}
