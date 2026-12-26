# magi-smoke: the smoke harness

A small binary that exercises `magi-core` **the way an outside consumer does**: it builds the
trio through the public builder, points every provider at a spy proxy, runs `analyze()` against
a real backend, and asserts properties over what came back.

It is a tool, not a gate. It produces **evidence**; nothing here blocks a release, and deleting
this directory leaves the crate compiling, testing and publishing untouched.

What it looks for is the behaviour of the **integrated** application. The crate's own tests check
the implementation contract: each unit does what its contract says. What gets past them are
defects where no unit breaks anything and the problem only shows when the pieces run together.
The difference is one of level, not rigour, and it has a consequence worth stating plainly: **a
green suite is not evidence that the application meets its contract.**

---

## 1. Three exit codes, and the difference between two of them

| code | meaning |
|---|---|
| `0` | every assertion that ran passed |
| `1` | an assertion **FAILED** — a verdict about the crate |
| `2` | **could not test** — a fault of ours: config, fixtures, backend, probe or proxy |

**Confusing `1` with `2` is the failure this harness exists to eliminate.** A slow backend
reported as `1` sends someone hunting through the code for a problem that is in the cable; a
real defect reported as `2` gets filed under "flaky" and never looked at. The code is decided in
exactly one place, `outcome::exit_code`, and the report delegates to it rather than deciding
again.

There is a fourth row state, `OUT_OF_SCOPE`, which contributes to no exit code: it means a
question **this invocation never asked**, not one that went unanswered.

**That distinction is what makes `0` reachable at all.** Five scenarios have a fault for their
subject: four preflight stages that break only when the invocation makes them (`S6` an
unreachable backend, `S7` a slow one, `S14` a broken config, `S20` `--break-proxy`) and the
feature matrix (`S21`, `--build-matrix`). A plain `cargo run` induces none of them. Reported as
`SKIP` they made every healthy run exit `2`, so no invocation could return `0` and "the harness
is green" could not be shown by running it. They are `OUT_OF_SCOPE` instead.

`SKIP` keeps its meaning and still means exit `2`: **the run tried and could not test.** A
preflight that cut before any run, and a `--build-matrix` whose `cargo` could not be spawned,
are both still `SKIP`.

There is a fifth row state, `OBSERVED`. Like `OUT_OF_SCOPE` it contributes to no exit
code, but for the opposite reason. The question was asked and answered; what was answered is a
fact about the **backend**, not about the crate, so it is recorded with its numbers and is not
a verdict. It exists for the two request-dialect runs (§6), for `S-EE8`, and for `S-AR1`, where
a vendor answers an invalid key with something other than 401 or 402. The same sixteen-token
cap sent to Ollama under the default `max_completion_tokens` comes back cut, which is a pass about the
crate. Sent under the classic `max_tokens`, what comes back is a fact about the backend: Ollama
honours it, and a server that ignored it would let the model run past the cap. Reporting that
second reading as `PASS` would certify a backend property as a property of the product;
reporting it as `SKIP` would make every healthy run exit `2` over a reading that was made.
The certificate counts observations on their own line item, apart from the passes.

`S-AR1` can also end `OUT_OF_SCOPE`, which exits `0`. Before it sends the invalid key it sends
the vendor a bare `GET` with no credential; if that probe gets no answer, or a server error, the
question was never asked, and both rows are out of scope: the class of the cause is in the
name of the verdict row, and the detail is in the run's error. The probe shows that the **host**
answers. It does not show that the completions route works: a vendor that answers the probe and
then fails the real request lands in the `SKIP` and `OBSERVED` cases instead, which exit `2`
and are settled by running again.

## 2. Two dependency modes

The harness links `magi-core` from one of two sources, chosen at **build** time:

- `--features tree` (the default): the crate as it stands in this working tree. This is what
  SMOKE #1 and #2 use.
- `--no-default-features --features published`: the crate as published on crates.io.

They are mutually exclusive and the compiler enforces it: selecting both, or neither, is a
`compile_error!` explaining which to pick. A compiled binary cannot change which crate it links
against, so this is a build fact rather than a runtime flag. The mode is printed at startup,
so a run's output always says what it tested.

The published mode matters because some defects only exist against the packaged artifact. A
regression that made `ProviderError` unconstructible from another crate reached a consumer eight
days after release precisely because, inside `src/`, the variants are always constructible.

> ### That defect is now caught BEFORE publishing, and not by this mode
>
> **`ci/check_packaged_consumer.sh` packages the crate and compiles its examples against the
> tarball**, as part of `ci/run_all_checks.sh`. An example compiles as a separate crate, so
> `#[non_exhaustive]` applies to it exactly as it applies to a real consumer.
> `examples/external_provider.rs` exists for that reason and says so in its own header.
>
> **The `published` mode reaches the same source strictly later.** It resolves `magi-core` from
> crates.io by version, so it can only run after `cargo publish`, and by then a red result
> withdraws nothing, because crates.io is immutable. That is a post-mortem, not a gate, and this
> project already spent a doc-only release (`3.0.2`) learning what finding out afterwards costs.
> The tarball `cargo package` writes is the artifact that gets uploaded, so checking against it is
> checking the same bytes, one step earlier, with no network and no publish.
>
> **What stays out of reach, said rather than implied:** whether **docs.rs built** the version.
> That exists only after publishing and has nothing local to anticipate it. It is out of scope,
> not deferred: a check that cannot stop anything is not a gate. So is the happy path run against
> the real package with a live backend: reaching it from CI would mean an endpoint and a
> credential as repository secrets, and this project's certification is deliberately local.

