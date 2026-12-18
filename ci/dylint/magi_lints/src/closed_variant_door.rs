// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_closed_variant_door`: the only `ProviderError` variant another crate can obtain from a
//! public function of `error` is `External`.

use rustc_lint::LateLintPass;

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects a function of the `error` module reachable from outside the crate that builds a
    /// `ProviderError` variant other than `External`.
    ///
    /// ### Why is this bad?
    ///
    /// The other variants carry consequences the core decides (`Http.status` condemns a lineage),
    /// so a public door to one of them hands that decision to a third party.
    pub MAGI_CLOSED_VARIANT_DOOR,
    Deny,
    "a public function builds a closed ProviderError variant"
}

rustc_session::declare_lint_pass!(
    /// Late pass of `magi_closed_variant_door`.
    ClosedVariantDoor => [MAGI_CLOSED_VARIANT_DOOR]
);

impl<'tcx> LateLintPass<'tcx> for ClosedVariantDoor {}
