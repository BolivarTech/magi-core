// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_client_constructor`: every HTTP client of magi-core comes from
//! `provider_url::build_client`.
//!
//! The analysis is syntactic and closed by default. Outside `build_client`, every call that
//! builds a client is reported. Inside it, exactly one shape is accepted: the first chain, in
//! source order, that starts at `reqwest::Client::builder()` and reaches `.build()` with
//! `.referer(false)` (a literal `false`) and `.redirect(..)` among its links. Anything after
//! `.build()` (`.map_err(..)`, `?`, a `let` binding) is allowed. Every other client call inside
//! `build_client` is reported, including a correct chain split over two statements: the lint does
//! not follow data flow, so the only valid shape is the one it can read whole. The argument of
//! `.redirect(..)` is not inspected; the redirect behavior is pinned by the crate's tests.
//!
//! Complexity: linear in the HIR of the crate. Each call expression is classified once; the body
//! of `build_client` is walked once more to find its accepted chain, and each chain is followed
//! back through its receivers, which is linear in the length of the chain.

use clippy_utils::diagnostics::span_lint;
use rustc_ast::LitKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, FnKind, Visitor};
use rustc_hir::{Body, Expr, ExprKind, FnDecl, HirId};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::{Span, sym};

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

/// The one function allowed to build a client, as its path inside the crate.
const BUILD_CLIENT: &[&str] = &["providers", "provider_url", "build_client"];

/// The path of the call that ends a builder chain. It is forbidden like the others, but it is
/// reported through the call that started its chain, so one chain gives one diagnostic.
const BUILD_PATH: &str = "reqwest::ClientBuilder::build";

/// The only call an accepted chain inside `build_client` may start from.
const BUILDER_PATH: &str = "reqwest::Client::builder";

/// The builder method that must receive the literal `false` in the accepted chain.
const REFERER_METHOD: &str = "referer";

/// The builder method that must appear in the accepted chain.
const REDIRECT_METHOD: &str = "redirect";

/// Message for a client built anywhere but `build_client`.
const OUTSIDE_MESSAGE: &str = "client built outside `providers::provider_url::build_client`";

/// Message for every other diagnostic inside `build_client`.
const INSIDE_MESSAGE: &str = "`build_client` must call `.referer(false)` and `.redirect(..)`";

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

/// Late pass of `magi_client_constructor`.
///
/// Its only state is the start of the accepted chain of the `build_client` being linted, found
/// when the pass enters that function and read by the call checks of its body.
#[derive(Default)]
pub(crate) struct ClientConstructor {
    /// The `builder()` call that starts the accepted chain of `build_client`, if it has one.
    accepted_head: Option<HirId>,
}

rustc_session::impl_lint_pass!(ClientConstructor => [MAGI_CLIENT_CONSTRUCTOR]);

/// What a call expression does to a client.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClientCall {
    /// Starts a client or a builder: every forbidden path but `build`, and the `Default` form.
    Head,
    /// `ClientBuilder::build`, the end of a builder chain.
    Build,
}

impl<'tcx> LateLintPass<'tcx> for ClientConstructor {
    fn check_fn(
        &mut self,
        cx: &LateContext<'tcx>,
        kind: FnKind<'tcx>,
        _: &'tcx FnDecl<'tcx>,
        body: &'tcx Body<'tcx>,
        _: Span,
        def_id: LocalDefId,
    ) {
        if matches!(kind, FnKind::Closure) || !is_build_client(cx, def_id) {
            return;
        }
        self.accepted_head = first_accepted_chain(cx, body);
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        let Some(call) = classify(cx, expr) else {
            return;
        };
        let owner = cx.tcx.hir_get_parent_item(expr.hir_id).def_id;
        let inside = is_build_client(cx, owner);
        let report = match (call, inside) {
            // Inside, the head of the accepted chain is the one exempt call.
            (ClientCall::Head, true) => self.accepted_head != Some(expr.hir_id),
            // Outside, every head is reported.
            (ClientCall::Head, false) => true,
            // Inside, a `build()` belongs to a chain whose head is judged already, or to a split
            // chain whose `let` is reported.
            (ClientCall::Build, true) => false,
            // Outside, a `build()` whose chain starts at a reported head adds nothing; one on a
            // builder from anywhere else (a parameter, `Default`) is the only trace left.
            (ClientCall::Build, false) => !chain_reaches_head(cx, expr),
        };
        if report {
            let message = if inside {
                INSIDE_MESSAGE
            } else {
                OUTSIDE_MESSAGE
            };
            span_lint(cx, MAGI_CLIENT_CONSTRUCTOR, expr.span, message);
        }
    }
}

/// True when `def_id` is `providers::provider_url::build_client` of the crate being linted.
fn is_build_client(cx: &LateContext<'_>, def_id: LocalDefId) -> bool {
    local_path(cx, def_id) == BUILD_CLIENT
}

