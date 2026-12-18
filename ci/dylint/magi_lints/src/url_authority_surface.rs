// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_url_authority_surface`: no `reqwest` value that can print a provider URL, and no bare
//! text other than the redacted rendering and the diagnostic body, leaves `provider_url` through
//! the signature of a function or the type of a field.
//!
//! Inside `providers::provider_url` (`crate::PROVIDER_URL_MODULE`, and any module nested in it), for every item visible
//! outside that module (`pub(crate)`, `pub(super)`, or a `pub(in ..)` that names `providers` or a wider module):
//!
//! - a function whose declared output mentions a URL-carrying `reqwest` type is reported;
//! - a function whose declared output is exactly `String`, `&str` or `&'_ str` is reported,
//!   unless it is the inherent `redacted` of `ProviderUrl` or the inherent
//!   `read_diagnostic_body` of `ProviderResponse` (the exemption is per method, compared by the
//!   type the `impl` is for, so a `redacted` on any other type is reported);
//! - a field whose type mentions a URL-carrying `reqwest` type is reported.
//!
//! "Mentions" is semantic: the type read is the resolved one (type aliases already expanded),
//! walked through generic arguments, references, tuples and slices, and, for an opaque type
//! (`impl Trait`, or the future of an `async fn`), through the types its bounds project
//! (`impl Future<Output = reqwest::Url>`), and into the fields of every struct, enum or union of
//! the crate declared outside the module (a struct declared inside it is not entered: the field
//! clause watches only the fields of it that are visible outside the module, and a private field
//! is how the module keeps the URL to itself). Text wrapped in another type (`Result<String, _>`, `Option<String>`,
//! `Vec<String>`) is not text for this lint.
//!
//! What the lint does not see, so that nobody reads it as a proof that nothing escapes: text
//! wrapped in another type; a struct, enum or union from another crate (the field walk enters only
//! types of the linted crate, so a foreign type that holds a URL-carrying value in a field is not
//! seen); a type-erased output (`Box<dyn Display>`); an output that is a generic
//! parameter; a type alias or a `static` handed out by the module. Outside `provider_url` none of
//! these can hold the URL unless the module hands it out, and inside it the URL is at hand: what
//! the module returns is decided by reviewing the module itself, the one owner of the URL, not by
//! this lint. The rule it replaced read exact text and named types, and no more.
//!
//! Complexity: linear in the items of the module and in the size of each signature; an opaque
//! type is visited at most once per signature.

use clippy_utils::diagnostics::span_lint;
use rustc_data_structures::fx::FxHashSet;
use rustc_hir::attrs::lang_items::LangItem;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::{FieldDef, ImplItem, ImplItemKind, Item, ItemKind, TraitItem, TraitItemKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::ty::{self, AliasTy, GenericArgKind, Ty, Unnormalized};
use rustc_span::Span;

use crate::{PROVIDER_URL_MODULE, local_path, segments, starts_with};

/// `reqwest` types whose value can print a URL. `crate::FORBIDDEN_TYPES` is added to these.
const URL_CARRYING_TYPES: &[&str] = &[
    "reqwest::Url",
    "reqwest::Request",
    "reqwest::RequestBuilder",
    "reqwest::Response",
    "reqwest::Client",
];

/// The two methods allowed to return text, as (type the `impl` is for, inside
/// `PROVIDER_URL_MODULE`; method name).
const TEXT_EXEMPT_METHODS: &[(&str, &str)] = &[
    ("ProviderUrl", "redacted"),
    ("ProviderResponse", "read_diagnostic_body"),
];

/// Message for a signature or field that mentions a URL-carrying type.
const TYPE_MESSAGE: &str = "`provider_url` exposes a URL-carrying type";

/// Message for a function that returns text and is not one of the exempt methods.
const TEXT_MESSAGE: &str =
    "`provider_url` returns text other than `redacted` or `read_diagnostic_body`";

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

impl<'tcx> LateLintPass<'tcx> for UrlAuthoritySurface {
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx Item<'tcx>) {
        if let ItemKind::Fn { .. } = item.kind {
            check_function(cx, item.owner_id.def_id);
        }
    }

    fn check_impl_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx ImplItem<'tcx>) {
        if let ImplItemKind::Fn(..) = item.kind {
            check_function(cx, item.owner_id.def_id);
        }
    }

    fn check_trait_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx TraitItem<'tcx>) {
        if let TraitItemKind::Fn(..) = item.kind {
            check_function(cx, item.owner_id.def_id);
        }
    }

    fn check_field_def(&mut self, cx: &LateContext<'tcx>, field: &'tcx FieldDef<'tcx>) {
        if !is_watched(cx, field.def_id) {
            return;
        }
        let ty = cx
            .tcx
            .type_of(field.def_id)
            .instantiate_identity()
            .skip_norm_wip();
        if mentions_url_type(cx, ty) {
            emit(cx, field.span, TYPE_MESSAGE);
        }
    }
}

