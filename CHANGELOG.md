# Changelog

All notable changes to `magi-core` are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [5.0.0] - 2026-12-19

A major release. Every change a consumer can observe, with what to do about it, is in
[`docs/migration-v5.0.md`](docs/migration-v5.0.md); this section names them.

### Changed

Breaking at compile time:

- **Rust 1.100.0 or newer is required.** `rust-version` goes from 1.91 to 1.100.0, so an older
  toolchain refuses to build this version.
- **`ConsensusResult::majority_summary` is renamed to `emitted_side_summary`**, with the same
  content. The old name hid what the field holds: the summaries of the agents on the side of the
  emitted verdict. The JSON key changes too: a serialized report now carries
  `emitted_side_summary` and never `majority_summary`. `magi-core`'s own `Deserialize` still
  reads the old key, and if both keys are present they must agree. Code that reads the JSON by
  key name has to look for the new one.
- **Closed for construction outside the crate:** `Validator` (build it with
  `Validator::with_limits`), `MagiError::InputTooLarge`, `MagiError::InvalidInput` and
  `ProviderError::NestedSession`. A literal no longer compiles, and a pattern needs `..`
  (`ProviderError::NestedSession { .. }` for the unit variant).
- **`MagiError::InsufficientAgents` and `MagiError::EndpointDown` become `#[non_exhaustive]` and
  gain `partial: Box<PartialRun>`**; `EndpointDown` also gains `succeeded` and `required`, and
  `MagiError::CrateDefect` gains `partial`. Outside the crate a literal of the first two no longer
  compiles; match all three with `..`. `Display` is unchanged.
- **No longer public:** `reporting::estimate_tokens`, `provider::resolve_claude_alias`,
  `error::MAX_CONTRACT_DETAIL_CHARS`, `finding_id::normalize_path`,
  `finding_id::normalize_category`, `rotation::ModelCapability`, `rotation::run_preflight`,
  `agent::Agent` and `agent::AgentFactory`. The four of them the prelude re-exported leave it
  too, so a `use magi_core::prelude::*` that named one stops compiling. None had a consumer
  outside the crate; the guide names what to use instead.
- **The `test_support` module of the `test-utils` feature is hidden from the published
  documentation** and declared outside SemVer: it may change in any release.

Compiles the same, behaves differently:

- **`ProviderError::Http` no longer puts the response body in its message.** It renders as
  `http error {status}`; the body stays in the `body` field. `failed_agents`, the rotation
  telemetry and the serialized report are built from the message, so the body no longer reaches
  them.
- **`ProviderError::Auth` gains `status: Option<u16>`** (`401` or `403` from an HTTP provider,
  `None` when there was no response). With a status it renders as `auth error {status}` and the
  server's body stays in `message`; without one it renders as before.
- **An unintelligible `Retry-After` is shown by its length.** `RetryAbandoned` with
  `RetryAfterUnintelligible` renders `unintelligible Retry-After (N bytes)`, and the warning
  `RetryProvider` logs for it carries `raw_len` instead of `raw`. The raw value stays in the
  reason's `raw` field. `AbandonReason` now implements `Display`.
- **`Debug` of `ProviderError` and `AbandonReason` hides the server's text**, printing
  `body_len`, `retry_after_raw_len`, `raw_len` and, for an `Auth` with a status, `message_len`
  in place of the text.
- **HTTP providers no longer follow redirects.** Every `3xx`, to any destination, comes back as
  `ProviderError::ResponseContract` with `RedirectRefused`: not retried, never `Http` or
  `Network`, and it condemns no lineage beyond the seat that saw it. Point a redirecting
  `base_url` at its final URL.
- **A `401` or `402` from a provider that reports its endpoint is
  `RotationKind::AccountRefused`** (`"account_refused"`) instead of a transport failure. It
  condemns that endpoint and credential, not the lineage, and rotation moves to a candidate on
  another endpoint. A `403` keeps the transport route.
- **A run that loses its quorum after an account refusal returns `MagiError::AccountRefused`**
  instead of `InsufficientAgents` or `EndpointDown`. The precedence is `CrateDefect`,
  `AccountRefused`, `EndpointDown`, `InsufficientAgents`. A `match` with a `_` arm compiles the
  same and reaches a different arm.
- **A `400` carrying the OpenAI error code `context_length_exceeded` becomes
  `ProviderError::ContextLengthExceeded`** in `OpenAiCompatibleProvider`, where it was `Http`.
  It is not retried, and it takes that model on that endpoint out of the run instead of
  condemning the lineage. Other backends keep the 4.2.0 route.
- **With the strict context guard on, a candidate's window has to cover the output too.** A
  fallback candidate whose measured window is below the estimated input plus its effective output
  cap is turned down with the new cause `WindowBelowInputPlusCap`. With the guard off, nothing
  changes.
- **The default request dialect of `OpenAiCompatibleProvider` is `Dialect::MaxCompletionTokens`**,
  so a provider built with the default sends its cap as `max_completion_tokens` instead of
  `max_tokens`. A server that ignores that field answers without capping the generation and
  without an error; pass `Dialect::MaxTokens` to get the 4.2.0 request byte for byte.
- **A provider built from a bad configuration returns `ProviderError::InvalidConfig`** instead of
  `Network`: a base URL that does not parse, a scheme other than `http`/`https`, or an HTTP
  client that cannot be built. It is not retried and never feeds the endpoint-down latch, and its
  message never repeats the base URL.
- **`ClaudeCliProvider` passes the system prompt in a file**, with `--system-prompt-file`, and
  needs Claude Code CLI 2.1.353 or later. An older CLI fails every call with
  `ProviderError::Process`, whose `stderr` names the option. The option is not listed in
  `claude --help`, so a later CLI could drop it; the guide has the runbook for that case.
- **Header neutralization puts its two spaces at the start of the line.** `neutralize_headers`
  used to insert them right before the keyword (`- MODE: x` became `-   MODE: x`); it now
  produces `  - MODE: x`, so numbered code reaches the model byte for byte after its margin. The
  same rule applies to the error text placed in the retry prompt. Anyone who copies the crate's
  header pattern has to move the two spaces in their copy.
- **`Finding::quote` takes part in `Finding` equality and hashing**, so two findings that differ
  only in their quote are no longer equal. The crate's own deduplication is unaffected. The three
  system prompts now ask for the quote, so their contents and hashes changed.
- **The rotation log event keeps `reasoning = "unsupported"` when it carries
  `reasoning_chars`.** Log output, not part of the API.

### Added

- **Serial dispatch:** `DispatchMode` (`Parallel`, the default, and `Serial(SerialOrder)`),
  `SerialOrder` (default Caspar, Melchior, Balthasar), `MagiBuilder::with_dispatch_mode` and
  `MagiConfig::dispatch`. Serial mode keeps one completion request in flight at a time, and a
  run that can no longer reach its quorum stops dispatching.
- **`PartialRun`**, carried by the errors that cut a run short: `not_dispatched`, plus `causes`,
  `rotations`, `completions` and `extraction_failures` with the types `MagiReport` uses.
- **`LlmProvider::endpoint`** and `EndpointId`, with a default body returning `None`.
- **`RotationKind::scope`** and `CondemnationScope` (`Mage`, `Lineage`, `Endpoint`, `Model`).
- **`LlmProvider::output_ceiling`** and `with_output_ceiling(NonZeroU32)` on `ClaudeProvider`,
  `OpenAiCompatibleProvider` and `OllamaProvider`: every attempt asks for
  `min(max_tokens, ceiling)`. Without a ceiling nothing changes.
- **`RetryClass::ContextLengthExceeded`** and `RotationKind::ContextLengthExceeded`.
- **`RetryClass::InvalidConfig`** and `RotationKind::InvalidConfig` (`"invalid_config"`).
- **`Finding::quote` and `DedupFinding::quote`**, the line a finding objects to, as the model
  copied it. Not verified and not transformed; a value that is not a string, is empty, spans more
  than one line or is longer than 500 characters becomes `None`. Left out of the JSON when
  `None`, not part of the finding `id`, not shown in the markdown report.
- **`PartialEq` and `Eq`** on `AgentRotation` and `RotationEvent`.
- **The `fuzzing` feature**, unstable and outside SemVer, used only by the crate's fuzz targets.

### Removed

- The six items deprecated before 5.0: `AgentFactory::create_agents`,
  `MagiBuilder::with_custom_prompt` (use `with_custom_prompt_for_mode`),
  `schema::ZERO_WIDTH_PATTERN` and `Finding::stripped_title` (use `validate::clean_title`), and
  `OpenAiCompatibleProvider::new` and `with_timeout` (use `with_dialect`).
- The re-pin tooling for the external prompt reference under `tests/fixtures/`
  (`_magi_ref.py` and its two scripts). The prompts are pinned by a SHA-256 fixture generated
  from the crate's own files. No API change.

### Security

- **Credentials are never sent to a redirect target**, because no HTTP provider follows a
  redirect any more.
- **Text a server chose stays out of the error text**: the body of an HTTP error, the body of a
  `401` or `403`, and an unparseable `Retry-After` value. They stay in their typed fields, out
  of `failed_agents`, the rotation telemetry, the serialized report and `Debug`.
- **The CLI provider's system prompt no longer travels on the command line**, where any local
  user who could list processes could read it. It goes into a temp file readable only by its
  owner (mode `0600` on Unix; on Windows it inherits the permissions of `%TEMP%`), deleted when
  the call ends. If the process dies abruptly, Windows deletes it when its last handle closes,
  and on every platform leftovers older than 24 hours are swept before the next temp file is
  created, under the rule the migration guide spells out.

## [4.2.0] - 2026-09-23

### Added

- **`ReasoningControl::Enabled`**, the missing half of the reasoning switch. It forces the
  reasoning channel on where the model has one and the backend honours the control. On a model
  with no channel it does nothing, and the telemetry says so with `ReasoningState::Unsupported`.
  Until now the enum had only `Default` and `Disabled`, which made `Default` easy to read as
  "on". It is not: `Default` is the provider's own position, and a provider can change it
  without notice. To pin the channel on, ask for `Enabled`. `CompletionConfig::default()` stays
  `Default`, so nobody who never mentioned reasoning sees a different request. `ReasoningControl`
  now serializes as the kebab-case tags `default`, `disabled` and `enabled`; an unknown tag is a
  deserialization error.
- **`ReasoningSpelling` and `OpenAiCompatibleProvider::with_reasoning_spelling`** (variants
  `EffortNone`, `EffortMinimal`, `ReasoningEnabledObject`). OpenAI-compatible backends do not
  agree on how to switch reasoning, and the right spelling changes from one model generation to
  the next, so the consumer declares the one its backend was measured to honour. This crate
  never guesses it. With no declaration nothing is sent and the telemetry is
  `ReasoningState::Unsupported`, byte-identical to `4.1.0`.
  - **Read this before declaring one.** A spelling the model rejects comes back as an HTTP 400,
    and a 400 is a transport failure: it condemns the lineage for all three seats of the run,
    not for one. Two cases measured on 2026-09-20: `EffortNone` against `gpt-5-nano` returns
    `400 unsupported_value` ("does not support 'none' with this model"), and `gpt-oss` rejects
    `reasoning_effort: "none"` on OpenRouter with a 400 while ignoring the same field on Ollama
    `/v1`. Check the spelling against the model you pinned first. The table of which spelling
    each measured backend accepts is in the `ReasoningSpelling` rustdoc and in the README
    section on declaring a reasoning spelling.
