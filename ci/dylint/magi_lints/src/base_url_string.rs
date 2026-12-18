// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_base_url_string`: no provider keeps its URL as a plain `String`.

use rustc_lint::LateLintPass;

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects a field named `base_url` of type `String` in a struct or enum variant of the
    /// `providers` module, outside `provider_url`.
    ///
    /// ### Why is this bad?
    ///
    /// A URL stored as text prints its credentials wherever the value is printed.
    pub MAGI_BASE_URL_STRING,
    Deny,
    "a provider stores its base URL as a String"
}

rustc_session::declare_lint_pass!(
    /// Late pass of `magi_base_url_string`. Stateless.
    BaseUrlString => [MAGI_BASE_URL_STRING]
);

impl<'tcx> LateLintPass<'tcx> for BaseUrlString {}
