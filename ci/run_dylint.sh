#!/usr/bin/env sh
# Author: Julian Bolivar
# Version: 5.0.0
# Date: 2027-03-30
#
# The ONE place that runs Dylint over magi-core. `ci/run_all_checks.sh` and both workflows call
# this script; none of them spells out a Dylint command of its own.
#
# Usage:
#   sh ci/run_dylint.sh                     run the lint library over the crate (lib target only)
#   sh ci/run_dylint.sh --self-test         run the lint library's own tests (its UI cases)
#   sh ci/run_dylint.sh --install           provision the pinned nightly and cargo-dylint
#   sh ci/run_dylint.sh --script-self-test  check this script's drift and retry logic; no Dylint
#
# Pins, one file each: ci/nightly-toolchain (the nightly) and ci/dylint-version (cargo-dylint and
# dylint-link). The library's rust-toolchain.toml is static and cannot read the first, so this
# script compares the two and refuses to run on a mismatch.
#
# Exit codes:
#   0  clean
#   1  a lint fired, a library test failed, or the library toolchain drifted from the pin
#   2  a tool is missing, its version drifted from the pin, or provisioning failed
#
# What one Dylint run sees: a single compilation, `--all-features`, development profile, the
# platform it runs on, the `lib` target only (tests, examples and benches stay out, so a
# `#[cfg(test)]` module is never linted). Code under a cfg that switches OFF with every feature on,
# or in development builds, is invisible to it; the library's tests pin the list of such cfg sites
# in src/. The gate runs it on Windows locally and on Linux in CI.
#
# Cost: the first run builds the lint driver and clones rust-clippy, about 23 minutes cold,
# measured; later runs take seconds to a minute.
#
# Windows: CARGO_TARGET_DIR is set to a short absolute path of this script's own
# (<repo>/target/dylint-gate). Long paths overflow MAX_PATH at link time (LNK1104) and the
# command line of the UI tests (error 206).

set -eu

# Parallel jobs when the caller did not choose: the value the host's memory watchdog tolerated.
DYLINT_BUILD_JOBS=3
# Provisioning commands fail mostly on the network, so each one is tried this many times.
INSTALL_ATTEMPTS=3
# Seconds between provisioning attempts. Only --script-self-test overrides it (to 0).
INSTALL_RETRY_SECONDS=30

LIB_DIR="ci/dylint/magi_lints"
INSTALL_HINT="run: sh ci/run_dylint.sh --install (first run builds the lint driver: ~23 min cold, measured)"
RECOVERY_HINT="if the pinned nightly is gone or no longer builds the lints: repin ci/nightly-toolchain (and ci/dylint-version if needed), port the lints, and rerun; there is no bypass"

say() {
  printf 'run_dylint: %s\n' "$1" >&2
}

# read_pin <file>: prints the single value of a pin file, without whitespace. Exits 2 when the
# file is missing or empty, because a missing pin is a tool precondition, not a finding.
read_pin() {
  [ -s "$1" ] || { say "$1 missing or empty: it is the pin this gate runs on"; exit 2; }
  tr -d '\r\n ' <"$1"
}

# check_nightly_drift <rust-toolchain.toml> <pinned nightly>
# Returns 0 when the file's channel equals the pin, 1 (with a message) when it does not.
check_nightly_drift() {
  cnd_channel=$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$1" | head -n 1)
  if [ "$cnd_channel" = "$2" ]; then
    return 0
  fi
  say "nightly drift: $1 says '${cnd_channel}', ci/nightly-toolchain pins '$2'"
  return 1
}

# check_dylint_version <output of `cargo dylint --version`> <pinned version>
# Returns 0 when the installed version equals the pin, 2 (with a message) when it does not.
check_dylint_version() {
  cdv_installed=$(printf '%s\n' "$1" | awk 'NR == 1 { print $NF }')
  if [ "$cdv_installed" = "$2" ]; then
    return 0
  fi
  say "dylint version drift: installed ${cdv_installed}, pinned $2"
  return 2
}

# with_retries <command> [args...]
# Runs the command up to INSTALL_ATTEMPTS times, sleeping INSTALL_RETRY_SECONDS after each
# failure but the last. Returns 0 on the first success, 2 (naming the command) when every
# attempt failed.
with_retries() {
  wr_attempt=0
  while [ "$wr_attempt" -lt "$INSTALL_ATTEMPTS" ]; do
    wr_attempt=$((wr_attempt + 1))
    if "$@"; then
      return 0
    fi
    if [ "$wr_attempt" -lt "$INSTALL_ATTEMPTS" ]; then
      say "attempt $wr_attempt of $INSTALL_ATTEMPTS failed: $*; retrying in ${INSTALL_RETRY_SECONDS}s"
      sleep "$INSTALL_RETRY_SECONDS"
    fi
  done
  say "provisioning failed after $INSTALL_ATTEMPTS attempts: $*"
  say "$RECOVERY_HINT"
  return 2
}

