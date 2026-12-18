// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! No redirect is followed, by any HTTP provider or probe, to any destination.
//!
//! A followed redirect is a request this crate did not configure, carrying credentials to an origin
//! nobody chose; and a `3xx` that surfaced as `Http` would condemn a lineage run-wide over a
//! misconfigured URL. Each test asserts both halves: the typed error, and an untouched second origin.
#![cfg(feature = "openai-compat")]

use std::net::TcpListener;
use std::time::Duration;

use magi_core::error::{ProviderError, ResponseContractCause};
use magi_core::prelude::*;

mod common;
use common::{CannedServer, never_contacted};

/// Short on purpose: a followed redirect lands on a listener that never answers, so a regression
/// fails at this bound instead of at the 600 s default.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(5);

fn is_refused(err: &ProviderError) -> bool {
    matches!(
        err,
        ProviderError::ResponseContract {
            reason: ResponseContractCause::RedirectRefused,
            ..
        }
    )
}

fn second_origin() -> (TcpListener, String) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}/steal", l.local_addr().expect("addr"));
    (l, url)
}

#[tokio::test]
async fn the_compat_provider_refuses_a_cross_origin_redirect_and_keeps_its_bearer() {
    let (target, elsewhere) = second_origin();
    let origin = CannedServer::redirect(elsewhere);
    let provider = OpenAiCompatibleProvider::with_dialect(
        format!("http://{}/v1", origin.addr),
        "m",
        Some("sk-NEVER-FORWARDED".to_string()),
        magi_core::providers::openai_compat::Dialect::MaxTokens,
        CLIENT_TIMEOUT,
    )
    .expect("constructs");
    let err = provider
        .complete("sys", "usr", &CompletionConfig::default())
        .await
        .expect_err("refused");
    assert!(is_refused(&err), "{err:?}");
    assert_eq!(origin.served(), 1, "one request, never re-sent");
    assert!(
        never_contacted(&target),
        "the bearer reached a second origin"
    );
}

#[tokio::test]
async fn the_compat_provider_refuses_a_same_origin_redirect_too() {
    let origin = CannedServer::redirect("/v1/chat/completions-moved".to_string());
    let provider = OpenAiCompatibleProvider::with_dialect(
        format!("http://{}/v1", origin.addr),
        "m",
        None,
        magi_core::providers::openai_compat::Dialect::MaxTokens,
        CLIENT_TIMEOUT,
    )
    .expect("constructs");
    let err = provider
        .complete("sys", "usr", &CompletionConfig::default())
        .await
        .expect_err("refused");
    assert!(is_refused(&err), "{err:?}");
    assert_eq!(
        origin.served(),
        1,
        "a same-origin redirect is not followed either"
    );
}

#[cfg(feature = "ollama")]
#[tokio::test]
async fn ollama_refuses_redirects_on_completions_and_on_both_probes() {
    use magi_core::providers::ollama::OllamaProvider;
    use magi_core::rotation::ProviderProbe;
    let (target, elsewhere) = second_origin();
    let origin = CannedServer::redirect(elsewhere);
    // with_timeout, not new: a followed redirect would wait out the 600 s default three times.
    let p = OllamaProvider::with_timeout(
        format!("http://proxyuser:proxypass@{}", origin.addr),
        "qwen3:8b",
        CLIENT_TIMEOUT,
    )
    .expect("constructs");
    let completion = p
        .complete("sys", "usr", &CompletionConfig::default())
        .await
        .expect_err("refused");
    let window = p.window().await.expect_err("probe refused");
    let digest = p.digest().await.expect_err("probe refused");
    for (label, e) in [
        ("completion", &completion),
        ("window", &window),
        ("digest", &digest),
    ] {
        assert!(is_refused(e), "{label}: {e:?}");
        // The message names the endpoint it refused, redacted: host yes, proxy password never.
        let text = e.to_string();
        assert!(
            text.contains("127.0.0.1"),
            "{label}: the message must name the endpoint: {text}"
        );
        assert!(
            !text.contains("proxypass"),
            "{label}: the proxy password reached the message: {text}"
        );
    }
    assert_eq!(origin.served(), 3);
    assert!(
        never_contacted(&target),
        "proxy credentials reached a second origin"
    );
}

#[cfg(feature = "test-utils")]
#[tokio::test]
async fn a_redirecting_seat_rotates_mage_locally_and_condemns_no_lineage() {
    use magi_core::rotation::RotationKind;
    use magi_core::test_support::{build_trio_with_caspar, report_run_failed};
    let origin = CannedServer::redirect("/elsewhere".to_string());
    let caspar = std::sync::Arc::new(
        OpenAiCompatibleProvider::with_dialect(
            format!("http://{}/v1", origin.addr),
            "redirecting",
            None,
            magi_core::providers::openai_compat::Dialect::MaxTokens,
            CLIENT_TIMEOUT,
        )
        .expect("constructs"),
    );
    let magi = build_trio_with_caspar(caspar, vec![("fb-model", "other-lineage")]);
    let report = magi
        .analyze(&Mode::CodeReview, "fn main() {}")
        .await
        .expect("3/3 after rotation");
    assert!(
        report_run_failed(&report).is_empty(),
        "a redirect condemned a lineage run-wide"
    );
    let chain = &report
        .rotations
        .get(&AgentName::Caspar)
        .expect("caspar rotated")
        .chain;
    assert_eq!(
        chain.first().map(|e| e.kind()),
        Some(RotationKind::ResponseContract)
    );
    // Without this line the test passes in Red: reqwest's default policy stops a self-redirect
    // loop after 10 hops with an `is_redirect()` error, which already maps to RedirectRefused.
    assert_eq!(
        origin.served(),
        1,
        "the seat's redirect was followed before it was refused"
    );
}
