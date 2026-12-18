// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! # magi_lints — the Dylint layer of magi-core's redaction guard
//!
//! Maintenance note for whoever touches this library or its pins.
//!
//! ## What each lint replaces
//!
//! These lints took over the rules of the text-scanning script `ci/check_redaction.sh`, retired
//! rule by rule as each lint proved it catches the defect and now deleted:
//!
//! - `magi_client_constructor`: rules 7 (one client constructor, with `.referer(false)`) and
//!   2c (the CLI provider names no HTTP client).
//! - `magi_url_authority_surface`: rules 2 and 2b (what `provider_url` may hand out) and the
//!   field leg of rule 1 (no `reqwest` type reachable through a field of that module).
//! - `magi_base_url_string`: rule 6 (no provider stores `base_url` as a `String`).
//! - `magi_classifier_catch_all`: rule 5 (no wildcard hides the variants of `ProviderError` or
//!   `ModelOutcome`), widened from the outcome matches of the orchestrator to every pattern of
//!   the crate.
//! - `magi_single_allow_site`: no rule of the script; it keeps the clippy safety net switched off
//!   in `providers::provider_url` only.
//! - `magi_closed_variant_door`: rule 8b (`error` builds no closed `ProviderError` variant in a
//!   public function).
//!
//! The other rules went to other layers, which this library does not run:
//!
//! - rule 1 (no `reqwest::Error` text in a provider) and 1c (no `impl From<reqwest::Error>`, so `?`
//!   cannot convert one): the stable clippy configuration forbids the type outside its single
//!   `allow` in `providers::provider_url`, which `magi_single_allow_site` keeps single;
//! - rule 1d (transport errors built from client text): the opaque client type, which hands no
//!   `reqwest::Error` to a provider;
//! - rules 3 and 4 (one `redacted`, no derived `Debug`/`Serialize` on the URL types): the compiler
//!   and magi-core's own tests;
//! - rule 8a (each `ProviderError` variant stays `#[non_exhaustive]`): `compile_fail` doctests.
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
//! `git log --diff-filter=D -- ci/check_redaction.sh`.
#![feature(rustc_private)]
#![warn(unused_extern_crates)]

extern crate rustc_ast;
extern crate rustc_data_structures;
extern crate rustc_hir;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_parse;
extern crate rustc_session;
extern crate rustc_span;

mod base_url_string;
mod classifier_catch_all;
mod client_constructor;
mod closed_variant_door;
mod single_allow_site;
mod url_authority_surface;

dylint_linting::dylint_library!();

/// Module paths, relative to the linted crate's root, that the lints anchor on: `error`
/// (`magi_closed_variant_door`, and a `WATCHED` parent of `magi_classifier_catch_all`), `orchestrator` (the other
/// `WATCHED` parent of `magi_classifier_catch_all`), `providers` (`magi_base_url_string`) and
/// `providers::provider_url` (`build_client` for `magi_client_constructor`, `magi_url_authority_surface`,
/// `magi_single_allow_site`). Every lint reads its module path from here and from nowhere else.
pub(crate) const ANCHOR_MODULES: &[&str] = &[
    "error",
    "orchestrator",
    "providers",
    "providers::provider_url",
];

/// The module of `ProviderError`, as a path inside the linted crate.
pub(crate) const ERROR_MODULE: &str = ANCHOR_MODULES[0];

/// The module that holds the providers, as a path inside the linted crate.
pub(crate) const PROVIDERS_MODULE: &str = ANCHOR_MODULES[2];

/// The module that owns the provider URL and `build_client`, as a path inside the linted crate.
pub(crate) const PROVIDER_URL_MODULE: &str = ANCHOR_MODULES[3];

/// The segments of a `::`-separated path (`"a::b"` is `["a", "b"]`).
pub(crate) fn segments(path: &str) -> Vec<&str> {
    path.split("::").collect()
}

/// The `reqwest` types that the stable clippy configuration forbids by type
/// (`disallowed-types` in the root `clippy.toml`). Each one can print a provider URL, so
/// `magi_url_authority_surface` treats them as URL-carrying as well.
pub(crate) const FORBIDDEN_TYPES: &[&str] = &["reqwest::Error"];

