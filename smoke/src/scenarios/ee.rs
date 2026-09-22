// Author: Julian Bolivar
// Version: 1.0.0
// Date: 2026-09-21

//! The native-reasoning-control and payload-cut scenarios: `S-EE8`, `S-EE10` and `S-EE6`.
//! (Red: the adjudication is pinned; the scenario functions and the two native runs do
//! not exist yet, so this module does not compile — see the Red commit for why that is
//! the expected shape of this step.)

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use crate::alias::magi_core::error::ProviderError;
    use crate::alias::magi_core::prelude::{AgentName, CompletionRecord};
    use crate::alias::magi_core::provider::{CompletionTelemetry, FinishReason, ReasoningState};
    use crate::alias::magi_core::reporting::MagiReport;
    use crate::outcome::ScenarioState;
    use crate::runner::RunContext;

    fn evidence(reasoning: ReasoningState) -> CompletionEvidence {
        CompletionEvidence {
            cap: 16_384,
            telemetry: CompletionTelemetry::unmeasured()
                .with_finish(FinishReason::Stop)
                .with_completion_tokens(900)
                .with_reasoning(reasoning),
        }
    }

    fn unsupported(chars: Option<usize>) -> ReasoningState {
        ReasoningState::Unsupported {
            backend: "ollama".to_string(),
            chars,
            text: None,
        }
    }

    fn measured(chars: usize) -> ReasoningState {
        ReasoningState::Measured { chars, text: None }
    }

    /// S-EE8 — `Disabled` on a model measured to ignore it (`gpt-oss:120b`).
    #[test]
    fn s_ee8_passes_on_unsupported_observes_a_backend_that_started_honouring_and_fails_on_measured()
    {
        let run = RunId::NativeReasoningDisabled;
        // The crate declared the ignored control: PASS.
        let ev = evidence(unsupported(Some(208)));
        let rows = s_ee8_disabled_on_a_model_that_ignores_it(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(rows[0].state, ScenarioState::Pass),
            "{:?}",
            rows[0].state
        );
        // The backend now honours `think:false`: news about the backend, recorded, never red.
        let ev = evidence(measured(0));
        let rows = s_ee8_disabled_on_a_model_that_ignores_it(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Observed(ref r) if r.contains("honour")),
            "{:?}",
            rows[0].state
        );
        // Reasoning came back under `Disabled` and the crate called it a measurement: R-8 regressed.
        let ev = evidence(measured(208));
        let rows = s_ee8_disabled_on_a_model_that_ignores_it(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Fail),
            "{:?}",
            rows[0].state
        );
        // Nothing measured, or no evidence at all: a skip that says why.
        let ev = evidence(ReasoningState::NotMeasured);
        let rows = s_ee8_disabled_on_a_model_that_ignores_it(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Skip(_)),
            "{:?}",
            rows[0].state
        );
        let rows = s_ee8_disabled_on_a_model_that_ignores_it(&RunContext::blank(run));
        assert!(
            matches!(rows[0].state, ScenarioState::Skip(_)),
            "{:?}",
            rows[0].state
        );
    }

    /// S-EE10 — `Enabled` on a model that reasons only when asked (`gemma4`).
    #[test]
    fn s_ee10_passes_on_a_measured_channel_observes_an_empty_one_and_fails_on_not_measured() {
        let run = RunId::NativeReasoningEnabled;
        let ev = evidence(measured(328));
        let rows = s_ee10_enabled_on_a_model_that_reasons_when_asked(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(rows[0].state, ScenarioState::Pass),
            "{:?}",
            rows[0].state
        );
        // Asked and nothing came: a property of the model, recorded.
        let ev = evidence(unsupported(Some(0)));
        let rows = s_ee10_enabled_on_a_model_that_reasons_when_asked(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Observed(_)),
            "{:?}",
            rows[0].state
        );
        // The native wire ALWAYS measures; `NotMeasured` here is a crate defect.
        let ev = evidence(ReasoningState::NotMeasured);
        let rows = s_ee10_enabled_on_a_model_that_reasons_when_asked(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Fail),
            "{:?}",
            rows[0].state
        );
        let rows = s_ee10_enabled_on_a_model_that_reasons_when_asked(&RunContext::blank(run));
        assert!(
            matches!(rows[0].state, ScenarioState::Skip(_)),
            "{:?}",
            rows[0].state
        );
    }

    /// A report with the two maps S-EE6 reads. The skeleton is deserialized from a literal the
    /// way `e.rs:140` does it (`MagiReport` is `#[non_exhaustive]`); the two maps are NOT
    /// hand-written: they are serialized by the crate itself, so the fixture can never drift
    /// from the shape the crate produces — derive, never transcribe.
    fn report_with(
        completions: &BTreeMap<AgentName, Vec<CompletionRecord>>,
        failed: &BTreeMap<AgentName, String>,
    ) -> MagiReport {
        let json = format!(
            r#"{{
              "agents":[],
              "consensus":{{
                "consensus":"","consensus_verdict":"approve","confidence":1.0,"score":1.0,
                "agent_count":0,"votes":{{}},"majority_summary":"","dissent":[],
                "findings":[],"conditions":[],"recommendations":{{}}
              }},
              "banner":"","report":"","degraded":false,
              "failed_agents":{},
              "completions":{}
            }}"#,
            serde_json::to_string(failed).expect("serializes"),
            serde_json::to_string(completions).expect("serializes"),
        );
        serde_json::from_str(&json).expect("a document the crate itself serialized must parse")
    }

    /// S-EE6 — over `Large62k` with the product defaults: a cut arrives AS a cut, with chars.
    /// `#[tokio::test]` because the timeout text is PRODUCED by the crate — a real
    /// `ProviderError::Timeout` from a provider whose client timeout is shorter than
    /// `testkit::stub_that_is_always_slow()`'s 500 ms delay — never typed by hand: the harness is
    /// an outside crate and the variant is `#[non_exhaustive]`, so it cannot be constructed here.
    #[tokio::test]
    async fn s_ee6_passes_when_a_cut_carries_its_chars_fails_on_a_client_timeout_and_skips_when_nothing_was_cut(
    ) {
        use crate::alias::magi_core::provider::{CompletionConfig, LlmProvider};
        use crate::alias::magi_core::providers::openai_compat::{
            Dialect, OpenAiCompatibleProvider,
        };
        use std::time::Duration;
        let run = RunId::Large62k;
        let cut = CompletionRecord::new("m".to_string(), 32_768)
            .with_finish(FinishReason::Length)
            .with_completion_tokens(32_768)
            .with_reasoning(measured(140_000));
        let report = report_with(
            &BTreeMap::from([(AgentName::Caspar, vec![cut])]),
            &BTreeMap::new(),
        );
        let rows = s_ee6_a_cut_arrives_as_a_cut_never_as_a_client_timeout(&RunContext {
            report: Some(&report),
            ..RunContext::blank(run)
        });
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(rows[0].state, ScenarioState::Pass),
            "{:?}",
            rows[0].state
        );

        // A seat that died with the client timeout: the cut arrived as a Timeout, R-6 regressed.
        // `failed_agents` is `BTreeMap<AgentName, String>` by the crate's design (the report
        // carries prose, not a typed error), so the ONLY channel is the crate's own Display of
        // `ProviderError::Timeout` — obtained from the crate, against a stub that never answers
        // in time, exactly as the orchestrator would string it (`MagiError::Provider` is
        // `#[error(transparent)]`, so the text is the provider error's own).
        let stub = crate::testkit::stub_that_is_always_slow().await;
        let slow = OpenAiCompatibleProvider::with_dialect(
            stub.url(),
            "m",
            None,
            Dialect::MaxTokens,
            Duration::from_millis(50),
        )
        .expect("constructs");
        let err = slow
            .complete("s", "u", &CompletionConfig::default())
            .await
            .expect_err("a 50 ms client against a 500 ms stub times out");
        assert!(
            matches!(err, ProviderError::Timeout { .. }),
            "the stub must produce the crate's Timeout: {err:?}"
        );
        let timeout = err.to_string();
        let report = report_with(
            &BTreeMap::new(),
            &BTreeMap::from([(AgentName::Caspar, timeout)]),
        );
        let rows = s_ee6_a_cut_arrives_as_a_cut_never_as_a_client_timeout(&RunContext {
            report: Some(&report),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Fail),
            "{:?}",
            rows[0].state
        );

        // Nothing reached the cap: nothing to read, said so.
        let report = report_with(&BTreeMap::new(), &BTreeMap::new());
        let rows = s_ee6_a_cut_arrives_as_a_cut_never_as_a_client_timeout(&RunContext {
            report: Some(&report),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(rows[0].state, ScenarioState::Skip(ref r) if r.contains("reached the cap")),
            "{:?}",
            rows[0].state
        );
    }

    #[test]
    fn the_three_scenarios_are_registered_over_their_runs() {
        let sc = ee_scenarios();
        assert_eq!(sc.len(), 3);
        assert_eq!(sc[0].id, "S-EE8");
        assert_eq!(sc[0].source, Source::Run(RunId::NativeReasoningDisabled));
        assert_eq!(sc[1].id, "S-EE10");
        assert_eq!(sc[1].source, Source::Run(RunId::NativeReasoningEnabled));
        assert_eq!(sc[2].id, "S-EE6");
        assert_eq!(sc[2].source, Source::Run(RunId::Large62k));
    }
}
