#!/bin/bash
# Author: Julian Bolivar
# Version: 4.1.0
# Date: 2026-09-05
#
# The full gate, in ONE place.
#
# # Prerequisites
#
#   sh ci/run_dylint.sh --install   provisions the pinned nightly and cargo-dylint/dylint-link;
#   the versions come from ci/nightly-toolchain and ci/dylint-version. The first Dylint run builds
#   the lint driver: ~23 min cold, measured. If the pinned nightly is gone or no longer builds the
#   lints: repin ci/nightly-toolchain (and ci/dylint-version if needed), port the lints, and rerun;
#   there is no bypass.
#
# # Why this file exists
#
# The pull-request workflow and the release workflow ran the same sequence, written out twice. The
# two had already drifted once — the release path was missing checks the PR path had — which is the
# worst possible direction, because the run that publishes is the one running fewer checks, and
# nothing about that is visible until something ships that should not have.
#
# Duplicated lists diverge; that is not a prediction, it is what happened. With one script, adding a
# check adds it to both paths, and a check can only be skipped on the release path by deleting it
# from the PR path too — which a reviewer sees.
#
# # Both feature sets, deliberately
#
# `--all-features` alone does not COMPILE the parts of the suite gated behind default features, and
# the default set does not compile the feature-gated integration tests. A break confined to either
# is invisible to the other, and that is not hypothetical: eight tests sat red through an entire
# review loop because only one set was being run.
#
# Examples are built under BOTH sets for the same reason. The proof that this crate's error type is
# constructible from outside lives ONLY in an example — inside the crate the variants are always
# constructible, so an in-crate test would pass while the published API stayed broken.
#
# Not included: `cargo audit`. The reason USED to be "it needs a generated lockfile and network
# access", and that stopped discriminating the moment the packaged-consumer step below was added:
# `cargo package` resolves its own lockfile and touches the registry index, so this script is no
# longer offline. The real reason it stays a separate job is that it depends on the RustSec
# advisory DATABASE — a third-party service whose outage would turn this gate red for a reason
# that has nothing to do with the tree, which is the ambiguous-red this project refuses to build
# into its own gate. Everything here answers a question about THIS source.
#
# # THE ORDER OF THE STEPS BELOW IS LOAD-BEARING — do not sort or regroup them
#
#   0. "Doctests run LAST" holds among the steps that SHARE a gate target dir, which is what the
#      ordering below is about. The packaged-consumer step runs after them and is exempt: it works
#      out of `${CARGO_TARGET_DIR:-$ROOT/target}` and its `packaged-consumer` subdirectory,
#      touching neither `gate-all` nor `gate-default`, so it cannot contend with anything
#      ordered here. Said explicitly because this block is what the next person reasons from
#      when they reorder something.
#
#   1. Examples are built BEFORE the test runs. After them, linking failed on Windows against the
#      example's own `.pdb`, because the harness had just written dozens of binaries into the same
#      directory and had not released the handles.
#   2. Doctests run LAST among the cargo steps, for the mirror reason: run earlier, they still held
#      handles when the next build tried to link.
#
# Both surfaced as linker errors naming a source file, which points the reader at code that is
# fine. Neither is a correctness constraint on the crate — they are constraints on this script.
set -euo pipefail

step() { printf '\n=== %s ===\n' "$1"; }

# ONE TARGET DIRECTORY PER FEATURE SET, and this is not a performance tweak - it is what makes the
# gate trustworthy.
#
# Sharing one `target/` between the two sets means every switch RELINKS the same binary paths, and
# on Windows that collided with handles the previous step had not released: LNK1104, cannot open
# the example's own .exe. The result was a gate that went red on contention rather than on a
# defect, which is worse than no gate - a failure nobody can attribute is a failure everyone learns
# to rationalise past. This crate has been here before, and isolating the feature sets is what made
# that verification trustworthy then too.
#
# It is also simply correct: the two sets are different builds, and giving them separate output
# directories stops them invalidating each other's artefacts on every alternation.
ALL_DIR="${CARGO_TARGET_DIR:-target}/gate-all"
DEF_DIR="${CARGO_TARGET_DIR:-target}/gate-default"

# Announced rather than discovered: without this the first failure is `no such subcommand`, from a
# step whose real subject is the crate. Checked here so the message names the missing tool.
command -v cargo-nextest >/dev/null 2>&1     || { echo "cargo-nextest is required: cargo install cargo-nextest" >&2; exit 1; }
command -v cargo-dylint >/dev/null 2>&1      || { echo "cargo-dylint is required: sh ci/run_dylint.sh --install" >&2; exit 1; }

step "format"
cargo fmt --check

step "clippy (all features)"
CARGO_TARGET_DIR="$ALL_DIR" cargo clippy --all-targets --all-features -- -D warnings

step "clippy (default features)"
CARGO_TARGET_DIR="$DEF_DIR" cargo clippy --all-targets -- -D warnings

