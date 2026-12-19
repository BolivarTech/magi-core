// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Behaviour of `Magi::analyze` across dispatch modes and both dispatch paths.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;

use super::{AfterSeat, SeatCollector, SeatDispatcher, SeatJob};
use crate::error::{MagiError, PartialRun, ProviderError};
use crate::orchestrator::{DispatchMode, Magi, MagiBuilder, QuorumFailure, SerialOrder};
use crate::provider::{Completion, CompletionConfig, EndpointId, LlmProvider};
use crate::rotation::{FallbackPool, Lineage, ProviderProbe};
use crate::schema::{AgentName, Mode};
use crate::test_support::valid_verdict_for_current_agent;

/// How long a seat or probe stays in flight, so overlap is observable.
const HOLD: Duration = Duration::from_millis(25);
/// How long a test waits for an aborted task to be torn down.
const SETTLE: Duration = Duration::from_millis(150);
/// How long a test lets a run progress before dropping it.
const DROP_AFTER: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    CompletionStart(String),
    CompletionEnd(String),
    ProbeStart(String),
    ProbeEnd(String),
}

#[derive(Default)]
struct Gauge {
    now: AtomicUsize,
    max: AtomicUsize,
}
impl Gauge {
    fn enter(&self) {
        let n = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.max.fetch_max(n, Ordering::SeqCst);
    }
    fn leave(&self) {
        self.now.fetch_sub(1, Ordering::SeqCst);
    }
    fn max(&self) -> usize {
        self.max.load(Ordering::SeqCst)
    }
}

