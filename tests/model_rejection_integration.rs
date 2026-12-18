// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! A context-length rejection excludes that model (on that endpoint) for the rest of the run, without
//! condemning its lineage or its endpoint, on both dispatch paths and in serial.
#![cfg(feature = "test-utils")]

use std::collections::BTreeSet;
use std::sync::Arc;

use magi_core::prelude::*;
use magi_core::rotation::FallbackPool;
use magi_core::test_support::{Beh, ScriptProvider};

const A: (&str, &str, u16) = ("https", "a.example", 443);
const B: (&str, &str, u16) = ("https", "b.example", 443);

fn served_on(ep: (&str, &str, u16), model: &str, script: Vec<Beh>) -> Arc<ScriptProvider> {
    ScriptProvider::with_endpoint(model, script, ep.0, ep.1, ep.2)
}

fn serial() -> DispatchMode {
    DispatchMode::Serial(SerialOrder::default())
} // Caspar, Melchior, Balthasar

/// Caspar's model rejects the size. Caspar rotates, and the lineage is NOT condemned: Caspar
/// itself may rotate to ANOTHER model on the same lineage (declared first). Melchior -- whose primary is the
/// same model on the same endpoint -- never calls it.
#[tokio::test(start_paused = true)]
async fn a_context_rejection_excludes_the_model_and_spares_the_lineage() {
    let c = served_on(A, "big", vec![Beh::ContextLengthExceeded]);
    let m = served_on(A, "big", vec![Beh::Ok]);
    // Declared FIRST, lineage "openai". `claim_next` leaves out only OTHER seats' lineages, so
    // Caspar can claim a candidate on its own lineage unless that lineage was condemned -- which
    // is exactly what this test pins.
    let same_lineage = served_on(B, "openai-alt", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("openai"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("openai-2"))
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(same_lineage.clone(), Lineage::new("openai"))
                .push(
                    served_on(B, "spare-1", vec![Beh::Ok]),
                    Lineage::new("zhipu"),
                )
                .push(
                    served_on(B, "spare-2", vec![Beh::Ok]),
                    Lineage::new("minimax"),
                )
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(c.calls(), 1);
    assert_eq!(
        m.calls(),
        0,
        "the same model on the same endpoint is never called again"
    );
    let kinds = |s: AgentName| {
        report.rotations[&s]
            .chain
            .iter()
            .map(|e| e.kind())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(AgentName::Caspar),
        vec![RotationKind::ContextLengthExceeded]
    );
    assert_eq!(
        report.rotations[&AgentName::Caspar].model_used,
        "openai-alt",
        "the lineage was spared: another model on it is still claimable"
    );
    assert_eq!(
        kinds(AgentName::Melchior),
        vec![RotationKind::ContextLengthExceeded]
    );
    assert_ne!(report.rotations[&AgentName::Melchior].model_used, "big");
    assert!(report.failed_agents.is_empty());
}

/// The same tag on another endpoint stays eligible.
#[tokio::test(start_paused = true)]
async fn the_same_tag_on_another_endpoint_stays_eligible() {
    let c = served_on(A, "big", vec![Beh::ContextLengthExceeded]);
    let big_on_a = served_on(A, "big", vec![Beh::Ok]); // declared FIRST: excluded, must be skipped
    let big_on_b = served_on(B, "big", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(
            AgentName::Melchior,
            served_on(B, "m-b", vec![Beh::Http5xx]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(big_on_a.clone(), Lineage::new("zhipu"))
                // Caspar rotates here (its own `used` already holds the tag "big", condition 4). A seat that
                // SUCCEEDS keeps its active entry (`AgentSlotGuard`), so "google" stays in
                // play and Melchior cannot claim it: big@B is Melchior's only way out .
                .push(served_on(B, "spare", vec![Beh::Ok]), Lineage::new("google"))
                .push(big_on_b.clone(), Lineage::new("minimax"))
                // ONE rotation: if the filter claimed the excluded big@A and the pre-attempt skip had to discard
                // it, the seat would have no rotation left for big@B. That is what makes condition 8 observable
                // next to the skip.
                .max_rotations(1)
                .build(),
        )
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(
        big_on_a.calls(),
        0,
        "the excluded (endpoint, model) is never called"
    );
    let kinds: Vec<_> = report.rotations[&AgentName::Melchior]
        .chain
        .iter()
        .map(|e| e.kind())
        .collect();
    assert_eq!(
        kinds,
        vec![RotationKind::Transport],
        "no hop was spent on the excluded candidate"
    );
    assert_eq!(report.rotations[&AgentName::Caspar].model_used, "spare");
    assert_eq!(report.rotations[&AgentName::Melchior].model_used, "big");
    assert_eq!(
        big_on_b.calls(),
        1,
        "Melchior rotated into the same tag on B"
    );
}

/// A rejection on the corrective retry excludes the model too.
#[tokio::test(start_paused = true)]
async fn a_rejection_on_the_corrective_retry_excludes_the_model() {
    let c = served_on(A, "big", vec![Beh::BadJson, Beh::ContextLengthExceeded]);
    let m = served_on(A, "big", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(
                    served_on(B, "spare-1", vec![Beh::Ok]),
                    Lineage::new("zhipu"),
                )
                .push(
                    served_on(B, "spare-2", vec![Beh::Ok]),
                    Lineage::new("minimax"),
                )
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(c.calls(), 2);
    assert_eq!(m.calls(), 0);
}

/// `max_rotations = 0` turns rotation off, not the skip: a later seat on the excluded model sends nothing.
#[tokio::test(start_paused = true)]
async fn max_rotations_zero_still_skips_an_excluded_primary() {
    let c = served_on(A, "big", vec![Beh::ContextLengthExceeded]);
    let m = served_on(A, "big", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b-b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_fallback_pool(FallbackPool::builder().max_rotations(0).build())
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    assert_eq!(m.calls(), 0);
    let _ = result; // min_agents = 2 by default: Balthasar's verdict alone is not a quorum
}

/// The excluded model on the plain path (no pool): Melchior's primary is the excluded model, so it sends nothing; with
/// min_agents = 2 the quorum is unreachable and Balthasar is never dispatched (early quorum cut).
#[allow(clippy::field_reassign_with_default)]
#[tokio::test(start_paused = true)]
async fn serial_plain_path_skips_a_seat_on_the_excluded_model() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 2;
    let c = served_on(A, "big", vec![Beh::ContextLengthExceeded]);
    let m = served_on(A, "big", vec![Beh::Ok]);
    let b = served_on(B, "b-b", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_consensus_config(cc)
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    assert_eq!((c.calls(), m.calls(), b.calls()), (1, 0, 0));
    match result.unwrap_err() {
        MagiError::InsufficientAgents { partial, .. } => {
            assert_eq!(
                partial.not_dispatched,
                BTreeSet::from([AgentName::Balthasar])
            );
            assert!(
                partial.causes[&AgentName::Melchior].contains("already rejected the request size"),
                "{:?}",
                partial.causes
            );
            assert!(partial.causes[&AgentName::Caspar].contains("context length exceeded"));
        }
        other => panic!("expected InsufficientAgents, got {other:?}"),
    }
}

/// Both pre-attempt skips apply to Balthasar's primary: its model was
/// rejected for size on A (Caspar), and A refused the account (Melchior). The account skip wins, so Balthasar
/// counts as a seat that saw the refusal and the run closes in AccountRefused, although Melchior, who received
/// the 402, recovered on another endpoint. With the model skip first, nobody without a verdict saw the refusal
/// and the run would close in InsufficientAgents.
#[allow(clippy::field_reassign_with_default)]
#[tokio::test(start_paused = true)]
async fn when_both_skips_apply_the_account_skip_wins() {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = 3; // Caspar and Melchior recover; Balthasar's failure alone makes the quorum unreachable
    let c = served_on(A, "big", vec![Beh::ContextLengthExceeded]);
    let m = served_on(A, "n", vec![Beh::PaymentRequired]);
    let b = served_on(A, "big", vec![Beh::Ok]);
    let spare_1 = served_on(B, "spare-1", vec![Beh::Ok]);
    let spare_2 = served_on(B, "spare-2", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_fallback_pool(
            FallbackPool::builder()
                // Caspar claims spare-1 and Melchior spare-2; a seat that succeeds keeps its active entry
                // (`AgentSlotGuard`), so Balthasar has nothing left to claim.
                .push(spare_1.clone(), Lineage::new("zhipu"))
                .push(spare_2.clone(), Lineage::new("minimax"))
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
        (
            c.calls(),
            m.calls(),
            b.calls(),
            spare_1.calls(),
            spare_2.calls()
        ),
        (1, 1, 0, 1, 1)
    );
    match err {
        MagiError::AccountRefused { partial, .. } => {
            let cause = &partial.causes[&AgentName::Balthasar];
            assert!(cause.contains("already refused this account"), "{cause}");
            assert!(
                !cause.contains("already rejected the request size"),
                "{cause}"
            );
        }
        other => panic!("expected AccountRefused, got {other:?}"),
    }
}

/// The 4.2.0 route is kept for every other 400: a plain `Http { 400 }` still condemns the lineage run-wide,
/// so a pool candidate on the same lineage is NOT claimed.
#[tokio::test]
async fn a_plain_400_keeps_the_4_2_0_route() {
    let m = served_on(A, "m", vec![Beh::BadRequest]);
    let same_lineage = served_on(B, "same-lineage", vec![Beh::Ok]);
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m, Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            served_on(B, "c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(same_lineage.clone(), Lineage::new("alibaba"))
                .push(served_on(B, "spare", vec![Beh::Ok]), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(
        report.rotations[&AgentName::Melchior].chain[0].kind(),
        RotationKind::Transport
    );
    assert_eq!(same_lineage.calls(), 0);
}

/// Pieces of the server body `Beh::ContextLengthExceeded` carries that no text this crate writes
/// contains: the token count the server measured and its error type.
const BODY_MARKERS: [&str; 2] = ["213762", "invalid_request_error"];

fn assert_no_body(text: &str) {
    for marker in BODY_MARKERS {
        assert!(!text.contains(marker), "server body leaked: {text}");
    }
}

/// The plain path: the rejected seat's cause names the rejection and never the server body, and
/// neither does the serialized report.
#[tokio::test]
async fn a_context_rejection_body_never_reaches_failed_agents_or_the_serialized_report() {
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            served_on(A, "big", vec![Beh::ContextLengthExceeded]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            served_on(B, "c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let cause = &report.failed_agents[&AgentName::Melchior];
    assert!(
        cause.contains("context length exceeded (http 400)"),
        "{cause}"
    );
    assert_no_body(cause);
    assert_no_body(&serde_json::to_string(&report).unwrap());
}

/// The rotating path: the rotation event's detail names the rejection and never the server body.
#[tokio::test(start_paused = true)]
async fn a_context_rejection_body_never_reaches_a_rotation_detail() {
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            served_on(A, "big", vec![Beh::ContextLengthExceeded]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            served_on(B, "c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(served_on(B, "spare", vec![Beh::Ok]), Lineage::new("zhipu"))
                .max_rotations(1)
                .build(),
        )
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    let event = &report.rotations[&AgentName::Melchior].chain[0];
    assert_eq!(event.kind(), RotationKind::ContextLengthExceeded);
    assert!(
        event
            .detail()
            .contains("context length exceeded (http 400)"),
        "{}",
        event.detail()
    );
    assert_no_body(event.detail());
    assert_no_body(&serde_json::to_string(&report).unwrap());
}

/// A run that falls under `min_agents` (two of three by default, and two seats fail): the
/// partial run's cause, and the error's own text, name the rejection and never the server body.
#[tokio::test]
async fn a_context_rejection_body_never_reaches_the_partial_run_causes() {
    let magi = MagiBuilder::new(served_on(B, "d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            served_on(A, "big", vec![Beh::ContextLengthExceeded]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            served_on(B, "b", vec![Beh::BadRequest]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            served_on(B, "c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .build()
        .unwrap();
    let err = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err();
    assert_no_body(&err.to_string());
    assert_no_body(&format!("{err:?}"));
    match err {
        MagiError::InsufficientAgents { partial, .. } => {
            let cause = &partial.causes[&AgentName::Melchior];
            assert!(
                cause.contains("context length exceeded (http 400)"),
                "{cause}"
            );
            assert_no_body(cause);
        }
        other => panic!("expected InsufficientAgents, got {other:?}"),
    }
}
