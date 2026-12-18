// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! Fuzz entry points (unstable, outside SemVer).

/// Entry point `verdict_extract`.
pub fn verdict_extract(_data: &[u8]) -> bool {
    false
}

/// Entry point `parse_agent_response`.
pub fn parse_agent_response(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "claude-api")]
/// Entry point `claude_parse_completion`.
pub fn claude_parse_completion(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "claude-cli")]
/// Entry point `cli_parse_envelope`.
pub fn cli_parse_envelope(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "claude-cli")]
/// Entry point `cli_parse_completion`.
pub fn cli_parse_completion(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "openai-compat")]
/// Entry point `openai_into_completion`.
pub fn openai_into_completion(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "ollama")]
/// Entry point `native_into_completion`.
pub fn native_into_completion(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "ollama")]
/// Entry point `ollama_show_window`.
pub fn ollama_show_window(_data: &[u8]) -> bool {
    false
}

#[cfg(feature = "ollama")]
/// Entry point `ollama_tags_digest`.
pub fn ollama_tags_digest(_data: &[u8]) -> bool {
    false
}

/// Entry point `parse_retry_after`.
pub fn parse_retry_after(_data: &[u8]) -> bool {
    false
}