# --- modes ----------------------------------------------------------------------------------------

# Every check a Dylint invocation depends on: the tools on PATH, their version, and the
# library's toolchain. Exits with the code of the first one that fails.
preflight() {
  command -v cargo-dylint >/dev/null 2>&1 || { say "cargo-dylint not found; $INSTALL_HINT"; exit 2; }
  command -v dylint-link >/dev/null 2>&1 || { say "dylint-link not found; $INSTALL_HINT"; exit 2; }
  pf_rc=0
  check_dylint_version "$(cargo dylint --version)" "$DYLINT_VERSION" || pf_rc=$?
  [ "$pf_rc" -eq 0 ] || exit "$pf_rc"
  if [ -f "$LIB_DIR/rust-toolchain.toml" ]; then
    check_nightly_drift "$LIB_DIR/rust-toolchain.toml" "$NIGHTLY" || exit 1
  fi
}

# True when the pinned nightly is installed with every component the library needs.
nightly_ready() {
  ni_list=$(rustup component list --toolchain "$NIGHTLY" --installed 2>/dev/null) || return 1
  for ni_component in rustc-dev llvm-tools rust-src; do
    printf '%s\n' "$ni_list" | grep -q "^$ni_component" || return 1
  done
}

# True when cargo-dylint at the pinned version and dylint-link are both on PATH.
tools_ready() {
  command -v cargo-dylint >/dev/null 2>&1 || return 1
  command -v dylint-link >/dev/null 2>&1 || return 1
  check_dylint_version "$(cargo dylint --version)" "$DYLINT_VERSION" 2>/dev/null
}

run_install() {
  if nightly_ready; then
    say "$NIGHTLY already installed with its components"
  else
    with_retries rustup toolchain install "$NIGHTLY" --profile minimal \
      --component rustc-dev,llvm-tools-preview,rust-src || exit 2
  fi
  if tools_ready; then
    say "cargo-dylint $DYLINT_VERSION and dylint-link already installed"
  else
    with_retries install_dylint_tools || exit 2
  fi
}

# One attempt at installing cargo-dylint and dylint-link at the pinned version. They build with
# the pinned nightly because a job's default toolchain may be the MSRV, older than the rustc that
# cargo-dylint requires (measured: 6.4.0 refuses 1.91, it needs 1.98). --force replaces a binary
# that is present at another version, or one whose install record a cache did not restore.
install_dylint_tools() {
  cargo "+$NIGHTLY" install --locked --force \
    "cargo-dylint@$DYLINT_VERSION" "dylint-link@$DYLINT_VERSION"
}

run_lints() {
  preflight
  cargo dylint --path "$LIB_DIR" -- --all-features --lib
}

run_library_tests() {
  preflight
  # From the library's directory: cargo reads its .cargo/config.toml (the dylint-link linker)
  # only when it runs there.
  #
  # The clean comes first and is not optional. dylint_testing finds an example's compiler flags
  # by running `cargo rustc --example X -- -C metadata=dylint_testing_<pid>` and reading the
  # `Running` line; a unit already built with the same flags is Fresh and prints none, and the
  # case fails with "Found no `rustc` invocations". Windows reuses process ids, so every earlier
  # run's units were a lottery ticket: measured 5 failures in 8 runs with 758 accumulated units
  # (3.4 GiB). Removing the library's own units leaves no earlier pid to match; each example is
  # built once per run, so no collision is left. Dependencies stay cached (~40 s extra, measured).
  (cd "$LIB_DIR" && cargo "+$NIGHTLY" clean -p magi_lints && cargo "+$NIGHTLY" test --no-fail-fast)
}

# --- script self-test -----------------------------------------------------------------------------

# A stand-in for a provisioning command: counts its invocations in $FAKE_COUNT and fails until
# it has been called $FAKE_SUCCEED_ON times (never succeeds when that is 0).
fake_install() {
  fi_count=$(($(cat "$FAKE_COUNT") + 1))
  printf '%s\n' "$fi_count" >"$FAKE_COUNT"
  [ "$FAKE_SUCCEED_ON" -ne 0 ] && [ "$fi_count" -ge "$FAKE_SUCCEED_ON" ]
}