**The pin, and what NO LONGER guards it.** The published mode pins a version in
`smoke/Cargo.toml` (`magi_core_pub`), and cargo resolves optional dependencies whether or not
their feature is enabled, so naming a version that does not exist yet breaks EVERY build of
this package, the default one included.

**This section used to say "bump it in the same commit that bumps the crate", and to promise a
version-drift guard that would catch a forgotten bump after the publish. Both are now wrong.**
The guard lived in the post-publish job that was removed, so **nothing catches a stale pin**.
The instruction was self-contradictory anyway: bumping the pin alongside the crate names a
version that is not on crates.io yet, which is exactly the break described just above.

**What is true instead:** the pin can only move AFTER the version it names is published, never
with it. And since no scenario runs the harness in `published` mode any more (`--build-matrix`
still runs a `cargo check` on it, which is a build-time question), its only remaining job is to keep
resolving, which a published version always does. Leaving it behind the crate's own version is
correct rather than sloppy.

## 3. What the proxy does, and why its red is never the crate's

Every request the crate makes goes through a local spy proxy, which records it and forwards it
**unchanged**. That is what lets a scenario assert over the wire instead of over a mock.

The proxy can also **inject** a failure for one named model, which is how the rotation and
degradation runs are driven without waiting for a real backend to misbehave.

**A proxy that could not do its job is ours, never a verdict.** If it cannot start, the
preflight stops with exit `2` and every scenario reports that it could not be tested; none of
them fails. If the proxy degrades mid-run (a poisoned lock, an accept error) it says so, and any
assertion that reads the recorded traffic skips rather than failing over a registry it knows is
partial.

**Each record carries an interval, and the interval ends when the BODY does.** It starts when
the proxy accepts the request and ends when the response body has finished reaching the client,
not when its headers arrive. That difference is the whole point: a backend can answer with
headers at once and then hold the body open for the entire generation (measured: headers at
3 s, the JSON at 40 s), so an interval stamped at the headers would cover a small fraction of
the completion, and two seats in flight together would look sequential. Before any scenario
reads the records, the runner waits a bounded time for every accepted request to settle; if the
registry has not settled by then, the run's assertions skip and say so. That wait is added on
top of every run's time cap, configured or derived, so it never eats into the run's own budget;
when nothing is pending it returns at once.

**One proxy fault IS a verdict, deliberately: a proxy that ran fine and relayed something other
than what it received.** `S2b` compares the request body, the response body and the status
against what the harness sent and got directly, and goes **red** when they differ. That is not
an exception grudgingly admitted. It is the invariant everything else here rests on. Every
other scenario reads the wire through this proxy, so a proxy that quietly rewrites traffic makes
every green row above it meaningless, and skipping on it would hide exactly the fault that
invalidates the run. The line between the two cases is whether the proxy KNOWS it failed: one it
reports, and we skip; the other it cannot see, and only a comparison catches.

**One run does not go through the proxy at all.** `account_refused_invalid_key` talks straight
to `https://ollama.com/v1`, the second deliberate exception to the rule above (the first is the
direct half of the transparency probe). The proxy forwards to a single upstream, the local
Ollama daemon, which signs with its own session and never relays a bearer token. A second
upstream for one request that costs nothing would be new code in the most delicate part of the
harness, to observe something its scenario does not read: `S-AR1` judges what `analyze()`
returned and the causes the crate wrote, never the wire. The run's `records` are empty, and so
the transparency check does not cover it.

## 4. The contention probe, and its declared scope

Before any run, the harness asks the backend for **one real completion of one token**: a `POST`
to the completions endpoint, naming the weakest model the config declares. If it does not answer
within the configured window, the run reports **cannot test** rather than starting.

**It must be a completion, and that is the whole design.** A manifest listing (`GET /api/tags`)
reads files off disk: it never loads a model, never touches the GPU and never enters the
inference queue, so a backend saturated by three mages answers it instantly. Generation is what
queues, so generation is what gets asked for, bounded to one token so asking costs nothing.
Reachability, the step before, *does* use the listing, because "is anybody there?" is a different
question and a listing is the right way to ask it.

**What it catches:** an endpoint that is saturated, or a model cold enough that loading it would
swallow the run's whole budget. It retries once with a widened window, so "clone and run" works
without pre-warming.

**What it does NOT catch, stated because a probe implies more than it delivers:**

- Contention that **begins after** the probe. The probe is a snapshot at one instant; a backend
  that becomes saturated once the runs start is invisible to it, and shows up later as a time
  failure instead.
- The difference between **contention and a cold model**. Both look like "slow", and the harness
  says so rather than guessing which.

## 5. Where it fits in the cycle

```
TDD cycle  →  SMOKE #1  →  review gate  →  SMOKE #2  →  release
                                              ↓ regression
                                     fix → re-run the gate
```

**#1 runs before the review gate**, because the gate is expensive and spending it to discover
that the code does not work is waste. **#2 runs after**, because the gate CHANGES the code: a
fix made to satisfy a review can break what already worked.

**A regression found by #2 expires the gate's verdict**, because a verdict binds the exact
artifact it saw. The fix goes in and the gate runs again. Only #2 writes a certificate, because a
certificate emitted from #1 would certify an artifact the gate has not touched yet.

**The certificate declares six things about itself**: the crate version and the commit it was
issued against, the date, which dependency mode was built, what the run really cost, and how many
rounds the release needed. The filename is fixed and the new one replaces the old, so `git log -p`
over that single path *is* the historical series: how many scenarios, how much cost and how many
rounds each release took. Four of the six missing would leave that diff showing a version string
changing and nothing to compare against.