/// Everything the seats and probes did, in the order it happened.
#[derive(Default)]
struct Timeline {
    events: Mutex<Vec<Event>>,
    completions: Gauge,
    probes: Gauge,
    probe_task_peak: AtomicUsize,
}
impl Timeline {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    /// Highest count of live runtime tasks seen when a probe half started.
    fn probe_task_peak(&self) -> usize {
        self.probe_task_peak.load(Ordering::SeqCst)
    }
    fn push(&self, e: Event) {
        self.events.lock().unwrap().push(e);
    }
    fn events(&self) -> Vec<Event> {
        self.events.lock().unwrap().clone()
    }
    fn completion_starts(&self) -> Vec<String> {
        self.events()
            .into_iter()
            .filter_map(|e| match e {
                Event::CompletionStart(m) => Some(m),
                _ => None,
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
enum SeatBeh {
    Ok,
    Fail503,
    Hang,
    Panic,
    /// Completes normally, but its probe panics in its first half.
    PanicProbe,
    NoGeneration,
    RetryAfter30,
    Network,
}

/// Increments its counter when dropped while armed: proof that an in-flight future was torn down.
struct DropFlag(Option<Arc<AtomicUsize>>);
impl DropFlag {
    fn disarm(mut self) {
        self.0 = None;
    }
}
impl Drop for DropFlag {
    fn drop(&mut self) {
        if let Some(c) = &self.0 {
            c.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// A seat that records when it runs, holds for `HOLD`, and behaves per `beh`. Also a probe.
struct GaugedSeat {
    model: String,
    beh: SeatBeh,
    tl: Arc<Timeline>,
    calls: AtomicUsize,
    dropped: Arc<AtomicUsize>,
}
impl GaugedSeat {
    fn new(model: &str, beh: SeatBeh, tl: &Arc<Timeline>) -> Arc<Self> {
        Arc::new(Self {
            model: model.into(),
            beh,
            tl: Arc::clone(tl),
            calls: AtomicUsize::new(0),
            dropped: Arc::default(),
        })
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
    fn dropped(&self) -> usize {
        self.dropped.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl LlmProvider for GaugedSeat {
    async fn complete(
        &self,
        _s: &str,
        _u: &str,
        _c: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.tl.push(Event::CompletionStart(self.model.clone()));
        self.tl.completions.enter();
        let flag = DropFlag(Some(Arc::clone(&self.dropped)));
        tokio::time::sleep(HOLD).await;
        let out = match self.beh {
            SeatBeh::Ok | SeatBeh::PanicProbe => {
                Ok(Completion::new(valid_verdict_for_current_agent()))
            }
            SeatBeh::Fail503 => Err(ProviderError::Http {
                status: 503,
                body: String::new(),
                retry_after_raw: vec![],
                received_at: None,
            }),
            SeatBeh::RetryAfter30 => Err(ProviderError::Http {
                status: 503,
                body: String::new(),
                retry_after_raw: vec!["30".into()],
                received_at: Some(std::time::Instant::now()),
            }),
            SeatBeh::Hang => {
                std::future::pending::<()>().await;
                unreachable!()
            }
            SeatBeh::Panic => panic!("seat panic"),
            SeatBeh::Network => Err(ProviderError::Network {
                message: "connection refused".into(),
            }),
            SeatBeh::NoGeneration => Err(ProviderError::NoGeneration { done_reason: None }),
        };
        self.tl.completions.leave();
        self.tl.push(Event::CompletionEnd(self.model.clone()));
        flag.disarm(); // a seat that finished was not torn down
        out
    }
    fn name(&self) -> &str {
        &self.model
    }
    fn model(&self) -> &str {
        &self.model
    }
}

#[async_trait]
impl ProviderProbe for GaugedSeat {
    async fn window(&self) -> Result<Option<usize>, ProviderError> {
        self.probe_half("window").await;
        Ok(Some(128_000))
    }
    async fn digest(&self) -> Result<Option<String>, ProviderError> {
        self.probe_half("digest").await;
        Ok(None)
    }
}

impl GaugedSeat {
    async fn probe_half(&self, half: &str) {
        let id = format!("{half}:{}", self.model);
        // How many tasks the runtime holds right now: a preflight that spawned every probe up
        // front shows them all here, whatever the scheduler does.
        let alive = tokio::runtime::Handle::current()
            .metrics()
            .num_alive_tasks();
        self.tl.probe_task_peak.fetch_max(alive, Ordering::SeqCst);
        self.tl.push(Event::ProbeStart(id.clone()));
        self.tl.probes.enter();
        // A hanging seat hangs its probe too, armed, so a preflight torn down by a dropped
        // `analyze()` shows up in `dropped`.
        if let SeatBeh::PanicProbe = self.beh {
            panic!("probe panic");
        }
        if let SeatBeh::Hang = self.beh {
            let _armed = DropFlag(Some(Arc::clone(&self.dropped)));
            std::future::pending::<()>().await;
        }
        tokio::time::sleep(HOLD).await;
        self.tl.probes.leave();
        self.tl.push(Event::ProbeEnd(id));
    }
}

#[derive(Clone, Copy, Debug)]
enum Path {
    Plain,
    Rotating,
}
const PATHS: [Path; 2] = [Path::Plain, Path::Rotating];

/// The trio, registered without probes. `Rotating` declares an empty pool with `max_rotations(0)`:
/// it engages the rotating path without any candidate to rotate to.
///
/// Contract the cross-path tests rest on: no candidate and no
/// `RetryProvider`, so a `Fail503` seat fails the same way on both paths, once. Adding a candidate or a
/// retry wrapper here changes what the quorum and parity tests measure; a test that needs either builds
/// its own fixture (as `trio_with_one_candidate` does) instead of extending this one.
fn trio(m: &Arc<GaugedSeat>, b: &Arc<GaugedSeat>, c: &Arc<GaugedSeat>, path: Path) -> MagiBuilder {
    let builder = MagiBuilder::new(Arc::clone(m) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            Arc::clone(m) as Arc<dyn LlmProvider>,
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            Arc::clone(b) as Arc<dyn LlmProvider>,
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            Arc::clone(c) as Arc<dyn LlmProvider>,
            Lineage::new("deepseek"),
        );
    match path {
        Path::Plain => builder,
        Path::Rotating => {
            builder.with_fallback_pool(FallbackPool::builder().max_rotations(0).build())
        }
    }
}

fn serial() -> DispatchMode {
    DispatchMode::Serial(SerialOrder::default())
}

fn ok_trio(tl: &Arc<Timeline>) -> (Arc<GaugedSeat>, Arc<GaugedSeat>, Arc<GaugedSeat>) {
    (
        GaugedSeat::new("m-melchior", SeatBeh::Ok, tl),
        GaugedSeat::new("m-balthasar", SeatBeh::Ok, tl),
        GaugedSeat::new("m-caspar", SeatBeh::Ok, tl),
    )
}

// ---- Parallel parity and the serial dispatcher ----

#[tokio::test(start_paused = true)]
async fn parallel_still_overlaps_the_three_seats_on_both_paths() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        let magi = trio(&m, &b, &c, path).build().unwrap();
        let report = magi
            .analyze(&Mode::CodeReview, "fn main() {}")
            .await
            .unwrap();
        assert_eq!(report.agents.len(), 3, "{path:?}");
        assert_eq!(
            tl.completions.max(),
            3,
            "parallel must keep all three in flight at once ({path:?})"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn parallel_reports_agents_in_creation_order_on_both_paths() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        let report = trio(&m, &b, &c, path)
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "fn main() {}")
            .await
            .unwrap();
        let order: Vec<AgentName> = report.agents.iter().map(|a| a.agent).collect();
        assert_eq!(
            order,
            [AgentName::Melchior, AgentName::Balthasar, AgentName::Caspar],
            "{path:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn parallel_drop_aborts_every_in_flight_seat_on_both_paths() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Hang, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Hang, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Hang, &tl);
        let magi = trio(&m, &b, &c, path).build().unwrap();
        let baseline = [
            Arc::strong_count(&m),
            Arc::strong_count(&b),
            Arc::strong_count(&c),
        ];
        let _ = tokio::time::timeout(DROP_AFTER, magi.analyze(&Mode::CodeReview, "x")).await;
        tokio::time::sleep(SETTLE).await;
        assert_eq!(
            (m.dropped(), b.dropped(), c.dropped()),
            (1, 1, 1),
            "{path:?}"
        );
        assert_eq!(
            [
                Arc::strong_count(&m),
                Arc::strong_count(&b),
                Arc::strong_count(&c)
            ],
            baseline,
            "no seat task may survive the dropped run ({path:?})"
        );
    }
}

/// Every other test here runs on a current-thread runtime, which never asks the future to be
/// `Send`. A consumer that spawns `analyze()` does: `tokio::spawn` demands `Send + 'static` on
/// every runtime flavour, so this test stops compiling the moment the future loses `Send`.
#[tokio::test(start_paused = true)]
async fn the_analyze_future_is_send_on_both_paths() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        let magi = trio(&m, &b, &c, path).build().unwrap();
        let handle =
            tokio::spawn(async move { magi.analyze(&Mode::CodeReview, "fn main() {}").await });
        let report = handle
            .await
            .expect("the spawned run must not panic")
            .unwrap();
        assert_eq!(report.agents.len(), 3, "{path:?}");
    }
}

// ---- Serial dispatch: one seat at a time, order, cancellation ----

#[tokio::test(start_paused = true)]
async fn serial_never_has_two_seats_in_flight_and_all_three_answer() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        let report = trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "fn main() {}")
            .await
            .unwrap();
        assert_eq!(report.agents.len(), 3, "{path:?}");
        assert_eq!(tl.completions.max(), 1, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_default_order_is_caspar_melchior_balthasar() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await
            .unwrap();
        assert_eq!(
            tl.completion_starts(),
            ["m-caspar", "m-melchior", "m-balthasar"],
            "{path:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn serial_follows_a_configured_order() {
    let order =
        SerialOrder::new([AgentName::Balthasar, AgentName::Caspar, AgentName::Melchior]).unwrap();
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        trio(&m, &b, &c, path)
            .with_dispatch_mode(DispatchMode::Serial(order.clone()))
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await
            .unwrap();
        assert_eq!(
            tl.completion_starts(),
            ["m-balthasar", "m-caspar", "m-melchior"],
            "{path:?}"
        );
    }
}

/// Byte equality is the contract: the serialized report carries no
/// clock and only ordered maps. If a release adds a time field, normalize that field here; never loosen the
/// equality.
#[tokio::test(start_paused = true)]
async fn serial_order_never_changes_the_serialized_report() {
    let orders = [
        DispatchMode::Parallel,
        serial(),
        DispatchMode::Serial(
            SerialOrder::new([AgentName::Balthasar, AgentName::Caspar, AgentName::Melchior])
                .unwrap(),
        ),
        DispatchMode::Serial(
            SerialOrder::new([AgentName::Melchior, AgentName::Balthasar, AgentName::Caspar])
                .unwrap(),
        ),
    ];
    for path in PATHS {
        let mut rendered = Vec::new();
        for mode in &orders {
            let tl = Timeline::new();
            let (m, b, c) = ok_trio(&tl);
            let report = trio(&m, &b, &c, path)
                .with_dispatch_mode(mode.clone())
                .build()
                .unwrap()
                .analyze(&Mode::CodeReview, "fn main() {}")
                .await
                .unwrap();
            rendered.push(serde_json::to_string(&report).unwrap());
        }
        assert!(
            rendered.windows(2).all(|w| w[0] == w[1]),
            "reports differ by dispatch order on {path:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_panicking_seat_in_serial_is_isolated_like_in_parallel() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Panic, &tl);
        let report = trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await
            .expect("a panicked seat is a failed seat, not a failed run");
        assert!(
            report.failed_agents[&AgentName::Caspar].starts_with("panic: "),
            "{path:?}"
        );
        assert_eq!((m.calls(), b.calls()), (1, 1), "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_drop_during_the_first_seat_dispatches_nothing_else() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Hang, &tl);
        let magi = trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap();
        let baseline = Arc::strong_count(&c);
        let _ = tokio::time::timeout(DROP_AFTER, magi.analyze(&Mode::CodeReview, "x")).await;
        tokio::time::sleep(SETTLE).await;
        assert_eq!(c.calls(), 1, "{path:?}");
        assert_eq!(
            c.dropped(),
            1,
            "the in-flight seat must be torn down ({path:?})"
        );
        assert_eq!(
            Arc::strong_count(&c),
            baseline,
            "no task may still hold the seat ({path:?})"
        );
        assert_eq!(m.calls() + b.calls(), 0, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_drop_during_the_second_seat_aborts_it_and_never_starts_the_third() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Hang, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Ok, &tl);
        let magi = trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap();
        let baseline = Arc::strong_count(&m);
        let _ = tokio::time::timeout(DROP_AFTER, magi.analyze(&Mode::CodeReview, "x")).await;
        tokio::time::sleep(SETTLE).await;
        assert_eq!((c.calls(), m.calls(), b.calls()), (1, 1, 0), "{path:?}");
        assert_eq!(m.dropped(), 1, "{path:?}");
        assert_eq!(Arc::strong_count(&m), baseline, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_drop_during_a_retry_backoff_ends_the_wait() {
    use crate::provider::{RetryConfig, RetryProvider};
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let inner = GaugedSeat::new("m-caspar", SeatBeh::RetryAfter30, &tl);
        // Struct-update literal: `default()` plus field assignment trips
        // `clippy::field_reassign_with_default`. In-crate, so the literal compiles.
        let cfg = RetryConfig {
            max_retries: 2,
            retry_after_cap: Duration::from_secs(60),
            ..RetryConfig::default()
        };
        let caspar = Arc::new(RetryProvider::with_config(
            Arc::clone(&inner) as Arc<dyn LlmProvider>,
            cfg,
        ));
        let magi = MagiBuilder::new(Arc::clone(&m) as Arc<dyn LlmProvider>)
            .with_agent(
                AgentName::Melchior,
                Arc::clone(&m) as Arc<dyn LlmProvider>,
                Lineage::new("alibaba"),
            )
            .with_agent(
                AgentName::Balthasar,
                Arc::clone(&b) as Arc<dyn LlmProvider>,
                Lineage::new("moonshot"),
            )
            .with_agent(
                AgentName::Caspar,
                Arc::clone(&caspar) as Arc<dyn LlmProvider>,
                Lineage::new("deepseek"),
            );
        let magi = match path {
            Path::Plain => magi,
            Path::Rotating => {
                magi.with_fallback_pool(FallbackPool::builder().max_rotations(0).build())
            }
        }
        .with_dispatch_mode(serial())
        .build()
        .unwrap();
        let baseline = Arc::strong_count(&caspar);
        let _ = tokio::time::timeout(DROP_AFTER, magi.analyze(&Mode::CodeReview, "x")).await;
        tokio::time::sleep(SETTLE).await;
        assert_eq!(
            inner.calls(),
            1,
            "the first attempt ran and the run was dropped in its backoff ({path:?})"
        );
        assert_eq!(
            Arc::strong_count(&caspar),
            baseline,
            "the sleeping retry chain must be gone ({path:?})"
        );
        assert_eq!(m.calls() + b.calls(), 0, "{path:?}");
    }
}

/// Serial changes WHEN seats are dispatched, never how many attempts a
/// seat spends. A retryable failure wrapped in `RetryProvider` costs the same number of calls in both modes.
#[tokio::test(start_paused = true)]
async fn serial_and_parallel_spend_the_same_retry_attempts() {
    use crate::provider::{RetryConfig, RetryProvider};
    for path in PATHS {
        let mut calls = Vec::new();
        for mode in [DispatchMode::Parallel, serial()] {
            let tl = Timeline::new();
            let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
            let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
            let inner = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
            let cfg = RetryConfig {
                max_retries: 2,
                base_delay: Duration::ZERO,
                ..RetryConfig::default()
            };
            let caspar = Arc::new(RetryProvider::with_config(
                Arc::clone(&inner) as Arc<dyn LlmProvider>,
                cfg,
            ));
            let magi = MagiBuilder::new(Arc::clone(&m) as Arc<dyn LlmProvider>)
                .with_agent(
                    AgentName::Melchior,
                    Arc::clone(&m) as Arc<dyn LlmProvider>,
                    Lineage::new("alibaba"),
                )
                .with_agent(
                    AgentName::Balthasar,
                    Arc::clone(&b) as Arc<dyn LlmProvider>,
                    Lineage::new("moonshot"),
                )
                .with_agent(
                    AgentName::Caspar,
                    Arc::clone(&caspar) as Arc<dyn LlmProvider>,
                    Lineage::new("deepseek"),
                );
            let magi = match path {
                Path::Plain => magi,
                Path::Rotating => {
                    magi.with_fallback_pool(FallbackPool::builder().max_rotations(0).build())
                }
            }
            .with_dispatch_mode(mode.clone())
            .build()
            .unwrap();
            let report = magi
                .analyze(&Mode::CodeReview, "x")
                .await
                .expect("two verdicts meet the default quorum of two");
            assert!(
                report.failed_agents.contains_key(&AgentName::Caspar),
                "{mode:?} {path:?}"
            );
            calls.push(inner.calls());
        }
        assert!(
            calls[0] > 1,
            "the retry chain ran, else the equality below is vacuous ({path:?}): {calls:?}"
        );
        assert_eq!(
            calls[0], calls[1],
            "serial spends exactly the attempts parallel spends ({path:?})"
        );
    }
}

/// The order names exactly the seats the run builds. Exhaustive on
/// purpose: a fourth `AgentName` stops this compiling, which is the signal that `SerialOrder` (three seats)
/// and the jobs `AgentFactory` builds have drifted apart.
#[test]
fn a_serial_order_names_every_seat_the_run_builds() {
    fn slot(seat: AgentName) -> usize {
        match seat {
            AgentName::Melchior => 0,
            AgentName::Balthasar => 1,
            AgentName::Caspar => 2,
        }
    }
    for order in [
        SerialOrder::default(),
        SerialOrder::new([AgentName::Balthasar, AgentName::Caspar, AgentName::Melchior]).unwrap(),
    ] {
        let mut seen = [0_usize; 3];
        for seat in order.seats() {
            seen[slot(seat)] += 1;
        }
        assert_eq!(seen, [1, 1, 1], "every seat exactly once in {order:?}");
    }
}

// ---- Preflight probes in serial and in parallel ----

fn probing_trio(tl: &Arc<Timeline>, caspar: SeatBeh, mode: DispatchMode) -> Magi {
    probing_builder(tl, caspar, mode).build().unwrap()
}

/// The builder behind `probing_trio`, so a later test can set `min_agents` on the same probed
/// fixture before building it.
fn probing_builder(tl: &Arc<Timeline>, caspar: SeatBeh, mode: DispatchMode) -> MagiBuilder {
    let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, tl);
    let c = GaugedSeat::new("m-caspar", caspar, tl);
    let pool = FallbackPool::builder()
        .push_probing(
            GaugedSeat::new("p-zhipu", SeatBeh::Ok, tl),
            Lineage::new("zhipu"),
        )
        .push_probing(
            GaugedSeat::new("p-qwen", SeatBeh::Ok, tl),
            Lineage::new("qwen"),
        )
        .max_rotations(2)
        .build();
    MagiBuilder::new(Arc::clone(&m) as Arc<dyn LlmProvider>)
        .with_probing_agent(AgentName::Melchior, m, Lineage::new("alibaba"))
        .with_probing_agent(AgentName::Balthasar, b, Lineage::new("moonshot"))
        .with_probing_agent(AgentName::Caspar, c, Lineage::new("deepseek"))
        .with_fallback_pool(pool)
        .with_dispatch_mode(mode)
}

fn probe_starts(tl: &Timeline) -> Vec<String> {
    tl.events()
        .into_iter()
        .filter_map(|e| match e {
            Event::ProbeStart(p) => Some(p),
            _ => None,
        })
        .collect()
}

const SERIAL_PROBE_ORDER: [&str; 10] = [
    "window:m-caspar",
    "digest:m-caspar",
    "window:m-melchior",
    "digest:m-melchior",
    "window:m-balthasar",
    "digest:m-balthasar",
    "window:p-zhipu",
    "digest:p-zhipu",
    "window:p-qwen",
    "digest:p-qwen",
];

#[tokio::test(start_paused = true)]
async fn serial_preflight_probes_one_call_at_a_time_primaries_first_in_serial_order() {
    let tl = Timeline::new();
    probing_trio(&tl, SeatBeh::Ok, serial())
        .analyze(&Mode::CodeReview, "x")
        .await
        .unwrap();
    assert_eq!(tl.probes.max(), 1);
    assert_eq!(probe_starts(&tl), SERIAL_PROBE_ORDER);
}

/// A `Semaphore(1)` over a `JoinSet` keeps one probe CALL in flight, but it spawns every probe
/// task up front and leaves their start order to the scheduler. On this paused, current-thread
/// runtime that order happens to come out FIFO, so checking the order alone proves nothing; the
/// tasks it spawned are visible every time. The serial preflight runs its probes one after the
/// other, so a probe half never starts with more than one task alive.
#[tokio::test(start_paused = true)]
async fn serial_preflight_keeps_at_most_one_probe_task_alive() {
    let tl = Timeline::new();
    let before = tokio::runtime::Handle::current()
        .metrics()
        .num_alive_tasks();
    assert_eq!(before, 0, "the test spawns nothing before the run");
    probing_trio(&tl, SeatBeh::Ok, serial())
        .analyze(&Mode::CodeReview, "x")
        .await
        .unwrap();
    assert_eq!(probe_starts(&tl), SERIAL_PROBE_ORDER);
    assert!(
        tl.probe_task_peak() <= 1,
        "a probe started with {} tasks alive: the preflight spawned probes ahead of their turn",
        tl.probe_task_peak()
    );
}

#[tokio::test(start_paused = true)]
async fn serial_no_probe_runs_after_dispatch_starts_even_when_a_seat_rotates() {
    let tl = Timeline::new();
    let report = probing_trio(&tl, SeatBeh::Fail503, serial())
        .analyze(&Mode::CodeReview, "x")
        .await
        .unwrap();
    assert_eq!(
        report.rotations[&AgentName::Caspar].model_used,
        "p-zhipu",
        "the seat really rotated"
    );
    let events = tl.events();
    let first_completion = events
        .iter()
        .position(|e| matches!(e, Event::CompletionStart(_)))
        .unwrap();
    assert!(
        events[first_completion..]
            .iter()
            .all(|e| !matches!(e, Event::ProbeStart(_) | Event::ProbeEnd(_))),
        "a probe ran after dispatch began: {events:?}"
    );
}

/// The parallel half of the same assumption: the preflight ends before the first seat starts in
/// parallel too, and a seat that rotates probes nothing.
#[tokio::test(start_paused = true)]
async fn parallel_no_probe_runs_after_dispatch_starts_even_when_a_seat_rotates() {
    let tl = Timeline::new();
    let report = probing_trio(&tl, SeatBeh::Fail503, DispatchMode::Parallel)
        .analyze(&Mode::CodeReview, "x")
        .await
        .unwrap();
    assert_ne!(
        report.rotations[&AgentName::Caspar].model_used,
        "m-caspar",
        "the seat really rotated"
    );
    let events = tl.events();
    let first_completion = events
        .iter()
        .position(|e| matches!(e, Event::CompletionStart(_)))
        .unwrap();
    assert!(
        events[first_completion..]
            .iter()
            .all(|e| !matches!(e, Event::ProbeStart(_) | Event::ProbeEnd(_))),
        "a probe ran after dispatch began: {events:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn parallel_preflight_stays_concurrent() {
    let tl = Timeline::new();
    probing_trio(&tl, SeatBeh::Ok, DispatchMode::Parallel)
        .analyze(&Mode::CodeReview, "x")
        .await
        .unwrap();
    assert!(tl.probes.max() >= 2);
}

/// Dropping `analyze()` during the preflight, in both modes: the serial preflight runs its
/// probes one by one, outside the seat dispatcher's `AbortGuard`, so dropping the future while a
/// probe hangs must still tear it down and dispatch no seat. The trio is built inline (not with
/// `probing_trio`) to keep Caspar's `Arc`.
#[tokio::test(start_paused = true)]
async fn serial_and_parallel_drop_during_the_preflight_tears_the_probe_down() {
    for mode in [serial(), DispatchMode::Parallel] {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Hang, &tl); // its probe hangs
        let pool = FallbackPool::builder()
            .push_probing(
                GaugedSeat::new("p-zhipu", SeatBeh::Ok, &tl),
                Lineage::new("zhipu"),
            )
            .max_rotations(1)
            .build();
        let magi = MagiBuilder::new(Arc::clone(&m) as Arc<dyn LlmProvider>)
            .with_probing_agent(AgentName::Melchior, Arc::clone(&m), Lineage::new("alibaba"))
            .with_probing_agent(
                AgentName::Balthasar,
                Arc::clone(&b),
                Lineage::new("moonshot"),
            )
            .with_probing_agent(AgentName::Caspar, Arc::clone(&c), Lineage::new("deepseek"))
            .with_fallback_pool(pool)
            .with_dispatch_mode(mode.clone())
            .build()
            .unwrap();
        let baseline = Arc::strong_count(&c);
        // DROP_AFTER (250 ms) is far below the 30 s probe budget: the run is still in the
        // preflight.
        let _ = tokio::time::timeout(DROP_AFTER, magi.analyze(&Mode::CodeReview, "x")).await;
        tokio::time::sleep(SETTLE).await;
        assert!(
            c.dropped() >= 1,
            "the hanging probe must be torn down ({mode:?})"
        );
        assert_eq!(
            Arc::strong_count(&c),
            baseline,
            "no task may still hold the probe ({mode:?})"
        );
        assert_eq!(
            m.calls() + b.calls() + c.calls(),
            0,
            "no seat may start after a dropped preflight ({mode:?})"
        );
        assert_eq!(
            tokio::runtime::Handle::current()
                .metrics()
                .num_alive_tasks(),
            0,
            "{mode:?}"
        );
    }
}

/// A `ProviderProbe` is a public trait, so a consumer's probe may panic. In parallel the panic
/// stays inside its spawned task and the model is left unmeasured; the serial preflight must
/// isolate it the same way, so `analyze()` returns normally in both modes.
#[tokio::test(start_paused = true)]
async fn serial_and_parallel_a_panicking_probe_leaves_the_model_unmeasured() {
    for mode in [serial(), DispatchMode::Parallel] {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Ok, &tl);
        let pool = FallbackPool::builder()
            .push_probing(
                GaugedSeat::new("p-zhipu", SeatBeh::PanicProbe, &tl),
                Lineage::new("zhipu"),
            )
            .push_probing(
                GaugedSeat::new("p-qwen", SeatBeh::Ok, &tl),
                Lineage::new("qwen"),
            )
            .max_rotations(1)
            .build();
        let report = MagiBuilder::new(Arc::clone(&m) as Arc<dyn LlmProvider>)
            .with_probing_agent(AgentName::Melchior, m, Lineage::new("alibaba"))
            .with_probing_agent(AgentName::Balthasar, b, Lineage::new("moonshot"))
            .with_probing_agent(AgentName::Caspar, c, Lineage::new("deepseek"))
            .with_fallback_pool(pool)
            .with_dispatch_mode(mode.clone())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await
            .unwrap_or_else(|e| panic!("analyze must return normally ({mode:?}): {e}"));
        assert_eq!(report.agents.len(), 3, "{mode:?}");
        assert!(
            probe_starts(&tl).contains(&"window:p-qwen".to_string()),
            "the probe after the panicking one must still run ({mode:?})"
        );
    }
}

// ---- Serial quorum cut: seats never dispatched ----

// A literal with struct update: `default()` followed by `cfg.min_agents = ..` is
// `clippy::field_reassign_with_default` under `-D warnings`.
fn with_min_agents(builder: MagiBuilder, min_agents: usize) -> MagiBuilder {
    builder.with_consensus_config(crate::consensus::ConsensusConfig {
        min_agents,
        ..Default::default()
    })
}

// `*partial`: the field is a `Box<PartialRun>`.
fn insufficient(
    result: Result<crate::reporting::MagiReport, MagiError>,
) -> (usize, usize, PartialRun) {
    match result {
        Err(MagiError::InsufficientAgents {
            succeeded,
            required,
            partial,
        }) => (succeeded, required, *partial),
        other => panic!("expected InsufficientAgents, got {other:?}"),
    }
}

// `PartialRun` carries only `not_dispatched` so far; the per-seat failure causes join it when the
// collectors start reporting them.
#[tokio::test(start_paused = true)]
async fn serial_two_failures_with_min_two_never_dispatch_the_third() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Fail503, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
        let r = with_min_agents(trio(&m, &b, &c, path), 2)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        let (succeeded, required, partial) = insufficient(r);
        assert_eq!((succeeded, required), (0, 2), "{path:?}");
        assert_eq!(
            partial.not_dispatched.into_iter().collect::<Vec<_>>(),
            [AgentName::Balthasar],
            "{path:?}"
        );
        assert_eq!(b.calls(), 0, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_first_failure_with_min_three_stops_at_once() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
        let r = with_min_agents(trio(&m, &b, &c, path), 3)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        let (_, _, partial) = insufficient(r);
        assert_eq!(
            partial.not_dispatched.into_iter().collect::<Vec<_>>(),
            [AgentName::Balthasar, AgentName::Melchior],
            "{path:?}"
        );
        assert_eq!(m.calls() + b.calls(), 0, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_one_failure_with_min_two_still_dispatches_the_rest() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
        let report = with_min_agents(trio(&m, &b, &c, path), 2)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await
            .unwrap();
        assert_eq!(report.agents.len(), 2, "{path:?}");
        assert_eq!((m.calls(), b.calls()), (1, 1), "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn parallel_never_cuts_on_an_unreachable_quorum() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Fail503, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
        let r = with_min_agents(trio(&m, &b, &c, path), 2)
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        let (succeeded, _, partial) = insufficient(r);
        assert_eq!(succeeded, 1, "{path:?}");
        assert!(partial.not_dispatched.is_empty(), "{path:?}");
        assert_eq!((m.calls(), b.calls(), c.calls()), (1, 1, 1), "{path:?}");
    }
}

// The quorum cut with a seat that REALLY rotates. `trio`'s rotating path has an empty pool, so the
// tests above never put a rotation between a failed primary and the quorum check. These two do: the
// check must run after the seat's retries and rotations are spent, never on the primary's failure
// alone.

/// The trio on the rotating path with ONE candidate, `cand`, and one rotation allowed.
fn trio_with_one_candidate(
    m: &Arc<GaugedSeat>,
    b: &Arc<GaugedSeat>,
    c: &Arc<GaugedSeat>,
    cand: &Arc<GaugedSeat>,
) -> MagiBuilder {
    MagiBuilder::new(Arc::clone(m) as Arc<dyn LlmProvider>)
        .with_agent(
            AgentName::Melchior,
            Arc::clone(m) as Arc<dyn LlmProvider>,
            Lineage::new("alibaba"),
        )
        .with_agent(
            AgentName::Balthasar,
            Arc::clone(b) as Arc<dyn LlmProvider>,
            Lineage::new("moonshot"),
        )
        .with_agent(
            AgentName::Caspar,
            Arc::clone(c) as Arc<dyn LlmProvider>,
            Lineage::new("deepseek"),
        )
        .with_fallback_pool(
            FallbackPool::builder()
                .push(
                    Arc::clone(cand) as Arc<dyn LlmProvider>,
                    Lineage::new("zhipu"),
                )
                .max_rotations(1)
                .build(),
        )
}

#[tokio::test(start_paused = true)]
async fn serial_cut_waits_for_a_rotating_seat_to_spend_its_rotation() {
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
    let zhipu = GaugedSeat::new("p-zhipu", SeatBeh::Fail503, &tl);
    let r = with_min_agents(trio_with_one_candidate(&m, &b, &c, &zhipu), 3)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, required, partial) = insufficient(r);
    assert_eq!((succeeded, required), (0, 3));
    assert_eq!(
        (c.calls(), zhipu.calls()),
        (1, 1),
        "the seat rotated before the cut"
    );
    assert_eq!(
        m.calls() + b.calls(),
        0,
        "the quorum was unreachable once Caspar's rotation failed"
    );
    assert_eq!(
        partial.not_dispatched.into_iter().collect::<Vec<_>>(),
        [AgentName::Balthasar, AgentName::Melchior]
    );
}

#[tokio::test(start_paused = true)]
async fn serial_does_not_cut_when_a_rotating_seat_recovers() {
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
    let zhipu = GaugedSeat::new("p-zhipu", SeatBeh::Ok, &tl);
    let report = with_min_agents(trio_with_one_candidate(&m, &b, &c, &zhipu), 3)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await
        .expect("Caspar's rotation answered, so the quorum of three is met");
    assert_eq!(report.agents.len(), 3);
    assert_eq!(report.rotations[&AgentName::Caspar].model_used, "p-zhipu");
    assert_eq!((m.calls(), b.calls()), (1, 1));
}

// The quorum is checked once before the first dispatch, on both paths, and the refusal comes
// BEFORE the rotating path's preflight: a run that cannot reach its quorum sends no probe either.
// `trio`'s rotating path declares no probe, so the probe count is measured on `probing_builder`.
#[tokio::test(start_paused = true)]
async fn serial_min_agents_above_the_seat_count_dispatches_nothing() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        let r = with_min_agents(trio(&m, &b, &c, path), 4)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        let (succeeded, required, partial) = insufficient(r);
        assert_eq!((succeeded, required), (0, 4), "{path:?}");
        assert_eq!(
            partial.not_dispatched.len(),
            3,
            "no seat can make an unreachable quorum reachable ({path:?})"
        );
        assert_eq!((c.calls(), m.calls(), b.calls()), (0, 0, 0), "{path:?}");
    }
    let tl = Timeline::new();
    let r = with_min_agents(probing_builder(&tl, SeatBeh::Ok, serial()), 4)
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, required, partial) = insufficient(r);
    assert_eq!((succeeded, required), (0, 4));
    assert_eq!(partial.not_dispatched.len(), 3);
    assert!(
        probe_starts(&tl).is_empty(),
        "the refusal comes before the preflight: {:?}",
        probe_starts(&tl)
    );
    assert!(tl.completion_starts().is_empty());
}

// The check before the first dispatch is serial only:
// in parallel an unreachable quorum still dispatches every seat and fails at the end-of-run check, as in 4.2.0.
// Both paths, and the parallel preflight still runs.
#[tokio::test(start_paused = true)]
async fn parallel_min_agents_above_the_seat_count_still_dispatches_every_seat() {
    for path in PATHS {
        let tl = Timeline::new();
        let (m, b, c) = ok_trio(&tl);
        let r = with_min_agents(trio(&m, &b, &c, path), 4)
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        let (succeeded, required, partial) = insufficient(r);
        assert_eq!((succeeded, required), (3, 4), "{path:?}");
        assert!(partial.not_dispatched.is_empty(), "{path:?}");
        assert_eq!((m.calls(), b.calls(), c.calls()), (1, 1, 1), "{path:?}");
    }
    let tl = Timeline::new();
    let r = with_min_agents(probing_builder(&tl, SeatBeh::Ok, DispatchMode::Parallel), 4)
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, _, _) = insufficient(r);
    assert_eq!(succeeded, 3);
    assert_eq!(
        probe_starts(&tl).len(),
        10,
        "parallel keeps the 4.2.0 preflight"
    );
}

/// Same behaviour in both modes beyond the happy path: the collection the dispatcher rebuilt
/// (failure causes, completions, extraction failures, the rotation chain) reads the same in parallel and in any
/// serial order. Byte identity is valid here for the reason `serial_order_never_changes_the_serialized_report`
/// gives (no time in the report, every map ordered by key, `agents` in creation order) and because a single seat
/// fails or rotates; a divergence is a finding, never a reason to loosen the assertion.
#[tokio::test(start_paused = true)]
async fn serial_and_parallel_reports_match_for_a_failed_or_a_rotated_seat() {
    let modes = [
        DispatchMode::Parallel,
        serial(),
        DispatchMode::Serial(
            SerialOrder::new([AgentName::Balthasar, AgentName::Caspar, AgentName::Melchior])
                .unwrap(),
        ),
    ];
    for path in PATHS {
        let mut rendered = Vec::new();
        for mode in &modes {
            let tl = Timeline::new();
            let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
            let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
            let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
            let report = trio(&m, &b, &c, path)
                .with_dispatch_mode(mode.clone())
                .build()
                .unwrap()
                .analyze(&Mode::CodeReview, "x")
                .await
                .expect("two verdicts meet the default quorum of two");
            assert!(
                report.failed_agents.contains_key(&AgentName::Caspar),
                "{mode:?} {path:?}"
            );
            rendered.push(serde_json::to_string(&report).unwrap());
        }
        assert!(
            rendered.windows(2).all(|w| w[0] == w[1]),
            "a failed seat reads differently by mode on {path:?}"
        );
    }
    let mut rendered = Vec::new();
    for mode in &modes {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
        let zhipu = GaugedSeat::new("p-zhipu", SeatBeh::Ok, &tl);
        let report = trio_with_one_candidate(&m, &b, &c, &zhipu)
            .with_dispatch_mode(mode.clone())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await
            .expect("Caspar's rotation answered");
        assert_eq!(
            report.rotations[&AgentName::Caspar].model_used,
            "p-zhipu",
            "{mode:?}"
        );
        rendered.push(serde_json::to_string(&report).unwrap());
    }
    assert!(
        rendered.windows(2).all(|w| w[0] == w[1]),
        "a rotated seat reads differently by mode"
    );
}

#[tokio::test(start_paused = true)]
async fn serial_min_agents_zero_is_one_and_dispatches_every_seat() {
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Fail503, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Fail503, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
    let r = with_min_agents(trio(&m, &b, &c, Path::Plain), 0)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, required, partial) = insufficient(r);
    assert_eq!((succeeded, required), (0, 1));
    assert!(partial.not_dispatched.is_empty());
    assert_eq!((c.calls(), m.calls(), b.calls()), (1, 1, 1));
}

#[tokio::test(start_paused = true)]
async fn serial_crate_defect_aborts_before_the_next_seat() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::NoGeneration, &tl);
        let r = trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        assert!(
            matches!(r, Err(MagiError::CrateDefect { .. })),
            "{path:?}: {r:?}"
        );
        assert_eq!(m.calls() + b.calls(), 0, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn serial_endpoint_down_takes_precedence_and_stops_dispatch() {
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Network, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Network, &tl);
    let r = trio(&m, &b, &c, Path::Rotating)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    assert!(matches!(r, Err(MagiError::EndpointDown { .. })), "{r:?}");
    assert_eq!(b.calls(), 0);
}

// ---- the two aborts name the seats they never dispatched ----

// Returns `(succeeded, required, partial)`, the same shape as `insufficient`.
fn endpoint_down(
    result: Result<crate::reporting::MagiReport, MagiError>,
) -> (usize, usize, PartialRun) {
    match result {
        Err(MagiError::EndpointDown {
            succeeded,
            required,
            partial,
            ..
        }) => (succeeded, required, *partial),
        other => panic!("expected EndpointDown, got {other:?}"),
    }
}

fn crate_defect_partial(result: Result<crate::reporting::MagiReport, MagiError>) -> PartialRun {
    match result {
        Err(MagiError::CrateDefect { partial, .. }) => *partial,
        other => panic!("expected CrateDefect, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn serial_endpoint_down_names_the_undispatched_seats() {
    // Serial order is Caspar, Melchior, Balthasar. The endpoint-down latch needs two distinct lineages
    // failing at the connection level, so it trips after the SECOND seat; Balthasar is the one never sent.
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Network, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Network, &tl);
    let r = trio(&m, &b, &c, Path::Rotating)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, required, partial) = endpoint_down(r);
    // no verdict yet, default quorum 2
    assert_eq!((succeeded, required), (0, 2));
    assert_eq!(
        partial.not_dispatched.into_iter().collect::<Vec<_>>(),
        [AgentName::Balthasar]
    );
    assert_eq!((c.calls(), m.calls(), b.calls()), (1, 1, 0));
}

// ---- EndpointDown counts ----

#[tokio::test(start_paused = true)]
async fn parallel_endpoint_down_reports_the_verdicts_already_joined() {
    // Parallel joins in creation order (Melchior, Balthasar, Caspar). After Melchior 0 + 2 pending and after
    // Balthasar 1 + 1 pending still reach 2; after Caspar 1 + 0 does not, with the latch set by the two
    // Network lineages. So the error is cut holding ONE verdict: `succeeded` is 1, not 0.
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Network, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Network, &tl);
    let r = trio(&m, &b, &c, Path::Rotating)
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, required, partial) = endpoint_down(r);
    assert_eq!((succeeded, required), (1, 2));
    assert!(partial.not_dispatched.is_empty());
    assert_eq!((m.calls(), b.calls(), c.calls()), (1, 1, 1));
}

