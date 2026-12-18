// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! The serial dispatch scenario, `S-D1`.
//!
//! # What it asserts
//!
//! With the seats dispatched one after another ([`RunId::SerialDispatch`]), no two completion
//! requests are ever in flight against the backend at once. The evidence is the spy proxy's
//! own timeline: each completion's interval runs from when the proxy accepted the request to
//! when its response BODY finished reaching the client, and two intervals that intersect are
//! two seats talking to the backend together. Intervals that only touch do not overlap.
//!
//! # When it does not judge
//!
//! It skips, with its own reason each time, over records that never settled, over a degraded
//! proxy, over a run that never happened, over a run that ended in error, and over a run with
//! fewer completions than seats. In each of those the records do not show three seats having
//! answered, so a PASS would certify something that did not happen. A SKIP exits 2:
//! inconclusive, re-run. A run cut by its time cap never reaches this module — the dispatch
//! loop reports it as TIMEOUT, never as PASS.
//!
//! # What it does not cover
//!
//! The benefit of serial dispatch against a single local GPU is out of scope: the run goes to
//! the configured endpoint, and only the absence of overlap is asserted, not any speed-up.

use crate::config::RunId;
use crate::preflight::REQUIRED_SEATS;
use crate::proxy::RequestRecord;
use crate::runner::{assert_that, Assertion, BackendNeed, RunContext, RunResult, Scenario, Source};
use std::time::Duration;

/// Why S-D1 did not judge a run: a proxy record was still unresolved when `RECORD_SETTLE_TIMEOUT` ran out.
const UNSETTLED_RECORDS_REASON: &str = "proxy records did not settle within RECORD_SETTLE_TIMEOUT";
/// Why S-D1 did not judge a run: the recording proxy degraded, so its records are not evidence.
const DEGRADED_PROXY_REASON: &str =
    "the recording proxy degraded, so its records cannot be trusted";
/// Why S-D1 did not judge a run that produced neither a report nor an error.
const NEVER_HAPPENED_REASON: &str = "the run never happened";

/// The row `S-D1` produces.
const NAME_NO_OVERLAP: &str = "S-D1 no two completion requests were in flight at once";

/// What the clock line prints for a clock or a ratio it does not have.
const NOT_AVAILABLE: &str = "n/a";

/// The first pair of completion requests whose intervals `[started_at, finished_at)` intersect.
///
/// Requests that are not completions (the capability probes) are ignored: the property is
/// about seats, and a probe is no seat. Two intervals that only touch — one ends exactly when
/// the next starts — do not overlap.
///
/// # Parameters
///
/// * `records` — the run's records, in any order.
///
/// # Returns
///
/// The indices of the first overlapping pair, in `records` order, or `None`.
///
/// # Complexity
///
/// `O(n²)` over the `n` records, comparing every pair. The measured load is a handful: a
/// serial run sends from three to about ten completions (three seats with their retries and
/// rotations), once per smoke invocation. Sorting by `started_at` would give `O(n log n)` for
/// more code and an order the returned pair would have to respect; the quadratic is the
/// simple one.
fn overlapping_pair(records: &[RequestRecord]) -> Option<(usize, usize)> {
    for (i, a) in records.iter().enumerate() {
        if !a.is_completion() {
            continue;
        }
        for (j, b) in records.iter().enumerate().skip(i + 1) {
            if b.is_completion() && a.started_at < b.finished_at && b.started_at < a.finished_at {
                return Some((i, j));
            }
        }
    }
    None
}

/// The rows `S-D1` produces over the records of a run that returned a report.
///
/// Fewer than [`REQUIRED_SEATS`] completions means a seat failed before sending one or was
/// never dispatched (the serial quorum cut): the three-seat property was not exercised. That
/// depends on the model the profile chose, not on the crate, so it is a SKIP naming the count —
/// never a FAIL, and never a PASS over two seats claiming three. With enough completions, one
/// row: whether any two of them overlapped.
///
/// # Parameters
///
/// * `records` — the run's records.
fn s_d1_rows_over(records: &[RequestRecord]) -> Vec<Assertion> {
    let completions = records.iter().filter(|r| r.is_completion()).count();
    if completions < REQUIRED_SEATS {
        return vec![Assertion::skip(
            NAME_NO_OVERLAP,
            format!(
                "only {completions} completion request(s) reached the backend, fewer than the \
                 {REQUIRED_SEATS} seats the property needs: a seat failed before sending one or \
                 was never dispatched, so serial dispatch was not exercised"
            ),
        )];
    }
    vec![assert_that(
        NAME_NO_OVERLAP,
        overlapping_pair(records).is_none(),
    )]
}

