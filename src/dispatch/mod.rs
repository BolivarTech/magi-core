// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Seat dispatch shared by both `analyze()` paths.
//!
//! The run with and without a fallback pool used to carry its own spawn loop, its own join
//! loop and its own quorum check. This module owns those three steps once: each path hands
//! [`SeatDispatcher::run`] the futures that run its seats ([`SeatJob`]) and a
//! [`SeatCollector`] that folds each finished seat into that path's outcome. What differs
//! between the paths (rotation telemetry, the endpoint-down and crate-defect latches) lives
//! in the collector; how seats are launched, awaited, cancelled and counted lives here.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;

use tokio::task::{AbortHandle, JoinError};

use crate::error::{MagiError, PartialRun};
use crate::orchestrator::{DispatchMode, QuorumFailure, SerialOrder, quorum_reachable};
use crate::provider::EndpointId;
use crate::schema::AgentName;

#[cfg(test)]
mod tests;

/// One seat ready to run: its name and the future that runs it, owning its inputs.
///
/// Building a job has no side effects: everything a seat reserves or records (its lineage
/// slot, registry writes, telemetry) happens inside `run`, on its first poll. A job that is
/// never launched is dropped without having touched anything.
pub(crate) struct SeatJob<T> {
    /// The seat this job runs.
    pub(crate) name: AgentName,
    /// The endpoint of the seat's primary provider, when it reports one
    /// ([`LlmProvider::endpoint`](crate::provider::LlmProvider::endpoint)). Read only by the
    /// serial loop, which hands it to [`SeatCollector::try_skip`] before launching the seat.
    pub(crate) endpoint: Option<EndpointId>,
    /// The model of the seat's primary provider ([`LlmProvider::model`](crate::provider::LlmProvider::model)).
    /// Read only by the serial loop, which hands it to [`SeatCollector::try_skip`] with
    /// `endpoint`.
    pub(crate) model: String,
    /// The seat's whole dispatch, boxed so both paths' futures share one type.
    pub(crate) run: Pin<Box<dyn Future<Output = T> + Send + 'static>>,
}

/// What a collector decides after folding in one seat.
pub(crate) enum AfterSeat {
    /// Keep going: the next seat is joined (or launched).
    Continue,
    /// Abandon the run with this error; every seat still in flight is cancelled.
    Abort(MagiError),
}

/// The per-path half of a dispatch: how a finished seat is folded into the run.
pub(crate) trait SeatCollector<T> {
    /// Folds one joined seat in.
    ///
    /// # Parameters
    /// - `name`: the seat that finished.
    /// - `joined`: its output, or `Err` when the seat's task panicked or was aborted.
    /// - `pending`: the seats that can still add a verdict after this one, never counting
    ///   this one. In parallel, the seats not yet joined (all already spawned); in serial,
    ///   the seats not yet spawned (their jobs are already built, none of them is in
    ///   flight). The quorum rule reads `succeeded() + pending`, so the same number means
    ///   "how many more verdicts are possible" in both modes.
    ///
    /// # Returns
    /// [`AfterSeat::Abort`] to end the run with an error, [`AfterSeat::Continue`] otherwise.
    fn absorb(
        &mut self,
        name: AgentName,
        joined: Result<T, JoinError>,
        pending: usize,
    ) -> impl Future<Output = AfterSeat> + Send;

    /// Seats that produced a valid verdict so far.
    fn succeeded(&self) -> usize;

    /// What the collector saw that decides WHICH quorum error ends the run: the endpoints that
    /// refused the account and the endpoint-down latch.
    ///
    /// Called once, by [`SeatDispatcher::run`], at the point where it builds the quorum error
    /// (early quorum cut in serial, end of run in both modes), before it takes the partial run.
    /// The check before the first dispatch is [`SeatDispatcher::refuse_unreachable_quorum`]'s
    /// and never reaches a collector. Asking this before taking the partial run is a convention
    /// with no load-bearing effect today: no collector's answer reads what the partial run
    /// moves out. A new collector whose answer does read it has to revisit that order in the
    /// same change.
    ///
    /// No default: every collector states what it tracks; one that tracks neither returns
    /// [`QuorumFailure::Insufficient`] explicitly. It is `async` for the same reason as
    /// [`SeatCollector::absorb`]: the rotating path reads its registry with `.await`.
    fn quorum_failure(&mut self) -> impl Future<Output = QuorumFailure> + Send;