/// Applies the type and text clauses to the function `def_id`.
fn check_function(cx: &LateContext<'_>, def_id: LocalDefId) {
    if !is_watched(cx, def_id) {
        return;
    }
    let output = cx
        .tcx
        .fn_sig(def_id)
        .instantiate_identity()
        .skip_norm_wip()
        .skip_binder()
        .output();
    let span = cx.tcx.def_span(def_id);
    if mentions_url_type(cx, output) {
        emit(cx, span, TYPE_MESSAGE);
    } else if declared_outputs(cx, output)
        .into_iter()
        .any(|ty| is_text(cx, ty))
        && !is_text_exempt(cx, def_id)
    {
        emit(cx, span, TEXT_MESSAGE);
    }
}

/// True when `def_id` lives in the watched module (or a module nested in it) and is visible
/// outside it: from the module that declares `provider_url`. `pub(crate)`, `pub(super)` and
/// `pub(in ..)` naming that module or a wider one all count; a private item, or one restricted to
/// `provider_url` or deeper, does not.
///
/// Complexity: linear in the nesting depth of the item's module.
fn is_watched(cx: &LateContext<'_>, def_id: LocalDefId) -> bool {
    let watched = segments(PROVIDER_URL_MODULE);
    let mut module = cx.tcx.parent_module_from_def_id(def_id).to_local_def_id();
    let mut path = local_path(cx, module);
    if !starts_with(&path, &watched) {
        return false;
    }
    while path.len() > watched.len() {
        module = cx.tcx.parent_module_from_def_id(module).to_local_def_id();
        path = local_path(cx, module);
    }
    let outside = cx.tcx.parent_module_from_def_id(module);
    cx.tcx
        .visibility(def_id)
        .is_accessible_from(outside.to_def_id(), cx.tcx)
}

/// True when `ty` mentions a URL-carrying type anywhere a value of it could reach.
fn mentions_url_type<'tcx>(cx: &LateContext<'tcx>, ty: Ty<'tcx>) -> bool {
    mentions_url_type_inner(cx, ty, &mut FxHashSet::default())
}

fn mentions_url_type_inner<'tcx>(
    cx: &LateContext<'tcx>,
    ty: Ty<'tcx>,
    seen: &mut FxHashSet<DefId>,
) -> bool {
    ty.walk().any(|arg| {
        let GenericArgKind::Type(inner) = arg.kind() else {
            return false;
        };
        if is_url_carrying(cx, inner) {
            return true;
        }
        opaque_projections(cx, inner, seen)
            .into_iter()
            .chain(outside_fields(cx, inner, seen))
            .any(|projected| mentions_url_type_inner(cx, projected, seen))
    })
}

/// For a struct, enum or union of the linted crate declared outside `provider_url` and seen for
/// the first time, the types of all its fields; empty otherwise. A type declared inside the
/// module is not entered: the field clause already watches its fields, and a private field there
/// is how the module keeps the URL to itself.
fn outside_fields<'tcx>(
    cx: &LateContext<'tcx>,
    ty: Ty<'tcx>,
    seen: &mut FxHashSet<DefId>,
) -> Vec<Ty<'tcx>> {
    let ty::Adt(adt, args) = *ty.kind() else {
        return Vec::new();
    };
    let Some(local) = adt.did().as_local() else {
        return Vec::new();
    };
    if starts_with(&local_path(cx, local), &segments(PROVIDER_URL_MODULE))
        || !seen.insert(adt.did())
    {
        return Vec::new();
    }
    adt.all_fields()
        .map(|field| field.ty(cx.tcx, args).skip_norm_wip())
        .collect()
}

