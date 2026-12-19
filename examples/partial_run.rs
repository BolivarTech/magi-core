// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! Reading what a failed run knew, from **outside** this crate.
//!
//! # This example is a test, and it can only be one from here
//!
//! An example compiles as a separate crate, so `#[non_exhaustive]` binds it exactly as it binds
//! a real consumer. Four error variants carry a [`PartialRun`] (`InsufficientAgents`,
//! `AccountRefused`, `EndpointDown` and `CrateDefect`); this example reads the first two, which
//! can only be read with `..` from here. [`PartialRun`] cannot be built with a literal, and the
//! `_` arm below is required. Inside `src/` all of that is constructible, so no
//! test there could notice the public surface closing.
//!
//! The provider below also does **not** override `LlmProvider::endpoint`. That proves the
//! default exists and that an implementor written before the method was added keeps compiling
//! and keeps its old behaviour (a failure is attributed to its lineage, never to an account).
//!
//! Run it with:
//!
//! ```text
//! cargo run --all-features --example partial_run
//! ```

use async_trait::async_trait;
use magi_core::prelude::*;
use std::sync::Arc;

/// A backend that always fails with a typed external error.
struct AlwaysDown;

#[async_trait]
impl LlmProvider for AlwaysDown {
    async fn complete(
        &self,
        _system_prompt: &str,
        _user_prompt: &str,
        _config: &CompletionConfig,
    ) -> Result<Completion, ProviderError> {
        Err(ProviderError::external(
            "backend unreachable",
            ExternalErrorKind::Network,
        ))
    }

    fn name(&self) -> &str {
        "always-down"
    }

    fn model(&self) -> &str {
        "none"
    }
}

/// Renders a failed run the way a consumer would log it.
///
/// The two variants read here use `..`, and the `_` arm, which also covers `EndpointDown` and
/// `CrateDefect`, is required: the variants and
/// [`PartialRun`] are `#[non_exhaustive]`, so this crate can add fields and variants without
/// breaking the function.
fn explain(err: &MagiError) -> String {
    match err {
        MagiError::InsufficientAgents { partial, .. } => format!(
            "too few verdicts; causes: {:?}; rotations: {}; never dispatched: {:?}",
            partial.causes,
            partial.rotations.len(),
            partial.not_dispatched
        ),
        MagiError::AccountRefused {
            endpoints,
            lineages,
            succeeded,
            required,
            partial,
            ..
        } => format!(
            "account refused by {}; also lost: {lineages:?}; {succeeded} of {required} verdicts; \
             causes: {:?}; rotations: {}; never dispatched: {:?}",
            endpoints.join(", "),
            partial.causes,
            partial.rotations.len(),
            partial.not_dispatched
        ),
        _ => format!("run failed: {err}"),
    }
}

#[tokio::main]
async fn main() -> Result<(), MagiError> {
    let magi = Magi::new(Arc::new(AlwaysDown));
    match magi.analyze(&Mode::Analysis, "fn main() {}").await {
        Ok(report) => println!(
            "unexpected success: {:?}",
            report.consensus.consensus_verdict
        ),
        Err(err) => println!("{}", explain(&err)),
    }
    Ok(())
}