- **`CompletionRecord::control`**: every completion record now carries the reasoning control its
  attempt was sent with.
- **A `## Completions` section in the human report.** It lists every attempt per seat, in order:
  model, finish, completion tokens against the cap, prompt tokens, the reasoning measurement and
  the control. Until now that data lived only in the JSON report, so a seat that died without
  rotating left nothing readable behind. The section appears only when there is something to
  say: a length cut, a reasoning channel that measured more than zero, an `Unsupported`
  channel, or an attempt sent with a control other than `Default`. In every other run the
  report is byte-identical to `4.1.0`.

### Changed

- **The `ProviderError::EmptyCompletion` message now says what the reasoning channel measured.**
  The error already carried that measurement, and its rustdoc claimed the number reached the
  operator; the message just never printed it. So an empty reply cut at the cap read the same
  whether the model had burned the whole budget reasoning, the backend had spent tokens it did
  not return, or the channel was never measured, and those three call for different fixes. The
  message now ends with one of: `The reasoning channel measured N characters.` (a measured zero
  is printed, not omitted), `The backend ... did not honour the reasoning control; ...`, or
  `The reasoning channel was not measured.` It carries a number and a state only, never the
  model's text. This compiles the same and reads differently: anything matching on the message,
  including `failed_agents` and rotation details, sees the extra clause.
- **`MAX_ROTATION_DETAIL_CHARS` goes from 256 to 600**, so that clause survives in rotation
  details. At 256 the `EmptyCompletion` message, the most common reason a seat rotates, was
  already cut off before its own remedy sentence ended, and the new clause would never have
  fit. 600 clears every combination measured for that message and still bounds what an
  untrusted error body can put into a telemetry record.
- **New defaults.** `CompletionConfig::max_tokens` goes from 16384 to 32768;
  `DEFAULT_CLIENT_TIMEOUT` from 300 s to 600 s; `RetryConfig::operation_budget` from 450 s to
  900 s; `MagiConfig::timeout` from 660 s to 1320 s. `retry_after_cap` stays at 300 s. The cap
  and the timeouts had to move together. A cap the client timeout cannot reach turns every
  length cut into a timeout, and a timeout carries no reasoning measurement, which is exactly
  the evidence the message change above exists to surface. 600 s covers 32768 tokens at 55
  tokens per second or more. `kimi-k2.6`, measured at 36-51 tokens per second on a real prompt,
  falls below that; its two remedies are a longer `with_timeout` for that seat or
  `ReasoningControl::Disabled`, which closed the same seat in about 12 000 tokens. With a
  fallback pool or a probe declared, the worst case per seat roughly doubles, from 66 to 132
  minutes (`Magi::worst_case_per_seat` computes it from the effective configuration). If you
  rely on the defaults, expect longer abandonment times.
- **The operation budget now admits two honoured `Retry-After` waits before it gives up** (before
  this release it admitted one). This follows from the new defaults: the budget doubled to 900 s
  while `retry_after_cap` stayed at 300 s, so a chain of honoured waits is now cut at its third
  check (about 903 s) instead of its second.
- **The native Ollama wire now reports a reasoning switch the model ignored.** When
  `ReasoningControl::Disabled` was requested and a reasoning trace came back anyway (measured:
  `gpt-oss:120b` ignores `think: false`), the telemetry is now `ReasoningState::Unsupported`
  with backend `ollama`. Before, it was a `Measured` count, which read as though the switch had
  worked and the model reasoned regardless. Likewise, `Enabled` with no channel in the reply is `Unsupported` with a
  count of zero. The OpenAI-compatible wire already worked this way.
- **Two `tracing` events on the failure path carry more fields.** The lineage-rotation event
  now names the outgoing model and, when the attempt has them, its cap, completion tokens and
  reasoning measurement. The rejected-verdict event now names the agent and the model instead of
  saying "this model". Log output is not a stability contract; this is noted for anyone who
  parses it.

### Documentation

- `ClaudeProvider`'s rustdoc no longer claims the Messages API has no reasoning switch. It has
  one, and it varies by model. This provider does not implement it, and it declares
  `Unsupported` for both `Enabled` and `Disabled`.
- The `CompletionConfig::max_tokens` rustdoc now cites the measured output ceilings of the
  Claude aliases instead of saying they sit "far above" the default.

## [4.1.0] - 2026-09-14

### Added

- **`OpenAiCompatibleProvider::with_dialect`** and the `Dialect` enum (`MaxTokens`,
  `MaxCompletionTokens`, `#[non_exhaustive]`), so the request's generation cap can be sent under
  the spelling the backend requires. The default stays `max_tokens`, and it was chosen by
  measurement, not by age: Ollama's `/v1` layer accepts `max_completion_tokens` with `200` and
  ignores it, generating past the cap with no error and no signal, while OpenRouter honours both
  spellings. With the default configuration the serialized request body is byte-identical to
  `4.0.0`, and a test pins it against a baseline captured on the untouched tree. Exactly one of
  the two keys is ever emitted; the shape test counts keys exactly. `Dialect` is re-exported from
  the prelude under the `openai-compat` feature.
- **`ExtractionFailureCause::MalformedObject`**, serialized as `malformed-object`. A verdict block
  that parses as JSON but is not a valid agent output (a missing key, a wrong value type) used to
  be reported as `InvalidJson`, and the corrective retry told a model whose JSON was well formed
  that it had sent unparseable text. The new cause reaches the retry template that enumerates the
  seven required keys, routes to `MagiError::Deserialization` (the parser never obtained an agent
  output, so the validation family is the wrong side of that line), and is recorded in
  `extraction_failures` against the model that produced it. Broken syntax and a JSON value that
  ends early both stay `InvalidJson`; the latter is deliberately not `Unterminated`, which means
  the closing marker itself was missing.
- **A test that pins the real boundary of `input_warn_tokens = 0`.** The estimate divides the
  input's byte length by four with integer division, so at threshold zero an input of one to
  three bytes does not warn and four bytes does. The rustdoc used to say any non-empty input
  warned; it now names the boundary, and the test would go red under either a `>=` comparison or
  a switch from bytes to characters. The semantics are unchanged: zero warns always, there is no
  sentinel and no off switch.

### Changed

- A retry that gives up no longer condemns a lineage **run-wide** when the failure was
  mage-local. `RetryProvider` used to wrap every abandonment in `RetryAbandoned`, which the
  core routes to a transport outcome, so a seat that exhausted its budget against, say, a
  third-party backend's timeout took that lineage away from the other two mages over what one
  mage had seen. The two classes that were laundered this way, `External` and a
  `ResponseContract` the reader could not read, now come back **as themselves**: the consumer
  receives the original error where it previously received `RetryAbandoned`, and the failure
  condemns one seat instead of the run. Every other class keeps the typed abandonment, where
  the reason is the diagnosis. This is not new behaviour so much as a symmetry: the loop's
  retries-exhausted exit already returned the original error.
  - **A text channel widens with it.** `External.message` is written by an outside provider
    implementation and now reaches the report, where before it was discarded with the wrapper.
    It is capped at construction and nothing unwraps it past that cap; `ResponseContract.detail`
    is not a second such channel, since this crate authors it, redacts it and caps it.
  - **And one release-only hole is stated rather than left to be found.** Abandoning with no
    original error is unreachable by construction (every failure records one), but if it were
    ever reached, debug builds assert loudly while release builds fall back to the run-wide
    wrapper with only a `tracing` warning as the signal. The fallback points in the dangerous
    direction on purpose: it is the conservative outcome, not the correct one.
  - The two derivations this guarantee rests on are named where they break rather than only
    here: `register_transport_failure` having a single production caller, and the endpoint-down
    latch feeding from one connection classifier. Neither is enforced mechanically in this
    release.

