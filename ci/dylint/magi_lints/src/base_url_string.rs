// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! `magi_base_url_string`: no provider keeps its URL as a plain `String`.
//!
//! A field named `base_url` whose type is exactly `String` (type aliases resolved) is reported
//! when it belongs to a struct or to an enum variant declared in `providers`
//! (`crate::PROVIDERS_MODULE`) or a module nested in it, except inside `providers::provider_url`
//! (`crate::PROVIDER_URL_MODULE`), the one module that owns the URL. A provider keeps the URL as
//! the authority type instead, which renders only its redacted form.
//!
//! This takes over rule 6 of the retired text-scanning script.
//!
//! Complexity: constant per field definition; linear in the fields of the crate.

use clippy_utils::diagnostics::span_lint;
use rustc_hir::FieldDef;
use rustc_hir::attrs::lang_items::LangItem;
use rustc_lint::{LateContext, LateLintPass};

use crate::{
    PROVIDER_URL_MODULE, PROVIDERS_MODULE, local_path, report_span, segments, starts_with,
};

/// The field name this lint watches.
const FIELD_NAME: &str = "base_url";

/// Message for a `base_url` stored as text.
const MESSAGE: &str = "`base_url` stored as `String` outside `provider_url`";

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

impl<'tcx> LateLintPass<'tcx> for BaseUrlString {
    fn check_field_def(&mut self, cx: &LateContext<'tcx>, field: &'tcx FieldDef<'tcx>) {
        if field.ident.name.as_str() != FIELD_NAME {
            return;
        }
        let module = local_path(
            cx,
            cx.tcx
                .parent_module_from_def_id(field.def_id)
                .to_local_def_id(),
        );
        if !starts_with(&module, &segments(PROVIDERS_MODULE))
            || starts_with(&module, &segments(PROVIDER_URL_MODULE))
        {
            return;
        }
        let ty = cx
            .tcx
            .type_of(field.def_id)
            .instantiate_identity()
            .skip_norm_wip();
        if ty
            .ty_adt_def()
            .is_some_and(|adt| cx.tcx.is_lang_item(adt.did(), LangItem::String))
        {
            span_lint(cx, MAGI_BASE_URL_STRING, report_span(field.span), MESSAGE);
        }
    }
}
