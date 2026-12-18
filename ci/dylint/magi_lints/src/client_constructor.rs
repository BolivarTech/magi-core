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

/// Client constructors that both layers forbid: this lint and `disallowed-methods` in the root
/// `clippy.toml`. A library test keeps the two lists equal.
pub(crate) const FORBIDDEN_PATHS: &[&str] = &[
    "reqwest::Client::new",
    "reqwest::Client::builder",
    "reqwest::ClientBuilder::new",
    "reqwest::ClientBuilder::build",
    "reqwest::get",
];

/// Client constructors that only this lint can see. `Default::default()` with the type written on
/// the binding resolves to the `Default` trait method, not to a `reqwest` path, so a
/// `disallowed-methods` entry cannot name it; the lint recognizes it by trait and by the type of
/// the expression instead.
pub(crate) const DYLINT_ONLY_PATHS: &[&str] = &["<reqwest::Client as Default>::default"];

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