- `529` (Anthropic's `overloaded_error`) is now classified transient and retried with
  backoff, instead of failing fast and condemning the Claude lineage run-wide for all
  three seats over what can be a load spike of seconds. Retrying is the consumer's
  choice: nothing in this crate wraps a provider in `RetryProvider`, so a seat that is
  not wrapped still makes exactly one call and this paragraph does not apply to it. When
  it is wrapped, with the shipped defaults, a sustained `529` can now cost a seat up to
  `max_retries + 1` total attempts (4 with the shipped `max_retries = 3`) against the
  same endpoint before giving up: `RetryClass::Http`
  is not one of the classes in `limited_retry_classes`, so the per-class cap does not
  shorten this chain; what bounds it is `max_retries` and, above that, `operation_budget`.
  Full jitter staggers the three seats' retries so they do not all hit the endpoint at
  once, but it does not reduce the total number of calls made against an
  already-overloaded backend. This does not remove the run-wide condemnation: a `529`
  that persists past the retry budget still reaches the same `Transport` outcome it
  always did; this change moves *when* that happens, not whether it happens.
  `TRANSIENT_STATUSES` is now the single source for this classification: its content is
  pinned exactly by test, and the rustdoc references it instead of repeating it.

- **An in-band CLI failure is now classified by the status the API actually returned.**
  The `claude` CLI passes the upstream HTTP status through its envelope as
  `api_error_status`, and the crate never read it: every failure the CLI reported in
  band became `ProviderError::Process`, which is hard-coded non-retryable. The
  identical condition over HTTP became `ProviderError::Http` and was retried. A rate
  limit was therefore retried on one path and abandoned on the other, with nothing
  saying so. Those failures now become `ProviderError::Http` and go through the same
  table, so a consumer matching on `ProviderError::Process` for them stops matching, and
  **the compiler cannot warn about this**. The behaviour changes with it: a CLI
  `429` can now cost a seat up to four `claude` subprocesses where it previously cost
  one, but only where the consumer wrapped the provider in `RetryProvider`, which
  this crate never does on their behalf. Unwrapped, it is still one subprocess and what
  changed is only which variant reports the failure. A status outside `100..=599`, or one that is not an integer, stays `Process`:
  `Http.status` governs lineage condemnation, so a value no server could have returned
  is not admitted into it.

- **`ProviderError::Process.stderr` can carry a labelled diagnosis instead of the
  child's stderr, and its content changed on two paths.** When the envelope is what
  reported the failure, its `result` travels here labelled, so the field does not claim
  to hold stderr when it does not; and a prompt write that did not complete now carries
  `label_prompt_write_diagnosis` rather than an ad-hoc message. Everything reaching this
  field is bounded. A consumer matching on the text of either will stop matching, and
  nothing about that breaks the build.

- **The CLI provider reports what the backend said about stopping and about output
  size.** Two rustdoc blocks stated the envelope carried no `stop_reason`-equivalent
  field and no output count, each saying "verified", and both had been checked against
  the crate's own view of the wire rather than against a captured envelope, so the check
  confirmed itself. `FinishReason` and `completion_tokens` now arrive populated where
  they previously stayed `None`, so a consumer branching on `None` takes the other
  branch. An unrecognised `stop_reason` keeps its raw value rather than being read as a
  clean stop.

- **`complete()` no longer deadlocks against its own child.** The whole prompt was
  written to the child's stdin before the child was reaped, so a `claude` that filled
  its stderr pipe before reading stdin blocked the pair until the per-agent timeout cut
  it, and the operator was told "timeout", which sent them to look at the network. Both
  sides now proceed concurrently. Two consequences a consumer can observe: a prompt that
  did not reach the child is never reported as success whatever the exit code, because
  the child may have answered on a truncated prompt; and when the child dies mid-write
  it is the child's own exit code that is reported, not the broken pipe the parent
  noticed.

- **The system prompt travels on argv and the documentation now says so.** No cap is
  imposed: Windows allows 32,767 characters for the whole command line and Linux about
  131,072 bytes per argument, so a single number would reject legitimate input on one
  platform or fail to protect the other. The three embedded prompts are well inside both,
  and a test pins their sizes against the figures the documentation publishes.

- **`EndpointDown` no longer aborts a run that has already recovered.** Two connection failures
  on distinct lineages still set the endpoint-down latch, but the run is aborted only when the
  seats that already succeeded plus the seats still in flight can no longer reach `min_agents`.
  A run whose failed seats rotated and produced three verdicts now completes, with the blip
  recorded in the rotation telemetry; before, it was cancelled after the first successful join
  and the other two seats were aborted mid-rotation. A genuinely dead endpoint still aborts as
  soon as the quorum is unreachable, without waiting for the remaining seats, and a quorum lost
  for any other reason (two seats failing on schema, say) still surfaces as `InsufficientAgents`
  rather than as a diagnosis nobody observed. The panic path applies the same rule.
- **`run_preflight` keeps a measurement it already paid for.** The context-window and digest
  probes of a candidate used to run in sequence under one timeout, and a slow digest discarded
  a window that had already been measured, so with `strict_context_guard` on, a slow `/api/tags`
  silently disabled rotation for candidates whose window was known. The two probes now run
  concurrently under a shared deadline (the worst case per candidate stays the same), each
  keeping its own result, and a candidate with a measured window and no digest is eligible:
  the digest check is fail-open by design, and a digest that timed out is an unresolvable one.
  Candidates the strict guard used to filter out over `window: None` now pass.
- **`with_provider` clears a probe declared earlier for the same seat.** After
  `.with_probing_agent(seat, a, ...)` followed by `.with_provider(seat, b)`, the preflight used to
  pair the old probe with the new model and file the window and digest under the wrong key, so
  the eligibility filter judged the seat by another model's numbers. No probe target is emitted
  for that seat any more, and the three maps behind the builder are written by a single private
  method so a future setter cannot desynchronise them. The pool eligibility of such a seat
  therefore changes.
- **Consensus attribution follows the verdict that was emitted, not the count majority.** The
  count treats a conditional vote as an approval while the score weighs it at one half, so the
  two can disagree without any tie: two conditionals and one reject count 2-1 for approval yet
  score exactly zero, and the emitted verdict is `HOLD -- TIE`. `majority_summary` now holds the
  summaries of the emitted side, `ConsensusResult::confidence` sums the confidences of that side
  (so the number changes for the same votes), and `ConsensusResult::dissent` lists the agents
  whose effective verdict differs from the emitted one, which in that case is the two
  conditionals rather than the reject. The alphabetical tie-break that produced the old
  attribution is gone. `AgentOutput::is_dissenting` now takes the verdict to compare against and
  is what the engine uses; its parameter no longer claims to be a majority.
- **`DedupFinding::sources` lists each agent at most once.** An agent whose two findings merged
  into one entry used to appear twice, so `sources.len()` overstated how many mages agreed. The
  order of first appearance is preserved; the field is still a `Vec`, and nothing about its
  ordering changed.
- **The score exactly equal to `epsilon` is a decision, written down.** The classification keeps
  its strict `>`, so that score is `HOLD`; the choice is now stated beside the comparison and
  pinned by a test whose `epsilon` reaches it (the default `1e-9` cannot be hit by any vote
  combination, so a test on the default would prove nothing). Nothing observable changed.
- **Two warnings that repeated on every run are now emitted once per builder**, through one
  shared gate: the shared-digest warning between two primaries, and a new one for a fallback
  pool in which every candidate was rejected by a proven digest collision (a backend that
  answers one digest for every model leaves rotation inert, and the operator is now told).
  Both are `tracing` output, not API; a gate rejects a direct `warn!` in the modules that use
  the gate so the next warning cannot bypass it.
- **The package no longer carries `tests/*.rs`, `tests/common/`, `tests/support/`, `.github/`
  or `ci/`**; see `exclude = [` in `Cargo.toml`, which now lists what leaves and why.
  `tests/fixtures/` stays, because four shipped modules read it from inside `#[cfg(test)]` and
  excluding it made `cargo test` on the published source fail to compile. A consumer who
  vendors the tarball and runs its tests sees fewer files; `cargo` users see nothing.
- **Documentation corrections found while auditing the code they describe.** The banner
  invariant is stated in bytes, the unit its constants define (the two agree only for ASCII,
  which `ReportConfig` requires); the retry-feedback parameter is documented as serving two
  causes, not one; the `retried_agents` cohorts are documented as predating rotation, so
  "retried and not failed" does not prove the retry recovered anything; and the remaining
  comments written in another language in shipped and tracked test files are in English.

### Deprecated

- **`OpenAiCompatibleProvider::new`** and **`OpenAiCompatibleProvider::with_timeout`** (since
  `4.1.0`): both still work and speak the `max_tokens` dialect, and both are removed in the next
  major; migrate to `with_dialect`, which takes the dialect and the timeout explicitly. Every
  call site in this repository was migrated, so the old constructors ship without a caller.
  A consumer building with warnings denied gets a build error rather than a warning.
- **`ConsensusResult::majority_summary`** (since `4.1.0`): its content changed in this release
  to the summaries of the emitted verdict's side, which is not always the count majority, so
  the name is now false. It is renamed `emitted_side_summary` in the next major; until then the
  crate keeps filling it and reads it under `#[allow(deprecated)]` with the reason stated at
  every site.
- `schema::ZERO_WIDTH_PATTERN`: deprecated since `0.2.0`, not by this release. What is new
  here is the version its removal is scheduled for: the next major, together with the
  rename of the consensus summary field, as one decision rather than two. Nothing in this
  repository reads it (a search finds no reader outside its definition), which leaves a
  consumer that still does as the only party affected. `validate::clean_title` is the
  replacement the attribute already names, with the caveat the attribute states (a different
  character set) and, per `clean_title`'s own contract, more normalisation besides (control
  whitespace becomes spaces, then the result is trimmed), so it is not a piece-for-piece swap.

## [4.0.0] - 2026-08-24

### One story, not two: the completion budget and the time budget

These are presented together on purpose. The retry numbers changed **because** the token cap
did, and reading them as two items that happened to land in the same release invites the next
reader to decouple them.

A reasoning model spent its entire output budget reasoning and returned empty content. Raising
the cap to `16_384` is what makes a legitimate verdict fit — and it also more than doubles the
wall clock a futile chain burns (~36 s per attempt at 4096 against ~87 s at 16384, three attempts
deep). That is what made the time defaults, whose incoherence predates this release, impossible
to leave alone.

### The defect this release exists for

A reasoning model, against a large payload, spent its whole output budget reasoning and returned
`content: ""` with `finish_reason: "length"`. The crate never read `finish_reason`, turned that
into an HTTP error carrying a synthetic status of zero, and from there into a **transport**
failure — which condemns a lineage **run-wide**, taking it from the other two mages over what one
mage had seen. The operator was told "transport" and went to look at a network that had answered
`HTTP 200` perfectly.

**A contract failure had been wearing an HTTP error's clothes**, and inherited run-wide semantics
by carrying the wrong type. That is what this release removes.

### Added

- **`CompletionConfig::reasoning` — a `ReasoningControl`, and a provider that cannot honour it
  DECLARES so** rather than ignoring it in silence. The declaration travels as a typed state in
  the telemetry, distinguishable from "supported, and the model did not reason". Failing instead
  would break a heterogeneous trio where the consumer only wanted the channel off where it could
  be; what was never acceptable is doing it silently.

- **`MagiReport.completions` — one record per completion ATTEMPT**, not only the ones that were
  cut. Model, termination reason, cap in force, tokens spent and the reasoning state. Records
  rather than counters: with rotation, *which model* is the question that decides what leaves the
  pool. Recording every one is what tells a consumer **how close** it came, which is the blindness
  this whole release came out of — `4096` did not fail suddenly, it had been scraping by.

- **`reasoning_trace`, opt-in and additive.** Off, the report carries the trace's **length**; on,
  the length **and** its text. The length never disappears. Turning it on accepts four things,
  stated in its rustdoc: the text is the model's, it does not pass the `Validator`, it is not
  redacted, and it is unbounded — measured at ~141 k characters per agent on the models
  tested, multiplied by rotation, with no upper bound: another model reasons more.

- **`MagiReport.pool_eligibility` — which fallback candidates each seat could NOT have rotated
  into, and why.** One row per seat per pool candidate, with `causes` empty meaning eligible.
  Two new public types carry it: `CandidateEligibility` and `IneligibilityCause`, both exported
  from the prelude.

  **It covers seats that never rotated**, which is more than a record of what happened could
  give: it is recomputed from the same inputs the candidate filter reads, not captured from the
  filter as it ran. That also means it reports **every** failing condition rather than the first
  — the real filter is a short-circuiting `&&` chain, so reporting what it saw would name an
  arbitrary member of several true reasons.

  Two things it deliberately does not do, both stated in its rustdoc. It is a **snapshot taken
  before dispatch**, so a lineage that fails halfway through is not reflected here — that is what
  `rotations` is for. And the window comparison it reports is a **coarse lower bound**
  (`chars/4`), which the variant is named for: `WindowBelowCoarseEstimate`, not
  `WindowTooSmall`, because no token count was performed.

  The map is always emitted, so a report this crate wrote never shows it absent; reading back a
  document written before the field existed is the only way to see that, and there the loss is in
  the old document. An empty **vector** for a seat means that
  seat had no candidates at all — which is every seat when no pool was declared — and NOT that
  everything was eligible: the snapshot emits one row per candidate and leaves `causes` empty on
  an eligible one, so "nothing was rejected" is a non-empty vector of empty-cause rows. Keeping
  absent and empty distinguishable is why the field carries no `skip_serializing_if`.

- **`RetryConfig::limited_retry_classes` and `limited_max_retries`.** Classes that can each
  consume a whole client timeout — `Timeout` and `Network` — get their own attempt count
  (default `1`, two attempts) instead of `max_retries`. The cap is resolved from the class of the
  error that **just** happened, so a chain opening with a `429` and meeting a hang on the second
  attempt is governed by the hang. `0` is legitimate ("rotate straight away") and is not
  rejected.
- **`Magi::worst_case_per_seat()`** returns `timeout * calls_per_model * (1 + max_rotations)`
  from the effective configuration. The ceiling used to be emergent: setting `timeout = 1800 s`,
  sensible against a local backend, buys three hours per seat with nothing saying so. It informs
  and never rejects — the moment it refused a configuration it would be the cap this crate
  deliberately does not impose. **Per seat, never per run:** whether a backend parallelises or
  serialises the three mages belongs to the deployment.