    /// Asked by [`SeatDispatcher::run`], in serial only, before it spawns `name`.
    ///
    /// # Parameters
    /// - `name`: the seat about to be launched.
    /// - `endpoint`: the endpoint of that seat's primary provider ([`SeatJob::endpoint`]).
    /// - `model`: the model of that seat's primary provider ([`SeatJob::model`]).
    ///
    /// # Returns
    /// `false`: launch the seat as usual. `true`: the collector has ALREADY folded the seat in
    /// as failed, with its cause and its refusal mark recorded in the collector's own typed
    /// state (no synthetic `T` is built). The job is then dropped without being polled, and
    /// `run` counts the seat as joined and failed: `pending` drops by one exactly as after
    /// [`SeatCollector::absorb`], and only then does the early quorum check run. A skipped seat
    /// counts as failed, never as [`PartialRun::not_dispatched`].
    ///
    /// Despite its name this is not a pure query: answering `true` without having recorded the
    /// seat's failure leaves the seat in neither count, and the run's error would name no cause
    /// for it. The collector that skips (the non-rotating one) pins both of its folds with tests that
    /// read the skipped seat's cause in the run's error.
    ///
    /// Never asked in parallel: every seat is already in flight before the first one is
    /// joined, so there is no later launch to save.
    ///
    /// No default, like [`SeatCollector::quorum_failure`], but for a different reason. There
    /// the missing default is load-bearing: a forgotten `Insufficient` would misreport an
    /// account refusal. Here it is uniformity only: a default `false` would be conservative,
    /// since it skips nothing.
    fn try_skip(&mut self, name: AgentName, endpoint: Option<&EndpointId>, model: &str) -> bool;

    /// Hands over what the collector knows about the seats, by value.
    ///
    /// `run` calls it exactly once on every error exit (a collector `Abort`, the serial quorum
    /// cut, the end-of-run quorum check) and never on a run that reached its quorum. The check
    /// before the first dispatch belongs to `SeatDispatcher::refuse_unreachable_quorum`, which
    /// runs before any collector exists. An implementation may drain its state, so a second
    /// call would hand over an empty value: that is why `run` has a single call site. `run`
    /// reads [`SeatCollector::succeeded`] before this call, so a drain may empty the state that
    /// count comes from.
    /// No default: a collector that tracked nothing returns `PartialRun::default()` explicitly.
    ///
    /// The dispatcher owns [`PartialRun::not_dispatched`]: only it knows which jobs it never
    /// spawned, and `run` overwrites that field with its own set after this call. A collector
    /// leaves it empty; anything it puts there is discarded.
    ///
    /// The "once per error exit" count is pinned by a test, not by the type: a new error exit
    /// of `run` adds its case to the counting test in the same change. Without it, the new
    /// exit would build its error with an empty `PartialRun`, which reads as "unknown" rather
    /// than failing loudly.
    fn take_partial(&mut self) -> PartialRun;
}

/// Why a run stopped with an error instead of returning its verdicts.
enum Stop {
    /// The collector abandoned the run with this error.
    Abort(MagiError),
    /// The quorum can no longer be reached.
    QuorumUnreachable,
}

/// A run that ends in error: why, and which seats were never launched.
///
/// Built by the two join loops (and by the end-of-run check) and turned into the returned
/// error in one place, [`SeatDispatcher::run`], so every error exit carries the same
/// [`PartialRun`].
struct Cut {
    /// The reason the run stopped.
    stop: Stop,
    /// Seats whose jobs were never spawned (always empty in parallel).
    not_dispatched: BTreeSet<AgentName>,
}

/// Aborts every task it holds when dropped, so a cancelled run leaves no seat behind.
struct AbortGuard(Vec<AbortHandle>);

impl Drop for AbortGuard {
    fn drop(&mut self) {
        for handle in &self.0 {
            handle.abort();
        }
    }
}

/// Launches a run's seats, joins them, and enforces the quorum: after each seat in serial
/// mode, and at the end of the run in both modes.
pub(crate) struct SeatDispatcher<'a> {
    /// How seats are launched: all at once, or one at a time in a given order.
    mode: &'a DispatchMode,
    /// The effective quorum: the consensus engine's `min_agents`, already at least 1.
    min_agents: usize,
}

impl<'a> SeatDispatcher<'a> {
    /// Creates a dispatcher for a run whose quorum is `min_agents`.
    ///
    /// # Parameters
    /// - `mode`: the run's dispatch mode.
    /// - `min_agents`: the consensus engine's effective minimum (never 0).
    pub(crate) fn new(mode: &'a DispatchMode, min_agents: usize) -> Self {
        Self { mode, min_agents }
    }

