// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! What a run that fell below its quorum still reports per seat.
//!
//! The `PartialRun` carried by the error holds the same causes, rotations, completion
//! records and extraction failures the report would have carried, so a consumer can
//! render a failed run with the code it already has for a successful one.
#![cfg(feature = "test-utils")]

use std::collections::BTreeSet;
use std::sync::Arc;

use magi_core::prelude::*;
use magi_core::test_support::{Beh, ScriptProvider};

#[allow(clippy::field_reassign_with_default)]
fn consensus(min_agents: usize) -> ConsensusConfig {
    let mut cc = ConsensusConfig::default();
    cc.min_agents = min_agents;
    cc
}

/// Non-rotating: Melchior and Caspar fail, Balthasar succeeds. No pool, so no race between seats.
fn topology(min_agents: usize) -> Magi {
    MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::EmptyCompletion]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("c", vec![Beh::BadJson]),
            Lineage::new("deepseek"),
        )
        .with_consensus_config(consensus(min_agents))
        .build()
        .unwrap()
}

/// Rotating: ONLY Melchior fails (and rotates into a pool candidate that also fails), so which seat
/// claims the candidate is never a scheduling race and the two runs are comparable byte for byte.
/// The quorum is pushed to 3 to make one failure enough to fall below it.
fn rotating_topology(min_agents: usize) -> Magi {
    MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::EmptyCompletion]),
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
        .with_fallback_pool(
            FallbackPool::builder()
                .push(
                    ScriptProvider::new("pool", vec![Beh::Http5xx]),
                    Lineage::new("zhipu"),
                )
                .max_rotations(2)
                .build(),
        )
        .with_consensus_config(consensus(min_agents))
        .build()
        .unwrap()
}

fn partial_of(err: MagiError) -> PartialRun {
    match err {
        // the field is `Box<PartialRun>`.
        MagiError::InsufficientAgents { partial, .. } => *partial,
        other => panic!("expected InsufficientAgents, got {other:?}"),
    }
}

/// magi-rs criterion 1, non-rotating path.
#[tokio::test]
async fn partial_causes_equal_failed_agents_including_the_reasoning_clause() {
    let report = topology(1)
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap();
    let partial = partial_of(
        topology(2)
            .analyze(&Mode::CodeReview, "content")
            .await
            .unwrap_err(),
    );
    assert_eq!(partial.causes, report.failed_agents);
    assert!(
        partial.causes[&AgentName::Melchior]
            .contains("The reasoning channel measured 15409 characters.")
    );
    assert_eq!(partial.completions, report.completions);
    assert_eq!(partial.extraction_failures, report.extraction_failures);
    assert!(partial.rotations.is_empty());
}

/// magi-rs criteria 1 and 2, rotating path.
#[tokio::test]
async fn partial_rotations_carry_the_chain_on_the_rotating_path() {
    let report = rotating_topology(2)
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap();
    let partial = partial_of(
        rotating_topology(3)
            .analyze(&Mode::CodeReview, "content")
            .await
            .unwrap_err(),
    );
    assert_eq!(partial.causes, report.failed_agents);
    // Direct comparison: both sides are `BTreeMap<AgentName, AgentRotation>`, which derives
    // `PartialEq, Eq`.
    assert_eq!(partial.rotations, report.rotations);
    let chain = &partial.rotations[&AgentName::Melchior].chain;
    assert_eq!(chain.len(), 1);
    assert_eq!(chain[0].kind(), RotationKind::EmptyCompletion);
    assert!(partial.causes[&AgentName::Melchior].starts_with("no_fitting_candidate"));
}

#[tokio::test]
async fn partial_causes_never_carry_an_http_body() {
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
            ScriptProvider::new("c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .build()
        .unwrap();
    let partial = partial_of(
        magi.analyze(&Mode::CodeReview, "content")
            .await
            .unwrap_err(),
    );
    for cause in partial.causes.values() {
        assert!(!cause.contains("payment required"), "{cause}");
    }
}

// Empty means "unknown to the engine", never "no seat failed": the engine is handed outputs,
// not a dispatch. The rustdoc of `determine` and of `PartialRun` says so.
#[test]
fn the_consensus_engine_returns_an_empty_partial() {
    let err = ConsensusEngine::new(consensus(2))
        .determine(&[])
        .unwrap_err();
    let p = partial_of(err);
    assert!(
        p.causes.is_empty()
            && p.rotations.is_empty()
            && p.completions.is_empty()
            && p.extraction_failures.is_empty()
            && p.not_dispatched.is_empty()
    );
}

// CrateDefect carries a `partial`; the dispatcher attaches it on the abort path from its
// single attachment site. This pins that the abort path carries the maps too. Serial, no
// pool: Caspar fails first (an ordinary cause), Melchior's generation defect aborts the
// run, Balthasar is never dispatched.
#[tokio::test]
async fn a_crate_defect_carries_the_causes_already_absorbed() {
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("c", vec![Beh::Network]),
            Lineage::new("deepseek"),
        )
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::NoGeneration]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("b", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
        .build()
        .unwrap();
    match magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap_err()
    {
        MagiError::CrateDefect { partial, .. } => {
            assert!(
                partial.causes.contains_key(&AgentName::Caspar),
                "{partial:?}"
            );
            assert_eq!(
                partial.not_dispatched,
                BTreeSet::from([AgentName::Balthasar])
            );
        }
        other => panic!("expected CrateDefect, got {other:?}"),
    }
}
