// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

#![cfg(all(feature = "test-utils", feature = "openai-compat"))]

//! The abandonment warning for an uninterpretable `Retry-After` names the header's LENGTH, never its
//! text: the value is chosen by the server, and the log is a channel this crate does not control.

mod common;

use magi_core::prelude::*;
use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
use magi_core::providers::openai_compat::Dialect;
use std::io::Write;
use std::sync::Arc;

/// A header value no parser accepts; long and distinctive so a substring match cannot be accidental.
const MARKER: &str = "SECRET-MARKER-IN-RETRY-AFTER";

/// Answers ONE request with a `429` whose `Retry-After` is `value`, then hangs up cleanly.
///
/// Inline rather than `support::mock_server`: `common` already loads that file for another
/// helper, and loading it twice in one binary is `clippy::duplicate_mod`.
fn serve_429_with_retry_after(value: &'static str) -> (String, std::thread::JoinHandle<()>) {
    let (listener, addr) = common::bind_loopback();
    let handle = std::thread::spawn(move || {
        if let Some((mut s, _)) = common::accept_one(&listener) {
            let reply = format!(
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: {value}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = s.write_all(reply.as_bytes());
            common::hang_up(s);
        }
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn an_unintelligible_retry_after_logs_its_length_not_its_text() {
    let lines = common::captured_warnings_with_fields(|| {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        rt.block_on(async {
            let (url, server) = serve_429_with_retry_after(MARKER);
            let inner = Arc::new(
                OpenAiCompatibleProvider::with_dialect(
                    url,
                    "test-model",
                    None,
                    Dialect::MaxTokens,
                    DEFAULT_CLIENT_TIMEOUT,
                )
                .expect("provider"),
            );
            let err = RetryProvider::new(inner)
                .complete("system", "user", &CompletionConfig::default())
                .await
                .expect_err("an unintelligible header must abandon");
            assert!(
                matches!(
                    &err,
                    ProviderError::RetryAbandoned {
                        reason: AbandonReason::RetryAfterUnintelligible { raw, .. },
                        ..
                    } if raw == MARKER
                ),
                "the raw text stays in the typed field: {err:?}"
            );
            server.join().expect("server");
        });
    });
    let line = lines
        .iter()
        .find(|l| l.contains("Retry-After present but uninterpretable"))
        .expect("the abandonment is still logged");
    assert!(
        !line.contains(MARKER),
        "the raw header text reached the log: {line}"
    );
    assert!(
        line.contains(&format!("raw_len={}", MARKER.len())),
        "the log keeps the length: {line}"
    );
}
