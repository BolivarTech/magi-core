// Author: Julian Bolivar
// Version: 4.1.0
// Date: 2026-09-11

//! The spy proxy: sits between the crate and the real backend, records every
//! request and can inject failures.
//!
//! It uses `hyper` — which `reqwest` already brings — rather than a hand-rolled
//! parser. A parser of our own would have to defend itself against chunked
//! encoding, `Expect: 100-continue`, HTTP/2 and partial reads; that is a
//! subsystem, not a support piece.
//!
//! It serves HTTP/1.1, which is what `reqwest` speaks to a plaintext endpoint.
//!
//! It NEVER produces a scenario failure: if it breaks, the run reports "cannot
//! test". Confusing "the harness broke" with "the crate broke" is the failure
//! mode this whole harness exists to eliminate.
//!
//! # Implementation notes that are not obvious from the code
//!
//! 1. `resp.bytes_stream()` needs `reqwest`'s optional `stream` feature, which
//!    is not enabled in `Cargo.toml`. [`response_chunk_stream`] gets the same
//!    streaming forward — never buffering the response body — by hand-unfolding
//!    `Response::chunk()`, which `reqwest` exposes unconditionally.
//! 2. `.map_err(|e: std::convert::Infallible| match e {})` leaves the closure's
//!    return type unconstrained. rustc's never-type fallback picks `()` for it,
//!    which then fails the `Box<dyn Error + Send + Sync>` bound one function
//!    call later, so a named function carrying an explicit return type is used
//!    instead ([`infallible_to_box`]).
//! 3. `sha256_hex` is a module-level `pub fn` rather than an associated one: it
//!    is used from two places and neither of them needs a `SpyProxy`.
//!
//! # The one invariant: this proxy never fabricates anything
//!
//! A harness that substitutes a value of its own for one it could not read
//! blames the crate for something the harness did — the exact inversion this
//! whole package exists to remove. It went wrong in four distinct places, all
//! the same way, so each is named with the guarantee that replaced it.
//!
//! * **The RECORD.** [`SpyProxy::forward_buffered`] returns
//!   `(u16, hyper::HeaderMap, Option<Vec<u8>>)`; on a failed body read the
//!   `None` routes the caller to
//!   [`with_status_only`](RequestRecord::with_status_only), so the outcome is
//!   recorded as "nothing recorded" and never as "recorded, and it was empty".
//!   An empty `Vec` would be indistinguishable from a backend that genuinely
//!   answered nothing. See `a_broken_response_read_is_not_recorded_as_an_empty_answer`.
//! * **The REQUEST.** A failed `body.collect()` in [`SpyProxy::handle`] is not
//!   forwarded as `Bytes::new()`: the backend would receive an empty request
//!   the client never sent, and the transparency comparison would then report a
//!   difference the crate never introduced. Nothing is forwarded; see
//!   `an_unreadable_request_is_not_forwarded_as_an_empty_one`.
//! * **The FALLBACKS.** Response builders do not end in
//!   `unwrap_or_else(|_| hyper::Response::new(empty_body()))`, because
//!   `hyper::Response::new` defaults to **`200`** — a builder failure would
//!   answer the crate with SUCCESS over a failure. They route through
//!   [`build_failed`]; see
//!   `a_response_the_proxy_cannot_build_is_an_error_not_a_fabricated_success`.
//!   Four of the five cannot fail today, and that is not a reason to leave them
//!   aimed the wrong way: the fifth — the injected stand-in, whose status is a
//!   `u16` the caller chooses — is reachable through
//!   [`SpyProxy::set_injection`], and the others become reachable the moment
//!   someone edits a status.
//! * **The ANSWER.** With the response body unreadable, `handle` does not reply
//!   with the real upstream status over an empty body. Both
//!   [`RECORDED_RESPONSE_PATHS`] are ones the crate parses as JSON, so that
//!   would make the crate fail to parse a body the backend had sent, with only
//!   the `degraded` latch — a second mechanism every scenario must remember to
//!   consult — between it and a verdict. It answers
//!   [`RELAY_BUILD_FAILED_STATUS`] instead: the proxy did talk to the backend
//!   and then failed to relay what came of it. The latch stays as the second
//!   line of defence. See `a_broken_response_read_is_not_answered_as_an_empty_success`.
//!
//! Three neighbours of the same class: the buffered path copies the upstream's
//! end-to-end headers (the streaming path always did), the accept loop does not
//! spin unbounded on a persistent `accept` error, and a `Method` is never
//! fabricated by `unwrap_or(POST)`.
//!
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, AtomicUsize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::Bytes;

/// The whole injection surface.
///
/// ONE variant, not a family. `FailModel` covers rotation and degradation,
/// which is the only injection any scenario in this release asks for. There is
/// no "fail the Nth request", no delays, no partial rewriting — and no fixture
/// replay either: a `ReplayModel` variant was specified, written, and then
/// removed, because nothing in any of the five milestone plans constructs one.
/// It would have shipped an untested match arm whose fixture read swallowed its
/// own error, and this enum is private to an unpublished binary, so adding the
/// variant the day a replay scenario exists costs exactly what keeping it costs
/// now — and buys certainty about its shape instead of guessing at it.
#[derive(Clone, Debug)]
pub enum Injection {
    FailModel {
        model: String,
        status: u16,
    },
    /// Answer a named model with a CAPTURED body instead of forwarding.
    ///
    /// `FailModel` can only produce a status; this scenario needs a **200 that is wrong in a
    /// specific way** — the footprint of a request the backend accepted and did not generate
    /// from. That shape cannot be provoked by asking a healthy backend nicely, and it is exactly
    /// the shape whose classification aborts a run, so replaying the captured artifact is the
    /// only way to exercise the abort without shipping a deliberately broken request.
    ReplayBody {
        model: String,
        status: u16,
        body: Vec<u8>,
    },
    /// Accept the connection and **close it without answering** when one of the
    /// named models asks for a completion.
    ///
    /// The other two variants can only produce a RESPONSE, and a response never
    /// reaches the endpoint-down latch however bad its status: that latch is fed by
    /// the crate's `is_connection`, which is true for `ProviderError::Network`
    /// alone. A connection-level failure is therefore the only shape that arms it,
    /// and R-5's two non-renounceable scenarios cannot be written without this
    /// variant.
    ///
    /// **The budget is a COUNTER, never a timer.** The first `drop_first_n`
    /// completions naming a model are cut and every one after them is forwarded
    /// normally, so a scenario that needs "fail once, then rotate" neither sleeps
    /// nor observes the product's progress — the two things that make a scenario
    /// intermittent. `u32::MAX` means "always", which is the endpoint-really-down
    /// case.
    ///
    /// **One budget size, one counter PER MODEL.** The endpoint-blip run cuts the
    /// first connection of two seats, and the dead-endpoint run cuts every
    /// connection of every model the run can dispatch; both are ONE rule over
    /// several models with the same budget, which is why the variant names a set
    /// rather than the run carrying a list of injections. The counters are separate
    /// because the budget means "the first `n` attempts OF THAT MODEL": a shared
    /// counter of one would let the first seat to connect spend the budget the
    /// scenario meant for the other, and the second seat would go through untouched
    /// while the scenario went on believing both had been cut.
    ///
    /// Each counter sits behind an `Arc` because `Injection` is `Clone`: a clone
    /// that restarted the count would cut more connections than the scenario asked
    /// for, in silence, and the extra failures would be attributed to the crate.
    DropConnection {
        drop_first_n: u32,
        dropped: BTreeMap<String, Arc<AtomicU32>>,
    },
}

impl Injection {
    /// Builds a [`Injection::DropConnection`] over `models`, every counter at zero.
    ///
    /// The counters are shared state whose starting value is part of the contract, so
    /// building the `Arc`s at each call site is one more place to get it wrong. A model
    /// named twice gets one counter, since the budget is per model and not per mention.
    ///
    /// # Parameters
    ///
    /// * `models` — the models whose completions are cut.
    /// * `drop_first_n` — how many of each model's completions to cut; `u32::MAX` is
    ///   "always".
    pub fn drop_connection(
        models: impl IntoIterator<Item = impl Into<String>>,
        drop_first_n: u32,
    ) -> Self {
        Self::DropConnection {
            drop_first_n,
            dropped: models
                .into_iter()
                .map(|m| (m.into(), Arc::new(AtomicU32::new(0))))
                .collect(),
        }
    }

    /// Every model this injection names, in a stable order.
    ///
    /// The ONE place the variants are enumerated for their models: the runner derives
    /// the injected seat from it, and a variant added without a model would have to
    /// say so here rather than be silently attributed to none.
    pub fn models(&self) -> impl Iterator<Item = &str> {
        // A `Vec` rather than two iterator types behind a `Box`: the longest list is
        // the dead-endpoint run's, a handful of names read once per run.
        let models: Vec<&str> = match self {
            Self::FailModel { model, .. } | Self::ReplayBody { model, .. } => vec![model],
            Self::DropConnection { dropped, .. } => dropped.keys().map(String::as_str).collect(),
        };
        models.into_iter()
    }
}

/// What an injection decided, for the ONE caller in `handle`.
///
/// This was `Option<(u16, Vec<u8>)>`, which can only express a RESPONSE. Cutting a
/// connection is not a response with a special status — it is the absence of one —
/// and encoding it as, say, status `0` would put a value that is not an HTTP status
/// into a field documented as the status the client received. `magi-core` deleted its
/// own `PARSE_FAILURE_STATUS = 0` in 4.0.0 for exactly that reason, and the fix is not
/// worth undoing one directory away.
enum Injected {
    /// Answer with this status and body, without forwarding.
    Respond { status: u16, payload: Vec<u8> },
    /// Close the connection without writing anything.
    Drop,
}

/// Returned by `handle` to make `hyper` abort the connection.
///
/// The service's error type used to be `Infallible`, which is how the proxy said it
/// always produces a response. It no longer always does: an error out of the service
/// is what makes `serve_connection` shut the socket down **without writing a status
/// line**, which is the only thing the crate's `is_connection` accepts.
///
/// It is not a harness failure and does not latch `degraded`: cutting the connection
/// is the injection doing precisely what the scenario configured.
#[derive(Debug)]
struct ConnectionDropped;

impl std::fmt::Display for ConnectionDropped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("connection dropped by a DropConnection injection")
    }
}

impl std::error::Error for ConnectionDropped {}

/// One body type for every response the proxy returns, so the streamed path
/// and the fixed-payload paths share a signature instead of forcing a
/// generic.
pub type ProxyBody =
    http_body_util::combinators::BoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>;

/// Boxes an already-built body (the streaming forward).
fn boxed<B>(b: B) -> ProxyBody
where
    B: hyper::body::Body<Data = Bytes, Error = Box<dyn std::error::Error + Send + Sync>>
        + Send
        + Sync
        + 'static,
{
    ProxyBody::new(b)
}

/// `Infallible` has no values, so this function can never actually be called;
/// what it buys is a NAMED return type. An inline `|e| match e {}` closure
/// leaves its return type for rustc to infer from the body alone, and the
/// never-type fallback for an unconstrained closure is `()` — which then
/// fails to satisfy `Box<dyn Error + Send + Sync>` one call later, in
/// `ProxyBody::new`. The Step 0 spike hit exactly this and was fixed the same
/// way: see `examples/hyper_spike.rs` in git history for the failing version.
fn infallible_to_box(e: std::convert::Infallible) -> Box<dyn std::error::Error + Send + Sync> {
    match e {}
}

/// A complete, known payload — injections and the 502. `Full` is infallible,
/// so its error type is widened rather than handled.
fn fixed(bytes: &[u8]) -> ProxyBody {
    ProxyBody::new(Full::new(Bytes::copy_from_slice(bytes)).map_err(infallible_to_box))
}

/// Status the proxy answers with when it could not BUILD the response that
/// would have carried an UPSTREAM exchange back to the crate.
///
/// A `502` and deliberately not a `200`: the proxy did talk to the backend and
/// then failed to relay what came of it, which is a gateway failure and exactly
/// what the crate can classify as one.
const RELAY_BUILD_FAILED_STATUS: hyper::StatusCode = hyper::StatusCode::BAD_GATEWAY;

/// Status the proxy answers with when it could not BUILD a response of its
/// OWN — an injected stand-in, or a refusal about a request it could not read.
///
/// A `500` and **not** a `502`, and the distinction is the point: no upstream
/// leg exists in these exchanges, so `502` would claim a conversation with the
/// backend that never happened and send an investigation looking for it. `500`
/// says "the server side of this hop failed", which is true — the proxy IS the
/// server here.
const LOCAL_BUILD_FAILED_STATUS: hyper::StatusCode = hyper::StatusCode::INTERNAL_SERVER_ERROR;

/// The body sent with either build-failure status. Names the proxy as the party
/// that failed, so the line is legible in a captured trace on its own.
const BUILD_FAILED_BODY: &[u8] = b"spy proxy: could not build the response it meant to send";

/// The fallback for a response the proxy meant to build and could not.
///
/// # Why this exists at all
///
/// Five call sites used to end in
/// `unwrap_or_else(|_| hyper::Response::new(empty_body()))`, and
/// `hyper::Response::new` **defaults to `200`** — so a builder failure answered
/// the crate with SUCCESS over a failure. That is the harness fabricating the
/// one outcome it exists to catch, and it does not stop being wrong for being
/// unreachable today: an unreachable fallback is a reachable one after the next
/// edit, and it would then be pointing the wrong way with nothing to catch it.
///
/// # Parameters
///
/// * `status` — [`RELAY_BUILD_FAILED_STATUS`] when the failure is about
///   relaying an upstream exchange, [`LOCAL_BUILD_FAILED_STATUS`] when the
///   proxy was answering on its own behalf. The call sites choose; this
///   function does not guess.
///
/// # Errors
///
/// **None, by construction.** It uses `Response::new` plus `status_mut` rather
/// than `Response::builder()`: the builder is precisely what failed on the way
/// in, and a fallback that can fail the same way as the thing it is falling
/// back from is not a fallback. A `StatusCode` is already valid — there is no
/// conversion left to reject — and [`fixed`] is infallible.
///
/// # Complexity
///
/// `O(n)` in [`BUILD_FAILED_BODY`]'s length, which is a fixed short constant.
fn build_failed(status: hyper::StatusCode) -> hyper::Response<ProxyBody> {
    let mut resp = hyper::Response::new(fixed(BUILD_FAILED_BODY));
    *resp.status_mut() = status;
    resp
}

/// Hex sha256, the harness's ONE hashing helper. **Free function at MODULE
/// level in `proxy.rs`, NOT inside `impl SpyProxy`** — it hashes bytes and
/// knows nothing about the proxy; `S2b` and the manifest import it as
/// `proxy::sha256_hex`.
///
/// Lives at module level because two call sites need it and neither needs a
/// `SpyProxy`. Two hashing sites that
/// drift is how a checksum comparison starts failing for a reason nobody can
/// see.
pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Absolute floor for [`max_recorded_body`], regardless of how small
/// `payload_target_bytes` is: `1 MiB`, written as its own definition rather
/// than pulling in a units crate for one number.
const MIN_RECORDED_BODY_CAP: usize = 1 << 20;

/// The status the proxy relays when it cannot reach the upstream at all — a
/// transport failure between the proxy and the backend, never something the
/// backend itself returned. Named so a reader does not have to reverse the
/// meaning of a bare `502` out of the code that sends it.
const UPSTREAM_UNREACHABLE_STATUS: u16 = 502;

/// The status the proxy answers with when it could not read the request body it
/// was handed — see [`SpyProxy::handle`] for why nothing is forwarded in that
/// case.
///
/// **`5xx` and deliberately not `4xx`.** For this exchange the proxy IS the
/// server, and the party that failed is the proxy; a `4xx` would tell the crate
/// its own request was malformed, which is a claim the harness has no basis for
/// and which points an investigation straight at the crate — the misattribution
/// this whole harness exists to prevent. The crate reads a `5xx` as the server
/// side failing, which is true, and [`SpyProxy::is_degraded`] is what tells the
/// scenarios to report SKIP rather than either verdict.
const REQUEST_UNREADABLE_STATUS: u16 = 500;

