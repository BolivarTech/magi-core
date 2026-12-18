// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! `magi_single_allow_site`: the clippy safety net is switched off in one place only.
//!
//! The stable clippy configuration forbids the `reqwest` client constructors and error type
//! through `clippy::disallowed_methods` and `clippy::disallowed_types`, and `build_client` is the
//! one place that needs them. This lint reads every `allow` and `expect` attribute of the crate,
//! after macro expansion, and reports each one that:
//!
//! - names `clippy::disallowed_methods` or `clippy::disallowed_types` outside
//!   `providers::provider_url` (`crate::PROVIDER_URL_MODULE`) or a module nested in it;
//! - names one of them when more than one attribute of the crate names it (then every such
//!   attribute is reported, so the count goes back to one);
//! - names a group that contains them, anywhere (`NET_COVERING_GROUPS`).
//!
//! The old names clippy still honours through `renamed_and_removed_lints`
//! (`clippy::disallowed_method`, `clippy::disallowed_type`) count as the lints they were renamed to.
//!
//! A `cfg_attr` whose predicate mentions `dylint_lib` under a `not` is reported wherever it is, and
//! whatever it carries: it applies in the stable clippy run and vanishes from the Dylint run, so an
//! `allow` inside it would switch the net off where this lint cannot see it. After expansion the
//! compiler keeps only the predicate of a `cfg_attr`, not the attributes it carried, so the rule
//! reads the predicate. No attribute of the crate has a reason to hide from its own lints.
//!
//! Zero attributes is not reported: without its `allow`, `build_client` fails the clippy gate.
//!
//! Every form counts the same: an outer attribute, and an inner one (`#![allow(..)]`) at the head
//! of an inline module, of a module file or of the crate root. An inner attribute belongs to the
//! module it opens; an outer attribute on a `mod` item belongs to the module that declares it. A
//! `cfg_attr` counts when it applies in the compilation being linted, because the attributes are
//! read after expansion; one that does not apply there (`cfg_attr(test, ..)`, say) switches
//! nothing off in that compilation. An attribute that names both lints counts once for each and
//! gives one diagnostic.
//!
//! The diagnostics are emitted once the whole crate has been read, at the level of the crate
//! root, so a local `allow` of this lint cannot silence one.
//!
//! This is a lint of its own, with no rule of the retired text-scanning script behind it.
//!
//! Complexity: linear in the attributes of the crate; the final sort is O(n log n) in the
//! attributes that name the net, which are a handful.

use clippy_utils::diagnostics::span_lint;
use rustc_ast::attr::data_structures::CfgEntry;
use rustc_ast::{AttrId, AttrKind, AttrStyle, Attribute, Crate, Item, ItemKind, SyntheticAttr};
use rustc_data_structures::fx::FxHashMap;
use rustc_lint::{EarlyContext, EarlyLintPass};
use rustc_span::{Span, sym};

use crate::{PROVIDER_URL_MODULE, report_span, segments, starts_with};

/// The lint of the net that forbids the client constructors, and its name before clippy renamed it.
const NET_METHODS: &[&str] = &["clippy::disallowed_methods", "clippy::disallowed_method"];

/// The lint of the net that forbids `reqwest::Error`, and its name before clippy renamed it.
const NET_TYPES: &[&str] = &["clippy::disallowed_types", "clippy::disallowed_type"];

/// The `cfg` name Dylint sets in its own run, and only there.
const DYLINT_CFG: &str = "dylint_lib";

/// Lint groups that contain both net lints, so an `allow` of one switches the net off without
/// naming it: `clippy::style` is the group of both, `clippy::all` contains `style`, and
/// `warnings` covers everything `-D warnings` elevates.
const NET_COVERING_GROUPS: &[&str] = &["clippy::all", "clippy::style", "warnings"];

/// Message for every reported attribute.
const MESSAGE: &str = "the safety-net allow must appear once, in `providers::provider_url`";

rustc_session::declare_lint! {
    /// ### What it does
    ///
    /// Rejects every `allow`/`expect` of `clippy::disallowed_methods` or
    /// `clippy::disallowed_types` beyond the one of each in `providers::provider_url`, and every
    /// `allow`/`expect` of a lint group that contains them.
    ///
    /// ### Why is this bad?
    ///
    /// Each extra one switches off the safety net under the Dylint lints somewhere nobody looks.
    pub MAGI_SINGLE_ALLOW_SITE,
    Deny,
    "the clippy safety net is switched off outside its single site"
}

/// An `allow`/`expect` attribute that names the net or a group covering it.
struct Site {
    /// Where to report it: the attribute, or the `allow(..)` inside an applied `cfg_attr`.
    span: Span,
    /// True when it belongs to `providers::provider_url` or a module nested in it.
    inside: bool,
    /// True when it names `NET_METHODS`.
    methods: bool,
    /// True when it names `NET_TYPES`.
    types: bool,
    /// True when it names one of `NET_COVERING_GROUPS`.
    group: bool,
    /// True when it is a `cfg_attr` that applies only outside the Dylint run.
    hidden: bool,
}