/// The named segments of a local item's path inside its crate (`impl` blocks have no name and
/// are skipped).
pub(crate) fn local_path(cx: &LateContext<'_>, def_id: LocalDefId) -> Vec<String> {
    cx.tcx
        .def_path(def_id.to_def_id())
        .data
        .iter()
        .filter_map(|segment| segment.data.get_opt_name())
        .map(|name| name.to_string())
        .collect()
}

/// Classifies a call expression by the client it builds, or `None` when it builds none.
fn classify(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<ClientCall> {
    let callee = callee(cx, expr)?;
    let path = cx.tcx.def_path_str(callee);
    if path == BUILD_PATH {
        return Some(ClientCall::Build);
    }
    if FORBIDDEN_PATHS.contains(&path.as_str()) {
        return Some(ClientCall::Head);
    }
    let rendered = default_form(cx, expr, callee)?;
    DYLINT_ONLY_PATHS
        .contains(&rendered.as_str())
        .then_some(ClientCall::Head)
}

/// The function a call or method call resolves to.
fn callee(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<DefId> {
    match expr.kind {
        ExprKind::Call(..) | ExprKind::MethodCall(..) => clippy_utils::fn_def_id(cx, expr),
        _ => None,
    }
}

/// For a call to `Default::default`, the form `<Type as Default>::default` with the type of the
/// expression; `None` for any other callee or a type that is not an ADT.
fn default_form(cx: &LateContext<'_>, expr: &Expr<'_>, callee: DefId) -> Option<String> {
    let default_trait = cx.tcx.get_diagnostic_item(sym::Default)?;
    let trait_of_callee = cx.tcx.trait_of_assoc(callee).or_else(|| {
        cx.tcx
            .trait_impl_of_assoc(callee)
            .map(|imp| cx.tcx.impl_trait_id(imp))
    })?;
    if trait_of_callee != default_trait {
        return None;
    }
    let adt = cx.typeck_results().expr_ty(expr).ty_adt_def()?;
    Some(format!(
        "<{} as Default>::default",
        cx.tcx.def_path_str(adt.did())
    ))
}

/// The expression a method chain starts from: `expr` itself when it is not a method call,
/// otherwise the receiver of its innermost method call.
fn chain_base<'a, 'tcx>(mut expr: &'a Expr<'tcx>) -> &'a Expr<'tcx> {
    while let ExprKind::MethodCall(_, receiver, _, _) = expr.kind {
        expr = receiver;
    }
    expr
}

/// True when the chain ending at the `build()` call `build` starts at a client head.
fn chain_reaches_head(cx: &LateContext<'_>, build: &Expr<'_>) -> bool {
    let ExprKind::MethodCall(_, receiver, _, _) = build.kind else {
        return false;
    };
    classify(cx, chain_base(receiver)) == Some(ClientCall::Head)
}

/// The head of the chain ending at `build` when that chain is well formed: it starts at
/// `reqwest::Client::builder()` and has `.referer(false)` and `.redirect(..)` among its links.
fn accepted_head(cx: &LateContext<'_>, build: &Expr<'_>) -> Option<HirId> {
    let ExprKind::MethodCall(_, mut link, _, _) = build.kind else {
        return None;
    };
    let (mut referer_false, mut redirect) = (false, false);
    while let ExprKind::MethodCall(segment, receiver, args, _) = link.kind {
        let name = segment.ident.name.as_str();
        if name == REFERER_METHOD && matches!(args, [arg] if is_literal_false(arg)) {
            referer_false = true;
        }
        if name == REDIRECT_METHOD {
            redirect = true;
        }
        link = receiver;
    }
    let starts_at_builder =
        callee(cx, link).is_some_and(|c| cx.tcx.def_path_str(c) == BUILDER_PATH);
    (starts_at_builder && referer_false && redirect).then_some(link.hir_id)
}

/// True for the literal `false`.
fn is_literal_false(expr: &Expr<'_>) -> bool {
    matches!(expr.kind, ExprKind::Lit(lit) if matches!(lit.node, LitKind::Bool(false)))
}

/// The head of the first well-formed chain of `body`, in source order.
fn first_accepted_chain<'tcx>(cx: &LateContext<'tcx>, body: &'tcx Body<'tcx>) -> Option<HirId> {
    let mut finder = BuildCalls {
        cx,
        found: Vec::new(),
    };
    finder.visit_body(body);
    finder.found.sort_by_key(|(span, _)| span.lo());
    finder.found.iter().find_map(|(_, build)| {
        let expr = cx.tcx.hir_expect_expr(*build);
        accepted_head(cx, expr)
    })
}

/// Collects every `build()` call of a body with its span.
struct BuildCalls<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    found: Vec<(Span, HirId)>,
}

impl<'tcx> Visitor<'tcx> for BuildCalls<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx Expr<'tcx>) {
        if classify(self.cx, expr) == Some(ClientCall::Build) {
            self.found.push((expr.span, expr.hir_id));
        }
        intravisit::walk_expr(self, expr);
    }
}