/// `S-D1` — in serial mode, no two completion requests are in flight at once.
///
/// Reads, in this order: whether the records settled, whether the proxy is degraded (with
/// either, the records are not evidence), and then what the run returned. It relies on one
/// invariant of the runner: a report and an error never come together — `run_once` fills both
/// from the same `analyze()` result and every other constructor leaves the report `None` — so
/// the last branch, which judges the records, is reached only by a run that returned a report.
///
/// # Parameters
///
/// * `ctx` — what the serial run produced.
fn s_d1_serial_seats_never_overlap(ctx: &RunContext<'_>) -> Vec<Assertion> {
    if ctx.records_unsettled {
        return vec![Assertion::skip(NAME_NO_OVERLAP, UNSETTLED_RECORDS_REASON)];
    }
    if ctx.proxy_degraded {
        return vec![Assertion::skip(NAME_NO_OVERLAP, DEGRADED_PROXY_REASON)];
    }
    match (ctx.report, ctx.error) {
        (None, None) => vec![Assertion::skip(NAME_NO_OVERLAP, NEVER_HAPPENED_REASON)],
        // Ended in error: with retries and rotations two seats can account for three
        // completions, and the quorum cut leaves the third unsent, so the three-seat property
        // was not certified even over three clean intervals.
        (None, Some(error)) => vec![Assertion::skip(
            NAME_NO_OVERLAP,
            format!("the serial run ended in error, so its seats never all answered: {error}"),
        )],
        (Some(_), _) => s_d1_rows_over(ctx.records),
    }
}

/// The scenarios this module contributes: `S-D1` over the serial dispatch run.
pub fn d_scenarios() -> Vec<Scenario> {
    vec![Scenario {
        id: "S-D1",
        source: Source::Run(RunId::SerialDispatch),
        backend_tag: BackendNeed::Required,
        assert_fn: s_d1_serial_seats_never_overlap,
    }]
}

/// The line comparing the serial run's wall clock with the happy run's.
///
/// Exactly `S-D1 clock: HappySmall {H}, SerialDispatch {S}, ratio {R} (informational, not
/// asserted)`: each clock in seconds with one decimal and an `s` suffix, or `n/a` when missing;
/// the ratio `serial / happy` with two decimals only when both clocks exist and the happy one is
/// above zero, `n/a` otherwise — a missing clock or a zero divisor produces no number. No
/// `magi-smoke — ` prefix: the caller adds it.
///
/// # Parameters
///
/// * `happy` — the wall clock of [`RunId::HappySmall`], if it ran.
/// * `serial` — the wall clock of [`RunId::SerialDispatch`], if it ran.
fn clock_line(happy: Option<Duration>, serial: Option<Duration>) -> String {
    let seconds = |d: Option<Duration>| {
        d.map_or_else(
            || NOT_AVAILABLE.to_string(),
            |d| format!("{:.1}s", d.as_secs_f64()),
        )
    };
    let ratio = match (happy, serial) {
        (Some(h), Some(s)) if !h.is_zero() => format!("{:.2}", s.as_secs_f64() / h.as_secs_f64()),
        _ => NOT_AVAILABLE.to_string(),
    };
    format!(
        "S-D1 clock: HappySmall {}, SerialDispatch {}, ratio {ratio} (informational, not asserted)",
        seconds(happy),
        seconds(serial)
    )
}

