// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_single_allow_site`: the clippy safety net is switched off in one place only.

use rustc_lint::LateLintPass;

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects every `allow`/`expect` of `clippy::disallowed_methods` or
    /// `clippy::disallowed_types` beyond the one of each in `providers::provider_url`.
    ///
    /// ### Why is this bad?
    ///
    /// Each extra one switches off the safety net under the Dylint lints somewhere nobody looks.
    pub MAGI_SINGLE_ALLOW_SITE,
    Deny,
    "the clippy safety net is switched off outside its single site"
}

rustc_session::declare_lint_pass!(
    /// Pass of `magi_single_allow_site`.
    SingleAllowSite => [MAGI_SINGLE_ALLOW_SITE]
);

impl<'tcx> LateLintPass<'tcx> for SingleAllowSite {}
