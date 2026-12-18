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
use crate::orchestrator::MagiBuilder;
use crate::provider::{Completion, CompletionConfig, LlmProvider};
use crate::rotation::{FallbackPool, Lineage};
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
}
impl Timeline {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    fn push(&self, e: Event) {
        self.events.lock().unwrap().push(e);
    }
}

#[derive(Clone, Copy)]
enum SeatBeh {
    Ok,
    Hang,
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
    dropped: Arc<AtomicUsize>,
}
impl GaugedSeat {
    fn new(model: &str, beh: SeatBeh, tl: &Arc<Timeline>) -> Arc<Self> {
        Arc::new(Self {
            model: model.into(),
            beh,
            tl: Arc::clone(tl),
            dropped: Arc::default(),
        })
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
        self.tl.push(Event::CompletionStart(self.model.clone()));
        self.tl.completions.enter();
        let flag = DropFlag(Some(Arc::clone(&self.dropped)));
        tokio::time::sleep(HOLD).await;
        let out = match self.beh {
            SeatBeh::Ok => Ok(Completion::new(valid_verdict_for_current_agent())),
            SeatBeh::Hang => {
                std::future::pending::<()>().await;
                unreachable!()
            }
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