/// The clock line, read from the stage's results.
///
/// Informational: it is not an assertion, not a row, not in the JSON or the certificate, and it
/// changes neither `S-D1`'s cap nor its verdict nor the exit code. An operator reads it to see
/// whether a serial run went out of proportion against the happy one.
///
/// The two runs are found by id, never by position; a run absent from `results` counts as a
/// missing clock.
///
/// # Parameters
///
/// * `results` — every run the stage executed.
///
/// # Complexity
///
/// `O(n)` in `results.len()`.
pub fn serial_clock_line(results: &[RunResult]) -> String {
    let clock_of = |id: RunId| {
        results
            .iter()
            .find(|r| r.run == id)
            .and_then(|r| r.wall_clock)
    };
    clock_line(clock_of(RunId::HappySmall), clock_of(RunId::SerialDispatch))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::ScenarioState;
    use std::time::Instant;

    fn completion_at(start_ms: u64, end_ms: u64, t0: Instant) -> RequestRecord {
        RequestRecord::record_of(b"{}", "/api/chat").with_interval(
            t0 + Duration::from_millis(start_ms),
            t0 + Duration::from_millis(end_ms),
        )
    }

    #[test]
    fn back_to_back_completions_do_not_overlap() {
        let t0 = Instant::now();
        let records = [
            completion_at(0, 10, t0),
            completion_at(10, 20, t0),
            completion_at(20, 30, t0),
        ];
        assert_eq!(overlapping_pair(&records), None);
    }

    #[test]
    fn two_concurrent_completions_are_named() {
        let t0 = Instant::now();
        let records = [completion_at(0, 10, t0), completion_at(5, 20, t0)];
        assert_eq!(overlapping_pair(&records), Some((0, 1)));
    }

    #[test]
    fn a_probe_overlapping_a_completion_is_not_a_completion_overlap() {
        let t0 = Instant::now();
        let probe = RequestRecord::record_of(b"{}", "/api/show")
            .with_interval(t0, t0 + Duration::from_millis(50));
        let records = [probe, completion_at(5, 20, t0)];
        assert_eq!(overlapping_pair(&records), None);
    }

    #[test]
    fn s_d1_skips_a_run_that_never_happened() {
        let rows = s_d1_serial_seats_never_overlap(&RunContext::blank(RunId::SerialDispatch));
        assert!(!rows.is_empty(), "a skip must still say why, as a row");
        assert!(rows
            .iter()
            .all(|a| matches!(a.state, ScenarioState::Skip(_))));
    }

    /// A serial run that ENDED IN ERROR did not exercise the three-seat property, even when the
    /// proxy saw three non-overlapping completions: with retries and rotations, two seats (and
    /// the quorum cut leaving the third unsent) can account for three. A PASS there would
    /// certify three seats that never all answered. It is a SKIP naming the error.
    #[test]
    fn s_d1_skips_a_serial_run_that_ended_in_error() {
        let t0 = Instant::now();
        let records = [
            completion_at(0, 10, t0),
            completion_at(10, 20, t0),
            completion_at(20, 30, t0),
        ];
        let ctx = RunContext {
            error: Some("insufficient agents: 0 succeeded, 2 required"),
            records: &records,
            ..RunContext::blank(RunId::SerialDispatch)
        };
        let rows = s_d1_serial_seats_never_overlap(&ctx);
        assert_eq!(rows.len(), 1, "{rows:?}");
        match &rows[0].state {
            ScenarioState::Skip(why) => assert!(
                why.contains("insufficient agents"),
                "the skip names the error: {why}"
            ),
            other => panic!("an errored run must not be judged, got {other:?}"),
        }
    }

    /// Fewer than three completions means a seat failed before sending one or was never
    /// dispatched (the serial quorum cut): the three-seat property was not exercised. That is a
    /// property of the MODEL the profile chose, not of the crate, so it is a SKIP with its
    /// cause — never a FAIL, and never a PASS over two seats claiming three.
    #[test]
    fn s_d1_skips_a_run_with_fewer_than_three_completions() {
        let t0 = Instant::now();
        let records = [completion_at(0, 10, t0), completion_at(10, 20, t0)];
        let rows = s_d1_rows_over(&records);
        assert!(!rows.is_empty());
        assert!(
            rows.iter()
                .all(|a| matches!(a.state, ScenarioState::Skip(_))),
            "{rows:?}"
        );
    }

    #[test]
    fn s_d1_passes_three_back_to_back_completions() {
        let t0 = Instant::now();
        let records = [
            completion_at(0, 10, t0),
            completion_at(10, 20, t0),
            completion_at(20, 30, t0),
        ];
        let rows = s_d1_rows_over(&records);
        // Without this, `all()` over an empty Vec passes vacuously.
        assert!(!rows.is_empty(), "a pass must still be a row");
        assert!(
            rows.iter().all(|a| matches!(a.state, ScenarioState::Pass)),
            "{rows:?}"
        );
    }

    #[test]
    fn s_d1_fails_when_two_of_three_completions_overlap() {
        let t0 = Instant::now();
        let records = [
            completion_at(0, 10, t0),
            completion_at(5, 20, t0),
            completion_at(20, 30, t0),
        ];
        let rows = s_d1_rows_over(&records);
        assert!(
            rows.iter().any(|a| matches!(a.state, ScenarioState::Fail)),
            "{rows:?}"
        );
    }

    #[test]
    fn s_d1_is_registered_over_the_serial_run() {
        let s = d_scenarios();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id, "S-D1");
        assert!(matches!(s[0].source, Source::Run(RunId::SerialDispatch)));
    }

    /// Records that never settled are a harness condition with a cause of its own: the SKIP
    /// names it, and it must not read as a degraded proxy. Three clean completions are present
    /// on purpose: in a run that produced a report they would PASS, over records the last of
    /// which may be missing.
    #[test]
    fn s_d1_skips_naming_records_that_did_not_settle() {
        let t0 = Instant::now();
        let records = [
            completion_at(0, 10, t0),
            completion_at(10, 20, t0),
            completion_at(20, 30, t0),
        ];
        let ctx = RunContext {
            records_unsettled: true,
            records: &records,
            ..RunContext::blank(RunId::SerialDispatch)
        };
        let rows = s_d1_serial_seats_never_overlap(&ctx);
        assert_eq!(rows.len(), 1, "{rows:?}");
        match &rows[0].state {
            ScenarioState::Skip(why) => assert!(why.contains(UNSETTLED_RECORDS_REASON), "{why}"),
            other => panic!("unsettled records must not be judged, got {other:?}"),
        }
    }

    /// A degraded proxy (it stopped recording) is a SKIP with ITS cause, not the unsettled one;
    /// and it is checked at all.
    #[test]
    fn s_d1_skips_a_degraded_proxy_with_its_own_reason() {
        let t0 = Instant::now();
        let records = [
            completion_at(0, 10, t0),
            completion_at(10, 20, t0),
            completion_at(20, 30, t0),
        ];
        let ctx = RunContext {
            proxy_degraded: true,
            records: &records,
            ..RunContext::blank(RunId::SerialDispatch)
        };
        let rows = s_d1_serial_seats_never_overlap(&ctx);
        assert_eq!(rows.len(), 1, "{rows:?}");
        match &rows[0].state {
            ScenarioState::Skip(why) => {
                assert!(why.contains(DEGRADED_PROXY_REASON), "{why}");
                assert!(!why.contains(UNSETTLED_RECORDS_REASON), "{why}");
            }
            other => panic!("a degraded proxy must not be judged, got {other:?}"),
        }
    }

    // The S-D1 clock line: informational, never a row, never asserted by the harness. These
    // tests pin its exact text, because the operator reads it to decide whether a serial run
    // went out of proportion, and a format that drifts silently is a signal nobody receives.

    #[test]
    fn the_clock_line_prints_both_clocks_and_their_ratio() {
        assert_eq!(
            clock_line(Some(Duration::from_secs(40)), Some(Duration::from_secs(110))),
            "S-D1 clock: HappySmall 40.0s, SerialDispatch 110.0s, ratio 2.75 (informational, not asserted)"
        );
    }

    #[test]
    fn the_clock_line_says_n_a_without_a_ratio_when_a_run_has_no_clock() {
        assert_eq!(
            clock_line(None, Some(Duration::from_secs(110))),
            "S-D1 clock: HappySmall n/a, SerialDispatch 110.0s, ratio n/a (informational, not asserted)"
        );
        assert_eq!(
            clock_line(Some(Duration::from_secs(40)), None),
            "S-D1 clock: HappySmall 40.0s, SerialDispatch n/a, ratio n/a (informational, not asserted)"
        );
        assert_eq!(
            clock_line(None, None),
            "S-D1 clock: HappySmall n/a, SerialDispatch n/a, ratio n/a (informational, not asserted)"
        );
    }

    /// A zero divisor is not a ratio: printing `inf` or `NaN` would read as a measurement.
    #[test]
    fn the_clock_line_has_no_ratio_over_a_zero_happy_clock() {
        assert_eq!(
            clock_line(Some(Duration::ZERO), Some(Duration::from_secs(5))),
            "S-D1 clock: HappySmall 0.0s, SerialDispatch 5.0s, ratio n/a (informational, not asserted)"
        );
    }

    /// The two runs are found by id, never by position: the serial run comes first here and a
    /// third run with its own clock sits between them.
    #[test]
    fn the_clock_line_reads_the_two_runs_by_id() {
        let with_clock = |id: RunId, secs: u64| {
            let mut r = RunResult::cannot_test(id, String::new());
            r.wall_clock = Some(Duration::from_secs(secs));
            r
        };
        let results = [
            with_clock(RunId::SerialDispatch, 90),
            with_clock(RunId::NoBackend, 7),
            with_clock(RunId::HappySmall, 30),
        ];
        assert_eq!(
            serial_clock_line(&results),
            "S-D1 clock: HappySmall 30.0s, SerialDispatch 90.0s, ratio 3.00 (informational, not asserted)"
        );
        assert_eq!(
            serial_clock_line(&results[..2]),
            "S-D1 clock: HappySmall n/a, SerialDispatch 90.0s, ratio n/a (informational, not asserted)",
            "a run missing from the results is a missing clock"
        );
    }
}
