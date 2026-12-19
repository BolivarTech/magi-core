// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! The native-reasoning-control and payload-cut scenarios: `S-EE8`, `S-EE10` and `S-EE6`.
//!
//! # The property, and why these need a run, not a unit test
//!
//! `ReasoningControl` asks the backend to include or suppress a reasoning channel, but whether
//! the backend honours the request is a property of the wire and the model, not of the crate's
//! internal resolution table. `S-EE8` and `S-EE10` record what the native Ollama wire actually
//! does with `think:false` and `think:true` on two models measured to behave differently, and
//! `S-EE6` reads a real ~62k-token payload to confirm that a length cut is reported as a cut
//! with its reasoning characters, never as a client timeout.
//!
//! # Three runs, one assertion each
//!
//! `S-EE8` runs `Disabled` against a model known to ignore the flag. If the crate reports the
//! ignored control as `Unsupported`, the row passes: the crate is not falsely calling it a
//! measurement. If the backend has started honouring the flag, the row records the news about
//! the backend; if reasoning still comes back, the row is red because the crate called it a
//! measurement under `Disabled`.
//!
//! `S-EE10` runs `Enabled` against a model that reasons only when asked. A positive character
//! count is a pass; an unsupported channel is an observation about the model; a measured
//! zero or `NotMeasured` is red because the native wire should have measured the channel.
//!
//! `S-EE6` reads the shared `Large62k` run rather than a completion of its own. A seat that
//! dies with the client timeout is red: the cut arrived as a `Timeout` instead of an
//! `EmptyCompletion`. A length cut that carries its reasoning characters passes; a length cut
//! that lost its measurement is red; no length cut at all skips, because there is no cut to
//! read. That skip is the expected reading and it is declared as such: no reasoner measured
//! against this payload and the default cap reaches the cap within the client timeout, so the
//! row names that cause instead of looking like a gap.

use crate::alias::magi_core::provider::{FinishReason, ReasoningState};
use crate::alias::magi_core::reporting::MagiReport;
use crate::config::RunId;
use crate::outcome::ScenarioState;
use crate::runner::{
    assert_that, Assertion, BackendNeed, CompletionEvidence, RunContext, Scenario, Source,
};

const NAME_DISABLED_ON_IGNORING_MODEL: &str =
    "`Disabled` on a model that ignores it is declared `Unsupported`, not measured";
const NAME_ENABLED_ON_REASONING_MODEL: &str =
    "`Enabled` on a model that reasons only when asked produces a measured channel";
const NAME_CUT_ARRIVES_AS_CUT: &str =
    "a cut on the large payload arrives as `Length` with its reasoning characters, never as a \
     client timeout";

/// The skip reason for a run that produced neither evidence nor an error.
const NEVER_HAPPENED: &str = "the run never happened";

/// The skip reason for `S-EE6` when no attempt on the large payload reached the cap.
///
/// The skip is declared, not a coverage gap: reasoners measured against the real Caspar
/// prompt, the harness's ~62k payload and the default 32 768-token cap all closed their
/// answer before the cap, so no measured model produces the cut this row reads.
const NO_CUT_DECLARED_SKIP: &str = "no attempt reached the cap, so there is no cut to read; \
     declared: no measured reasoner reaches the cap within the client timeout";

/// `S-EE8` — `Disabled` on `gpt-oss:120b-cloud`, a model measured to ignore `think:false`.
///
/// One row. Pass when the crate declares the ignored control as `Unsupported`; observed when
/// the backend has started honouring the flag; red when reasoning comes back and the crate
/// calls it a measurement; skipped when nothing was measured or the run never happened.
fn s_ee8_disabled_on_a_model_that_ignores_it(ctx: &RunContext<'_>) -> Vec<Assertion> {
    let evidence = match completion_or_skip(ctx, NAME_DISABLED_ON_IGNORING_MODEL) {
        Ok(e) => e,
        Err(skip) => return vec![skip],
    };

    let row = match &evidence.telemetry.reasoning {
        ReasoningState::Unsupported { .. } => assert_that(NAME_DISABLED_ON_IGNORING_MODEL, true),
        ReasoningState::Measured { chars: 0, .. } => Assertion {
            name: NAME_DISABLED_ON_IGNORING_MODEL,
            state: ScenarioState::Observed(
                "the backend now honours `think:false`: reasoning measured as zero characters \
                 under `Disabled`, which is news about the backend"
                    .to_string(),
            ),
            detail: None,
        },
        ReasoningState::Measured { .. } => assert_that(NAME_DISABLED_ON_IGNORING_MODEL, false),
        ReasoningState::NotMeasured => Assertion::skip(
            NAME_DISABLED_ON_IGNORING_MODEL,
            "nothing was measured about the reasoning channel",
        ),
        _ => Assertion::skip(
            NAME_DISABLED_ON_IGNORING_MODEL,
            "an unrecognised reasoning state was reported",
        ),
    };

    vec![row]
}

