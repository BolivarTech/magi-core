// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! The invalid-key account refusal scenario, `S-AR1`.
//!
//! # The property
//!
//! A trio pointed at the real vendor with a key that cannot be valid
//! ([`RunId::AccountRefusedInvalidKey`]) must end in `MagiError::AccountRefused` naming the
//! endpoint it was configured with, after one request: with every seat required and the seats
//! dispatched serially, the first refusal makes the quorum unreachable and the other two seats
//! are never asked. The evidence is what `analyze()` returned and the per-seat causes the crate
//! wrote, read by variant. It is never the wire: the run does not go through the proxy.
//!
//! # How the verdict row is classified
//!
//! The first case that applies wins.
//!
//! | Case | Row |
//! |------|-----|
//! | the credential-free probe got no answer, or a server error | both rows `OUT_OF_SCOPE`, the class in the verdict row's name |
//! | neither a report nor a typed failure | `SKIP`, the run never happened |
//! | a report | `OBSERVED`: the vendor accepted the key, its choice |
//! | the crate classified its own failure as a crate failure | `FAIL` |
//! | a refusal naming exactly the configured endpoint, two seats unasked | `PASS` |
//! | any other refusal | `FAIL` |
//! | no refusal, yet a cause carries a 401 or 402 | `FAIL`: the crate saw it and did not classify it |
//! | no refusal, the first status in a cause is 5xx | `SKIP` naming the cause |
//! | no refusal, the first status is anything else | `OBSERVED` with the status and cause |
//! | no refusal, no status at all | `SKIP` naming the first cause |
//!
//! A vendor that answers an invalid key with a status other than 401 or 402 is a fact about
//! the vendor, so it is recorded and never turns the gate red.
//!
//! # Why two rows
//!
//! The second row asserts that the key never appears in the rendered error, the causes, the
//! endpoints or the serialised report. That is a property of the crate even when the vendor
//! echoes the key in its own body, because the body never reaches the error text.

use crate::config::RunId;
use crate::runner::{
    http_status_in, Assertion, BackendNeed, ErrorClass, RefusalReading, RunContext, Scenario,
    Source, VendorProbeBlock, DELIBERATELY_INVALID_API_KEY, INVALID_KEY_LINEAGES,
};

/// The verdict row: an invalid key must end the run in an account refusal after one request.
const NAME_INVALID_KEY_REFUSED: &str =
    "an obviously invalid key ends the run in an account refusal that names the vendor, after one request";
/// The leak row: the rejected key must not appear in anything the crate rendered.
const NAME_KEY_NEVER_RENDERED: &str =
    "the rejected key never appears in the rendered error, the per-seat causes or the report";
/// The verdict row's name when the vendor never answered the credential-free probe.
const NAME_VENDOR_PROBE_NO_ANSWER: &str =
    "the vendor did not answer a credential-free probe, so the invalid-key question was not asked";
/// The verdict row's name when the vendor answered the probe with a server error.
const NAME_VENDOR_PROBE_SERVER_ERROR: &str =
    "the vendor answered a credential-free probe with a server error, so the invalid-key question was not asked";

/// Why both rows skip a run that produced neither a report nor a typed failure.
const NEVER_HAPPENED_REASON: &str = "the run never happened";
/// The first status that is a server error.
const SERVER_ERROR_FLOOR: u16 = 500;
/// HTTP 401, which the crate reads as an account refusal.
const STATUS_UNAUTHORIZED: u16 = 401;
/// HTTP 402, which the crate reads as an account refusal.
const STATUS_PAYMENT_REQUIRED: u16 = 402;
/// How many seats the first refusal leaves undispatched: every seat but the one that was asked.
const SEATS_LEFT_UNASKED: usize = INVALID_KEY_LINEAGES.len() - 1;

/// What a typed failure's per-seat causes say about the vendor's status.
///
/// # Parameters
///
/// * `reading` — what the run read off its typed error.
fn first_status_cause(reading: &RefusalReading) -> Option<(&str, u16)> {
    reading
        .causes
        .iter()
        .find_map(|cause| http_status_in(cause).map(|status| (cause.as_str(), status)))
}

