// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_classifier_catch_all`: no wildcard pattern hides the variants of a watched enum.
//!
//! The watched enums are listed in `WATCHED`, by their path inside the crate being linted. Two
//! shapes are reported:
//!
//! - an arm of a `match` whose whole pattern is `_` or a binding without a sub-pattern
//!   (`other =>`), when the type it matches, references removed, is a watched enum;
//! - a `_` at any depth of a pattern (inside `Ok(..)`, `Err(..)`, `Some(..)`, tuples, structs and
//!   tuple variants) whose type, references removed, is a watched enum. The patterns read are
//!   closed: the arms of a `match`, `let` statements, and `if let` / `while let` conditions.
//!
//! Not reported, by design: a named binding nested in a pattern (`Err(e)`, `Err(ref e)`), the rest
//! `..` of a struct or tuple, a `_` of any other type (`Err(_)` over a timeout error), and a `_` in
//! a function or closure parameter or in the pattern of a `for` loop. In those last three nothing
//! is classified: the value is discarded whole. A `for` loop lowers to a `match`, which this lint
//! skips by its origin.
//!
//! A `match` produced by a macro counts like any other, a macro of another crate included:
//! `matches!(err, ProviderError::A)` expands to a `match` with `_ => false` and is reported. The
//! diagnostic is placed at the macro call, because the compiler drops a diagnostic whose span lies
//! inside a macro of another crate. A production classifier writes an exhaustive `match` instead.
//!
//! If a path of `WATCHED` resolves to no enum of the crate, the lint reports it once on the crate:
//! a rename or a move would otherwise leave it watching nothing, in silence.
//!
//! This takes over rule 5 of the retired text-scanning script.
//!
//! Complexity: linear in the size of the patterns of the crate. The watched enums are resolved
//! once per crate, in time linear in its free items.

use clippy_utils::diagnostics::span_lint;
use rustc_hir::def_id::DefId;
use rustc_hir::{CRATE_HIR_ID, Expr, ExprKind, LetStmt, LocalSource, MatchSource, Pat, PatKind};
use rustc_lint::{LateContext, LateLintPass};
use rustc_span::Span;

use crate::{find_local_enum, segments};

/// The enums whose variants a classifier must name one by one, as paths relative to the root of
/// the crate being linted. A new variant of either carries a consequence someone has to decide.
pub(crate) const WATCHED: &[&str] = &["error::ProviderError", "orchestrator::ModelOutcome"];

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects a wildcard pattern whose type is one of the watched enums of magi-core.
    ///
    /// ### Why is this bad?
    ///
    /// A wildcard gives every variant added later the same treatment, with no compiler error to
    /// make anyone decide it.
    pub MAGI_CLASSIFIER_CATCH_ALL,
    Deny,
    "a wildcard pattern hides the variants of a watched enum"
}

/// Late pass of `magi_classifier_catch_all`.
///
/// Its state is the resolved watched enums of the crate being linted, found once when the crate
/// is entered.
#[derive(Default)]
pub(crate) struct ClassifierCatchAll {
    /// Each resolved watched enum with the name the diagnostic shows.
    watched: Vec<(DefId, String)>,
}

rustc_session::impl_lint_pass!(ClassifierCatchAll => [MAGI_CLASSIFIER_CATCH_ALL]);

impl<'tcx> LateLintPass<'tcx> for ClassifierCatchAll {
    fn check_crate(&mut self, cx: &LateContext<'tcx>) {
        self.watched.clear();
        for path in WATCHED {
            let wanted = segments(path);
            match find_local_enum(cx, &wanted) {
                Some(def_id) => {
                    let name = wanted.last().copied().unwrap_or(path).to_owned();
                    self.watched.push((def_id, name));
                }
                None => span_lint(
                    cx,
                    MAGI_CLASSIFIER_CATCH_ALL,
                    cx.tcx.hir_span(CRATE_HIR_ID).shrink_to_lo(),
                    format!("watched enum not found: {path}"),
                ),
            }
        }
    }

    fn check_expr(&mut self, cx: &LateContext<'tcx>, expr: &'tcx Expr<'tcx>) {
        match expr.kind {
            ExprKind::Match(_, arms, source) if source != MatchSource::ForLoopDesugar => {
                for arm in arms {
                    self.check_arm_binding(cx, arm.pat);
                    self.check_wildcards(cx, arm.pat);
                }
            }
            ExprKind::Let(let_expr) => self.check_wildcards(cx, let_expr.pat),
            _ => {}
        }
    }

    fn check_local(&mut self, cx: &LateContext<'tcx>, local: &'tcx LetStmt<'tcx>) {
        if matches!(local.source, LocalSource::Normal) {
            self.check_wildcards(cx, local.pat);
        }
    }
}

impl ClassifierCatchAll {
    /// Reports an arm whose whole pattern is a binding without a sub-pattern over a watched enum.
    fn check_arm_binding(&self, cx: &LateContext<'_>, pat: &Pat<'_>) {
        if let PatKind::Binding(_, _, _, None) = pat.kind
            && let Some(name) = self.watched_name(cx, pat)
        {
            emit(cx, pat.span, name);
        }
    }

    /// Reports every `_` of `pat`, at any depth, whose type is a watched enum.
    fn check_wildcards(&self, cx: &LateContext<'_>, pat: &Pat<'_>) {
        pat.walk_always(|p| {
            if let PatKind::Wild = p.kind
                && let Some(name) = self.watched_name(cx, p)
            {
                emit(cx, p.span, name);
            }
        });
    }

    /// The name of the watched enum `pat` matches, references removed; `None` for any other type.
    fn watched_name(&self, cx: &LateContext<'_>, pat: &Pat<'_>) -> Option<&str> {
        let adt = cx.typeck_results().pat_ty(pat).peel_refs().ty_adt_def()?;
        self.watched
            .iter()
            .find(|(def_id, _)| *def_id == adt.did())
            .map(|(_, name)| name.as_str())
    }
}

/// Emits the wildcard diagnostic for the enum `name`, at the macro call when `span` comes from an
/// expansion.
fn emit(cx: &LateContext<'_>, span: Span, name: &str) {
    let span = if span.from_expansion() {
        span.source_callsite()
    } else {
        span
    };
    span_lint(
        cx,
        MAGI_CLASSIFIER_CATCH_ALL,
        span,
        format!("wildcard pattern over watched enum `{name}` hides its variants"),
    );
}
