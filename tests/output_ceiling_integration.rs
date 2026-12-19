// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! A provider that declares an output ceiling receives min(max_tokens, ceiling) on every attempt,
//! on both dispatch paths and through `RetryProvider`, and the report records the value it asked for.
#![cfg(feature = "test-utils")]

use std::sync::Arc;

use magi_core::prelude::*;
use magi_core::provider::{CompletionConfig, RetryProvider};
use magi_core::rotation::FallbackPool;
use magi_core::test_support::{Beh, MockProbe, ScriptProvider};

const MAX: u32 = 65_536;
const CEILING: u32 = 16_384;

fn config_at(max: u32) -> CompletionConfig {
    let mut c = CompletionConfig::default();
    c.max_tokens = max;
    c
}

/// Plain path (no pool): the seat with the ceiling gets 16 384 on BOTH attempts (the
/// corrective retry included), the others get 65 536, and the report records each value.
#[tokio::test]
async fn the_ceiling_caps_both_attempts_on_the_plain_path() {
    let b = ScriptProvider::with_ceiling("b-capped", vec![Beh::BadJson, Beh::Ok], CEILING);
    let m = ScriptProvider::new("m", vec![Beh::Ok]);
    let c = ScriptProvider::new("c", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
        .with_agent(AgentName::Balthasar, b.clone(), Lineage::new("moonshot"))
        .with_agent(AgentName::Caspar, c.clone(), Lineage::new("deepseek"))
        .with_completion_config(config_at(MAX))
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(
        b.seen_caps(),
        vec![CEILING, CEILING],
        "first attempt and corrective retry"
    );
    assert_eq!(m.seen_caps(), vec![MAX]);
    assert_eq!(c.seen_caps(), vec![MAX]);
    let caps: Vec<u32> = report.completions[&AgentName::Balthasar]
        .iter()
        .map(|r| r.cap)
        .collect();
    assert_eq!(caps, vec![CEILING, CEILING]);
    assert!(
        report.completions[&AgentName::Melchior]
            .iter()
            .all(|r| r.cap == MAX)
    );
}

/// Rotating path: the ceiling of a CANDIDATE applies when the seat rotates into it, and the
/// primary that failed kept the run's max_tokens.
#[tokio::test]
async fn the_ceiling_caps_a_rotation_candidate() {
    let m = ScriptProvider::new("m", vec![Beh::Http5xx]);
    // `[BadJson, Ok]`: the candidate's corrective retry must ask for the ceiling too .
    let pool = ScriptProvider::with_ceiling("pool-capped", vec![Beh::BadJson, Beh::Ok], CEILING);
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(AgentName::Melchior, m.clone(), Lineage::new("alibaba"))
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
                .push(pool.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_completion_config(config_at(MAX))
        .build()
        .unwrap();
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(m.seen_caps(), vec![MAX]);
    assert_eq!(pool.seen_caps(), vec![CEILING, CEILING]);
    let caps: Vec<(String, u32)> = report.completions[&AgentName::Melchior]
        .iter()
        .map(|r| (r.model.clone(), r.cap))
        .collect();
    assert_eq!(
        caps,
        vec![
            ("m".to_string(), MAX),
            ("pool-capped".to_string(), CEILING),
            ("pool-capped".to_string(), CEILING),
        ]
    );
}

/// The wrapper forwards the ceiling, so the effective cap survives `RetryProvider`.
#[tokio::test]
async fn the_ceiling_survives_retry_provider() {
    let inner = ScriptProvider::with_ceiling("b-capped", vec![Beh::Ok], CEILING);
    let wrapped: Arc<dyn LlmProvider> =
        Arc::new(RetryProvider::new(inner.clone() as Arc<dyn LlmProvider>));
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(AgentName::Balthasar, wrapped, Lineage::new("moonshot"))
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("c", vec![Beh::Ok]),
            Lineage::new("deepseek"),
        )
        .with_completion_config(config_at(MAX))
        .build()
        .unwrap();
    magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(inner.seen_caps(), vec![CEILING]);
}

/// With no ceiling declared anywhere, every provider receives exactly max_tokens on both
/// dispatch paths -- the request side of the byte-identity guarantee. The report side is the 4.2.0 report golden,
/// re-run in Step 3.
#[tokio::test]
async fn without_a_ceiling_every_attempt_asks_for_max_tokens() {
    let seats = [
        ScriptProvider::new("m", vec![Beh::Ok]),
        ScriptProvider::new("b", vec![Beh::BadJson, Beh::Ok]),
        ScriptProvider::new("c", vec![Beh::Http5xx]),
    ];
    let pool = ScriptProvider::new("pool", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            seats[0].clone(),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            seats[1].clone(),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            seats[2].clone(),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(pool.clone(), Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_completion_config(config_at(MAX))
        .build()
        .unwrap();
    magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    for p in seats.iter().chain(std::iter::once(&pool)) {
        assert!(
            p.seen_caps().iter().all(|&c| c == MAX),
            "{:?}",
            p.seen_caps()
        );
    }
    assert_eq!(
        seats[1].seen_caps().len(),
        2,
        "the corrective retry asked for max_tokens too"
    );
    assert_eq!(
        pool.seen_caps(),
        vec![MAX],
        "the rotation candidate asked for max_tokens too"
    );
}

fn strict_run(strict: bool) -> Magi {
    // Melchior fails and rotates. `tight` is declared FIRST: its measured window covers the input of this run
    // but not input + 16 384. `roomy` covers both.
    let tight = ScriptProvider::new("tight", vec![Beh::Ok]);
    let roomy = ScriptProvider::new("roomy", vec![Beh::Ok]);
    MagiBuilder::new(ScriptProvider::new("d", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("m", vec![Beh::Http5xx]),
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
                .push_with_probe(
                    tight,
                    Lineage::new("zhipu"),
                    MockProbe::with_window("tight", Some(TIGHT_WINDOW)),
                )
                .push_with_probe(
                    roomy,
                    Lineage::new("minimax"),
                    MockProbe::with_window("roomy", Some(200_000)),
                )
                .max_rotations(2)
                .build(),
        )
        .with_strict_context_guard(strict)
        .with_completion_config(config_at(CEILING))
        .build()
        .unwrap()
}

/// Must sit strictly between the `chars/4` estimate of the built "content" prompt (measured: 35) and
/// estimate + CEILING: the input alone fits, input plus the output cap does not.
const TIGHT_WINDOW: usize = 16_384;

#[tokio::test]
async fn the_strict_guard_counts_the_output_cap_end_to_end() {
    let report = strict_run(true)
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap();
    assert_eq!(report.rotations[&AgentName::Melchior].model_used, "roomy");
    let tight = report.pool_eligibility[&AgentName::Melchior]
        .iter()
        .find(|r| r.model == "tight")
        .unwrap();
    assert!(
        tight
            .causes
            .iter()
            .any(|c| matches!(c, IneligibilityCause::WindowBelowInputPlusCap { .. })),
        "{:?}",
        tight.causes
    );
}

#[tokio::test]
async fn without_the_strict_guard_the_tight_window_still_admits() {
    let report = strict_run(false)
        .analyze(&Mode::CodeReview, "content")
        .await
        .unwrap();
    assert_eq!(report.rotations[&AgentName::Melchior].model_used, "tight");
    assert!(
        report.pool_eligibility[&AgentName::Melchior]
            .iter()
            .all(|r| r
                .causes
                .iter()
                .all(|c| !matches!(c, IneligibilityCause::WindowBelowInputPlusCap { .. })))
    );
}
