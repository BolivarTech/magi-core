# Migrating to magi-core 5.0

This guide lists every change in 5.0.0 that a consumer can observe, with what to do about it.

## Removed
The six items below were deprecated before 5.0 and are gone now. Each one has a replacement that
already exists in 4.2, so you can switch before you upgrade. Each entry shows what to write instead,
and every entry but the first also shows the old call, which no longer compiles.

### `AgentFactory::create_agents`

`create_agents` built the three agents from the prompts registered on the `AgentFactory` itself
(`AgentFactory::with_custom_prompt` or a prompt directory). It ignored the overrides set on
`MagiBuilder` with `with_custom_prompt_for_mode` or `with_custom_prompt_all_modes`, which is why it
was deprecated. `AgentFactory` is no longer public at all (see its entry under "No longer
public" below), so there is no old call left to show: code that named it stops compiling at the
module path (`E0603`) before it ever reaches the method. To get the three agents for a run, build a
`Magi` and let it create them. If you registered prompts with `AgentFactory::with_custom_prompt`,
register them with `MagiBuilder::with_custom_prompt_all_modes` instead:

```rust
use std::sync::Arc;
fn new_way(
    p: Arc<dyn magi_core::provider::LlmProvider>,
) -> Result<magi_core::orchestrator::Magi, magi_core::error::MagiError> {
    magi_core::orchestrator::MagiBuilder::new(p).build()
}
```

### `MagiBuilder::with_custom_prompt`

The replacement takes the same three arguments:

```rust,compile_fail,E0599
use std::sync::Arc;
fn old(
    p: Arc<dyn magi_core::provider::LlmProvider>,
    prompt: String,
) -> Result<magi_core::orchestrator::Magi, magi_core::error::MagiError> {
    magi_core::orchestrator::MagiBuilder::new(p)
        .with_custom_prompt(
            magi_core::schema::AgentName::Caspar,
            magi_core::schema::Mode::Design,
            prompt,
        )
        .build()
}
```

```rust
use std::sync::Arc;
fn new_way(
    p: Arc<dyn magi_core::provider::LlmProvider>,
    prompt: String,
) -> Result<magi_core::orchestrator::Magi, magi_core::error::MagiError> {
    magi_core::orchestrator::MagiBuilder::new(p)
        .with_custom_prompt_for_mode(
            magi_core::schema::AgentName::Caspar,
            magi_core::schema::Mode::Design,
            prompt,
        )
        .build()
}
```

### `schema::ZERO_WIDTH_PATTERN`

The pattern covered a different set of characters than the cleaning the crate applies. Call
`validate::clean_title`, which strips the full set and also trims and collapses whitespace:

```rust,compile_fail,E0425
fn old() {
    let _ = &*magi_core::schema::ZERO_WIDTH_PATTERN;
}
```

```rust
fn new_way(title: &str) -> String {
    magi_core::validate::clean_title(title)
}
```

### `Finding::stripped_title`

```rust,compile_fail,E0599
fn old(finding: &magi_core::schema::Finding) -> String {
    finding.stripped_title()
}
```

```rust
fn new_way(finding: &magi_core::schema::Finding) -> String {
    magi_core::validate::clean_title(&finding.title)
}
```

### `OpenAiCompatibleProvider::new`

`with_dialect` states the dialect and the timeout that `new` filled in for you. Pass
`Dialect::MaxTokens` and `DEFAULT_CLIENT_TIMEOUT` to get the request 4.2 sent. This and the next
item need the `openai-compat` feature.

```rust,compile_fail,E0599
use magi_core::providers::openai_compat::OpenAiCompatibleProvider;

let _ = OpenAiCompatibleProvider::new("http://localhost:8000/v1", "my-model", None);
```

```rust
# #[cfg(feature = "openai-compat")]
# fn build() -> Result<(), magi_core::error::ProviderError> {
use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};

let provider = OpenAiCompatibleProvider::with_dialect(
    "http://localhost:8000/v1",
    "my-model",
    None,
    Dialect::MaxTokens,
    DEFAULT_CLIENT_TIMEOUT,
)?;
# let _ = provider;
# Ok(())
# }
```

### `OpenAiCompatibleProvider::with_timeout`

Same replacement, with your own timeout:

```rust,compile_fail,E0599
use std::time::Duration;

use magi_core::providers::openai_compat::OpenAiCompatibleProvider;

let _ = OpenAiCompatibleProvider::with_timeout(
    "http://localhost:8000/v1",
    "my-model",
    None,
    Duration::from_secs(120),
);
```

```rust
# #[cfg(feature = "openai-compat")]
# fn build() -> Result<(), magi_core::error::ProviderError> {
use std::time::Duration;

use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};

let provider = OpenAiCompatibleProvider::with_dialect(
    "http://localhost:8000/v1",
    "my-model",
    None,
    Dialect::MaxTokens,
    Duration::from_secs(120),
)?;
# let _ = provider;
# Ok(())
# }
```

## Renamed

### `ConsensusResult::majority_summary` is now `emitted_side_summary`

The field was never the count majority's summary: it joins the summaries of the agents on the side
of the verdict that was emitted, which the old name hid. The new name says so, and the content is
the same byte for byte.

```rust,compile_fail,E0609
fn old(c: &magi_core::consensus::ConsensusResult) -> &str {
    &c.majority_summary
}
```

```rust
fn new_way(c: &magi_core::consensus::ConsensusResult) -> &str {
    &c.emitted_side_summary
}
```

The JSON key is renamed too. 5.0 writes only the new key but still reads the old one, and if both
are present they must agree. Reading the old key is a 5.x transition: the next major release stops
reading it, so re-save any report you keep in the old form before then. An explicit `null` in either key counts as an absent key:
with `"emitted_side_summary": null` and no old key the report is rejected as missing the summary,
and with the old key present the old value is used.

The two cases the conversion decides itself, conflicting keys and neither key, fail with a
message that names the field. `serde_json` adds a line and column to it, but they point at the end
of the `consensus` object and not at a key.

Reading the old key only helps `magi-core`'s own `Deserialize`. If you read the JSON by key name
(`serde_json::Value`, a list of keys, `jq`), you now receive `emitted_side_summary` and have to
change the name you look for; the old one no longer appears. The field carries text the agents
wrote, so a consumer that sanitizes free-text fields by a list of key names should add the new one.

### Report JSON keys

Every key of the serialized `MagiReport` that 5.0 renames, one line each:

- `majority_summary` → `emitted_side_summary`, inside the `consensus` object.

## Closed for construction

These types can gain fields or variants later without another major release, so outside this crate
you can no longer build them with a literal or take them apart with a pattern that names every
field. Reading them is unchanged. Each pair below shows what stops compiling and what to write
instead.

### `Validator`

Build one with `Validator::with_limits`; the `limits` field is still public, to read or to
reassign on an existing value.

```rust,compile_fail,E0639
use magi_core::validate::{ValidationLimits, Validator};
let _v = Validator { limits: ValidationLimits::default() };
```

```rust
use magi_core::validate::{ValidationLimits, Validator};
let v = Validator::with_limits(ValidationLimits::default());
let _reading_limits_still_compiles = &v.limits;
```

A pattern that names every field needs the `..` now:

```rust,compile_fail,E0638
use magi_core::validate::{ValidationLimits, Validator};
let v = Validator::with_limits(ValidationLimits::default());
let Validator { limits } = v;
let _ = limits;
```

```rust
use magi_core::validate::{ValidationLimits, Validator};
let v = Validator::with_limits(ValidationLimits::default());
let Validator { limits, .. } = v;
let _ = limits;
```

### `MagiError::InputTooLarge` and `MagiError::InvalidInput`

Both variants can only be built inside the crate. `analyze` returns `InputTooLarge` when the input is
longer than `max_input_len`, so a test that needs one calls it with an input one byte over the limit.
Match them with `..`.

```rust,compile_fail,E0639
let _e = magi_core::error::MagiError::InputTooLarge { size: 2, max: 1 };
```

```rust,compile_fail,E0638
fn f(e: &magi_core::error::MagiError) -> Option<usize> {
    match e { magi_core::error::MagiError::InputTooLarge { size, max } => Some(size + max), _ => None }
}
```

```rust
fn f(e: &magi_core::error::MagiError) -> Option<usize> {
    match e { magi_core::error::MagiError::InputTooLarge { size, max, .. } => Some(size + max), _ => None }
}
```

```rust,compile_fail,E0639
let _e = magi_core::error::MagiError::InvalidInput { reason: "r".to_string() };
```

```rust,compile_fail,E0638
fn f(e: &magi_core::error::MagiError) -> Option<&str> {
    match e { magi_core::error::MagiError::InvalidInput { reason } => Some(reason), _ => None }
}
```

```rust
fn f(e: &magi_core::error::MagiError) -> Option<&str> {
    match e { magi_core::error::MagiError::InvalidInput { reason, .. } => Some(reason), _ => None }
}
```

### `ProviderError::NestedSession`

`ProviderError::NestedSession` can no longer be constructed outside the crate; it reports a condition
only `ClaudeCliProvider` detects, and `ProviderError::external` remains the one way for another crate
to build a `ProviderError`. A path pattern such as `matches!(e, ProviderError::NestedSession)` no
longer compiles outside the crate (`E0603`); write `ProviderError::NestedSession { .. }` instead.

```rust,compile_fail,E0603
let _e = magi_core::error::ProviderError::NestedSession;
```

```rust,compile_fail,E0603
fn is_nested_by_path(e: &magi_core::error::ProviderError) -> bool {
    matches!(e, magi_core::error::ProviderError::NestedSession)
}
let _ = is_nested_by_path;
```

```rust
fn is_nested(e: &magi_core::error::ProviderError) -> bool {
    matches!(e, magi_core::error::ProviderError::NestedSession { .. })
}
let _ = is_nested;
```

### Error variants that carry `partial`

`MagiError::InsufficientAgents`, `MagiError::EndpointDown` and `MagiError::CrateDefect` carry the
`partial` field of this release. `InsufficientAgents` and `EndpointDown` are closed in this release;
`CrateDefect` already was. Match all three with `..`; a literal is not available outside the crate.

```rust,compile_fail,E0639
let _e = magi_core::error::MagiError::InsufficientAgents {
    succeeded: 1,
    required: 2,
    partial: Box::default(),
};
```

```rust,compile_fail,E0638
fn f(e: &magi_core::error::MagiError) -> usize {
    match e { magi_core::error::MagiError::InsufficientAgents { succeeded, required, partial } => {
        let _ = partial; succeeded + required } _ => 0 }
}
```

```rust
fn f(e: &magi_core::error::MagiError) -> usize {
    match e { magi_core::error::MagiError::InsufficientAgents { succeeded, required, .. } => {
        succeeded + required } _ => 0 }
}
```

```rust,compile_fail,E0639
let _e = magi_core::error::MagiError::EndpointDown {
    lineages: Vec::new(),
    succeeded: 1,
    required: 2,
    partial: Box::default(),
};
```

```rust,compile_fail,E0638
fn f(e: &magi_core::error::MagiError) -> usize {
    match e { magi_core::error::MagiError::EndpointDown { lineages, succeeded, required, partial } => {
        let _ = partial; lineages.len() + succeeded + required } _ => 0 }
}
```

```rust
fn f(e: &magi_core::error::MagiError) -> usize {
    match e { magi_core::error::MagiError::EndpointDown { lineages, succeeded, required, .. } => {
        lineages.len() + succeeded + required } _ => 0 }
}
```

```rust
fn f(e: &magi_core::error::MagiError) -> Option<&str> {
    match e { magi_core::error::MagiError::CrateDefect { observation, .. } => Some(observation), _ => None }
}
```

### `ReasoningState` stays open to construction

`ReasoningState` is the one type in this area you still build yourself: a provider that reports what
it measured has to be able to say so. Its variants are not closed.

```rust
use magi_core::provider::ReasoningState;
let _state = ReasoningState::Unsupported {
    backend: "my-backend".to_string(),
    chars: Some(1),
    text: None,
};
```

## No longer public

These items had no consumer outside the crate when 5.0 was audited, so they are now private to it.
Each block below shows the old path, which no longer compiles, and, where there is something to do
instead, what to write. The compiler reports `E0603` (private item) when the item still exists in
the build. `provider::resolve_claude_alias` and `error::MAX_CONTRACT_DETAIL_CHARS` exist only with some
provider features enabled (`claude-api` or `claude-cli` for the first, `claude-api` or
`openai-compat` for the second), so without them the error is `E0425` (not found). `rotation::run_preflight`
is compiled only for the crate's own tests, so outside the crate it is always `E0425`.

### `reporting::estimate_tokens`

`MagiReport.input_size` already carries the estimate for the input of a run.

```rust,compile_fail,E0603
let _ = magi_core::reporting::estimate_tokens("x");
```

### `provider::resolve_claude_alias`

The Claude providers resolve model aliases themselves.

```rust,compile_fail,E0603
let _ = magi_core::provider::resolve_claude_alias("opus");
```

### `error::MAX_CONTRACT_DETAIL_CHARS`

The cap is documented on `ResponseContract`.

```rust,compile_fail,E0603
let _ = magi_core::error::MAX_CONTRACT_DETAIL_CHARS;
```

### `finding_id::normalize_path` and `finding_id::normalize_category`

Call `generate_finding_id`, which applies both.

```rust,compile_fail,E0603
let _ = magi_core::finding_id::normalize_path("a");
```

```rust,compile_fail,E0603
let _ = magi_core::finding_id::normalize_category(None);
```

```rust
let _id = magi_core::finding_id::generate_finding_id("a.rs", 1, magi_core::schema::Category::Other);
```

### `rotation::ModelCapability` and `rotation::run_preflight`

The preflight is internal to a run. `CandidateEligibility` exposes its result.

```rust,compile_fail,E0603
fn f(_: &magi_core::rotation::ModelCapability) {}
```

```rust,compile_fail,E0425
let _ = magi_core::rotation::run_preflight(Vec::new());
```

### `agent::Agent` and `agent::AgentFactory`

Build a run with `MagiBuilder`; it creates its agents itself.

```rust,compile_fail,E0603
fn f(_: &magi_core::agent::AgentFactory) {}
```

```rust,compile_fail,E0603
fn g(_: &magi_core::agent::Agent) {}
```

```rust
let _builder = magi_core::orchestrator::MagiBuilder::new;
```

## Behaviour changes

### New: serial dispatch

The three seats can now run one after another instead of all at once. Nothing changes unless you
ask for it: the default is still parallel. The additions are:

- `DispatchMode`, with `Parallel` (the default) and `Serial(SerialOrder)`. It is
  `#[non_exhaustive]`, so a `match` on it needs a `_` arm.
- `SerialOrder`, the order the seats run in. `SerialOrder::new` takes the three seats first to
  last and returns `MagiError::InvalidInput` when one is repeated; `SerialOrder::default()` is
  Caspar, Melchior, Balthasar.
- `MagiBuilder::with_dispatch_mode`, and the public field `MagiConfig::dispatch` that it sets.

All three types are in the prelude.

```rust,no_run
use magi_core::prelude::*;
# fn provider() -> std::sync::Arc<dyn LlmProvider> { unimplemented!() }
let order = SerialOrder::new([AgentName::Caspar, AgentName::Melchior, AgentName::Balthasar])?;
let magi = MagiBuilder::new(provider())
    .with_dispatch_mode(DispatchMode::Serial(order))
    .build()?;
# let _ = magi;
# Ok::<(), MagiError>(())
```

In serial mode at most one completion request is in flight at a time, and the preflight probes
of a fallback pool run one call at a time as well. Validation, retries, rotation, consensus and
the report are the same as in parallel mode. What changes is the wall clock, which becomes the
sum of the seats, and a run that can no longer reach its quorum stops dispatching early. The
rustdoc of `DispatchMode::Serial` gives the worst-case formula.

### Errors that cut a run short now say which seats never ran

With `DispatchMode::Serial` a run dispatches its three seats one after another, and it stops as
soon as the quorum can no longer be reached. The seats it never sent would otherwise show up
nowhere. Three error variants now carry a `partial: Box<PartialRun>` field, and
`PartialRun::not_dispatched` names those seats.

None of the three puts `partial` into its `Display` text. Code that only turns the error into a
string (logs, metrics) will not see the undispatched seats, so read the field instead.

`PartialRun` is `#[non_exhaustive]` and may gain fields in a later release. It derives `Serialize`
but not `Deserialize`.

#### `MagiError::InsufficientAgents`

Now `#[non_exhaustive]`, the variant gains `partial`. Outside the crate a pattern needs `..`, and
a literal no longer compiles.

```rust
use magi_core::prelude::*;

fn describe(err: &MagiError) -> Option<String> {
    match err {
        MagiError::InsufficientAgents { succeeded, required, partial, .. } => Some(format!(
            "{succeeded}/{required}, never sent: {:?}",
            partial.not_dispatched
        )),
        _ => None,
    }
}
# let _ = describe;
```

In serial mode the error can arrive before every seat has run. Once the seats that already failed
leave too few possible verdicts, no further seat is dispatched. Those seats are in
`partial.not_dispatched`. A `min_agents` larger than the number of seats is refused before
anything is sent, with all three seats in `partial.not_dispatched`. In parallel mode nothing
changes: every seat runs, and `partial.not_dispatched` is empty.

`ConsensusEngine::determine` also returns this variant, with an empty `partial`: the engine does
not know how the seats were dispatched.

#### `MagiError::EndpointDown`

This variant also becomes `#[non_exhaustive]`, and it gains three fields:

- `succeeded`: the valid verdicts the run held when it was cut, with the same meaning as in
  `InsufficientAgents`;
- `required`: the effective `min_agents`, where a configured `0` counts as `1`, again as in
  `InsufficientAgents`;
- `partial`: in serial mode, the seats never dispatched; empty in parallel mode.

The shape is now `EndpointDown { lineages, succeeded, required, partial, .. }`. A pattern needs
`..`, and a literal no longer compiles outside the crate. `Display` is unchanged; none of the three
new fields is part of the text.

#### `MagiError::CrateDefect`

Nobody outside the crate could build this one before, since it was already `#[non_exhaustive]`.
It gains `partial`, with the seats a serial run never dispatched.

`joined_before_abort` and `partial.not_dispatched` do not split the seats between them.
`joined_before_abort` lists the seats joined before the abort, without the seat that hit the
defect, which is named on its own in `agent`. `not_dispatched` lists the seats never launched,
which only happens in serial mode. A third group appears in neither list: in parallel mode, seats
that were dispatched and then aborted before they were joined. So "every seat except these" is not
the set of seats that ran.

#### `PartialRun` carries what each seat did

Besides `not_dispatched`, `PartialRun` now has four per-seat maps, with the same types as the
matching fields of `MagiReport`:

- `causes`: the failure strings `failed_agents` would have held. They never include the body of
  an HTTP error.
- `rotations`: the rotation records `rotations` would have held. Empty when the run has no
  fallback pool. With a pool, a seat that was never dispatched keeps its chain-empty record.
- `completions`: the completion records `completions` would have held.
- `extraction_failures`: the extraction failures `extraction_failures` would have held.

The change is additive. Read the fields by name, with `..` in patterns; the code that already
renders a report can then render a failed run:

```rust
use magi_core::prelude::*;

fn causes(err: &MagiError) -> Option<&std::collections::BTreeMap<AgentName, String>> {
    match err {
        MagiError::InsufficientAgents { partial, .. }
        | MagiError::AccountRefused { partial, .. }
        | MagiError::EndpointDown { partial, .. }
        | MagiError::CrateDefect { partial, .. } => Some(&partial.causes),
        _ => None,
    }
}
# let _ = causes;
```

When a run is cut with seats still in flight (an abort in parallel mode), those seats appear in no
map: treat the maps as a hint, not a census. `ConsensusEngine::determine` returns every map empty,
because the engine never sees the dispatch; empty there means unknown, not clean.

#### `AgentRotation` and `RotationEvent` derive `PartialEq` and `Eq`

Both types gain `PartialEq` and `Eq`, an additive change: two rotation maps can now be compared
directly.

### Changed: the default request dialect of `OpenAiCompatibleProvider`

`Dialect::default()` is now `Dialect::MaxCompletionTokens`. A provider built with the default
dialect sends its output cap as `max_completion_tokens`, the field OpenAI documents for its current
models, instead of `max_tokens`. Nothing else in the request changes: same keys, same order, the
cap in the same position.

Before (4.2.0 and earlier, default dialect):

```json
{"model":"m","messages":[...],"max_tokens":32768,"temperature":0.0}
```

After (5.0.0, default dialect):

```json
{"model":"m","messages":[...],"max_completion_tokens":32768,"temperature":0.0}
```

Code that passes `Dialect::MaxTokens` or `Dialect::MaxCompletionTokens` explicitly is not
affected. The deprecated `new` and `with_timeout`, which always passed `Dialect::MaxTokens`, are
gone in 5.0 (see "Removed" above).

What has been measured, and when:

- Ollama's `/v1` endpoint discarded `max_completion_tokens` without an error in 2026-09. It
  honours the field as of a measurement on 2026-12-17 against Ollama 0.40.22.
- OpenRouter honours both fields (2026-12-17: with a cap of 16, `finish_reason: length` and 16
  completion tokens under either one).
- OpenAI documents `max_completion_tokens` for its current models.
- vLLM, llama.cpp-server, LM Studio and LocalAI have **not** been measured.

The risk is a server that ignores `max_completion_tokens`. It still answers `200`, but nothing
caps the generation, and no error tells you so. If your server is one of the unmeasured ones, or
an Ollama older than 0.40.22, check that a low cap actually cuts the answer. The report already
holds what you need to see it after the fact: a `CompletionRecord` whose `completion_tokens` is
above its `cap` came from a server that did not apply the cap. The crate does not raise a warning
for it. If the cap is ignored, go back to the classic field:

```rust
# #[cfg(feature = "openai-compat")]
# fn build() -> Result<(), magi_core::error::ProviderError> {
use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};

let provider = OpenAiCompatibleProvider::with_dialect(
    "http://localhost:8000/v1",
    "my-model",
    None,
    Dialect::MaxTokens,
    DEFAULT_CLIENT_TIMEOUT,
)?;
# let _ = provider;
# Ok(())
# }
```

With `Dialect::MaxTokens` the request body is byte for byte the one 4.2.0 sent by default.

### Changed: the body of an HTTP error is no longer part of its message

**Was.** `ProviderError::Http` rendered as `http error {status}: {body}`. The body is text the
server chose, capped at 8 KiB but never redacted, so a server that echoed your credential back put
it into `failed_agents`, the rotation telemetry and the serialized report, which are all built from
the error's message.

**Is.** The message is `http error {status}`. The body is still in the variant's `body` field,
capped and marked when cut, for whoever reads it there. When a seat fails inside a run that still
reaches its quorum, the orchestrator keeps only the message, so the body is no longer in
`failed_agents` or anywhere else in the report, and no error returned by `analyze()` carries it.

**What you do.** Code that searched the message for the body has to read the field instead. To keep
the body of a seat that failed, wrap its provider in an `LlmProvider` of your own that reads it
from the error `complete` returns:

```rust
use magi_core::prelude::*;

fn body_of(err: &ProviderError) -> Option<&str> {
    match err {
        ProviderError::Http { body, .. } => Some(body.as_str()),
        _ => None,
    }
}
# let _ = body_of;
```

The `stderr` of `Process` and the `message` of `External` still travel in the error text; the
README section "Credentials in a provider URL" lists which channel is which. `Auth` has its own
section below.

### Changed: an unintelligible `Retry-After` is shown by its length

**Was.** `ProviderError::RetryAbandoned` rendered its reason with `{:?}`, so an unparseable
`Retry-After` printed the header's raw value, which the server chose.

**Is.** The reason renders as `unintelligible Retry-After (N bytes)`, with `N` the length of the
raw value. The other two reasons print as before, for example
`retry abandoned after 2 attempt(s): OperationBudgetExhausted { elapsed: 601s, budget: 450s }`.
The warning `RetryProvider` logs when it abandons for this reason carries a `raw_len` field in
place of `raw`. The raw value stays in `AbandonReason::RetryAfterUnintelligible { raw, .. }`.

**What you do.** Read `raw` from the reason if you need it. A log filter or alert keyed on the `raw`
field of that warning has to move to `raw_len`. `AbandonReason` now implements `Display`.

### Changed: `Debug` of `ProviderError` and `AbandonReason` hides the server's text

**Was.** Both derived `Debug`, so `{:?}`, `{:#?}` and an `unwrap()` on an error printed the HTTP
body, the raw `Retry-After` values of an `Http` error, and the raw value of an unintelligible
`Retry-After`.

**Is.** Both implement `Debug` by hand. The output has the same shape as before, except for three
fields, each replaced by its length in bytes under a `_len` name:

- `Http`: `body_len: N` in place of `body`, and `retry_after_raw_len: N`, the summed length of
  every raw `Retry-After` value (`0` without the header), in place of `retry_after_raw`;
- `AbandonReason::RetryAfterUnintelligible`: `raw_len: N` in place of `raw`.

For example: `Http { status: 500, body_len: 21, retry_after_raw_len: 0, received_at: None }`.
`MagiError::Provider` prints through the same `Debug`.

**What you do.** Read `ProviderError::Http { body, retry_after_raw, .. }` or
`AbandonReason::RetryAfterUnintelligible { raw, .. }` from the fields, and update anything that
compares the output of `{:?}` for these types.

### Changed: `ProviderError::Auth` carries its HTTP status, and its text stops showing the server's body

**Was.** `ProviderError::Auth` had a single field, `message`, and rendered as
`auth error: {message}`. For a `401` or a `403` that message was the body the server sent, which
may echo your credential, so it reached `failed_agents`, the rotation telemetry and the serialized
report.

**Is.** `Auth` gains `status: Option<u16>`. The three HTTP providers fill it with the status they
saw (`401` or `403`); it is `None` when there was no HTTP response, as for an unknown model alias,
and then `message` is text this crate wrote.

- With a status, the message is `auth error {status}` (for example `auth error 401`) and the
  server's body stays in `message`.
- Without one, the message is `auth error: {message}`, as before.
- `Debug` follows the same rule: `Auth { message_len: 17, status: Some(401) }` with a status,
  `Auth { message: "unknown model alias", status: None }` without.

A `403` keeps its route in a run (it is still reported as `transport`); only its text changes.
Neither a `401` nor a `402` is retried by `RetryProvider`, and a `402` is still
`ProviderError::Http { status: 402, .. }`.

**What you do.** `Auth` was already `#[non_exhaustive]`, so a pattern that names `message` with
`..` keeps compiling, and a literal never did outside the crate. To tell a rejected credential
from a forbidden one, read `status`. To see the server's text, read `message` from the error that
`complete` returns, as for the `Http` body above; inside a run only the message is kept, so the
text is not in the report, and not in `partial.causes` when the run fails. Anything that searched `failed_agents` for the
body of a `401` or `403` has to look for `auth error 401` or `auth error 403` instead.

### New: `LlmProvider::endpoint` names the endpoint a provider talks to

**Is.** `LlmProvider` gains `fn endpoint(&self) -> Option<EndpointId>`, with a default body that
returns `None`. It is additive: an implementation outside this crate does nothing and keeps
compiling. `ClaudeProvider`, `OpenAiCompatibleProvider` and `OllamaProvider` return `Some`;
`ClaudeCliProvider` returns `None`, because it has no URL, so with the CLI a `401` or a `402`
keeps the route it had in 4.2.0.

An `EndpointId` is the origin (scheme, host and port, the default port made explicit) plus the
credential the provider sends, never the path or the query. Two keys against one host are two
endpoints; one key on two routes of one host is one. The credential enters as a truncated hash
that is never shown: `Display` gives `https://api.example.com:443`, and `Debug` the same text
inside `EndpointId("…")`.

**What you do.** Nothing, unless you implement or wrap `LlmProvider`. An external provider
cannot return `Some` (there is no public constructor), so leave the default. A wrapper should
forward the call to the provider it wraps, as `RetryProvider` does; one that does not hides the
endpoint, and a `401` or `402` behind it keeps the 4.2.0 route. The value is fixed for the life
of a provider: to rotate a credential, build a new provider.

### New: a provider can declare its model's output ceiling

**Is.** `LlmProvider` gains `fn output_ceiling(&self) -> Option<u32>`, with a default body that
returns `None`, and `ClaudeProvider`, `OpenAiCompatibleProvider` and `OllamaProvider` gain
`with_output_ceiling(NonZeroU32)`. Both are additive. Once a ceiling is declared, every attempt
against that provider asks for `min(max_tokens, ceiling)`, the corrective retry included, and
`CompletionRecord::cap` and `ProviderError::EmptyCompletion` show the value that was asked for.
Without one, nothing changes: requests and reports are the ones 4.2.0 produced.

Until now one `max_tokens` went to every model. A model with a lower ceiling of its own answered
with a `400`, which condemned its lineage for all three seats.

```rust
# #[cfg(feature = "openai-compat")]
# fn build() -> Result<(), magi_core::error::ProviderError> {
use std::num::NonZeroU32;

use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider};

let provider = OpenAiCompatibleProvider::with_dialect(
    "https://openrouter.ai/api/v1",
    "vendor/model",
    Some("sk-...".into()),
    Dialect::MaxCompletionTokens,
    DEFAULT_CLIENT_TIMEOUT,
)?
.with_output_ceiling(NonZeroU32::new(16_384).expect("non-zero"));
# let _ = provider;
# Ok(())
# }
```

**What you do.** Nothing, unless you want a ceiling or you implement or wrap `LlmProvider`. A
wrapper has to forward `output_ceiling()` to the provider it wraps, as `RetryProvider` does: one
that keeps the default hides the ceiling, and the `400` comes back. `ClaudeCliProvider` declares
no ceiling, because the CLI does not expose the output cap. The ceiling only lowers the cap, and
the provider does not trim on its own: calling `complete` directly sends the `max_tokens` you
pass.

A backend can still cut the answer shorter than the cap the crate asked for, or apply a lower
cap of its own without saying so. If a verdict comes back truncated with `cap` equal to the
declared ceiling and `completion_tokens` well below it, the limit is on the backend's side.

### Changed: with the strict context guard on, a candidate's window has to cover the output too

**Is.** With `MagiBuilder::with_strict_context_guard(true)`, a fallback candidate with a measured
context window is eligible only if that window is at least the estimated input plus the
candidate's effective output cap, `min(max_tokens, ceiling)`. Before, the window only had to
cover the input. A candidate turned down for this reason shows up in `pool_eligibility` with the
new cause `IneligibilityCause::WindowBelowInputPlusCap`, serialized as
`"window_below_input_plus_cap"` with the fields `measured_window`, `estimated_input` and
`effective_cap`. `effective_cap` is the candidate's own cap: it is lower than `max_tokens` when
the candidate's provider declares a smaller output ceiling. A window too small for the input
alone keeps its old cause, `window_below_coarse_estimate`, and never carries both.

With the guard off (the default), nothing changes. No switch brings back the old guard: counting
the output is what the strict guard means now.

**What you do.** If you run with the strict guard, expect candidates that 4.2.0 admitted to be
turned down, and read `pool_eligibility` to see which. If you deserialize `IneligibilityCause`
into a closed enum of your own, add the new variant or a fallback.

Watch for an empty pool. With a large `max_tokens` and measured windows that are small next to
it, every candidate can fall short (a 32k window against a 16k input and a 32 768 cap, say),
and rotation then does nothing, with no error. The signal is `pool_eligibility` listing
`window_below_input_plus_cap` on every candidate. Lower `max_tokens`, declare the real output
ceilings, or turn the guard off.

The check has limits worth knowing:

- The input side is `chars/4` of the prompt, a coarse estimate with a measured error of −16 % to
  −22 %. A window that passes by a small margin may still be too small.
- What happens past the window depends on the backend: some reject the request, others truncate
  it.
- Only reserve candidates are filtered. A seat's configured primary is never checked against its
  window.
- With Ollama, the measured window is the model's `context_length` from `/api/show`. This crate
  does not send `num_ctx`, so the server applies its own effective context, which can be smaller,
  and it truncates the input without an error. The check cannot see that.

### Changed: a `401` or `402` from a known endpoint is reported as `account_refused`

**Was.** A `401` or a `402` was a transport failure: the rotation telemetry showed `"transport"`,
the lineage was condemned for every seat, and `RotationKind::is_mage_local() == false` always
meant "a lineage was lost for the whole run".

**Is.** When the provider reports its endpoint (see `LlmProvider::endpoint` above), a `401` or a
`402` becomes `RotationKind::AccountRefused`, serialized as `"account_refused"`. It condemns the
endpoint and the credential sent to it, not the lineage. Only these two statuses count: a `403`
keeps the `transport` route, and so does a credit refusal that a backend spells as `429` or
`400`.

Once an endpoint refused the account, the run stops sending requests to it. Rotation skips
every fallback candidate on that endpoint and moves to one on another endpoint, so a refusal
costs one request instead of one per candidate. A seat whose primary or next candidate sits on
an endpoint that already refused the account does not send that request either: the attempt is
recorded as `account_refused` with a detail that starts `not attempted: the endpoint already
refused this account`. That skipped attempt still uses one rotation from `max_rotations`, and it
happens even with `max_rotations(0)`, which turns off rotation but not the skip. A seat left with
no candidate fails with `no_fitting_candidate: not attempted: …`. In a parallel run, a seat that
was already sending its request when another seat got the refusal may still send that one
request.

`RotationKind` gains `scope() -> CondemnationScope`, a `#[non_exhaustive]` enum with `Mage`,
`Lineage`, `Endpoint` and `Model`. `is_mage_local()` stays, and is true exactly when `scope()`
is `Mage`. Its `false` now covers three cases: a lineage condemned (`Transport`, `Timeout`), an
endpoint condemned (`AccountRefused`), or a model condemned on one endpoint
(`ContextLengthExceeded`, below).

**What you do.**

- If you deserialize `RotationKind` into a closed enum of your own, you now get
  `unknown variant "account_refused"`. Add the variant, or a fallback arm such as
  `#[serde(other)]`.
- If you read `!is_mage_local()` as "the lineage was lost", switch to `scope()`:

  ```rust
  use magi_core::prelude::{CondemnationScope, RotationKind};

  fn lost_a_lineage(kind: RotationKind) -> bool {
      // 4.2.0: !kind.is_mage_local()
      kind.scope() == CondemnationScope::Lineage
  }

  assert!(lost_a_lineage(RotationKind::Transport));
  assert!(!lost_a_lineage(RotationKind::AccountRefused));
  ```

  Code that keeps reading only `is_mage_local()` groups an account refusal with the lineage
  condemnations, and its report shows a lost lineage that never happened.

#### New: `MagiError::AccountRefused`

**Was.** A run that lost its quorum because an endpoint answered `401` or `402` returned
`InsufficientAgents`, or `EndpointDown` when two lineages had also lost their connection.

**Is.** When the provider reports its endpoint, such a run returns
`MagiError::AccountRefused { endpoints, lineages, succeeded, required, partial, .. }`. The
condition is exact: the error is `AccountRefused` only if at least one seat ended without a
verdict after seeing the `401` or `402`, whether it received it or skipped a request to an
endpoint that had already refused the account. A refusal whose seat rotated to another endpoint
and produced a verdict does not change the error; the run then fails with whatever the other
causes give.

- `endpoints`: each refusing endpoint once, as `scheme://host:port`, never a key or its
  fingerprint.
- `lineages`: the lineages that had lost their connection when the account refusal took
  precedence over `EndpointDown`; empty otherwise. A non-empty list is a second cause that
  topping up the account will not clear. One lost lineage alone does not make an `EndpointDown`,
  so it is not listed; an empty list does not rule it out. `partial.causes` and
  `partial.rotations` show it.
- `succeeded` and `required`: the same meaning as in `InsufficientAgents`.
- `partial`: a `Box<PartialRun>`, as in the other three variants that carry one. Reading it with
  `..` or `partial.not_dispatched` is unchanged, since the box dereferences on its own; code that
  moves the value out writes `*partial`.

The precedence is `CrateDefect`, then `AccountRefused`, then `EndpointDown`, then
`InsufficientAgents`. `MagiError` has been `#[non_exhaustive]` since 0.5.0, so a `match`
without a `_` arm never compiled outside the crate: this is a change of diagnosis, not of
compilation. The variant is `#[non_exhaustive]` too; read it with `..`.

```rust
use magi_core::prelude::*;

fn refused_endpoints(err: &MagiError) -> Option<&[String]> {
    match err {
        MagiError::AccountRefused { endpoints, .. } => Some(endpoints),
        _ => None,
    }
}
# let _ = refused_endpoints;
```

When an account refusal and an endpoint-down condition arrive in the same parallel run, the
refusal wins, and the run ends once the seats still in flight have finished rather than at the
first endpoint-down signal. In a parallel run the refusal is seen once it has happened: if the
endpoint-down cut is decided while a seat whose refusal has not arrived yet is still in flight,
the run ends with `EndpointDown`.

### New: a prompt too long for the model's window takes that model out of the run

**Was.** A `400` meaning "the prompt does not fit this model's context window" was a plain
`ProviderError::Http`: the rotation showed `"transport"` and the lineage was condemned for every
seat, although the same lineage served by a model with a larger window would have answered.

**Is.** `OpenAiCompatibleProvider` turns a `400` whose body carries the OpenAI `error.code`
`"context_length_exceeded"` into the new `ProviderError::ContextLengthExceeded { status, body }`,
with its own `RetryClass::ContextLengthExceeded`. It is not retried. Like `Http`, its `Display`
does not include the body (`"context length exceeded (http 400)"`) and its `Debug` shows the
body only as `body_len`. Both enums are `#[non_exhaustive]`, so for code that matches them this
is a new diagnosis, not a break.

The rotation records it as `RotationKind::ContextLengthExceeded`, serialized as
`"context_length_exceeded"`, whose `scope()` is the new `CondemnationScope::Model`: that model,
on that endpoint, leaves the run for every seat. Its lineage stays available, and so does the
same model served on another endpoint. A later seat whose primary or next candidate is that
model does not send the request; the attempt is recorded with a detail that starts
`not attempted: this model already rejected the request size in this run`. Like the account
refusal skip, it happens even with `max_rotations(0)`, and when both apply the account refusal
wins.

That one field is all the provider reads. These backends keep the 4.2.0 route (`Http`, `transport`, the
lineage condemned): OpenRouter (numeric `code`, cause in prose), Anthropic (cause in prose),
Ollama's native API and cloud models (cause in prose), Ollama's `/v1` endpoint (`code: null`),
a local Ollama server (it truncates the input without an error, so there is nothing to see),
and vLLM (not measured). A `400` from `OpenAiCompatibleProvider` without that code keeps the
4.2.0 route too.

**What you do.** If you deserialize `RotationKind` into a closed enum of your own, add
`context_length_exceeded` or a fallback arm such as `#[serde(other)]`. If you match
`CondemnationScope` or `RetryClass`, your fallback arm already covers the new variants; give
them their own arm if you report them.

### Changed: HTTP providers no longer follow redirects

**Was.** The HTTP clients followed redirects with reqwest's default policy, and a `3xx` that the
policy did not follow (no `Location`, or a status such as `300` or `304`) reached the caller as
`ProviderError::Http { status: 3xx, .. }`, which condemns the lineage for every seat.

**Is.** No provider follows a redirect, to any destination, including the same origin. Every `3xx`
comes back as `ProviderError::ResponseContract { reason: ResponseContractCause::RedirectRefused, .. }`,
whose `detail` names the redacted endpoint. It is not retried, it is never `Http` or `Network`,
and it condemns no lineage beyond the seat that saw it. A credential is never sent to the target
of a redirect.

**What you do.** A `base_url` that redirects is a configuration error: point it at the final URL.
Code that matched a `3xx` as `Http` has to match `RedirectRefused` instead:

```rust
use magi_core::prelude::*;

fn is_refused_redirect(err: &ProviderError) -> bool {
    matches!(
        err,
        ProviderError::ResponseContract { reason: ResponseContractCause::RedirectRefused, .. }
    )
}
# let _ = is_refused_redirect;
```

### Changed: a provider built from a bad configuration reports `InvalidConfig`

**Was.** `OllamaProvider::new` and `with_timeout` and `OpenAiCompatibleProvider::with_dialect`
returned `ProviderError::Network` when the base URL did not parse, named a scheme other than `http`
or `https`, or the HTTP client could not be built. `ClaudeProvider::new` and `with_timeout` did the
same when the HTTP client could not be built; their base URL is fixed, so the other two cases never
applied to them. That error is retried and reads as a dropped connection.

**Is.** The same cases return `ProviderError::InvalidConfig { message }`. Nothing was sent, so it is
not retried, and if it ever reaches the orchestrator it rotates only the seat that saw it: it never
feeds the endpoint-down latch and never condemns an endpoint. Its message never repeats the base
URL, so it carries no credential.

**What you do.** If you read a constructor's `Network` error as a configuration problem, match
`ProviderError::InvalidConfig { .. }` instead. A `_` arm keeps compiling.

### Changed: `ClaudeCliProvider` hands the system prompt over in a file

**Was.** The provider passed the system prompt on the command line as `--system-prompt <text>`.
Any local user who could list processes could read it, and a long prompt could hit the
command-line limit on Windows.

**Is.** The prompt goes into a private temp file in the system temp directory, and only the
file's path goes on the command line, as `--system-prompt-file <path>`. The file name carries no
part of the prompt. On Unix the file is created with mode `0600`; on Windows it inherits the
permissions of your `%TEMP%`, so it is exactly as private as that directory: a redirected or shared
`%TEMP%` lets whoever reads it read the system prompt. The file is deleted when the call ends,
whether it succeeded, failed, timed out or was cancelled.

If the process dies abruptly, two things still clean up. On Windows the file is opened so that the
system deletes it once its last handle closes. On every platform, before a new temp file is
created, leftovers older than 24 hours are swept. That sweep removes another process's leftovers
whenever it runs. It removes this process's own leftovers only once the process has been creating
temp files for 24 hours; before that they are left alone, so a jump of the system clock cannot
delete the file of a call that is still running. Two cases are not covered: a leftover stays if no
later CLI call ever happens, and the file of a direct call to `complete` (outside the orchestrator)
that runs for more than 24 hours is not protected from another process's sweep.

**What you do.** Run Claude Code CLI **2.1.353** or later; for anyone on an older CLI this is a
breaking change. 2.1.353 is the version the option was verified against; older versions were not
verified. A CLI that does not accept the option fails every call with `ProviderError::Process`,
and the CLI's own message in `stderr` names the option.

#### Runbook: a CLI that no longer accepts the option

`claude --help` does not list `--system-prompt-file` as an option of its own (2.1.332 mentions it
only inside the description of `--bare`), so a later CLI could drop or rename it without notice.
There is no fallback to the command line, because that would expose the prompt again. If it
happens, every call of `ClaudeCliProvider` fails with `ProviderError::Process`. That error is not
retried and it condemns the lineage for the whole run.

In `MagiReport.rotations` it looks like this:

```text
rotations.<seat>.chain[].kind    "transport"
rotations.<seat>.chain[].detail  starts with "process error (exit_code="
                                 followed by the CLI's text, which names "system-prompt-file"
```

`transport` here does not mean a network problem: this failure never counts towards the
endpoint-down abort, which only connection failures feed. Check the installed CLI version against
2.1.353 before you look at the network. No dedicated rotation kind is added for this case: telling
it apart would mean reading the CLI's `stderr`, and this crate does not classify by text.

### Changed: the rotation log event keeps `reasoning = "unsupported"` when it has a count

**Was.** When a backend could not separate its reasoning but the character count was still read,
the `tracing` event `mage rotated to a new lineage` carried `reasoning_chars` and dropped the
`reasoning` field.

**Is.** That event carries both: `reasoning_chars = N` and `reasoning = "unsupported"`. Events for
a measured reasoning channel and for an unmeasured one are unchanged. This is log output, not part
of the API.

**What you do.** Nothing, unless a log filter treated a present `reasoning_chars` as proof that the
reasoning was measured. Read the `reasoning` field for that.

### Changed: neutralized header lines get their two spaces at the start of the line

**Was.** A line of the analyzed content that starts with `MODE`, `CONTEXT`, `---BEGIN` or `---END`,
after any run of non-letters, got two spaces inserted right before the keyword.

**Is.** The line is still neutralized with two spaces, but they now go at the very start of the
line. Everything after them is the original line, byte for byte:

```text
input:  "- MODE: x"
4.2.0:  "-   MODE: x"
5.0.0:  "  - MODE: x"

input:  "    42|CONTEXT_FILE = 1"
4.2.0:  "    42|  CONTEXT_FILE = 1"
5.0.0:  "      42|CONTEXT_FILE = 1"
```

With numbered content, such as `{n:>6}|{line}`, the code after the margin now reaches the model
unchanged, so a constant named `CONTEXT_*` or `MODE_*` no longer looks mis-indented. Unnumbered
content with indentation is still shifted two columns, as before. The same rule applies to the
error text placed in the retry prompt.

**What you do.** If you rebuild what the model saw by copying this crate's header pattern, move
the two spaces to the start of the line in your copy.

### New: a finding can quote the line it objects to

`Finding` and `DedupFinding` gain `quote: Option<String>`: the line of code the finding objects
to, as the model copied it. It is not verified, and it is kept exactly as received, with no
trimming or cleanup. The field is lenient: a value that is not a string, is empty, spans more than
one line, or is longer than 500 characters becomes `None`, and the verdict is still accepted. The
prompts ask for the exact line but do not state the 500-character limit, so a longer line copied
faithfully arrives as `None`.

- When `quote` is `None` the key is left out of the JSON, so a report without quotes serializes
  exactly as it did in 4.2.0.
- `quote` is not part of a finding's `id` and does not affect deduplication. A merged finding takes
  the quote of the same finding that supplied its `detail`.
- The markdown report does not show quotes.
- How often a quote matches the real line depends on the model; this crate does not measure it.

The three system prompts now ask for `quote`, so their contents and their hashes changed.

**What you do.** Read the field if you want it.

#### `Finding` equality now includes `quote`

`Finding` still derives `PartialEq`, `Eq` and `Hash`, and they now include `quote`. Two findings
that differ only in their quote are no longer equal. The crate's own deduplication is unaffected,
because it groups findings by location id or title, not by `Finding` equality. If you deduplicate
findings with `Finding`'s `Hash` or `==`, findings that differ only in their quote now land in
separate groups. Group by `file`, `line` and `category`, or by title, as this crate does, to keep
the old behaviour.

### Unchanged: the order of the numbers in a `HOLD` label

Nothing changes here; the entry exists so that nobody goes looking for a change. In every `(N-M)`
of a consensus label the first number counts the agents on the side of the verdict that was
emitted. For `GO` labels that is the go side; for `HOLD` it is the reject side, so `HOLD (2-1)`
means two rejects, and at the epsilon boundary the first number can be `0`. Both code paths that
build a `HOLD` label follow this, as 4.2.0 did. The rustdoc of `ConsensusResult::consensus` now
says so.

## Outside semantic versioning

Two features exist for testing, and neither is part of the stable API:

- `test-utils` exposes the `test_support` module (`RoutingMockProvider` and other helpers). The
  module is no longer in the published documentation, and it may change in any release.
- `fuzzing` is new in 5.0. It exposes a hidden module used only by the crate's fuzz targets. It is
  unstable and may change or disappear in any release; do not enable it in production code.

## Added

- `RetryClass::InvalidConfig`, the retry class of `ProviderError::InvalidConfig`. It is never
  retried, so listing it in `RetryConfig::flat_classes` or `RetryConfig::limited_retry_classes`
  changes nothing.
- `RotationKind::InvalidConfig`, serialized as `"invalid_config"`, for a seat that rotated because
  a provider could not be built from its configuration.

## Toolchain

5.0.0 needs Rust 1.100.0 or newer. `Cargo.toml` declares it as `rust-version`, so a toolchain older
than that refuses to build this version. Cargo stops with a message naming the minimum, and
4.x keeps working on the older compilers it supported. Update the toolchain with `rustup update`,
or keep depending on `magi-core = "4.2"` until you can.
