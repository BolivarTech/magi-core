// Author: Julian Bolivar
// Version: 4.0.0
// Date: 2026-08-23

//! # magi-core
//!
//! Multi-perspective analysis using three independent LLM agents
//! (Melchior/Scientist, Balthasar/Pragmatist, Caspar/Critic).
//!
//! Each agent analyzes content from a different perspective, then a
//! consensus engine synthesizes their verdicts into a unified report.
//!
//! ## Retry, backoff and how long a run can take
//!
//! The opt-in [`RetryProvider`](crate::provider::RetryProvider) wraps any
//! provider with capped, jittered backoff and honors `Retry-After` (since 2.0).
//!
//! **Ask the crate for the worst case; do not derive it.**
//! [`Magi::worst_case_per_seat`](crate::orchestrator::Magi::worst_case_per_seat)
//! computes it from the configuration you actually built. Two figures get
//! quoted and the condition that separates them is not the one you would guess:
//! it is **22 minutes per seat** only if you declared **neither a fallback pool
//! nor a probe**, which is the single-model case. Declaring **either** engages
//! rotation — a probing agent with no pool substitutes an empty one seeded with
//! the default rotation count — and the same defaults then give 66. Whether a run costs that once or
//! three times over depends on whether your backend serves the three mages in
//! parallel, which this crate cannot know. Wrap the call in
//! `tokio::time::timeout` if you need a harder bound.
//!
//! Since `4.0.0` the retry chain is bounded by an attempt **count** rather than
//! by elapsed time, so `operation_budget + client_timeout` is no longer how the
//! per-call bound is computed — that relation is deliberately unsatisfied by
//! the shipped defaults, and `operation_budget` is now a backstop. See the
//! [`RetryConfig`](crate::provider::RetryConfig) rustdoc for the current form.
//!
//! ## Quick Start
//!
//! ```rust,no_run
//! use magi_core::prelude::*;
//! use std::sync::Arc;
//!
//! # async fn example() -> Result<(), MagiError> {
//! // let provider: Arc<dyn LlmProvider> = /* your provider */;
//! // let magi = Magi::new(provider);
//! // let report = magi.analyze(&Mode::CodeReview, "fn main() {}").await?;
//! // println!("{}", report.report);
//! # Ok(())
//! # }
//! ```
//!
//! ## Custom prompts: check the contract before you deploy
//!
//! Since `3.0.0` an agent's verdict is read **only** from between
//! [`VERDICT_OPEN`](crate::verdict_markers::VERDICT_OPEN) and
//! [`VERDICT_CLOSE`](crate::verdict_markers::VERDICT_CLOSE) — nothing outside the markers
//! is ever parsed. That closes the case where a model echoes the worked example from its
//! own instructions and fabricates a verdict nobody formed.
//!
//! The consequence for you: **`MagiBuilder::build()` rejects any custom prompt that does
//! not carry the marker block.** Assert it in your own test suite instead of finding out
//! at build time — [`prompts::validate_prompt`] is the very function `build()` runs, so
//! what it accepts is exactly what `build()` accepts:
//!
//! ```rust
//! use magi_core::prompts::{caspar_prompt, validate_prompt};
//!
//! // The built-in prompt IS the canonical shape: start from it, or copy its
//! // `## Output format` section verbatim into your own.
//! validate_prompt(caspar_prompt()).expect("the shipped prompt satisfies the contract");
//!
//! // A pre-3.0 prompt has no marker block, so `build()` would refuse it.
//! assert!(validate_prompt("You are Caspar. Reply with only a JSON object.").is_err());
//! ```
//!
//! There is deliberately **no** automatic fixer, and the reason is worth stating here
//! rather than elsewhere: appending the marker section to a legacy prompt produces one
//! that **contradicts itself** — half of it forbidding any text outside the JSON, half
//! inviting the model to reason freely before the markers. That prompt passes the guard
//! and performs worse than either half. Migrating means *reading* your prompt and
//! removing the old "no text outside the JSON" instruction, not wrapping it.
//!
//! One case has no prompt-side fix: if your provider forces `response_format`/structured
//! outputs, the model **cannot** wrap its JSON in markers, so it is incompatible with the
//! sentinel. Staying on `2.x` is not the answer either — that is the version with the
//! fabrication hole still open. Stop forcing structured output on that provider.

// The redaction lints of ci/dylint/magi_lints, forbidden so that no `allow` can switch one off.
// The `cfg` is set only by the Dylint run (`sh ci/run_dylint.sh`); the stable compiler never sees
// the attribute, so it never reports these names as unknown lints.
#![cfg_attr(
    dylint_lib = "magi_lints",
    forbid(
        magi_client_constructor,
        magi_url_authority_surface,
        magi_base_url_string,
        magi_classifier_catch_all,
        magi_single_allow_site,
        magi_closed_variant_door
    )
)]

#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub mod __fuzz;
mod agent;
pub mod backoff;
pub mod consensus;
pub mod error;
pub mod finding_id;
pub mod orchestrator;
pub mod prelude;
// NO outer doc comment here on purpose: the module documents itself in `prompts/mod.rs`.
// An outer `///` at the declaration merges with the module's own `//!`, and the merged
// docs resolve intra-doc links in the CRATE ROOT's scope — where `caspar_prompt` is not in
// scope, so every link inside the module breaks. Rustdoc even reports those failures at
// this line rather than at the real one, which makes it a slow thing to diagnose.
mod dispatch;
pub mod prompts;
pub mod provider;
pub mod providers;
pub mod reporting;
pub mod rotation;
pub mod schema;
/// Test helpers (RoutingMockProvider). Gated by the `test-utils` feature for downstream
/// integration tests; always available in-tree under `cfg(test)`. Hidden from the
/// published docs because it is outside SemVer.
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test_support;
mod user_prompt;
pub mod validate;
/// Public because a consumer needs to be able to call [`verdict_markers::extract`]: the
/// crate defines exactly one notion of "this line is a marker", and one that cannot be
/// called from outside gets reimplemented — most likely with `str::lines()`, which does
/// not split on a lone `\r`. Drift across the crate boundary is as bad as drift within it.
pub mod verdict_markers;

// Lifecycle: deliberate coupling while 5.x is current. The task that opens the next major removes this
// hook and turns the guide's fences into text fences in the same commit, adding a line that the examples
// show the 5.0 API. Never edit the guide to describe a migration nobody performed.
//
// Every ```rust fence of `docs/migration-v5.0.md` is a doctest that compiles as an external crate, and a
// block that must not compile there uses a `text` fence. A `compile_fail` block for an item behind a
// feature is only honest under `cargo test --doc --all-features`: without the feature it fails for the
// wrong reason (the path is absent).
#[cfg(doctest)]
#[doc = include_str!("../docs/migration-v5.0.md")]
pub struct MigrationGuideV5;