- **A warning when `operation_budget` falls below its floor**, where the budget cuts before the
  second attempt of a hang starts — a silent loss of the determinism the per-class count exists
  for. Only the floor: being above the window's ceiling costs wall clock and is exactly what
  raising `client_timeout` produces, which the local-deployment guidance prescribes, so warning
  there would fire on a configuration this crate's own docs instruct. The floor is computed from
  the SHIPPED client timeout, which `RetryConfig` cannot see — if you raised yours, your floor is
  higher and the guard cannot know.
- **A warning when `limited_max_retries` exceeds `max_retries`**, which the retry loop caps, so
  the limited classes would silently get fewer attempts than asked for.

### Changed

- **`RetryConfig::operation_budget` 600 s → 450 s** and **`MagiConfig::timeout` 300 s → 660 s.**
  Waiting times change for a consumer who never configured them, which makes this a contract
  change rather than an internal adjustment. The budget is now a **backstop**: the per-class
  attempt count cuts first, and the budget exists so that if something escapes it the
  abandonment is typed rather than an opaque cut. `450` is not free choice: `[302, 603)` is
  the only window that keeps both properties, and `450` sits inside it.
- **The agent timeout message names the configured ceiling.** It cannot report a measurement —
  this path is only reached when our own timeout fires, so elapsed is always exactly the ceiling —
  so it publishes our number plainly rather than printing it twice as a false comparison. The new
  ceiling crosses the range where infrastructure timeouts live, so a cut an operator sees may
  come from their proxy; publishing our own number makes the difference legible.
- **A hang now produces two requests where it produced four.** If you counted on four, set
  `limited_max_retries` to match `max_retries`; it cannot usefully exceed it, and the crate now
  warns if you try. Consequence worth knowing: `Network` is both attempt-limited and the only
  class feeding the endpoint-down latch, so with rotation engaged a lineage reaches that verdict
  in half the attempts — the threshold is unchanged, the wall clock to reach it is not.

- **`LlmProvider::complete()` returns `Completion`, not `String`.** The trait break that gave
  telemetry a channel: nothing else could carry the termination reason, the tokens spent, the cap
  in force and whether the backend even supports a reasoning control. An outside implementor
  migrates with **two** changes — the signature and the return (`Ok(text.into())`) — and reports
  `NotMeasured`, never zeros. A zero that means "could not measure" is the same lie a defaulted
  `estimated_tokens: 0` would be.

- **`OllamaProvider` completes on native `/api/chat`, unconditionally**, and its
  `OpenAiCompatibleProvider` wrapper is gone. Measured, not assumed: `think: false` is **inert**
  on the `/v1` compatibility layer and effective natively — 602 tokens and a valid verdict in
  7.7 s, against 32 768 tokens and nothing in 2 m 13 s. Shipping the flag on `/v1` would have
  shipped a knob that appears to work.

  Unconditional rather than routed, because a second mode shipped into a public surface costs
  another major to remove, so it does not get removed. `OpenAiCompatibleProvider` keeps the compatibility wire (it gained the `Completion` return and the new deserialization like every provider, but no native routing) and
  remains the path for OpenAI cloud, LocalAI, vLLM, LM Studio and llama.cpp-server.

- **`RotationKind` is typed per cause and `#[non_exhaustive]`, with `is_mage_local()`.** In
  `3.2.0` **two** causes were mage-local while reporting `Transport`, which everywhere else
  means the run was condemned — its own comment said so and `MAGE_LOCAL_PREFIX` had exactly
  two call sites; `3.1.0` carried the distinction in that prefix inside a `detail` string
  because a frozen enum allowed nothing better. **That prefix is gone.** Two more causes join them — an empty completion and a response-contract
  failure, mage-local in substance while classified run-wide, which is the defect this release
  exists to fix — so four causes changed label. `is_mage_local()` returns true for **five** variants:
  those four plus `Schema`, which was already correct. The accessor is not
  sugar: with `#[non_exhaustive]` a consumer must write a `_ =>` arm, and that arm would classify
  the next cause into the wrong category with nothing failing.

- **`CompletionConfig::max_tokens` defaults to `16_384`, up from `4096`.** Not hygiene for its own
  sake: with the real system prompt on a 62k bundle, `glm-5.2` demanded **10 686** completion
  tokens for a valid verdict, so the old default truncated a legitimate verdict from a model that
  is not even the pathological case.
  In a degraded run captured before this change, the second candidate of a seat's rotation chain
  is **measured converging** at both 8 192 and 16 384 — that run would have been 3/3 instead of
  2/3.

  **The Anthropic provider forwards this value without clamping**, and the per-model output
  ceiling varies. The three aliases this crate resolves are all 4.x and sit far above it, so a
  consumer on the default configuration cannot trip on this; a consumer pinning a literal pre-4.x
  model id and never touching `max_tokens` can. See the migration guide.

### Removed

- **`ProviderError::Http { status: 0 }` no longer exists.** The synthetic status is deleted
  outright, so `Http.status` now only ever holds a real HTTP status — which makes lineage
  condemnation honest **by construction** rather than by comment.

  Response-contract failures split by **consequence**, not by case: `ResponseContract` (the
  endpoint returned something unusable) and `EmptyCompletion` (the model produced no content) are
  both **mage-local**, while `NoGeneration` — the backend accepted the request and generated
  nothing, with the token counters **absent** rather than zero — is raised to
  `MagiError::CrateDefect` and **aborts the run**. A defect of ours must not hide in
  `failed_agents`, where model failures land every day.

- **`ClaudeProvider::parse_response` is gone**, folded into that provider's own completion path.

### Fixed

- **The `retry_after_cap` warning relates the wait to the budget**, and fires at `>=`: a
  honoured wait is never interrupted, so one at least as long as the budget runs in full and the
  chain gets at most one of them before abandoning. It deliberately does not compare the accumulated chain, which would fire on this
  crate's own defaults and be silenced on day one.
- **The budget symptom detection declares its scope.** It reads as though it covered the layering
  invariant and does not: it fires at the second attempt, so when the outer timeout cancels the
  call first — the shape of the defect — nothing is emitted. A guard that appears to cover more
  than it does is worse than none.
- **Two `3.3.0` references in published rustdoc are gone.** That version was absorbed by this
  major and was lying to every docs.rs reader.

### Migration

`docs/migration-v4.0.md` covers every observable change, and its **Infrastructure Timeout
Checklist** must be run before upgrading: a proxy that cuts the connection now reaches the crate as
`Network`, the one class that feeds the endpoint-down latch. With rotation engaged, cuts on two
distinct lineages abort the run with an error that does not mention the proxy; without rotation —
the default — there is no latch and the run simply degrades.

## [3.2.0] - 2026-08-10

### Added

- **A rotation probe can now be declared apart from the provider that serves completions.**
  `FallbackPoolBuilder::push_with_probe` and `MagiBuilder::with_agent_and_probe` take the
  provider and the probe as two already-erased `Arc`s, so measuring a candidate's context
  window no longer requires that candidate's *completions* provider to be probe-capable.
  Until now the only production `ProviderProbe` was the Ollama provider, so a consumer that
  could not use it for completions had `window: None` on every candidate — and with
  `strict_context_guard` on, that filtered out the whole pool and rotation did nothing.
  The existing generic constructors are unchanged, remain the recommended door for the
  common case, and now delegate to the new ones, so there is a single registration site.

  Declaring the two roles separately moves one guarantee to the caller: **the probe must
  measure the same model the completions provider reports.** The capability map is keyed by
  the provider's model while the value comes from the probe, and that same key drives the
  digest collision check — so a mis-pointed probe can reject a healthy candidate over a
  collision that does not exist. Both constructors document it.

- **`OllamaProvider::with_timeout`**, closing an asymmetry rather than adding a feature: the
  other two HTTP providers already had it, and this one hardcoded the 300 s default in both
  of the clients it builds. A consumer sizing its layers against a single agent ceiling could
  therefore not use this type for completions at all — which mattered because it is also the
  only one that can probe. `new` delegates with the same default, so nothing changes for
  anyone not passing a timeout.

- **`ProviderProbe::declared_model()`**, a trait method with a defaulting body returning
  `None`, so every existing implementation stays valid and answering is opt-in. A probe that
  answers lets the preflight check the correspondence the decoupled constructors ask the
  caller to maintain: when the declared model disagrees with the one the registered
  completions provider reports, the run **warns**. It never rejects — a probe is not
  authoritative over what a provider serves, and rejecting would contradict the fail-open
  discipline the rest of that path follows. `OllamaProvider` answers. The preflight also
  warns when two probes are registered for one model, where the surviving answer is decided
  by completion order rather than declaration order.

- **A warning when a strict context guard can admit nothing.** With
  `strict_context_guard` on and no candidate carrying a measured window, the window
  pre-filter turns every candidate down: the pool is declared and never eligible. That was
  silent. It now emits a `tracing::warn!` naming the condition and the two ways out. The
  filter itself is untouched — this reports, it does not decide. A pool that is simply
  empty, or a guard that is off, are not this condition and stay quiet.

- `examples/decoupled_probe.rs`, which proves the above compiles from **outside** the crate.
  An in-crate test cannot: there the generic bound is satisfied trivially by a double that
  implements both traits on one type, which never shows the two roles can be split.

### Fixed

- Corrected two rustdoc claims that the retry-defaults coherence work is "tracked for 3.2.0".
  That number now belongs to this release; the defaults work is tracked for **3.3.0**. The
  `3.1.0` entry below is left as written — it is a record of what was true then.
  *[Superseded: `3.3.0` was never cut. That work was absorbed into `4.0.0`. This entry is left
  as written for the same reason it gives for leaving `3.1.0` alone — it records what was true
  then — but a reader arriving here should not go looking for the version it names.]*

## [3.1.0] - 2026-07-31

### Security

- **Credentials in a provider `base_url` are now redacted in every channel this crate
  produces** — `Debug` output and error messages, and therefore the serialized report.
  Both forms are covered: `user:pass@` userinfo and secrets carried in the query string.
  Parameter **names** are kept and their **values** replaced, so a redacted URL still tells
  you which endpoint failed and how it was called.
- **A query secret could reach a different origin through the `Referer` header** on an HTTP
  redirect. The redirect target replaces the URL, so the query is not forwarded *there* —
  but the default client also sends the original URL, query included, as `Referer`. Every
  client this crate builds now disables it. If your endpoint authenticates by query
  parameter and could be redirected, this closed a real exposure.
- **Scope, stated precisely:** this covers **URLs this crate constructs**. It does **not**
  cover a message written by a provider you implemented, nor a server error body that
  echoes your credential back. Both are size-capped; neither is redacted, because
  recognising a secret inside arbitrary text is not something a library can do. Do not put
  secrets in either.

### Fixed