It also carries the fixture count, and a visible warning when more than 30 % of the corpus is
unverified. That warning blocks nothing (some fixtures cannot have their currency checked at
all), but it appears where somebody decides a release, rather than in the output of a run nobody
kept.

## 6. Cost per run

The harness announces its estimate **before** it starts and records what it spent **after**.
The order is enforced rather than conventional: the ledger refuses to produce a receipt if no
estimate was announced first. Before the spend the number is a decision the operator can still
make; after it, the same number is only a receipt.

The default invocation runs **sixteen** backend runs: nine trio runs over a small payload
(happy path, rotation, degradation, mixed trio, the crate-defect replay, the pool-eligibility
one, the endpoint blip, the dead endpoint and the serial-dispatch one), plus **two** over the
large one, plus the **two request-dialect runs** and the **two native-reasoning-control runs** (§6.1), none of
which are trios, the **invalid-key run** (below), and one run with no backend.

**The two dialect runs are one direct completion each, and the cheapest thing here after the
dead endpoint.** Both send the small payload through one `OpenAiCompatibleProvider` on the last
configured seat (the seat the mixed trio already hands to that provider), with the seat's own
system prompt and an output cap of **sixteen tokens**, and differ in nothing but the spelling of
that cap. Under `max_completion_tokens`, the crate's default dialect since 5.0.0, the
completion comes back cut at sixteen, and `S-R7a` asserts that it did: the default spelling
reached a backend that honours it. Its verdict carries the reading it was made from beside it
(the cap, the finish reason and both token counts, an `OBSERVED` row of its own), so a pass is
auditable and a red says which red it is: finish `stop` under the cap is a
model that had nothing to cut, and the cap should be lowered before that is treated as a
finding; finish `stop` over the cap is a cap that never reached the backend, which is the
regression. That default is recent: in 2026-09 Ollama's `/v1` discarded `max_completion_tokens`
and let the model run to its own end (3 504 completion tokens against the 16 requested on this
harness's own seat, a different figure from the 692 the crate's rustdoc cites, which came from
a different model). Measured on 2026-12-17, Ollama honours the field and cuts at the cap, and
that measurement is what moved the default. Under the classic `max_tokens`, the consumer's way
back for a server that ignores the default, `S-R7b` **records** what came back as an `OBSERVED`
row rather than judging it (§1). Neither run goes through `analyze()`: the builder always dispatches three mages, a cap
that cuts every answer leaves no verdict for any of them, and the run would end in
`InsufficientAgents` with the completion telemetry gone. One direct `complete()` keeps the
crate's own reading of the answer, which is what both rows are made from, never the wire.

The cost announcement prices them as what they are: one completion each, the honoured spelling
at its sixteen-token cap and the discarded one at the crate's default output budget, since the
number that run sends is not what bounds its generation. On the seat the cheap profile uses,
the pair adds about twenty seconds to the main invocation.

**The two endpoint runs cost almost nothing beyond their completions, and only one of them
completes at all.** Both inject a CUT CONNECTION rather than a status: the blip run cuts the
first attempt of two seats and lets them rotate, so it pays a small payload three times like
the happy one; the dead-endpoint run cuts every attempt of every model, so the crate aborts in
milliseconds and no completion is ever paid for. A cut attempt leaves **no row** in the proxy's
record (there was no response to record), so the two scenarios reading those runs take their
evidence from `analyze()`'s outcome and the report's rotation telemetry, never from the wire.

**The blip run needs at least TWO rotation candidates, which is why the built-in defaults and
the cheap profile both carry two.** The two cut seats rotate concurrently and the crate lets a
lineage be held by one live mage at a time, so with a single candidate one seat rotates and the
other has nowhere to go: the run completes degraded where `S-R5a` asserts a full trio. The
preflight refuses a config with fewer candidates than the blip run cuts, in the same config step
that refuses an empty pool for the rotation run: a section short in a TOML file is a fault of
ours, exit 2, never a red row about the crate. The second candidate is a fifth lineage (the
preflight enforces the distinctness too), and each one costs a preflight probe, which is why
there are exactly as many as the runs need.

**The pool-eligibility run is declared here rather than folded into the happy one, and the
reason is the tradeoff it avoids.** The two axis-E scenarios need a candidate that is ineligible for two
reasons at once, which means a candidate whose lineage duplicates a seat's. The config's own
rustdoc says that buys nothing, because rotation exists to reach a DIFFERENT lineage.
Injecting that into a shared run would change the world for every scenario reading it and
contradict a decision already written down. One more run costs a small payload and says what it
costs. Against a cloud backend that is on the order of four minutes
and a few hundred thousand tokens; against a local model it is bounded by your hardware, not by
the harness.

**The large payload is paid for TWICE, and that is a deliberate cost rather than an oversight.**
Two scenarios need it and they need opposite things from it: `S10` and `S11` need the reasoning
channel ON (one reads a completion that spent more than the old default would have allowed, the
other reads a trace), while `S8b` needs it OFF, because what it certifies is that switching the
channel off makes the payload converge. Both properties are about the same payload and cannot
share a run. Naming the cost is better than quietly weakening one of them.

### The invalid-key run (`S-AR1`, `account_refused_invalid_key`)

`S-AR1` sends the real vendor a key that cannot be valid and checks what the crate does with the
refusal. It covers the account-refusal classification, for its 401 half. The key is the literal
`magi-smoke-deliberately-invalid-key`: it is not a secret, it is never read from the
environment or the configuration, and a vendor that accepted it would show up as an
`OBSERVED` row, not be hidden. The trio is built against `https://ollama.com/v1`, serially, with
`min_agents` equal to the number of seats, so that once the first seat gets no verdict the
quorum is unreachable and the other two are never asked.