#[tokio::test(start_paused = true)]
async fn serial_endpoint_down_reports_the_effective_min_agents() {
    // A configured 0 is 1 (src/consensus.rs:229). Serial order Caspar, Melchior, Balthasar, all Network:
    // the latch is set after Melchior, but 0 + 1 pending still reaches 1, so Balthasar is dispatched;
    // after it 0 + 0 does not. `required` is the EFFECTIVE quorum, as in `InsufficientAgents`.
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Network, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Network, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Network, &tl);
    let r = with_min_agents(trio(&m, &b, &c, Path::Rotating), 0)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await;
    let (succeeded, required, partial) = endpoint_down(r);
    assert_eq!((succeeded, required), (0, 1));
    assert!(partial.not_dispatched.is_empty());
    assert_eq!((c.calls(), m.calls(), b.calls()), (1, 1, 1));
}

#[tokio::test(start_paused = true)]
async fn serial_crate_defect_names_the_undispatched_seats() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::NoGeneration, &tl);
        let r = trio(&m, &b, &c, path)
            .with_dispatch_mode(serial())
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        let partial = crate_defect_partial(r);
        assert_eq!(
            partial.not_dispatched.into_iter().collect::<Vec<_>>(),
            [AgentName::Balthasar, AgentName::Melchior],
            "{path:?}"
        );
        assert_eq!(m.calls() + b.calls(), 0, "{path:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn parallel_abort_leaves_not_dispatched_empty() {
    for path in PATHS {
        let tl = Timeline::new();
        let m = GaugedSeat::new("m-melchior", SeatBeh::Ok, &tl);
        let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
        let c = GaugedSeat::new("m-caspar", SeatBeh::NoGeneration, &tl);
        let r = trio(&m, &b, &c, path)
            .build()
            .unwrap()
            .analyze(&Mode::CodeReview, "x")
            .await;
        assert!(
            crate_defect_partial(r).not_dispatched.is_empty(),
            "{path:?}"
        );
        assert_eq!((m.calls(), b.calls(), c.calls()), (1, 1, 1), "{path:?}");
    }
}