/// True when `ty` is one of the URL-carrying `reqwest` types.
fn is_url_carrying(cx: &LateContext<'_>, ty: Ty<'_>) -> bool {
    let Some(adt) = ty.ty_adt_def() else {
        return false;
    };
    let path = cx.tcx.def_path_str(adt.did());
    URL_CARRYING_TYPES
        .iter()
        .chain(crate::FORBIDDEN_TYPES)
        .any(|forbidden| *forbidden == path)
}

/// For an opaque type seen for the first time, the types its bounds project (the `Output` of
/// `impl Future<Output = T>`) and the generic arguments of its trait bounds; empty otherwise.
fn opaque_projections<'tcx>(
    cx: &LateContext<'tcx>,
    ty: Ty<'tcx>,
    seen: &mut FxHashSet<DefId>,
) -> Vec<Ty<'tcx>> {
    let ty::Alias(
        _,
        AliasTy {
            kind: ty::Opaque { def_id },
            ..
        },
    ) = *ty.kind()
    else {
        return Vec::new();
    };
    if !seen.insert(def_id) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (clause, _) in cx
        .tcx
        .explicit_item_self_bounds(def_id)
        .iter_identity_copied()
        .map(Unnormalized::skip_norm_wip)
    {
        match clause.kind().skip_binder() {
            ty::ClauseKind::Projection(projection) => {
                if let ty::TermKind::Ty(projected) = projection.term.kind() {
                    found.push(projected);
                }
            }
            ty::ClauseKind::Trait(predicate) => {
                found.extend(predicate.trait_ref.args.types().skip(1));
            }
            _ => {}
        }
    }
    found
}

/// The declared output of a signature: the type itself, or for an opaque type the types its
/// bounds project (the `Output` of a future).
fn declared_outputs<'tcx>(cx: &LateContext<'tcx>, output: Ty<'tcx>) -> Vec<Ty<'tcx>> {
    let ty::Alias(
        _,
        AliasTy {
            kind: ty::Opaque { def_id },
            ..
        },
    ) = *output.kind()
    else {
        return vec![output];
    };
    cx.tcx
        .explicit_item_self_bounds(def_id)
        .iter_identity_copied()
        .map(Unnormalized::skip_norm_wip)
        .filter_map(|(clause, _)| match clause.kind().skip_binder() {
            ty::ClauseKind::Projection(projection) => match projection.term.kind() {
                ty::TermKind::Ty(projected) => Some(projected),
                ty::TermKind::Const(_) => None,
            },
            _ => None,
        })
        .collect()
}

/// True for exactly `String`, `&str` or `&'_ str`.
fn is_text(cx: &LateContext<'_>, ty: Ty<'_>) -> bool {
    match ty.kind() {
        ty::Ref(_, inner, _) => inner.is_str(),
        ty::Adt(adt, _) => cx.tcx.is_lang_item(adt.did(), LangItem::String),
        _ => false,
    }
}

/// True when `def_id` is one of the methods allowed to return text: an inherent method with the
/// exempt name on the exempt type.
fn is_text_exempt(cx: &LateContext<'_>, def_id: LocalDefId) -> bool {
    let tcx = cx.tcx;
    let Some(imp) = tcx.inherent_impl_of_assoc(def_id.to_def_id()) else {
        return false;
    };
    let self_ty = tcx.type_of(imp).instantiate_identity().skip_norm_wip();
    let Some(adt) = self_ty.ty_adt_def() else {
        return false;
    };
    let Some(local) = adt.did().as_local() else {
        return false;
    };
    let type_path = local_path(cx, local);
    let Some((type_name, module)) = type_path.split_last() else {
        return false;
    };
    if module != segments(PROVIDER_URL_MODULE).as_slice() {
        return false;
    }
    let name = tcx.item_name(def_id.to_def_id());
    TEXT_EXEMPT_METHODS
        .iter()
        .any(|(ty, method)| type_name == ty && name.as_str() == *method)
}

/// Emits the lint with `message` at `span`.
fn emit(cx: &LateContext<'_>, span: Span, message: &'static str) {
    span_lint(cx, MAGI_URL_AUTHORITY_SURFACE, span, message);
}
