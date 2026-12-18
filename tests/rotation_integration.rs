// Author: Julian Bolivar
// Version: 4.0.0
// Date: 2026-08-23

//! MS2 rotation integration tests (S2, S4, S6, S7, S10 + W17).
//!
//! Gated on `test-utils` so the file is skipped when the feature is off; the
//! §0.1 gate runs `--all-features` and `run-tests.py` builds with it.
#![cfg(feature = "test-utils")]

use std::sync::Arc;

use magi_core::prelude::*;

#[macro_use]
#[path = "common/in_both_modes.rs"]
mod in_both_modes;
use magi_core::test_support::{
    Beh, ScriptProvider, build_oversized_case_in, build_schema_local_case_in,
    build_trio_with_caspar_in, build_two_5xx_with_local_fallbacks_in,
    build_two_external_failing_no_fallback_in, build_two_failing_with_single_free_fallback_in,
    build_two_network_failing_no_fallback_in, report_run_failed,
};
use magi_core::verdict_markers::ExtractionFailureCause;

/// Wraps a provider in a `RetryProvider` that exhausts INSTANTLY (zero delay,
/// one retry), so retry-then-rotate composition is exercised without slow sleeps.
/// `RetryConfig` is `#[non_exhaustive]`, so an external crate builds it via
/// `default()` + public-field mutation, not a struct literal.
#[allow(clippy::field_reassign_with_default)]
fn retry0(p: Arc<dyn LlmProvider>) -> Arc<dyn LlmProvider> {
    let mut cfg = RetryConfig::default();
    cfg.max_retries = 1;
    cfg.base_delay = std::time::Duration::ZERO;
    Arc::new(RetryProvider::with_config(p, cfg))
}

async fn test_rotates_on_transport_to_next_lineage(mode: DispatchMode) {
    // S2 — Caspar's primary always Network-fails (RetryProvider exhausts) and a
    // fallback lineage is available → rotate; the run is NOT degraded.
    let caspar_primary = retry0(ScriptProvider::new("deepseek", vec![Beh::Network]));
    let fallback_ok = ScriptProvider::new("glm", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback_ok, Lineage::new("zhipu"))
                // Declared AFTER the rotation target, so Caspar still reaches `zhipu`
                // and nothing about the rotation changes. It is here to be INELIGIBLE:
                // Melchior already holds `alibaba`, which is the one cause reachable
                // before any seat has dispatched.
                .push(
                    ScriptProvider::new("dup", vec![Beh::Ok]),
                    Lineage::new("alibaba"),
                )
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();
    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();
    assert!(
        !report.degraded,
        "rotation to fallback should yield a non-degraded run"
    );
    let cas = &report.rotations[&AgentName::Caspar];
    assert_eq!(cas.chain.len(), 1);
    assert_eq!(cas.chain[0].kind(), RotationKind::Transport);
    assert_eq!(*cas.chain[0].to(), Lineage::new("zhipu"));

    // The eligibility snapshot reaches the report from the ROTATING path, which is
    // the only one that can emit a candidate row at all: a pool exists nowhere else.
    //
    // Pinned here rather than beside the clean-run test, which builds a `Magi` with no
    // rotation config and therefore exercises the trivial seeder instead. Without this,
    // replacing the real call with `BTreeMap::new()` left the entire suite green.
    assert_eq!(
        report.pool_eligibility.len(),
        3,
        "every seat is covered, including the two that never rotated: {:?}",
        report.pool_eligibility
    );
    assert!(
        report.pool_eligibility.values().all(|rows| rows.len() == 2),
        "and each seat is measured against every candidate in the pool: {:?}",
        report.pool_eligibility
    );
    // The snapshot is PRE-dispatch, so `zhipu` — held by nobody, measured by nobody,
    // with the guard off — is eligible for all three, INCLUDING the seat that later
    // rotates into it. That is the field's own contract, not a gap.
    assert!(
        report
            .pool_eligibility
            .values()
            .all(|rows| rows[0].causes.is_empty()),
        "the rotation target is eligible for every seat before anyone dispatches"
    );
    // And a cause really does travel: the second candidate carries a lineage Melchior
    // holds, so the other two see it ruled out while Melchior does not — the exclusion
    // counts OTHER seats, never the one being measured.
    assert_eq!(
        report.pool_eligibility[&AgentName::Caspar][1].causes,
        vec![IneligibilityCause::LineageHeldByAnotherMage],
        "a candidate whose lineage another mage holds is reported, with its cause"
    );
    assert!(
        report.pool_eligibility[&AgentName::Melchior][1]
            .causes
            .is_empty(),
        "and the holder itself is not excluded by its own lineage"
    );
}
in_both_modes!(
    test_rotates_on_transport_to_next_lineage,
    test_rotates_on_transport_to_next_lineage
);