// -- the dispatcher itself, with a collector that aborts on the first seat it folds in --

/// Aborts on the first seat it folds in, like a collector whose endpoint-down latch trips at once.
struct AbortFirst;

impl SeatCollector<bool> for AbortFirst {
    async fn absorb(
        &mut self,
        _name: AgentName,
        _joined: Result<bool, tokio::task::JoinError>,
        _pending: usize,
    ) -> AfterSeat {
        // `succeeded`/`required`
        AfterSeat::Abort(MagiError::EndpointDown {
            lineages: Vec::new(),
            succeeded: 0,
            required: 2,
            partial: Box::default(),
        })
    }
    fn succeeded(&self) -> usize {
        0
    }
    async fn quorum_failure(&mut self) -> QuorumFailure {
        QuorumFailure::Insufficient
    }
    fn try_skip(&mut self, _name: AgentName, _endpoint: Option<&EndpointId>, _model: &str) -> bool {
        false
    }
    fn take_partial(&mut self) -> PartialRun {
        PartialRun::default()
    }
}

fn creation_order_jobs() -> Vec<SeatJob<bool>> {
    [AgentName::Melchior, AgentName::Balthasar, AgentName::Caspar]
        .into_iter()
        .map(|name| SeatJob {
            name,
            endpoint: None,
            model: String::new(),
            run: Box::pin(async { true }),
        })
        .collect()
}

