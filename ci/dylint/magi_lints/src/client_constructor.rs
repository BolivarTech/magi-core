// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_client_constructor`: every HTTP client of magi-core comes from
//! `provider_url::build_client`.
//!
//! The lint is registered with an empty pass; its checks and their UI cases arrive with its
//! contract. Until then it emits nothing, which is what lets the `forbid` declaration in the
//! crate root name it without the driver reporting an unknown lint.

use rustc_lint::LateLintPass;

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects any way of building a `reqwest` client outside `provider_url::build_client`, and
    /// inside it any builder chain that drops `.referer(false)` or the redirect policy.
    ///
    /// ### Why is this bad?
    ///
    /// A client built elsewhere can follow a redirect with a credential attached or send the
    /// original URL, query included, in a `Referer` header.
    pub MAGI_CLIENT_CONSTRUCTOR,
    Deny,
    "a reqwest client built outside provider_url::build_client"
}

rustc_session::declare_lint_pass!(
    /// Late pass of `magi_client_constructor`. Stateless.
    ClientConstructor => [MAGI_CLIENT_CONSTRUCTOR]
);

impl<'tcx> LateLintPass<'tcx> for ClientConstructor {}