# BEFORE the test runs, and the order is load-bearing on Windows. Run after them, these linked
# binaries failed with LNK1104/1201 — "cannot open file" against their own `.pdb` — because the
# test harness had just written dozens of executables into the same directory and the handles had
# not been released. Both built fine in isolation and only failed in sequence, which is the shape
# of an ordering problem wearing a linker error's clothes.
step "examples (all features)"
CARGO_TARGET_DIR="$ALL_DIR" cargo build --all-features --examples

step "examples (default features)"
CARGO_TARGET_DIR="$DEF_DIR" cargo build --examples

# BUILDING an example is not running it. `external_provider` asserts that an outside
# implementor's telemetry reports NOT MEASURED rather than zeros, and an assert that never
# executes guards nothing — the same shape as the edge-case test that sat behind
# `not(debug_assertions)` and therefore never ran in CI.
step "external provider example (behaviour, not just compilation)"
CARGO_TARGET_DIR="$ALL_DIR" cargo run --all-features --example external_provider

step "tests (all features)"
CARGO_TARGET_DIR="$ALL_DIR" cargo nextest run --all-features

# A SINGLE-feature configuration, which neither `--all-features` nor the default set compiles.
# `ollama` implies `openai-compat`, so `--all-features` always brings both and a consumer who
# enables only the OpenAI-compatible provider was building a combination no gate had ever seen.
# `check` rather than a full test run: the risk here is that the code does not COMPILE without
# its siblings' items in scope, and the behaviour is already covered by the two full runs.
step "openai-compat alone (compiles without its siblings)"
CARGO_TARGET_DIR="$DEF_DIR" cargo check --no-default-features --features openai-compat --all-targets

# And `claude-cli` ALONE, which nothing compiled until now. It is the configuration
# `MAX_ERROR_BODY_PREFIX_BYTES`'s feature list exists for: that constant lives behind
# a list its own rustdoc calls a tripwire, and a tripwire whose trip condition is
# never built cannot fire. The CLI provider is also the only one reachable without
# `reqwest`, so this is the cheapest way to catch a dependency creeping into it.
step "claude-cli alone (the constant's tripwire is only reachable here)"
CARGO_TARGET_DIR="$DEF_DIR" cargo check --no-default-features --features claude-cli --all-targets

step "tests (default features)"
CARGO_TARGET_DIR="$DEF_DIR" cargo nextest run

step "docs (all features)"
CARGO_TARGET_DIR="$ALL_DIR" RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps

# BOTH feature sets, for the reason already written for doctests below: an item behind a feature
# gate is the one a default-features consumer never sees. Until this line the gate built docs
# under `--all-features` ONLY, and was therefore structurally unable to see the configuration
# docs.rs builds — which is no `default` at all, since this crate declares none. Five intra-doc
# links in `provider.rs`, a file that renders under every feature set, dangled on the default set
# and nothing could report it. Two of the five had just been ADDED by a fix.
#
# `Cargo.toml` now carries `[package.metadata.docs.rs] all-features = true`, so the published
# page resolves them either way. This step exists because that metadata is a promise about a
# service we cannot run locally, and the promise is worth nothing if the docs only build under
# one set.
step "docs (default features)"
CARGO_TARGET_DIR="$DEF_DIR" RUSTDOCFLAGS="-D warnings" cargo doc --no-deps

# LAST among the cargo steps, and the order is load-bearing on Windows. Running this before a
# `cargo build` made the build fail to LINK — error 1104/1201, "cannot open file" — because the
# doctest harness still held handles on artefacts in `target/`. Both examples built fine in
# isolation and failed only in sequence, which is the shape of an ordering bug rather than a code
# one: it reports a linker failure, so the first instinct is to look at the code it names.
step "doctests (all features)"
CARGO_TARGET_DIR="$ALL_DIR" cargo test --doc --all-features

# Both sets here too, for the same reason as everything else: a doctest on an item behind a feature
# gate is the one a default-features consumer never sees compiled, and a doctest that only exists
# under `--all-features` is a promise made to the smaller audience without being checked for them.
step "doctests (default features)"
CARGO_TARGET_DIR="$DEF_DIR" cargo test --doc

# The hardening script itself is NOT run here (it needs a pinned nightly and minutes of fuzzing),
# but its self-test is: it compiles nothing, needs no nightly, and fixes the exit-code
# classification, the evidence line and the wiring preflight on temporary fixtures.
step "hardening script self-test"
sh ci/run_hardening.sh --self-test

step "verdict-search rule"
bash ci/check_r0.sh

# check_pending.sh's MAIN scan stays release-only (its own header explains why: the question it
# asks only has to be answered once, at the tag). Its self-test belongs here, though: it works
# entirely inside `mktemp -d`, so it cannot fire on another milestone's `PENDING: MS` marker --
# the reason the guard itself is release-only does not extend to its self-test.
step "pending release markers (self-test)"
sh ci/check_pending.sh --self-test