/// Counts how often the dispatcher asks whether to skip a seat; never skips.
#[derive(Default)]
struct SkipProbe {
    queries: usize,
    ok: usize,
}

impl SeatCollector<bool> for SkipProbe {
    async fn absorb(
        &mut self,
        _name: AgentName,
        joined: Result<bool, tokio::task::JoinError>,
        _pending: usize,
    ) -> AfterSeat {
        if matches!(joined, Ok(true)) {
            self.ok += 1;
        }
        AfterSeat::Continue
    }
    fn succeeded(&self) -> usize {
        self.ok
    }
    async fn quorum_failure(&mut self) -> QuorumFailure {
        QuorumFailure::Insufficient
    }
    fn try_skip(&mut self, _name: AgentName, _endpoint: Option<&EndpointId>, _model: &str) -> bool {
        self.queries += 1;
        false
    }
    fn take_partial(&mut self) -> PartialRun {
        PartialRun::default()
    }
}

#[tokio::test]
async fn try_skip_is_asked_once_per_seat_in_serial_and_never_in_parallel() {
    let mut probe = SkipProbe::default();
    let _ = SeatDispatcher::new(&serial(), 2)
        .run(creation_order_jobs(), &mut probe)
        .await;
    assert_eq!(probe.queries, 3, "serial asks before each launch");
    let mut probe = SkipProbe::default();
    let _ = SeatDispatcher::new(&DispatchMode::Parallel, 2)
        .run(creation_order_jobs(), &mut probe)
        .await;
    assert_eq!(
        probe.queries, 0,
        "parallel never asks: the skip must not leak into the parallel arm"
    );
}