impl Site {
    /// True when the attribute breaks the rule, given how many attributes of the crate name
    /// each net lint.
    fn is_reported(&self, methods_count: usize, types_count: usize) -> bool {
        self.group
            || self.hidden
            || ((self.methods || self.types) && !self.inside)
            || (self.methods && methods_count > 1)
            || (self.types && types_count > 1)
    }
}

/// Early pass of `magi_single_allow_site`.
///
/// Its state lives for one crate: the module path being read, the module each outer attribute of
/// a `mod` item belongs to, and the attributes collected so far.
#[derive(Default)]
pub(crate) struct SingleAllowSite {
    /// The path of the module whose items are being read, from the crate root.
    module: Vec<String>,
    /// For each outer attribute of a `mod` item, the module that declares the item.
    declared_in: FxHashMap<AttrId, Vec<String>>,
    /// Every attribute that names the net or a group covering it.
    sites: Vec<Site>,
}

rustc_session::impl_lint_pass!(SingleAllowSite => [MAGI_SINGLE_ALLOW_SITE]);

impl EarlyLintPass for SingleAllowSite {
    fn check_item(&mut self, _: &EarlyContext<'_>, item: &Item) {
        if let ItemKind::Mod(_, ident, _) = &item.kind {
            for attr in item.attrs.iter().filter(|a| a.style == AttrStyle::Outer) {
                self.declared_in.insert(attr.id, self.module.clone());
            }
            self.module.push(ident.name.to_string());
        }
    }

    fn check_item_post(&mut self, _: &EarlyContext<'_>, item: &Item) {
        if let ItemKind::Mod(..) = item.kind {
            self.module.pop();
        }
    }

    fn check_attribute(&mut self, _: &EarlyContext<'_>, attr: &Attribute) {
        if let AttrKind::Synthetic(synthetic) = &attr.kind
            && let SyntheticAttr::CfgAttrTrace(predicate) = &**synthetic
            && negates_dylint(predicate, false)
        {
            self.sites.push(Site {
                span: report_span(attr.span),
                inside: false,
                methods: false,
                types: false,
                group: false,
                hidden: true,
            });
            return;
        }
        if !(attr.has_name(sym::allow) || attr.has_name(sym::expect)) {
            return;
        }
        let names: Vec<String> = attr
            .meta_item_list()
            .unwrap_or_default()
            .iter()
            .filter_map(|inner| inner.meta_item())
            .map(|meta| {
                meta.path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.name.to_string())
                    .collect::<Vec<_>>()
                    .join("::")
            })
            .collect();
        let names_any = |wanted: &[&str]| names.iter().any(|n| wanted.contains(&n.as_str()));
        let site_methods = names_any(NET_METHODS);
        let site_types = names_any(NET_TYPES);
        let site_group = names_any(NET_COVERING_GROUPS);
        if !(site_methods || site_types || site_group) {
            return;
        }
        let module = self.declared_in.get(&attr.id).unwrap_or(&self.module);
        self.sites.push(Site {
            span: report_span(attr.span),
            inside: starts_with(module, &segments(PROVIDER_URL_MODULE)),
            methods: site_methods,
            types: site_types,
            group: site_group,
            hidden: false,
        });
    }

    fn check_crate_post(&mut self, cx: &EarlyContext<'_>, _: &Crate) {
        let methods_count = self.sites.iter().filter(|s| s.methods).count();
        let types_count = self.sites.iter().filter(|s| s.types).count();
        let mut reported: Vec<Span> = self
            .sites
            .iter()
            .filter(|site| site.is_reported(methods_count, types_count))
            .map(|site| site.span)
            .collect();
        reported.sort_by_key(|span| span.lo());
        for span in reported {
            span_lint(cx, MAGI_SINGLE_ALLOW_SITE, span, MESSAGE);
        }
        self.module.clear();
        self.declared_in.clear();
        self.sites.clear();
    }
}

/// True when `entry` mentions `DYLINT_CFG` under an odd number of `not`s, so it can hold outside
/// the Dylint run. `negated` says whether `entry` itself sits under an odd number of them.
///
/// Complexity: linear in the size of the predicate.
fn negates_dylint(entry: &CfgEntry, negated: bool) -> bool {
    match entry {
        CfgEntry::All(subs, _) | CfgEntry::Any(subs, _) => {
            subs.iter().any(|sub| negates_dylint(sub, negated))
        }
        CfgEntry::Not(sub, _) => negates_dylint(sub, !negated),
        CfgEntry::NameValue { name, .. } => negated && name.as_str() == DYLINT_CFG,
        CfgEntry::Bool(..) | CfgEntry::Version(..) => false,
    }
}
