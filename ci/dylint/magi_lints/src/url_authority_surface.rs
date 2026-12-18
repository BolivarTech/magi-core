// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_url_authority_surface`: nothing printable that carries a provider URL leaves
//! `provider_url`.
//!
//! The lint is registered with an empty pass; its checks and their UI cases arrive with its
//! contract. Until then it emits nothing, which is what lets the `forbid` declaration in the
//! crate root name it without the driver reporting an unknown lint.

use rustc_lint::LateLintPass;

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects a crate-visible item of `provider_url` whose signature exposes a `reqwest` URL,
    /// request, response, client or error, or a string other than the redacted rendering and
    /// the diagnostic body.
    ///
    /// ### Why is this bad?
    ///
    /// Each of those values can print the URL with its credentials, so letting one out of the
    /// module undoes the structural redaction the module exists for.
    pub MAGI_URL_AUTHORITY_SURFACE,
    Deny,
    "a value that can print a provider URL escapes provider_url"
}

rustc_session::declare_lint_pass!(
    /// Late pass of `magi_url_authority_surface`. Stateless.
    UrlAuthoritySurface => [MAGI_URL_AUTHORITY_SURFACE]
);

impl<'tcx> LateLintPass<'tcx> for UrlAuthoritySurface {}