/// Every `cfg` gate in `src/` that switches code OFF under `--all-features` or in a debug build,
/// with the reason it is safe for Dylint not to see it. Keyed by file and by the line with all
/// whitespace removed, so an edit elsewhere in the file does not move the key.
#[cfg(test)]
pub(crate) const CFG_NEGATION_SITES: &[(&str, &str, &str)] = &[
    (
        "src/prelude.rs",
        "#[cfg(not(feature=\"claude-api\"))]",
        "inside a test function; hides no production code",
    ),
    (
        "src/prelude.rs",
        "#[cfg(not(feature=\"claude-cli\"))]",
        "inside a test function; hides no production code",
    ),
    (
        "src/provider.rs",
        "not(feature=\"ollama\"),",
        "a cfg_attr that only allows dead_code; hides no code",
    ),
];

/// The named segments of a local item's path inside its crate, without the crate name (`impl`
/// blocks have no name and are skipped). Both lints locate the items they watch with it.
pub(crate) fn local_path(
    cx: &rustc_lint::LateContext<'_>,
    def_id: rustc_hir::def_id::LocalDefId,
) -> Vec<String> {
    cx.tcx
        .def_path(def_id.to_def_id())
        .data
        .iter()
        .filter_map(|segment| segment.data.get_opt_name())
        .map(|name| name.to_string())
        .collect()
}

/// The enum of the linted crate whose path inside the crate is `path`, if there is one.
///
/// Complexity: linear in the free items of the crate.
pub(crate) fn find_local_enum(
    cx: &rustc_lint::LateContext<'_>,
    path: &[&str],
) -> Option<rustc_hir::def_id::DefId> {
    cx.tcx
        .hir_free_items()
        .map(|item| item.owner_id.def_id)
        .find(|def_id| {
            cx.tcx.def_kind(*def_id) == rustc_hir::def::DefKind::Enum
                && local_path(cx, *def_id) == path
        })
        .map(rustc_hir::def_id::LocalDefId::to_def_id)
}

/// Where to report a finding at `span`: the span itself, or the outermost macro call that
/// produced it. The compiler drops a lint diagnostic whose span lies inside a macro of another
/// crate (a derive, `matches!`), so reporting there would leave the finding silent.
pub(crate) fn report_span(span: rustc_span::Span) -> rustc_span::Span {
    if span.from_expansion() {
        span.source_callsite()
    } else {
        span
    }
}

/// True when `path` starts with every segment of `prefix`, in order.
pub(crate) fn starts_with(path: &[String], prefix: &[&str]) -> bool {
    path.len() >= prefix.len()
        && path
            .iter()
            .zip(prefix)
            .all(|(segment, wanted)| segment == wanted)
}

#[cfg(test)]
mod tests {
    use super::CFG_NEGATION_SITES;