    /// Runs `jobs` (given in creation order), folding each into `collector`.
    ///
    /// In [`DispatchMode::Parallel`] every job is spawned up front and joined in the order
    /// given, so all seats are in flight at once. In [`DispatchMode::Serial`] the jobs run in
    /// the order's sequence, each spawned only after the previous one was joined, so at most
    /// one seat is in flight. Either way each seat runs in its own task, so a panic reaches
    /// the collector as a [`JoinError`] instead of unwinding the run, and dropping the
    /// returned future aborts the seat (or seats) still running; in serial, no later seat
    /// starts.
    ///
    /// # The quorum cut (serial only)
    ///
    /// In serial mode the quorum is checked again after every seat, once the collector has
    /// folded it in. By then the seat has spent its retries and rotations, so a primary that
    /// failed and then recovered on a fallback counts as a success. When
    /// `succeeded + pending < min_agents` no seat still to come can rescue the run: nothing
    /// more is dispatched, the seats left are named in [`PartialRun::not_dispatched`], and the
    /// run returns [`MagiError::InsufficientAgents`] right away. The time those seats would
    /// have taken is saved, which is why the serial wall-clock formula on
    /// [`DispatchMode::Serial`] is an upper bound.
    ///
    /// The cut is arithmetic and nothing else. It can still dispatch a seat whose remaining
    /// lineages are all condemned, as long as the count says the quorum is reachable: that
    /// costs at most the wall clock of that seat, and telling it apart would couple the
    /// dispatcher to the rotation state.
    ///
    /// `min_agents` arrives already effective, so a configured `0` counts as `1`: with every
    /// seat failing, all three are dispatched and the error says `1 required`.
    ///
    /// A run whose quorum is unreachable before any seat runs never gets here in serial
    /// mode: [`SeatDispatcher::refuse_unreachable_quorum`] refuses it first. Parallel mode has
    /// no cut at all: every seat is already in flight, and the end-of-run check gives the
    /// same error.
    ///
    /// # Precedence
    ///
    /// A collector's [`AfterSeat::Abort`] is returned before the quorum cut is considered, in
    /// both modes. Either way the error leaves through one place, which attaches the
    /// [`PartialRun`] with [`MagiError::with_partial`].
    ///
    /// Cost: O(seats) spawns and joins; the collector decides what each join costs.
    ///
    /// # Errors
    /// - the collector's [`AfterSeat::Abort`] error, the moment it is returned, with its
    ///   `partial` filled: in serial, the seats not yet spawned; in parallel, none;
    /// - when the quorum is cut in serial mode (see above) or when the run ends with
    ///   `collector.succeeded() < min_agents` (both tests are `!quorum_reachable(..)`, the
    ///   crate's single statement of the quorum rule): the error
    ///   [`SeatCollector::quorum_failure`] classifies, with `succeeded`,
    ///   `required: min_agents` and `partial`. That is [`MagiError::AccountRefused`] when a seat
    ///   without a verdict saw an endpoint refuse the account, [`MagiError::EndpointDown`] when
    ///   the endpoint-down latch is set, and [`MagiError::InsufficientAgents`] otherwise.
    ///
    /// # Precondition
    /// `jobs` holds exactly one job per seat, in creation order (Melchior, Balthasar,
    /// Caspar): both call sites build them from `AgentFactory`, which always yields the
    /// three.
    pub(crate) async fn run<T, C>(
        &self,
        jobs: Vec<SeatJob<T>>,
        collector: &mut C,
    ) -> Result<(), MagiError>
    where
        T: Send + 'static,
        C: SeatCollector<T> + Send,
    {
        let joined = match self.mode {
            DispatchMode::Parallel => Self::join_all_at_once(jobs, collector).await,
            DispatchMode::Serial(order) => self.join_one_at_a_time(order, jobs, collector).await,
        };
        let cut = match joined {
            Some(cut) => cut,
            None if !quorum_reachable(collector.succeeded(), 0, self.min_agents) => Cut {
                stop: Stop::QuorumUnreachable,
                not_dispatched: BTreeSet::new(),
            },
            None => return Ok(()),
        };
        let failure = match cut.stop {
            Stop::Abort(err) => Err(err),
            Stop::QuorumUnreachable => Ok(collector.quorum_failure().await),
        };
        // Counted before the drain: `take_partial` may empty the state `succeeded` reads.
        let succeeded = collector.succeeded();
        let mut partial = collector.take_partial();
        partial.not_dispatched = cut.not_dispatched;
        Err(match failure {
            Err(err) => err.with_partial(partial),
            Ok(failure) => failure.into_error(succeeded, self.min_agents, partial),
        })
    }

