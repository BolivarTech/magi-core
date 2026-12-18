// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! The invalid-key account refusal scenario, `S-AR1`.

use crate::runner::Scenario;
#[cfg(test)]
use crate::runner::{Assertion, RunContext};

#[cfg(test)]
const NAME_INVALID_KEY_REFUSED: &str =
    "an obviously invalid key ends the run in an account refusal that names the vendor, after one request";
#[cfg(test)]
const NAME_KEY_NEVER_RENDERED: &str =
    "the rejected key never appears in the rendered error, the per-seat causes or the report";
#[cfg(test)]
const NAME_VENDOR_PROBE_NO_ANSWER: &str =
    "the vendor did not answer a credential-free probe, so the invalid-key question was not asked";
#[cfg(test)]
const NAME_VENDOR_PROBE_SERVER_ERROR: &str =
    "the vendor answered a credential-free probe with a server error, so the invalid-key question was not asked";

/// The row `S-AR1` produces.
#[cfg(test)]
fn s_ar1_invalid_key_is_an_account_refusal(_ctx: &RunContext<'_>) -> Vec<Assertion> {
    Vec::new()
}

/// The scenarios this module contributes.
pub fn ar_scenarios() -> Vec<Scenario> {
    Vec::new()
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
                "confidence":0.9,"score":1.0,"agent_count":0,"votes":{},"majority_summary":"",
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