**It costs one rejected request and nothing else.** The vendor refuses the key before it
generates anything, so the run spends no credit and takes about a second. It does not read the
model configuration, so the cheap profile and the certifying run execute the same thing. The
request count has a condition: it is one **while the vendor refuses the key**. If the vendor
accepted it and answered (the `OBSERVED` case), the quorum would stay reachable and the run
would send three requests, or up to six when a successful answer comes back malformed and
triggers the corrective retry.

**The expected answer is `PASS`, measured on 2026-12-18.** The vendor answered `401` with
`{"error":{"message":"Unauthorized",...}}` and no `www-authenticate` header, and answered
`404` to the credential-free probe. A `PASS` here counts as a verified property of the
certificate; an `OBSERVED` counts as an observation. The second row of the scenario checks that
the key never shows up in the rendered error, the per-seat causes or the serialised report.

### The serial-dispatch run (`S-D1`)

`S-D1` checks one thing: when the seats are dispatched one after another, the backend never has
two completion requests in flight at the same time. The run behind it is the happy run with a
single change. Same seats, same fallbacks, same small payload, but the trio is built with
`DispatchMode::Serial` in the crate's default order. Because the dispatch mode is the only
difference, the happy run is the baseline the serial one is read against.

**It costs the happy run's tokens and up to three times its clock.** A serial run lasts the sum
of its seats rather than the longest of them, so on a cloud backend that answers each seat in
about the same time, expect close to three times the happy run's wall clock. Nothing in the
harness asserts that ratio, but it does print it (below), so the figure for any given profile is
whatever the last invocation reported.

**Its time cap is derived, and you cannot configure it.** The cap is the crate's own
`worst_case_per_seat()` for the trio this run builds, times the seats, plus one preflight probe
per target at the crate's per-probe bound, plus the few seconds the harness waits afterwards for
the proxy's last record. A cap borrowed from the parallel budgets would cut a
legitimate serial run short and report a `TIMEOUT` that says nothing about the crate. With the
product defaults this cap runs to hours, not minutes, because it covers every retry and
rotation a seat may legally spend. A `TIMEOUT` here is never a `PASS`.

**It judges only runs that show three seats answering.** It skips, each time with its own
reason, when the proxy's records did not settle in time, when the proxy degraded, when the run
never happened, when the run ended in an error, and when fewer completions reached the backend
than there are seats. In all of those, the records cannot show three seats answering one after
another, and a `PASS` would certify something that did not happen.

**The `S-D1 clock:` line on stderr.** After the table, every invocation prints one line like
this:

```text
magi-smoke — S-D1 clock: HappySmall 40.0s, SerialDispatch 110.0s, ratio 2.75 (informational, not asserted)
```

It gives the wall clock of both runs and their quotient; a missing run or a zero happy clock
prints `n/a`, never a number. The line is informational only. It is not a row, it appears in
neither the JSON nor the certificate, and it affects neither the verdict nor the cap nor the
exit code. Read it to decide whether a serial run got out of proportion with the happy one; a ratio far
above three is the cue to look at the backend's latency before trusting the next certificate.

**What it does not cover: the reason serial mode exists.** The mode was built for a local
server with a single GPU, where three concurrent requests queue anyway and only add memory
pressure. This run goes to whatever endpoint the profile configures, usually cloud, and asserts
only that the requests did not overlap. Whether serial dispatch is faster or lighter against a
single GPU has not been measured here, and the certificate does not claim it.

**It was not always so.** Through the E1 stage the large payload was generated and checked by
size but never analysed, because no assertion read it: the only honest claim available before
the telemetry that would justify running it existed. It exists now.

## 6.1 Which models to run it with: cheap every time but the last

**Two rules, and the second one is not "use the expensive ones".**

**1. Every ordinary run uses the cheapest models that still exercise the property under test.**
That covers SMOKE #1 and every working iteration of SMOKE #2. The harness hits a real backend, so
every run is billed, and it is run many times per milestone. An ordinary run exists to answer
*does the code do what it says*, and a cheap model answers that as well as an expensive one.

**The restriction is part of the rule, not a caveat on it:** cheap that does NOT exercise the
property is not economy, it is a scenario that proves nothing. `S11` needs a model that actually
reasons; a model that never does turns that row green by omission.

**The axis is COST, not locality.** Local models are one way to be cheap; economical `:cloud`
tags are equally valid and are often the better pick: faster, no VRAM, and they leave the local
GPU free. Mixing local and cloud in one trio is fine.

**And local does not mean free**, though that reading slips in on its own. It changes WHICH meter
you spend: the provider's quota on one side, your hardware and your clock on the other. A local
model that takes twenty minutes a run is expensive in the currency that matters when the harness
runs many times per milestone.

**2. The LAST run of SMOKE #2, the one that emits the certificate, uses the PRODUCT DEFAULTS.**
No profile, no override.

**The criterion is not the price.** It is that a certificate has to certify **the configuration
the user actually receives**. That the defaults happen to be the expensive models is a
consequence, not the motive. **If the default were cheap tomorrow, the rule would still say
«the defaults»**.

### The hard invariant

**Only the run with the defaults emits a certificate.** A cheap-profile run never certifies,
however green it comes back. `docs/test/smoke-certificate.md` records the models it ran with, so
a certificate produced any other way is a document that describes a configuration nobody ships.

### The corollary, which is accepted rather than hidden

A scenario that passes **only** with the defaults is certified by that run and by no other. It is
declared in the cheap profile with its cause written down. And the reverse case is information
about the PROFILE, not a regression in the product: **a scenario that fails only under the cheap
profile says something about the profile**, and the report has to say it that way.