/// The body sent with [`REQUEST_UNREADABLE_STATUS`]. Says who failed, so the
/// line is legible in a captured trace without cross-referencing the status.
const REQUEST_UNREADABLE_BODY: &[u8] = b"spy proxy: could not read the request body";

/// Status the proxy answers with when it cannot parse the request method well
/// enough to relay it.
///
/// [`LOCAL_BUILD_FAILED_STATUS`] and not [`RELAY_BUILD_FAILED_STATUS`]: the
/// parse fails before any forward is attempted, so a `502` would claim a
/// conversation with the backend that never happened. It is an alias rather than
/// a fresh number so that the two cannot drift into disagreeing about which side
/// of the hop failed — the proxy is the server here, in both.
const METHOD_UNRELAYABLE_STATUS: hyper::StatusCode = LOCAL_BUILD_FAILED_STATUS;

/// How long the accept loop waits after a failed `accept()` before trying
/// again.
///
/// Short enough that a transient `ECONNABORTED` costs a scenario nothing it
/// would notice, long enough that a listener failing on every call yields the
/// core instead of monopolising it. The loop used to `continue` immediately,
/// which is fine for a transient failure and a hot spin for a persistent one.
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(50);

/// How many `accept()` failures in a row the accept loop tolerates before it
/// stops.
///
/// **Small enough to actually be reached.** With [`ACCEPT_ERROR_BACKOFF`] this
/// is about ten seconds of a listener that answers `Err` to every call, which no
/// transient condition survives — and a threshold that needed millions of
/// failures would be the unbounded retry with a constant in front of it.
const MAX_CONSECUTIVE_ACCEPT_FAILURES: u32 = 200;

/// What the accept loop does after a failed `accept()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AcceptFailureAction {
    /// Wait [`ACCEPT_ERROR_BACKOFF`] and accept again.
    BackOff,
    /// Stop accepting.
    GiveUp,
}

/// The accept loop's policy, given how many failures have happened in a row.
///
/// # Why a function rather than three lines inline
///
/// Inducing the condition it decides — descriptor exhaustion — is not something
/// a test can do without wrecking the process it runs in, so an inline policy is
/// one nothing ever checks. Pure and total, it is checkable at every count
/// including the extremes.
///
/// # Parameters
///
/// * `consecutive` — failures since the last successful `accept()`, counting
///   the one just observed, so the first failure arrives as `1`.
///
/// # Returns
///
/// [`AcceptFailureAction::BackOff`] below the threshold,
/// [`AcceptFailureAction::GiveUp`] at or above it. Never panics and has no
/// unhandled input.
///
/// # Complexity
///
/// `O(1)`.
fn accept_failure_action(consecutive: u32) -> AcceptFailureAction {
    if consecutive >= MAX_CONSECUTIVE_ACCEPT_FAILURES {
        AcceptFailureAction::GiveUp
    } else {
        AcceptFailureAction::BackOff
    }
}

/// Headers that belong to ONE hop of a connection and must never be relayed to
/// the next one, in the lowercase form `hyper` and `reqwest` both hand back.
///
/// Two of these corrupt framing rather than merely being untidy:
/// `transfer-encoding` describes how the body was framed on the connection the
/// proxy read it from, and both directions here are re-framed by the library
/// that writes them, so relaying it end to end announces an encoding that is
/// not the one on the wire. `connection` names further headers that are
/// themselves per-hop, so passing it on can make the far end treat an
/// end-to-end header as disposable.
///
/// The list is RFC 9110's set of connection-specific fields plus `proxy-*`; it
/// is a closed set and does not grow with what the harness happens to see.
const HOP_BY_HOP_HEADERS: [&str; 8] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Whether `name` is a per-hop header that must be dropped rather than relayed.
///
/// # Parameters
///
/// * `name` — a header name as `hyper`/`reqwest` expose it, already lowercase.
///
/// # Complexity
///
/// `O(h)` over the eight names in [`HOP_BY_HOP_HEADERS`].
fn is_hop_by_hop(name: &str) -> bool {
    HOP_BY_HOP_HEADERS.contains(&name)
}

/// Cap on the RESPONSE bytes the proxy will hold: the recorded copy on the two
/// buffered paths, and the bound [`SpyProxy::forward_buffered`] reads them
/// under. **Derived from the configured payload target** instead of hardcoded:
/// the whole point of the large-payload scenario is that the body is big, and a
/// fixed cap that someone raises the target past would start truncating the
/// very record the scenario reads.
///
/// Twice the target leaves room for the system prompt and the JSON envelope.
///
/// # It is not, and cannot be, a cap on the REQUEST body
///
/// This header used to say "the recorded copy of a request body", describing
/// something that does not exist and could not: the request body is forwarded
/// VERBATIM — that literalness is the whole transparency claim — and it is
/// never stored, only hashed, over every byte precisely so the checksum
/// comparison can be trusted. There is nothing on the request side for a cap to
/// apply to. **The FORWARDED body is never truncated** — only what the proxy
/// keeps, and now also how much of a buffered response it will read at all.
///
/// # Panics
///
/// Never. `payload_target_bytes` carries only a MINIMUM bound in `Config`, so a
/// huge-but-legal value used to overflow the doubling here: a panic in debug
/// builds, and in release a silent wrap to a cap SMALLER than the payload it
/// exists to hold — which would truncate the very record the large-payload
/// scenario reads, and blame the crate for a body the harness cut.
/// `saturating_mul` cannot wrap, and saturating UPWARDS is the harmless
/// direction: a cap larger than any body records everything.
fn max_recorded_body(payload_target_bytes: usize) -> usize {
    payload_target_bytes
        .saturating_mul(2)
        .max(MIN_RECORDED_BODY_CAP)
}

/// One request as the proxy saw it, and what came back.
///
/// # The order records appear in is COMPLETION order, not arrival order
///
/// A record carries no sequence number, and the position it occupies is
/// decided by when its request FINISHED, not when it started: each connection
/// is served by its own task and pushes exactly once, after the upstream has
/// answered. Concurrent requests — which is every MAGI run, three mages at once
/// — therefore land in whatever order they completed, so a slow first request
/// appears after a fast second one.
///
/// Consequence for a reader: a positional index into
/// [`records`](SpyProxy::records) or [`records_since`](SpyProxy::records_since)
/// identifies a request only where the window provably holds ONE, such as a
/// single request bracketed by its own mark. Anywhere else, select by [`path`]
/// or by [`body_sha256`].
///
/// [`path`]: RequestRecord::path
/// [`body_sha256`]: RequestRecord::body_sha256
///
/// **The request body is identified by its HASH, never stored.** A `method` and
/// a `body` field lived here for one milestone with no reader outside
/// `#[cfg(test)]` code, on the argument that a later milestone would want them;
/// that is API surface without a consumer, and a test is not one. Adding them
/// the day something reads them costs exactly what keeping them costs now, and
/// buys certainty about the shape that reader actually needs.
#[derive(Clone, Debug)]
pub struct RequestRecord {
    /// The request's target: path **and query**, no host.
    ///
    /// It carried the path alone until the forward was made genuinely verbatim. The query had
    /// been dropped both on the way upstream and here, so nothing could observe that it had
    /// been dropped — and in this crate the query is the channel a query-authenticated backend
    /// carries credentials in, which is what the redaction work exists to watch.
    ///
    /// **Compare with [`RequestRecord::is_completion`], never with `==` against a bare path**:
    /// equality against `"/api/chat"` silently stops matching the moment a target carries
    /// parameters, and it only holds today because nothing this harness drives appends any.
    ///
    /// # It retains a credential ON PURPOSE, so the boundary is stated rather than discovered
    ///
    /// A query-authenticated backend carries its key here, and keeping it is the point: the
    /// crate redacts query VALUES precisely because that is where they live, and a spy that
    /// stripped them could not watch the thing it exists to watch.
    ///
    /// The consequence is that this field may hold a secret **verbatim**, and nothing redacts
    /// it.
    ///
    /// VERIFIED at the time of writing, and stated at the width it was actually checked: no
    /// SCENARIO message interpolates a record path, and the certificate renders scenario names
    /// and states only — so nothing here reaches a committed file. Unit-test assertions in this
    /// module DO print a path when they fail, deliberately, and that output is not committed
    /// anywhere.
    ///
    /// The first version of this paragraph claimed no assertion message anywhere interpolates
    /// one, which a test in this very file falsifies. A "VERIFIED" written wider than what was
    /// verified is worse than no claim, because the next reader trusts it instead of looking.
    ///
    /// It is a property of the current readers, not of the type — so anything that starts
    /// rendering a path into committed output must redact it first. The crate's own rule
    /// applies: state the boundary, because a limitation nobody wrote down is one somebody
    /// walks past.
    pub path: String,
    /// **Computed over the FULL body, whatever the recording cap says.** If it
    /// were computed over a capped prefix, `S2b` — which compares transparency
    /// by checksum — would fail on the large payload because of the cap,
    /// accusing the crate of something the harness did. This hash IS the
    /// record of what the request carried.
    pub body_sha256: String,
    /// The status the proxy relayed back. **Always recorded** — it costs
    /// nothing and it is what tells a 502 from a 200.
    ///
    /// **The one the CLIENT received, in every case.** Where the proxy answers
    /// a failure of its own — a response it could not relay — that failure
    /// status is what lands here, not the upstream's. The two diverge on
    /// exactly one path, and recording the upstream's there put the one status
    /// the client provably did not receive into the row a reader consults about
    /// the request that failed.
    pub response_status: u16,
    /// **The response BODY is recorded ONLY for the probe paths** (`/api/show`,
    /// `/api/tags`), and `response_recorded` says which case this is.
    ///
    /// # Why not always, and why this is not a half-measure
    ///
    /// The completion response is forwarded **STREAMING, never accumulated**:
    /// the crate owns that bound (`ProviderUrl`), and buffering here would put
    /// a second, harness-owned cap on a body the crate must cap itself —
    /// hiding the oversized-body path the crate has to classify. Recording
    /// every response would silently undo that.
    ///
    /// The probe paths are the exception because they are **small, bounded and
    /// deterministic**, and they are exactly what `S2b` compares. A field that
    /// were empty for the other paths without saying so would read as "the
    /// response was empty" — the same lie `Option<InputSize>` exists to avoid.
    ///
    /// # The one lie this field exists to prevent
    ///
    /// It is that a probe-path response
    /// whose body could not be fully read back must NEVER be recorded as
    /// `response_recorded: true` with an empty body — that would be
    /// indistinguishable from a backend that genuinely answered empty, which
    /// is the exact class of failure this harness exists to catch. The
    /// caller in `handle` routes a failed read to
    /// [`with_status_only`](RequestRecord::with_status_only) instead of
    /// [`with_recorded_response`](RequestRecord::with_recorded_response), so
    /// `response_recorded` stays `false` for that case.
    pub response_recorded: bool,
    pub response_sha256: String,
    pub response_body: Vec<u8>,
    /// When the proxy accepted the request: the start of its interval on the wire.
    pub started_at: Instant,
    /// When the response finished reaching the client: the end of its interval on the wire.
    ///
    /// For a streamed response that is when the BODY ended, not when the headers arrived: a
    /// backend may answer the headers at once and then hold the body for the whole
    /// generation, so a stamp at the headers records a fraction of the completion.
    ///
    /// For a buffered response (the probe paths) and for an injected one, it is when the proxy
    /// held the whole answer, just before handing it to the client: the body is already
    /// complete there, so the gap to the client having read it is the local write alone.
    pub finished_at: Instant,
}

impl RequestRecord {
    /// Whether this record is a COMPLETION, on either wire, whatever query it carried.
    ///
    /// Readers used to compare `path == COMPLETIONS_PATH`, which is wrong twice over: it misses
    /// the OpenAI-compatible wire a mixed trio speaks, and it stops matching once `path` began
    /// carrying a query. Both are silent — a scenario counting completions would simply find
    /// none and assert against an empty set.
    ///
    /// # Complexity
    ///
    /// `O(n)` in the target length.
    pub fn is_completion(&self) -> bool {
        crate::runner::COMPLETION_PATHS.contains(&self.endpoint())
    }

    /// The target with any query removed — what a ROUTING comparison is about.
    ///
    /// EVERY reader asking "which endpoint was this" needs it, not only the completion ones.
    /// `path` carries the query since the forward became verbatim, so `path == "/api/show"`
    /// stops matching the moment a target carries parameters, and it holds today only because
    /// nothing this harness drives appends any. Sweeping the completion readers and leaving the
    /// probe readers on `==` left the class alive one function away from the rustdoc that
    /// forbids it.
    ///
    /// # Complexity
    ///
    /// `O(n)` in the target length.
    pub fn endpoint(&self) -> &str {
        self.path
            .split_once('?')
            .map_or(self.path.as_str(), |(p, _)| p)
    }

    /// Builds a record of one request: the body's DIGEST and the target it went to.
    ///
    /// Its own doc block was consumed when the accessors above were inserted into it, and the
    /// first repair wrote a fresh one that promised a body LENGTH the record does not store —
    /// so the fix for a lost doc introduced a false one, and left the original paragraphs
    /// stranded on the accessor. Both halves are put back here.
    ///
    /// Builds the REQUEST half. The response half does not exist yet — the upstream has not
    /// answered — so the record is completed by
    /// [`with_recorded_response`](RequestRecord::with_recorded_response) or
    /// [`with_status_only`](RequestRecord::with_status_only) and pushed **once**, after
    /// forwarding. Pushing here and mutating later would need a second lock and an index, and
    /// an interleaved connection could complete the wrong record.
    ///
    /// The hash is over the FULL body, whatever the recording cap says: `S2b` compares
    /// transparency by checksum, and a hash of a capped prefix would fail it on the large
    /// payload because of the cap — blaming the crate for something the harness did.
    ///
    /// # Parameters
    ///
    /// * `body` — the request body as received, hashed rather than stored.
    /// * `path` — the target, path AND query, as [`RequestRecord::path`] documents.
    ///
    /// # Complexity
    ///
    /// `O(n)` in the body length: one hash.
    pub fn record_of(body: &[u8], path: &str) -> RequestRecord {
        RequestRecord {
            path: path.to_string(),
            body_sha256: sha256_hex(body),
            // Filled by `with_recorded_response`/`with_status_only`. A record
            // pushed without one would claim a 0-status answer that never
            // happened.
            response_status: 0,
            response_recorded: false,
            response_sha256: String::new(),
            response_body: Vec::new(),
            started_at: Instant::now(),
            finished_at: Instant::now(),
        }
    }

    /// Replaces the record's interval, so a test can lay requests out on a timeline.
    ///
    /// # Parameters
    ///
    /// * `started` — the new [`RequestRecord::started_at`].
    /// * `finished` — the new [`RequestRecord::finished_at`].
    #[cfg(test)]
    pub fn with_interval(mut self, started: Instant, finished: Instant) -> RequestRecord {
        self.started_at = started;
        self.finished_at = finished;
        self
    }

    /// Completes a record whose response WAS buffered (probe paths only).
    pub fn with_recorded_response(mut self, status: u16, body: &[u8], cap: usize) -> RequestRecord {
        self.response_status = status;
        self.response_recorded = true;
        self.response_sha256 = sha256_hex(body); // FULL body, before capping
        self.response_body = body[..body.len().min(cap)].to_vec();
        self
    }

