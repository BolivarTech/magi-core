// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Text a server chose does not reach the report by default.
//!
//! The error body travels in `ProviderError::Http`'s field, for whoever asks for it; the Display,
//! which is what `failed_agents` and the serialized report are made of, carries only the status.
#![cfg(all(feature = "openai-compat", feature = "test-utils"))]

use std::sync::Arc;

use magi_core::error::ProviderError;
use magi_core::prelude::*;
use magi_core::test_support::build_trio_with_caspar;

mod common;
use common::CannedServer;

const MARKER: &str = "sk-ant-api03-MARKER-5f0e";

/// Answers EVERY connection, however many retries or rotations send, with a 500 whose body echoes a
/// credential; stopped and joined when dropped or when `served` is called.
fn echoing_server() -> CannedServer {
    let body = format!("{{\"error\":\"invalid key {MARKER}\"}}");
    CannedServer::start(format!(
        "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ))
}

fn url_of(server: &CannedServer) -> String {
    format!("http://{}/v1", server.addr)
}

fn compat(url: String) -> OpenAiCompatibleProvider {
    OpenAiCompatibleProvider::with_dialect(
        url,
        "echoing",
        None,
        magi_core::providers::openai_compat::Dialect::MaxTokens,
        magi_core::provider::DEFAULT_CLIENT_TIMEOUT,
    )
    .expect("constructs")
}

#[tokio::test]
async fn the_body_is_in_the_typed_field_for_whoever_asks() {
    let server = echoing_server();
    let err = compat(url_of(&server))
        .complete("sys", "usr", &CompletionConfig::default())
        .await
        .expect_err("500");
    assert_eq!(server.served(), 1, "a bare provider sends one request");
    assert!(
        matches!(&err, ProviderError::Http { status: 500, body, .. } if body.contains(MARKER)),
        "{err:?}"
    );
    assert!(!err.to_string().contains(MARKER));
}

#[tokio::test]
async fn an_echoed_credential_reaches_neither_failed_agents_nor_the_serialized_report() {
    let server = echoing_server();
    let magi = build_trio_with_caspar(Arc::new(compat(url_of(&server))), vec![]);
    let report = magi
        .analyze(&Mode::CodeReview, "fn main() {}")
        .await
        .expect("2 of 3 is a quorum");
    assert!(
        server.served() >= 1,
        "caspar's provider never reached the echoing server"
    );
    let cause = report
        .failed_agents
        .get(&AgentName::Caspar)
        .expect("caspar failed");
    assert!(
        cause.contains("500"),
        "the status still names the failure: {cause}"
    );
    assert!(
        !cause.contains(MARKER),
        "failed_agents carries the server's text: {cause}"
    );
    let serialized = serde_json::to_string(&report).expect("serializes");
    assert!(
        !serialized.contains(MARKER),
        "the serialized report carries the server's text"
    );
}