**A deterministic red with a written cause beats an intermittent one.** The cheap profile declares
what it expects to fail and why; a different red, or an unexpected green, means something changed
and deserves reading. An intermittent one gets rationalised, then ignored, and then the whole gate
gets skipped.

**The cost signal depends on the provider.** Some bill per token; others sell capacity against
quotas and publish a usage figure per model. Use **the signal the provider publishes**, not an
estimate of your own.

**Never declare a cheap model without having MEASURED it against the real prompts.** The failure
modes are specific and cannot be guessed: one model never reasons, another ignores the flag that
turns reasoning off, another truncates once in three. And **model tables do not transfer between
projects**: the prompts are different.

### The three reasoning-budget scenarios (`S-EE8`, `S-EE10`, `S-EE6`)

**`S-EE8` and `S-EE10` are one direct completion each, through the NATIVE Ollama wire, on the
model the property was measured against, never a configured seat.** `S-EE8` sends
`think:false` to `gpt-oss:120b-cloud`, a model measured to ignore the flag and reason anyway;
the row passes when the crate declares that ignored control `Unsupported` rather than calling
it a measurement, and records an `OBSERVED` row the day the backend starts honouring it. `S-EE10`
sends `think:true` to `gemma4:cloud`, a model that never reasons unasked; the row passes on a
positive character count. Both run at the crate's **default** output cap (32 768 tokens, not the
sixteen-token dialect probe) with the small run payload, and cost about as little as the dialect
pair (measured 2026-09-21: no time added that the run-to-run variance did not already cover).

**`S-EE6` reads the existing `Large62k` run and makes no completion of its own.** It asserts that a
length cut on the large payload carries its reasoning characters, never a client timeout, which
is the property that raising the default cap to 32 768 tokens in `4.2.0` was meant to preserve.
**It SKIPPED on this profile, twice, measured 2026-09-21**: none of the cheap trio's three seats
spent the raised 32 768-token cap reasoning on the large payload, so there was no cut to read.
That is not a gap in coverage: the seats that `4.0.0`'s own evidence campaign measured exhausting a cap this size
(`kimi-k2.6`, `deepseek-v4-pro`) are not in this profile's trio, on purpose, for the same reason
`S11` cannot go green cheaply (`magi-smoke.toml`). **A TIMEOUT is the other legitimate outcome on
this profile**, since 32 768 tokens at a cheap model's own pace can exceed the harness's time
budget. Neither reading is a crate defect: both are properties of the profile.

**On the product defaults the row skips too, and that skip is declared.** An earlier version of
this section said the certificate run exercised `S-EE6` for real; it did not, and two runs on
2026-09-21 showed it. The default trio never spent the cap either. A pinned reasoner was then
measured against the real Caspar prompt, this harness's 250 000-byte payload and the 32 768-token
default cap, on 2026-12-18: `deepseek-v4-pro:cloud`, `kimi-k2.6:cloud`, `deepseek-v4.1-flash:cloud`
and `glm-5.3:cloud` all finished with `done_reason: stop`, between 4 582 and 31 776 tokens, in
34 to 175 seconds. None reached the cap, so no model is pinned and the row has no cut to read.
It says so in its own words: *no measured reasoner reaches the cap within the client timeout*.
A `SKIP` with that cause is the expected result; it is never turned into a `PASS`. The row costs
nothing beyond `Large62k`, which runs for other scenarios anyway, and the measurement itself took
eight calls and about seven minutes. One more limit belongs here: the harness budget for
`Large62k` is shorter than the crate's client timeout, so the client-timeout red cannot be
observed on this run.

**Reopening it.** When a newer reasoner might exhaust the cap, measure it before pinning it. Use
the real Caspar prompt, the harness's large payload and the default cap. First a cheap speed
probe: the cap must fit in 540 seconds (90 % of the client timeout), which needs
32 768 / 540 ≈ 60.7 tokens per second. Then one call on the large payload and, if it reaches the
cap, two more. Reaching the cap means three things together: `done_reason == "length"`, every
token of the cap used, and a non-empty reasoning channel. Read the clock as well. A model is
*declared* when all three calls reach the cap with a maximum of 450 seconds or less and a spread
of 20 % or less; *marginal* when the maximum stays within 540 seconds but outside that band; and
*fails* otherwise. Pin the first declared model, or the best marginal one if that is all there
is. A pinned model then gets a native completion of its own, with a harness budget longer than
the client timeout, so that a timeout red becomes observable. If nothing qualifies, the row stays
a declared `SKIP` with its cause.

### Not to be confused with the MAGI gate's economy

The review panel that gates a merge (`/magi:magi`) **keeps its expensive models deliberately**.
It judges architecture, and a cheap judge there costs a defect in `main`. Nothing in this section
applies to it. Confusing the two economies is the mistake this paragraph exists to prevent.

## 7. The coverage cliff: several SKIPs sharing a run-id are ONE failure

Scenarios share runs. When a shared run does not produce a report, every scenario reading it
skips, so **one** broken run can print five skipped rows.

That is why every row carries its **run-id**. Five skips with the same id are one failure with
five symptoms, not five defects; without the id a single crashed run reads as a cascade and
sends someone looking for five problems.

## 8. Known limitations

Anyone reading a certificate needs to know what was **not** verified.

- **The `published` mode is not covered by the certificate, and no longer runs at all.** Its
  scenarios verify a package that does not exist yet when the certificate is emitted, so their
  verdict could only ever arrive after the publish it was meant to gate. What replaced it is
  `ci/check_packaged_consumer.sh`, which compiles outside consumers against the tarball
  `cargo package` writes: the same artifact, before the publish, in the round gate. The mode's
  wiring stays in this package because the compiler enforces the two are exclusive; no scenario
  runs the harness in that mode, though `--build-matrix` still runs a `cargo check` on it.