    /// Completes a record whose response was STREAMED through, recording the
    /// status WITHOUT a body and leaving `response_recorded` false.
    ///
    /// **`response_recorded` means "the response BODY was buffered", not "a
    /// response arrived".** The status recorded here is the one the client was
    /// given — see [`response_status`](RequestRecord::response_status). Only the
    /// two probe paths buffer a body; everything else streams, so a completion's
    /// record legitimately carries a true status and `response_recorded: false`.
    /// Reading the field the other way — requiring it before trusting the
    /// status — would turn the happy-path scenario red on every live run.
    pub fn with_status_only(mut self, status: u16) -> RequestRecord {
        self.response_status = status;
        self
    }
}

/// The only paths whose RESPONSE body is buffered and recorded. Everything
/// else streams through untouched.
const RECORDED_RESPONSE_PATHS: [&str; 2] = ["/api/show", "/api/tags"];

#[derive(Clone)]
pub struct SpyProxy {
    base_url: String,
    records: Arc<Mutex<Vec<RequestRecord>>>,
    degraded: Arc<std::sync::atomic::AtomicBool>,
    /// **SHARED, not owned** — and this is the whole reason it is an `Arc`.
    ///
    /// `start()` spawns the serving task with a CLONE of `SpyProxy`. With a
    /// plain `Option<Injection>`, a later `set_injection(..)` would mutate the
    /// caller's copy and **the serving task would never see it**.
    ///
    /// `None` means «forward everything».
    injection: Arc<Mutex<Option<Injection>>>,
    /// Derived once from the configured payload target at `start()`.
    record_cap: usize,
    /// The upstream client, built ONCE at [`start`](SpyProxy::start) and reused
    /// by every forward.
    ///
    /// `forward` used to call `reqwest::Client::new()` per request, which throws
    /// away the connection pool the client exists to hold: every forwarded
    /// request paid a fresh TCP connect, and the real runs forward one per
    /// completion, per probe, per retry and per rotation. It also made each
    /// request open its own socket against the backend, which is a load pattern
    /// the crate never produces on its own — so the harness would have been
    /// measuring itself into the picture.
    ///
    /// `reqwest::Client` is internally reference-counted and `Clone` is cheap,
    /// so sharing it through `SpyProxy`'s own `Clone` (the serving task holds
    /// one) needs no `Arc` of our own.
    ///
    /// It carries a TOTAL request timeout, given to
    /// [`start`](SpyProxy::start) by the caller — see that function for where
    /// the value comes from and why the proxy must not be the component
    /// without a bound.
    client: reqwest::Client,
    /// How many accepted requests have not had their record RESOLVED yet — pushed, or settled
    /// without one on the paths that record nothing. Raised when a request is accepted and
    /// lowered by the [`PendingRecord`] guard's `Drop`, so a panic in the relay resolves too.
    pending: Arc<AtomicUsize>,
    /// Woken on every resolution, so [`settle`](SpyProxy::settle) waits without polling.
    resolved: Arc<tokio::sync::Notify>,
}

/// One accepted request whose record is not resolved yet.
///
/// Created when the request is accepted and consumed by whatever resolves it: the path that
/// pushes its record, the path that legitimately records nothing, or the [`RecordingBody`]
/// that pushes when the relayed body ends. Its `Drop` lowers the count and wakes
/// [`SpyProxy::settle`], so the count goes down exactly once per request, a panic included.
///
/// A drop during a panic also marks the proxy degraded: the relay died mid-request, so the
/// registry may be missing that request's record, or hold one whose interval does not describe
/// the completion. Either way a scenario must skip rather than judge a registry that reads as
/// complete.
struct PendingRecord {
    pending: Arc<AtomicUsize>,
    resolved: Arc<tokio::sync::Notify>,
    degraded: Arc<std::sync::atomic::AtomicBool>,
}

impl PendingRecord {
    /// Counts one more accepted request.
    ///
    /// # Parameters
    ///
    /// * `proxy` — the proxy whose count this request joins.
    fn accept(proxy: &SpyProxy) -> PendingRecord {
        proxy
            .pending
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        PendingRecord {
            pending: Arc::clone(&proxy.pending),
            resolved: Arc::clone(&proxy.resolved),
            degraded: Arc::clone(&proxy.degraded),
        }
    }
}

impl Drop for PendingRecord {
    fn drop(&mut self) {
        // Latched BEFORE the count goes down, so a `settle` woken by this drop already sees it.
        if std::thread::panicking() {
            self.degraded
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        self.pending
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        self.resolved.notify_waiters();
    }
}

/// The relayed body of a streamed response, owner of the upstream stream, which pushes the
/// request's record when the response has finished reaching the client.
///
/// # When the record is pushed, and why there
///
/// Exactly once, at the first of three events:
///
/// 1. **The stream ended** (or, for a response that declared its `content-length`, its last
///    declared byte was handed over).
/// 2. **The stream failed.**
/// 3. **The body was dropped before its end** — the client walked away.
///
/// For the first two the stamp and the push happen INSIDE `poll_frame`, in the same call that
/// receives the end (or the error) from upstream and BEFORE that end is returned to hyper. A
/// stamp taken in `Drop` would come after hyper may already have written the end to the
/// socket, so the client could read its last byte, the crate dispatch its next seat, and the
/// proxy stamp that seat's start before this one's end: an overlap that never happened, in a
/// serial run that is correct. With the stamp in `poll_frame` the causal chain — this end
/// stamped, the end reaches the client, the next seat is dispatched, its start stamped — makes
/// that false overlap impossible. The third event stays in `Drop`: the client received no end,
/// so nothing is dispatched because of it.
///
/// In every case the record is pushed BEFORE the [`PendingRecord`] guard lowers the count: the
/// guard is a field, and fields are dropped after `Drop::drop` runs. Without that order
/// [`SpyProxy::settle`] could report `true` while a record was still missing.
///
/// Dropping it drops the upstream response with it, which closes that connection instead of
/// holding it to the end of a body nobody will read.
struct RecordingBody {
    inner: ProxyBody,
    /// `Some` until the record is pushed.
    record: Option<RequestRecord>,
    /// Bytes still to be handed over when the response declared its length; `None` otherwise.
    remaining: Option<u64>,
    proxy: SpyProxy,
    _pending: PendingRecord,
}

impl RecordingBody {
    /// Pushes the record if it is still unpushed; a no-op afterwards.
    fn resolve(&mut self) {
        if let Some(rec) = self.record.take() {
            self.proxy.push(rec);
        }
    }
}

impl hyper::body::Body for RecordingBody {
    type Data = Bytes;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Bytes>, Self::Error>>> {
        let this = self.get_mut();
        let polled = std::pin::Pin::new(&mut this.inner).poll_frame(cx);
        match &polled {
            std::task::Poll::Pending => {}
            std::task::Poll::Ready(None) | std::task::Poll::Ready(Some(Err(_))) => this.resolve(),
            std::task::Poll::Ready(Some(Ok(frame))) => {
                // A body of declared length is complete for the client once its last byte is
                // handed over, whether or not the upstream has reported its end yet.
                if let (Some(left), Some(data)) = (this.remaining.as_mut(), frame.data_ref()) {
                    *left = left.saturating_sub(data.len() as u64);
                    if *left == 0 {
                        this.resolve();
                    }
                }
            }
        }
        polled
    }

    /// Always `false`, whatever the upstream body says.
    ///
    /// hyper stops polling a body that reports its end and drops it instead, so delegating would
    /// let the record be stamped in `Drop`, possibly after the end reached the client. Saying
    /// `false` costs one more poll, which returns the end and stamps it in `poll_frame`.
    fn is_end_stream(&self) -> bool {
        false
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for RecordingBody {
    fn drop(&mut self) {
        // The client went away before the end: the record still lands, stamped now.
        self.resolve();
    }
}

impl SpyProxy {
    pub fn base_url(&self) -> String {
        self.base_url.clone()
    }

    /// Recovers from a poisoned lock instead of propagating the panic, and
    /// marks the registry DEGRADED so every assertion that reads it reports
    /// SKIP rather than FAIL — a partial registry could fail an assertion the
    /// crate satisfied perfectly, which would accuse the crate of a harness
    /// defect.
    /// Test-only: production reads a WINDOW of records, never all of them, so
    /// that a scenario sees its own run's traffic and not the previous run's.
    #[cfg(test)]
    pub fn records(&self) -> Vec<RequestRecord> {
        match self.records.lock() {
            Ok(g) => g.clone(),
            Err(p) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                p.into_inner().clone()
            }
        }
    }

    pub fn is_degraded(&self) -> bool {
        self.degraded.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Poisons the registry **for real** — the only way a `Mutex` gets
    /// poisoned is a panic while the guard is held, so the test does exactly
    /// that in a scoped thread and swallows the panic.
    ///
    /// A boolean "pretend it is poisoned" flag would test the flag, not the
    /// recovery path, and the recovery path is the thing that must not take
    /// the proxy down with it.
    #[cfg(test)]
    pub fn poison_for_test(&self) {
        let records = Arc::clone(&self.records);
        let _ = std::thread::spawn(move || {
            let _g = records.lock().expect("not poisoned yet");
            panic!("deliberate: poisons the mutex");
        })
        .join(); // Err(_) — the panic is expected
        debug_assert!(
            self.records.lock().is_err(),
            "the registry must now be poisoned"
        );
    }

    /// Poisons the INJECTION lock specifically — as opposed to
    /// [`poison_for_test`](SpyProxy::poison_for_test), which poisons the
    /// separate request registry. The two mutexes recover independently, so
    /// proving one recovers says nothing about the other; this exists to
    /// prove the injection half on its own. A real panic while holding the
    /// guard, exactly like `poison_for_test`, not a flag standing in for one.
    #[cfg(test)]
    pub fn poison_injection_for_test(&self) {
        let injection = Arc::clone(&self.injection);
        let _ = std::thread::spawn(move || {
            let _g = injection.lock().expect("not poisoned yet");
            panic!("deliberate: poisons the injection mutex");
        })
        .join(); // Err(_) — the panic is expected
        debug_assert!(
            self.injection.lock().is_err(),
            "the injection lock must now be poisoned"
        );
    }

    /// A watermark into the shared registry. Runs share ONE proxy, so a
    /// snapshot taken after run 3 would hand run 3's assertions the records of
    /// runs 1 and 2 as well — and an assertion counting requests would be
    /// right about a set nobody asked about.
    ///
    /// Recovers a poisoned lock via `into_inner()` **and** marks `degraded`,
    /// exactly like [`push`](SpyProxy::push) and
    /// [`records_since`](SpyProxy::records_since). It used to answer `0` on a
    /// poisoned lock, which is the worst possible answer: `0` is a VALID
    /// watermark meaning "the registry was empty", so `records_since(0)` then
    /// hands the run every EARLIER run's records — the precise confusion this
    /// pair exists to prevent — while `is_degraded()` kept reporting clean and
    /// the assertions reading that foreign traffic could still report `Pass`.
    pub fn mark(&self) -> usize {
        match self.records.lock() {
            Ok(g) => g.len(),
            Err(p) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                p.into_inner().len()
            }
        }
    }

    /// Everything recorded SINCE `mark`. Taken once, when the run ends.
    ///
    /// Recovers a poisoned lock the same way its siblings do, `degraded`
    /// included: recovering the records while staying silent about the
    /// poisoning would let a run report clean over a registry that may be
    /// missing entries.
    pub fn records_since(&self, mark: usize) -> Vec<RequestRecord> {
        match self.records.lock() {
            Ok(g) => g.get(mark..).unwrap_or(&[]).to_vec(),
            Err(p) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                p.into_inner().get(mark..).unwrap_or(&[]).to_vec()
            }
        }
    }

    /// Sets the rule THROUGH the shared cell, so the already-spawned serving
    /// task sees it. Setting a field on `self` here would be invisible to
    /// that task, because `start()` handed the task a `clone()` of `SpyProxy`
    /// taken before this call — only the `Arc<Mutex<..>>` is shared, not the
    /// struct itself.
    ///
    /// `&self`, not `self` — a `Runner` changes this PER RUN on a proxy that
    /// is already shared by `Arc` with the serving task, so a consuming
    /// method would have no `Self` to hand back. `Option`, because a run
    /// without injection must be able to CLEAR a previous run's rule, or the
    /// next run inherits a failure nobody asked it for.
    ///
    /// Recovers a poisoned lock via `into_inner()` **and** marks `degraded`,
    /// so this side agrees with [`injected_response`](SpyProxy::injected_response):
    /// both halves of the injection path report the same poisoning instead
    /// of one of them staying silent about it.
    pub fn set_injection(&self, inj: Option<Injection>) {
        match self.injection.lock() {
            Ok(mut g) => *g = inj,
            Err(p) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                *p.into_inner() = inj;
            }
        }
    }