#[tokio::test(start_paused = true)]
async fn run_attaches_not_dispatched_to_a_collector_abort() {
    // Serial default order is Caspar first, so the two seats left pending are Balthasar and Melchior
    // (BTreeSet order). Parallel has already spawned all three: nothing is undispatched.
    let cases: [(DispatchMode, Vec<AgentName>); 2] = [
        (serial(), vec![AgentName::Balthasar, AgentName::Melchior]),
        (DispatchMode::Parallel, vec![]),
    ];
    for (mode, expected) in cases {
        let err = SeatDispatcher::new(&mode, 2)
            .run(creation_order_jobs(), &mut AbortFirst)
            .await
            .unwrap_err();
        match err {
            MagiError::EndpointDown { partial, .. } => {
                assert_eq!(
                    partial.not_dispatched.into_iter().collect::<Vec<_>>(),
                    expected,
                    "{mode:?}"
                );
            }
            other => panic!("expected EndpointDown, got {other:?}"),
        }
    }
}

// A counting collector. `abort_first` reproduces AbortFirst's
// exit (the same EndpointDown it builds); otherwise it continues and counts `Ok(true)` as a verdict.
struct Counted {
    abort_first: bool,
    ok: usize,
    took: usize,
}

impl Counted {
    fn new(abort_first: bool) -> Self {
        Self {
            abort_first,
            ok: 0,
            took: 0,
        }
    }
}