    /// The `path` of every `{ path = "..", .. }` entry inside ONE array of `clippy.toml`, in file order.
    /// An entry outside the named array is not returned: that is what lets the drift test see a path
    /// that moved from one table to the other.
    fn net_paths<'a>(toml: &'a str, table: &str) -> Vec<&'a str> {
        let mut inside = false;
        let mut found = Vec::new();
        for line in toml.lines().map(str::trim) {
            if line.starts_with('#') {
                continue;
            }
            if let Some(key) = line.strip_suffix("= [") {
                inside = key.trim() == table;
                continue;
            }
            if line == "]" {
                inside = false;
                continue;
            }
            if inside {
                if let Some(path) = line
                    .strip_prefix("{ path = \"")
                    .and_then(|rest| rest.split('"').next())
                {
                    found.push(path);
                }
            }
        }
        found
    }

    #[test]
    fn the_clippy_net_lists_exactly_the_shared_forbidden_paths() {
        let toml =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../clippy.toml"))
                .expect("clippy.toml at the repository root");
        fn sorted(mut v: Vec<&str>) -> Vec<&str> {
            v.sort_unstable();
            v
        }
        let methods = sorted(net_paths(&toml, "disallowed-methods"));
        let types = sorted(net_paths(&toml, "disallowed-types"));
        let owned_methods = sorted(crate::client_constructor::FORBIDDEN_PATHS.to_vec());
        let owned_types = sorted(crate::FORBIDDEN_TYPES.to_vec());
        // Without these, a reformatted clippy.toml (nothing parsed) and emptied constants would agree.
        assert!(
            !owned_methods.is_empty() && !owned_types.is_empty(),
            "the Dylint authority forbids nothing"
        );
        assert!(
            !methods.is_empty(),
            "no path entry parsed in disallowed-methods: clippy.toml changed format"
        );
        assert!(
            !types.is_empty(),
            "no path entry parsed in disallowed-types: clippy.toml changed format"
        );
        assert_eq!(
            methods, owned_methods,
            "disallowed-methods drifted from client_constructor::FORBIDDEN_PATHS"
        );
        assert_eq!(
            types, owned_types,
            "disallowed-types drifted from crate::FORBIDDEN_TYPES"
        );
    }

    #[test]
    fn net_paths_keeps_each_table_apart() {
        let toml = "disallowed-methods = [\n    { path = \"a::m\", reason = \"r\" },\n]\n\
                disallowed-types = [\n    { path = \"a::T\", reason = \"r\" },\n]\n";
        assert_eq!(net_paths(toml, "disallowed-methods"), vec!["a::m"]);
        assert_eq!(net_paths(toml, "disallowed-types"), vec!["a::T"]);
        // The same entry moved into the other array: the flattened multiset is unchanged, the tables are not.
        let moved = "disallowed-methods = [\n    { path = \"a::m\", reason = \"r\" },\n    \
                 { path = \"a::T\", reason = \"r\" },\n]\ndisallowed-types = [\n]\n";
        assert_eq!(net_paths(moved, "disallowed-methods"), vec!["a::m", "a::T"]);
        assert!(net_paths(moved, "disallowed-types").is_empty());
        assert!(net_paths("# { path = \"a::m\" }\n", "disallowed-methods").is_empty());
    }

    /// The lint names that magi-core's own `forbid` declaration lists, in file order.
    fn forbidden_lints(lib_rs: &str) -> Vec<&str> {
        let Some(start) = lib_rs.find("dylint_lib = \"magi_lints\"") else {
            return Vec::new();
        };
        let rest = &lib_rs[start..];
        let Some(open) = rest.find("forbid(") else {
            return Vec::new();
        };
        let body = &rest[open + "forbid(".len()..];
        let body = &body[..body.find(')').unwrap_or(body.len())];
        body.split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// Every `.stderr` under `ui/` and `examples/`, read whole.
    fn expected_outputs() -> Vec<(String, String)> {
        let mut found = Vec::new();
        for dir in ["ui", "examples"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
            let Ok(entries) = std::fs::read_dir(&path) else {
                continue;
            };
            for entry in entries.flatten() {
                let file = entry.path();
                if file.extension().is_some_and(|e| e == "stderr") {
                    let text = std::fs::read_to_string(&file).expect("a readable .stderr");
                    found.push((file.display().to_string(), text));
                }
            }
        }
        found
    }

    #[test]
    fn every_forbidden_lint_has_a_ui_case_that_fires_it() {
        let lib_rs =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/lib.rs"))
                .expect("magi-core's src/lib.rs");
        let lints = forbidden_lints(&lib_rs);
        assert!(
            !lints.is_empty(),
            "no forbid(..) list parsed from src/lib.rs: the declaration changed shape"
        );
        let outputs = expected_outputs();
        let missing: Vec<&str> = lints
            .iter()
            .copied()
            .filter(|lint| !outputs.iter().any(|(_, text)| text.contains(lint)))
            .collect();
        assert!(
            missing.is_empty(),
            "forbidden lints with no .stderr that names them: {missing:?}"
        );
    }

    /// Where an anchor module lives in magi-core's tree: `a::b` is `src/a/b.rs` or `src/a/b/mod.rs`.
    fn anchor_files(anchor: &str) -> [std::path::PathBuf; 2] {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src");
        let rel = anchor.replace("::", "/");
        [src.join(format!("{rel}.rs")), src.join(rel).join("mod.rs")]
    }

    /// Every module the lints anchor on has its file in magi-core's `src/`. It proves the file
    /// exists, not that the crate declares the module: a file present without its `mod` is not
    /// seen here, and needs no guard because magi-core would not compile without those modules.
    #[test]
    fn every_lint_anchor_module_exists_in_the_linted_crate() {
        assert!(
            !crate::ANCHOR_MODULES.is_empty(),
            "no anchor declared: the lints would have nothing to resolve"
        );
        let missing: Vec<&str> = crate::ANCHOR_MODULES
            .iter()
            .copied()
            .filter(|anchor| !anchor_files(anchor).iter().any(|f| f.is_file()))
            .collect();
        assert!(
            missing.is_empty(),
            "lint anchors with no module file in magi-core's src/ (a lint anchored there matches nothing): {missing:?}"
        );
    }

    #[test]
    fn forbidden_lints_reads_only_the_magi_lints_declaration() {
        let lib_rs = "#![forbid(unsafe_code)]\n#![cfg_attr(\n    dylint_lib = \"magi_lints\",\n    \
                      forbid(\n        lint_a,\n        lint_b\n    )\n)]\n";
        assert_eq!(forbidden_lints(lib_rs), vec!["lint_a", "lint_b"]);
        assert!(forbidden_lints("#![forbid(unsafe_code)]\n").is_empty());
    }

    /// The names of the lints this library declares, read from its sources: every `pub MAGI_X,`
    /// line of a lint declaration, lowercased the way rustc names the lint. Sorted.
    fn declared_lints() -> Vec<String> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found: Vec<String> = std::fs::read_dir(&src)
            .expect("the lint library's src/")
            .map(|entry| entry.expect("an entry of src/").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .flat_map(|path| {
                std::fs::read_to_string(&path)
                    .expect("a source file of the lint library")
                    .lines()
                    .map(str::trim)
                    .filter_map(|line| line.strip_prefix("pub "))
                    .filter_map(|rest| rest.strip_suffix(','))
                    .filter(|name| name.starts_with("MAGI_"))
                    .map(str::to_lowercase)
                    .collect::<Vec<_>>()
            })
            .collect();
        found.sort_unstable();
        found
    }

    /// magi-core's `forbid` list names exactly the lints this library declares. A lint left out of
    /// it could be switched off by an `allow` or `expect` anywhere in the crate, the guards included;
    /// under `forbid` such an attribute is a compile error.
    #[test]
    fn magi_core_forbids_exactly_the_lints_this_library_declares() {
        let lib_rs =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../src/lib.rs"))
                .expect("magi-core's src/lib.rs");
        let mut forbidden: Vec<String> = forbidden_lints(&lib_rs)
            .into_iter()
            .map(str::to_owned)
            .collect();
        forbidden.sort_unstable();
        let declared = declared_lints();
        assert!(
            !declared.is_empty(),
            "no lint declaration parsed from src/: the declaration changed shape"
        );
        assert_eq!(
            forbidden, declared,
            "magi-core's forbid(..) list and the lints this library declares differ"
        );
    }

    /// Every reqwest `major.minor` that a lockfile resolves, sorted and deduplicated.
    fn reqwest_minors(lock: &str) -> Vec<String> {
        let lines: Vec<&str> = lock.lines().map(str::trim).collect();
        let quoted = |line: &str| line.split('"').nth(1).map(str::to_owned);
        let mut found: Vec<String> = lines
            .windows(2)
            .filter(|w| w[0].starts_with("name =") && quoted(w[0]).as_deref() == Some("reqwest"))
            .filter(|w| w[1].starts_with("version ="))
            .filter_map(|w| quoted(w[1]))
            .map(|v| v.splitn(3, '.').take(2).collect::<Vec<_>>().join("."))
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The reqwest the UI examples compile against must be the minor the linted crate resolves.
    /// The lints match reqwest's paths, and for a `0.x` crate a minor bump is the breaking one that
    /// may move them. A patch inside the same minor is SemVer-compatible and is deliberately NOT
    /// compared: the root `Cargo.lock` is regenerated on every CI run and follows the newest patch,
    /// so comparing patches turned CI red on every reqwest release without a defect behind it.
    #[test]
    fn the_ui_examples_resolve_the_same_reqwest_minor_as_the_linted_crate() {
        let root =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../Cargo.lock"))
                .expect("the root Cargo.lock: build the crate at the repository root first");
        let ours = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.lock"))
            .expect("the lint library's tracked Cargo.lock");
        let (root, ours) = (reqwest_minors(&root), reqwest_minors(&ours));
        assert!(
            !root.is_empty(),
            "the root lockfile resolves no reqwest: parser out of date"
        );
        assert!(
            !ours.is_empty(),
            "the lint library's lockfile resolves no reqwest: parser out of date"
        );
        assert_eq!(
            root, ours,
            "the UI examples lint another reqwest minor than the crate uses: align the reqwest requirement of \
             ci/dylint/magi_lints with the root Cargo.toml and run cargo update -p reqwest there"
        );
    }

    #[test]
    fn reqwest_minors_ignores_the_patch_and_sees_a_minor_move() {
        let lock = |v: &str| format!("[[package]]\nname = \"reqwest\"\nversion = \"{v}\"\n");
        assert_eq!(reqwest_minors(&lock("0.13.4")), vec!["0.13".to_owned()]);
        assert_eq!(
            reqwest_minors(&lock("0.13.4")),
            reqwest_minors(&lock("0.13.9"))
        );
        assert_ne!(
            reqwest_minors(&lock("0.13.4")),
            reqwest_minors(&lock("0.14.0"))
        );
        assert!(reqwest_minors("[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n").is_empty());
    }

    #[test]
    fn every_negative_cfg_gate_in_src_is_declared() {
        // Any `not(any(..))` / `not(all(..))`, whatever its first element: `not(any(test, feature = ..))`
        // hides code from an `--all-features --lib` compilation just like `not(feature = ..)`.
        const NEGATIONS: [&str; 4] = [
            "not(feature",
            "not(any(",
            "not(all(",
            "not(debug_assertions",
        ];
        fn walk(dir: &std::path::Path, root: &std::path::Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).expect("readable src directory") {
                let path = entry.expect("directory entry").path();
                if path.is_dir() {
                    walk(&path, root, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let rel = path
                        .strip_prefix(root)
                        .expect("under the root")
                        .to_string_lossy()
                        .replace('\\', "/");
                    for line in std::fs::read_to_string(&path)
                        .expect("utf-8 source")
                        .lines()
                    {
                        if line.trim_start().starts_with("//") {
                            continue;
                        }
                        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
                        if NEGATIONS.iter().any(|n| compact.contains(n)) {
                            found.push((rel.clone(), compact));
                        }
                    }
                }
            }
        }
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
        let mut found = Vec::new();
        walk(&root.join("src"), root, &mut found);
        found.sort();
        let mut declared: Vec<(String, String)> = CFG_NEGATION_SITES
            .iter()
            .map(|(f, l, _)| ((*f).to_owned(), (*l).to_owned()))
            .collect();
        declared.sort();
        // An unreadable or moved `src/` finds nothing; the declared list is not empty, so that disagrees.
        assert!(
            !declared.is_empty(),
            "no negative cfg gate declared: the table was emptied"
        );
        assert_eq!(
            found, declared,
            "a negative cfg gate in src/ hides code from every Dylint lint: declare it in CFG_NEGATION_SITES with \
             its reason, or move the code out from under it"
        );
    }
}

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
        base_url_string::MAGI_BASE_URL_STRING,
        classifier_catch_all::MAGI_CLASSIFIER_CATCH_ALL,
        single_allow_site::MAGI_SINGLE_ALLOW_SITE,
        closed_variant_door::MAGI_CLOSED_VARIANT_DOOR,
    ]);
    lint_store.register_late_lint_pass(Box::new(|_| {
        Box::new(client_constructor::ClientConstructor::default())
    }));
    lint_store.register_late_lint_pass(Box::new(|_| {
        Box::new(url_authority_surface::UrlAuthoritySurface)
    }));
    lint_store.register_late_lint_pass(Box::new(|_| Box::new(base_url_string::BaseUrlString)));
    lint_store.register_late_lint_pass(Box::new(|_| {
        Box::new(classifier_catch_all::ClassifierCatchAll::default())
    }));
    lint_store.register_early_lint_pass(Box::new(|| {
        Box::new(single_allow_site::SingleAllowSite::default())
    }));
    lint_store.register_late_lint_pass(Box::new(|_| {
        Box::new(closed_variant_door::ClosedVariantDoor)
    }));
}