    /// Waits until every request accepted so far has its record resolved, or `within` runs out.
    ///
    /// Needed because nothing orders "the client read the last byte" before "the proxy saw the
    /// end of the stream": a reader that takes the records the moment `analyze()` returns can
    /// miss the last one.
    ///
    /// # Returns
    ///
    /// `true` when, at the instant it returns, no request accepted up to that instant is still
    /// unresolved; `false` if `within` ran out first. It never marks the proxy degraded on its
    /// own: what an unsettled registry means is the caller's decision.
    ///
    /// The count is re-read on every wake rather than photographed on entry, so a request
    /// accepted while this waits is waited for too. Only resolutions wake it (an increment
    /// cannot make the condition true). To lose no wake, each turn creates the `Notified`, pins
    /// it and ENABLES it — a `Notified` registers its interest on its first poll, not when it
    /// is created — and only then re-reads the count. When the deadline passes, the count is
    /// read once more before answering `false`, so a lost wake costs latency up to the
    /// deadline, never a false `false` over a proxy that already drained.
    ///
    /// A request accepted AFTER this returns is not covered, on purpose: the runner calls it
    /// only once `analyze()` has returned and the crate sends nothing more.
    ///
    /// # Parameters
    ///
    /// * `within` — how long to wait at most.
    ///
    /// # Complexity
    ///
    /// `O(1)` per resolution: one counter read per wake.
    pub async fn settle(&self, within: Duration) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        let deadline = tokio::time::Instant::now() + within;
        loop {
            let notified = self.resolved.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.pending.load(SeqCst) == 0 {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return self.pending.load(SeqCst) == 0;
            }
        }
    }

    fn push(&self, mut rec: RequestRecord) {
        rec.finished_at = Instant::now();
        // The only critical section is this push: taken and released within
        // one line, with no `await` in between. With hyper each connection is
        // served by its own task, so this is the only shared point.
        match self.records.lock() {
            Ok(mut g) => g.push(rec),
            Err(p) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                p.into_inner().push(rec);
            }
        }
    }

    /// Binds on an ephemeral port and serves for the rest of the process —
    /// there is no `Drop` impl, no abort handle, and no cancellation. The
    /// accept loop and every per-connection task it spawns keep running
    /// until the process itself exits.
    ///
    /// **One exception, and it announces itself**: after
    /// [`MAX_CONSECUTIVE_ACCEPT_FAILURES`] failed `accept()` calls in a row the
    /// loop stops, having latched `degraded` on every one of them and printed a
    /// line naming the count. A failure that persists is descriptor exhaustion
    /// or a dead listener, not a moment of turbulence, and retrying it instantly
    /// forever pegs a core — which the wall-clock budgets and the cost ledger
    /// would then bill to the run. Stopping SILENTLY would be the worse half of
    /// that trade, so it does not.
    ///
    /// **That is deliberate, not an omission.** `magi-smoke` starts exactly
    /// ONE `SpyProxy` per invocation (`raise_proxy` in the preflight,
    /// `Runner::new` takes that single instance), and every scenario in the
    /// run shares it — [`mark`](SpyProxy::mark) and
    /// [`records_since`](SpyProxy::records_since) exist precisely because
    /// scenarios take turns on one proxy rather than each getting its own.
    /// The binary is a short-lived CLI that runs its scenarios and exits;
    /// at that point the OS reclaims the listener and every spawned task,
    /// the same trade-off the test-time `testkit::spawn_echo_server`
    /// already makes for its own fixture server. A cancellation handle would
    /// be API surface with no caller: nothing in this milestone ever needs
    /// to stop a proxy mid-process, only to let the process end.
    ///
    /// **Everything goes through here**: there is no with-proxy and
    /// without-proxy mode, so a scenario that bypassed it would observe
    /// nothing.
    ///
    /// # Parameters
    ///
    /// * `upstream` — base URL of the real backend every request is forwarded
    ///   to.
    /// * `payload_target_bytes` — sizes the per-record body cap (see
    ///   [`max_recorded_body`]).
    /// * `upstream_timeout` — TOTAL bound on one forwarded request, from
    ///   connect to the last body byte.
    ///
    /// # The upstream bound, and why it is passed in
    ///
    /// A backend that accepts a connection and then answers nothing would hang
    /// the forward. The run's own budget does eventually cut it, so nothing
    /// hangs forever — but the proxy would be the only component in the path
    /// with no bound of its own, and that is the component that ends up blamed
    /// for a backend fault.
    ///
    /// The value is DERIVED, not invented:
    /// [`Config::longest_backend_budget`](crate::config::Config::longest_backend_budget)
    /// is what the production caller passes, so the proxy's bound is always at
    /// least as long as the longest run it can be serving. That ordering is
    /// the point — if the proxy cut first, a slow-but-legal backend would
    /// surface as a proxy error, and a proxy error is a HARNESS fault reported
    /// as "cannot test" rather than as a verdict about the crate.
    pub async fn start(
        upstream: String,
        payload_target_bytes: usize,
        upstream_timeout: Duration,
    ) -> Result<Self, std::io::Error> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let base_url = format!("http://{}", listener.local_addr()?);
        // Built here rather than per request (see the `client` field), and
        // through `builder().build()` rather than `Client::new()` so a client
        // that cannot be constructed becomes this function's error instead of a
        // panic inside a dependency.
        let client = reqwest::Client::builder()
            .timeout(upstream_timeout)
            // A redirect FOLLOWED is a response the backend never gave the
            // client: `reqwest` defaults to following up to ten hops, so a
            // `302` arrived here and left as the status of some other resource,
            // with the extra request charged to the far end and invisible in the
            // registry. That is not a verbatim forward, and the transparency
            // scenario stayed green over it only because the endpoint it
            // happens to probe does not redirect — a property of that backend
            // asserted as if it were a property of this proxy. Relaying the
            // `302` untouched leaves the decision where it belongs: with the
            // crate under test.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(std::io::Error::other)?;
        let this = Self {
            base_url,
            records: Arc::new(Mutex::new(Vec::new())),
            degraded: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            injection: Arc::new(Mutex::new(None)),
            record_cap: max_recorded_body(payload_target_bytes),
            client,
            pending: Arc::new(AtomicUsize::new(0)),
            resolved: Arc::new(tokio::sync::Notify::new()),
        };
        let srv = this.clone();
        tokio::spawn(async move {
            let mut consecutive_failures: u32 = 0;
            loop {
                // A failed accept must NOT kill the proxy: a proxy problem
                // never turns into a scenario red. It marks degraded and
                // keeps going, so the assertions report SKIP rather than FAIL.
                let Ok((stream, _)) = listener.accept().await else {
                    srv.degraded
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    consecutive_failures = consecutive_failures.saturating_add(1);
                    match accept_failure_action(consecutive_failures) {
                        AcceptFailureAction::BackOff => {
                            tokio::time::sleep(ACCEPT_ERROR_BACKOFF).await;
                            continue;
                        }
                        AcceptFailureAction::GiveUp => {
                            eprintln!(
                                "magi-smoke: spy proxy stopped accepting after \
                                 {consecutive_failures} consecutive accept failures — the \
                                 run is degraded and every assertion that reads the \
                                 registry will report SKIP"
                            );
                            return;
                        }
                    }
                };
                consecutive_failures = 0;
                let conn = srv.clone();
                let up = upstream.clone();
                tokio::spawn(async move {
                    let io = hyper_util::rt::TokioIo::new(stream);
                    let svc = hyper::service::service_fn(move |req| {
                        let conn = conn.clone();
                        let up = up.clone();
                        async move { conn.handle(req, up).await }
                    });
                    // Errors here are the CLIENT's or the connection's; a
                    // serve error is not a scenario failure either.
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(io, svc)
                        .await;
                });
            }
        });
        Ok(this)
    }

    /// Records, applies injection if any, and forwards. **The forwarded body
    /// is never altered** — that is what makes the transparency claim
    /// checkable.
    /// # Errors
    ///
    /// Returns [`ConnectionDropped`] when a `DropConnection` injection matches, which
    /// makes `hyper` shut the connection down without writing a status line. Every other
    /// failure — an unreadable request, an unrelayable method, an upstream that will not
    /// answer — is reported to the client AS a response, because those name a party that
    /// failed and the crate has to be able to classify them.
    async fn handle(
        &self,
        req: hyper::Request<hyper::body::Incoming>,
        upstream: String,
    ) -> Result<hyper::Response<ProxyBody>, ConnectionDropped> {
        // Counted and stamped BEFORE anything can fail: every path out of here resolves this
        // guard exactly once, by pushing a record or by dropping it on a path that records none.
        let pending = PendingRecord::accept(self);
        let accepted_at = Instant::now();
        let (parts, body) = req.into_parts();
        // The path for ROUTING, which is compared against known endpoints, and the path WITH
        // its query for forwarding and recording, which is what the client actually sent.
        //
        // Both were `path()`, so the query string was dropped on the way upstream AND absent
        // from the record -- so nothing could observe that it had been dropped. In this crate
        // that is not a cosmetic gap: the whole redaction axis exists because the query is the
        // channel that carries credentials for query-authenticated APIs, and a spy that cannot
        // see it cannot observe the one thing it was built to watch. A test asserting no
        // credential appeared would pass because the credential never reached the record.
        let path = parts.uri.path().to_string();
        let target = parts
            .uri
            .path_and_query()
            .map_or_else(|| path.clone(), |pq| pq.as_str().to_string());
        let method = parts.method.to_string();
        let bytes = match body.collect().await {
            Ok(c) => c.to_bytes(),
            // The request could not be read in full. **Nothing is forwarded.**
            //
            // This used to substitute `Bytes::new()` and forward that, so the
            // backend received a request the client never sent — an EMPTY body
            // in place of whatever was on the wire. Everything downstream then
            // described that fabrication: the record's hash identified a body
            // nobody sent, and the transparency scenario, which compares the
            // proxied request against a direct one by checksum, would have
            // reported a difference the CRATE never introduced. A proxy that
            // cannot read its input has exactly three honest options —
            // fail, drop, or read it correctly — and forwarding something
            // else is not among them.
            //
            // The failure is made visible on both sides instead of being
            // swallowed: `degraded` is latched, which routes every assertion
            // that reads the registry to SKIP, and the client is answered with
            // [`REQUEST_UNREADABLE_STATUS`] naming the proxy as the party that
            // failed.
            //
            // **No record is pushed, deliberately.** Every field of one would be
            // a claim about a request that was never fully received:
            // `body_sha256` is computed over the FULL body precisely so the
            // transparency comparison can trust it, and hashing a truncated
            // prefix would put a confident, wrong checksum into the registry —
            // the same class of lie as recording an unreadable response as an
            // empty one (see [`RequestRecord::response_recorded`]). Absence
            // here is not silence: `degraded` is the signal, and it is louder
            // than a row.
            Err(_) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                return Ok(hyper::Response::builder()
                    .status(REQUEST_UNREADABLE_STATUS)
                    .body(fixed(REQUEST_UNREADABLE_BODY))
                    // LOCAL, not relay: nothing was forwarded here, so a 502
                    // would name an upstream leg that never existed.
                    .unwrap_or_else(|_| build_failed(LOCAL_BUILD_FAILED_STATUS)));
            }
        };
        let mut rec = RequestRecord::record_of(&bytes, &target);
        rec.started_at = accepted_at;

        // ONE push per request, AFTER the answer exists, so both halves land
        // in the same record. This connection owns `rec` until then — no
        // second lock, no index into a shared Vec, and no chance of
        // completing someone else's row.
        match self.injected_response(&bytes, &path) {
            // NO RECORD IS PUSHED, deliberately, and the reason is three lines up in
            // `record_of`: a record pushed without its response half "would claim a
            // 0-status answer that never happened". Here there genuinely was no answer,
            // so there is no status to record and inventing one is the fabrication this
            // whole file guards against.
            //
            // Absence is not silence, and it is not the `degraded` latch either: the
            // authority on how many connections were cut is the injection's own counter,
            // which is deterministic and known to the scenario that configured it.
            //
            // CONSEQUENCE FOR A SCENARIO, said here rather than left to be discovered: a
            // cut attempt does NOT appear in the registry, so an assertion that counts
            // completions will not see it. That is correct — no exchange completed — but
            // it means R-5's scenarios read their evidence from `analyze()`'s outcome and
            // from the seeded budget, never from a row count.
            Some(Injected::Drop) => return Err(ConnectionDropped),
            None => {}
            Some(Injected::Respond { status, payload }) => {
                self.push(rec.with_recorded_response(status, &payload, self.record_cap));
                return Ok(hyper::Response::builder()
                    .status(status)
                    .body(fixed(&payload))
                    // The ONE site of the five that a caller can actually reach:
                    // `status` comes from the configured `Injection`, and a `u16`
                    // outside `100..1000` is not a `StatusCode`. LOCAL, because an
                    // injection is the harness standing in FOR the backend — no
                    // forward was attempted, so there is no gateway leg to blame.
                    //
                    // `degraded` is latched for the same reason the unreadable-body
                    // path above latches it: without that, a harness defect arrives
                    // at the crate as a plain server error and a scenario can go RED
                    // for something the proxy did. Degraded routes it to SKIP.
                    .unwrap_or_else(|_| {
                        self.degraded
                            .store(true, std::sync::atomic::Ordering::SeqCst);
                        build_failed(LOCAL_BUILD_FAILED_STATUS)
                    }));
            }
        }
        // TWO forwarding paths, because the two directions are not symmetric:
        //   - probe paths: buffered, recorded, then handed back whole. Small,
        //     bounded and deterministic — and what `S2b` compares.
        //   - everything else: STREAMED, never accumulated. Only the status
        //     is recorded; `response_recorded` stays false so nobody reads
        //     the empty body as "the response was empty".
        if RECORDED_RESPONSE_PATHS.contains(&path.as_str()) {
            let (status, up_headers, out) = self
                .forward_buffered(&method, &target, parts.headers, bytes, &upstream)
                .await;
            // `None` means the body read failed. Two independent things follow
            // from it, and only the first of them used to.
            //
            // 1. THE RECORD says nothing was recorded (`with_status_only`),
            //    never an invented empty response — `with_recorded_response(status,
            //    &[], ..)` would look exactly like a backend that genuinely
            //    answered empty.
            // 2. THE ANSWER the client receives is a `502`, not the upstream's
            //    status over an empty body. This half did NOT land: the proxy
            //    replied `.status(status).body(fixed(&[]))`, i.e. the real status
            //    — a 200 on these paths — with nothing in it. Both recorded paths
            //    are ones the crate parses as JSON, so the crate's probe then
            //    failed to parse a body the backend HAD sent, and the only thing
            //    between that and a verdict was the `degraded` latch: a second
            //    mechanism every scenario must remember to consult. The proxy did
            //    talk to the backend and then failed to relay what came of it,
            //    which is what `RELAY_BUILD_FAILED_STATUS` exists to say.
            //
            // The latch is still set, and is now the SECOND line of defence
            // rather than the only one.
            let Some(body) = out else {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                // The RELAYED status, not `status`. `response_status` is "the
                // status the proxy relayed back", and recording the upstream's
                // here made it hold the one thing the client provably did NOT
                // receive: a reader diagnosing this request saw a clean `200`
                // against the very exchange that failed. The upstream's status
                // is not information lost — nothing relayed it, and `degraded`
                // is latched — while a second field to keep it would be surface
                // with no consumer, which is why `method` and `body` are not on
                // this record either.
                self.push(rec.with_status_only(RELAY_BUILD_FAILED_STATUS.as_u16()));
                return Ok(build_failed(RELAY_BUILD_FAILED_STATUS));
            };
            self.push(rec.with_recorded_response(status, &body, self.record_cap));
            let mut out = hyper::Response::builder().status(status);
            // The forward claims to be VERBATIM, headers included, and this
            // branch used to rebuild the response without a single one of them —
            // so `content-type` and everything else end-to-end disappeared on
            // exactly the two paths `S2b` compares.
            //
            // `up_headers` came off the response `forward` built, which has
            // ALREADY dropped the hop-by-hop set, so relaying it wholesale is
            // both correct and the reason no second copy of that filter exists
            // here to drift from the first. `content-length` is among them and is
            // right: `body` is exactly the bytes the upstream sent (this package
            // enables none of `reqwest`'s decompression features, so nothing
            // re-sized them on the way in).
            for (n, v) in up_headers.iter() {
                out = out.header(n.as_str(), v.as_bytes());
            }
            return Ok(out
                .body(fixed(&body))
                // RELAY: this response is the upstream's, buffered on the way
                // through, so failing to build it is a failure to relay.
                .unwrap_or_else(|_| build_failed(RELAY_BUILD_FAILED_STATUS)));
        }
        let resp = self
            .forward(&method, &target, parts.headers, bytes, &upstream)
            .await;
        let (resp_parts, resp_body) = resp.into_parts();
        let remaining = resp_parts
            .headers
            .get(hyper::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let status = resp_parts.status.as_u16();
        // The record is pushed when the BODY has reached the client, not now: a backend may send
        // its headers at once and hold the body for the whole generation.
        let relayed = RecordingBody {
            inner: resp_body,
            record: Some(rec.with_status_only(status)),
            remaining,
            proxy: self.clone(),
            _pending: pending,
        };
        Ok(hyper::Response::from_parts(resp_parts, boxed(relayed)))
    }

    /// The probe path: buffers the response so it can be recorded. **Never
    /// used for completions** — that is what keeps streaming intact where it
    /// matters.
    ///
    /// Bounded by `record_cap`: a probe answer is small, but "small" is an
    /// expectation and this is the one place the harness could be made to hold
    /// an arbitrary body.
    ///
    /// **There is no corresponding bound on the REQUEST side, and there cannot
    /// be one.** This sentence used to claim there was. The request body is
    /// forwarded VERBATIM — that literalness is the whole transparency claim —
    /// and it is never stored, only hashed over every byte so the checksum
    /// comparison can be trusted. See [`max_recorded_body`], which states the
    /// same thing from the constant's side; of the two rustdocs that
    /// contradicted each other, that one was describing the code.
    ///
    /// # Returns
    ///
    /// `(status, headers, body)`.
    ///
    /// The **headers** are the ones [`SpyProxy::forward`] already put on its own
    /// response, so they arrive with the hop-by-hop filter ALREADY applied —
    /// which is why the caller relays them straight through and no second copy of
    /// that filter exists to drift from the first. They were not returned at all
    /// before, and the caller therefore rebuilt the response without them:
    /// `content-type` and every other end-to-end header the upstream set vanished
    /// on exactly the two paths `S2b` compares, against a `forward` whose own
    /// rustdoc promises "same headers". Nothing failed only because `hyper`
    /// regenerates `content-length` from `Full`'s exact size hint — luck, not
    /// design.
    ///
    /// The **body** is `None` when it could not be read back in full, **which
    /// now includes a body larger than `record_cap`** — the status
    /// IS real (headers already arrived), but there is no genuine body. `None`,
    /// not `Some(Vec::new())`: an empty `Vec` would be indistinguishable from a
    /// backend that truly answered with an empty body, and the caller must be
    /// able to tell "nothing was recorded" from "an empty response was recorded"
    /// — see the lie [`RequestRecord::response_recorded`] exists to prevent.
    async fn forward_buffered(
        &self,
        method: &str,
        path: &str,
        headers: hyper::HeaderMap,
        body: Bytes,
        upstream: &str,
    ) -> (u16, hyper::HeaderMap, Option<Vec<u8>>) {
        let resp = self.forward(method, path, headers, body, upstream).await;
        let status = resp.status().as_u16();
        let out_headers = resp.headers().clone();
        // BOUNDED, which the rustdoc above claimed and the code did not do:
        // `collect()` on its own reads whatever the upstream sends, so a
        // backend answering one of the two recorded paths with an arbitrary
        // body made the harness hold every byte of it. The read stops that
        // into the refusal below, which is already the honest route: the
        // caller latches `degraded` and answers `RELAY_BUILD_FAILED_STATUS`
        // rather than relaying a body it truncated.
        //
        // Truncating is NOT an option here. This body is handed back to the
        // client as well as recorded, and a short one would be a response the
        // upstream never sent — the fabrication this module exists not to
        // commit.
        let mut body = resp.into_body();
        let mut buf: Vec<u8> = Vec::new();
        loop {
            match body.frame().await {
                None => return (status, out_headers, Some(buf)),
                // Could not read it back: report the status and NOTHING else.
                // The CALLER must route this to `with_status_only`, never to
                // `with_recorded_response` with an empty body — that would
                // record a genuine-looking empty answer for a read that failed.
                Some(Err(_)) => return (status, out_headers, None),
                Some(Ok(frame)) => {
                    let Some(data) = frame.data_ref() else {
                        continue; // trailers carry no bytes to hold
                    };
                    // Checked BEFORE the bytes are appended, so the cap bounds
                    // what is held rather than what was already held.
                    if buf.len().saturating_add(data.len()) > self.record_cap {
                        return (status, out_headers, None);
                    }
                    buf.extend_from_slice(data);
                }
            }
        }
    }

    /// **Returns `(status, body)`, NOT a `hyper::Response`** — the injection
    /// logic has no business knowing the server's types.
    ///
    /// Returns the canned response when the request body names the injected
    /// model, or `None` to forward. Matching on the body's `model` field is
    /// what makes injection surgical: rotation needs the FIRST candidate to
    /// fail and the second to go through, so a matcher that fired on every
    /// request would fail that scenario silently.
    ///
    /// A poisoned lock is recovered the same way `push`/`records` recover
    /// theirs: `into_inner()` gets the rule back instead of treating
    /// poisoning as "no injection", and `degraded` is set. Poisoning is
    /// sticky — every later `lock()` on this mutex keeps failing — so
    /// treating it as silent "forward everything" would make a
    /// rotation scenario stop injecting for the rest of the run while
    /// `is_degraded()` kept reporting clean. That is the harness lying about
    /// what it did.
    fn injected_response(&self, body: &[u8], path: &str) -> Option<Injected> {
        // SCOPED TO COMPLETIONS, because that is what every injection means. It used to match
        // on the model name found anywhere in the body, whatever endpoint was hit -- so a
        // `FailModel` also failed that model's `POST /api/show`, which is the crate's
        // CAPABILITY PROBE, not a completion. The scenario asking for a failed completion got a
        // seat with no measured window as well, and a test that passes through a different
        // failure path than the one it names is passing for the wrong reason.
        //
        // BOTH completions paths, not just the native one: a mixed trio carries an
        // OpenAI-compatible seat, which speaks `/v1/chat/completions`. Scoping to `/api/chat`
        // alone left the harness's own second wire walking past the guard.
        if !crate::runner::COMPLETION_PATHS.contains(&path) {
            return None;
        }
        let guard = match self.injection.lock() {
            Ok(g) => g,
            Err(p) => {
                self.degraded
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                p.into_inner()
            }
        };
        let inj = guard.as_ref()?;
        let text = String::from_utf8_lossy(body);
        match inj {
            Injection::FailModel { model, status } if names_model(&text, model) => {
                Some(Injected::Respond {
                    status: *status,
                    payload: Vec::new(),
                })
            }
            Injection::ReplayBody {
                model,
                status,
                body,
            } if names_model(&text, model) => Some(Injected::Respond {
                status: *status,
                payload: body.clone(),
            }),
            Injection::DropConnection {
                drop_first_n,
                dropped,
            } => model_of(&text)
                .and_then(|m| dropped.get(&m))
                .filter(|counter| claims_drop(*drop_first_n, counter))
                .map(|_| Injected::Drop),
            _ => None,
        }
    }

    /// Forwards via `reqwest`, **verbatim**: same method, same path, same
    /// headers, same body. That literalness is what makes the transparency
    /// claim checkable at all.
    ///
    /// A transport failure against the upstream is the UPSTREAM's problem, so
    /// it travels back as a `502` that the crate can classify. **The proxy
    /// never invents a verdict.**
    ///
    /// A method it cannot parse is answered with
    /// [`METHOD_UNRELAYABLE_STATUS`] and **nothing is sent upstream** — see the
    /// comment at that arm.
    async fn forward(
        &self,
        method: &str,
        path: &str,
        headers: hyper::HeaderMap,
        body: Bytes,
        upstream: &str,
    ) -> hyper::Response<ProxyBody> {
        let url = format!("{}{}", upstream.trim_end_matches('/'), path);
        // A proxy that promises a VERBATIM forward must not substitute a method
        // it could not parse. This was `unwrap_or(Method::POST)`, which sends the
        // BACKEND a request the client never made — the same fabrication as an
        // empty request body or an empty response, in the request line.
        // Everything downstream would then describe the
        // substitution, and the transparency comparison would report a difference
        // the CRATE never introduced.
        //
        // Unreachable from the one production caller, which hands over a method
        // `hyper` already parsed — and that is not a reason to leave it aimed the
        // wrong way, for the same reason the five build-failure fallbacks were
        // not left aimed at `200`.
        //
        // LOCAL, not relay: the parse fails BEFORE any forward is attempted, so
        // there is no gateway leg to blame. `degraded` is latched for the reason
        // the injection path latches it — without that, a harness defect arrives
        // at the crate as a plain server error and a scenario goes red for
        // something the proxy did.
        let Ok(m) = reqwest::Method::from_bytes(method.as_bytes()) else {
            self.degraded
                .store(true, std::sync::atomic::Ordering::SeqCst);
            return build_failed(METHOD_UNRELAYABLE_STATUS);
        };

        let mut req = self.client.request(m, &url).body(body.to_vec());
        for (name, value) in headers.iter() {
            // Hop-by-hop headers must not be forwarded (see
            // [`HOP_BY_HOP_HEADERS`]); this list used to name only `connection`,
            // leaving `transfer-encoding`, `te`, `upgrade` and their kin to be
            // relayed end to end.
            //
            // `host` and `content-length` are dropped for a different reason
            // and are NOT hop-by-hop: `host` would still point at the proxy,
            // and `content-length` describes the body as it arrived, which
            // `reqwest` recomputes for the request it is about to write.
            if is_hop_by_hop(name.as_str()) || matches!(name.as_str(), "host" | "content-length") {
                continue;
            }
            req = req.header(name.as_str(), value.as_bytes());
        }

        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                let hdrs = resp.headers().clone();
                // The RESPONSE is forwarded STREAMING, never accumulated. Its
                // real cap belongs to `ProviderUrl` inside the crate, and
                // buffering here would (a) put a second, harness-owned bound
                // on a body the crate is supposed to bound itself, and (b)
                // hide from the crate exactly the oversized-body path it must
                // classify.
                //
                // The REQUEST is buffered on purpose — that is what the
                // recording needs — and it is capped. The two directions are
                // not symmetric.
                let stream = response_chunk_stream(resp)
                    .map_ok(hyper::body::Frame::data)
                    .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>);
                let mut out = hyper::Response::builder().status(status.as_u16());
                for (n, v) in hdrs.iter() {
                    // The RESPONSE path had no filter at all, so every per-hop
                    // header the upstream set was relayed to the crate. The one
                    // that actually corrupts rather than merely misinforms is
                    // `transfer-encoding`: the body below is re-framed by
                    // `hyper` as it writes it, so announcing the encoding of the
                    // connection it was READ from describes a framing that is
                    // not the one being sent.
                    //
                    // `content-length` is kept: it is end-to-end, it is the same
                    // number for the same body, and the stream forwards exactly
                    // those bytes.
                    if is_hop_by_hop(n.as_str()) {
                        continue;
                    }
                    out = out.header(n.as_str(), v.as_bytes());
                }
                // RELAY: the upstream answered and this is the response
                // carrying its answer back, headers included.
                out.body(boxed(StreamBody::new(stream)))
                    .unwrap_or_else(|_| build_failed(RELAY_BUILD_FAILED_STATUS))
            }
            // RELAY on both halves: the build that failed here was itself the
            // report of an upstream failure, so the fallback keeps saying
            // "upstream" rather than changing the story.
            Err(_) => hyper::Response::builder()
                .status(UPSTREAM_UNREACHABLE_STATUS)
                .body(fixed(b"upstream unreachable"))
                .unwrap_or_else(|_| build_failed(RELAY_BUILD_FAILED_STATUS)),
        }
    }
}

