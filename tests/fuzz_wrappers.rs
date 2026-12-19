// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! The fuzz entry points must survive the inputs a fuzzer starts from: empty, non-UTF-8,
//! and a truncated verdict block. A wrapper that panics on these turns every fuzz run red
//! for a reason that is not the target's.
#![cfg(feature = "fuzzing")]

use magi_core::__fuzz;

/// The body the OpenAI API sends with a `400` when the prompt does not fit the context window.
///
/// A copy of the body `magi_core::test_support` scripts, byte for byte: that one is private to
/// the `test-utils` feature and this file builds with `fuzzing` alone. Keep the two equal, so a
/// classifier that starts reading another part of the body breaks both suites at once.
#[cfg(feature = "openai-compat")]
const OPENAI_CONTEXT_BODY: &[u8] = br#"{"error":{"message":"This model's maximum context length is 128000 tokens. However, your messages resulted in 213762 tokens. Please reduce the length of the messages.","type":"invalid_request_error","param":"messages","code":"context_length_exceeded"}}"#;

const SEEDS: [&[u8]; 4] = [
    b"",
    &[0xff, 0xfe, 0x00],
    b"<MAGI_VERDICT>\n{\"agent\":",
    b"{\"choices\":[{\"message\":{\"content\":null}}]}",
];

#[test]
fn every_fuzz_wrapper_accepts_the_seed_inputs_without_panicking() {
    for seed in SEEDS {
        __fuzz::verdict_extract(seed);
        __fuzz::parse_agent_response(seed);
        __fuzz::parse_retry_after(seed);
        #[cfg(feature = "claude-api")]
        __fuzz::claude_parse_completion(seed);
        #[cfg(feature = "claude-cli")]
        {
            __fuzz::cli_parse_envelope(seed);
            __fuzz::cli_parse_completion(seed);
        }
        #[cfg(feature = "openai-compat")]
        {
            __fuzz::openai_into_completion(seed);
            __fuzz::openai_context_length(seed);
        }
        #[cfg(feature = "ollama")]
        {
            __fuzz::native_into_completion(seed);
            __fuzz::ollama_show_window(seed);
            __fuzz::ollama_tags_digest(seed);
        }
    }
}

