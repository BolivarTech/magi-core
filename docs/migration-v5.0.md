# Migrating to magi-core 5.0

This guide lists every change in 5.0.0 that a consumer can observe, with what to do about it.

## New: serial dispatch

The three seats can now run one after another instead of all at once. Nothing changes unless you
ask for it: the default is still parallel. The additions are:

- `DispatchMode`, with `Parallel` (the default) and `Serial(SerialOrder)`. It is
  `#[non_exhaustive]`, so a `match` on it needs a `_` arm.
- `SerialOrder`, the order the seats run in. `SerialOrder::new` takes the three seats first to
  last and returns `MagiError::InvalidInput` when one is repeated; `SerialOrder::default()` is
  Caspar, Melchior, Balthasar.
- `MagiBuilder::with_dispatch_mode`, and the public field `MagiConfig::dispatch` that it sets.

All three types are in the prelude.

```rust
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

## Errors that cut a run short now say which seats never ran

With `DispatchMode::Serial` a run dispatches its three seats one after another, and it stops as
soon as the quorum can no longer be reached. The seats it never sent would otherwise show up
nowhere. Three error variants now carry a `partial: Box<PartialRun>` field, and
`PartialRun::not_dispatched` names those seats.

None of the three puts `partial` into its `Display` text. Code that only turns the error into a
string (logs, metrics) will not see the undispatched seats, so read the field instead.

`PartialRun` is `#[non_exhaustive]` and may gain fields in a later release. It derives `Serialize`
but not `Deserialize`.

### `MagiError::InsufficientAgents`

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

### `MagiError::EndpointDown`

This variant also becomes `#[non_exhaustive]`, and it gains three fields:

- `succeeded`: the valid verdicts the run held when it was cut, with the same meaning as in
  `InsufficientAgents`;
- `required`: the effective `min_agents`, where a configured `0` counts as `1`, again as in
  `InsufficientAgents`;
- `partial`: in serial mode, the seats never dispatched; empty in parallel mode.

The shape is now `EndpointDown { lineages, succeeded, required, partial, .. }`. A pattern needs
`..`, and a literal no longer compiles outside the crate. `Display` is unchanged; none of the three
new fields is part of the text.

### `MagiError::CrateDefect`

Nobody outside the crate could build this one before, since it was already `#[non_exhaustive]`.
It gains `partial`, with the seats a serial run never dispatched.

`joined_before_abort` and `partial.not_dispatched` do not split the seats between them.
`joined_before_abort` lists the seats joined before the abort, without the seat that hit the
defect, which is named on its own in `agent`. `not_dispatched` lists the seats never launched,
which only happens in serial mode. A third group appears in neither list: in parallel mode, seats
that were dispatched and then aborted before they were joined. So "every seat except these" is not
the set of seats that ran.

## Changed: the default request dialect of `OpenAiCompatibleProvider`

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
affected, and neither are the deprecated `new` and `with_timeout`, which always pass
`Dialect::MaxTokens`.

What has been measured, and when:

- Ollama's `/v1` endpoint discarded `max_completion_tokens` without an error in 2026-09. It
  honours the field as of a measurement on 2026-12-17 against Ollama 0.40.22.
- OpenRouter honours both fields (2026-12-17: with a cap of 16, `finish_reason: length` and 16
  completion tokens under either one).
- OpenAI documents `max_completion_tokens` for its current models.
- vLLM, llama.cpp-server, LM Studio and LocalAI have **not** been measured.

The risk is a server that ignores `max_completion_tokens`. It still answers `200`, but nothing
caps the generation, and no error tells you so. If your server is one of the unmeasured ones, or
an Ollama older than 0.40.22, check that a low cap actually cuts the answer. If it does
not, go back to the classic field:

```rust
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
# Ok::<(), magi_core::error::ProviderError>(())
```

With `Dialect::MaxTokens` the request body is byte for byte the one 4.2.0 sent by default.