async fn test_retry_then_rotate_on_fallback(mode: DispatchMode) {
    // S2 + W17 — Caspar's primary transport-fails (Http 5xx, NON-connection →
    // surfaces immediately) → rotate to fallback A. Fallback A is
    // RetryProvider-wrapped and Network-fails (RETRYABLE → its OWN retry exhausts)
    // → rotate to fallback B (succeeds). Proves the FSM composes with a wrapped
    // fallback and that A's retry actually fired. The primary is 5xx (not Network)
    // so only ONE connection lineage (zhipu) is condemned — below the endpoint-down
    // threshold — isolating the retry-then-rotate property from the abort path
    // (S13 covers 2 distinct connection failures → endpoint-down).
    let caspar_primary = ScriptProvider::new("deepseek", vec![Beh::Http5xx]);
    let fb_a_inner = ScriptProvider::new("glm", vec![Beh::Network]);
    let fb_a = retry0(fb_a_inner.clone());
    let fb_b = ScriptProvider::new("minimax", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fb_a, Lineage::new("zhipu"))
                .push(fb_b, Lineage::new("minimax"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();
    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();
    assert!(!report.degraded);
    let cas = &report.rotations[&AgentName::Caspar];
    assert_eq!(
        cas.chain.len(),
        2,
        "two transport rotations: primary→A, A→B"
    );
    assert_eq!(*cas.chain[0].to(), Lineage::new("zhipu"));
    assert_eq!(*cas.chain[1].to(), Lineage::new("minimax"));
    assert_eq!(
        cas.chain
            .iter()
            .filter(|e| e.kind() == RotationKind::Transport)
            .count(),
        2
    );
    assert!(
        fb_a_inner.calls() >= 2,
        "fallback A's RetryProvider must have retried before rotation"
    );
    assert_eq!(cas.model_used, "minimax");
}
in_both_modes!(
    test_retry_then_rotate_on_fallback,
    test_retry_then_rotate_on_fallback
);

async fn test_schema_fail_is_mage_local_not_run_wide(mode: DispatchMode) {
    // S4 — Caspar schema-fails deepseek then rotates; deepseek is NOT condemned
    // run-wide (schema is mage-local), so it never appears in the transport-hop
    // set derived from telemetry.
    let magi = build_schema_local_case_in(mode);
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert_eq!(
        report.rotations[&AgentName::Caspar].chain[0].kind(),
        RotationKind::Schema
    );
    assert!(!report_run_failed(&report).contains(&Lineage::new("deepseek")));
}
in_both_modes!(
    test_schema_fail_is_mage_local_not_run_wide,
    test_schema_fail_is_mage_local_not_run_wide
);

async fn test_panic_never_rotates(mode: DispatchMode) {
    // S6 — a panicking primary never rotates and surfaces as a failure.
    let caspar = ScriptProvider::new("deepseek", vec![Beh::Panic]);
    let magi = build_trio_with_caspar_in(caspar, vec![("glm", "zhipu")], mode);
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert!(report.rotations[&AgentName::Caspar].chain.is_empty());
    assert!(report.failed_agents.contains_key(&AgentName::Caspar));
}
in_both_modes!(test_panic_never_rotates, test_panic_never_rotates);

async fn test_successful_retry_avoids_rotation(mode: DispatchMode) {
    // S7 — first attempt BadJson, corrective retry Ok → no rotation.
    let caspar = ScriptProvider::new("deepseek", vec![Beh::BadJson, Beh::Ok]);
    let magi = build_trio_with_caspar_in(caspar, vec![("glm", "zhipu")], mode);
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert!(report.rotations[&AgentName::Caspar].chain.is_empty());
    assert_eq!(report.rotations[&AgentName::Caspar].model_used, "deepseek");
    assert!(report.retried_agents.contains(&AgentName::Caspar));
}
in_both_modes!(
    test_successful_retry_avoids_rotation,
    test_successful_retry_avoids_rotation
);

async fn test_short_pool_yields_insufficient_agents_not_collapse(mode: DispatchMode) {
    // S10 (W3) — two mages need to rotate, only ONE free fallback lineage → one
    // reserves it, the other fails with `no_fitting_candidate`; never a duplicated
    // lineage / collapsed ensemble.
    let magi = build_two_failing_with_single_free_fallback_in(mode);
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    match result {
        Err(MagiError::InsufficientAgents { .. }) => {}
        Ok(report) => {
            let losers: Vec<_> = report
                .failed_agents
                .values()
                .filter(|r| r.contains("no_fitting_candidate"))
                .collect();
            assert_eq!(
                losers.len(),
                1,
                "exactly one mage fails to find a free lineage; the other reserved it"
            );
        }
        other => panic!("unexpected: {other:?}"),
    }
}
in_both_modes!(
    test_short_pool_yields_insufficient_agents_not_collapse,
    test_short_pool_yields_insufficient_agents_not_collapse
);

async fn test_two_connection_failures_abort_with_endpoint_down(mode: DispatchMode) {
    // S13 — two DISTINCT lineages Network-fail (connection) with no free fallback
    // → the endpoint-down latch fires → the run aborts pre-consensus.
    let magi = build_two_network_failing_no_fallback_in(mode);
    let result = magi.analyze(&Mode::CodeReview, "content").await;
    assert!(
        matches!(result, Err(MagiError::EndpointDown { .. })),
        "two connection failures must abort pre-consensus, got: {result:?}"
    );
}
in_both_modes!(
    test_two_connection_failures_abort_with_endpoint_down,
    test_two_connection_failures_abort_with_endpoint_down
);

async fn test_report_shows_and_omits_model_rotations_section(mode: DispatchMode) {
    // S15/S16 at the report level — the `## Model Rotations` section appears in
    // the human report ONLY when some agent rotated (byte-identity preserved
    // otherwise, R11).
    let rotated = build_trio_with_caspar_in(
        ScriptProvider::new("deepseek", vec![Beh::BadJson]),
        vec![("glm", "zhipu")],
        mode.clone(),
    );
    let report = rotated.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert!(
        report.report.contains("## Model Rotations"),
        "a rotated run must show the section"
    );

    let clean = build_trio_with_caspar_in(
        ScriptProvider::new("deepseek", vec![Beh::Ok]),
        vec![("glm", "zhipu")],
        mode.clone(),
    );
    let report2 = clean.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert!(
        !report2.report.contains("## Model Rotations"),
        "a no-rotation run must omit the section entirely"
    );
}
in_both_modes!(
    test_report_shows_and_omits_model_rotations_section,
    test_report_shows_and_omits_model_rotations_section
);

async fn test_5xx_condemns_but_does_not_abort_endpoint_down(mode: DispatchMode) {
    // S14 — two lineages Http 5xx (NOT connection) + local fallbacks → NO
    // endpoint-down; the mages rotate and the run proceeds.
    let magi = build_two_5xx_with_local_fallbacks_in(mode);
    let report = magi.analyze(&Mode::CodeReview, "content").await.unwrap();
    assert!(
        report.rotations.values().any(|r| !r.chain.is_empty()),
        "5xx condemns lineages but the run proceeds by rotating"
    );
}
in_both_modes!(
    test_5xx_condemns_but_does_not_abort_endpoint_down,
    test_5xx_condemns_but_does_not_abort_endpoint_down
);

async fn an_external_failure_is_mage_local_and_never_trips_endpoint_down(mode: DispatchMode) {
    // The discriminating pair. `build_two_network_failing_no_fallback` and this builder differ in
    // exactly one thing — the class of the error the two seats report — so the opposite outcomes
    // below are attributable to that and to nothing else.
    //
    // Why it must be mage-local: this crate cannot verify anything a third-party backend says
    // about the lineages the OTHER seats are using, and aborting the whole run on that guess is
    // not recoverable.
    let magi = build_two_external_failing_no_fallback_in(mode);
    let result = magi.analyze(&Mode::CodeReview, "content").await;

    assert!(
        !matches!(result, Err(MagiError::EndpointDown { .. })),
        "the endpoint-down latch must not fire on a third-party failure, got: {result:?}"
    );
    // It still fails — one surviving seat cannot form a consensus — but it fails for the honest
    // reason. The twin returns `EndpointDown` over this identical topology, and the distance
    // between the two errors IS the requirement: one says "your endpoint is gone", the other says
    // "not enough mages answered".
    assert!(
        matches!(result, Err(MagiError::InsufficientAgents { .. })),
        "expected the honest degradation, got: {result:?}"
    );
}
in_both_modes!(
    an_external_failure_is_mage_local_and_never_trips_endpoint_down,
    an_external_failure_is_mage_local_and_never_trips_endpoint_down
);

async fn an_external_failure_rotates_the_seat_and_the_run_completes(mode: DispatchMode) {
    // The recovering half of the same story: with somewhere to rotate to, a seat that fails
    // externally moves to another lineage and the run finishes intact.
    let magi = build_trio_with_caspar_in(
        ScriptProvider::new("deepseek", vec![Beh::External]),
        vec![("glm", "zhipu")],
        mode,
    );
    let report = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .expect("the seat rotates, so the run completes");

    let caspar = &report.rotations[&AgentName::Caspar];
    assert_eq!(caspar.chain.len(), 1, "the seat rotated exactly once");
    assert!(
        caspar.chain[0].detail().contains("external"),
        "the precision rides in `detail`, since `RotationKind` cannot gain a variant in a minor: {:?}",
        caspar.chain[0].detail()
    );
    assert!(!report.degraded, "all three seats produced a verdict");

    // NOT asserted here: that `deepseek` is absent from `report_run_failed`. That helper reads
    // the rotation KIND from telemetry, and an external failure is reported as `Transport`
    // because `RotationKind` is public and not `#[non_exhaustive]` — so telemetry genuinely
    // cannot tell this hop apart from a run-wide one, and a check written against it would be
    // asserting the limitation rather than the behaviour.
    //
    // The mage-local guarantee is verified where it is unambiguous instead: `is_connection`
    // returns false for every `External` shape (unit-tested in `orchestrator`), which is what
    // keeps it out of the run-wide condemned set, and the sibling test above shows the
    // endpoint-down latch staying shut over a topology where its in-crate twin trips it.
}
in_both_modes!(
    an_external_failure_rotates_the_seat_and_the_run_completes,
    an_external_failure_rotates_the_seat_and_the_run_completes
);

async fn an_oversized_response_is_mage_local_and_the_run_completes(mode: DispatchMode) {
    // The consequence chain of `ResponseTooLarge`, asserted rather than inferred from the type.
    // A server that answered too much is not a server that is down: the seat gives up on that
    // lineage, the other two keep theirs, and the run finishes intact.
    let magi = build_oversized_case_in(mode);
    let report = magi
        .analyze(&Mode::CodeReview, "content")
        .await
        .expect("an oversized body must not abort the run");

    let caspar = &report.rotations[&AgentName::Caspar];
    assert_eq!(caspar.chain.len(), 1, "the seat rotated exactly once");
    assert!(
        caspar.chain[0].detail().contains("exceeded"),
        "the cause rides in `detail`, since `RotationKind` cannot gain a variant in a minor: {:?}",
        caspar.chain[0].detail()
    );
    assert!(!report.degraded, "all three seats produced a verdict");

    // The mage-local half, asserted rather than left to the test's name: the OTHER two seats never
    // rotated, so the failure stayed with the seat that saw it. Without this the name promised
    // more than the body checked.
    for seat in [AgentName::Melchior, AgentName::Balthasar] {
        let other = &report.rotations[&seat];
        assert!(
            other.chain.is_empty(),
            "{seat:?} must be untouched by another seat's oversized response: {:?}",
            other.chain
        );
        assert_eq!(
            other.model_used, other.model_configured,
            "{seat:?} kept the model it was configured with"
        );
    }
}
in_both_modes!(
    an_oversized_response_is_mage_local_and_the_run_completes,
    an_oversized_response_is_mage_local_and_the_run_completes
);

/// A seat that rotated leaves one entry PER MODEL — records, not counters.
///
/// With rotation, *which* model was cut is the question that decides what leaves
/// the pool, and a count erases exactly that attribution. This is also the half of
/// `21-ter` that the corrective-retry test cannot cover: there the two entries share
/// a model, here they must differ.
async fn a_seat_that_rotated_leaves_one_entry_per_model(mode: DispatchMode) {
    let caspar_primary = retry0(ScriptProvider::new("deepseek", vec![Beh::Network]));
    let fallback_ok = ScriptProvider::new("glm", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback_ok, Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();
    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();

    assert!(!report.degraded, "the rotation recovered the seat");
    let models: Vec<&str> = report.completions[&AgentName::Caspar]
        .iter()
        .map(|r| r.model.as_str())
        .collect();
    assert_eq!(
        models,
        vec!["deepseek", "glm"],
        "one entry per model, in the order the seat tried them"
    );
    // The seat that never rotated still records its single completion: recording
    // only the interesting seats is the same blindness one level up.
    assert_eq!(report.completions[&AgentName::Melchior].len(), 1);
}
in_both_modes!(
    a_seat_that_rotated_leaves_one_entry_per_model,
    a_seat_that_rotated_leaves_one_entry_per_model
);

/// AC5 — a NO-REGRESSION, not a new property: `3.0.0`'s sentinel already handles truncated
/// content, and this milestone must not disturb it.
///
/// A cut BEFORE the closing marker is `Unterminated`; inside the JSON it is `InvalidJson`;
/// after the closing marker only trailing prose is lost. **The report that motivated this
/// milestone was WRONG in believing this was still open** — its "symptom 3" asked for telemetry
/// on a truncated-but-parseable verdict being accepted as complete, and that case is not
/// reachable through the marker path.
///
/// What this pins is the half that could plausibly break here: the classification must stay
/// **mage-local**, so the seat rotates and the lineage stays available to the other two. A
/// milestone that moved `Unterminated` onto the transport path would take a healthy lineage away
/// from two seats over one seat's cut output.
async fn truncated_content_still_lands_on_the_mage_local_path_via_unterminated(mode: DispatchMode) {
    // Caspar's primary emits an OPEN marker and a body with no close: the signature of a
    // response cut off mid-flight. Its fallback answers properly, so the seat recovers and the
    // run is not degraded — which is what makes the lineage claim observable.
    let caspar_primary = ScriptProvider::new("deepseek", vec![Beh::Truncated]);
    let fallback_ok = ScriptProvider::new("glm", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback_ok, Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();
    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();

    // The cause is still `Unterminated`, and still attributed to the model that produced it.
    let failures = &report.extraction_failures[&AgentName::Caspar];
    assert!(
        failures
            .iter()
            .any(|f| f.cause == ExtractionFailureCause::Unterminated),
        "the 3.0.0 sentinel must still name a cut block as Unterminated: {failures:?}"
    );

    // MAGE-LOCAL, exactly as in 3.2.0: the two seats that did not see the cut are untouched and
    // still produced verdicts, so the run is whole.
    assert!(
        !report.degraded,
        "a cut on one seat must not degrade a run the other two completed"
    );
    assert_eq!(report.agents.len(), 3);
    // And the seat itself recovered by rotating, which is what mage-local condemnation buys.
    assert_eq!(report.rotations[&AgentName::Caspar].chain.len(), 1);
    assert_eq!(
        report.rotations[&AgentName::Caspar].chain[0].kind(),
        RotationKind::Schema,
        "a cut block is a CONTENT failure, never a transport one"
    );
}
in_both_modes!(
    truncated_content_still_lands_on_the_mage_local_path_via_unterminated,
    truncated_content_still_lands_on_the_mage_local_path_via_unterminated
);

/// B-5 — a defect of OUR OWN aborts the run and is named as such.
///
/// The argument is a cost already paid: in `magi-claude` a bug in Caspar masqueraded as a
/// provider error and took a long time to identify as local. `failed_agents` is where model
/// failures land EVERY DAY, so a defect of ours filed there is invisible in the noise of the
/// normal and the operator goes to look at the model.
/// The SAME abort, on the configuration that has no fallback pool at all.
///
/// # Why this is its own test rather than a variation
///
/// The sibling below declares a pool, so it exercises the ROTATING dispatcher. The default
/// configuration -- no pool -- runs a different path, and that path did not abort at all: it
/// degraded the seat to 2/3 while the rustdoc and the migration guide both said the run ends.
/// Review found it; nothing in the suite did, because the only test of this behaviour happened
/// to declare a pool.
///
/// A defect of this crate reaching a consumer as "one agent failed" is precisely the disguise
/// the whole milestone exists to remove, so the path without a guard is the one that mattered.
async fn a_defect_of_our_own_aborts_the_run_without_any_fallback_pool(mode: DispatchMode) {
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("deepseek", vec![Beh::NoGeneration]),
            Lineage::new("deepseek"),
        )
        // NO `with_fallback_pool`: this is the default configuration.
        .with_dispatch_mode(mode)
        .build()
        .unwrap();

    let err = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .expect_err("a defect of ours invalidates the run on every path, pool or not");

    let MagiError::CrateDefect {
        agent,
        joined_before_abort,
        observation,
        ..
    } = &err
    else {
        panic!("the category must be legible on this path too, not just when a pool exists: {err}");
    };

    assert_eq!(*agent, AgentName::Caspar, "the seat that hit it travels");
    assert!(
        observation.contains("no generation"),
        "the OBSERVATION is what was measured: {observation}"
    );
    // The seat that hit it is excluded -- it already travels as `agent`, and counting it twice
    // would make the field disagree with its own documentation.
    assert!(
        !joined_before_abort.contains(&AgentName::Caspar),
        "the defective seat must not appear among the joined ones: {joined_before_abort:?}"
    );
}
in_both_modes!(
    a_defect_of_our_own_aborts_the_run_without_any_fallback_pool,
    a_defect_of_our_own_aborts_the_run_without_any_fallback_pool
);

async fn a_defect_of_our_own_aborts_the_run_and_is_named_as_such(mode: DispatchMode) {
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("deepseek", vec![Beh::NoGeneration]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(
                    ScriptProvider::new("glm", vec![Beh::Ok]),
                    Lineage::new("zhipu"),
                )
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();

    let err = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .expect_err("a defect of ours invalidates the run; it does not degrade it");

    assert!(
        matches!(err, MagiError::CrateDefect { .. }),
        "the category has to be legible, or the bug hides in the noise of ordinary model \
         failures: {err}"
    );
    // And the abort is not a mystery: the message carries what was OBSERVED, and separately the
    // hypothesis, so a reader can tell a measurement from an inference drawn from one case.
    let rendered = err.to_string();
    assert!(rendered.contains("no generation"));
    assert!(rendered.contains("magi-core"));
}
in_both_modes!(
    a_defect_of_our_own_aborts_the_run_and_is_named_as_such,
    a_defect_of_our_own_aborts_the_run_and_is_named_as_such
);

/// It must not rotate, and the reason is structural rather than a policy choice: rotating would
/// reproduce OUR OWN bad request against every seat in turn, spending the whole chain to arrive
/// at the same place.
async fn a_crate_defect_does_not_rotate_because_rotating_reproduces_it(mode: DispatchMode) {
    let fallback = ScriptProvider::new("glm", vec![Beh::Ok]);
    let watch = Arc::clone(&fallback);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("deepseek", vec![Beh::NoGeneration]),
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback, Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();

    let _ = magi.analyze(&Mode::CodeReview, "content long enough").await;

    assert_eq!(
        watch.calls(),
        0,
        "the fallback must never have been asked: rotating reproduces our own request"
    );
}
in_both_modes!(
    a_crate_defect_does_not_rotate_because_rotating_reproduces_it,
    a_crate_defect_does_not_rotate_because_rotating_reproduces_it
);

/// D-2 — an oversized body reports its OWN kind, with no behaviour change.
///
/// It was already mage-local: it inserts into `state.failed_lineages` and never calls
/// `register_transport_failure`. What it could not do was SAY so, because `RotationKind` was
/// public and not `#[non_exhaustive]`, making a new variant a SemVer break — so the precision
/// rode in the `detail` text instead. For this case the major is a pure telemetry rename.
async fn an_oversized_body_reports_its_own_kind_with_no_behaviour_change(mode: DispatchMode) {
    let caspar_primary = ScriptProvider::new("deepseek", vec![Beh::Oversized]);
    let fallback_ok = ScriptProvider::new("glm", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback_ok, Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();
    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();

    let hop = &report.rotations[&AgentName::Caspar].chain[0];
    assert_eq!(hop.kind(), RotationKind::OversizedResponse);
    assert!(hop.kind().is_mage_local());

    // The no-behaviour-change half, ASSERTED rather than merely claimed: the other two seats
    // joined, so the lineage was never taken away from them.
    assert!(!report.degraded);
    assert_eq!(report.agents.len(), 3);
    // And the prefix that carried the precision while the enum was frozen is gone: with the
    // right type it is duplicated information that can contradict the type.
    assert!(!hop.detail().starts_with("mage-local:"));
}
in_both_modes!(
    an_oversized_body_reports_its_own_kind_with_no_behaviour_change,
    an_oversized_body_reports_its_own_kind_with_no_behaviour_change
);

/// The mirror of the above for a failure reported by a provider implemented outside this crate.
async fn an_external_failure_reports_its_own_kind_with_no_behaviour_change(mode: DispatchMode) {
    let caspar_primary = ScriptProvider::new("deepseek", vec![Beh::External]);
    let fallback_ok = ScriptProvider::new("glm", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback_ok, Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();
    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();

    let hop = &report.rotations[&AgentName::Caspar].chain[0];
    assert_eq!(hop.kind(), RotationKind::ExternalFailure);
    assert!(hop.kind().is_mage_local());
    assert!(!report.degraded);
    assert!(!hop.detail().starts_with("mage-local:"));
}
in_both_modes!(
    an_external_failure_reports_its_own_kind_with_no_behaviour_change,
    an_external_failure_reports_its_own_kind_with_no_behaviour_change
);

/// The abort must not depend on a rotation pool the spec never scoped it to.
///
/// Found by review: `latch_crate_defect` lived only on the rotating dispatch path, so for
/// `MagiBuilder::new(provider)` with no `with_fallback_pool` — the simplest supported setup, and
/// the one most consumers start from — a defect of ours took the generic provider-error arm,
/// landed in `failed_agents` as a string, and degraded the run to 2/3.
///
/// That is precisely the outcome B-5 exists to prevent, and both the variant's rustdoc and the
/// migration guide claimed otherwise. The milestone's own integration test missed it because it
/// declared a pool and therefore took the rotating path.
async fn a_crate_defect_aborts_even_with_no_fallback_pool_declared(mode: DispatchMode) {
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            ScriptProvider::new("deepseek", vec![Beh::NoGeneration]),
            Lineage::new("deepseek"),
        )
        // NO `with_fallback_pool`: this is the whole point of the test.
        .with_dispatch_mode(mode)
        .build()
        .unwrap();

    let err = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .expect_err("a defect of ours invalidates the run whether or not a pool was declared");

    // And the seats it names are the ones that ANSWERED, never itself: `agent` already carries
    // the defective seat, and counting it twice would make the field disagree with its own
    // documentation. Asserted here because the first version of this test matched only the
    // variant, which left the two dispatch paths free to build the set differently — and they
    // did.
    match err {
        MagiError::CrateDefect {
            agent,
            joined_before_abort,
            ..
        } => {
            assert_eq!(agent, AgentName::Caspar);
            assert!(
                !joined_before_abort.contains(&AgentName::Caspar),
                "the seat that hit it is not one of the seats that joined: {joined_before_abort:?}"
            );
        }
        other => panic!("without a pool the defect used to degrade instead of aborting: {other}"),
    }
}
in_both_modes!(
    a_crate_defect_aborts_even_with_no_fallback_pool_declared,
    a_crate_defect_aborts_even_with_no_fallback_pool_declared
);

/// S4 — the two telemetry maps are DISJOINT, observed where the orchestrator fills both.
///
/// The property: a completion cut at the output budget that nonetheless produced a valid
/// verdict belongs in `completions` and NOT in `extraction_failures`. Putting it in the latter
/// would assert a failure that did not happen, and a consumer counting that list to decide
/// whether a run is usable would start seeing failures where extraction went perfectly.
///
/// It lives here, at the integration level, because the earlier unit version inserted a record
/// into one map by hand and then asserted the other was empty -- which is what
/// `report_with_no_telemetry()` guarantees by construction. It asserted its own fixture.
async fn a_verdict_cut_at_the_ceiling_is_recorded_without_inventing_an_extraction_failure(
    mode: DispatchMode,
) {
    let magi =
        MagiBuilder::new(ScriptProvider::new("m", vec![Beh::OkAtTheCap]) as Arc<dyn LlmProvider>)
            .with_agent(
                AgentName::Melchior,
                ScriptProvider::new("m", vec![Beh::OkAtTheCap]),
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
                Lineage::new("zhipu"),
            )
            .with_dispatch_mode(mode)
            .build()
            .unwrap();

    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();

    // The cut happened and is on the record, with the model that hit it.
    let cut = &report.completions[&AgentName::Melchior];
    assert_eq!(cut.len(), 1, "one attempt, one record");
    assert_eq!(cut[0].finish, Some(FinishReason::Length));
    assert_eq!(cut[0].model, "m");

    // And extraction SUCCEEDED, so no agent carries a failure -- the disjointness itself.
    //
    // Asserted PER AGENT, not on the map: `extraction_failures` is pre-seeded with an empty
    // list for every seat, because it is a certificate -- an empty list means "we looked and
    // there were none", which an absent key could not say. So `map.is_empty()` is false on
    // every real report, and a test asserting it would only ever pass against a hand-built
    // fixture. That is exactly what the unit test this one replaces was doing.
    assert!(
        report
            .extraction_failures
            .values()
            .all(|failures| failures.is_empty()),
        "a cut that still produced a valid verdict is not an extraction failure: {:?}",
        report.extraction_failures
    );
    assert!(
        !report.degraded,
        "the verdict was valid, so nothing degraded"
    );

    // The success path copies its telemetry too, and differently -- which is what makes the
    // assertion above about the CUT rather than about every record looking alike.
    let clean = &report.completions[&AgentName::Caspar];
    assert_eq!(clean[0].finish, Some(FinishReason::Stop));
}
in_both_modes!(
    a_verdict_cut_at_the_ceiling_is_recorded_without_inventing_an_extraction_failure,
    a_verdict_cut_at_the_ceiling_is_recorded_without_inventing_an_extraction_failure
);

/// The milestone's CENTRAL diagnosis reaches the report, observed end to end.
///
/// A budget-exhausted completion is an `Err`, and an error can perfectly well leave no trace:
/// `NoGeneration` deliberately records nothing, because that path aborts the run and a record
/// would die in a local `Vec`. `EmptyCompletion` must be the opposite — the seat rotates, the
/// run produces a report, and the burned budget has to be IN it. Without this the whole axis
/// diagnoses a failure the operator still cannot see.
async fn an_empty_completion_leaves_its_measurement_in_the_report(mode: DispatchMode) {
    let caspar_primary = retry0(ScriptProvider::new("deepseek", vec![Beh::EmptyCompletion]));
    let fallback_ok = ScriptProvider::new("glm", vec![Beh::Ok]);
    let magi = MagiBuilder::new(ScriptProvider::new("m", vec![Beh::Ok]) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            ScriptProvider::new("q", vec![Beh::Ok]),
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            ScriptProvider::new("k", vec![Beh::Ok]),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar_primary, Lineage::new("deepseek"))
        .with_fallback_pool(
            FallbackPool::builder()
                .push(fallback_ok, Lineage::new("zhipu"))
                .max_rotations(2)
                .build(),
        )
        .with_dispatch_mode(mode)
        .build()
        .unwrap();

    let report = magi
        .analyze(&Mode::CodeReview, "content long enough")
        .await
        .unwrap();

    let cas = &report.completions[&AgentName::Caspar];
    let cut = cas
        .iter()
        .find(|r| r.model == "deepseek")
        .expect("the model that came back empty must have left a record");

    assert_eq!(
        cut.finish,
        Some(FinishReason::Length),
        "the record must name the budget as what ended it"
    );
    assert!(
        matches!(cut.reasoning, ReasoningState::Measured { chars, .. } if chars > 0),
        "the reasoning it burned is the number that explains the cut: {:?}",
        cut.reasoning
    );
    // And the consequence that this release changed: mage-local, so the seat rotated and the
    // run is whole.
    assert!(!report.degraded);
    assert_eq!(report.rotations[&AgentName::Caspar].chain.len(), 1);
}
in_both_modes!(
    an_empty_completion_leaves_its_measurement_in_the_report,
    an_empty_completion_leaves_its_measurement_in_the_report
);
