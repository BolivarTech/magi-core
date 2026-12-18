// Author: Julian Bolivar
// Version: 4.2.0
// Date: 2026-09-21

//! The scenario registry, one submodule per milestone that contributed scenarios.
//!
//! - `e1` — the twelve harness scenarios (`S1, S2, S2b, S4, S5, S6, S7, S14, S15, S16, S20, S21`).
//! - `e2` — the ones `e1` deferred that this stage does implement (`S3`, `S8`-`S13`).
//!   `S17`-`S19` were stage E3's and none of them will arrive. `S17` was REDESIGNED into
//!   `ci/check_packaged_consumer.sh`, a local pre-publish gate that compiles the crate's
//!   examples against the `cargo package` tarball — it has nothing to do with the `published`
//!   mode and waits for nothing. `S18` (did docs.rs build this version) is out of scope
//!   permanently: it exists only after publishing, so it is a gate that cannot stop anything.
//!   `S19` was cancelled with the rest of the post-publish scope.
//! - `e` — the axis-E scenarios of MS3 (`S-E2`, `S-E3`). `S-E1` and `S-E4` are not here on
//!   purpose: one is a grep over the source and the other is the absence of state, and neither
//!   is visible from a run.
//! - `f` — the axis-F scenarios of MS2 (`S-F1`, `S-F2a`, `S-F2b`, `S-F3`, `S-F4`, `S-F5`), three
//!   of which run; the other three are out of scope from here, each with its reason in its own
//!   name so the row still says why.
//! - `r5` — the two endpoint-down scenarios of MS3 (`S-R5a`, `S-R5b`), the only ones that
//!   milestone declares non-waivable: the abort criterion lives in the join loop's interaction
//!   with the abort guard, which a unit test approximates and only a run exercises.
//! - `r7` — the two request-dialect scenarios (`S-R7a`, `S-R7b`): the same low output cap sent
//!   under each spelling. One verifies that the default spelling cuts at the cap, one records
//!   what the backend does with the classic spelling. A mock respects the field by construction,
//!   so only a run can show whether a backend does.
//! - `ee` — the reasoning-budget scenarios (`S-EE8`, `S-EE10`, `S-EE6`): whether the native
//!   Ollama wire actually honours `think:false`/`think:true` on two models measured to differ,
//!   and whether a length cut on the large payload arrives with its reasoning characters
//!   instead of as a client timeout. Named for the request that motivated it rather than for a
//!   milestone, since it landed as a single addition to `4.2.0` rather than its own stage.
//!
//! - `d` — the serial dispatch scenario (`S-D1`): with the seats dispatched one after another,
//!   no two completion requests are ever in flight at once. Only a run shows it — the crate's
//!   own suite times its seats against mocks, never against a backend that holds a body open.
//!
//! - `ar` — the invalid-key account refusal scenario (`S-AR1`): a key that is invalid on
//!   purpose, sent to the real vendor, must end the run in an account refusal after one
//!   request. Only a real vendor shows what status it actually answers.
//!
//! Split per milestone rather than living directly here, so each has a sibling to land in
//! without reshaping this file.

mod ar;
mod d;
mod e;
mod e1;
mod e2;
mod ee;
mod f;
mod r5;
mod r7;

pub use ar::ar_scenarios;
pub use d::{d_scenarios, serial_clock_line};
pub use e::e_scenarios;
pub use e1::e1_scenarios;
pub use e2::e2_scenarios;
pub use ee::ee_scenarios;
pub use f::f_scenarios;
pub use r5::r5_scenarios;
pub use r7::r7_scenarios;

#[cfg(test)]
mod tests {
    // Exercises the RE-EXPORT specifically (`scenarios::e1_scenarios`, not
    // `e1::e1_scenarios`'s own internal tests, which call the definition
    // directly via `super::*`). `main.rs` will call it through this same
    // path once wired; until then this is the re-export's only consumer,
    // which is also the reason to have it: a public path with no caller is
    // exactly what this project's own standards forbid.
    use super::e1_scenarios;

    #[test]
    fn the_module_reexports_all_twelve_scenarios() {
        assert_eq!(e1_scenarios().len(), 12);
    }
}