- **Proxy transparency is verified only on the SMALL probe request**, not on a large-payload
  run. The comparison is by checksum over a request the harness itself sends and receives down
  both paths; the large-payload run is not part of this stage at all, so nothing here shows that
  the proxy relays a 62 000-token body unchanged. The property is the same and the machinery is
  the same, but the size is not exercised.
- **Fixture currency is not proven.** A hash proves a file is the one recorded; it does **not**
  prove the backend still answers that way. Only a live scenario proves currency, and entries
  marked `unverified:` have not had one.
- **The probe does not see contention that starts after the preflight** (§4).
- **Serial dispatch is verified for overlap, not for its purpose.** `S-D1` shows that no two
  completions were in flight at once against the configured endpoint; the benefit against a
  single local GPU is out of scope and not measured (§6).
- **`S-AR1` leaves four things unverified.** (a) The `402` path is never exercised against a
  real backend: provoking it means emptying an account, so it is covered by the real-socket test
  in the crate and by the `classify_error` test in this harness. (b) The run bypasses the proxy
  (§3), so its `records` are empty and transparency is not checked on it. (c) The outcome
  depends on what the vendor chooses to answer, measured on the day above; a vendor that changes
  shows up as `OBSERVED`, never as a `FAIL`. (d) Every invocation sends one request carrying an
  invalid key from the developer's IP address, preceded by the credential-free probe, and a gate
  with several smoke rounds sends one per round. If the vendor started limiting or flagging
  that traffic, the row would turn `OBSERVED` with a 429 and the user decides whether the
  scenario stays. That row only sees what the vendor answers to the invalid key; an IP block
  shows up in the **other** rows that use the same vendor. A real-key row that fails with
  429 or 403 right after `S-AR1`, in a run where it passed before, should not be blamed on the
  crate or the model. Report both rows and the time, and repeat from another network or later.
  (The count in (d) is one while the vendor refuses the key; see the invalid-key section in §6.)
- **The output ceiling, the output-aware window guard and the context-length rejection have no
  backend scenario.** The context-length rejection is recognised only from the OpenAI API, and this
  harness runs against Ollama cloud, which gives the cause in prose, so there is nothing for a row
  to observe. The output ceiling and the window guard are properties of the crate, not of the
  backend: what the provider is sent and which candidates the filter admits are fully observed by
  the crate's own stubbed tests, and no backend property is left to measure. A scenario for the
  ceiling against cloud would be new harness work, not part of these rows.
