// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_closed_variant_door`: the only `ProviderError` variant another crate can obtain from a
//! public function of `error` is `External`.
//!
//! For every function of the `error` module (`crate::ERROR_MODULE`) or a module nested in it, the
//! lint reads the body, closures included, and reports, when the function is a door:
//!
//! - each construction of a `ProviderError` variant other than `External` (a struct literal, a
//!   tuple-variant constructor or a unit variant);
//! - each direct call to another function of the module that builds one, itself or through
//!   further direct calls. Only direct calls transit: by path, or a method resolved statically. A
//!   function pointer, a closure bound to a variable or a `dyn Trait` call does not; that is a
//!   designed false negative, and the module has none of them.
//!
//! A construction produced by a macro is reported at the macro call, a macro of another crate
//! included: the compiler would drop a diagnostic placed inside it.
//!
//! A door is a function reachable from outside the crate: one declared `pub`, or any method of an
//! `impl Trait for ProviderError`, whatever the visibility of the trait. The second clause
//! over-approximates on purpose (a private trait may raise a false positive, never a false
//! negative). Impls marked `#[automatically_derived]` are not doors: the derived `clone` builds
//! every variant. An impl written by hand, or by any other macro, is.
//!
//! What lies outside `error` is not seen: a public function of another module that builds a
//! variant is left to the crate's public-surface review. A pattern (`Self::Http { .. } =>`)
//! destructures and is never a construction. If `ProviderError` does not resolve, this lint
//! checks nothing; `magi_classifier_catch_all` reports the missing enum.
//!
//! This takes over rule 8b of the retired text-scanning script.
//!
//! Complexity: linear in the bodies of the module, plus a worklist over its call edges that
//! visits each function and each edge once: O(functions of the module + calls).

use clippy_utils::diagnostics::span_lint;
use rustc_data_structures::fx::{FxHashMap, FxHashSet};
use rustc_hir::def::{CtorOf, DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_hir::{Expr, ExprKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_middle::hir::nested_filter;
use rustc_middle::ty::{TyCtxt, TypeckResults};
use rustc_span::Span;

use crate::{ERROR_MODULE, find_local_enum, local_path, report_span, segments, starts_with};

/// The enum whose variants this lint guards, inside `crate::ERROR_MODULE`.
const PROVIDER_ERROR: &str = "ProviderError";

/// The one variant a door may build.
const OPEN_VARIANT: &str = "External";

/// Message for each construction, or call to a constructing function, inside a door.
const MESSAGE: &str = "public door constructs a closed `ProviderError` variant";

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects a function of the `error` module reachable from outside the crate that builds a
    /// `ProviderError` variant other than `External`, directly or through a function of the
    /// module it calls.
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
    /// Late pass of `magi_closed_variant_door`. Stateless: the whole module is read when the
    /// crate is entered.
    ClosedVariantDoor => [MAGI_CLOSED_VARIANT_DOOR]
);

impl<'tcx> LateLintPass<'tcx> for ClosedVariantDoor {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        let mut enum_path = segments(ERROR_MODULE);
        enum_path.push(PROVIDER_ERROR);
        let Some(provider_error) = find_local_enum(cx, &enum_path) else {
            return;
        };
        let module = segments(ERROR_MODULE);
        let fns: FxHashSet<LocalDefId> = cx
            .tcx
            .hir_body_owners()
            .filter(|def_id| matches!(cx.tcx.def_kind(*def_id), DefKind::Fn | DefKind::AssocFn))
            .filter(|def_id| {
                let parent = cx.tcx.parent_module_from_def_id(*def_id).to_local_def_id();
                starts_with(&local_path(cx, parent), &module)
            })
            .collect();
        let bodies: FxHashMap<LocalDefId, BodyFacts> = fns
            .iter()
            .map(|def_id| (*def_id, read_body(cx.tcx, *def_id, provider_error, &fns)))
            .collect();
        let builders = constructing_functions(&bodies);
        let reported: Vec<Span> = bodies
            .iter()
            .filter(|(def_id, _)| is_door(cx.tcx, **def_id, provider_error))
            .flat_map(|(_, facts)| {
                facts.constructs.iter().copied().chain(
                    facts
                        .calls
                        .iter()
                        .filter(|(_, callee)| builders.contains(callee))
                        .map(|(span, _)| *span),
                )
            })
            .collect();
        let mut reported: Vec<Span> = reported.into_iter().map(report_span).collect();
        reported.sort_by_key(|span| span.lo());
        reported.dedup();
        for span in reported {
            span_lint(cx, MAGI_CLOSED_VARIANT_DOOR, span, MESSAGE);
        }
    }
}

/// What one function body does to `ProviderError`.
#[derive(Default)]
struct BodyFacts {
    /// Every construction of a closed variant.
    constructs: Vec<Span>,
    /// Every direct call to a function of the module, with its callee.
    calls: Vec<(Span, LocalDefId)>,
}