- **`ProviderError` is constructible from another crate again**, via
  `ProviderError::external(message, kind)`. Closing every variant in `2.0.0` removed
  external construction without offering a replacement — a regression, not a design choice.
  An external `LlmProvider` could compile but could not **fail in a typed way** (`E0639`),
  which pushed implementors toward lying with an unrelated variant, returning `Ok` with
  garbage, or panicking. The new `ExternalErrorKind` names the *shape* of a failure;
  whether it is retried and whether it condemns a model lineage stays with this crate.
  `Http` and `RetryAbandoned` stay closed: their fields drive lineage condemnation, not
  just retry timing.
- **`OllamaProvider::new` now accepts the endpoint URL users actually expect to pass.** It took
  the daemon root (`http://localhost:11434`) and appended `/v1` itself, while the sibling
  `OpenAiCompatibleProvider` took its URL **with** `/v1` — so the same-looking parameter meant
  different things in the same crate, and people reported getting it wrong. Both spellings are
  now accepted and produce identical endpoints, so **no existing call breaks**. A reverse-proxy
  prefix is preserved either way. The one deployment this reads wrong — a daemon root that
  genuinely ends in a segment named `v1` — surfaces as a **404 on the completions request**,
  which is a non-retryable HTTP error that condemns the lineage and rotates the seat. The
  native probe, by contrast, degrades silently to "unmeasured" there, because fail-open is its
  designed behaviour. Documented on the constructor.
- **Endpoint construction dropped the query string.** The path was appended *after* it,
  producing a URL that could not authenticate.
- **Response bodies are bounded** — derived from `max_tokens`, with a 1 MiB floor — instead
  of being buffered whole.
- **A `content` field that is absent, `null` or empty** now fails as a schema error rather
  than as an opaque deserialization failure.

### Changed

- **`reqwest` upgraded to 0.13**, which switches the default TLS implementation from the
  platform's native stack to `rustls`. **Certificate trust is unaffected**: this path uses
  the platform verifier, so a CA installed in your operating system's trust store keeps
  working. What changes is the TLS implementation, and therefore the dependency tree —
  relevant if you audit or pin transitive dependencies.
- **Provider error messages changed wording.** Parsing error strings was never a supported
  contract; it is called out because a consumer doing it anyway will break.
- **Reports carry an estimated input size and a warn-only threshold**
  (`MagiReport::input_size`, `MagiConfig::input_warn_tokens`, default 150 000 tokens).
  Crossing it emits a warning and marks the report; **the analysis always runs to
  completion**. The hard limit that rejects is still `max_input_len`, unchanged. The
  estimate is `bytes / 4` — it underestimates non-ASCII text and overestimates dense code,
  so use it for orders of magnitude, not for budgeting a context window.
- **A rotation whose condemnation reached only one agent now says so**, with a `mage-local:`
  prefix on the `detail` in `MagiReport::rotations`. Two causes — an oversized response body
  and a failure reported by a provider you implemented — are recorded with the same kind as a
  run-wide transport condemnation, because that enum is public and exhaustively matchable, so
  a new variant would break your `match`. Until then the distinction lives in the text: a
  reader of a rotation report can tell "this cost one agent its lineage" from "the endpoint was
  unreachable", which is usually the question being asked. Dedicated kinds are planned for the
  next major, where the change is allowed.

### Documented

- **The layering relation `operation_budget + client_timeout <= agent timeout`, which the
  shipped defaults do not satisfy.** With `600 + 300 = 900` against a 300 s agent timeout,
  a hung provider consumes the whole agent budget on the first attempt and **no retry
  happens**. This applies only if you opt into `RetryProvider` — `MagiBuilder::build()`
  does not wrap providers in one.
- **Correction to the 3.0.x notes on rotation.** Describing rotation as firing *after the
  retry chain is exhausted* is inaccurate with the shipped defaults: in the hang case the
  agent timeout cuts first and the chain never exhausts. Choosing better numbers is a
  latency trade-off rather than a fix, and is **tracked for 3.2.0** — a deferral with a
  version on it can be missed visibly, which "tracked separately" cannot.

## [3.0.2] - 2026-07-30

Documentation only. No code, API, or behavior change — the crate compiles and behaves
identically to `3.0.1`. It exists because published docs cannot be corrected in place:
crates.io versions are immutable and docs.rs builds per version.

### Fixed

- **Corrupted characters in the published API documentation.** Ninety-seven runs of
  double-encoded text (`â€”` where an em dash belongs, `â†'` for an arrow) had reached
  `docs.rs` in `3.0.0` and `3.0.1`. The file was mixed — correctly encoded characters sat
  beside broken ones — so only the damaged runs were repaired.

### Changed

- **Internal process identifiers removed from all published documentation.** Roughly 150
  references to milestone numbers, specification requirement ids, scenario ids, task ids and
  review-finding ids (`MS2`, `R16`, `E23c`, `MAGI R2, Caspar [WARNING]`, `See ADR 007`) were
  replaced by what they actually describe. None of them could be resolved by a reader of the
  published crate — several pointed at internal documents that are not distributed at all —
  and they will mean nothing to their own author in a year. The agent names
  (Melchior/Balthasar/Caspar) stay: those are the product, not the process.

## [3.0.1] - 2026-07-30

Defect fixes found by re-running the pre-merge review gate against the published `3.0.0`
tree. No API, contract, or behavior change that a correct caller can observe — the one
behavioral difference is that a *misuse* now degrades instead of producing wrong output.

### Fixed

- **`fit_content` could append a suffix the content never contained.** The report
  formatter's truncation helper assumed, without checking, that the text ended with the
  suffix it was asked to preserve; a `debug_assert!` guarded it, which means release builds
  did not. With the assumption broken it lopped bytes off the tail and appended the suffix
  anyway, so a banner line could render text that was never in the input — and with
  non-ASCII content the same byte offset could land inside a codepoint and panic. The check
  is now a real one (`strip_suffix`): a violation logs a warning and falls back to a plain
  tail cut. The function no longer panics from its own slicing in any profile.
- **The `width < 4` edge case was never verified in CI.** Its test was gated on
  `not(debug_assertions)` while CI builds tests in debug, so the only documented edge case
  of that function went unchecked on every push. It now runs in every profile.
- **Rustdoc contradicted the code in four places** on `fit_content`, including a
  `debug_assert!` shown in the contract that no longer exists, and the whole
  precondition/algorithm block rendering on the wrong function.

### Changed

- Report-config validation lives in **one** place instead of two byte-identical copies, so
  a rule added to one can no longer go missing from the other.
- `normalize_line` no longer allocates twice on the rare path that strips invisible
  characters.
- The CI rule that enforces "one definition of the block locator" is anchored to
  definitions, so documenting the invariant no longer breaks the build by mentioning it.

### Notes

`3.0.0` was published before this gate finished; it carries the `fit_content` defect above.
Prefer `3.0.1`.

## [3.0.0] - 2026-07-30

**The verdict sentinel.** An agent's verdict is now read only from between two marker
lines, each alone on its own line, exactly once:

```
<MAGI_VERDICT>
{ ...the 7-key JSON object... }
</MAGI_VERDICT>
```

Text outside the markers is never parsed. This replaces a parser that *searched* the raw
response for a JSON object shaped like a verdict — a fast path that deserialized the whole
response, plus a scan over candidate objects that selected the one carrying the verdict's
discriminator keys, bounded by a size limit and a probe cap. Searching means choosing, and
choosing means some input is chosen wrong; the worst case was a **fabricated verdict in the
adversarial seat** — an `approve`/`conditional` no model ever formed, entering consensus as
if it were an opinion. That code is deleted outright: no flag, no environment variable, no
Cargo feature restores it. A second, unplanned win: "thinking" models that restate their
schema while reasoning used to produce two verdict-shaped objects, fail closed, and drop a
mage that had actually answered — reasoning now lives outside the markers and can no longer
compete with the verdict.

### BREAKING

- **`MagiBuilder::build()` now rejects any custom prompt that does not carry the marker
  block.** Every resolvable prompt is checked — the three built-in ones and every override,
  including prompts loaded via `with_prompts_dir` — and the check runs **before any provider
  is contacted**; no request is sent for a prompt that fails it. The new
  `MagiError::PromptContract` variant reports which prompt (agent and mode, or an
  unassigned one) and which rule it broke. **Only consumers using `with_custom_prompt*` /
  `with_prompts_dir` are affected** — the built-in prompts already satisfy the check, so a
  consumer that never overrides a prompt sees no change. No signature moved and no item was
  removed, so nothing breaks at the type level; what breaks is *behaviour* — a configuration
  that used to build now returns `Err` — and that is a break under plain SemVer regardless
  of what the type system says, hence a major and not a minor.

  **The fix:** start from `prompts::caspar_prompt()` (now public) and edit it, or copy its
  `## Output format` section into your own prompt verbatim, then check the result with the
  also-public `prompts::validate_prompt` — the exact function `build()` runs. There is
  deliberately no automatic fixer: appending the marker section to a legacy prompt produces
  one that contradicts itself (one half forbids text outside the JSON, the other invites the
  model to reason freely before the markers), and that prompt passes the check while
  performing worse than either half on its own. Migrating means *removing* the old
  instruction, not layering a new one over it.

  If your provider forces `response_format` / structured JSON output, that is a dead end the
  sentinel cannot help with — a model forced to emit raw JSON cannot wrap it in markers.
  Staying on `2.x` is not a fix either: that is the version with the fabrication hole still
  open. The provider has to stop forcing structured output.

### Added

- **`verdict_markers` module** (public, narrow): `VERDICT_OPEN` / `VERDICT_CLOSE`,
  `extract`, `VerdictExtractionError`, `ExtractionFailureCause`. Pure, allocation-light,
  never panics — every failure is a typed `Err`. No new dependencies.
- **`prompts` module is now public**: the three prompt accessors plus `validate_prompt` and
  `validate_prompt_for`. It had to be, or the new build-time check would be a wall with no
  door. Internal resolution helpers stay crate-private.
- **Retry feedback is now selected by the typed failure cause** — seven distinct
  instructions instead of one generic paragraph. A model told it wrote the markers twice can
  fix that; a model told only "re-emit valid JSON" cannot. The old generic instruction also
  told models to emit nothing outside the JSON, which now contradicts the contract.
- **`MagiReport::extraction_failures: BTreeMap<AgentName, Vec<ExtractionFailure>>`** —
  always present and seeded for every dispatched agent, so an empty `Vec` is a positive
  certificate that the seat adhered on every attempt. Each record carries the **model** that
  produced the rejected output, the attempt number, and the cause: with per-agent rotation
  the actionable question is *which model* fails to adhere, not *which seat* happened to
  suffer. A `MagiReport` produced by 2.2.0 still deserializes — the field defaults to empty.
- A `## Extraction Failures` section in the human-readable report, emitted only when at
  least one attempt failed. A clean run's report text is unchanged.
- **Post-validation checks:** an echoed worked example is rejected (`EchoedExample`), and a
  verdict claiming to come from another mage is rejected (`AgentIdentity`). When both would
  fire, the echo is reported — it names the root cause, and its feedback subsumes the other.
- CI now mechanically enforces the "never search outside the markers" rule
  (`ci/check_r0.sh`), so a future change cannot quietly reintroduce the deleted scan.

### Changed

- The three embedded system prompts are re-pinned to the reference implementation's
  sentinel-era prompts, applied verbatim with no local divergence. The worked example moved
  outside the marker block and a non-JSON placeholder took its place inside — which is what
  makes an echo harmless rather than merely less severe.

