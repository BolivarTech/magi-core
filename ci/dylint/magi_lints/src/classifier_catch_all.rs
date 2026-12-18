// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_classifier_catch_all`: no wildcard pattern hides the variants of a watched enum.

use rustc_lint::LateLintPass;

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects a wildcard pattern whose type is one of the watched enums of magi-core.
    ///
    /// ### Why is this bad?
    ///
    /// A wildcard gives every variant added later the same treatment, with no compiler error to
    /// make anyone decide it.
    pub MAGI_CLASSIFIER_CATCH_ALL,
    Deny,
    "a wildcard pattern hides the variants of a watched enum"
}

rustc_session::declare_lint_pass!(
    /// Late pass of `magi_classifier_catch_all`.
    ClassifierCatchAll => [MAGI_CLASSIFIER_CATCH_ALL]
);

impl<'tcx> LateLintPass<'tcx> for ClassifierCatchAll {}