- **The classic request dialect is recorded against Ollama, never verified.** `S-R7b` sends
  `max_tokens`, so the row can only say what the backend did with the field. The property the
  classic dialect exists for, a way back for a server that *ignores* `max_completion_tokens`,
  is not exercised: Ollama honours both spellings, and no such server is reachable from here.
  Neither are vLLM, llama.cpp-server, LM Studio or LocalAI, none of which has been measured. A
  cut is recorded as an observation and never turns the gate red. The pair contributes **one
  verified property** to the certificate (`S-R7a`'s pass) and observations for the rest:
  `S-R7b`'s reading of the backend, and the reading `S-R7a`'s own verdict was made from. Never
  two passes.
- **A panic in a dependency the crate ALSO uses** (`reqwest`, `tokio`, `sha2`) is ambiguous by
  nature and is attributed to the crate (`FAIL`). Attributing it to the harness would bury a
  real defect; the reverse costs one investigation that finds nothing, which is the cheaper
  error.
- **A panic in a thread the crate spawned, one crossing FFI, and an abort are not caught at
  all.** They end the process, and the exit code is what the operator sees.
- **The relaxation-mark guard detects marks that are MALFORMED, not marks that are ABSENT.**
  Someone who relaxes an assertion without marking it stays invisible, and there is no general
  way to detect that without guessing the intent of a change.
- **Refused redirects and the HTTP error body kept out of the error text are not covered by the
  harness.** A real backend cannot be made to answer with a redirect, or with an error body that
  echoes a credential, so there is no scenario to run against it. Both properties are covered by
  the stub-server tests instead: `tests/redirect_refused.rs` and `tests/third_party_text.rs`. This
  is a declared gap, not a `SKIP` or an `OUT_OF_SCOPE` row; the harness has no row for it.
- **The symlink-skipping property of the payload generator is unverified on Windows without
  Developer Mode**, because creating a file symlink there is privileged. It is verified on any
  Linux runner. A junction is not a substitute. Measured: `symlink_metadata` reports
  `is_dir() == false` for one, so the walker ignores it whether its guard is present or not.

## 9. Running it: six invocations, not one

**"Green" is the union of six commands.** Four scenarios need the preflight to stop at a
*different* step, and the preflight stops at the first failure, so they cannot share an
invocation: putting two together leaves the second one unrun, which is green by omission.

| invocation | what it covers |
|---|---|
| `cargo run` | the live path: the outside provider, the happy run, proxy transparency, rotation, degradation, the mixed trio, the crate-defect abort, the pool-eligibility snapshot, the endpoint blip, the dead endpoint, the serial-dispatch run, the two request-dialect completions, and both large-payload runs |
| `MAGI_SMOKE_ENDPOINT=http://127.0.0.1:1 cargo run` | an unreachable backend |
| `cargo run -- --break-proxy` | a proxy that refuses to start |
| `MAGI_SMOKE_ENDPOINT=http://127.0.0.1:8099 MAGI_SMOKE_PROBE_TIMEOUT_SECS=1 cargo run` | a saturated endpoint — needs the stub below |
| `cargo run -- --config <toml with an unknown field>` | a configuration the harness refuses, naming the field |
| `cargo run -- --build-matrix` | the four feature combinations (slow: four `cargo check` runs) |

### The slow stub the saturated-endpoint invocation needs

That row used to say `<slow stub>` and stop there, which left the twelve-green claim
unreproducible by anyone who was not its author. Then it carried a four-line stub that accepted
every connection and answered nothing, which was worse than saying nothing at all: it ran, it
printed no red, and it tested the wrong thing. §9.1 below is that story.

**The stub has to answer one endpoint and stall on the other**, because the preflight asks two
different questions in two different places. Step 5 is reachability, a `GET /api/tags`, and it
has to succeed or nothing downstream runs. The contention probe comes after it and asks for a
completion. `S7` is about the second one. Run this in another terminal, leave it running, then
issue the invocation above:

```sh
python -c "
import json, socket, threading
MODELS = ['minimax-m3:cloud', 'kimi-k2.6:cloud', 'glm-5.2:cloud', 'deepseek-v4-pro:cloud', 'gpt-oss:120b-cloud']
TAGS = json.dumps({'models': [{'name': m, 'model': m, 'digest': 'a'*64} for m in MODELS]})
held = []
def serve(c):
    try:
        if '/api/tags' in c.recv(65535).decode('latin-1', 'replace').split(chr(13)+chr(10))[0]:
            b = TAGS.encode()
            c.sendall(('HTTP/1.1 200 OK'+chr(13)+chr(10)+'Content-Type: application/json'+chr(13)+chr(10)+'Content-Length: '+str(len(b))+chr(13)+chr(10)+'Connection: close'+chr(13)+chr(10)+chr(13)+chr(10)).encode()+b)
            c.close(); return
    except Exception: pass
    held.append(c)
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(('127.0.0.1', 8099)); s.listen(64)
while True:
    threading.Thread(target=serve, args=(s.accept()[0],), daemon=True).start()"
```

It serves the listing off a hard-coded array and then holds every other socket open, answering
never. That is the condition `S7` is about: a backend that is **reachable and saturated**, not
one that is down. A listing reads files off disk and never touches the GPU (§4), so a real
saturated Ollama answers it instantly too. The held sockets are kept in `held` so nothing closes
them; dropping one sends a reset, and a reset is the *unreachable* case the second row already
covers. `Ctrl-C` when done, and it leaves nothing behind.

**`MODELS` is the built-in default trio plus its two rotation candidates.** Point `seats` or
`fallbacks` somewhere else and this list has to follow, or reachability fails on the models the
listing does not name and you are back at step 5.

`MAGI_SMOKE_PROBE_TIMEOUT_SECS=1` is what keeps the invocation short: without it the probe waits
its full default before reporting, and the scenario's answer is the same either way.

`nc -l 8099` no longer does. It used to be offered as an equivalent, and it cannot serve the
listing, so it produces exactly the failure §9.1 describes. Python is spelled out because this
repository already depends on it, and because a recipe that only runs on one platform is the
problem this section exists to fix.

### 9.1 What the answers-nothing stub actually tested, which was nothing

The four-line version never got past step 5. The preflight reported `Backend: backend at
http://127.0.0.1:8099 did not answer` and cut, so `S6` passed a **second** time (the `:1`
invocation already covers it) and `S7` came back `OUT_OF_SCOPE`, which by §1 means *a question
this invocation never asked*. The one invocation that exists to ask about a saturated endpoint
did not ask.

**None of that shows up as a failure.** No red rows, and exit `2`, which is the expected code
there because every other scenario skips. Run the six, count no failures, conclude the six
covered their subjects. It is the green-by-omission this same section warns about two
paragraphs up, and it survived in writing here for one release.

`--build-matrix` builds each combination into its own directory under the system temp
directory (`<temp>/magi-smoke-feature-matrix/<combination>`), never inside the checkout: one
directory per combination because two feature sets sharing one relink the same binaries and
produce link errors that read as code defects. Deleting that tree costs only the next run's
rebuild time.

Other flags: `--smoke-2` (this is SMOKE #2, so the certificate IS written), `--no-backend` (only
the scenarios that need none), `--json` (also emit the machine-readable report),
`--print-payload-size` (generate the payload, print its size, exit), `--round <n>` (which round
of this release cycle this is; it goes into the certificate, defaults to `1`).

`--round` is declared rather than detected, for the same reason `--smoke-2` is: the certificate wants the
number because *a release that needed three rounds is information about that release*, and
nothing in a single invocation could tell which round it belongs to. A guessed number would make
the certificate a guess.

**The shipped trio is `:cloud`-tagged, so a fresh clone does not run green by itself.** On a
machine that has not run `ollama signin` and pulled those three tags, a plain `cargo run` runs
**no scenario at all**: the preflight's backend step names every configured model the endpoint
does not hold and stops with exit `2`. That is the refusal doing its job (nothing is reported
as a verdict about the crate), but it means **"green" is green on a machine with the trio
available**. Pull the three tags, or point `seats` at models this machine holds. `--no-backend`
still runs the scenarios that need none.

Configuration: copy `magi-smoke.toml.example` to `magi-smoke.toml` and edit. Every value in the
example is also the built-in default, and a test compares the two, so copying it unchanged
changes nothing. Credentials never live in it; they travel by environment variable.

## 10. `cargo audit` for the harness

The harness has its own dependencies and its own lockfile, so audit it on its own:

```bash
cd smoke && cargo audit
```

This is **advisory and outside the crate's release workflow**. The harness is not published and
its dependencies are not the crate's; a finding here is worth fixing but does not gate a release
of `magi-core`.

---

## 11. The reproduction that justifies the harness

Run **once**, by hand, on 2026-08-18, against `magi-core 3.2.0`, the version this tree was on
when the harness was built. It is a dated historical record, **not a test**: no assertion reads
it, and against `4.0.0` the same command is expected to stop reproducing anything. That is the
point.

```bash
cd smoke
cargo run -- --config <a config with run_payload_bytes = 250000> --json
```

**Setup:** the trio shipped at the time (`qwen3.5:397b-cloud` / `kimi-k2.6:cloud` / `glm-5.2:cloud`) against
a local Ollama, one fallback candidate of a different lineage, and the crate's default output
budget of `max_tokens: 4096`. The generated payload was 250 000 bytes, about 62 500 tokens by
the harness's own coarse `bytes/4` bound.

**What came back (exit `1`, a verdict about the crate):**

```
[FAIL] run=happy_small — all three mages returned a verdict
[FAIL] run=happy_small — the run is not degraded
[SKIP] run=degradation — degraded is true (skipped: insufficient agents: 1 succeeded, 2 required)
```

The same trio, the same models and the same backend answer cleanly on a small payload: 17
assertions pass, none fails. Enlarge the payload and the happy path comes back **degraded**, and
the injected run collapses to **one surviving mage out of three**.

**What this reproduction does NOT show, and the omission is itself the finding.** It does not
say WHICH mage returned nothing, nor that its lineage was condemned for the other two, because
`3.2.0` does not report either. The crate turns an empty completion into an HTTP-shaped error
with a synthetic status, and from there into a transport failure that removes a lineage
run-wide, so what reaches a consumer is a collapsed trio with no attribution. The harness can
see the collapse and cannot see its cause.

That is precisely the gap `4.0.0` closes, and it is why this record is kept: the value of the
harness is not that it reproduced a known bug, but that it reproduced it **from outside**, the
way a consumer meets it.

## 11.1 The captured measurements this harness is calibrated against

Thirty-four completions were captured by hand against a live Ollama between 2026-08-15 and
2026-08-16, in the course of diagnosing the failure above. **The raw bodies are not in this
repository**: they were captured against a backend, they belong to the process record rather
than to the product, and a corpus a cloner does not have must never be something the harness
needs. What the harness actually replays is the eleven-file subset tracked under
`tests/fixtures/ec/`; the rest survives as the table below.

Every run used the **real** system prompts (`src/prompts_md/*.md`). That is not a detail: the
same sweep run with a generic prompt classified `nemotron-3-super` as a survivor at 2 862
characters of content, and the real prompt turned it into 17 885 characters of reasoning and
nothing else. A workaround had been staged on the strength of the generic run and failed in
production.

`cap` is the output budget the request carried. `content` and `trace` are characters; a
termination of `length` with `content = 0` is the failure this release is named for.

| what it establishes | endpoint | model | cap | finish | used | content | trace |
|---|---|---|---|---|---|---|---|
| the budget was the constraint for a model that converges | `/v1` | `glm-5.2` | 4 096 | `length` | 4 096 | 3 913 | 13 697 |
| …and it converged once the budget allowed it | `/v1` | `glm-5.2` | — | `stop` | 4 864 | 7 862 | 13 742 |
| raising the budget does NOT generalise — 8x more reasoning, still nothing | `/v1` | `deepseek-v4-pro` | 4 096 | `length` | 4 096 | **0** | 15 409 |
| " | `/v1` | `deepseek-v4-pro` | 32 768 | `length` | 32 768 | **0** | 122 624 |
| the trigger is the SIZE of the input: same model, small payload, clean | `/v1` | `deepseek-v4-pro` | — | `stop` | 1 280 | 1 898 | 3 535 |
| the compatibility endpoint accepts the reasoning switch and IGNORES it | `/v1` | `deepseek-v4-pro` | 8 192 | `length` | 8 192 | **0** | 32 578 |
| the native endpoint HONOURS it — 602 tokens instead of 32 768 | `/api/chat` | `deepseek-v4-pro` | — | `stop` | **602** | 3 063 | 0 |
| …and on the full 62 k bundle, natively, with the channel off | `/api/chat` | `deepseek-v4-pro` | — | `stop` | 6 800 | 27 036 | 0 |
| 8 192 would cut a demand that was actually measured | `/v1` | `glm-5.2` | 16 384 | `stop` | **10 686** | 6 398 | 38 007 |
| no budget rescues the pathological case | `/v1` | `deepseek-v4-pro` | 32 768 | `length` | 32 768 | **0** | 141 630 |
| a model that never reasons is untouched by any of it | `/v1` | `gemma4` | 4 096 | `stop` | 707 | 2 920 | 0 |

Two native FAILURE shapes were captured as well, and they are the ones the crate had to learn
to tell apart, because both arrive as "no content":

| shape | status | body |
|---|---|---|
| model does not exist | **404** | `{"error": "..."}` — nothing like the compatibility envelope; the message also strips the `:cloud` suffix from the tag that was asked for, so it does not name the candidate |
| **our own** request was malformed | **200** | `done_reason: "load"`, `content: ""`, and the token counters **ABSENT** — not zero. That absence is the whole discriminant, and it is why the crate reports a defect of its own rather than blaming a seat |

**What the table cannot tell you, and no capture can:** `done_reason: "load"` literally means the
model was loading, so the second shape is not exclusive to a bad request of ours. That gap is
named in the crate's own contract and is why `S9b` interrogates a live backend instead of
trusting the replayed body forever.