# st_case <name> <expected "exit|count" or "exit"> <actual> <stderr file> <expected stderr text>
st_case() {
  if [ "$3" = "$2" ] && { [ -z "$5" ] || grep -qF "$5" "$4"; }; then
    printf 'ok    %s\n' "$1"
  else
    printf 'FAIL  %s: expected %s, got %s\n' "$1" "$2" "$3"
    [ -z "$5" ] || grep -qF "$5" "$4" || printf '      missing message: %s\n' "$5"
    ST_FAILED="$ST_FAILED
  $1"
  fi
}

run_script_self_test() {
  INSTALL_RETRY_SECONDS=0
  ST_DIR=$(mktemp -d)
  trap 'rm -rf "$ST_DIR"' EXIT
  ST_FAILED=""
  err="$ST_DIR/stderr"

  printf '[toolchain]\nchannel = "nightly-2026-08-20"\n' >"$ST_DIR/same.toml"
  rc=0; check_nightly_drift "$ST_DIR/same.toml" "nightly-2026-08-20" 2>"$err" || rc=$?
  st_case "nightly equal" "0" "$rc" "$err" ""

  printf '[toolchain]\nchannel = "nightly-2026-09-01"\n' >"$ST_DIR/other.toml"
  rc=0; check_nightly_drift "$ST_DIR/other.toml" "nightly-2026-08-20" 2>"$err" || rc=$?
  st_case "nightly different" "1" "$rc" "$err" "nightly drift"

  rc=0; check_dylint_version "cargo-dylint 5.0.0" "5.0.0" 2>"$err" || rc=$?
  st_case "version equal" "0" "$rc" "$err" ""

  rc=0; check_dylint_version "cargo-dylint 5.0.1" "5.0.0" 2>"$err" || rc=$?
  st_case "version different" "2" "$rc" "$err" "dylint version drift: installed 5.0.1, pinned 5.0.0"

  FAKE_COUNT="$ST_DIR/count"

  printf '0\n' >"$FAKE_COUNT"; FAKE_SUCCEED_ON=3
  rc=0; with_retries fake_install 2>"$err" || rc=$?
  st_case "retry that recovers" "0|3" "$rc|$(cat "$FAKE_COUNT")" "$err" ""

  printf '0\n' >"$FAKE_COUNT"; FAKE_SUCCEED_ON=0
  rc=0; with_retries fake_install 2>"$err" || rc=$?
  st_case "retries exhausted" "2|3" "$rc|$(cat "$FAKE_COUNT")" "$err" "fake_install"

  printf '0\n' >"$FAKE_COUNT"; FAKE_SUCCEED_ON=1
  rc=0; with_retries fake_install 2>"$err" || rc=$?
  st_case "success at the first attempt" "0|1" "$rc|$(cat "$FAKE_COUNT")" "$err" ""

  # The tools are built with the pinned nightly, never with the caller's default toolchain:
  # CI jobs default to the MSRV, which is older than cargo-dylint's own minimum rustc.
  ST_CARGO_ARGS="$ST_DIR/cargo-args"
  cargo() { printf '%s\n' "$*" >"$ST_CARGO_ARGS"; }
  rc=0; NIGHTLY="nightly-2000-01-01" DYLINT_VERSION="9.9.9" install_dylint_tools 2>"$err" || rc=$?
  unset -f cargo
  st_case "tools install on the pinned nightly" \
    "0|+nightly-2000-01-01 install --locked --force cargo-dylint@9.9.9 dylint-link@9.9.9" \
    "$rc|$(cat "$ST_CARGO_ARGS")" "$err" ""

  if [ -n "$ST_FAILED" ]; then
    printf 'run_dylint script self-test: FAIL in:%s\n' "$ST_FAILED"
    exit 1
  fi
  printf 'run_dylint script self-test: all cases passed\n'
}

# --- main -----------------------------------------------------------------------------------------

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"

MODE="${1:-}"
if [ "$MODE" = "--script-self-test" ]; then
  run_script_self_test
  exit 0
fi

NIGHTLY=$(read_pin ci/nightly-toolchain)
DYLINT_VERSION=$(read_pin ci/dylint-version)
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$DYLINT_BUILD_JOBS}"
export CARGO_TARGET_DIR="$ROOT/target/dylint-gate"

case "$MODE" in
  "") run_lints ;;
  --self-test) run_library_tests ;;
  --install) run_install ;;
  *) say "unknown option: $MODE"; exit 2 ;;
esac