## [2.2.0] - 2026-07-27

Hardening of invisible-character stripping and of header neutralization. The set
of characters removed from untrusted content and from finding titles is now
defined **by Unicode category** instead of by a hand-written list, and the header
neutralizer no longer depends on that set at all.

**Why a minor and not a patch.** No signature moved and no item was removed, so
this began as a `2.1.1` patch. It ships as a minor under a policy this release
adopts: **a change to the observable output of a public item is a contract
change, and ships as a minor at minimum** — even when the new behavior conforms
*better* to that item's documented contract, as it does here. "It's a bug fix"
does not make an output change a patch, because a consumer's expectations are
set by the behavior they observed, not by our reading of our own docs. A
security motivation is a reason to ship the change, not a reason to hide it in a
patch.

### Fixed

- **Unicode tag characters are now stripped from untrusted content.**
  `U+E0001` and `U+E0020`–`U+E007F` (category `Cf`) encode readable ASCII that is
  invisible to a human reviewing the content, yet many LLM tokenizers emit them
  as text — the classic covert channel for prompt injection. They were absent
  from the enumerated set and survived sanitization intact.
- **`U+180E` MONGOLIAN VOWEL SEPARATOR could bypass header neutralization.**
  It was reclassified `Zs` → `Cf` in Unicode 6.3, so it matched neither the
  strip set nor `\s`. A `MODE<U+180E>:` line in user content therefore passed
  through unprefixed while a model could still read it as a real header.
- Both gaps also let the affected characters reach finding-title dedup, so two
  titles differing only by an invisible were treated as distinct.

- **The header-neutralization bypass is closed at its cause, on both flanks.**
  A blank-rendering character placed next to a reserved keyword used to make the
  neutralizer's pattern fail while a model still read the line as a header.
  Stripping cannot fix this — it removes only the code points someone
  remembered to enumerate, so the next unassigned one reopens the hole. Both
  flanks now require a **non-letter**: the leading group went from `[\t ]*` to
  `[^A-Za-z\r\n]*` and the trailing group from `(\s|:|$)` to `([^A-Za-z]|$)`.
  A bypass would need a character that is invisible *and* an ASCII letter,
  which is a contradiction, so the defense also covers code points that do not
  exist yet. This closes the documented `U+00A0` limitation (MAGI R3 W7).
  Word-continuation discrimination is unchanged — `MODESTY`, `CONTEXTUAL`,
  `---BEGINNING` and `MODEL:` are still not treated as headers.
- The neutralizer now **deliberately over-neutralizes**: any line whose first
  letters are a reserved keyword flanked by non-letters gets two spaces
  inserted immediately before the keyword. Besides `MODE_SELECT`,
  `CONTEXT-free`, `MODE1:` and `MODEÉ`, this reaches shapes common in reviewed
  content — `- MODE: x` becomes `-   MODE: x`, and likewise `| MODE | v |`,
  `> MODE: x`, `"MODE":`, `### MODE`, `2. CONTEXT switch`. Cosmetic on a
  content line, and the intended trade against a sanitizer that can be walked
  past.

### Changed

- The stripping pattern is now `[\p{Cf}\u{2028}\u{2029}\u{2065}\u{202F}]` —
  the exhaustive `Cf` category plus four code points that are deliberately in
  scope but are **not** `Cf`: `U+2028`/`U+2029` (`Zl`/`Zp`), `U+202F` (`Zs`) and
  `U+2065` (`Cn`, unassigned). A category does not age; the list had.
- **Observable behavior of the public `validate::clean_title` changes**: it now
  removes 143 additional invisible code points — tag characters, Arabic and
  Syriac format marks, Egyptian hieroglyph joiners, and musical beam/slur
  controls among them. Two finding titles that differ only by such a character
  now deduplicate together, where previously they did not; only **unlocated**
  findings are affected, since a located finding deduplicates by
  `(file, line, category)` and never routes its title through this path.
  No previously stripped code point stopped being stripped — the new pattern is
  a strict superset, pinned by a non-regression test over the old set.
- `Mn` (nonspacing marks) is **deliberately excluded** — stripping it would
  destroy combining accents in legitimate text. `U+00A0` NBSP remains untouched.
- Diverges from the Python reference, which still enumerates the set; the
  reference is to follow.

## [2.1.0] - 2026-07-27

Per-agent lineage **rotation**: a dead model rotates to another lineage instead
of degrading the run. Fully additive — a consumer that declares no fallbacks
compiles and behaves exactly as 2.0.x.

### Added

- **Per-agent rotation.** Declare a per-mage primary `Lineage`
  (`MagiBuilder::with_agent` / `with_probing_agent`) and a shared, run-wide
  `FallbackPool` (`with_fallback_pool`, `max_rotations`). On a surfaced transport
  error (after the `RetryProvider` exhausts) or a schema failure surviving its
  corrective retry, the mage rotates to the next eligible lineage. A transport
  failure condemns the lineage run-wide; a schema failure is mage-local; a panic
  never rotates.
- **`MagiError::EndpointDown { lineages }`** — a new variant (permitted by the
  existing `#[non_exhaustive]`): two DISTINCT connection-level (`Network`)
  failures fast-fail the run **before** consensus. `Http 5xx` / `Timeout` /
  `RetryAbandoned` condemn a lineage but do NOT count toward this threshold.
- **Rotation telemetry on `MagiReport`.** A new **always-present** JSON key,
  `rotations: BTreeMap<AgentName, AgentRotation>`, is populated for every agent
  (successful and failed) on every run — strict/exhaustive JSON consumers should
  expect it. Each `AgentRotation` carries `model_configured`, `model_used`, the
  ordered `chain` of `RotationEvent` hops (empty when the mage did not rotate),
  and `ran_unmeasured`. When some mage rotated, the human report gains a
  `## Model Rotations` section (`⟲ <agent> rotated: <from> → <to> (<kind>)`); with
  no rotation the text output is byte-identical to 2.0.x.
- **`ProviderProbe` trait + `OllamaProvider` (feature `ollama`).** An optional
  capability trait (context `window` + weights `digest`), separate from
  `LlmProvider`. `OllamaProvider` reuses the OpenAI-compatible completions path
  and adds the native probe: **window** from `POST /api/show`, **digest** from
  `GET /api/tags`. A concurrent, timeout-bounded preflight caches the results so
  rotation eligibility reads them with zero I/O. The digest verify is **fail-open**
  — only two lineages resolving to the SAME digest are rejected; an unresolvable
  digest is trusted by the declared lineage.

### Compatibility

- **Default (no fallbacks declared) preserves 2.0.x behavior** — same dispatch
  FSM, same failure strings, no registry, no endpoint-down. No regression.
- No breaking changes; no new runtime dependencies (`tracing`/`reqwest` already
  present). The `ollama` feature enables `openai-compat`.

## [2.0.0] - 2026-07-25

Backoff/retry hardening plus a deliberate audit of the public API's
extensibility, detailed in the sections below.

### BREAKING

- **`ProviderError` is `#[non_exhaustive]`** (the enum and its struct-like
  variants). External `match` needs a `_ =>` arm and `..` when destructuring.
  This is what lets `Http` carry the server's `Retry-After`, impossible in 1.x.
- **`ConsensusResult`, `Dissent`, `Condition` are `#[non_exhaustive]`.** Reading
  them is unchanged; struct-literal construction from another crate is not.
- **`RetryProvider` no longer exposes public fields.** The removed `pub
  max_retries` / `pub base_delay` are now set through an immutable `RetryConfig`
  (`with_config(inner, RetryConfig)`); read them via `provider.config()`.
- **A 300 s total client timeout where there was none before.** A `complete()`
  call that today takes 400 s and works will, after the upgrade, **fail with
  `ProviderError::Timeout`**. This is the only plausible regression — raise it
  with the provider's `with_timeout` constructor. See the migration guide.
- **A `Retry-After` in date form (or otherwise uninterpretable) now ABANDONS the
  retry** (`ProviderError::RetryAbandoned`) instead of being silently ignored.
- **`ClaudeProvider::map_status_to_error` gains `retry_after_raw` / `received_at`
  parameters** (its visibility stays `pub`).

### Added

- `backoff` module: capped exponential backoff, full jitter, and a
  delta-seconds `Retry-After` parser (total functions — never panic).
- `RetryConfig` with `cap`, `retry_after_cap`, `operation_budget`, and
  `flat_classes` (flat vs exponential backoff per failure class).
- `operation_budget` (default 10 min) bounding the total retry time, and typed
  abandonment (`AbandonReason`) that says *why* retrying stopped.
- `with_timeout` constructors on both HTTP providers; `DEFAULT_CLIENT_TIMEOUT`.
- `tracing` (new runtime dependency) to announce dangerous configurations and
  budget exhaustion — no-op without a subscriber.

### Changed

- `is_retryable` now also treats 408/502/503/504 as transient (local server
  cold-start).
- Waits are no longer the deterministic 1s/2s/4s progression — they carry full
  jitter, so a test asserting exact delays will need updating.

**Worst-case latency with the defaults: ~15 minutes** per `complete()` call
(10 min `operation_budget` + one 5 min timeout). Wrap the call in
`tokio::time::timeout` if you need a harder bound.

## [1.1.1] - 2026-07-17

### Fixed

- **Fabrication-echo hardening.** The worked example embedded in each of the
  three agent prompts carried `"verdict": "approve"`; a model echoing the example
  verbatim could fabricate a clean `approve` in the adversarial (Caspar) seat —
  the worst silent failure the consensus can produce. The example now uses
  `"conditional"` (an echo surfaces as `GO WITH CAVEATS`, visible), matching the
  Python MAGI plugin's prompts from v5.1.0 onward. Pinned by a
  whitespace-normalized property test. This degrades the residual's severity; the
  durable fix (verdict sentinel) is scheduled as its own release.

### Changed

- Prompt re-pin tooling: local divergences from the pinned Python reference are
  now declared once (`tests/fixtures/_magi_ref.py::DIVERGENCES`) and applied
  automatically by both the extractor and the hash-fixture generator, with a
  fail-loud occurrence check — re-pinning is a single command again. The parity
  test was renamed to `test_prompts_match_pinned_reference_sha256`.
- `clippy` 1.97 `unnecessary_sort_by` lint fixed in the consensus engine
  (behavior-preserving; stable severity ordering retained).

## [1.1.0] - 2026-05-25

### Added

- **`OpenAiCompatibleProvider`** (feature `openai-compat`): one provider for OpenAI
  cloud and any OpenAI-compatible local server (Ollama, LocalAI, vLLM, LM Studio,
  llama.cpp-server) via a configurable `base_url`. Pass-through model, optional
  bearer auth, errors mapped to existing `ProviderError` variants. Re-exported in
  the prelude. `basic_analysis` gains `--provider openai-compat --base-url`.

### Notes

- The provider uses `max_tokens` (broad compat with local servers); OpenAI
  reasoning models (o1/o3) that require `max_completion_tokens` are not supported.
- The `reqwest::Client` sets no internal timeout; bound request duration via the
  orchestrator's per-agent timeout.

## [1.0.1] - 2026-05-25

### Fixed