/// A wrapper with an empty or disconnected body still "survives" every seed, so surviving proves
/// nothing about wiring. Each wrapper must ACCEPT one input its target is known to accept, must
/// reject input that is not even UTF-8 text (`parse_retry_after` decodes it lossily and rejects it
/// through its target, which refuses the decoded text), and must reject one input that IS UTF-8 text and that
/// only the real target refuses: the first fails for an inert wrapper, the second for one that
/// answers `true` without asking its target, and the third for one that only checks the encoding
/// (`std::str::from_utf8(data).is_ok()` passes the first two).
///
/// Where two targets accept the same bytes, a fourth input tells them apart: the verdict pair gets a
/// block that `extract` accepts and the schema refuses. The two CLI parsers accept exactly the same
/// set (`parse_completion` is `parse_envelope` plus an infallible mapping), so no input can tell them
/// apart; `every_fuzz_wrapper_calls_its_own_target` checks that pair in the source instead.
#[test]
fn every_fuzz_wrapper_reaches_its_target() {
    const NOT_TEXT: &[u8] = &[0xff, 0xfe, 0x00];
    #[cfg(any(
        feature = "claude-api",
        feature = "claude-cli",
        feature = "openai-compat"
    ))]
    const NOT_JSON: &[u8] = b"not json";
    let verdict =
        b"<MAGI_VERDICT>\n{\"agent\":\"caspar\",\"verdict\":\"approve\",\"confidence\":0.5,\
\"summary\":\"s\",\"reasoning\":\"r\",\"findings\":[],\"recommendation\":\"x\"}\n</MAGI_VERDICT>\n";
    // Accepted by `verdict_markers::extract` (one block, markers alone on their lines), refused by
    // `parse_agent_response` (the block is not an `AgentOutput`).
    let block_not_a_verdict: &[u8] = b"<MAGI_VERDICT>\nnot json\n</MAGI_VERDICT>\n";
    let mut wrong = Vec::new();
    let mut check = |name: &str, accepts: bool, rejects_bytes: bool, rejects_text: bool| {
        if !accepts {
            wrong.push(format!("{name}: a valid input did not reach the target"));
        }
        if !rejects_bytes {
            wrong.push(format!("{name}: non-UTF-8 input was reported as accepted"));
        }
        if !rejects_text {
            wrong.push(format!(
                "{name}: UTF-8 text its target refuses was reported as accepted"
            ));
        }
    };
    check(
        "verdict_extract",
        __fuzz::verdict_extract(verdict),
        !__fuzz::verdict_extract(NOT_TEXT),
        !__fuzz::verdict_extract(b"plain text"),
    );
    check(
        "parse_agent_response",
        __fuzz::parse_agent_response(verdict),
        !__fuzz::parse_agent_response(NOT_TEXT),
        !__fuzz::parse_agent_response(b"plain text"),
    );
    check(
        "parse_retry_after",
        __fuzz::parse_retry_after(b"5"),
        !__fuzz::parse_retry_after(NOT_TEXT),
        !__fuzz::parse_retry_after(b"later"),
    );
    #[cfg(feature = "claude-api")]
    check(
        "claude_parse_completion",
        __fuzz::claude_parse_completion(
            br#"{"content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":1}}"#,
        ),
        !__fuzz::claude_parse_completion(NOT_TEXT),
        !__fuzz::claude_parse_completion(NOT_JSON),
    );
    #[cfg(feature = "claude-cli")]
    {
        let envelope: &[u8] = br#"{"is_error":false,"result":"ok"}"#;
        check(
            "cli_parse_envelope",
            __fuzz::cli_parse_envelope(envelope),
            !__fuzz::cli_parse_envelope(NOT_TEXT),
            !__fuzz::cli_parse_envelope(NOT_JSON),
        );
        check(
            "cli_parse_completion",
            __fuzz::cli_parse_completion(envelope),
            !__fuzz::cli_parse_completion(NOT_TEXT),
            !__fuzz::cli_parse_completion(NOT_JSON),
        );
    }
    #[cfg(feature = "openai-compat")]
    check(
        "openai_into_completion",
        __fuzz::openai_into_completion(
            br#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#,
        ),
        !__fuzz::openai_into_completion(NOT_TEXT),
        !__fuzz::openai_into_completion(NOT_JSON),
    );
    #[cfg(feature = "openai-compat")]
    check(
        "openai_context_length",
        __fuzz::openai_context_length(OPENAI_CONTEXT_BODY),
        !__fuzz::openai_context_length(NOT_TEXT),
        !__fuzz::openai_context_length(NOT_JSON),
    );
    #[cfg(feature = "ollama")]
    {
        check(
            "native_into_completion",
            __fuzz::native_into_completion(
                br#"{"message":{"role":"assistant","content":"ok"},"done":true,"done_reason":"stop"}"#,
            ),
            !__fuzz::native_into_completion(NOT_TEXT),
            !__fuzz::native_into_completion(NOT_JSON),
        );
        check(
            "ollama_show_window",
            __fuzz::ollama_show_window(br#"{"model_info":{"llama.context_length":4096}}"#),
            !__fuzz::ollama_show_window(NOT_TEXT),
            !__fuzz::ollama_show_window(NOT_JSON),
        );
        let tags = format!(
            r#"{{"models":[{{"name":"fuzz-model","digest":"{}"}}]}}"#,
            "a".repeat(64)
        );
        check(
            "ollama_tags_digest",
            __fuzz::ollama_tags_digest(tags.as_bytes()),
            !__fuzz::ollama_tags_digest(NOT_TEXT),
            !__fuzz::ollama_tags_digest(NOT_JSON),
        );
    }
    // The sibling discriminator: a wrapper whose body calls the other target fails exactly one of
    // these two lines. After the last `check`, which holds `wrong` mutably until its last use.
    if !__fuzz::verdict_extract(block_not_a_verdict) {
        wrong.push("verdict_extract: a well-formed block with a non-JSON body was refused".into());
    }
    if __fuzz::parse_agent_response(block_not_a_verdict) {
        wrong.push("parse_agent_response: a block that is not an AgentOutput was accepted".into());
    }
    assert!(
        wrong.is_empty(),
        "fuzz wrappers that do not reach their target: {wrong:#?}"
    );
}

/// Wrappers whose targets accept the same bytes cannot be told apart by any input, so the wiring is
/// checked where it lives: each wrapper's body names its own target and no other wrapper's target.
/// `__fuzz.rs` is part of the packaged `src/`, so this reads the same file in a consumer's tree.
/// Splitting on `pub fn ` and matching `<path>(` does not depend on the file's line endings.
#[test]
fn every_fuzz_wrapper_calls_its_own_target() {
    const SOURCE: &str = include_str!("../src/__fuzz.rs");
    // Wrapper name -> the call its body must contain (the qualified path of the wrapper table,
    // followed by `(`). Rustdoc names targets without parentheses, so it never matches.
    const CALLS: [(&str, &str); 3] = [
        ("cli_parse_envelope", "claude_cli::parse_envelope("),
        ("cli_parse_completion", "claude_cli::parse_completion("),
        ("openai_context_length", "is_context_length_exceeded("),
    ];
    let mut wrong = Vec::new();
    for (wrapper, own) in CALLS {
        let header = format!("{wrapper}(");
        let Some(body) = SOURCE
            .split("pub fn ")
            .find(|chunk| chunk.starts_with(&header))
        else {
            wrong.push(format!(
                "{wrapper}: no `pub fn {wrapper}(` in src/__fuzz.rs"
            ));
            continue;
        };
        if !body.contains(own) {
            wrong.push(format!("{wrapper}: its body does not call `{own}`"));
        }
        for (other, call) in CALLS {
            if other != wrapper && body.contains(call) {
                wrong.push(format!(
                    "{wrapper}: its body calls `{call}`, the target of `{other}`"
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "fuzz wrappers wired to the wrong target: {wrong:#?}"
    );
}