    /// Refuses a serial run whose quorum is unreachable before anything is spent.
    ///
    /// In serial mode, when `min_agents` exceeds the seats the run can dispatch, returns
    /// [`MagiError::InsufficientAgents`] `{ succeeded: 0, required: min_agents, partial }`
    /// with every seat of the serial order in `partial.not_dispatched`. Both dispatch paths
    /// call it first: before building any job and, on the rotating path, before the
    /// preflight, so a refused run sends no probe and no completion. In parallel mode it
    /// always returns `Ok(())`: an unreachable quorum still runs the preflight and every
    /// seat, and fails at the end of the run.
    ///
    /// The seats are counted with [`SerialOrder::seats`], because no job exists yet. That is
    /// exact while every run builds one job per seat of the order; if it ever stopped being
    /// true, the cut inside [`SeatDispatcher::run`] would still return the right error, only
    /// after the preflight.
    ///
    /// # Errors
    /// [`MagiError::InsufficientAgents`], as above. O(1); no I/O.
    pub(crate) fn refuse_unreachable_quorum(&self) -> Result<(), MagiError> {
        let DispatchMode::Serial(order) = self.mode else {
            return Ok(());
        };
        let seats = order.seats();
        if quorum_reachable(0, seats.len(), self.min_agents) {
            return Ok(());
        }
        Err(MagiError::InsufficientAgents {
            succeeded: 0,
            required: self.min_agents,
            partial: Box::new(PartialRun {
                not_dispatched: seats.into_iter().collect(),
                ..PartialRun::default()
            }),
        })
    }

    /// Spawns every job up front and joins them in the order given.
    ///
    /// # Returns
    /// `Some` with the collector's [`AfterSeat::Abort`] error the moment it is returned
    /// (nothing is undispatched: every seat was already spawned); `None` once every seat
    /// was folded in.
    async fn join_all_at_once<T, C>(jobs: Vec<SeatJob<T>>, collector: &mut C) -> Option<Cut>
    where
        T: Send + 'static,
        C: SeatCollector<T> + Send,
    {
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|job| (job.name, tokio::spawn(job.run)))
            .collect();
        let _guard = AbortGuard(handles.iter().map(|(_, h)| h.abort_handle()).collect());

        let total = handles.len();
        for (index, (name, handle)) in handles.into_iter().enumerate() {
            let pending = total - index - 1;
            if let AfterSeat::Abort(err) = collector.absorb(name, handle.await, pending).await {
                return Some(Cut {
                    stop: Stop::Abort(err),
                    not_dispatched: BTreeSet::new(),
                });
            }
        }
        None
    }

    /// Spawns one job at a time in `order`, joining each before the next is spawned.
    ///
    /// Each seat gets its own task, registered in the abort guard before it is awaited, so a
    /// panic is isolated and a dropped run aborts the seat in flight. Awaiting the seat's
    /// future inline would lose both.
    ///
    /// After each seat, an [`AfterSeat::Abort`] stops the run first; otherwise the quorum
    /// cut stops it when `!quorum_reachable(succeeded, pending, min_agents)`.
    ///
    /// Cost: O(seats²) to find each seat's job among at most three.
    ///
    /// # Returns
    /// `Some` with the reason and the seats not yet spawned (dropped without having run)
    /// when the run stops early; `None` once every seat was folded in.
    async fn join_one_at_a_time<T, C>(
        &self,
        order: &SerialOrder,
        mut jobs: Vec<SeatJob<T>>,
        collector: &mut C,
    ) -> Option<Cut>
    where
        T: Send + 'static,
        C: SeatCollector<T> + Send,
    {
        let mut guard = AbortGuard(Vec::with_capacity(jobs.len()));
        for seat in order.seats() {
            let Some(position) = jobs.iter().position(|job| job.name == seat) else {
                continue;
            };
            let job = jobs.swap_remove(position);
            // Counted AFTER the job left `jobs`, on both branches below: a skipped seat is a
            // joined, failed seat, so the quorum check sees one pending seat fewer. Passing the
            // count from before the skip would let the check dispatch one seat too many. The
            // skip is asked here, inside the serial loop only (see `SeatCollector::try_skip`).
            let pending = jobs.len();
            let after = if collector.try_skip(seat, job.endpoint.as_ref(), job.model.as_str()) {
                AfterSeat::Continue
            } else {
                let handle = tokio::spawn(job.run);
                guard.0.push(handle.abort_handle());
                collector.absorb(seat, handle.await, pending).await
            };
            let stop = match after {
                AfterSeat::Abort(err) => Stop::Abort(err),
                AfterSeat::Continue
                    if !quorum_reachable(collector.succeeded(), pending, self.min_agents) =>
                {
                    Stop::QuorumUnreachable
                }
                AfterSeat::Continue => continue,
            };
            return Some(Cut {
                stop,
                not_dispatched: jobs.iter().map(|job| job.name).collect(),
            });
        }
        None
    }
}