/// `S-EE10` — `Enabled` on `gemma4:cloud`, a model that reasons only when asked.
///
/// One row. Pass when the forced channel comes back with a positive character count; observed
/// when the backend reports it as unsupported; red on a measured zero or on `NotMeasured`,
/// because the native wire always measures; skipped when the run never happened or an
/// unrecognised state appears.
fn s_ee10_enabled_on_a_model_that_reasons_when_asked(ctx: &RunContext<'_>) -> Vec<Assertion> {
    let evidence = match completion_or_skip(ctx, NAME_ENABLED_ON_REASONING_MODEL) {
        Ok(e) => e,
        Err(skip) => return vec![skip],
    };

    let row = match &evidence.telemetry.reasoning {
        ReasoningState::Measured { chars, .. } if *chars > 0 => {
            assert_that(NAME_ENABLED_ON_REASONING_MODEL, true)
        }
        ReasoningState::Unsupported { chars, .. } => Assertion {
            name: NAME_ENABLED_ON_REASONING_MODEL,
            state: ScenarioState::Observed(format!(
                "the backend reported `Enabled` reasoning as unsupported{} — asked and nothing came",
                match chars {
                    Some(n) => format!(" with {n} characters"),
                    None => String::new(),
                }
            )), detail: None,
        },
        ReasoningState::Measured { chars: 0, .. } => {
            assert_that(NAME_ENABLED_ON_REASONING_MODEL, false)
        }
        ReasoningState::NotMeasured => assert_that(NAME_ENABLED_ON_REASONING_MODEL, false),
        _ => Assertion::skip(
            NAME_ENABLED_ON_REASONING_MODEL,
            "an unrecognised reasoning state was reported",
        ),
    };

    vec![row]
}

/// `S-EE6` — over the ~62k payload, a cut must arrive as a cut, with its characters.
///
/// One row. Red when any seat died on the client timeout, red when a length cut lost its
/// measurement, pass when a length cut carries its measurement, and skipped with the declared
/// cause ([`NO_CUT_DECLARED_SKIP`]) when no seat reached the cap.
fn s_ee6_a_cut_arrives_as_a_cut_never_as_a_client_timeout(ctx: &RunContext<'_>) -> Vec<Assertion> {
    let report = match report_or_skip(ctx, NAME_CUT_ARRIVES_AS_CUT) {
        Ok(r) => r,
        Err(skip) => return vec![skip],
    };

    // The crate's own `Timeout` Display is `"timeout: {message}"`, but a timeout that
    // reached `failed_agents` through the corrective retry is wrapped as
    // `"retry-failed: {}"` around it (orchestrator.rs:2184, :2213), so the token has to be
    // found ANYWHERE in the value — `starts_with` alone misses the wrapped form.
    //
    // What this matches: `ProviderError::Timeout`'s Display, bare (`"timeout: ..."`) or
    // wrapped by the corrective retry (`"retry-failed: timeout: ..."`).
    //
    // Accepted false positive: any other failure text containing `"timeout:"` — e.g. an
    // HTTP error whose echoed server body reads "Gateway timeout: ..." — also reds out
    // this row. That is deliberate: the error is on the FAIL side (a spurious red a human
    // reads and dismisses), never on the PASS side. Narrowing the match to exact prefixes
    // risks the opposite error: a real client timeout in a wrapping this check did not
    // anticipate, read as a pass.
    //
    // This match depends on `ProviderError::Timeout`'s Display format; the unit test
    // `s_ee6_passes_when_a_cut_carries_its_chars_fails_on_a_client_timeout_and_skips_when_
    // nothing_was_cut` pins it, so a format change turns the harness's own tests red
    // instead of silently weakening a smoke run.
    if report
        .failed_agents
        .values()
        .any(|message| message.contains("timeout:"))
    {
        return vec![assert_that(NAME_CUT_ARRIVES_AS_CUT, false)];
    }

    let mut length_with_number = false;
    let mut length_without_number = false;

    for record in report
        .completions
        .values()
        .flat_map(|records| records.iter())
    {
        if record.finish == Some(FinishReason::Length) {
            if reasoning_carries_number(&record.reasoning) {
                length_with_number = true;
            } else {
                length_without_number = true;
            }
        }
    }

    // The LOSS must win: a seat whose cut lost its measurement fails the row even when
    // another seat's cut carried one. Checking `length_with_number` first would let one
    // seat's good reading paper over another's — fail-closed across records, not the first
    // record that happens to carry a number.
    if length_without_number {
        return vec![assert_that(NAME_CUT_ARRIVES_AS_CUT, false)];
    }

    if length_with_number {
        return vec![assert_that(NAME_CUT_ARRIVES_AS_CUT, true)];
    }

    vec![Assertion::skip(
        NAME_CUT_ARRIVES_AS_CUT,
        NO_CUT_DECLARED_SKIP,
    )]
}