- **`finding_key` rejects a non-positive `line`.** A finding built with
  `Finding::new(...).with_location(file, 0)` now deduplicates by title (no stable
  `id`) instead of producing an `id` over an invalid 1-based line. This aligns the
  `with_location` builder path with `de_opt_line`, which already maps non-positive
  lines to `None`. Only affects the degenerate `line == 0` case set directly via
  the builder; the deserialize path was already correct.

### Internal

- Deduplicated `MAGI_REF_SHA` (and `MAGI_PATH`, the agent set, and the `git show`
  blob reader) into a single `tests/fixtures/_magi_ref.py` imported by both
  `gen_` and `extract_magi_ref_prompts.py` — re-pinning the reference prompts now
  edits one file. No effect on the published crate.

## [1.0.0] - 2026-05-24

First stable release under SemVer. Closes parity with Python MAGI v3.0.0
(structured findings + agent finding-calibration prompts) and freezes the
public API.

### Added

- **`Category` enum** (`magi_core::schema::Category`) — controlled finding
  vocabulary (15 named slugs + `Other`), kebab-case serde with `#[serde(other)]`
  fallback. Parity with Python `finding_id.CATEGORY_SLUGS`.
- **`finding_id` module** (`magi_core::finding_id`) — `generate_finding_id`
  (stable SHA-256[:16] dedup key from `file`/`line`/`category`, cross-language
  parity with Python verified by golden vectors), `normalize_path`,
  `normalize_category`.
- **Structured findings** — `Finding` gains optional `file`, `line`, `category`
  fields (agent-reported, fail-soft deserialization). New `Finding::new` +
  `with_location` / `with_category` builders.
- **Id-aware consensus dedup** — co-located findings (file + line) merge by
  stable `finding_id`; unlocated findings merge by normalized title (unchanged).
  `DedupFinding` gains `file`/`line`/`category`/`id`.
- Agent prompts re-pinned to MAGI v3.0.0 (`62cf5801`): finding calibration
  (likelihood/downgrade, Caspar override) and optional `file`/`line`/`category`
  output fields. The 7 top-level keys are unchanged.

### Changed (breaking)

- **`#[non_exhaustive]`** on `Finding`, `AgentOutput`, `MagiReport`,
  `DedupFinding`, and `Category`. External crates can no longer use struct
  literals or exhaustive `match` on these types. Construct `Finding` via
  `Finding::new(...)`. Closed enums (`Verdict`, `Severity`, `AgentName`, `Mode`)
  remain exhaustively matchable.
- **`ClaudeRequest`, `ClaudeMessage`** (and `build_request_body`) dropped from
  `pub` to `pub(crate)` — HTTP request-shaping plumbing, never part of the
  analysis contract (were not re-exported from the prelude).

### Security

- `Finding.file` / `line` and `DedupFinding.id` are **agent-reported and NOT
  verified** against any source. The diff-grounded hallucination guard (Python
  MAGI v3.0.0 `finding_validation.py`) is deliberately a consumer concern, not a
  library feature. Consumers building review tooling must validate
  located findings against their own diff before trusting them.

### Notes

- New runtime dependency: `sha2` (promoted from dev-dependency) for stable
  finding identity.
- API stability policy: 1.x minors add providers and fields additively;
  `2.0.0` is reserved for the next contract break.

## [0.6.0] - 2026-05-21

### Changed

- **Prose-wrapped agent JSON recovery** in `parse_agent_response` (Python
  MAGI v2.4.2 parity). When an agent wraps its verdict object in
  natural-language prose — before *and now after* the JSON — the parser
  recovers the embedded object instead of failing. The fast path (the
  whole string is the JSON, optionally fenced) is unchanged.
- **Fail closed on ambiguous recovery.** When two or more verdict-shaped
  objects are present (e.g. an agent quotes the schema example beside its
  real verdict), recovery returns no object so the agent fails closed and
  is retried — preventing a fabricated verdict from silently entering
  consensus. Selection is schema-aware via the `agent`/`verdict`
  discriminator keys, not by character span, so a large echoed tool-use
  document cannot shadow the real verdict.

### Security

- The recovery scan is bounded against oversized / adversarial input:
  input larger than 1 MB (`LENIENT_RECOVERY_MAX_BYTES`) skips recovery,
  and at most 2 000 brace positions are probed (`MAX_BRACE_PROBES`).
  Worst-case cost is the product of the probe cap and serde_json's
  recursion limit — both constants — so the scan stays O(1) in
  pathological input size, not O(n^2). Deeply nested input returns an
  error (serde recursion limit) rather than panicking.

### Backward compatibility

- **No public API change.** `parse_agent_response` and the new recovery
  helper/constants are private. Well-formed and preamble-wrapped outputs
  parse exactly as before. The only behavior changes are internal:
  trailing-prose output now succeeds, and ambiguous multi-verdict output
  now fails closed (previously one object was returned).

### Test count

`cargo nextest run --features test-utils` runs **393 tests** (up from
377 in v0.5.0). 16 new parser tests cover trailing prose (incl.
multi-byte UTF-8), fail-closed ambiguity (both orderings), the size and
probe-count bounds (including the exact byte-budget boundary),
truncated / partial objects, in-string brace echoes, and deeply-nested
no-panic.

### Pre-merge gates (CLAUDE.local.md §6)

- **Loop 1** `/requesting-code-review`: clean-to-go (1 iteration; 0
  critical, 0 important)
- **Loop 2** `/magi:magi`: STRONG GO unanimous — Melchior 90%,
  Balthasar 88%, Caspar 85%

## [0.5.0] - 2026-05-16

### Added

- **`MagiBuilder::with_complexity_gate(F)`** — caller-supplied predicate
  `Fn(&str, &Mode) -> bool + Send + Sync + 'static` evaluated by
  `Magi::analyze` after input-size validation but before LLM dispatch.
  When the predicate returns `false`, `analyze` short-circuits with
  `MagiError::SkippedByComplexityGate` and **zero LLM calls are made**.
  Useful for cost control (rate limiters, length thresholds, pre-flight
  triage). See `with_complexity_gate` docstring for evaluation order,
  panic/cost contracts, and composable patterns.
- **`MagiError::SkippedByComplexityGate { reason: String }`** new
  variant, marked `#[non_exhaustive]` so future structured fields
  (e.g., `content_len`, `mode`) can be added without breaking match
  patterns. The `reason` string is library-synthesized in the format
  `"complexity gate rejected: mode={mode}, content_len={N}"`. **This
  format is NOT part of the SemVer contract** — treat as human/log
  output only; count variant occurrences for structured logging.
- **Internal type alias `pub(crate) ComplexityGate`** —
  `Arc<dyn Fn(&str, &Mode) -> bool + Send + Sync>`. A `Result`-returning
  sibling alias may be added in v0.6+ if callers need predicate-supplied
  error context.

### Changed (breaking)

- **`MagiError` is now `#[non_exhaustive]`.** Downstream consumers that
  pattern-match exhaustively on `MagiError` MUST add a `_ => ...` arm.
  This closes the per-variant breaking-change pattern for all future
  releases — additions in v0.6+ will no longer require minor bumps.

### Performance

- Complexity gate path: when the predicate returns `false`, `analyze`
  returns immediately without instantiating the agent factory,
  generating a nonce, or calling any provider. The cost of a skipped
  call is the cost of the predicate plus one `format!` allocation for
  the synthesized reason.

### Documentation

- `with_complexity_gate` rustdoc enumerates the 3-step evaluation
  order (validate-first, then gate, then dispatch) with rationale
  for the order chosen (stateful predicates do not fire on oversize
  inputs).
- Variant doc on `SkippedByComplexityGate` documents the
  `#[non_exhaustive]` contract and instructs consumers to use
  `{ reason, .. }` rest pattern.

### Test count

