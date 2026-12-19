# magi-core

[![Crates.io](https://img.shields.io/crates/v/magi-core.svg)](https://crates.io/crates/magi-core)
[![Documentation](https://docs.rs/magi-core/badge.svg)](https://docs.rs/magi-core)
[![License](https://img.shields.io/crates/l/magi-core.svg)](https://github.com/BolivarTech/magi-core#license)
[![CI](https://github.com/BolivarTech/magi-core/actions/workflows/ci.yml/badge.svg)](https://github.com/BolivarTech/magi-core/actions)
[![Release](https://github.com/BolivarTech/magi-core/actions/workflows/release.yml/badge.svg)](https://github.com/BolivarTech/magi-core/actions/workflows/release.yml)

LLM-agnostic multi-perspective analysis system in Rust, inspired by the MAGI
supercomputers from [Neon Genesis Evangelion](https://en.wikipedia.org/wiki/Neon_Genesis_Evangelion).

Three independent agents analyze content from complementary perspectives, then a
consensus engine synthesizes their verdicts into a unified report.

> *"No single perspective is sufficient for good decision-making under uncertainty."*
> See [docs/MAGI-System-Documentation.md](docs/MAGI-System-Documentation.md) for the
> complete origin story, design philosophy, and Evangelion correspondence table.

| Agent        | Codename   | Perspective                  |
|--------------|------------|------------------------------|
| **Melchior** | Scientist  | Technical rigor & correctness |
| **Balthasar**| Pragmatist | Practicality & maintainability |
| **Caspar**   | Critic     | Risk, edge cases & failure modes |

## Features

- **LLM-agnostic**: bring your own provider via the `LlmProvider` trait
- **Parallel or serial execution**: agents run concurrently via `tokio::spawn` by default, with `AbortGuard` cancellation, or one after another with `DispatchMode::Serial` (see [Dispatch Mode](#dispatch-mode))
- **Graceful degradation**: if one agent fails, the remaining two still produce a result
- **Weighted consensus**: approve (+1), conditional (+0.5), reject (-1) scoring with epsilon-aware classification
- **Structured findings** *(v1.0)*: `Finding` carries optional `file`/`line`/`category` (typed `Category` enum: 15 slugs + `Other`); the `finding_id` module exposes a stable SHA-256 dedup key with verified cross-language parity. Locations are agent-reported and **unverified**, so validate them against your own diff
- **Finding deduplication**: co-located findings (`file` + `line`) merge by a stable `finding_id`; unlocated findings merge by NFKC + full Unicode case-folded title. Severity is promoted to the highest seen across agents
- **Retry on schema errors** *(v0.4)*: single-shot retry with feedback prompt when an agent returns malformed JSON or fails schema validation. Opt-out via `with_retry_disabled()`. Telemetry surfaces via `MagiReport.retried_agents`.
- **Retry with backoff** *(2.0)*: opt-in `RetryProvider` wrapper with capped exponential backoff with full jitter, flat backoff for network/timeout classes, `Retry-After` honoring (with abandonment when the server asks for more than the cap), and a total `operation_budget`. Configured via `RetryConfig`, whose fields are public: build one from `default()` and set what you need.

> ⚠️ **How long a call can take.** The HTTP providers apply a **600 s total request
> timeout** (`with_timeout(...)` to change it; 300 s before `4.2.0`), and since `4.0.0`
> the retry chain is bounded by an attempt **count** rather than by elapsed time: the
> classes that can each burn a whole client timeout get two attempts, so the worst case
> per call is `(1 + limited_max_retries) × client_timeout + backoffs` ≈ **1201 s**,
> against an agent ceiling of 1320 s. **That bound is for a HOMOGENEOUS chain** of
> attempt-limited failures. A mixed one (a `429`, which keeps the general count,
> followed by a hang) is bounded by
> `operation_budget + max(client_timeout, retry_after_cap + jitter)` ≈ **1500 s**,
> which is ABOVE the ceiling: there the cut is an opaque timeout rather than a typed
> abandonment.
>
> **Do not compute it as `operation_budget + client_timeout`.** That relation held
> before `4.0.0` and is now deliberately unsatisfied: the budget became a backstop
> rather than the operating limit. `Magi::worst_case_per_seat()` derives the number
> from the configuration you actually built, which is what to read instead of any
> figure written here. `docs/migration-v4.0.md` §9 walks through the mechanism in
> detail; its own worked numbers predate `4.2.0`'s cap raise, which moved every figure
> in this callout together (see `CompletionConfig::max_tokens` and
> `DEFAULT_CLIENT_TIMEOUT` in the rustdoc for the current derivation).
>
> **These figures are per seat.** In parallel mode the run takes about as long as its
> slowest seat. With `DispatchMode::Serial` the seats run one after another, so the
> worst case of the whole `analyze()` call is the sum over the dispatched seats, up to three
> times `Magi::worst_case_per_seat()`, plus the preflight probes, each bounded by its own
> timeout. Size any timeout
> you wrap around `analyze()` for that sum; see [Dispatch Mode](#dispatch-mode).
- **Cost control via complexity gate** *(v0.5)*: a caller-supplied predicate (`Fn(&str, &Mode) -> bool`) short-circuits `analyze` before any LLM dispatch. Composable patterns include length thresholds, rate limiters via atomic counters, and pre-flight cheap-model triage. See [Cost control](#cost-control-with-complexity-gate).
- **Prompt-injection hardening**: 3-layer sanitization pipeline (normalize newlines → strip invisibles → neutralize headers) + 128-bit per-request nonce with fail-closed collision detection. Retry-feedback envelope has a parallel 4-layer defense covering Unicode-confusable dash variants.
- **Prompts owned by the crate**: the 3 mode-agnostic prompts are this crate's own, embedded at compile time and pinned in CI by a SHA-256 fixture that catches accidental edits
- **Feature-gated providers**: `claude-api` (HTTP), `claude-cli` (subprocess), `openai-compat` (OpenAI Chat Completions: OpenAI cloud + LocalAI/vLLM/LM Studio/llama.cpp-server) and `ollama` (the native `/api/chat` path, since `4.0.0`) ship as optional features
- **Optional test helpers**: the `test-utils` feature exposes `RoutingMockProvider` for downstream integration tests; they are outside SemVer and may change in any release
- **No `unsafe` in production library code**: the only `unsafe` is in `#[cfg(test)]` env-var helpers and the `basic_analysis` example (edition-2024 `set_var` / Windows console APIs)

## Quick Start

Add to your `Cargo.toml`:

```toml
[dependencies]
magi-core = "5.0"
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }

# Only if you implement `LlmProvider` yourself: the trait is declared with
# `#[async_trait]` and this crate does not re-export the macro.
async-trait = "0.1"

# Enable one or both built-in providers:
# magi-core = { version = "5.0", features = ["claude-cli"] }
# magi-core = { version = "5.0", features = ["claude-api"] }
```

Upgrading from 4.x? [`docs/migration-v5.0.md`](docs/migration-v5.0.md) lists every change you
can observe in 5.0 and what to do about each one.

### Basic Usage

```rust
use magi_core::prelude::*;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), MagiError> {
    // Bring your own LlmProvider implementation
    let provider: Arc<dyn LlmProvider> = /* your provider */;

    let magi = Magi::new(provider);
    let report = magi.analyze(&Mode::CodeReview, "fn main() {}").await?;

    println!("{}", report.report);
    Ok(())
}
```

### With Builder

```rust
use magi_core::prelude::*;
use std::sync::Arc;
use std::time::Duration;

# async fn example() -> Result<(), MagiError> {
let default_provider: Arc<dyn LlmProvider> = /* ... */;
let caspar_provider: Arc<dyn LlmProvider> = /* ... */;

// `ConsensusConfig` is `#[non_exhaustive]`, so a struct literal is `E0639` from any
// crate but this one. Start from `default()` and set what you need. (These two ARE the
// defaults, shown to make the shape explicit.)
let mut consensus = ConsensusConfig::default();
consensus.min_agents = 2;
consensus.epsilon = 1e-9;

let magi = Magi::builder(default_provider)
    .with_provider(AgentName::Caspar, caspar_provider)
    .with_timeout(Duration::from_secs(60))
    .with_consensus_config(consensus)
    .build()?;

let report = magi.analyze(&Mode::Design, "Propose a caching layer").await?;
println!("{}", report.report);
# Ok(())
# }
```

### Custom System Prompts

Two override modes resolve in order: per-mode → all-modes → embedded default.

```rust
use magi_core::prelude::*;
use std::sync::Arc;

# async fn example() -> Result<(), MagiError> {
let provider: Arc<dyn LlmProvider> = /* ... */;

// Start from a built-in prompt and edit it: it already carries the output contract
// that `build()` enforces (see "The Output Contract" below).
let mine = magi_core::prompts::melchior_prompt().to_string();

let magi = Magi::builder(provider)
    // Only used when mode == CodeReview
    .with_custom_prompt_for_mode(AgentName::Melchior, Mode::CodeReview, mine.clone())
    // Fallback for all other modes
    .with_custom_prompt_all_modes(AgentName::Melchior, mine)
    .build()?;
# Ok(())
# }
```

### The Output Contract

*(3.0+)* An agent's verdict is read **only** from between two marker lines, each alone on
its own line, exactly once:

```text
<MAGI_VERDICT>
{ ...the 7-key JSON object... }
</MAGI_VERDICT>
```

Nothing outside that block is ever read: not the model's reasoning, not a restated
schema, not an echoed example. That is what closes the case where a model reproduces the
worked example from its own instructions and fabricates a verdict nobody formed. It is
also what lets "thinking" models reason freely, since their reasoning sits outside the
markers and cannot compete with their verdict.

**`MagiBuilder::build()` enforces this on every resolvable prompt**, built-in and custom
alike, including prompts loaded via `with_prompts_dir`, and it does so **before any
provider is contacted**. A prompt without the marker block, or one whose delimited content
would itself deserialize as a valid verdict (a fabrication template), fails `build()` with
`MagiError::PromptContract`, and no request is sent.

Check yours in your own test suite rather than discovering it at build time.
`prompts::validate_prompt` runs the same check `build()` does (`build()` calls
`validate_prompt_for`; `validate_prompt` delegates to it), so what it accepts is
what `build()` accepts:

```rust
use magi_core::prompts;

let mut template = prompts::caspar_prompt().to_string();
// ...edit `template`, keeping its `## Output format` section intact...
assert!(prompts::validate_prompt(&template).is_ok());
```

There is deliberately **no automatic fixer**. A pre-3.0 prompt almost certainly already
says something like *"respond with only a JSON object, no text outside it"*; appending the
sentinel's instructions on top yields a prompt that contradicts itself, half forbidding
text outside the JSON and half inviting the model to reason before the markers. That prompt
passes the check and performs *worse* than either half alone. Migrating means **removing**
the old instruction, not layering a new one over it.

One combination has no prompt-side fix: a provider forced into
`response_format`/structured JSON output makes the model emit raw JSON, which cannot be
wrapped in markers. That is incompatible with the output contract. Staying on `2.x` is not
the remedy either, because that is the version with the fabrication path still open. Stop
forcing structured output on that provider.

### Cost Control with Complexity Gate

*(v0.5+)* `analyze` dispatches one call per mage, and more when a mage has to be
recovered: a corrective retry doubles a seat's calls and each rotation adds another
model, so the ceiling with the defaults and a fallback pool is 18 rather than 3. That
counts orchestrator dispatches, not billed requests. Wrap a provider in `RetryProvider` and
each dispatch can become up to four HTTP calls for the classes that keep the general count.
To avoid spending on trivial inputs, install a caller-supplied predicate via
`MagiBuilder::with_complexity_gate`. When it returns `false`, `analyze`
returns `MagiError::SkippedByComplexityGate` with **zero LLM dispatch**.

```rust
use magi_core::prelude::*;
use std::sync::Arc;

# async fn example() -> Result<(), MagiError> {
let provider: Arc<dyn LlmProvider> = /* ... */;

let magi = Magi::builder(provider)
    .with_complexity_gate(|content, mode| match mode {
        Mode::CodeReview => content.len() >= 200,
        Mode::Design => content.len() >= 500,
        Mode::Analysis => !content.trim().is_empty(),
    })
    .build()?;

match magi.analyze(&Mode::CodeReview, "fn main() {}").await {
    Ok(report) => println!("{}", report.report),
    Err(MagiError::SkippedByComplexityGate { reason, .. }) => {
        eprintln!("skipped: {reason}");
    }
    Err(other) => return Err(other),
}
# Ok(())
# }
```

**Evaluation order:** `analyze` checks (1) `max_input_len` validation,
(2) the gate, (3) agent factory + nonce + dispatch. Validate-first
means stateful predicates (rate limiters, cache counters) do NOT
fire on oversize inputs.

**Predicate contract:** `Fn(&str, &Mode) -> bool + Send + Sync + 'static`.
Must be cheap (microseconds, not milliseconds) because it runs
synchronously on the calling task's executor. Long-running classification
should be offloaded to a separate task. Predicate panics propagate
uncaught, so wrap your predicate body in defensive code if its inputs are
not under your control.

Composable patterns: length thresholds per mode, rate limiters via
`Arc<AtomicUsize>`, pre-flight cheap-LLM triage via `pollster::block_on`,
or a stateful classifier shared across `Magi` instances.

**Disabling the gate (v0.4-equivalent behavior):** don't call
`with_complexity_gate`. The default state is "no gate set", and `analyze`
proceeds to dispatch unconditionally, byte-equivalent to v0.4.x.

```rust
use magi_core::prelude::*;
use std::sync::Arc;

# async fn example() -> Result<(), MagiError> {
let provider: Arc<dyn LlmProvider> = /* ... */;

// No `.with_complexity_gate(...)` call → v0.4.x behavior preserved.
let magi = Magi::builder(provider).build()?;

let report = magi.analyze(&Mode::CodeReview, "fn main() {}").await?;
// `MagiError::SkippedByComplexityGate` will NEVER be returned when no
// gate is set — the variant only fires when a predicate is installed
// and returns `false`.
println!("{}", report.report);
# Ok(())
# }
```

The shorter `Magi::new(provider)` constructor also creates a Magi
without a gate. Choose `Magi::new` for the simplest path; choose
`Magi::builder(...).build()` only when you need to configure timeouts,
custom prompts, providers per agent, or the complexity gate itself.

### Dispatch Mode

By default the three mages are dispatched in parallel. That suits a cloud
backend, which serves the three requests at once. A local server on a single
GPU does not: it answers one request at a time, so the other two wait in its
queue while their timeouts keep running. For that case, dispatch the seats one
after another:

```rust
use magi_core::prelude::*;
use std::sync::Arc;

# async fn example() -> Result<(), MagiError> {
let provider: Arc<dyn LlmProvider> = /* ... */;

// Caspar, then Melchior, then Balthasar: the default order.
let magi = Magi::builder(Arc::clone(&provider))
    .with_dispatch_mode(DispatchMode::Serial(SerialOrder::default()))
    .build()?;

// Or pick the order yourself. A seat named twice is rejected here, before
// any `Magi` exists.
let order = SerialOrder::new([AgentName::Melchior, AgentName::Caspar, AgentName::Balthasar])?;
let magi = Magi::builder(provider)
    .with_dispatch_mode(DispatchMode::Serial(order))
    .build()?;
# let _ = magi;
# Ok(())
# }
```

In serial mode at most one completion request is in flight at any moment. The
order decides who speaks first and nothing else: the report lists the mages the
same way in every mode. Validation, retries, rotation, consensus and
cancellation work as in parallel mode, and dropping the `analyze()` future
stops the seat in flight without starting the next one.

The run takes longer, and its worst case is a sum:

```text
sum of worst_case_per_seat() over the dispatched seats
    + number of preflight probes * 30 s
```

That comes to at most three times `Magi::worst_case_per_seat()`, plus the
probes. It is a ceiling, and a run usually finishes well before it.

With a fallback pool the preflight probes also run one call at a time, in dispatch
order, then the pool candidates. The two probes of one model (context window,
then weights digest) share a single 30 s deadline, so a slow window probe can
leave the digest unmeasured. A digest collision between that model and an active
mage then goes undetected and its declared lineage is trusted instead; the
preflight logs a warning naming the model.

### Using the Built-in Claude CLI Provider

```rust
use magi_core::prelude::*;
use std::sync::Arc;

# #[cfg(feature = "claude-cli")]
# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let provider = Arc::new(ClaudeCliProvider::new("sonnet")?);
let magi = Magi::new(provider);

let report = magi.analyze(&Mode::Analysis, "Should we use microservices?").await?;
println!("{}", report.banner);
# Ok(())
# }
```

The provider needs Claude Code CLI 2.1.353 or later, because it hands the system prompt
over with `--system-prompt-file`. That prompt never goes on the command line. It sits in a
private temp file (owner-only on Unix; on Windows it inherits the permissions of your
`%TEMP%`), and the file is deleted when the call ends. If the process dies abruptly, the
file is still cleaned up. Windows deletes the file once its handle closes, and on any
platform leftovers older than a day are swept before the next temp file is created. That
sweep has two limits: a process does not sweep its own leftovers until it has been creating
temp files for a day, and nothing is swept if no later CLI call happens.

One behavior of the CLI itself is outside this crate's control. When the API keeps answering
with an error, the CLI may send further requests of its own that carry its default system
prompt instead of yours. This was observed with 2.1.353 against a server that answered every
request with HTTP 400, never on a successful call.

## Architecture

```
                    +-----------+
                    |   Magi    |  Orchestrator
                    +-----+-----+
                          |
              +-----------+-----------+
              |           |           |
         +----+----+ +----+----+ +----+----+
         | Melchior| |Balthasar| |  Caspar |  Agents (parallel)
         +----+----+ +----+----+ +----+----+
              |           |           |
              +-----+-----+-----+-----+
                    |                 |
              +-----+-----+   +------+------+
              | Validator |   |  Consensus  |
              +-----------+   +------+------+
                                     |
                              +------+------+
                              |  Reporting  |
                              +-------------+
```

### Module Dependency Graph

```
error         (foundation — no internal deps)
schema        (domain types: Verdict, Severity, Mode, AgentName, Category, Finding, AgentOutput)
finding_id    (stable SHA-256 finding identity + fail-soft file/line/category deserializers)
validate      (field validation, regex zero-width stripping; NFKC + casefold live in consensus)
consensus     (weighted scoring, classification, finding dedup)
reporting     (ASCII banner + markdown report generation)
provider      (LlmProvider trait, Completion, CompletionConfig, ReasoningControl, RetryProvider)
backoff       (capped exponential backoff, full jitter, Retry-After parsing, RetryClass)
verdict_markers (the verdict sentinel: public extract + marker constants + causes)
rotation      (per-agent lineage rotation, RotationKind, pool eligibility snapshot)
prompts       (3 mode-agnostic prompts embedded via include_str!, lookup helper)
prompts_md/   (the crate's own prompts, hash-pinned: melchior.md, balthasar.md, caspar.md)
user_prompt   (private) — sanitization pipeline + nonce-delimited payload construction
agent         (private) — the per-seat Agent and AgentFactory that MagiBuilder drives
orchestrator  (Magi, MagiBuilder — composes everything)
prelude       (re-exports of the COMMON types — start here; a few, such as ExtractionFailure
               and DedupFinding, need their own module path)
test_support  [feature: test-utils]        — RoutingMockProvider and friends, for downstream tests (outside SemVer, hidden from the docs)
providers/
  claude          [feature: claude-api]      — HTTP via reqwest
  claude_cli      [feature: claude-cli]      — subprocess via tokio::process
  openai_compat   [feature: openai-compat]   — OpenAI Chat Completions HTTP (OpenAI + LocalAI/vLLM/LM Studio)
  ollama          [feature: ollama]          — native /api/chat completions + the /api/show + /api/tags probe
  ollama_wire     (private)                  — the native request/response shapes and their parsing
  provider_url    (private)                  — owns the URL, renders it redacted, builds every request
```

### Prompt Injection Defense

User content is treated as untrusted. Before being sent to the LLM, every
call to `Magi::analyze` wraps the content in a delimited payload:

```
MODE: <mode>
---BEGIN USER CONTEXT <32-hex-nonce>---
<sanitized content>
---END USER CONTEXT <32-hex-nonce>---
```

The sanitization pipeline runs in a fixed order:

1. `normalize_newlines` converts Unicode line terminators (`\r\n`, `\r`,
   U+0085, U+000B, U+000C, U+2028, U+2029) to `\n`.
2. `strip_invisibles` removes the whole `Cf` category plus four explicit code points.
   One of those, `U+202F` NARROW NO-BREAK SPACE, is `Zs` and **renders visibly**, so
   French-typography input loses it before dispatch. Stated as a category rather than a
   list because an enumerated list here drifted out of sync with the code once already.
3. `neutralize_headers` prefixes any line starting with `MODE`, `CONTEXT`,
   `---BEGIN`, or `---END` with two spaces so it cannot be parsed as a
   delimiter. Both flanks of the keyword are matched by a **non-letter** rule,
   so no character can shield it: a bypass would need something that renders as
   nothing *and* is an ASCII letter. The rule deliberately over-neutralizes
   (`- MODE: x`, `| MODE |`, `"MODE":` and `MODE_SELECT` in ordinary content are
   also prefixed), which is cosmetic, and preferred over a sanitizer that can be
   walked past.

Each request uses a fresh 128-bit nonce. If the sanitized content happens
to contain the generated nonce, `analyze` fails closed with
`MagiError::InvalidInput`. Accepted limitations are case-sensitive matching
and ~64-bit effective nonce entropy from `fastrand`. (Non-ASCII whitespace
before a header was an accepted limitation through 2.1.0; 2.2.0 closes it.)

## Consensus Labels

| Score | Condition             | Label                        |
|-------|-----------------------|------------------------------|
| 1.0   | Unanimous approve     | **STRONG GO**                |
| > 0   | Has conditionals      | **GO WITH CAVEATS (N-M)**    |
| > 0   | No conditionals       | **GO (N-M)**                 |
| 0     | Tie                   | **HOLD -- TIE**              |
| < 0   | Mixed                 | **HOLD (N-M)**               |
| = ε   | Epsilon boundary      | **HOLD (N-M)**, e.g. **HOLD (0-2)** |
| -1.0  | Unanimous reject      | **STRONG NO-GO**             |

`(N-M)` is the effective split, and **the order flips with the verdict**: the `GO`
labels print (go side, no side) while `HOLD` prints (no side, go side), so `HOLD (2-1)`
means two rejects. Approves and conditionals count on the "go" side, rejects on the
"no" side. In degraded mode (2/3 agents), STRONG labels are
capped to their regular counterparts.

In every `(N-M)` the first number counts the agents on the emitted verdict's side; for `HOLD`
that is the reject side. Only at the epsilon boundary can a `HOLD` carry a positive score. A score
exactly equal to `epsilon` falls through to `HOLD (N-M)`, while a positive score below `epsilon` is a
`HOLD -- TIE`. The default `epsilon` (1e-9) never gets there: with weights 1 / 0.5 / -1 over one to
three agents, the smallest positive score is 1/6. It takes a configured `epsilon`, and `0.5` with two
`Conditional` agents gives `HOLD (0-2)`.

## Implementing a Custom Provider

```rust
use magi_core::prelude::*;
use async_trait::async_trait;

struct MyProvider;

#[async_trait]
impl LlmProvider for MyProvider {
    async fn complete(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        // Call your LLM backend here, then:
        //   Ok(text.into())
        // An implementor that measures nothing gets telemetry that SAYS so,
        // rather than reporting zeros that would read as a measurement.
        todo!()
    }

    fn name(&self) -> &str { "my-provider" }
    fn model(&self) -> &str { "my-model-v1" }
}
```

The agent expects a JSON response matching the `AgentOutput` schema:

```json
{
  "agent": "melchior",
  "verdict": "approve",
  "confidence": 0.85,
  "summary": "One-line verdict summary",
  "reasoning": "Detailed analysis (2-5 paragraphs)",
  "findings": [
    { "severity": "warning", "title": "Short title", "detail": "Explanation",
      "file": "src/db.rs", "line": 42, "category": "logic-error" }
  ],
  "recommendation": "What this agent recommends"
}
```

`findings[].file`, `line`, and `category` are **optional** (typically present in
code-review). Omit them or use `null` in design/analysis. Unknown `category`
values fall back to `"other"`; a malformed `file`/`line` fails soft to absent
(never a deserialization error). These locations are agent-reported and
**unverified**, so validate them against your own diff.

## Model Rotation

When a mage's model goes dead during a run, the crate rotates that single agent to a fallback lineage instead of letting the whole run degrade. The feature is fully additive: if you declare no fallback pool, behavior is byte-identical to the pre-rotation path.

> ⚠️
> - **Endpoint-down assumes a shared destination.** Two connection failures on DISTINCT lineages set the endpoint-down latch, and the run aborts before consensus once the seats already successful plus the seats still in flight can no longer reach `min_agents`. A run whose failed seats rotated and recovered continues, and its report carries the blip in the rotation telemetry. A genuine multi-host deployment (e.g. Claude direct + a separate Ollama host) could still over-abort when that quorum is genuinely lost; accepted (YAGNI).
> - **A hanging/slow endpoint is NOT fast-failed.** A hung endpoint surfaces as `Timeout`/`RetryAbandoned`, which by design does NOT count toward endpoint-down (only connection-refused `Network` does); it is condemned and rotated, not aborted.
> - **The digest verify is fail-OPEN.** When a model's digest can't be read (probe down, or a provider has no probe) rotation proceeds trusting the DECLARED lineage; only two lineages resolving to the SAME digest are rejected. So your lineage labels are load-bearing, and a provider WITHOUT a probe (Claude API / OpenAI-compat) gets ZERO ensemble-collapse protection.
> - **No built-in hard cap on total run time.** Ask the crate rather than deriving it: `Magi::worst_case_per_seat()` returns `timeout × calls_per_model × (1 + max_rotations)` read off the configuration you actually built. The defaults give **22 minutes per seat only when you declared neither a pool nor a probe**; declaring **either** engages rotation and makes it 66, because a probing agent without a pool gets an empty one seeded with the default rotation count. Whether the run costs that once or three times over depends on whether your backend serves the three mages in parallel, which the crate cannot know. Wrap `analyze()` in `tokio::time::timeout(..)` for a hard ceiling.
> - **Slow DNS may surface as `Timeout`, not `Network`.** So it does not count toward endpoint-down, the same boundary as the hanging-endpoint note.

### Declaring fallbacks

```rust
let builder = MagiBuilder::new(default_provider)
    .with_agent(AgentName::Melchior, provider, Lineage::new("alibaba"))
    .with_probing_agent(AgentName::Caspar, ollama_provider, Lineage::new("deepseek"))
    .with_fallback_pool(
        FallbackPool::builder()
            .push(provider_b, Lineage::new("glm"))
            .push_probing(ollama_fallback, Lineage::new("gpt-oss"))
            .max_rotations(2)
            .build(),
    )
    .with_strict_context_guard(true);
```

**If your completions provider cannot probe**, declare the probe separately instead:
`push_with_probe(provider, lineage, probe)` on the pool builder and
`with_agent_and_probe(agent, provider, lineage, probe)` on the `MagiBuilder`. They take the two
roles as independent `Arc`s, so measuring a candidate's context window no longer forces you to
serve completions through a probe-capable type:

```rust
FallbackPool::builder()
    .push_with_probe(hosted_model, Lineage::new("vendor"), capability_sidecar)
    .build();
```

A complete, compiling version is `examples/decoupled_probe.rs`.

One rule comes with that freedom: **the probe must measure the model the completions provider
reports.** The measured window is filed under the provider's model name, and that same key drives
the digest collision check, so a probe pointed at a different model can reject a healthy candidate
over a collision that does not exist. When one object plays both roles (`push_probing`) it cannot
disagree with itself, which is why that remains the recommended door.

`with_strict_context_guard(true)` also rejects every **unmeasured** candidate. If nothing
in your pool is probed, the guard filters out all of it and rotation cannot fire; the crate warns
when it detects exactly that state.

`max_rotations` is a per-mage cap. A value of `2` allows up to two rotations, meaning up to three models may be tried for that mage. It is a ceiling, not a target: a mage rotates only if it fails and an eligible fallback candidate exists. Diversity is not imposed. You may point every candidate at the same provider and model, and duplicate primary lineages only emit a warning. Only a proven digest collision during rotation is rejected.

### What a rotation looks like

On every run, successful or failed, `MagiReport.rotations` contains a `BTreeMap<AgentName, AgentRotation>`. Each `AgentRotation` records `model_configured`, `model_used`, `chain: Vec<RotationEvent>` (empty when no rotation occurred), and `ran_unmeasured`. When at least one mage rotated, the human-readable `report` string gains a `## Model Rotations` section with one line per hop, e.g.:

```text
⟲ Caspar rotated: deepseek → glm (transport)
```

With no rotations the text output is unchanged from the pre-rotation format.

### When an account is refused, or a request is too large

`MagiError::AccountRefused` means an endpoint answered `401` or `402`: the key is wrong, expired
or out of credit. The error names each refusing endpoint once, redacted to `scheme://host:port`,
and never shows the key. The fix is on the operator's side: top up the account or replace the
key. A few things are worth knowing before you act on it:

- **(a) An endpoint is an origin plus a credential, not a path.** Two keys against one host are
  two accounts, and a `402` from one leaves the other alone. Behind a gateway that routes by path,
  though, two backends with the same scheme, host, port and key are one endpoint, and a `402` from
  one takes the other out of the run; give each backend its own host, port or key if that does
  not suit you. In the other direction, the error prints each origin once and never the key or its
  fingerprint, so two refused keys on one host print the same and the error cannot tell you which
  account to top up. If you run several accounts against one host, test them one at a time or give
  each its own host or port.
- **(b) The server's text for a `401` does not reach the report.** The cause reads
  `auth error 401`. To tell an invalid key from an expired one, check the backend's logs, or call
  the provider outside a run and read `ProviderError::Auth.message` (its `Debug` shows only the
  length; read the field). You can also wrap your provider in an `LlmProvider` of your own that
  reads `Auth.message` with `..` before passing the error on. That text comes from a third party
  and may repeat the credential, which is why the crate stopped carrying it, so what to do with
  it is your call.
- **(c) A credit refusal sent as `429` or `400` is not `AccountRefused`.** Only `401` and `402`
  count; anything else keeps the route it had in 4.2.0.
- **(d) In parallel mode the savings are best effort, and the endpoint-down cut can wait.** Each
  seat may still send at most one request to each endpoint that another seat has just seen refuse
  the account (none in serial mode). If an account refusal and an endpoint-down condition arrive
  in the same run, the error is `AccountRefused`, and the run ends once the seats in flight finish
  rather than at the first endpoint-down signal. Its message names only the account, so read its
  `lineages` field before you top up: if it is not empty, those lineages also lost their
  connection, and both causes need fixing. A refusal counts from the moment it happens, so if the
  endpoint-down cut is decided while a seat whose `402` has not arrived yet is still in flight,
  the error is `EndpointDown` even when that seat gets the `402` afterwards. This is declared
  behaviour, and it does not happen in serial mode. If you need zero extra requests or an
  immediate cut, use `DispatchMode::Serial`.
- **(e) A refusal the seat recovered from does not decide the error.** If a seat got a `402`,
  rotated to another endpoint and gave a verdict, and the quorum was lost for other reasons, the
  error is `InsufficientAgents` or `EndpointDown`, not `AccountRefused`. The endpoint still left
  the run, and the seat's chain in `MagiReport.rotations` (or `partial.rotations`) shows the
  refusal. Check the causes before the credits.
- **(f) Only providers that declare an endpoint take part.** `ClaudeProvider`,
  `OpenAiCompatibleProvider` and `OllamaProvider` turn a `401` or `402` into `AccountRefused`.
  `ClaudeCliProvider` has no URL (its `endpoint()` is `None`), and a provider of your own cannot
  declare one, so with either a refused account keeps the 4.2.0 route: `transport` in the
  telemetry and normal rotation. With the CLI, a repeated `transport` on the same seat may be the
  account; check it in the CLI itself.
- **(g) The same key on another origin of the same vendor is tried again.** If a vendor serves one
  account through two base URLs (two regions, or the API and a proxy of your own), a `402` from
  the first does not rule out the second, and the run spends one more request per origin before
  dropping it. If that matters, configure one origin per account.
- **(h) One secret sent two ways is two endpoints.** The fingerprint records where the credential
  travels (a header, or the userinfo of the URL), so the same key given once as a bearer token and
  once inside the URL makes two `EndpointId`s, and a `402` from one does not condemn the other.
  Configure each account the same way everywhere.
- **(i) Declare the output ceiling of every model whose ceiling is below `max_tokens`** (for
  example the ones OpenRouter lists under `/models`), with `with_output_ceiling`. Without it, the
  `400` that a too-large cap draws still condemns the lineage, as in 4.2.0. Any wrapper of your
  own has to forward `output_ceiling()`.
- **(j) A context-length rejection is only recognised from the OpenAI API.** On other backends a
  prompt that is too long is still `transport`, and a local Ollama server does not even reject it:
  it truncates the input without an error. With Ollama, set `num_ctx` on the server to the window
  you expect. In parallel mode, until the exclusion is recorded, each of the other two seats may
  send at most one request to that model on that endpoint (none in serial mode); if you need zero,
  use `DispatchMode::Serial`.
- **(k) The strict context guard counts the output.** If it turns down candidates that used to get
  in, look for `WindowBelowInputPlusCap` in `pool_eligibility`, then lower `max_tokens` or declare
  the model's output ceiling.
- **(l) A `401` from something in front of the endpoint counts as the endpoint's.** The crate
  cannot tell who answered. A reverse proxy that asks for its own authentication, or a backend
  that sends `401` for something other than a bad key, gets its endpoint dropped for the rest of
  the run, and the error blames the account. Check that the whole chain accepts the key with one
  request before a long run, and keep such a proxy's own authentication out of the path the crate
  uses.
- **(m) A refused endpoint stays out until the run ends.** Nothing re-admits it inside one
  `analyze()` call, even if you fix the account meanwhile. The next call starts clean; a provider
  built with a new key is a new endpoint from its first request.

`docs/migration-v5.0.md` has the full rules for each of these.

### Ollama probe (feature `ollama`)

Enable the `ollama` feature to use `OllamaProvider`, which completes over Ollama's **native**
`/api/chat` endpoint and adds a native probe:

```rust
// Either spelling works: the daemon root, or the legacy `/v1` suffix.
let ollama = OllamaProvider::new("http://localhost:11434", "qwen3:8b")?;
```

`OllamaProvider` accepts **either** `http://localhost:11434` (the daemon root) **or**
`http://localhost:11434/v1`, which is **normalised away** rather than used: since `4.0.0` both
completions and probes speak the native `/api/*` API, and nothing addresses `/v1`. The suffix is
still accepted so an existing configuration keeps working. A reverse-proxy prefix is preserved
either way: `https://gw.example.com/ollama/v1` reaches `https://gw.example.com/ollama/api/*`.

If you route or log by path, that is the one thing to repoint; `docs/migration-v4.0.md` §4 has
the checklist.

The probe reads the context window from `POST /api/show` and the weights digest from `GET /api/tags`. Providers without a probe, such as the Claude API or a generic OpenAI-compatible endpoint, have no window or digest measurement and are trusted by their declared `Lineage`.

### Declaring a reasoning spelling for the OpenAI-compatible provider

`ReasoningControl::Disabled` and `ReasoningControl::Enabled` put nothing on the
`OpenAiCompatibleProvider` wire by default. The vocabulary for switching a backend's reasoning
channel is not standardized across the OpenAI-compatible ecosystem, and this crate never guesses
it. Call `with_reasoning_spelling` to declare the grammar your pinned model was measured to
accept:

```rust
use magi_core::provider::DEFAULT_CLIENT_TIMEOUT;
use magi_core::providers::openai_compat::{Dialect, OpenAiCompatibleProvider, ReasoningSpelling};

let provider = OpenAiCompatibleProvider::with_dialect(
    "https://openrouter.ai/api/v1",
    "z-ai/glm-5.2",
    Some("sk-...".into()),
    Dialect::MaxTokens,
    DEFAULT_CLIENT_TIMEOUT,
)
.expect("valid url")
.with_reasoning_spelling(ReasoningSpelling::EffortNone);
```

Measurements (2026-09-20):

| Backend | Measured honouring spelling |
|---|---|
| Ollama `/v1` | `reasoning_effort: "none"` |
| OpenRouter | `reasoning_effort: "none"` and `reasoning: { "enabled": bool }` |
| gpt-5 | `reasoning_effort: "minimal"` (rejects `"none"`) |
| gpt-5.4 / gpt-5.6 | `reasoning_effort: "none"` (reject `"minimal"`) |
| gpt-6 | neither (`"low"` is its floor) |
| gpt-4.x | rejects the field entirely |

`gpt-oss` is the measured exception to both `Ollama /v1` and `OpenRouter` above: on OpenRouter it
**rejects** `reasoning_effort: "none"` with `400 "Reasoning is mandatory for this endpoint and
cannot be disabled"`, and on Ollama `/v1` it **ignores** the same field: the channel keeps coming
back, so the crate reports `Unsupported` instead of a measured zero.

Without a call to `with_reasoning_spelling`, `Disabled` and `Enabled` still put nothing on the
wire, and the telemetry reports `ReasoningState::Unsupported`: the crate declares that it never
attempted the control, rather than guess a spelling and risk the failure described next.

**A wrong declaration condemns the lineage for all three seats, not just the one that asked.** A
spelling the pinned model rejects comes back as HTTP 400, and this crate reads a 400 that does not
carry the `context_length_exceeded` code as `Http`, which is `Transport`: run-wide, the same class
of failure as a network outage. It is
never negotiated or retried under a different spelling. For example, declaring `EffortNone`
against `gpt-5-nano` returns `400 unsupported_value: "does not support 'none' with this model.
Supported values are: 'minimal', 'low', 'medium', and 'high'"`. Verify the spelling against the
model you have pinned before declaring it.

## Credentials in a provider URL

A `base_url` may carry credentials as userinfo (`https://user:pass@host/v1`) or as a query
parameter (`https://host/v1?key=…`). Both are supported, and both are redacted anywhere this crate
prints a URL: `Debug`, error messages, and therefore the serialized report, which is the copy
people paste into tickets. Parameter **names** are kept and their **values** replaced, so a
redacted URL still tells you which endpoint failed and how it was called.

Every HTTP client this crate builds also disables the `Referer` header. The default sends the
original URL, query string included, to the target of a redirect, which would hand a
query-carried credential to a third origin.

**What redaction does not cover**, said plainly because it is the boundary and not an oversight:
text this crate did not write. Recognising a secret inside arbitrary prose is not something a
library can do, so that text is size-capped but never redacted. What the crate can control is
which channel it travels through, and it controls it one channel at a time.

These no longer travel in the error text:

- `Http`: the body of an HTTP error. Its message is `http error {status}`, and the body, which a server may use to echo your credential back, lives only in the variant's `body` field.
- `RetryAbandoned`: the raw value of a `Retry-After` header nobody could parse. The message gives its length in bytes, and the text lives only in `AbandonReason::RetryAfterUnintelligible`.
- `Auth`: the `message` of an authentication failure that came from an HTTP response (a 401 or 403), which carries the server's body. Its message is `auth error {status}`, and the body lives only in the variant's `message` field. An `Auth` without a status, such as an unknown model alias, still shows its message, because this crate wrote that text.

These still travel in the error text:

- `Process`: the `stderr` of the CLI provider's child process.
- `External`: the `message` of a provider *you* implemented. Do not put secrets in it.

The error text is what `failed_agents`, the serialized report and the rotation telemetry are made
of, so whatever travels there ends up in the copy people paste into tickets. The three fields above
stay out of `Debug` as well, which prints their length instead.

One consequence is worth knowing before you need it. When a seat fails inside a run that still
reaches its quorum, the orchestrator keeps only the error text, so the HTTP body is not stored
anywhere you can reach afterwards, and no error returned by `analyze()` carries it. If you want
it, wrap the provider in an `LlmProvider` of your own that reads `ProviderError::Http { body, .. }`
from the error `complete` returns and keeps it wherever you decide.

Values are redacted **whether or not they look secret**; an `api-version` reads as redacted too.
That is deliberate: a list of secret-looking parameter names ages, and the next name nobody thought
to enumerate is the one that leaks.

## Implementing your own provider

`LlmProvider` is a supported extension point. Implement it in your own crate and report failures
with `ProviderError::external`:

```rust,ignore
use magi_core::prelude::*;

Err(ProviderError::external("backend unreachable", ExternalErrorKind::Network))
```

That constructor is the only way to build a **struct-like** `ProviderError` variant from outside this crate, and the unit variant `NestedSession` cannot be built from outside either: it names a condition only this crate detects. The
transport variants stay closed, because their fields drive which model lineages get condemned. The
`kind` you pass names the **shape** of the failure; this crate decides the consequences (whether it
is retried, and how far the condemnation reaches). A complete implementation is in
[`examples/external_provider.rs`](examples/external_provider.rs).

## Feature Flags

| Feature          | Default | Description                          |
|------------------|---------|--------------------------------------|
| `claude-api`     | off     | HTTP provider via `reqwest`          |
| `claude-cli`     | off     | Subprocess provider via `tokio::process` |
| `openai-compat`  | off     | OpenAI Chat Completions HTTP provider (`OpenAiCompatibleProvider`) — OpenAI cloud + LocalAI/vLLM/LM Studio/llama.cpp-server via a configurable `base_url`. For Ollama use the `ollama` feature below: since `4.0.0` it completes on the native `/api/chat` path, not through this one. |
| `ollama`         | off     | `OllamaProvider` — **native** `/api/chat` completions **plus** the native `ProviderProbe`. Still enables `openai-compat` (for `reqwest` and the shared URL machinery, **not** for the completions path), so `OpenAiCompatibleProvider` is exported too. The probe endpoints belong to `OllamaProvider`, the only production `ProviderProbe`: context window via `/api/show`, weights digest via `/api/tags`, both used by rotation's window/digest verify. |
| `test-utils`     | off     | Exposes `magi_core::test_support::RoutingMockProvider` for downstream integration tests. These are test helpers, outside SemVer: they may change in any release. |

The core library (orchestrator, consensus, reporting, validation) compiles with
no optional features enabled.

## Example

```bash
# Run the included example with the CLI provider
cargo run --example basic_analysis --features claude-cli -- \
  --input "fn fibonacci(n: u32) -> u32 { match n { 0 => 0, 1 => 1, _ => fibonacci(n-1) + fibonacci(n-2) } }"

# JSON output
cargo run --example basic_analysis --features claude-cli -- \
  --json --input "fn fibonacci(n: u32) -> u32 { match n { 0 => 0, 1 => 1, _ => fibonacci(n-1) + fibonacci(n-2) } }"
```

## Minimum Supported Rust Version

This crate uses Rust edition 2024 and requires **Rust 1.100.0+**.

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for the full version history, and
[docs/migration-v5.0.md](docs/migration-v5.0.md) for upgrading from 4.x.

## License

Licensed under either of

- [Apache License, Version 2.0](http://www.apache.org/licenses/LICENSE-2.0)
- [MIT License](http://opensource.org/licenses/MIT)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
