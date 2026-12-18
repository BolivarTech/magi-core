// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! A 401, a 402 and a 403 from a provider: what the wrapper retries, and what reaches the report.
//!
//! The server text of an `Auth` error travels only in its typed field, and the retry wrapper
//! hands a non-retryable error back untouched, because the account-refusal classifier reads it.
#![cfg(feature = "test-utils")]

mod support;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::Semaphore;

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

const A: (&str, &str, u16) = ("https", "a.example", 443);
const B: (&str, &str, u16) = ("https", "b.example", 443);

fn on(ep: (&str, &str, u16), model: &str, script: Vec<Beh>) -> Arc<ScriptProvider> {
    ScriptProvider::with_endpoint(model, script, ep.0, ep.1, ep.2)
}

/// Three primaries on A answering `beh`, and a healthy fallback ALSO on A.
fn all_on_a(beh: Beh) -> (Magi, Arc<ScriptProvider>, [Arc<ScriptProvider>; 3]) {
    let m = on(A, "m-a", vec![beh.clone()]);
    let b = on(A, "b-a", vec![beh.clone()]);
    let c = on(A, "c-a", vec![beh]);
    let pool_a = on(A, "pool-a", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(A, "default", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_a.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .build()
        .unwrap();
    (magi, pool_a, [m, b, c])
}

// The three tests that name the error variant check the counts and rotations and then the
// `MagiError::AccountRefused` the run ends with.
#[tokio::test]
async fn a_402_everywhere_never_tries_a_candidate_on_the_same_endpoint() {
    let (magi, pool_a, primaries) = all_on_a(Beh::PaymentRequired);
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert_eq!(pool_a.calls(), 0);
    // was `for p in &primaries { assert_eq!(p.calls(), 1); }`. The pre-attempt
    // skip also covers PRIMARIES, so in parallel a seat that starts after the first refusal sends nothing:
    // measured 0 on one primary after the Green. At most one call each, and at least one refusal seen.
    // Kept by design: the skip stays on primaries too, so how many
    // primaries reach the wire in parallel depends on interleaving.
    // The `<= 1` below cannot falsify that interleaving bound: each primary has a
    // one-step script and never rotates to another primary. It only says no primary is retried; the property this
    // test pins is `pool_a.calls() == 0` above.
    assert!(primaries.iter().all(|p| p.calls() <= 1));
    assert!(primaries.iter().any(|p| p.calls() == 1));
    match err {
        MagiError::AccountRefused { endpoints, .. } => {
            assert_eq!(endpoints, vec!["https://a.example:443".to_string()])
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

#[tokio::test]
async fn a_401_everywhere_behaves_like_a_402() {
    let (magi, pool_a, _) = all_on_a(Beh::Unauthorized);
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert_eq!(pool_a.calls(), 0);
    assert!(matches!(err, MagiError::AccountRefused { .. }), "{err:?}");
}

#[tokio::test]
async fn a_403_everywhere_keeps_the_4_2_0_behaviour() {
    let (magi, pool_a, _) = all_on_a(Beh::Forbidden);
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    // Why exactly one: the first seat that
    // rotates claims `pool-a` and its `Ok` keeps the seat's active entry (`AgentSlotGuard`), so lineage `zhipu`
    // stays "in play" and filter condition 1 (`rotation.rs:227`) hides it from the other two seats for the
    // rest of the run. A per-seat rule would give 3 here.
    assert_eq!(
        pool_a.calls(),
        1,
        "one seat takes the free lineage, as in 4.2.0"
    );
    assert!(
        matches!(err, MagiError::InsufficientAgents { .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn a_402_rotates_to_a_candidate_on_another_endpoint() {
    let m = on(A, "m-a", vec![Beh::PaymentRequired]);
    let pool_a = on(A, "pool-a", vec![Beh::Ok]); // declared FIRST: the filter must skip it
    let pool_b = on(B, "pool-b", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "default", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m, Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(B, "c-b", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_a.clone(), Lineage::new("zhipu"))
                .push(pool_b.clone(), Lineage::new("minimax"))
                .max_rotations(2)
                .build(),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let mel = &report.rotations[&AgentName::Melchior];
    assert_eq!(mel.chain[0].kind(), RotationKind::AccountRefused);
    assert_eq!(mel.model_used, "pool-b");
    assert_eq!(pool_a.calls(), 0);
    assert!(report.failed_agents.is_empty());
}

#[tokio::test]
async fn a_refusal_on_a_fallback_condemns_the_fallback_endpoint() {
    // Review Focus 3
    // Melchior's primary on B fails 5xx, rotates to pool-a (A) which answers 402;
    // the next candidate, pool-a2, is also on A and must never be called.
    let pool_a = on(A, "pool-a", vec![Beh::PaymentRequired]);
    let pool_a2 = on(A, "pool-a2", vec![Beh::Ok]);
    let pool_b = on(B, "pool-b", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "default", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            on(B, "m-b", vec![Beh::Http5xx]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(B, "c-b", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_a.clone(), Lineage::new("zhipu"))
                .push(pool_a2.clone(), Lineage::new("google"))
                .push(pool_b.clone(), Lineage::new("minimax"))
                .max_rotations(3)
                .build(),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let kinds: Vec<_> = report.rotations[&AgentName::Melchior]
        .chain
        .iter()
        .map(|e| e.kind())
        .collect();
    assert_eq!(
        kinds,
        vec![RotationKind::Transport, RotationKind::AccountRefused]
    );
    assert_eq!(pool_a2.calls(), 0);
    assert_eq!(report.rotations[&AgentName::Melchior].model_used, "pool-b");
}

// Pins the ARM, not the registry: a refusal condemns the endpoint and
// never the lineage. The only candidate shares the refused seat's own lineage ("alibaba") but lives on B, which
// is the cloud-to-local case rotation exists for. Conditions 1-4 admit it only while "alibaba" stays out of
// `run_failed` (the arm does not insert into `failed_lineages` either), so an arm that also called
// `register_transport_failure` leaves Melchior without a candidate. Deterministic in parallel: the other two
// seats are on other lineages and never rotate.
#[tokio::test]
async fn a_refused_seat_may_rotate_to_its_own_lineage_on_another_endpoint() {
    let m = on(A, "m-a", vec![Beh::PaymentRequired]);
    let pool_b_same_lineage = on(B, "pool-b-alibaba", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "default", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(B, "c-b", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_b_same_lineage.clone(), Lineage::new("alibaba"))
                .max_rotations(2)
                .build(),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let mel = &report.rotations[&AgentName::Melchior];
    assert_eq!(
        mel.chain.iter().map(|e| e.kind()).collect::<Vec<_>>(),
        vec![RotationKind::AccountRefused]
    );
    assert_eq!(mel.model_used, "pool-b-alibaba");
    assert_eq!((m.calls(), pool_b_same_lineage.calls()), (1, 1));
    assert!(
        report.failed_agents.is_empty(),
        "{:?}",
        report.failed_agents
    );
}

// Two keys on ONE host are two
// accounts. Melchior's key k1 is out of credit on A; the pool holds A with k1 (must be skipped) and A with k2
// (must be used). Deterministic in parallel: the other seats are on B and never rotate.
#[tokio::test]
async fn a_refusal_for_one_key_does_not_condemn_another_key_on_the_same_host() {
    let keyed = |model: &str, key: &str, beh: Beh| {
        ScriptProvider::with_keyed_endpoint(model, vec![beh], A.0, A.1, A.2, key)
    };
    let m = keyed("m-a-k1", "sk-k1", Beh::PaymentRequired);
    let pool_a_k1 = keyed("pool-a-k1", "sk-k1", Beh::Ok); // declared FIRST: the same account, must be skipped
    let pool_a_k2 = keyed("pool-a-k2", "sk-k2", Beh::Ok);
    let magi = MagiBuilder::new(on(B, "default", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(B, "c-b", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_a_k1.clone(), Lineage::new("zhipu"))
                .push(pool_a_k2.clone(), Lineage::new("minimax"))
                .max_rotations(2)
                .build(),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let mel = &report.rotations[&AgentName::Melchior];
    assert_eq!(
        mel.chain.iter().map(|e| e.kind()).collect::<Vec<_>>(),
        vec![RotationKind::AccountRefused]
    );
    assert_eq!(mel.model_used, "pool-a-k2");
    assert_eq!((m.calls(), pool_a_k1.calls(), pool_a_k2.calls()), (1, 0, 1));
    assert!(
        report.failed_agents.is_empty(),
        "{:?}",
        report.failed_agents
    );
}

#[tokio::test]
async fn a_provider_without_endpoint_keeps_the_4_2_0_behaviour_on_402() {
    let pool = ScriptProvider::new("pool", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::PaymentRequired]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("b", vec![Beh::PaymentRequired]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("c", vec![Beh::PaymentRequired]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert_eq!(pool.calls(), 1);
    assert!(
        matches!(err, MagiError::InsufficientAgents { .. }),
        "{err:?}"
    );
}

// Pins the cause of a seat that the pre-attempt skip stopped and that
// then found no candidate off the refused endpoint. Serial and `min_agents = 1` so the order is fixed and
// the early quorum cut never fires: Caspar is refused on A, Melchior's primary is on A, the only candidate is on A too, and
// Balthasar (on B) carries the run.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn a_skipped_seat_that_finds_no_candidate_names_the_refusal() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 1;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(A, "m-a", vec![Beh::Ok]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let pool_a = on(A, "pool-a", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_a.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    // Counts first: in Red the skip never fires and Melchior answers, so the run still succeeds.
    assert_eq!(
        (c.calls(), m.calls(), b.calls(), pool_a.calls()),
        (1, 0, 1, 0)
    );
    let report = result.unwrap();
    assert_eq!(
        report.failed_agents[&AgentName::Melchior],
        "no_fitting_candidate: not attempted: the endpoint already refused this account (https://a.example:443)"
    );
    assert!(report.rotations[&AgentName::Melchior].chain.is_empty());
}

// `max_rotations = 0` switches off ROTATION, not the pre-attempt skip: an
// attempt on an endpoint that already refused this account would get the same 401/402 (a wasted call). Serial and
// `min_agents = 1`, so the order is fixed and the early quorum cut never fires before the last seat. Caspar is refused on A;
// Melchior's and Balthasar's primaries are on A too, and the healthy candidate on B stays unused because
// rotation is off.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn max_rotations_zero_still_skips_a_primary_on_a_refused_endpoint() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 1;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(A, "m-a", vec![Beh::Ok]);
    let b = on(A, "b-a", vec![Beh::Ok]);
    let pool_b = on(B, "pool-b", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_b.clone(), Lineage::new("zhipu"))
                .max_rotations(0)
                .build(),
        )
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    // Counts first: in Red the skip never fires, Melchior and Balthasar answer, and the run succeeds.
    assert_eq!(
        (c.calls(), m.calls(), b.calls(), pool_b.calls()),
        (1, 0, 0, 0)
    );
    assert!(
        result.is_err(),
        "every seat failed: Caspar refused, the other two skipped with rotation off"
    );
}

// The SUCCESS branch of the pre-attempt skip: the
// skipped seat rotates to a candidate on another endpoint and gives a verdict, so the "not attempted" detail is
// what the published report carries in the seat's chain. Serial and `min_agents = 1`: Caspar is refused on A;
// Melchior's primary is on A and is skipped; the only candidate is on B and answers.
// Caspar, refused first, rotates too and keeps the lineage of the candidate it
// recovers on; with `pool-b` alone it took `zhipu` and Melchior found no candidate (`model_used` "m-a"). `pool-c`,
// declared first, is Caspar's candidate, so `pool-b` stays free for the skipped seat.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn a_skipped_primary_that_rotates_off_the_refused_endpoint_reports_the_skip() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 1;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(A, "m-a", vec![Beh::Ok]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let pool_b = on(B, "pool-b", vec![Beh::Ok]);
    let pool_c = on(B, "pool-c", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_c.clone(), Lineage::new("minimax"))
                .push(pool_b.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    // Counts first: in Red the skip never fires and Melchior's primary answers (m.calls() == 1, pool-b unused).
    assert_eq!(
        (c.calls(), m.calls(), b.calls(), pool_b.calls()),
        (1, 0, 1, 1)
    );
    assert_eq!(pool_c.calls(), 1, "Caspar recovered on pool-c");
    let mel = &report.rotations[&AgentName::Melchior];
    assert_eq!(mel.model_used, "pool-b");
    assert_eq!(mel.chain.len(), 1, "{mel:?}");
    assert_eq!(mel.chain[0].kind(), RotationKind::AccountRefused);
    assert!(
        mel.chain[0]
            .detail()
            .contains("not attempted: the endpoint already refused this account"),
        "{:?}",
        mel.chain[0].detail()
    );
    assert!(!report.failed_agents.contains_key(&AgentName::Melchior));
}

#[cfg(feature = "openai-compat")]
#[tokio::test]
async fn a_real_openai_compatible_402_is_reported_as_account_refused() {
    let (url, _captured, _h) =
        support::mock_server::spawn_capturing(402, r#"{"error":"credits"}"#).await;
    let mk = |model: &str| -> Arc<dyn LlmProvider> {
        Arc::new(
            OpenAiCompatibleProvider::with_dialect(
                &url,
                model,
                None,
                Dialect::MaxTokens,
                DEFAULT_CLIENT_TIMEOUT,
            )
            .unwrap(),
        )
    };
    let magi = MagiBuilder::new(mk("d"))
        .with_agent(AgentName::Melchior, mk("m"), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, mk("b"), Lineage::new("moonshot"))
        .with_agent(AgentName::Caspar, mk("c"), Lineage::new("deepseek"))
        .with_fallback_pool(FallbackPool::builder().build())
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert!(matches!(err, MagiError::AccountRefused { .. }), "{err:?}");
}

/// Delays every completion of `inner` until `gate` hands it a permit. Forwards every identity
/// method of `inner`, the output ceiling included, so wrapping changes only the timing.
struct Gated {
    inner: Arc<ScriptProvider>,
    gate: Arc<Semaphore>,
}

#[async_trait]
impl LlmProvider for Gated {
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        let _p = self.gate.acquire().await;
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
    fn endpoint(&self) -> Option<EndpointId> {
        self.inner.endpoint()
    }
    fn output_ceiling(&self) -> Option<u32> {
        self.inner.output_ceiling()
    }
}

/// Opens `gate` with `permits` permits before every completion of `inner`. Forwards every
/// identity method of `inner`, like [`Gated`].
struct OpensGate {
    inner: Arc<ScriptProvider>,
    gate: Arc<Semaphore>,
    permits: usize,
}

#[async_trait]
impl LlmProvider for OpensGate {
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        self.gate.add_permits(self.permits);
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
    fn endpoint(&self) -> Option<EndpointId> {
        self.inner.endpoint()
    }
    fn output_ceiling(&self) -> Option<u32> {
        self.inner.output_ceiling()
    }
}

/// PARALLEL, and deterministic without timing: the
/// two seats that lose the connection on B wait on a gate that only the refused seat's fallback opens, and that
/// fallback is reached only AFTER the 402 on A was noted for that seat. So the endpoint-down latch can only trip
/// once the refusal is already recorded, whatever the join order. The refused seat then fails on content too
/// (its only candidate answers bad JSON), so it ends without a verdict and its refusal decides the error.
/// The test runs twice: once with the refused seat FIRST in the parallel join order (Melchior) and once LAST
/// (Caspar). Reading the per-seat refusal only at absorb time made the Caspar case return EndpointDown.
/// The opener reports no endpoint on purpose: on A, the pre-attempt skip would hide it from the refused
/// seat, the gate would never open, and the test would end in its timeout instead of a clear failure.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn parallel_closing_error_does_not_depend_on_which_seat_saw_the_refusal() {
    for refused_seat in [AgentName::Melchior, AgentName::Caspar] {
        let gate = Arc::new(Semaphore::new(0));
        let gated = |model: &str| {
            Arc::new(Gated {
                inner: on(B, model, vec![Beh::Network]),
                gate: gate.clone(),
            }) as Arc<dyn LlmProvider>
        };
        let refused = on(A, "r-a", vec![Beh::PaymentRequired]) as Arc<dyn LlmProvider>;
        let opener = Arc::new(OpensGate {
            inner: ScriptProvider::new("pool-opens", vec![Beh::BadJson]),
            gate: gate.clone(),
            permits: 2,
        }) as Arc<dyn LlmProvider>;
        let mut cc = ConsensusConfig::default();
        cc.min_agents = 2;
        let (first_other, second_other) = match refused_seat {
            AgentName::Melchior => (AgentName::Balthasar, AgentName::Caspar),
            _ => (AgentName::Melchior, AgentName::Balthasar),
        };
        let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
            .with_agent(refused_seat, refused, Lineage::new("deepseek"))
            .with_agent(first_other, gated("g1-b"), Lineage::new("alibaba"))
            .with_agent(second_other, gated("g2-b"), Lineage::new("moonshot"))
            .with_fallback_pool(
                FallbackPool::builder()
                    .push(opener, Lineage::new("zhipu"))
                    .max_rotations(1)
                    .build(),
            )
            .with_consensus_config(cc)
            .with_dispatch_mode(DispatchMode::Parallel)
            .build()
            .unwrap();
        let err = tokio::time::timeout(
            Duration::from_secs(10),
            magi.analyze(&Mode::CodeReview, "content"),
        )
        .await
        .expect("the gate opens once the refused seat reaches its fallback")
        .unwrap_err();
        match err {
            MagiError::AccountRefused {
                endpoints,
                lineages,
                succeeded,
                required,
                partial,
                ..
            } => {
                assert_eq!(
                    endpoints,
                    vec!["https://a.example:443".to_string()],
                    "{refused_seat:?}"
                );
                assert_eq!(
                    lineages,
                    vec![Lineage::new("alibaba"), Lineage::new("moonshot")],
                    "{refused_seat:?}"
                );
                assert_eq!((succeeded, required), (0, 2), "{refused_seat:?}");
                assert!(
                    partial.not_dispatched.is_empty(),
                    "parallel dispatches every seat"
                );
            }
            other => panic!("{refused_seat:?}: expected AccountRefused, got {other:?}"),
        }
    }
}

/// Serial and ordered on purpose: Caspar and Balthasar trip the endpoint-down latch first, Melchior's
/// refusal arrives last, and `min_agents = 1` keeps the early quorum cut from firing before it. In parallel the
/// moment the latch is read would depend on task scheduling, and a test that may race is not a test.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn account_refused_outranks_endpoint_down() {
    // Review Focus 5
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 1;
    let order =
        SerialOrder::new([AgentName::Caspar, AgentName::Balthasar, AgentName::Melchior]).unwrap();
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            on(A, "m-a", vec![Beh::PaymentRequired]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            on(B, "b-b", vec![Beh::Network]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(B, "c-b", vec![Beh::Network]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(FallbackPool::builder().build())
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(order))
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert!(matches!(err, MagiError::AccountRefused { .. }), "{err:?}");
}

/// Pins the MID-RUN suppression, not only the closing classification.
/// Serial, default order, `min_agents = 2`. Caspar is refused on A and rotates to `pool-b` (B, Network): one
/// connection lineage. Melchior fails Network on B: the second one, so the endpoint-down latch fires, and with
/// Balthasar still pending the quorum is already unreachable (0 + 1 < 2). That is the moment the mid-run
/// endpoint-down abort would fire; with a refusal recorded it must not, and the closure reports the refusal.
/// Both exits name Balthasar as not dispatched, so the variant is what tells them apart.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn serial_refusal_suppresses_a_mid_run_endpoint_down() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 2;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(B, "m-b", vec![Beh::Network]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let pool_b = on(B, "pool-b", vec![Beh::Network]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_b.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    // `pool_b` is called once: Caspar's
    // `Network` on it condemns lineage `zhipu` run-wide (filter condition 3), so Melchior,
    // after its own `Network` on B, finds no candidate and never calls it. A per-seat rule would give
    // (1, 2, 1, 0).
    assert_eq!(
        (c.calls(), pool_b.calls(), m.calls(), b.calls()),
        (1, 1, 1, 0)
    );
    match result.unwrap_err() {
        // the outranked endpoint-down
        // lineages travel in the error (sorted, as `EndpointDown::lineages`), with the quorum progress.
        MagiError::AccountRefused {
            endpoints,
            lineages,
            succeeded,
            required,
            partial,
            ..
        } => {
            assert_eq!(endpoints, vec!["https://a.example:443".to_string()]);
            assert_eq!(
                lineages,
                vec![Lineage::new("alibaba"), Lineage::new("zhipu")]
            );
            assert_eq!((succeeded, required), (0, 2));
            assert_eq!(
                partial.not_dispatched,
                BTreeSet::from([AgentName::Balthasar])
            );
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

/// Serial, default order, `min_agents = 2`. Caspar is
/// refused on A and recovers on `pool-b` (B), which answers its first call with a verdict and every later call with
/// bad JSON, so whichever seat rotates into it afterwards still fails on content. Melchior and Balthasar fail on
/// content on B and never see A. The quorum falls (1 + 0 < 2) for content reasons only: the error must be
/// `InsufficientAgents`, not an account refusal that would send the operator to top up credits.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn a_recovered_refusal_does_not_name_the_account_when_the_quorum_fails_for_other_reasons() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 2;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(B, "m-b", vec![Beh::BadJson]);
    let b = on(B, "b-b", vec![Beh::BadJson]);
    let pool_b = on(B, "pool-b", vec![Beh::Ok, Beh::BadJson]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_b.clone(), Lineage::new("zhipu"))
                .max_rotations(1)
                .build(),
        )
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    assert_eq!(c.calls(), 1, "Caspar's primary is refused once");
    assert!(pool_b.calls() >= 1, "Caspar recovered on B");
    match result.unwrap_err() {
        MagiError::InsufficientAgents {
            succeeded,
            required,
            partial,
            ..
        } => {
            assert_eq!(
                (succeeded, required),
                (1, 2),
                "Caspar's recovered verdict is the one success"
            );
            assert!(partial.not_dispatched.is_empty(), "{partial:?}");
        }
        other => panic!("expected InsufficientAgents, got {other:?}"),
    }
}

#[tokio::test]
async fn crate_defect_outranks_account_refused() {
    // Review Focus 5
    let magi = MagiBuilder::new(on(A, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            on(A, "m-a", vec![Beh::NoGeneration]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            on(A, "b-a", vec![Beh::PaymentRequired]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(A, "c-a", vec![Beh::PaymentRequired]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(FallbackPool::builder().build())
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert!(matches!(err, MagiError::CrateDefect { .. }), "{err:?}");
}

#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn min_agents_one_with_every_seat_refused_is_account_refused() {
    // Review Focus 4
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 1;
    let magi = MagiBuilder::new(on(A, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            on(A, "m", vec![Beh::Unauthorized]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            on(A, "b", vec![Beh::Unauthorized]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(A, "c", vec![Beh::Unauthorized]),
            Lineage::new("deepseek"),
        )
        .with_consensus_config(cc)
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert!(matches!(err, MagiError::AccountRefused { .. }), "{err:?}");
}

#[tokio::test]
async fn account_refused_is_reported_without_a_fallback_pool() {
    // plain path (no rotation)
    let magi = MagiBuilder::new(on(A, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            on(A, "m", vec![Beh::PaymentRequired]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            on(A, "b", vec![Beh::PaymentRequired]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(A, "c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .build()
        .unwrap();
    match magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err()
    {
        // no endpoint-down latch on the
        // plain path, so nothing was outranked; Caspar's verdict is the one success.
        MagiError::AccountRefused {
            endpoints,
            lineages,
            succeeded,
            required,
            partial,
            ..
        } => {
            assert_eq!(endpoints, vec!["https://a.example:443".to_string()]);
            assert!(lineages.is_empty(), "{lineages:?}");
            assert_eq!((succeeded, required), (1, 2));
            assert!(partial.rotations.is_empty());
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

// Review Focus 1, end to end: a 401/402 crosses RetryProvider unwrapped
// (it is not retryable), so the seat still reads it as an account refusal and the inner provider is called once.
#[tokio::test]
async fn a_refusal_through_retry_provider_is_still_account_refused() {
    let inner = [
        on(A, "m", vec![Beh::PaymentRequired]),
        on(A, "b", vec![Beh::Unauthorized]),
        on(A, "c", vec![Beh::PaymentRequired]),
    ];
    let wrap = |p: &Arc<ScriptProvider>| -> Arc<dyn LlmProvider> {
        Arc::new(RetryProvider::new(p.clone() as Arc<dyn LlmProvider>))
    };
    let magi = MagiBuilder::new(on(A, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            wrap(&inner[0]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            wrap(&inner[1]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, wrap(&inner[2]), Lineage::new("deepseek"))
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert!(
        inner.iter().all(|p| p.calls() == 1),
        "a refusal must not be retried"
    );
    match err {
        MagiError::AccountRefused { endpoints, .. } => {
            assert_eq!(endpoints, vec!["https://a.example:443".to_string()])
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

/// No fallback pool (plain path), serial: Caspar is refused on A; Melchior's primary is also on A, so it
/// must NOT send its request; the quorum (min_agents = 2) is unreachable and Balthasar is never dispatched.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test(start_paused = true)]
async fn serial_later_seat_on_a_refused_endpoint_sends_no_request() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 2;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(A, "m-a", vec![Beh::Ok]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_consensus_config(cc)
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    // counts BEFORE `unwrap_err`: in Red the run succeeds (two verdicts), and an
    // `unwrap_err` first made the test fail on the unwrap instead of on the declared `m.calls()` assertion.
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    assert_eq!(
        (c.calls(), m.calls(), b.calls()),
        (1, 0, 0),
        "the second seat must send zero requests"
    );
    let err = result.unwrap_err();
    match err {
        MagiError::AccountRefused {
            endpoints, partial, ..
        } => {
            assert_eq!(endpoints, vec!["https://a.example:443".to_string()]);
            assert_eq!(
                partial.not_dispatched,
                BTreeSet::from([AgentName::Balthasar])
            );
            assert!(partial.causes[&AgentName::Melchior].contains("already refused this account"));
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

fn serial() -> DispatchMode {
    DispatchMode::Serial(SerialOrder::default())
}

/// Same endpoint: Caspar (first) is refused on A; Melchior (second) is also on A with no candidate off A,
/// so it fails WITHOUT a request; the quorum becomes unreachable and Balthasar is never dispatched.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test]
async fn serial_refusal_skips_a_later_seat_on_the_same_endpoint_and_cuts() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 2;
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(A, "m-a", vec![Beh::Ok]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let pool_a = on(A, "pool-a", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool_a.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_consensus_config(cc)
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert_eq!(
        (c.calls(), m.calls(), b.calls(), pool_a.calls()),
        (1, 0, 0, 0)
    );
    match err {
        MagiError::AccountRefused {
            endpoints, partial, ..
        } => {
            assert_eq!(endpoints, vec!["https://a.example:443".to_string()]);
            assert_eq!(
                partial.not_dispatched,
                BTreeSet::from([AgentName::Balthasar])
            );
            assert_eq!(
                partial.causes.keys().copied().collect::<BTreeSet<_>>(),
                BTreeSet::from([AgentName::Melchior, AgentName::Caspar])
            );
            assert!(partial.causes[&AgentName::Melchior].contains("already refused this account"));
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

/// Another endpoint: the later seats live on another endpoint and are dispatched normally.
// No consensus config: the crate default
// `min_agents` is 2 (`consensus.rs:148`), so two verdicts out of three are a quorum and `unwrap()` holds.
#[tokio::test]
async fn serial_refusal_does_not_touch_a_later_seat_on_another_endpoint() {
    let c = on(A, "c-a", vec![Beh::PaymentRequired]);
    let m = on(B, "m-b", vec![Beh::Ok]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(FallbackPool::builder().build())
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!((m.calls(), b.calls()), (1, 1));
    assert!(report.failed_agents.contains_key(&AgentName::Caspar));
    assert!(report.rotations[&AgentName::Caspar].chain.is_empty());
}

/// Two accounts on ONE host, both refused, end to end: the error names the origin once and no
/// key reaches its text, its debug form or the serialized partial run. Parallel and without a
/// pool, so every seat runs once and the refusals come from the primaries themselves.
#[tokio::test]
async fn two_refused_keys_on_one_host_name_the_origin_once_and_never_a_key() {
    const KEYS: [&str; 2] = ["sk-first-account-key", "sk-second-account-key"];
    let keyed = |model: &str, key: &str| {
        ScriptProvider::with_keyed_endpoint(model, vec![Beh::PaymentRequired], A.0, A.1, A.2, key)
    };
    let magi = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            keyed("m-a", KEYS[0]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            keyed("b-a", KEYS[1]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            on(B, "c-b", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_dispatch_mode(DispatchMode::Parallel)
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    let shown = format!("{err} {err:?}");
    match &err {
        MagiError::AccountRefused {
            endpoints, partial, ..
        } => {
            assert_eq!(endpoints, &vec!["https://a.example:443".to_string()]);
            let serialized = serde_json::to_string(partial.as_ref()).unwrap();
            for key in KEYS {
                assert!(!shown.contains(key), "{shown} leaks {key}");
                assert!(!serialized.contains(key), "{serialized} leaks {key}");
            }
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

/// What a serial run without a quorum looks like from outside, reduced to what both dispatch
/// paths must agree on.
#[derive(Debug, PartialEq)]
struct SkipOutcome {
    /// Requests sent by Caspar, Melchior and Balthasar, in that order.
    calls: (usize, usize, usize),
    /// The error variant, by name.
    variant: &'static str,
    /// The seats never dispatched.
    not_dispatched: BTreeSet<AgentName>,
    /// The seats with a cause.
    failed: BTreeSet<AgentName>,
    /// Whether Melchior's cause says it was not attempted.
    melchior_not_attempted: bool,
}

/// Serial, with the crate's default `min_agents` of 2: Caspar's primary on A answers `first`; Melchior's primary is the
/// model `"big"` on A and would answer; Balthasar is on B. With `pool` the run takes the
/// rotating path, its only candidate also `"big"` on A, so nothing off A can rescue Melchior;
/// without it the run takes the non-rotating path.
async fn skip_outcome(first: Beh, pool: bool) -> SkipOutcome {
    let c = on(A, "big", vec![first]);
    let m = on(A, "big", vec![Beh::Ok]);
    let b = on(B, "b-b", vec![Beh::Ok]);
    let mut builder = MagiBuilder::new(on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_dispatch_mode(serial());
    if pool {
        builder = builder.with_fallback_pool(
            FallbackPool::builder()
                .push(on(A, "big", vec![Beh::Ok]), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        );
    }
    let err = builder
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    let (variant, partial) = match err {
        MagiError::AccountRefused { partial, .. } => ("AccountRefused", partial),
        MagiError::InsufficientAgents { partial, .. } => ("InsufficientAgents", partial),
        other => panic!("unexpected error {other:?}"),
    };
    SkipOutcome {
        calls: (c.calls(), m.calls(), b.calls()),
        variant,
        not_dispatched: partial.not_dispatched.clone(),
        failed: partial.causes.keys().copied().collect(),
        melchior_not_attempted: partial
            .causes
            .get(&AgentName::Melchior)
            .is_some_and(|cause| cause.contains("not attempted")),
    }
}

/// The two dispatch paths keep "this endpoint refused the account" and "this model rejected the
/// request size" in two places: the non-rotating collector and the rotation registry. The same
/// run through both must skip the same seat, send the same requests and end in the same error.
#[tokio::test(start_paused = true)]
async fn both_dispatch_paths_skip_the_same_seats_for_a_refusal_and_a_rejection() {
    for (label, first) in [
        ("402", Beh::PaymentRequired),
        ("context length", Beh::ContextLengthExceeded),
    ] {
        let plain = skip_outcome(first.clone(), false).await;
        let rotating = skip_outcome(first, true).await;
        assert_eq!(plain, rotating, "{label}");
        assert_eq!(plain.calls, (1, 0, 0), "{label}");
        assert!(plain.melchior_not_attempted, "{label}: {plain:?}");
    }
}