/// Whether this connection is claimed by a drop budget, spending one unit if so.
///
/// **Extracted so its boundary can be ASSERTED.** Driven through requests, the
/// `u32::MAX` case is unreachable — a test would have to make 4.29 billion of them — so
/// a test that drives a few attempts and passes says nothing about the branch that
/// exists to serve it. Taking the counter by reference lets a test preload it to the
/// edge and check the answer directly, which is the difference between pinning the rule
/// and photographing a case that happens to work.
///
/// `u32::MAX` means **always**, and it is answered BEFORE the counter so it means that
/// exactly. Left to the budget comparison alone, the counter eventually reaches the
/// budget and the answer flips to "forward" — mid-scenario, with nothing said. The
/// endpoint-really-down case would then quietly become an endpoint that recovered, which
/// is the harness lying about what it did. Out of reach in practice is not the same as
/// correct.
///
/// The claim is ONE atomic update, never a load followed by a store. Seats are dispatched
/// concurrently, so two connections can arrive together; reading and then writing would
/// let both see the same count and both be cut. That over-injects by one, takes out a
/// seat the scenario meant to leave alone, and reads as the crate degrading rather than
/// as the harness cutting too much. The claim is a compare-and-swap loop: it only
/// increments the count it just read, and retries when another connection moved it
/// first. Reading a count at or past the budget is the refusal — the budget spent, and
/// an honest "forward from here on".
///
/// Written as an explicit loop rather than `fetch_update` (deprecated in newer
/// toolchains) or `try_update` (not stable on the 1.91 MSRV the harness is checked
/// with), so it compiles warning-free on both.
fn claims_drop(drop_first_n: u32, dropped: &AtomicU32) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    if drop_first_n == u32::MAX {
        return true;
    }
    let mut seen = dropped.load(SeqCst);
    loop {
        if seen >= drop_first_n {
            return false;
        }
        match dropped.compare_exchange_weak(seen, seen + 1, SeqCst, SeqCst) {
            Ok(_) => return true,
            Err(actual) => seen = actual,
        }
    }
}

/// Whether a raw request body names `model` in its top-level `"model"` field.
///
/// A body that fails to parse as JSON, or that has no `model` field, is
/// treated as a non-match rather than an error: a malformed body is the
/// SUT's problem to surface, not the proxy's business to reject, and
/// `injected_response` already forwards a `None` as "no injection applies".
fn names_model(body_text: &str, model: &str) -> bool {
    model_of(body_text).is_some_and(|m| m == model)
}

/// The `model` field of a completion body, or `None` when the body is not JSON or
/// carries none — the same non-match `names_model` has always answered, so a
/// malformed body stays the crate's problem to surface.
fn model_of(body_text: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(body_text)
        .ok()
        .and_then(|v| v.get("model").and_then(|m| m.as_str().map(str::to_owned)))
}

