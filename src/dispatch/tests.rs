// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! Behaviour of `Magi::analyze` across dispatch modes and both dispatch paths.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;

use crate::error::ProviderError;
use crate::orchestrator::{DispatchMode, Magi, MagiBuilder, SerialOrder};
use crate::provider::{Completion, CompletionConfig, LlmProvider};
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
    RetryAfter30,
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
            SeatBeh::Ok => Ok(Completion::new(valid_verdict_for_current_agent())),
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

// ---- Task 3 ----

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

// ---- Task 4 ----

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

// ---- Task 5 ----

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