/// The completion evidence a run left, or the skip that says why there is none.
///
/// A transport or contract failure is named, and a run that never happened is described as
/// such. Neither is a verdict about the property under test.
///
/// # Parameters
///
/// * `ctx` — the run context.
/// * `name` — the property the skip is about, when there is one.
///
/// # Errors
///
/// The skip row to emit in place of evidence.
fn completion_or_skip<'a>(
    ctx: &RunContext<'a>,
    name: &'static str,
) -> Result<&'a CompletionEvidence, Assertion> {
    match (ctx.completion, ctx.error) {
        (Some(e), _) => Ok(e),
        (None, Some(error)) => Err(Assertion::skip(
            name,
            format!("the completion failed before anything could be measured: {error}"),
        )),
        (None, None) => Err(Assertion::skip(name, NEVER_HAPPENED)),
    }
}

/// The report a run produced, or the skip that says why there is none.
///
/// # Parameters
///
/// * `ctx` — the run context.
/// * `name` — the property the skip is about, when there is one.
///
/// # Errors
///
/// The skip row to emit in place of a report.
fn report_or_skip<'a>(
    ctx: &RunContext<'a>,
    name: &'static str,
) -> Result<&'a MagiReport, Assertion> {
    match (ctx.report, ctx.error) {
        (Some(r), _) => Ok(r),
        (None, Some(error)) => Err(Assertion::skip(
            name,
            format!("the report failed before it could be read: {error}"),
        )),
        (None, None) => Err(Assertion::skip(name, NEVER_HAPPENED)),
    }
}

/// Whether the reasoning state carried a measurable character count.
///
/// The `text` field is never read.
///
/// # Parameters
///
/// * `reasoning` — the crate's reading of the reasoning channel.
fn reasoning_carries_number(reasoning: &ReasoningState) -> bool {
    matches!(
        reasoning,
        ReasoningState::Measured { .. } | ReasoningState::Unsupported { chars: Some(_), .. }
    )
}

/// The three end-to-end scenarios, each over the run that exists for it.
pub fn ee_scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            id: "S-EE8",
            source: Source::Run(RunId::NativeReasoningDisabled),
            backend_tag: BackendNeed::Required,
            assert_fn: s_ee8_disabled_on_a_model_that_ignores_it,
        },
        Scenario {
            id: "S-EE10",
            source: Source::Run(RunId::NativeReasoningEnabled),
            backend_tag: BackendNeed::Required,
            assert_fn: s_ee10_enabled_on_a_model_that_reasons_when_asked,
        },
        Scenario {
            id: "S-EE6",
            source: Source::Run(RunId::Large62k),
            backend_tag: BackendNeed::Required,
            assert_fn: s_ee6_a_cut_arrives_as_a_cut_never_as_a_client_timeout,
        },
    ]
}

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

    /// S-EE10 — a measured zero under `Enabled` is red: the native wire always measures, so a
    /// zero here means the forced channel did not fire, not that nothing was asked.
    #[test]
    fn s_ee10_fails_on_a_measured_zero() {
        let run = RunId::NativeReasoningEnabled;
        let ev = evidence(measured(0));
        let rows = s_ee10_enabled_on_a_model_that_reasons_when_asked(&RunContext {
            completion: Some(&ev),
            ..RunContext::blank(run)
        });
        assert_eq!(rows.len(), 1);
        assert!(
            matches!(rows[0].state, ScenarioState::Fail),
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
                "agent_count":0,"votes":{{}},"emitted_side_summary":"","dissent":[],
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
            &BTreeMap::from([(AgentName::Caspar, timeout.clone())]),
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

        // A timeout that reached failed_agents through the corrective retry wraps the
        // crate's own Display in "retry-failed: {}" (orchestrator.rs:2184, :2213) rather
        // than leaving it bare, so `starts_with("timeout:")` alone would miss it.
        let report = report_with(
            &BTreeMap::new(),
            &BTreeMap::from([(AgentName::Caspar, format!("retry-failed: {timeout}"))]),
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

        // One seat's Length cut carries its characters; ANOTHER seat's Length cut does not.
        // The loss must win: fail-closed across records, not pass on the first record that
        // happens to carry a number.
        let with_number = CompletionRecord::new("m".to_string(), 32_768)
            .with_finish(FinishReason::Length)
            .with_completion_tokens(32_768)
            .with_reasoning(measured(140_000));
        let without_number = CompletionRecord::new("m2".to_string(), 32_768)
            .with_finish(FinishReason::Length)
            .with_completion_tokens(32_768)
            .with_reasoning(ReasoningState::NotMeasured);
        let report = report_with(
            &BTreeMap::from([
                (AgentName::Caspar, vec![with_number]),
                (AgentName::Melchior, vec![without_number]),
            ]),
            &BTreeMap::new(),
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

        // Nothing reached the cap: nothing to read, said so, and the skip carries the declared
        // cause — no measured reasoner reaches the cap on this payload within the client
        // timeout — so a reader of the receipt knows the skip is accepted, not a gap.
        let report = report_with(&BTreeMap::new(), &BTreeMap::new());
        let rows = s_ee6_a_cut_arrives_as_a_cut_never_as_a_client_timeout(&RunContext {
            report: Some(&report),
            ..RunContext::blank(run)
        });
        assert!(
            matches!(
                rows[0].state,
                ScenarioState::Skip(ref r) if r.contains("reached the cap")
                    && r.contains("no measured reasoner reaches the cap within the client timeout")
            ),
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