/// Reads the body of `def_id`, closures included.
fn read_body(
    tcx: TyCtxt<'_>,
    def_id: LocalDefId,
    provider_error: DefId,
    module_fns: &FxHashSet<LocalDefId>,
) -> BodyFacts {
    let mut reader = BodyReader {
        tcx,
        typeck: tcx.typeck(def_id),
        provider_error,
        module_fns,
        facts: BodyFacts::default(),
    };
    reader.visit_body(tcx.hir_body_owned_by(def_id));
    reader.facts
}

/// The functions of the module that build a closed variant, themselves or through direct calls.
/// A worklist over the reversed call edges: each function and each edge is visited once.
fn constructing_functions(bodies: &FxHashMap<LocalDefId, BodyFacts>) -> FxHashSet<LocalDefId> {
    let mut callers: FxHashMap<LocalDefId, Vec<LocalDefId>> = FxHashMap::default();
    for (caller, facts) in bodies {
        for (_, callee) in &facts.calls {
            callers.entry(*callee).or_default().push(*caller);
        }
    }
    let mut found: FxHashSet<LocalDefId> = bodies
        .iter()
        .filter(|(_, facts)| !facts.constructs.is_empty())
        .map(|(def_id, _)| *def_id)
        .collect();
    let mut pending: Vec<LocalDefId> = found.iter().copied().collect();
    while let Some(builder) = pending.pop() {
        for caller in callers.get(&builder).into_iter().flatten() {
            if found.insert(*caller) {
                pending.push(*caller);
            }
        }
    }
    found
}

/// True when `def_id` can be called from outside the crate: a method of a trait impl for
/// `ProviderError` that is not derived, or any function declared `pub`.
fn is_door(tcx: TyCtxt<'_>, def_id: LocalDefId, provider_error: DefId) -> bool {
    match tcx.trait_impl_of_assoc(def_id.to_def_id()) {
        Some(imp) => {
            !tcx.is_automatically_derived(imp)
                && tcx
                    .type_of(imp)
                    .instantiate_identity()
                    .skip_norm_wip()
                    .peel_refs()
                    .ty_adt_def()
                    .is_some_and(|adt| adt.did() == provider_error)
        }
        None => tcx.visibility(def_id).is_public(),
    }
}

/// Collects the facts of one body.
struct BodyReader<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    typeck: &'tcx TypeckResults<'tcx>,
    provider_error: DefId,
    module_fns: &'a FxHashSet<LocalDefId>,
    facts: BodyFacts,
}

impl BodyReader<'_, '_> {
    /// True when `variant` is a `ProviderError` variant other than the open one.
    fn is_closed_variant(&self, variant: DefId) -> bool {
        self.tcx.parent(variant) == self.provider_error
            && self.tcx.item_name(variant).as_str() != OPEN_VARIANT
    }

    /// The function of the module `def_id` names, if it is one.
    fn module_fn(&self, def_id: DefId) -> Option<LocalDefId> {
        def_id
            .as_local()
            .filter(|local| self.module_fns.contains(local))
    }
}

impl<'tcx> Visitor<'tcx> for BodyReader<'_, 'tcx> {
    type NestedFilter = nested_filter::OnlyBodies;

    fn maybe_tcx(&mut self) -> Self::MaybeTyCtxt {
        self.tcx
    }

    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        match expr.kind {
            ExprKind::Struct(qpath, ..) => {
                if let Res::Def(DefKind::Variant, variant) =
                    self.typeck.qpath_res(qpath, expr.hir_id)
                    && self.is_closed_variant(variant)
                {
                    self.facts.constructs.push(expr.span);
                }
            }
            ExprKind::Path(ref qpath) => {
                if let Res::Def(DefKind::Ctor(CtorOf::Variant, _), ctor) =
                    self.typeck.qpath_res(qpath, expr.hir_id)
                    && self.is_closed_variant(self.tcx.parent(ctor))
                {
                    self.facts.constructs.push(expr.span);
                }
            }
            ExprKind::Call(callee, _) => {
                if let ExprKind::Path(ref qpath) = callee.kind
                    && let Res::Def(DefKind::Fn | DefKind::AssocFn, def_id) =
                        self.typeck.qpath_res(qpath, callee.hir_id)
                    && let Some(local) = self.module_fn(def_id)
                {
                    self.facts.calls.push((expr.span, local));
                }
            }
            ExprKind::MethodCall(..) => {
                if let Some(def_id) = self.typeck.type_dependent_def_id(expr.hir_id)
                    && let Some(local) = self.module_fn(def_id)
                {
                    self.facts.calls.push((expr.span, local));
                }
            }
            _ => {}
        }
        intravisit::walk_expr(self, expr);
    }
}