step "prose artifacts (self-test)"
sh ci/check_prose_artifacts.sh --self-test

step "prose artifacts"
sh ci/check_prose_artifacts.sh

step "redaction rule (self-test)"
bash ci/check_redaction.sh --self-test

step "redaction rule"
bash ci/check_redaction.sh

# The Dylint layer of the same guard. Its script's own logic (drift checks, install retries) is
# tested first: that step needs neither Dylint nor a nightly. Then the lints run over the crate,
# and then the lint library's own tests, so a lint that silently stopped matching (a nightly or a
# clippy_utils that resolves paths differently) turns this gate red instead of reporting a clean
# tree. Every Dylint command lives in ci/run_dylint.sh.
step "dylint script self-test"
sh ci/run_dylint.sh --script-self-test

step "redaction lints (Dylint)"
sh ci/run_dylint.sh

step "redaction lints self-test"
sh ci/run_dylint.sh --self-test

# The emit-side half of the one-shot warning gate. `WarnOnce` makes forgetting a cadence
# impossible on the render side; nothing there stops a bare `tracing::warn!` written beside
# the gate, which is what R-18 was. This grep is the only guard against a recurrence until
# `clippy::disallowed_macros` lands, and like its siblings it is self-tested first.
step "warn-once gate (self-test)"
sh ci/check_warn_once.sh --self-test

step "warn-once gate"
sh ci/check_warn_once.sh

# The deprecated OpenAI-compatible constructors have no caller left, and the next major
# deletes them on that premise. The compiler already refuses a new caller under
# `-D warnings`; what it cannot refuse is a fresh `#[allow(deprecated)]` beside one, and
# that is the single thing this grep exists to catch. Self-tested first, like its siblings.
step "deprecated constructors (self-test)"
sh ci/check_no_deprecated_ctors.sh --self-test

step "deprecated constructors"
sh ci/check_no_deprecated_ctors.sh

# The Python interpreter, RESOLVED rather than assumed. Which name works is not the
# same on both ends: a GitHub `ubuntu-latest` image always has `python3` and does not
# promise `python`, while on a Windows dev box `python3` is often the Microsoft Store
# stub -- a shim that exits without running anything -- and `python` is the real one.
# Hard-coding either name breaks one side, and the stub breaks it SILENTLY, which is
# the worse half. So each candidate is asked to execute something before it is
# believed, and if none can, the gate stops here saying so rather than skipping the
# four Python invocations this gate makes (one guard plus three self-tests).
PY=""
for _cand in "${PYTHON:-}" python3 python; do
  [ -n "$_cand" ] || continue
  if "$_cand" -c "import sys; sys.exit(0)" >/dev/null 2>&1; then
    PY="$_cand"
    break
  fi
done
if [ -z "$PY" ]; then
  echo "run_all_checks: FAIL -- no working Python interpreter (tried \$PYTHON, python3, python)." >&2
  echo "Four invocations in this gate are Python (one guard plus three self-tests); skipping" >&2
  echo "it would report a green gate that never ran it. Set PYTHON and re-run." >&2
  exit 1
fi

step "fixture redaction (self-test)"
"$PY" ci/check_fixture_redaction.py --self-test

# THE OTHER THREE RELEASE GUARDS' SELF-TESTS BELONG HERE TOO, by the same
# argument the pending guard's does: each builds its fixtures inside a temporary
# directory -- their own throwaway git repos included -- so none of them can fire
# on repository state, and the reason their GUARDS are release-only does not
# extend to their self-tests. Armed only on the release path, a change that broke
# one went undetected until release night, and `release.yml`'s `ci` job is skipped
# on every pull request and on every push that does not bump the version, so
# "undetected" meant months. This milestone closed that asymmetry for one guard
# and opened it for three.
step "README version rule (self-test)"
sh ci/check_readme_version.sh --self-test

step "header sync rule (self-test)"
"$PY" ci/check_header_sync.py --self-test

step "changelog disclosure floor (self-test)"
"$PY" ci/check_changelog_disclosures.py --self-test

# The ROUND-level backstop, not the trigger. The per-commit window belongs to
# MS2's capture spike, which runs this over the working tree BEFORE `git add` --
# the only moment an identifying field can still be removed without a trace. This
# run catches whatever escaped, in time to rewrite the branch rather than history.
step "fixture redaction"
"$PY" ci/check_fixture_redaction.py

step "calibration seal"
bash ci/check_calibration.sh

# LAST, and deliberately so: it packages the crate and compiles the examples as
# outside consumers against that tarball, which costs a full dependency build in
# its own target dir, and `cargo package` runs a verification build of the library
# BEFORE that, so the step is roughly two full builds rather than one. Everything
# cheaper has already spoken by the time it runs.
step "packaged consumer (an outside crate compiles against the tarball)"
sh ci/check_packaged_consumer.sh

printf '\nall checks passed\n'