/// Reads a `reqwest::Response` one chunk at a time via `Response::chunk()`
/// and turns that into a `Stream`, by hand.
///
/// `reqwest::Response::bytes_stream()` would do this directly, but it is
/// gated behind the optional `stream` feature, which `Cargo.toml` does not
/// enable (see the module-level "Deviations" note) — adding a dependency
/// feature to unlock one call is out of scope, and `chunk()` gives the same
/// never-buffer-the-whole-body property unconditionally.
///
/// `stream::unfold` carries the `Response` itself as the fold state, so each
/// poll continues reading the SAME in-flight body instead of re-issuing the
/// request; the state becomes `None` (ending the stream) after `Ok(None)`
/// (body exhausted) or `Err` (nothing more can be read).
fn response_chunk_stream(
    resp: reqwest::Response,
) -> impl futures_util::Stream<Item = Result<Bytes, reqwest::Error>> {
    futures_util::stream::unfold(Some(resp), |state| async move {
        let mut resp = state?;
        match resp.chunk().await {
            Ok(Some(chunk)) => Some((Ok(chunk), Some(resp))),
            Ok(None) => None,
            Err(e) => Some((Err(e), None)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ROUTING question is about the endpoint, not the target.
    ///
    /// `path` carries the query since the forward became verbatim, so every reader asking
    /// "which endpoint was this" has to strip it. The sweep that introduced `endpoint()` had NO
    /// test exercising a queried target, which meant reverting the accessor left the whole suite
    /// green — the exact shape of unverified fix this milestone keeps finding, committed inside
    /// the fix for it.
    #[test]
    fn a_query_does_not_change_which_endpoint_a_record_names() {
        let bare = RequestRecord::record_of(b"{}", "/api/chat");
        let queried = RequestRecord::record_of(b"{}", "/api/chat?key=SECRET&b=2");

        assert_eq!(queried.endpoint(), "/api/chat");
        assert_eq!(bare.endpoint(), "/api/chat");
        assert!(
            queried.is_completion(),
            "a completion is a completion whatever parameters it carried"
        );

        // And the FULL target survives on `path`, because that is what the record is for: the
        // query is the channel a credential travels in, and a spy that strips it cannot watch
        // the thing it exists to watch.
        assert!(queried.path.contains("key=SECRET"));

        // A probe path is still not a completion, with or without a query.
        assert!(!RequestRecord::record_of(b"{}", "/api/show?x=1").is_completion());
    }

    /// An injection answers COMPLETIONS and nothing else.
    ///
    /// It matched the model name found anywhere in the body, whatever endpoint was hit, so a
    /// `FailModel` also failed that model's `POST /api/show` — the crate's capability probe.
    /// A scenario asking for a failed completion silently got a seat with no measured window
    /// too, and a test that reaches its assertion through a different failure path than the one
    /// it names is passing for the wrong reason.
    #[tokio::test]
    async fn an_injection_does_not_also_break_that_models_capability_probe() {
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, Duration::from_secs(10))
            .await
            .expect("proxy starts");
        proxy.set_injection(Some(Injection::FailModel {
            model: "m".to_string(),
            status: 503,
        }));

        let client = reqwest::Client::new();
        let body = serde_json::json!({ "model": "m" });

        let completion = client
            .post(format!(
                "{}{}",
                proxy.base_url(),
                crate::runner::COMPLETIONS_PATH
            ))
            .json(&body)
            .send()
            .await
            .expect("proxy answers");
        assert_eq!(
            completion.status().as_u16(),
            503,
            "the completion is what the injection is FOR"
        );

        let probe = client
            .post(format!("{}/api/show", proxy.base_url()))
            .json(&body)
            .send()
            .await
            .expect("proxy answers");
        assert_ne!(
            probe.status().as_u16(),
            503,
            "the capability probe names the same model and must NOT be injected"
        );

        // The OTHER completions wire, which a mixed trio's OpenAI-compatible seat speaks.
        // Scoping to the native path alone left this one walking past the guard, so a scenario
        // injecting for such a seat would have got a silently un-injected run.
        let compat = client
            .post(format!(
                "{}{}",
                proxy.base_url(),
                crate::runner::COMPAT_COMPLETIONS_PATH
            ))
            .json(&body)
            .send()
            .await
            .expect("proxy answers");
        assert_eq!(
            compat.status().as_u16(),
            503,
            "the compatibility completions path is a completion too"
        );
    }

    /// A dropped connection reaches the client as `ProviderError::Network`.
    ///
    /// **This is the spike R-5 rests on, and it tests the HARNESS, not the crate.** The
    /// classification half was settled by reading `to_provider_error`: `Network` is the
    /// FALLBACK for a send failure that is neither a timeout nor a redirect, so it needs
    /// no proving. What was genuinely unknown is the mechanic underneath — whether hyper
    /// can be made to cut the socket without writing a response, and what reqwest reports
    /// when it does.
    ///
    /// It matters because `is_connection` is true for `Network` alone, so any other
    /// variant arriving here would leave the endpoint-down latch unarmable from a
    /// scenario, and R-5's two non-renounceable scenarios unwritable.
    ///
    /// The upstream is a healthy echo server on purpose: the failure must come from the
    /// proxy cutting the connection, not from a backend that was already broken.
    #[tokio::test]
    async fn a_dropped_connection_reaches_the_client_as_a_network_error() {
        use crate::alias::magi_core::error::ProviderError;
        use crate::alias::magi_core::provider::{CompletionConfig, LlmProvider};
        use crate::alias::magi_core::providers::ollama::OllamaProvider;

        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, Duration::from_secs(10))
            .await
            .expect("proxy starts");
        proxy.set_injection(Some(Injection::drop_connection(["m"], 1)));

        let provider = OllamaProvider::new(proxy.base_url(), "m").expect("provider builds");
        let err = provider
            .complete("sys", "user", &CompletionConfig::default())
            .await
            .expect_err("the connection was cut before any response was written");

        assert!(
            matches!(err, ProviderError::Network { .. }),
            "the endpoint-down latch is fed by is_connection, which is true for Network \
             ALONE: any other variant leaves R-5 unable to arm the latch from a scenario. \
             Got {err:?}"
        );
    }

    /// The budget is spent, and then the proxy forwards normally.
    ///
    /// This is the property `S-R5a` rests on: a seat whose first attempt is cut has to be
    /// able to ROTATE and succeed, so "fail once" must mean once. Getting it wrong in the
    /// permissive direction cuts every attempt and the scenario observes a dead endpoint
    /// instead of a recovered run — the opposite of what it asserts, with no error to say
    /// so.
    ///
    /// It also pins the two claims the drop path makes about its own bookkeeping, both of
    /// which are invisible from the client's side: the cut attempt leaves **no row** in the
    /// registry, because a record without a response half would carry a status that never
    /// happened; and `degraded` stays **clear**, because cutting the connection is the
    /// injection doing exactly what it was configured to do, not a harness fault.
    #[tokio::test]
    async fn a_spent_drop_budget_forwards_the_next_request() {
        use crate::alias::magi_core::error::ProviderError;
        use crate::alias::magi_core::provider::{CompletionConfig, LlmProvider};
        use crate::alias::magi_core::providers::ollama::OllamaProvider;

        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, Duration::from_secs(10))
            .await
            .expect("proxy starts");
        proxy.set_injection(Some(Injection::drop_connection(["m"], 1)));

        let provider = OllamaProvider::new(proxy.base_url(), "m").expect("provider builds");
        let cfg = CompletionConfig::default();

        let first = provider.complete("sys", "user", &cfg).await;
        assert!(
            matches!(first, Err(ProviderError::Network { .. })),
            "the budget covers the first attempt; got {first:?}"
        );

        let second = provider.complete("sys", "user", &cfg).await;
        assert!(
            second.is_ok(),
            "the budget was spent, so this one is forwarded to a healthy upstream; got \
             {second:?}"
        );

        assert_eq!(
            proxy.records().len(),
            1,
            "only the forwarded exchange is a row: the cut one had no response to record"
        );
        assert!(
            !proxy.is_degraded(),
            "a configured drop is not a harness fault, and latching degraded here would \
             route every assertion in the run to SKIP"
        );
    }

    /// An always-budget stays down for a whole sequence of attempts, end to end.
    ///
    /// `S-R5b` needs an endpoint that does not recover, so this drives the real wire three
    /// times. **It does NOT pin the `u32::MAX` branch** — three attempts never approach the
    /// counter, so deleting that branch leaves this test green. The branch is pinned
    /// directly by
    /// [`an_always_budget_still_claims_after_the_counter_saturates`](tests::an_always_budget_still_claims_after_the_counter_saturates),
    /// which preloads the counter to the edge. Saying so here is the point: a test whose
    /// name implies a guarantee it cannot check is how a branch loses its cover.
    #[tokio::test]
    async fn an_always_drop_budget_cuts_every_attempt() {
        use crate::alias::magi_core::error::ProviderError;
        use crate::alias::magi_core::provider::{CompletionConfig, LlmProvider};
        use crate::alias::magi_core::providers::ollama::OllamaProvider;

        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, Duration::from_secs(10))
            .await
            .expect("proxy starts");
        proxy.set_injection(Some(Injection::drop_connection(["m"], u32::MAX)));

        let provider = OllamaProvider::new(proxy.base_url(), "m").expect("provider builds");
        let cfg = CompletionConfig::default();

        for attempt in 1..=3 {
            let err = provider
                .complete("sys", "user", &cfg)
                .await
                .expect_err("every attempt is cut");
            assert!(
                matches!(err, ProviderError::Network { .. }),
                "attempt {attempt} must still be a connection failure; got {err:?}"
            );
        }
        assert!(
            proxy.records().is_empty(),
            "nothing completed, so nothing is a row"
        );
    }

    /// A finite budget claims exactly that many connections, then stops.
    ///
    /// The boundary in both directions: the last unit is spent, and the one after it is
    /// refused. A budget that were off by one in the permissive direction would cut the
    /// rotated attempt too, and `S-R5a` would observe a dead endpoint while asserting a
    /// recovered run.
    #[test]
    fn a_finite_drop_budget_is_spent_exactly_once_per_unit() {
        let dropped = AtomicU32::new(0);
        assert!(claims_drop(2, &dropped), "first unit");
        assert!(claims_drop(2, &dropped), "second and last unit");
        assert!(
            !claims_drop(2, &dropped),
            "the budget is spent; forward from here on"
        );
    }

    /// A zero budget claims nothing at all.
    ///
    /// The degenerate end of the range. It is worth a line because the natural way to write
    /// the comparison — `<=` instead of `<` — cuts one connection for a budget of none, and
    /// a scenario configured to inject nothing would get one silent cut.
    #[test]
    fn a_zero_drop_budget_claims_nothing() {
        let dropped = AtomicU32::new(0);
        assert!(!claims_drop(0, &dropped));
    }

    /// `u32::MAX` keeps claiming after the counter has saturated.
    ///
    /// **This is the test the end-to-end always-case cannot be:** reaching the boundary by
    /// driving requests needs 4.29 billion of them, so the branch that answers "always"
    /// before consulting the counter would sit unguarded, and a later simplification that
    /// deleted it would look free. Preloading the counter to one below the top makes the
    /// difference observable in microseconds — with the branch removed, the second call
    /// answers `false` and `S-R5b`'s endpoint silently recovers mid-scenario.
    #[test]
    fn an_always_budget_still_claims_after_the_counter_saturates() {
        let dropped = AtomicU32::new(u32::MAX - 1);
        assert!(claims_drop(u32::MAX, &dropped), "at the edge");
        assert!(
            claims_drop(u32::MAX, &dropped),
            "u32::MAX means ALWAYS, not 4.29 billion times: past the edge the budget \
             comparison alone would answer false and the endpoint would recover"
        );
    }

    /// The query string reaches the upstream AND the record.
    ///
    /// Both were built from `uri.path()`, so a `?key=...` was dropped on the way out and absent
    /// from the record — which meant nothing could observe that it had been dropped. In this
    /// crate that matters more than it looks: the query is the channel query-authenticated
    /// backends carry credentials in, and it is the reason the crate redacts query VALUES at
    /// all. A spy that cannot see it cannot watch the one thing it was built to watch, and a
    /// test asserting "no credential appeared" would pass for the wrong reason.
    #[tokio::test]
    async fn the_query_string_survives_the_forward_and_the_record() {
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, Duration::from_secs(10))
            .await
            .expect("proxy starts");

        let client = reqwest::Client::new();
        let _ = client
            .post(format!("{}/api/chat?key=SECRET&b=2", proxy.base_url()))
            .json(&serde_json::json!({"model": "m"}))
            .send()
            .await;

        let records = proxy.records();
        let rec = records.last().expect("the proxy recorded the request");
        assert!(
            rec.path.contains("key=SECRET"),
            "the record must carry what the client actually sent: {:?}",
            rec.path
        );
        assert!(rec.path.starts_with("/api/chat"), "{:?}", rec.path);
    }

    /// An end-to-end response header the fixture upstream below sets, chosen so
    /// that only a relayed copy can explain its presence: `hyper` and `reqwest`
    /// generate `content-length` themselves, so asserting on THAT would go green
    /// whether the header loop existed or not — the
    /// mechanism-that-reports-success shape this milestone keeps producing.
    const PROBED_END_TO_END_HEADER: &str = "content-type";
    const PROBED_END_TO_END_VALUE: &str = "application/json";

    /// A second one with a name nothing in the stack would ever invent, so the
    /// assertion cannot be satisfied by a library default.
    const PROBED_CUSTOM_HEADER: &str = "x-magi-smoke-upstream-marker";
    const PROBED_CUSTOM_VALUE: &str = "set-by-the-upstream";

    /// Answers every request with a fixed body and the two headers above.
    ///
    /// Local to this module rather than added to `testkit`: it exists for one
    /// property of one path, and the shared helpers next door
    /// ([`crate::testkit::spawn_echo_server`]) deliberately set no headers of
    /// their own.
    ///
    /// # Panics
    ///
    /// Panics if the ephemeral port cannot be bound — `#[cfg(test)]` fixture
    /// setup, where a setup failure should stop the test rather than let it
    /// assert against nothing.
    async fn spawn_header_setting_server() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind header-setting server");
        let addr = listener
            .local_addr()
            .expect("header-setting server local address");
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                tokio::spawn(async move {
                    let io = hyper_util::rt::TokioIo::new(stream);
                    let svc = hyper::service::service_fn(
                        move |req: hyper::Request<hyper::body::Incoming>| async move {
                            let _ = req.into_body().collect().await;
                            Ok::<_, std::convert::Infallible>(
                                hyper::Response::builder()
                                    .status(200)
                                    .header(PROBED_END_TO_END_HEADER, PROBED_END_TO_END_VALUE)
                                    .header(PROBED_CUSTOM_HEADER, PROBED_CUSTOM_VALUE)
                                    // A per-hop header too, so the same test
                                    // proves the filter still filters.
                                    .header("keep-alive", "timeout=5")
                                    .body(Full::new(Bytes::from_static(b"{}")))
                                    .expect("the fixture's own response must build"),
                            )
                        },
                    );
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(io, svc)
                        .await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn the_buffered_path_relays_end_to_end_response_headers() {
        // `forward`'s rustdoc says the forward is verbatim — "same method, same
        // path, same headers, same body" — and the streaming path honours it. The
        // buffered branch rebuilt the response as `.status(status).body(..)` with
        // NO header loop at all, so `content-type` and every other end-to-end
        // header vanished on precisely the two paths `S2b` compares.
        //
        // Nothing fails today only because `hyper` regenerates `content-length`
        // from `Full`'s exact size hint. That is luck, not design: the day the
        // crate dispatches on a probe response header, it would behave
        // differently under the proxy and the difference would be attributed to
        // the crate.
        let upstream = spawn_header_setting_server().await;
        let proxy = SpyProxy::start(upstream, 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        // `/api/tags` is a RECORDED_RESPONSE_PATHS entry, so this is the
        // BUFFERED path, not the streaming one.
        let r = reqwest::Client::new()
            .post(format!("{}/api/tags", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect("the fixture upstream answers");
        assert_eq!(r.status().as_u16(), 200);
        for (name, value) in [
            (PROBED_END_TO_END_HEADER, PROBED_END_TO_END_VALUE),
            (PROBED_CUSTOM_HEADER, PROBED_CUSTOM_VALUE),
        ] {
            assert_eq!(
                r.headers().get(name).map(|v| v.to_str().unwrap_or("")),
                Some(value),
                "{name} is end-to-end and the buffered forward claims to be verbatim"
            );
        }
        assert!(
            r.headers().get("keep-alive").is_none(),
            "and the filter must still filter: a per-hop header must not be relayed \
             just because the loop now exists"
        );
    }

    /// Upstream bound for the proxies these tests raise.
    ///
    /// Deliberately far longer than anything a local fixture server takes, so
    /// it never becomes the reason a test fails: what these tests are about is
    /// the proxy's recording and injection, never its timing. Production
    /// derives its value from the configured budgets instead — see
    /// [`SpyProxy::start`].
    const TEST_UPSTREAM_TIMEOUT: Duration = Duration::from_secs(30);

    /// The largest give-up threshold this test will call reachable.
    ///
    /// Not a bound on the production constant so much as on what counts as a
    /// bound at all: with the backoff below it, this many failures is already
    /// minutes of a listener returning `Err` on every call.
    const REACHABLE_ACCEPT_FAILURE_LIMIT: u32 = 1_000;

    #[test]
    fn a_persistent_accept_failure_backs_off_and_then_gives_up() {
        // A failed `accept()` used to latch `degraded` and `continue` IMMEDIATELY.
        // For a transient error (ECONNABORTED) that is right. For a persistent
        // one — EMFILE/ENFILE from descriptor exhaustion, plausible when
        // rotation, retries and probes are all opening connections against a
        // backend holding them — `accept` returns `Err` instantly every
        // iteration and the loop becomes a hot spin on a core for the rest of the
        // process.
        //
        // The verdict direction was safe (`degraded` routes assertions to SKIP)
        // but the cost was not: the runs still in flight are WALL-CLOCK budgeted
        // and `CostLedger` measures that wall clock, so the certificate would
        // record a real cost inflated by the harness spinning.
        //
        // Asserted on the policy rather than by exhausting the process's file
        // descriptors: the loop is three lines that consult this function, and a
        // test that had to induce EMFILE would be untestable in practice — which
        // is how a guard ends up with nothing behind it.
        assert!(
            ACCEPT_ERROR_BACKOFF > Duration::ZERO,
            "a zero wait is the spin it is supposed to stop"
        );
        // The threshold must be a number a real run can REACH. A nominal
        // "give up" that needs four billion failures is the unbounded retry
        // with a constant in front of it — a mechanism that reports a guard
        // and guards nothing, which is the shape this milestone keeps finding.
        assert!(
            (1..=REACHABLE_ACCEPT_FAILURE_LIMIT).contains(&MAX_CONSECUTIVE_ACCEPT_FAILURES),
            "the give-up threshold must be reachable, not nominal: {MAX_CONSECUTIVE_ACCEPT_FAILURES}"
        );
        assert_eq!(
            accept_failure_action(1),
            AcceptFailureAction::BackOff,
            "the first failure must yield the core and retry, not stop the proxy"
        );
        assert_eq!(
            accept_failure_action(MAX_CONSECUTIVE_ACCEPT_FAILURES - 1),
            AcceptFailureAction::BackOff,
            "one short of the threshold is still a retry"
        );
        assert_eq!(
            accept_failure_action(MAX_CONSECUTIVE_ACCEPT_FAILURES),
            AcceptFailureAction::GiveUp,
            "a listener failing this many times running is not having a transient \
             moment, and retrying it forever is the spin under another name"
        );
        assert_eq!(
            accept_failure_action(u32::MAX),
            AcceptFailureAction::GiveUp,
            "total for every input: no count may fall through to spinning"
        );
    }

    #[test]
    fn an_absurd_payload_target_does_not_overflow_the_recorded_body_cap() {
        // `max_recorded_body` computes `payload_target_bytes * 2`, and that field
        // has only a MINIMUM bound in `Config`, so a huge-but-legal value
        // overflows here: a panic in debug builds, and in release a silent wrap
        // to a cap SMALLER than the payload it exists to hold — which truncates
        // the very record the large-payload scenario reads.
        //
        // The sibling of the same defect in `config::validate_probe_window` was
        // the one reported. Fixing the reported instance and leaving this one is
        // how the class has survived every previous round.
        for absurd in [usize::MAX, usize::MAX / 2 + 1] {
            let cap = max_recorded_body(absurd);
            assert!(
                cap >= MIN_RECORDED_BODY_CAP,
                "a cap that wrapped is below even the absolute floor: {cap}"
            );
        }
        // The other side, so the fix cannot be "always answer the floor": a
        // target the arithmetic can hold must still set the cap.
        assert_eq!(
            max_recorded_body(MIN_RECORDED_BODY_CAP),
            2 * MIN_RECORDED_BODY_CAP
        );
    }

    #[tokio::test]
    async fn a_response_larger_than_the_cap_is_refused_instead_of_held_whole() {
        // `forward_buffered`'s own rustdoc says it is "bounded by `record_cap`
        // like the request side", and it collected the whole body with no bound
        // at all: a backend answering a recorded path with an arbitrary body
        // made the harness hold every byte of it. A doc that asserts a bound
        // nothing enforces is the shape this milestone keeps producing.
        //
        // Overflow takes the route that already exists for a body that could
        // not be read: `None` -> degraded -> the relay-failure status. The
        // proxy never invents an answer, and `degraded` routes every assertion
        // that reads the registry to SKIP rather than to a red row.
        // One byte past the floor, which is what `record_cap` resolves to for
        // any payload target this small.
        let upstream =
            crate::testkit::stub_that_answers_with_bytes(MIN_RECORDED_BODY_CAP + 1).await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");

        let r = reqwest::Client::new()
            .post(format!("{}/api/show", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect("the proxy must still ANSWER: an oversized body is a status, not a hang");

        assert_eq!(
            r.status().as_u16(),
            RELAY_BUILD_FAILED_STATUS.as_u16(),
            "the proxy talked to the backend and could not relay what came of it"
        );
        assert!(
            proxy.is_degraded(),
            "a harness-side refusal must latch degraded, or a scenario goes RED for it"
        );
        assert!(
            !proxy.records()[0].response_recorded,
            "nothing was recorded, and an empty recording would look like a genuine empty \
             answer"
        );
    }

    /// The path the redirecting stub below points its `Location` at.
    const REDIRECT_TARGET: &str = "/followed";

    /// Binds on an ephemeral port and answers **`302` with a `Location`** to
    /// everything except [`REDIRECT_TARGET`], which it answers `200`. It counts
    /// the requests it received, because that count is the only way to see
    /// whether the hop was taken: a followed redirect reaches the far end
    /// TWICE, and from the proxy's own registry the two cases look alike.
    async fn stub_that_redirects_once() -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind redirecting stub");
        let addr = listener
            .local_addr()
            .expect("redirecting stub local address");
        let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&seen);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let counter = Arc::clone(&counter);
                tokio::spawn(async move {
                    let io = hyper_util::rt::TokioIo::new(stream);
                    let svc = hyper::service::service_fn(
                        move |req: hyper::Request<hyper::body::Incoming>| {
                            let counter = Arc::clone(&counter);
                            async move {
                                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                let followed = req.uri().path() == REDIRECT_TARGET;
                                let _ = BodyExt::collect(req.into_body()).await;
                                let mut resp = hyper::Response::new(Full::new(Bytes::from_static(
                                    b"{\"ok\":true}",
                                )));
                                if !followed {
                                    *resp.status_mut() = hyper::StatusCode::FOUND;
                                    resp.headers_mut().insert(
                                        hyper::header::LOCATION,
                                        hyper::header::HeaderValue::from_static(REDIRECT_TARGET),
                                    );
                                }
                                Ok::<_, std::convert::Infallible>(resp)
                            }
                        },
                    );
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(io, svc)
                        .await;
                });
            }
        });
        (format!("http://{addr}"), seen)
    }

    #[tokio::test]
    async fn a_redirect_is_relayed_verbatim_and_never_followed() {
        // The forward claims to be VERBATIM, and `reqwest`'s DEFAULT redirect
        // policy follows up to ten hops — so the upstream client silently
        // turned a `302` into whatever the target answered, and the client saw a
        // `200` for a response the backend never gave it. The transparency
        // scenario stayed green only because the endpoint it happens to probe
        // does not redirect: a property true of one backend, asserted as if it
        // were true of the proxy.
        //
        // The far-end COUNT is what makes this non-vacuous. Relayed or
        // followed, the proxy's own registry holds one record either way; only
        // the stub can say whether the second hop was taken.
        let (upstream, seen) = stub_that_redirects_once().await;
        let proxy = SpyProxy::start(upstream, 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");

        let r = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client")
            .post(format!("{}/api/chat", proxy.base_url()))
            .body(r#"{"model":"m"}"#)
            .send()
            .await
            .expect("the proxy must answer");

        assert_eq!(
            r.status().as_u16(),
            hyper::StatusCode::FOUND.as_u16(),
            "the upstream answered 302 and the client must see 302, not the status of a hop \
             the proxy took on its behalf"
        );
        assert_eq!(
            r.headers()
                .get(hyper::header::LOCATION)
                .and_then(|v| v.to_str().ok()),
            Some(REDIRECT_TARGET),
            "and with the Location it was given: a redirect stripped of its target is not a \
             verbatim relay either"
        );
        assert_eq!(
            seen.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "the far end must have been reached ONCE — a second request is the hop the proxy \
             is not allowed to take"
        );
        assert_eq!(
            proxy.records()[0].response_status,
            hyper::StatusCode::FOUND.as_u16(),
            "and the record must say what was relayed"
        );
    }

    #[tokio::test]
    async fn the_recorded_status_is_the_one_the_client_received_not_the_upstreams() {
        // `response_status` is documented as "the status the proxy relayed
        // back", and on the relay-failure path it held the UPSTREAM's instead:
        // the client received a `502` and the registry said `200`. A field
        // whose name promises one thing and holds another is the divergence
        // this project has already paid for once — and here it is the more
        // misleading direction, since a reader diagnosing a failed run sees a
        // clean `200` recorded for the request that failed.
        //
        // The upstream status is not information lost: nothing on this path
        // relayed it, `degraded` is latched, and every assertion that reads the
        // registry reports SKIP. A second field to keep it would be surface
        // with no consumer — the same reason `method` and `body` were removed
        // from this record.
        let upstream =
            crate::testkit::stub_that_answers_with_bytes(MIN_RECORDED_BODY_CAP + 1).await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");

        let r = reqwest::Client::new()
            .post(format!("{}/api/show", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect("the proxy must still answer");

        assert_eq!(
            r.status().as_u16(),
            RELAY_BUILD_FAILED_STATUS.as_u16(),
            "the client is answered with the relay failure"
        );
        assert_eq!(
            proxy.records()[0].response_status,
            RELAY_BUILD_FAILED_STATUS.as_u16(),
            "and the record must say the same thing the client was told, not the status of an \
             exchange that was never relayed"
        );
    }

    #[tokio::test]
    async fn records_the_full_request_body_by_hash_not_just_the_path() {
        // The record identifies the WHOLE body, not merely the envelope: the
        // hash is taken over every byte that went on the wire, so a proxy that
        // recorded only the path — or that hashed a capped prefix — fails here.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        // A literal body, so the exact bytes hashed are known to the test
        // rather than dependent on how `serde_json` orders a map.
        const BODY: &str = r#"{"model":"m","stream":false}"#;
        let client = reqwest::Client::new();
        client
            .post(format!("{}/api/chat", proxy.base_url()))
            .body(BODY)
            .send()
            .await
            .unwrap();

        let rec = &proxy.records()[0];
        assert_eq!(rec.path, "/api/chat");
        assert_eq!(
            rec.body_sha256,
            sha256_hex(BODY.as_bytes()),
            "the record must identify the full request body, not just its path"
        );
    }

    /// A `u16` that is not a status code: `StatusCode` accepts `100..1000`, so
    /// `hyper::Response::builder().status(0)` stores an error the following
    /// `.body(..)` hands back. It is the one input that reaches a build-failure
    /// fallback without editing the proxy, because it is the only status of the
    /// five that a CALLER supplies rather than the code.
    const UNBUILDABLE_STATUS: u16 = 0;

    #[tokio::test]
    async fn a_response_the_proxy_cannot_build_is_an_error_not_a_fabricated_success() {
        // The fallback used to be `hyper::Response::new(empty_body())`, which is
        // a **200**: a proxy that could not build its response answered SUCCESS
        // over a failure — the harness fabricating the one outcome it exists to
        // catch, in the component whose whole contract is never to invent a
        // verdict.
        //
        // Driven through `set_injection`, the proxy's own public API, with a
        // status no `StatusCode` can hold. Nothing about the request is
        // special: the builder is what fails.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        proxy.set_injection(Some(Injection::FailModel {
            model: "bad".into(),
            status: UNBUILDABLE_STATUS,
        }));

        let r = reqwest::Client::new()
            .post(format!("{}/api/chat", proxy.base_url()))
            .body(r#"{"model":"bad"}"#)
            .send()
            .await
            .expect("the proxy must still ANSWER: a build failure is a status, not a hang");

        assert_ne!(
            r.status().as_u16(),
            200,
            "a response the proxy could not build must never come back as success"
        );
        assert_eq!(
            r.status().as_u16(),
            LOCAL_BUILD_FAILED_STATUS.as_u16(),
            "an injection is the harness standing in for the backend, so the failure is \
             LOCAL: no forward was attempted and a 502 would name a gateway leg that \
             never existed"
        );
        assert!(
            proxy.is_degraded(),
            "and it must SAY so, or a harness defect reaches the crate as a plain server \
             error and a scenario goes red for something the proxy did"
        );
    }

    #[tokio::test]
    async fn a_poisoned_registry_does_not_report_a_zero_watermark() {
        // `0` is a VALID watermark meaning "the registry was empty", so
        // answering `0` on a poisoned lock hands the next run every earlier
        // run's records — the exact confusion `mark`/`records_since` exist to
        // prevent — and does it while `is_degraded()` reports clean.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let client = reqwest::Client::new();
        client
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .unwrap();
        assert!(
            !proxy.is_degraded(),
            "nothing has gone wrong yet, so the flag must still be clean"
        );

        proxy.poison_for_test(); // a real poisoning, not a flag

        assert_eq!(
            proxy.mark(),
            1,
            "a poisoned registry must recover the real watermark, never fall back to 0"
        );
        assert!(
            proxy.is_degraded(),
            "a poisoned registry must be visible on the degraded flag, or the run \
             reports clean over a registry that may be missing entries"
        );
    }

    #[tokio::test]
    async fn a_poisoned_registry_makes_records_since_report_degraded_too() {
        // Its sibling `push` already marked `degraded`; `records_since`
        // recovered the records but said nothing, so a run whose registry was
        // poisoned only between the push and the read stayed silent about it.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let client = reqwest::Client::new();
        client
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .unwrap();
        assert!(!proxy.is_degraded());

        proxy.poison_for_test();

        assert_eq!(proxy.records_since(0).len(), 1, "the records are recovered");
        assert!(
            proxy.is_degraded(),
            "and the poisoning is reported rather than swallowed"
        );
    }

    #[tokio::test]
    async fn a_poisoned_registry_degrades_but_the_proxy_keeps_serving() {
        // A partial registry degrades the assertions that read it; a dead
        // proxy fails EVERY scenario. Failing forward and saying so is the
        // right direction.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        proxy.poison_for_test(); // see the impl below: a real poisoning, not a flag
        let client = reqwest::Client::new();
        let resp = client
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await;
        assert!(
            resp.is_ok(),
            "the proxy must keep serving after a poisoned lock"
        );
        assert!(proxy.is_degraded());
    }

    #[tokio::test]
    async fn fail_model_only_affects_the_named_model() {
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        proxy.set_injection(Some(Injection::FailModel {
            model: "bad".into(),
            status: 500,
        }));
        let c = reqwest::Client::new();
        let bad = c
            .post(format!("{}/api/chat", proxy.base_url()))
            .body(r#"{"model":"bad"}"#)
            .send()
            .await
            .unwrap();
        let good = c
            .post(format!("{}/api/chat", proxy.base_url()))
            .body(r#"{"model":"good"}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(bad.status(), 500);
        assert_eq!(
            good.status(),
            200,
            "injection must be surgical: rotation needs the second \
             candidate to go through"
        );
    }

    #[tokio::test]
    async fn a_poisoned_injection_lock_keeps_injecting_and_marks_degraded() {
        // Poisoning is STICKY: once the injection mutex is poisoned, every
        // later `lock()` on it keeps failing. `injected_response` and
        // `set_injection` must both recover the rule (so a rotation scenario
        // does not silently stop injecting mid-run) AND mark `degraded` (so
        // the run does not report clean while a lock was poisoned).
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        proxy.set_injection(Some(Injection::FailModel {
            model: "bad".into(),
            status: 500,
        }));
        proxy.poison_injection_for_test(); // a real poisoning, not a flag

        let bad = reqwest::Client::new()
            .post(format!("{}/api/chat", proxy.base_url()))
            .body(r#"{"model":"bad"}"#)
            .send()
            .await
            .unwrap();

        assert_eq!(
            bad.status(),
            500,
            "a poisoned injection lock must still recover the rule and \
             inject, not silently start forwarding"
        );
        assert!(
            proxy.is_degraded(),
            "a poisoned injection lock must be visible on the degraded \
             flag, or the run reports clean while a lock was poisoned"
        );
    }

    #[tokio::test]
    async fn a_method_the_proxy_cannot_parse_is_not_forwarded_as_a_post() {
        // `forward` promises a VERBATIM forward — "same method, same path, same
        // headers, same body" — and then did
        // `Method::from_bytes(..).unwrap_or(Method::POST)`, which substitutes a
        // method the client never sent. It is the same shape as the five
        // `unwrap_or_else(|_| Response::new(..))` build fallbacks:
        // unreachable from the one production caller today (hyper hands over an
        // already-parsed method), aimed the wrong way, and reachable the moment
        // anything else calls it.
        //
        // The direction matters more than the reachability. A substituted POST
        // sends the BACKEND a request the client never made, and everything
        // downstream then describes the substitution — the transparency
        // comparison would report a difference the crate never introduced.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        const UNPARSABLE_METHOD: &str = "BAD METHOD"; // a space is not a token character

        let resp = proxy
            .forward(
                UNPARSABLE_METHOD,
                "/api/chat",
                hyper::HeaderMap::new(),
                Bytes::from_static(b"{}"),
                &upstream.url(),
            )
            .await;

        assert_eq!(
            upstream.received(),
            0,
            "nothing may be forwarded under a method the client did not send — the \
             question has to be put to the far end, because the proxy's own record \
             cannot tell a substituted request from a faithful one"
        );
        assert_eq!(
            resp.status(),
            LOCAL_BUILD_FAILED_STATUS,
            "LOCAL: the parse fails before any forward is attempted, so a 502 would \
             name a gateway leg that never existed"
        );
        assert!(
            proxy.is_degraded(),
            "and it must SAY so, or a harness defect reaches the crate as a plain \
             server error and a scenario goes red for something the proxy did"
        );
    }

    #[tokio::test]
    async fn a_broken_response_read_is_not_answered_as_an_empty_success() {
        // The record half and the request half are guarded elsewhere; this is
        // what the CLIENT observes, which was a fabrication of its own. When
        // `forward_buffered` could not read the body back, the caller answered
        // `.status(status).body(fixed(&[]))` — the real upstream status, which on
        // these paths is a 200, with an EMPTY body. So on the two paths the crate
        // parses as JSON (`/api/show`, `/api/tags`) the crate got a
        // harness-manufactured success, its probe failed to parse a body the
        // backend DID send, and the only thing standing between that and a
        // verdict was the `degraded` latch — a second mechanism every scenario
        // has to remember to consult.
        //
        // The module already defines `RELAY_BUILD_FAILED_STATUS` for this shape:
        // the proxy talked to the backend and then failed to relay what came of
        // it, which is a gateway failure and one the crate can classify.
        let upstream = crate::testkit::spawn_truncating_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let r = reqwest::Client::new()
            .post(format!("{}/api/tags", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect("the proxy must still ANSWER: a relay failure is a status, not a hang");

        assert_eq!(
            r.status().as_u16(),
            RELAY_BUILD_FAILED_STATUS.as_u16(),
            "a body the proxy could not relay must come back as a gateway failure, never \
             as the upstream's success status over an empty body the backend never sent"
        );
        assert_ne!(
            r.status().as_u16(),
            200,
            "answering 200 hands the crate a fabricated empty success on a path it parses \
             as JSON, and then the crate looks like the thing that failed"
        );
        assert!(
            proxy.is_degraded(),
            "the latch stays — it is now the SECOND line of defence rather than the only \
             one"
        );
    }

    #[tokio::test]
    async fn a_broken_response_read_is_not_recorded_as_an_empty_answer() {
        // The upstream promises a 1000-byte body and delivers 10, then closes
        // the connection: `forward_buffered`'s body read must fail. Before
        // the fix, that failure was recorded as a genuine empty response
        // (`response_recorded: true`, empty body) — indistinguishable from a
        // backend that truly answered with nothing.
        let upstream = crate::testkit::spawn_truncating_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let client = reqwest::Client::new();
        // `/api/tags` is a RECORDED_RESPONSE_PATHS entry, so this goes
        // through `forward_buffered`, not the streaming path.
        let _ = client
            .post(format!("{}/api/tags", proxy.base_url()))
            .body("{}")
            .send()
            .await;

        let rec = &proxy.records()[0];
        assert_eq!(rec.path, "/api/tags");
        assert!(
            !rec.response_recorded,
            "a failed body read must be recorded as NOTHING recorded, \
             never as a genuine (empty) response"
        );
        assert!(
            proxy.is_degraded(),
            "a proxy that could not read a response body must SAY so: without \
             this a scenario comparing response bytes sees nothing and blames \
             the crate for what the proxy failed to do"
        );
    }

    #[tokio::test]
    async fn an_unreadable_request_is_not_forwarded_as_an_empty_one() {
        // The client promises 1000 body bytes and sends 10, then closes its
        // write half: the proxy's `body.collect()` must fail. Before the fix it
        // substituted an EMPTY body and forwarded that, so the backend received
        // a request the client never sent — and the transparency scenario, which
        // compares proxied against direct by checksum, could report a difference
        // the crate never introduced.
        //
        // The load-bearing assertion is the one the proxy's own registry cannot
        // make: that the upstream received NOTHING.
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        assert_eq!(upstream.received(), 0, "nothing has been sent yet");

        crate::testkit::send_truncated_request(&proxy.base_url(), "/api/chat").await;

        assert_eq!(
            upstream.received(),
            0,
            "a request the proxy could not read must not reach the backend at all: \
             forwarding a substitute for it is the one option that is wrong"
        );
        assert!(
            proxy.is_degraded(),
            "and the failure must be visible rather than silent, or a run reports clean \
             over a request it mishandled"
        );
        assert!(
            proxy.records().is_empty(),
            "no record either: every field of one would describe a request that was never \
             fully received, and `body_sha256` in particular is what the transparency \
             comparison trusts"
        );
    }

    #[tokio::test]
    async fn hop_by_hop_headers_are_not_relayed_in_either_direction() {
        // Relaying `transfer-encoding` is the one that corrupts rather than
        // merely misinforms: both directions are re-framed by the library that
        // writes them, so announcing the encoding of the connection the message
        // was READ from describes framing that is not the one being sent.
        //
        // Asserted on the classifier, per name, rather than through a live
        // exchange: `hyper` and `reqwest` both strip and regenerate these
        // themselves, so a round trip would go green whether the filter existed
        // or not — which is precisely the mechanism-that-reports-success shape
        // this milestone keeps producing.
        for name in HOP_BY_HOP_HEADERS {
            assert!(is_hop_by_hop(name), "{name} must be filtered");
        }
        // End-to-end headers must survive, or the forward stops being verbatim
        // and the transparency claim stops being checkable.
        for name in ["content-type", "authorization", "accept", "user-agent"] {
            assert!(
                !is_hop_by_hop(name),
                "{name} is end-to-end and must be forwarded untouched"
            );
        }
        // `content-length` is NOT hop-by-hop, and the distinction is
        // load-bearing: the request path drops it for its own reason (the body
        // is rewritten by `reqwest`), while the response path keeps it.
        assert!(!is_hop_by_hop("content-length"));
    }

    #[tokio::test]
    async fn by_default_it_forwards_and_injects_nothing() {
        let upstream = crate::testkit::spawn_echo_server().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let r = reqwest::Client::new()
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(
            r.status(),
            200,
            "there must never be a mock in front of the happy path"
        );
    }

    /// Shorter than [`crate::testkit::stub_that_is_always_slow`]'s delay, so
    /// the bound is what ends the forward and the stub never gets to answer.
    const SHORT_UPSTREAM_TIMEOUT: Duration = Duration::from_millis(100);

    /// Comfortably above [`SHORT_UPSTREAM_TIMEOUT`] and comfortably below the
    /// stub's own delay, so the assertion distinguishes "the bound cut it"
    /// from "the stub eventually answered" without racing a loaded machine.
    const CUT_BEFORE: Duration = Duration::from_millis(400);

    #[tokio::test]
    async fn a_backend_that_never_answers_is_cut_by_the_proxys_own_bound() {
        // The proxy used to build its forward client with no timeout at all:
        // an upstream that accepts a connection and then says nothing would
        // hold the forward open until the RUN's budget expired. Nothing hung
        // forever, but the proxy was the one component in the path without a
        // bound of its own — and an unbounded harness component is what ends
        // up wearing a backend fault.
        //
        // Asserting the 502 alone would pass just as well against a proxy with
        // no timeout, because the stub does answer in the end. The ELAPSED
        // time is what separates the two.
        let upstream = crate::testkit::stub_that_is_always_slow().await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, SHORT_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let started = std::time::Instant::now();
        let r = reqwest::Client::new()
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect(
                "the proxy must ANSWER, not hang: a cut forward is a 502, not a dropped \
                     connection",
            );
        let elapsed = started.elapsed();
        assert_eq!(
            r.status(),
            UPSTREAM_UNREACHABLE_STATUS,
            "a forward the proxy cut short is an upstream problem the crate can classify"
        );
        assert!(
            elapsed < CUT_BEFORE,
            "the proxy's own bound must be what ends the forward, but it took {elapsed:?} — \
             which is the stub answering, not the timeout firing"
        );
    }

    const BODY_DELAY: Duration = Duration::from_millis(300);
    const SLOW_BODY_DELAY: Duration = Duration::from_secs(2);
    const SETTLE_WITHIN: Duration = Duration::from_secs(5);
    // Separates the END of the two bodies of
    // `settle_also_waits_for_a_request_accepted_while_it_waits` by far more than one timer tick.
    const LATE_REQUEST_GAP: Duration = Duration::from_millis(300);

    /// Measured 2026-12-03 against OpenRouter: headers at 3.1 s, whitespace keep-alive every 3 s,
    /// the JSON at 40.7 s. A stamp taken at the headers recorded 3 s of a 41 s completion.
    #[tokio::test]
    async fn a_streamed_completion_is_stamped_when_its_body_ends_not_when_its_headers_arrive() {
        let upstream = crate::testkit::stub_that_delays_its_body(BODY_DELAY).await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let r = reqwest::Client::new()
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect("the stub answers");
        let body = r.bytes().await.expect("the relayed body arrives whole");
        assert_eq!(
            body.as_ref(),
            crate::testkit::DELAYED_BODY,
            "the relay must deliver the padding and the JSON verbatim"
        );
        assert!(
            proxy.settle(SETTLE_WITHIN).await,
            "the record must land once the body ended"
        );
        let recs = proxy.records();
        assert_eq!(recs.len(), 1, "{recs:?}");
        let span = recs[0].finished_at.duration_since(recs[0].started_at);
        assert!(
            span >= BODY_DELAY,
            "stamped after {span:?}, before the body ended ({BODY_DELAY:?})"
        );
    }

    #[tokio::test]
    async fn settle_reports_a_body_still_streaming_as_unsettled() {
        let upstream = crate::testkit::stub_that_delays_its_body(SLOW_BODY_DELAY).await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let url = format!("{}/api/chat", proxy.base_url());
        // A signal, not a sleep: the client says when its headers are back, which proves the
        // proxy accepted the request and is relaying the body.
        let (headers_back, headers_seen) = tokio::sync::oneshot::channel::<()>();
        let client = tokio::spawn(async move {
            let r = reqwest::Client::new()
                .post(url)
                .body("{}")
                .send()
                .await
                .expect("headers arrive");
            let _ = headers_back.send(());
            r.bytes().await.expect("the body arrives")
        });
        // The headers are back long before the body: the request was accepted and is still streaming.
        headers_seen
            .await
            .expect("the client task reports its headers");
        assert!(
            !proxy.settle(Duration::from_millis(100)).await,
            "a body still in flight is not settled"
        );
        client.await.expect("client task");
        assert!(
            proxy.settle(SETTLE_WITHIN).await,
            "it settles once the body ends"
        );
    }

    /// The count is re-read on every wake, not photographed on entry: a request accepted while
    /// `settle` waits must be waited for too, or `settle` returns before that record lands.
    // `current_thread` is spelled out, not left to the default:
    // the ordering below rests on it (see the comment before `watch`).
    #[tokio::test(flavor = "current_thread")]
    async fn settle_also_waits_for_a_request_accepted_while_it_waits() {
        let upstream = crate::testkit::stub_that_delays_its_body(SLOW_BODY_DELAY).await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let url = format!("{}/api/chat", proxy.base_url());
        let fetch = |u: String| async move {
            reqwest::Client::new()
                .post(u)
                .body("{}")
                .send()
                .await
                .expect("headers arrive")
                .bytes()
                .await
                .expect("the body arrives")
        };
        // The first request reports its headers through a signal instead of a 200 ms sleep, and
        // the late one needs no sleep at all.
        // Why, precisely: NOT the order in which `join!` polls its futures (that order is an
        // implementation detail of the macro). It is the single-threaded runtime: the proxy's
        // accept loop is another task on this same thread, so it cannot accept the late request
        // until this task yields, and `settle` reads the in-flight count (1: the first body)
        // before its first yield, whichever branch `join!` polls first. The late request is
        // therefore accepted while `settle` is already parked, and the first body still has its
        // whole `SLOW_BODY_DELAY` to go.
        let (headers_back, headers_seen) = tokio::sync::oneshot::channel::<()>();
        let first_url = url.clone();
        let first = tokio::spawn(async move {
            let r = reqwest::Client::new()
                .post(first_url)
                .body("{}")
                .send()
                .await
                .expect("headers arrive");
            let _ = headers_back.send(());
            r.bytes().await.expect("the body arrives")
        });
        // The first request is accepted and streaming before `settle` starts.
        headers_seen
            .await
            .expect("the first client reports its headers");
        let watch = async {
            let settled = proxy.settle(SETTLE_WITHIN).await;
            (settled, proxy.records().len())
        };
        // A gap, not an ordering device: the late body must END measurably after the first one.
        // Without it both bodies end inside the same timer tick (about 15 ms on Windows) and a
        // `settle` that waited only for the first still reads two records.
        let late = async {
            tokio::time::sleep(LATE_REQUEST_GAP).await;
            fetch(url.clone()).await
        };
        let ((settled, records_at_return), _late_body) = tokio::join!(watch, late);
        first.await.expect("client task");
        assert!(settled, "both bodies ended well inside the window");
        assert_eq!(
            records_at_return, 2,
            "settle returned before the request accepted during its wait had landed"
        );
    }

    #[tokio::test]
    async fn a_client_that_abandons_a_streamed_body_still_leaves_one_record() {
        let upstream = crate::testkit::stub_that_delays_its_body(SLOW_BODY_DELAY).await;
        let proxy = SpyProxy::start(upstream.url(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let r = reqwest::Client::new()
            .post(format!("{}/api/chat", proxy.base_url()))
            .body("{}")
            .send()
            .await
            .expect("headers arrive");
        drop(r); // the client walks away before the body
        assert!(
            proxy.settle(SETTLE_WITHIN).await,
            "an abandoned relay must still resolve its record"
        );
        let recs = proxy.records();
        assert_eq!(recs.len(), 1, "{recs:?}");
        assert!(recs[0].finished_at >= recs[0].started_at);
    }

    /// No upstream is contacted by the tests below: they build the proxy's parts directly.
    const NO_UPSTREAM: &str = "http://127.0.0.1:1";

    /// hyper stops polling a body that reports its end, and drops it instead. A `true` here would
    /// move the stamp from `poll_frame` to `Drop`, which can run after the end already reached
    /// the client: the false overlap the stamp in `poll_frame` exists to prevent.
    #[tokio::test]
    async fn the_recording_body_never_reports_its_end_before_its_final_poll() {
        let proxy = SpyProxy::start(NO_UPSTREAM.to_string(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let inner = fixed(b"");
        assert!(
            hyper::body::Body::is_end_stream(&inner),
            "the fixture's inner body must claim its end, or this test proves nothing"
        );
        let body = RecordingBody {
            inner,
            record: Some(RequestRecord::record_of(b"{}", "/api/chat")),
            remaining: None,
            proxy: proxy.clone(),
            _pending: PendingRecord::accept(&proxy),
        };
        assert!(!hyper::body::Body::is_end_stream(&body));
    }

    /// A relay that panics resolves its count with no record, so the registry is missing one.
    /// The proxy has to say so, or `settle` reports a complete registry that is not.
    #[tokio::test]
    async fn a_relay_that_panics_marks_the_proxy_degraded() {
        let proxy = SpyProxy::start(NO_UPSTREAM.to_string(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _pending = PendingRecord::accept(&proxy);
            panic!("the relay panicked");
        }));
        assert!(caught.is_err());
        assert!(
            proxy.settle(SETTLE_WITHIN).await,
            "the count still resolves"
        );
        assert!(proxy.is_degraded(), "a lost record must degrade the proxy");
    }

    /// The other side of the same rule: a request that records nothing on purpose is not a
    /// lost record, and must not degrade every later run. Passes before the fix by design.
    #[tokio::test]
    async fn a_request_resolved_without_a_record_leaves_the_proxy_healthy() {
        let proxy = SpyProxy::start(NO_UPSTREAM.to_string(), 250_000, TEST_UPSTREAM_TIMEOUT)
            .await
            .expect("proxy bind");
        drop(PendingRecord::accept(&proxy));
        assert!(proxy.settle(SETTLE_WITHIN).await);
        assert!(!proxy.is_degraded());
    }
}