`cargo nextest run --features test-utils` runs **377 tests** (up from
370 in v0.4.0). 7 new tests cover the gate's allow/block paths, the
content+mode propagation, the default no-gate v0.4.x backward compat,
the stateful rate-limiter use case, the synthesized reason format,
and the validate-first invariant (oversize inputs do not fire the
predicate's side effects).

### Backward compatibility

- All v0.4.x public APIs preserved. Default (no gate set) preserves
  v0.4.x behavior exactly — verified by a dedicated test using the
  `Magi::new` default-builder path.
- New `MagiError` variant means downstream exhaustive matchers must
  add a catch-all arm. Acceptable per project convention (v0.3 added
  `InvalidInput` similarly). Forward-compatible thanks to enum-level
  `#[non_exhaustive]` added in this release.

### Pre-merge gates (CLAUDE.local.md §6)

- **Loop 1** `/requesting-code-review`: clean-to-go (4 iterations)
- **Loop 2** `/magi:magi`: STRONG GO unanimous (2 iterations) — Melchior 92%, Balthasar 85%, Caspar 88%

## [0.4.0] - 2026-05-16

### Added

- **`default_model_for_mode(Mode) -> &'static str`** in `provider.rs`
  (Python v2.2.3 `MODE_DEFAULT_MODELS` parity). All three modes default
  to `"opus"` per Python v2.2.8. Pair with `resolve_claude_alias` to
  obtain the full model id. Re-exported from `prelude`.
- **`MagiReport.retried_agents: BTreeSet<AgentName>`** field — telemetry
  for agents whose first attempt failed schema/parse and were retried.
  Composes with `failed_agents` for two derived cohorts (recovered vs
  retry-also-failed). Serialized only when non-empty
  (`#[serde(skip_serializing_if)]`); default empty on deserialize.
- **`MagiReport` now derives `Deserialize`** (in addition to `Serialize`)
  to support backward-compatible loading of v0.3.x JSON.
- **`MagiBuilder::with_retry_disabled()`** opt-out for latency-sensitive
  deployments. When disabled, schema/parse errors go directly to
  `failed_agents` without a retry attempt (single-shot semantics).
- **`MagiConfig.retry_on_schema_error: bool`** (default `true`) gates
  the retry layer.
- **Cargo feature `test-utils`** exposing
  `magi_core::test_support::RoutingMockProvider` for downstream
  integration tests. Stable only within the v0.4.x line.
- **`examples/basic_analysis.rs`**: Windows console UTF-8 hardening
  (`setup_console_encoding` calls `SetConsoleOutputCP(CP_UTF8)` at
  startup). Failed calls surface a stderr warning. Compile-time guard
  test verifies the cfg-gating on both platforms.
- **`examples/basic_analysis.rs`**: when `--model` is omitted, uses
  `default_model_for_mode(mode)` (Python v2.2.3 parity).

### Changed

- **Single-shot retry on `MagiError::Validation` and
  `MagiError::Deserialization`** during `Magi::analyze`. Agents whose
  first response fails schema or JSON parsing are retried once with a
  corrective prompt that preserves the original `BEGIN/END USER CONTEXT
  <nonce>` envelope verbatim and appends `---RETRY-FEEDBACK---` after
  the END delimiter. Python v2.2.0 + v2.2.4 parity. Provider errors
  (HTTP, network, timeout, auth, nested-session) skip retry — they're
  handled by the orthogonal `RetryProvider` layer.
- **Retry feedback error sanitization** (two-layer): `neutralize_headers`
  for line-start `MODE:` / `CONTEXT:` / `---BEGIN` / `---END` tokens,
  plus literal substring replace of `---RETRY-FEEDBACK---` (anywhere,
  not anchored — closes a regex gap where the trailing `---` lacks the
  expected separator). Prevents second-order injection via error
  strings.
- **Embedded agent prompts** bumped from `MAGI@v2.1.3` (commit
  `668f0e5e`) to `MAGI@v2.2.8` (commit `645932c7`). New prompts
  explicitly require the seven top-level JSON keys (`agent`, `verdict`,
  `confidence`, `summary`, `reasoning`, `findings`, `recommendation`).
- **`Magi.validator`** is now `Arc<Validator>` (was bare `Validator`)
  so the dispatch layer shares the compiled regexes across spawned
  tasks instead of deep-cloning per `analyze()` call.
- **`Agent::execute`** wraps the provider call in
  `CURRENT_AGENT_IDENTITY.scope(self.name, ...)` (a `pub(crate)`
  `tokio::task_local!`) so test-only providers can route responses
  per-agent without parsing the system prompt or polluting
  `CompletionConfig`. Production providers (Claude HTTP, Claude CLI)
  ignore the task-local — no observable behavior change.

### Backward compatibility

- All v0.3.1 public APIs preserved. v0.3.x JSON deserializes cleanly to
  v0.4.0 `MagiReport`; the new `retried_agents` field defaults to
  empty.
- `CompletionConfig` is unchanged from v0.3.1.

### Performance

- **Worst-case latency per agent doubles** when retry triggers (fresh
  `timeout` budget for each of the two attempts). If your application
  configures a custom timeout via `MagiBuilder::with_timeout(d)`, plan
  for 2×`d` as the effective ceiling per agent. Use
  `with_retry_disabled()` to restore v0.3.1 single-shot semantics.

### Documentation

- 19 new BDDs (BDD-01..BDD-19) covering
  prompt SHA, default model, retry FSM (success / fail / no-retry on
  provider errors), telemetry serialization, backward-compat, anti
  injection invariants, AgentName Ord, Windows hardening.

### Test count

`cargo nextest run --features test-utils` runs **366 tests** (up from
324 in v0.3.1). The 42 new tests cover the retry FSM, retry
telemetry, the 2-layer error sanitization, the `test-utils` feature,
the AgentName Ord contract, and the v0.3.1 backward-compat fixture.

## [0.3.1] - 2026-04-19

### Fixed

- Align `opus` alias assertions in `ClaudeProvider` and `ClaudeCliProvider`
  test suites with the resolved model id `claude-opus-4-7`. The alias
  resolution itself was already correct in v0.3.0, but four test
  assertions and their accompanying docstrings still referenced the
  previous `claude-opus-4-6` value, causing the test suite to fail under
  `cargo nextest run --all-features`.

### Yanked

- **v0.3.0 is yanked.** It compiles and the runtime behavior matches
  v0.3.1, but its bundled test suite fails on `cargo test`. Consumers
  running the crate's tests (e.g., during dependency audits) see four
  unrelated failures. Upgrade to v0.3.1.

## [0.3.0] - 2026-04-18

### Changed (breaking)

- **Prompt architecture** consolidated from 9 mode-specific files to 3
  mode-agnostic prompts (one per agent). The `Mode` is now injected via
  the `user_prompt`, not the `system_prompt`.
- **`MagiBuilder::with_custom_prompt(agent, mode, prompt)`** deprecated
  in favor of `with_custom_prompt_for_mode(agent, mode, prompt)`. A shim
  remains in place through v0.3.x; it will be removed in v0.4.0.
- **`Agent::new`** no longer takes a `Mode` parameter. The orchestrator
  resolves the system prompt via `lookup_prompt` and passes it to
  `Agent::execute` directly.
- **`user_prompt` format** changed. The payload sent to the LLM now
  follows the defense-in-depth pipeline:
  ```
  MODE: <mode>
  ---BEGIN USER CONTEXT <32-hex-nonce>---
  <sanitized content>
  ---END USER CONTEXT <32-hex-nonce>---
  ```
  Sanitization pipeline: `normalize_newlines` → `strip_invisibles` →
  `neutralize_headers` (3-layer defense-in-depth, order fixed).
  Consumers that inspect `user_prompt` via mocks must adjust their
  assertions.

### Added

- **`MagiBuilder::with_custom_prompt_for_mode`** — per-mode custom prompt
  override.
- **`MagiBuilder::with_custom_prompt_all_modes`** — mode-agnostic override
  (lookup order: per-mode → all-modes → embedded default).
- **`MagiError::InvalidInput { reason }`** — returned from
  `build_user_prompt` when sanitized content contains the generated
  nonce (fail-closed; probability ~2^-128).
- **72 new unit tests** (pipeline + adversarial + integration + SHA-256
  parity). Total: 324.

### Security considerations

The following limitations are **known and accepted** per the threat model
(Scope IS-NOT section):

- **Case-sensitive header matching.** `mode:`, `Mode:`, `MoDe:` are NOT
  neutralized by `neutralize_headers`. Only exact uppercase `MODE:`,
  `CONTEXT:`, `---BEGIN`, `---END` are matched. This preserves
  Python-MAGI parity. Consumers with stricter threat models must
  pre-filter input.
- **Non-ASCII whitespace.** U+00A0 (NBSP), U+3000 (Ideographic Space),
  and other non-ASCII whitespace characters before a header token are NOT
  absorbed by the regex — they may enable a bypass. Documented as an
  accepted gap; `INVISIBLE_AND_SEPARATOR_RE` omits them.
  Consumers must pre-filter if needed.
- **Nonce entropy ~64 bits.** `fastrand` has an effective state size of
  ~64 bits (not 128). The effective nonce collision probability is
  ~2^-64 per call rather than the theoretical 2^-128. This is acceptable
  per the threat model. A `pub(crate) with_rng_source` escape hatch is
  available for test injection.

### Dependencies

- New: `fastrand = "~2"` (non-cryptographic RNG for per-request nonce).
- New dev-dep: `sha2 = "0.10"` (fixture SHA-256 verification).

### Not included (deferred beyond v0.3.0)

- Verbose-markdown opt-in mode (restoring detail/reasoning paragraphs
  in rendered markdown). Deferred to v0.4+.
- Public `pub trait RngLike` — currently `pub(crate)`. Promote
  additively if a consumer requests it.

## [0.2.0] - 2026-04-18

### Changed (breaking)

- **Claude `opus` alias** now resolves to `claude-opus-4-7` (was `claude-opus-4-6`).
- **`Condition.condition`** is now sourced from `AgentOutput.summary` instead of
  `AgentOutput.recommendation`. Conditions are intended as short one-line blocking
  statements; full recommendations remain in the separate `recommendations` map.
- **`Validator`**: new `validate_mut(&self, &mut AgentOutput) -> Result<(), MagiError>`
  method. The orchestrator pipeline switched to use it so parsed agent outputs now
  flow through consensus with titles already cleaned in-place.
- **Consensus deduplication** no longer collapses interior whitespace. Titles
  differing by internal spacing (e.g., `"SQL injection"` vs `"SQL  injection"`)
  are now treated as distinct findings — aligned with Python MAGI 2.1.3. Dedup
  key uses NFKC normalization + full Unicode case-folding (`caseless` crate)
  instead of `to_lowercase()`.
- **`MagiConfig::max_input_len` default** raised from 1 MB (`1_048_576`) to
  4 MB (`4 * 1024 * 1024`). Consumers exposing the library to untrusted input
  should lower it via `MagiBuilder::with_max_input_len`. Full 10 MB alignment
  with Python is deferred to v0.3.0 pending allocation audit.
- **Report output (markdown)** changes:
  - `## Consensus Summary` section removed. Consumers parsing the rendered
    markdown should read `consensus.majority_summary` from the JSON instead.
  - Dissent section renders one line per dissenter with the `summary` field
    only (no `reasoning` paragraph). The `reasoning` field remains in JSON
    output.
  - Findings section renders one line per finding with fixed-width marker (5)
    and severity (14) columns. No indented detail paragraph; detail remains
    in JSON.
  - `GO WITH CAVEATS` consensus label now includes split count:
    `GO WITH CAVEATS (2-1)`.
  - `majority_summary` entries prefixed with agent display name:
    `"Melchior: <summary> | Balthasar: <summary>"`.
- **Banner rendering**: agent labels now column-aligned to the longest label
  so verdicts start at the same column. Labels that exceed the inner width (50)
  are truncated with `"..."` while preserving the verdict suffix.

### Security considerations

- **`max_input_len` default raised from 1 MB to 4 MB.** Consumers that expose
  `analyze()` to untrusted input should explicitly lower this via
  `MagiBuilder::with_max_input_len(1_048_576)` or similar. The allocation
  envelope is peak ≈ 5× content size during the 3-agent parallel dispatch;
  4 MB default produces ~20 MB peak.
- **`Validator::validate_mut` silently rewrites `Finding.title` in place.** The
  orchestrator pipeline now uses `validate_mut`, so `MagiReport.agents[i].findings[j].title`
  reflects the *cleaned* form (NFKC-ready, invisible-char-stripped) rather than
  the raw LLM output. Consumers that need the raw form must preserve it before
  passing to `Magi::analyze`.

### Added

- **`clean_title`** public function in `validate` module: strips invisible
  Unicode characters and normalizes control whitespace (tabs, newlines, etc.)
  to a single space, matching Python MAGI 2.1.3 semantics.
- **`ReportConfig::new_checked`** constructor that validates ASCII on all
  `agent_titles` values, returning `Result<Self, ReportError>`.
- **`ReportError`** enum for structured reporting errors
  (`NonAsciiTitle { agent, field, value }` variant).
- **`BANNER_WIDTH`** and **`BANNER_INNER`** public constants on `reporting`
  module.
- **`DEFAULT_MAX_INPUT_LEN`** public constant on `orchestrator` module.
- **78 new unit tests** covering zero-width handling, NFKC+casefold, banner
  alignment, fit_content edge cases, dedup ordering, and more. Total test
  count: 250 (up from 172).

### Deprecated

- **`Finding::stripped_title`** is now `#[deprecated(since = "0.2.0")]`. The
  method still exists as a shim over `validate::clean_title`, but with a
  **different character coverage** than v0.1.x — it now strips the Python
  MAGI `_ZERO_WIDTH_RE` set (U+200B-U+200F, U+2028-U+202F, U+2060-U+206F,
  U+FEFF, U+00AD) instead of the v0.1.x `ZERO_WIDTH_PATTERN` set (which
  covered Arabic/Syriac/Mongolian format marks). The method will be
  removed in v0.3.0.

### Dependencies

- New: `unicode-normalization = "~0.1.24"` (NFKC for dedup key).
- New: `caseless = "~0.2.2"` (full Unicode case-folding for dedup key,
  equivalent to Python `str.casefold()`).

### Not included (deferred to v0.3.0)

- **Prompt architecture consolidation** (9 prompt files → 3 mode-agnostic +
  prompt-injection hardening).

## [0.1.2] - 2026-04-05

- Initial public release. 172 tests. MAGI review STRONG GO (unanimous, round 3).