/// The verdict row, over a run the vendor was actually asked.
///
/// Classification, first match wins: no evidence at all `SKIP`; a report `OBSERVED` (the vendor
/// accepted the key, its choice); a crate failure `FAIL`; a refusal naming exactly the
/// configured endpoint with every other seat unasked `PASS`; any other refusal `FAIL`; no
/// refusal despite a 401 or 402 in a cause `FAIL`; otherwise the vendor's own answer: a 5xx
/// `SKIP`, any other status `OBSERVED`, no status at all `SKIP`.
///
/// # Parameters
///
/// * `ctx` — what the run produced.
fn verdict_row(ctx: &RunContext<'_>) -> Assertion {
    let name = NAME_INVALID_KEY_REFUSED;
    if ctx.report.is_some() {
        return observed_acceptance();
    }
    let Some(reading) = ctx.account_refusal else {
        return Assertion::skip(name, NEVER_HAPPENED_REASON);
    };
    if ctx.error_class == Some(ErrorClass::CrateFailure) {
        return Assertion {
            name,
            state: crate::outcome::ScenarioState::Fail,
            detail: None,
        };
    }
    if reading.refused {
        let names_the_configured_endpoint =
            reading
                .configured_endpoint
                .as_ref()
                .is_some_and(|configured| {
                    reading.endpoints.len() == 1 && &reading.endpoints[0] == configured
                });
        let held = names_the_configured_endpoint && reading.not_dispatched == SEATS_LEFT_UNASKED;
        return pass_or_fail(name, held);
    }
    if reading.causes.iter().any(|cause| {
        matches!(
            http_status_in(cause),
            Some(STATUS_UNAUTHORIZED | STATUS_PAYMENT_REQUIRED)
        )
    }) {
        return pass_or_fail(name, false);
    }
    match first_status_cause(reading) {
        Some((cause, status)) if status >= SERVER_ERROR_FLOOR => Assertion::skip(
            name,
            format!("the vendor answered the probe and then failed the request: {cause}"),
        ),
        Some((cause, status)) => Assertion {
            name,
            state: crate::outcome::ScenarioState::Observed(format!(
                "the vendor answered {status} to an invalid key: {cause}"
            )),
            detail: None,
        },
        None => Assertion::skip(
            name,
            format!(
                "the request did not reach the vendor: {}",
                reading
                    .causes
                    .first()
                    .map(String::as_str)
                    .or(ctx.error)
                    .unwrap_or("no cause was recorded")
            ),
        ),
    }
}

/// The observation for a vendor that accepted the invalid key and answered.
fn observed_acceptance() -> Assertion {
    Assertion {
        name: NAME_INVALID_KEY_REFUSED,
        state: crate::outcome::ScenarioState::Observed(
            "the vendor accepted an obviously invalid key and answered".to_string(),
        ),
        detail: None,
    }
}

/// `PASS` when `held`, `FAIL` otherwise.
fn pass_or_fail(name: &'static str, held: bool) -> Assertion {
    Assertion {
        name,
        state: if held {
            crate::outcome::ScenarioState::Pass
        } else {
            crate::outcome::ScenarioState::Fail
        },
        detail: None,
    }
}

/// The leak row: the key must appear in none of the rendered error, the per-seat causes, the
/// endpoints or the serialised report. A property of the crate, even if the vendor echoes the
/// key in its own body: that body never reaches the error text.
///
/// # Parameters
///
/// * `ctx` — what the run produced.
fn leak_row(ctx: &RunContext<'_>) -> Assertion {
    let name = NAME_KEY_NEVER_RENDERED;
    if ctx.report.is_none() && ctx.account_refusal.is_none() {
        return Assertion::skip(name, NEVER_HAPPENED_REASON);
    }
    let mut rendered: Vec<String> = ctx.error.map(str::to_string).into_iter().collect();
    if let Some(reading) = ctx.account_refusal {
        rendered.extend(reading.causes.iter().cloned());
        rendered.extend(reading.endpoints.iter().cloned());
    }
    if let Some(report) = ctx.report {
        match serde_json::to_string(report) {
            Ok(json) => rendered.push(json),
            Err(e) => {
                return Assertion::skip(name, format!("the report did not serialise: {e}"));
            }
        }
    }
    pass_or_fail(
        name,
        !rendered
            .iter()
            .any(|text| text.contains(DELIBERATELY_INVALID_API_KEY)),
    )
}

