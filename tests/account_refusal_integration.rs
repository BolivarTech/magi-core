// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! A 401, a 402 and a 403 from a provider: what the wrapper retries, and what reaches the report.
//!
//! The server text of an `Auth` error travels only in its typed field, and the retry wrapper
//! hands a non-retryable error back untouched, because the account-refusal classifier reads it.
#![cfg(feature = "test-utils")]

use std::sync::Arc;

use magi_core::error::ProviderError;
use magi_core::prelude::*;
use magi_core::provider::Completion;
use magi_core::test_support::{Beh, ScriptProvider};

// No endpoint, plain path: the 4.2.0 route, only the text changes.
#[tokio::test]
async fn a_401_body_never_reaches_failed_agents_or_the_serialized_report() {
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::Unauthorized]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let cause = &report.failed_agents[&AgentName::Melchior];
    assert!(cause.contains("auth error 401"), "{cause}");
    assert!(!cause.contains("unauthorized"), "{cause}"); // Beh::Unauthorized's body
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("unauthorized")
    );
}

// 403 keeps its 4.2.0 ROUTE but not its 4.2.0 TEXT: the body-free Display applies to every
// `Auth` with a status. Pinned here so the migration guide cannot claim "403 unchanged" for the
// cause text.
#[tokio::test]
async fn a_403_cause_names_the_status_and_never_the_server_body() {
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::Forbidden]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let cause = &report.failed_agents[&AgentName::Melchior];
    assert!(cause.contains("auth error 403"), "{cause}");
    assert!(!cause.contains("forbidden"), "{cause}"); // Beh::Forbidden's body
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("forbidden")
    );
}

#[allow(clippy::field_reassign_with_default)]
fn retry3(p: Arc<dyn LlmProvider>) -> RetryProvider {
    let mut cfg = RetryConfig::default();
    cfg.max_retries = 3;
    cfg.base_delay = std::time::Duration::ZERO;
    RetryProvider::with_config(p, cfg)
}

/// One `complete` through a three-retry wrapper: how many times the inner provider was called, and
/// what the wrapper returned.
async fn one_complete(beh: Beh) -> (usize, Result<Completion, ProviderError>) {
    let inner = ScriptProvider::new("m", vec![beh]);
    let wrapped = retry3(inner.clone());
    let result = wrapped
        .complete("s", "u", &CompletionConfig::default())
        .await;
    (inner.calls(), result)
}

#[tokio::test]
async fn retry_provider_does_not_retry_a_401() {
    let (calls, result) = one_complete(Beh::Unauthorized).await;
    assert_eq!(calls, 1);
    assert!(
        matches!(
            result,
            Err(ProviderError::Auth {
                status: Some(401),
                ..
            })
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn retry_provider_does_not_retry_a_402() {
    let (calls, result) = one_complete(Beh::PaymentRequired).await;
    assert_eq!(calls, 1);
    assert!(
        matches!(result, Err(ProviderError::Http { status: 402, .. })),
        "{result:?}"
    );
}

#[tokio::test]
async fn retry_provider_does_retry_a_503_so_the_two_above_are_not_vacuous() {
    assert_eq!(one_complete(Beh::Http5xx).await.0, 4);
}
