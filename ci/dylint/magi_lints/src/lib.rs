// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! # magi_lints — the Dylint layer of magi-core's redaction guard
//!
//! Maintenance note for whoever touches this library or its pins.
//!
//! ## What each lint replaces
//!
//! These lints take over rules of the text-scanning script `ci/check_redaction.sh`, which is
//! being retired rule by rule as each lint proves it catches the defect:
//!
//! - `magi_client_constructor`: rules 7 (one client constructor, with `.referer(false)`) and
//!   2c (the CLI provider names no HTTP client).
//! - `magi_url_authority_surface`: rules 2 and 2b (what `provider_url` may hand out) and the
//!   field leg of rule 1 (no `reqwest` type reachable through a field of that module).
//!
//! ## Pins, and how to move them
//!
//! The nightly lives in `ci/nightly-toolchain` and the `cargo-dylint`/`dylint-link` version in
//! `ci/dylint-version`; those two files are the only declarations (`rust-toolchain.toml` here
//! must match the first, and `ci/run_dylint.sh` refuses to run when it does not). Provision both
//! with `sh ci/run_dylint.sh --install`. The first run builds the lint driver and clones
//! rust-clippy for `clippy_utils`: about 23 minutes cold, measured; later runs take seconds.
//!
//! A pin does not break on its own: rustup keeps serving a dated nightly and the `clippy_utils`
//! revision stays in rust-clippy's history. The cost appears when someone moves the pin on
//! purpose, and it is not only a commit to those two files: if the new nightly moved
//! `clippy_utils` or the rustc internals these lints use, the lints have to be ported. There is
//! no bypass. Meanwhile the stable clippy configuration keeps watching what it can express,
//! without depending on these lints.
//!
//! ## A contract that is narrower than the code it guards
//!
//! `magi_client_constructor` accepts, inside `build_client`, a single builder chain that ends in
//! `.build()`, and rejects every split or conditional form even when it is correct. A new
//! legitimate need there (a configurable proxy, say) changes the lint's contract and its
//! accepted case, not only the function.
//!
//! ## History
//!
//! The script is recovered from history with
//! `git log --diff-filter=D -- ci/check_redaction.sh` once it has been deleted.
#![feature(rustc_private)]
#![warn(unused_extern_crates)]

extern crate rustc_lint;
extern crate rustc_session;

mod client_constructor;
mod url_authority_surface;

dylint_linting::dylint_library!();

/// Registers every lint of this library and its late pass with the compiler session.
///
/// Called once by the Dylint driver when it loads the library.
///
/// # Parameters
///
/// - `sess`: the compiler session, used to load this library's Dylint configuration.
/// - `lint_store`: the store the lints and passes are registered in.
#[unsafe(no_mangle)]
pub fn register_lints(sess: &rustc_session::Session, lint_store: &mut rustc_lint::LintStore) {
    dylint_linting::init_config(sess);
    lint_store.register_lints(&[
        client_constructor::MAGI_CLIENT_CONSTRUCTOR,
        url_authority_surface::MAGI_URL_AUTHORITY_SURFACE,
    ]);
    lint_store.register_late_lint_pass(Box::new(|_| {
        Box::new(client_constructor::ClientConstructor)
    }));
    lint_store.register_late_lint_pass(Box::new(|_| {
        Box::new(url_authority_surface::UrlAuthoritySurface)
    }));
}