/// `S-AR1`: the verdict row and the leak row, or both out of scope when the vendor never
/// answered the credential-free probe.
///
/// # Parameters
///
/// * `ctx` — what the invalid-key run produced.
fn s_ar1_invalid_key_is_an_account_refusal(ctx: &RunContext<'_>) -> Vec<Assertion> {
    if let Some(block) = ctx.vendor_probe_blocked {
        let verdict_name = match block {
            VendorProbeBlock::NoAnswer(_) => NAME_VENDOR_PROBE_NO_ANSWER,
            VendorProbeBlock::ServerError(_) => NAME_VENDOR_PROBE_SERVER_ERROR,
        };
        return vec![
            Assertion::out_of_scope(verdict_name),
            Assertion::out_of_scope(NAME_KEY_NEVER_RENDERED),
        ];
    }
    vec![verdict_row(ctx), leak_row(ctx)]
}

/// The scenarios this module contributes: `S-AR1` over the invalid-key run.
pub fn ar_scenarios() -> Vec<Scenario> {
    vec![Scenario {
        id: "S-AR1",
        source: Source::Run(RunId::AccountRefusedInvalidKey),
        backend_tag: BackendNeed::Required,
        assert_fn: s_ar1_invalid_key_is_an_account_refusal,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alias::magi_core::reporting::MagiReport;
    use crate::config::RunId;
    use crate::outcome::ScenarioState;
    use crate::runner::{
        ErrorClass, RefusalReading, RunContext, Source, VendorProbeBlock,
        DELIBERATELY_INVALID_API_KEY,
    };

    // The origin the run was configured with. In production it comes from
    // `invalid_key_endpoint`; here any well-formed origin stands in, because the row compares the two, never a
    // hand-written vendor origin.
    const VENDOR: &str = "https://vendor.example:443";

    fn reading(
        refused: bool,
        endpoints: &[&str],
        causes: &[&str],
        not_dispatched: usize,
    ) -> RefusalReading {
        RefusalReading {
            refused,
            endpoints: endpoints.iter().map(|s| s.to_string()).collect(),
            causes: causes.iter().map(|s| s.to_string()).collect(),
            not_dispatched,
            configured_endpoint: Some(VENDOR.to_string()),
        }
    }

    fn ctx<'a>(r: &'a RefusalReading, class: ErrorClass, error: &'a str) -> RunContext<'a> {
        RunContext {
            error: Some(error),
            error_class: Some(class),
            account_refusal: Some(r),
            ..RunContext::blank(RunId::AccountRefusedInvalidKey)
        }
    }

    /// Deserialized from a literal, as `r5.rs` does: `MagiReport` is `#[non_exhaustive]`.
    fn accepted_report() -> MagiReport {
        serde_json::from_str(
            r#"{"agents":[],"consensus":{"consensus":"GO","consensus_verdict":"approve",
                "confidence":0.9,"score":1.0,"agent_count":0,"votes":{},"emitted_side_summary":"",
                "dissent":[],"findings":[],"conditions":[],"recommendations":{}},
                "banner":"","report":"","degraded":false,"failed_agents":{},"rotations":{}}"#,
        )
        .expect("test fixture JSON must deserialize into MagiReport")
    }

    fn observed(state: &ScenarioState) -> &str {
        match state {
            ScenarioState::Observed(text) => text,
            other => panic!("expected OBSERVED, got {other:?}"),
        }
    }

    fn skipped(state: &ScenarioState) -> &str {
        match state {
            ScenarioState::Skip(reason) => reason,
            other => panic!("expected SKIP, got {other:?}"),
        }
    }

    #[test]
    fn the_registry_declares_one_scenario_on_the_invalid_key_run() {
        let scenarios = ar_scenarios();
        assert_eq!(scenarios.len(), 1);
        assert_eq!(scenarios[0].id, "S-AR1");
        assert_eq!(
            scenarios[0].source,
            Source::Run(RunId::AccountRefusedInvalidKey)
        );
        assert_eq!(
            scenarios[0].backend_tag,
            crate::runner::BackendNeed::Required
        );
    }

    #[test]
    fn an_account_refused_that_names_the_vendor_and_cut_the_rest_passes() {
        let r = reading(true, &[VENDOR], &["auth error 401"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "account refused",
        ));
        assert_eq!(rows.len(), 2, "the verdict and the key-leak row: {rows:?}");
        assert_eq!(rows[0].name, NAME_INVALID_KEY_REFUSED);
        assert_eq!(rows[0].state, ScenarioState::Pass, "{:?}", rows[0]);
        assert_eq!(rows[1].name, NAME_KEY_NEVER_RENDERED);
        assert_eq!(rows[1].state, ScenarioState::Pass, "{:?}", rows[1]);
    }

    #[test]
    fn an_account_refused_that_dispatched_more_than_one_seat_fails() {
        // with min_agents = every seat, the early quorum cut leaves exactly two seats undispatched.
        let r = reading(true, &[VENDOR], &["auth error 401", "auth error 401"], 1);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "account refused",
        ));
        assert_eq!(rows[0].state, ScenarioState::Fail, "{:?}", rows[0]);
    }

    #[test]
    fn an_account_refused_naming_another_origin_fails() {
        // A well-formed origin that is not the one the run was configured with.
        let another = VENDOR.replace("vendor.example", "elsewhere.example");
        let r = reading(true, &[another.as_str()], &["auth error 401"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "account refused",
        ));
        assert_eq!(rows[0].state, ScenarioState::Fail, "{:?}", rows[0]);
    }

    // With nothing to compare against, a refusal cannot be credited to the
    // configured endpoint: row 5, never row 4.
    #[test]
    fn an_account_refused_with_no_configured_endpoint_to_compare_fails() {
        let r = RefusalReading {
            configured_endpoint: None,
            ..reading(true, &[VENDOR], &["auth error 401"], 2)
        };
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "account refused",
        ));
        assert_eq!(rows[0].state, ScenarioState::Fail, "{:?}", rows[0]);
    }

    #[test]
    fn a_401_that_did_not_become_account_refused_fails() {
        let r = reading(false, &[], &["auth error 401"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "insufficient agents",
        ));
        assert_eq!(rows[0].state, ScenarioState::Fail, "{:?}", rows[0]);
    }

    #[test]
    fn a_402_that_did_not_become_account_refused_fails() {
        let r = reading(false, &[], &["http error 402"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "insufficient agents",
        ));
        assert_eq!(rows[0].state, ScenarioState::Fail, "{:?}", rows[0]);
    }

    #[test]
    fn a_403_from_the_vendor_is_observed_with_its_status_not_failed() {
        let r = reading(false, &[], &["auth error 403"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "insufficient agents",
        ));
        let text = observed(&rows[0].state);
        assert!(
            text.contains("403") && text.contains("auth error 403"),
            "{text}"
        );
        assert_eq!(rows[1].state, ScenarioState::Pass, "{:?}", rows[1]);
    }

    #[test]
    fn a_429_credit_refusal_from_the_vendor_is_observed_not_failed() {
        // a credit refusal spelled as 429 is the vendor's choice, recorded with its status.
        let r = reading(false, &[], &["http error 429"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "insufficient agents",
        ));
        assert!(observed(&rows[0].state).contains("429"), "{:?}", rows[0]);
    }

    #[test]
    fn a_5xx_from_the_vendor_skips_as_unavailable() {
        let r = reading(false, &[], &["http error 503"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "insufficient agents",
        ));
        assert!(
            skipped(&rows[0].state).contains("http error 503"),
            "{:?}",
            rows[0]
        );
    }

    #[test]
    fn a_cause_without_an_http_status_skips_as_environment() {
        let r = reading(false, &[], &["network error: connection refused"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "insufficient agents",
        ));
        assert!(
            skipped(&rows[0].state).contains("connection refused"),
            "{:?}",
            rows[0]
        );
    }

    #[test]
    fn a_crate_failure_fails_whatever_the_causes_say() {
        let r = reading(false, &[], &["auth error 403"], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::CrateFailure,
            "crate defect",
        ));
        assert_eq!(rows[0].state, ScenarioState::Fail, "{:?}", rows[0]);
    }

    #[test]
    fn a_report_from_an_invalid_key_is_observed_not_passed() {
        let report = accepted_report();
        let c = RunContext {
            report: Some(&report),
            ..RunContext::blank(RunId::AccountRefusedInvalidKey)
        };
        let rows = s_ar1_invalid_key_is_an_account_refusal(&c);
        assert!(
            observed(&rows[0].state).contains("accepted"),
            "{:?}",
            rows[0]
        );
        assert_eq!(rows[1].state, ScenarioState::Pass, "{:?}", rows[1]);
    }

    #[test]
    fn a_run_that_never_happened_skips_both_rows() {
        let rows = s_ar1_invalid_key_is_an_account_refusal(&RunContext::blank(
            RunId::AccountRefusedInvalidKey,
        ));
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(
            rows.iter()
                .all(|row| matches!(row.state, ScenarioState::Skip(_))),
            "{rows:?}"
        );
    }

    #[test]
    fn the_key_appearing_in_the_error_or_a_cause_fails_the_leak_row() {
        let leaked_cause = format!("auth error 401 {DELIBERATELY_INVALID_API_KEY}");
        let r = reading(true, &[VENDOR], &[&leaked_cause], 2);
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &r,
            ErrorClass::Environment,
            "account refused",
        ));
        assert_eq!(
            rows[1].state,
            ScenarioState::Fail,
            "a cause carried the key: {:?}",
            rows[1]
        );

        let clean = reading(true, &[VENDOR], &["auth error 401"], 2);
        let leaked_error = format!("account refused ({DELIBERATELY_INVALID_API_KEY})");
        let rows = s_ar1_invalid_key_is_an_account_refusal(&ctx(
            &clean,
            ErrorClass::Environment,
            &leaked_error,
        ));
        assert_eq!(
            rows[1].state,
            ScenarioState::Fail,
            "the rendered error carried the key: {:?}",
            rows[1]
        );
    }

    // A vendor that did not answer the credential-free
    // probe was never asked: both rows are OUT_OF_SCOPE (exit 0), never SKIP, and the verdict row names the class.
    #[test]
    fn a_vendor_that_did_not_answer_the_probe_is_out_of_scope_on_both_rows() {
        let block = VendorProbeBlock::NoAnswer("connection refused".to_string());
        let c = RunContext {
            error: Some("vendor probe: connection refused"),
            error_class: Some(ErrorClass::Environment),
            vendor_probe_blocked: Some(&block),
            ..RunContext::blank(RunId::AccountRefusedInvalidKey)
        };
        let rows = s_ar1_invalid_key_is_an_account_refusal(&c);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].name, NAME_VENDOR_PROBE_NO_ANSWER);
        assert_eq!(rows[1].name, NAME_KEY_NEVER_RENDERED);
        assert!(
            rows.iter()
                .all(|row| row.state == ScenarioState::OutOfScope),
            "{rows:?}"
        );
    }

    #[test]
    fn a_vendor_probe_server_error_is_out_of_scope_under_its_own_row_name() {
        let block = VendorProbeBlock::ServerError(503);
        let c = RunContext {
            vendor_probe_blocked: Some(&block),
            ..RunContext::blank(RunId::AccountRefusedInvalidKey)
        };
        let rows = s_ar1_invalid_key_is_an_account_refusal(&c);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0].name, NAME_VENDOR_PROBE_SERVER_ERROR);
        assert_eq!(rows[0].state, ScenarioState::OutOfScope, "{:?}", rows[0]);
        assert_eq!(rows[1].state, ScenarioState::OutOfScope, "{:?}", rows[1]);
    }
}