impl SeatCollector<bool> for Counted {
    async fn absorb(
        &mut self,
        _name: AgentName,
        joined: Result<bool, tokio::task::JoinError>,
        _pending: usize,
    ) -> AfterSeat {
        if self.abort_first {
            return AfterSeat::Abort(MagiError::EndpointDown {
                lineages: Vec::new(),
                succeeded: 0,
                required: 2,
                partial: Box::default(),
            });
        }
        if matches!(joined, Ok(true)) {
            self.ok += 1;
        }
        AfterSeat::Continue
    }
    fn succeeded(&self) -> usize {
        self.ok
    }
    async fn quorum_failure(&mut self) -> QuorumFailure {
        QuorumFailure::Insufficient
    }
    fn try_skip(&mut self, _name: AgentName, _endpoint: Option<&EndpointId>, _model: &str) -> bool {
        false
    }
    fn take_partial(&mut self) -> PartialRun {
        self.took += 1;
        PartialRun::default()
    }
}

fn jobs_returning(verdict: bool) -> Vec<SeatJob<bool>> {
    [AgentName::Melchior, AgentName::Balthasar, AgentName::Caspar]
        .into_iter()
        .map(|name| SeatJob {
            name,
            endpoint: None,
            model: String::new(),
            run: Box::pin(async move { verdict }),
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn take_partial_is_called_once_on_every_error_exit_and_never_on_success() {
    for mode in [serial(), DispatchMode::Parallel] {
        // Exit 1: a collector Abort.
        let mut aborting = Counted::new(true);
        let err = SeatDispatcher::new(&mode, 2)
            .run(jobs_returning(true), &mut aborting)
            .await
            .unwrap_err();
        assert!(
            matches!(err, MagiError::EndpointDown { .. }),
            "{mode:?}: {err:?}"
        );
        assert_eq!(aborting.took, 1, "one call on the Abort exit ({mode:?})");

        // Exit 2 (serial: the early quorum cut after the second seat) and exit 3 (parallel: the end-of-run check).
        let mut failing = Counted::new(false);
        let err = SeatDispatcher::new(&mode, 2)
            .run(jobs_returning(false), &mut failing)
            .await
            .unwrap_err();
        assert!(
            matches!(err, MagiError::InsufficientAgents { .. }),
            "{mode:?}: {err:?}"
        );
        assert_eq!(failing.took, 1, "one call on the quorum exit ({mode:?})");

        // Exit 4: `min_agents` above the seat count. In serial the dispatcher refuses it before the first dispatch, in
        // `refuse_unreachable_quorum`, before any collector exists; in parallel that check passes and `run`'s
        // end-of-run check fires.
        let mut unreachable = Counted::new(false);
        let dispatcher = SeatDispatcher::new(&mode, 4);
        let err = match dispatcher.refuse_unreachable_quorum() {
            Err(err) => err,
            Ok(()) => dispatcher
                .run(jobs_returning(true), &mut unreachable)
                .await
                .unwrap_err(),
        };
        let expected_took = usize::from(!matches!(mode, DispatchMode::Serial(_)));
        assert_eq!(
            unreachable.took, expected_took,
            "serial refuses before any collector exists ({mode:?})"
        );
        match err {
            MagiError::InsufficientAgents { partial, .. } => {
                let expected: BTreeSet<AgentName> = match mode {
                    DispatchMode::Serial(_) => {
                        [AgentName::Melchior, AgentName::Balthasar, AgentName::Caspar].into()
                    }
                    _ => BTreeSet::new(),
                };
                assert_eq!(partial.not_dispatched, expected, "{mode:?}");
                assert_eq!(
                    unreachable.ok,
                    if expected.is_empty() { 3 } else { 0 },
                    "{mode:?}"
                );
            }
            other => panic!("{mode:?}: expected InsufficientAgents, got {other:?}"),
        }

        // Success: no error, nothing taken.
        let mut passing = Counted::new(false);
        SeatDispatcher::new(&mode, 2)
            .run(jobs_returning(true), &mut passing)
            .await
            .unwrap();
        assert_eq!(
            passing.took, 0,
            "a run that reached its quorum builds no error and takes nothing ({mode:?})"
        );
    }
}

/// A collector whose verdict count lives in the state `take_partial` drains, as the trait
/// allows: after the drain it reports zero verdicts.
#[derive(Default)]
struct DrainsCount {
    ok: usize,
}

impl SeatCollector<bool> for DrainsCount {
    async fn absorb(
        &mut self,
        _name: AgentName,
        joined: Result<bool, tokio::task::JoinError>,
        _pending: usize,
    ) -> AfterSeat {
        if matches!(joined, Ok(true)) {
            self.ok += 1;
        }
        AfterSeat::Continue
    }
    fn succeeded(&self) -> usize {
        self.ok
    }
    async fn quorum_failure(&mut self) -> QuorumFailure {
        QuorumFailure::Insufficient
    }
    fn try_skip(&mut self, _name: AgentName, _endpoint: Option<&EndpointId>, _model: &str) -> bool {
        false
    }
    fn take_partial(&mut self) -> PartialRun {
        self.ok = 0;
        PartialRun::default()
    }
}

// The quorum error reports the verdicts counted BEFORE the partial run is taken: a collector
// may drain its state in `take_partial`, so reading `succeeded()` afterwards would report zero.
// Parallel, one verdict out of three, `min_agents = 2`: the end-of-run check fails with 1 verdict.
#[tokio::test(start_paused = true)]
async fn the_quorum_error_counts_verdicts_before_the_partial_run_is_taken() {
    let jobs: Vec<SeatJob<bool>> = [
        (AgentName::Melchior, true),
        (AgentName::Balthasar, false),
        (AgentName::Caspar, false),
    ]
    .into_iter()
    .map(|(name, verdict)| SeatJob {
        name,
        endpoint: None,
        model: String::new(),
        run: Box::pin(async move { verdict }),
    })
    .collect();
    let err = SeatDispatcher::new(&DispatchMode::Parallel, 2)
        .run(jobs, &mut DrainsCount::default())
        .await
        .unwrap_err();
    match err {
        MagiError::InsufficientAgents {
            succeeded,
            required,
            ..
        } => assert_eq!((succeeded, required), (1, 2)),
        other => panic!("expected InsufficientAgents, got {other:?}"),
    }
}

// ---- Rotation across seats in serial ----

#[tokio::test(start_paused = true)]
async fn serial_rotation_never_picks_a_lineage_condemned_by_an_earlier_seat() {
    let tl = Timeline::new();
    let m = GaugedSeat::new("m-melchior", SeatBeh::Fail503, &tl);
    let b = GaugedSeat::new("m-balthasar", SeatBeh::Ok, &tl);
    let c = GaugedSeat::new("m-caspar", SeatBeh::Fail503, &tl);
    let ds_alt = GaugedSeat::new("p-deepseek-alt", SeatBeh::Ok, &tl);
    let pool = FallbackPool::builder()
        .push(
            GaugedSeat::new("p-zhipu", SeatBeh::Ok, &tl),
            Lineage::new("zhipu"),
        )
        .push(
            Arc::clone(&ds_alt) as Arc<dyn LlmProvider>,
            Lineage::new("deepseek"),
        )
        .push(
            GaugedSeat::new("p-qwen", SeatBeh::Ok, &tl),
            Lineage::new("qwen"),
        )
        .max_rotations(2)
        .build();
    let report = trio(&m, &b, &c, Path::Plain)
        .with_fallback_pool(pool)
        .with_dispatch_mode(serial())
        .build()
        .unwrap()
        .analyze(&Mode::CodeReview, "x")
        .await
        .unwrap();
    // Caspar ran first, failed on HTTP 503 and condemned `deepseek` run-wide, then took `zhipu`.
    assert_eq!(report.rotations[&AgentName::Caspar].model_used, "p-zhipu");
    assert!(crate::test_support::report_run_failed(&report).contains(&Lineage::new("deepseek")));
    // Melchior failed next: `zhipu` is held, `deepseek` is condemned, so it must land on `qwen`.
    assert_eq!(report.rotations[&AgentName::Melchior].model_used, "p-qwen");
    assert_eq!(ds_alt.calls(), 0);
}
