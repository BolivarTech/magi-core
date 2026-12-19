#!/usr/bin/env sh
# Author: Julian Bolivar
# Version: 5.0.0
# Date: 2026-12-19
#
# Hardening gate: fuzzes the parsers that read text this crate did not write, then runs the
# pure core under Miri.
#
# Usage:
#   sh ci/run_hardening.sh --profile milestone|release [--targets a,b|none] [--seconds N]
#   sh ci/run_hardening.sh --self-test
#
# Profiles: `milestone` fuzzes each target for MILESTONE_SECONDS, `release` for RELEASE_SECONDS.
# `--targets` narrows the fuzz targets (`none` runs no fuzz target and cannot be combined with
# names); Miri always runs its full scope. `--seconds` overrides the duration and marks the run
# as NOT hardening evidence: it exists to check the tooling, not to certify anything.
#
# Exit codes:
#   0  every target and Miri are green
#   1  a fuzz target or Miri found a defect (crash, panic, leak, timeout, UB, failing test),
#      whatever happened in the other stages
#   2  a tool or the configuration is missing or unusable, and no stage found a defect
#
# This is NOT part of `ci/run_all_checks.sh`: it needs a pinned nightly and takes minutes to
# hours. Only `--self-test` runs there: it compiles nothing, needs no nightly, and fixes the
# exit-code classification, the evidence line and the wiring preflight on temporary fixtures.
#
# The first line of the final table says what the run certifies, and it counts what ran, not
# what the profile promises: a paste of a closing run is checked for the `HARDENING EVIDENCE`
# prefix and for the number of targets its closing task requires.
#
# Windows: a short CARGO_TARGET_DIR (for example D:/t/h) avoids MAX_PATH failures at link time.
# The fuzz binaries load the AddressSanitizer runtime DLL of the MSVC toolchain; the script
# finds it and puts its directory first on PATH, and exits 2 when it cannot.
#
# Complexity: O(targets x seconds) of wall clock for the fuzz stage plus one Miri pass; the
# script's own work (wiring preflight, classification) is O(targets).

set -eu

MILESTONE_SECONDS=300
RELEASE_SECONDS=1800
LOG_TAIL_LINES=20
# The exit-code classification below was measured on this cargo-fuzz release. Moving it means
# re-measuring that classification.
CARGO_FUZZ_VERSION="0.13.2"
# Every filter must select at least one test: a libtest filter that matches nothing is not an
# error, so a renamed module would silently drop out of Miri's scope.
MIRI_MODULES="verdict_markers:: validate:: consensus:: finding_id:: backoff:: schema::"
# One list of the fuzz targets; `--targets` and the wiring preflight both read it.
FUZZ_TARGETS="verdict_extract parse_agent_response claude_parse_completion cli_parse_envelope cli_parse_completion openai_into_completion native_into_completion ollama_show_window ollama_tags_digest parse_retry_after openai_context_length"
# File-name prefixes libFuzzer gives to a saved reproducer.
ARTIFACT_PREFIXES="crash- leak- timeout- oom- slow-unit-"
ASAN_DLL="clang_rt.asan_dynamic-x86_64.dll"

# --- logging ------------------------------------------------------------------------------------

die2() {
  printf 'run_hardening: %s\n' "$1" >&2
  exit 2
}

# --- classification -----------------------------------------------------------------------------

# Prints the last LOG_TAIL_LINES lines of a log.
tail_of_log() {
  tail -n "$LOG_TAIL_LINES" "$1"
}

# classify_exit <target> <exit-code> <log> <artifacts-before> <artifacts-after>
#
# Sets CLS_CODE (0 green, 1 defect found, 2 tool or runtime problem) and CLS_NOTE (one line for
# the table; for code 2 also the log path and its tail). `cargo fuzz` exits 1 both for a crash
# and for a binary that never started, and on Windows a panic leaves no reproducer, so the
# decision reads the new artifacts first and the log second.
classify_exit() {
  cls_target=$1
  cls_rc=$2
  cls_log=$3
  cls_before=$4
  cls_after=$5
  CLS_CODE=0
  CLS_NOTE="ok"
  if [ "$cls_rc" -eq 0 ]; then
    return 0
  fi
  cls_new=""
  for cls_prefix in $ARTIFACT_PREFIXES; do
    cls_hit=$(grep -vxF -f "$cls_before" "$cls_after" | grep "^$cls_prefix" | head -n 1 || true)
    if [ -n "$cls_hit" ]; then
      cls_new=$cls_hit
      break
    fi
  done
  if [ -n "$cls_new" ]; then
    CLS_CODE=1
    CLS_NOTE="FAIL: $cls_new"
    return 0
  fi
  if grep -q 'panicked at' "$cls_log"; then
    CLS_CODE=1
    CLS_NOTE="FAIL: panic, no reproducer saved ($(grep -m 1 'panicked at' "$cls_log"))"
    return 0
  fi
  if grep -q 'deadly signal' "$cls_log"; then
    CLS_CODE=1
    CLS_NOTE="FAIL: deadly signal, no reproducer saved"
    return 0
  fi
  if grep -q 'exit code: 0xc0000409' "$cls_log"; then
    CLS_CODE=1
    CLS_NOTE="FAIL: panic, no reproducer saved (exit code 0xc0000409)"
    return 0
  fi
  cls_shown=$(sed -n 's/.*exit code: \(0x[0-9a-fA-F]*\).*/\1/p' "$cls_log" | head -n 1)
  if [ -z "$cls_shown" ]; then
    cls_shown=$cls_rc
  fi
  CLS_CODE=2
  CLS_NOTE="fuzz target $cls_target exited $cls_shown without a finding: tool or runtime problem
log: $cls_log
$(tail_of_log "$cls_log")"
  return 0
}

# merge_exit <exit-so-far> <exit-of-one-stage>
#
# Prints the run's exit code after one more stage: a defect (1) wins over a tool problem (2),
# which wins over green (0). A run that found a defect reports it even when another stage could
# not run.
merge_exit() {
  if [ "$1" -eq 1 ] || [ "$2" -eq 1 ]; then
    printf '1\n'
  elif [ "$1" -eq 2 ] || [ "$2" -eq 2 ]; then
    printf '2\n'
  else
    printf '0\n'
  fi
}

# evidence_line <profile> <targets-run> <seconds> <shortened 0|1>
#
# The first line of the final table. Derived from what ran, never from the arguments.
evidence_line() {
  ev_profile=$1
  ev_n=$2
  ev_seconds=$3
  ev_short=$4
  if [ "$ev_short" -eq 1 ]; then
    if [ "$ev_n" -eq 0 ]; then
      printf 'SHORTENED RUN — 0 fuzz targets — NOT hardening evidence\n'
    else
      printf 'SHORTENED RUN — %s fuzz targets × %s s — NOT hardening evidence\n' "$ev_n" "$ev_seconds"
    fi
  elif [ "$ev_n" -eq 0 ]; then
    printf 'HARDENING EVIDENCE — profile %s, 0 fuzz targets, miri full\n' "$ev_profile"
  else
    printf 'HARDENING EVIDENCE — profile %s, %s fuzz targets × %s s, miri full\n' \
      "$ev_profile" "$ev_n" "$ev_seconds"
  fi
}

# --- preflight ----------------------------------------------------------------------------------

# check_wiring <root> <targets>
#
# Verifies that every fuzz binary calls its own wrapper, that `fuzz/Cargo.toml` points each
# `[[bin]]` at its own file, and that no unlisted target exists. Prints the reason and returns 2
# on the first failure. A target copied from another and not renamed compiles, runs and reports
# `ok` without touching its target, which is what this exists to refuse.
check_wiring() {
  cw_root=$1
  cw_list=$2
  cw_manifest="$cw_root/fuzz/Cargo.toml"
  for cw_t in $cw_list; do
    cw_file="$cw_root/fuzz/fuzz_targets/$cw_t.rs"
    if [ ! -f "$cw_file" ] || ! grep -q "__fuzz::$cw_t(" "$cw_file" \
      || [ "$(grep -o '__fuzz::' "$cw_file" | wc -l | tr -d ' ')" -ne 1 ]; then
      printf 'fuzz target %s does not call its own wrapper\n' "$cw_t" >&2
      return 2
    fi
    if ! awk -v n="name = \"$cw_t\"" -v p="path = \"fuzz_targets/$cw_t.rs\"" '
      { sub(/\r$/, "") }
      found == 1 { if ($0 == p) ok = 1; found = 0 }
      $0 == n { found = 1 }
      END { exit ok ? 0 : 1 }' "$cw_manifest"; then
      printf 'fuzz [[bin]] %s does not point at fuzz_targets/%s.rs\n' "$cw_t" "$cw_t" >&2
      return 2
    fi
  done
  for cw_path in "$cw_root"/fuzz/fuzz_targets/*.rs; do
    [ -e "$cw_path" ] || continue
    cw_base=$(basename "$cw_path" .rs)
    case " $cw_list " in
      *" $cw_base "*) ;;
      *)
        printf 'unlisted fuzz target %s\n' "$(basename "$cw_path")" >&2
        return 2
        ;;
    esac
  done
  return 0
}

# check_fuzz_version <`cargo fuzz --version` output> <pinned version>
#
# Returns 2 when the installed cargo-fuzz is not the version the classification was measured on.
check_fuzz_version() {
  cv_installed=$(printf '%s\n' "$1" | awk 'NR == 1 { print $2 }')
  if [ "$cv_installed" != "$2" ]; then
    printf 'cargo-fuzz %s installed, run_hardening.sh pins %s: the exit-code classification was measured on the pinned version; run: cargo install cargo-fuzz --version %s --locked\n' \
      "$cv_installed" "$2" "$2" >&2
    return 2
  fi
  return 0
}

# check_miri_filters <log> <modules>
#
# Returns 2 when a module prefix selected no test in the Miri log.
check_miri_filters() {
  cm_log=$1
  for cm_p in $2; do
    cm_n=$(grep -c "^test $cm_p" "$cm_log" || true)
    if [ "${cm_n:-0}" -eq 0 ]; then
      printf 'miri filter %s matched no test: the module moved or was renamed; update MIRI_MODULES\n' "$cm_p" >&2
      return 2
    fi
  done
  return 0
}

# On Windows the fuzz binaries need the AddressSanitizer runtime DLL on PATH. Prepends its
# directory, or exits 2 when it cannot be found.
prepare_asan_path() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) ;;
    *) return 0 ;;
  esac
  pa_dir=""
  if [ -n "${VCToolsInstallDir:-}" ]; then
    pa_base=$VCToolsInstallDir
    command -v cygpath >/dev/null 2>&1 && pa_base=$(cygpath -u "$pa_base")
    [ -f "$pa_base/bin/Hostx64/x64/$ASAN_DLL" ] && pa_dir="$pa_base/bin/Hostx64/x64"
  fi
  if [ -z "$pa_dir" ]; then
    pa_vswhere="$(printenv 'ProgramFiles(x86)')/Microsoft Visual Studio/Installer/vswhere.exe"
    if [ -x "$pa_vswhere" ]; then
      pa_install=$("$pa_vswhere" -latest -property installationPath | tr -d '\r')
      command -v cygpath >/dev/null 2>&1 && pa_install=$(cygpath -u "$pa_install")
      pa_hit=$(ls -d "$pa_install"/VC/Tools/MSVC/*/bin/Hostx64/x64 2>/dev/null | sort | tail -n 1 || true)
      if [ -n "$pa_hit" ] && [ -f "$pa_hit/$ASAN_DLL" ]; then
        pa_dir=$pa_hit
      fi
    fi
  fi
  if [ -z "$pa_dir" ]; then
    die2 "ASan runtime DLL not found: looked under VCToolsInstallDir and through vswhere for $ASAN_DLL"
  fi
  if [ "${MAGI_HARDENING_SKIP_ASAN_PATH:-}" = "1" ]; then
    echo "MAGI_HARDENING_SKIP_ASAN_PATH=1: ASan runtime directory not prepended to PATH (classification self-check only)" >&2
    return 0
  fi
  PATH="$pa_dir:$PATH"
  export PATH
}

# --- self-test ----------------------------------------------------------------------------------

# Runs the classification, the evidence line and the preflight over fixtures built in a
# temporary directory. Expectations are literals written here, never derived from the functions.
self_test() {
  st_tmp=$(mktemp -d)
  trap 'rm -rf "$st_tmp"' EXIT
  st_fail=0
  : >"$st_tmp/none"
  printf 'crash-abc\n' >"$st_tmp/with_crash"
  : >"$st_tmp/ok.log"
  printf "thread '<unnamed>' panicked at src/x.rs:1:1\n" >"$st_tmp/panic.log"
  printf 'Error: Fuzz target exited with exit code: 0xc0000409\n' >"$st_tmp/c09.log"
  printf '==1== ERROR: libFuzzer: deadly signal\n' >"$st_tmp/sig.log"
  printf 'Error: Fuzz target exited with exit code: 0xc0000135\n' >"$st_tmp/dll.log"

  st_expect() { # <case> <expected> <actual>
    if [ "$2" != "$3" ]; then
      printf 'self-test FAIL: %s: expected [%s], got [%s]\n' "$1" "$2" "$3" >&2
      st_fail=1
    fi
  }
  st_contains() { # <case> <needle> <haystack>
    case "$3" in
      *"$2"*) ;;
      *)
        printf 'self-test FAIL: %s: [%s] does not contain [%s]\n' "$1" "$3" "$2" >&2
        st_fail=1
        ;;
    esac
  }

  classify_exit t 1 "$st_tmp/ok.log" "$st_tmp/none" "$st_tmp/with_crash"
  st_expect "new artifact" 1 "$CLS_CODE"
  st_contains "new artifact" "crash-abc" "$CLS_NOTE"
  classify_exit t 1 "$st_tmp/panic.log" "$st_tmp/none" "$st_tmp/none"
  st_expect "panic without artifact" 1 "$CLS_CODE"
  st_contains "panic without artifact" "panic, no reproducer saved" "$CLS_NOTE"
  classify_exit t 1 "$st_tmp/c09.log" "$st_tmp/none" "$st_tmp/none"
  st_expect "0xc0000409" 1 "$CLS_CODE"
  classify_exit t 1 "$st_tmp/sig.log" "$st_tmp/none" "$st_tmp/none"
  st_expect "deadly signal" 1 "$CLS_CODE"
  classify_exit t 1 "$st_tmp/dll.log" "$st_tmp/none" "$st_tmp/none"
  st_expect "missing DLL" 2 "$CLS_CODE"
  st_contains "missing DLL" "0xc0000135" "$CLS_NOTE"
  st_contains "missing DLL" "$st_tmp/dll.log" "$CLS_NOTE"
  classify_exit t 0 "$st_tmp/ok.log" "$st_tmp/none" "$st_tmp/none"
  st_expect "green" 0 "$CLS_CODE"

  st_expect "merge, green" 0 "$(merge_exit 0 0)"
  st_expect "merge, defect" 1 "$(merge_exit 0 1)"
  st_expect "merge, tool problem" 2 "$(merge_exit 0 2)"
  st_expect "merge, defect after tool problem" 1 "$(merge_exit 2 1)"
  st_expect "merge, tool problem after defect" 1 "$(merge_exit 1 2)"

  st_expect "evidence, profile" \
    'HARDENING EVIDENCE — profile milestone, 5 fuzz targets × 300 s, miri full' \
    "$(evidence_line milestone 5 300 0)"
  st_expect "evidence, zero" \
    'HARDENING EVIDENCE — profile milestone, 0 fuzz targets, miri full' \
    "$(evidence_line milestone 0 300 0)"
  st_expect "evidence, shortened" \
    'SHORTENED RUN — 1 fuzz targets × 5 s — NOT hardening evidence' \
    "$(evidence_line milestone 1 5 1)"

  mkdir -p "$st_tmp/toy/fuzz/fuzz_targets"
  printf 'fn main() { __fuzz::b(data); }\n' >"$st_tmp/toy/fuzz/fuzz_targets/a.rs"
  printf '[[bin]]\nname = "a"\npath = "fuzz_targets/a.rs"\n' >"$st_tmp/toy/fuzz/Cargo.toml"
  st_out=$(check_wiring "$st_tmp/toy" "a" 2>&1) && st_rc=0 || st_rc=$?
  st_expect "preflight" 2 "$st_rc"
  st_contains "preflight" "fuzz target a does not call its own wrapper" "$st_out"

  st_out=$(check_fuzz_version "cargo-fuzz 0.13.2" "0.13.2" 2>&1) && st_rc=0 || st_rc=$?
  st_expect "same version" 0 "$st_rc"
  st_out=$(check_fuzz_version "cargo-fuzz 0.13.3" "0.13.2" 2>&1) && st_rc=0 || st_rc=$?
  st_expect "different version" 2 "$st_rc"
  st_contains "different version" "cargo-fuzz 0.13.3 installed, run_hardening.sh pins 0.13.2" "$st_out"

  : >"$st_tmp/miri_full.log"
  for st_p in $MIRI_MODULES; do
    printf 'test %stests::t ... ok\n' "$st_p" >>"$st_tmp/miri_full.log"
  done
  st_out=$(check_miri_filters "$st_tmp/miri_full.log" "$MIRI_MODULES" 2>&1) && st_rc=0 || st_rc=$?
  st_expect "miri, six filters" 0 "$st_rc"
  grep -v '^test backoff::' "$st_tmp/miri_full.log" >"$st_tmp/miri_gap.log" || true
  st_out=$(check_miri_filters "$st_tmp/miri_gap.log" "$MIRI_MODULES" 2>&1) && st_rc=0 || st_rc=$?
  st_expect "miri, empty filter" 2 "$st_rc"
  st_contains "miri, empty filter" "miri filter backoff:: matched no test" "$st_out"

  if [ "$st_fail" -ne 0 ]; then
    exit 1
  fi
  echo "run_hardening self-test: all cases passed"
  exit 0
}

# --- arguments ----------------------------------------------------------------------------------

PROFILE=""
TARGETS_ARG=""
SECONDS_ARG=""
while [ $# -gt 0 ]; do
  case "$1" in
    --self-test) self_test ;;
    --profile)
      [ $# -ge 2 ] || die2 "--profile needs milestone or release"
      PROFILE=$2
      shift 2
      ;;
    --targets)
      [ $# -ge 2 ] || die2 "--targets needs a comma-separated list or none"
      TARGETS_ARG=$2
      shift 2
      ;;
    --seconds)
      [ $# -ge 2 ] || die2 "--seconds needs a positive integer"
      SECONDS_ARG=$2
      shift 2
      ;;
    *) die2 "unknown argument: $1" ;;
  esac
done

case "$PROFILE" in
  milestone) PROFILE_SECONDS=$MILESTONE_SECONDS ;;
  release) PROFILE_SECONDS=$RELEASE_SECONDS ;;
  *) die2 "--profile must be milestone or release" ;;
esac

SHORTENED=0
RUN_SECONDS=$PROFILE_SECONDS
if [ -n "$SECONDS_ARG" ]; then
  case "$SECONDS_ARG" in
    '' | *[!0-9]*) die2 "--seconds must be a positive integer" ;;
  esac
  [ "$SECONDS_ARG" -gt 0 ] || die2 "--seconds must be a positive integer"
  RUN_SECONDS=$SECONDS_ARG
  SHORTENED=1
fi

if [ -z "$TARGETS_ARG" ]; then
  RUN_TARGETS=$FUZZ_TARGETS
elif [ "$TARGETS_ARG" = "none" ]; then
  RUN_TARGETS=""
else
  RUN_TARGETS=$(printf '%s' "$TARGETS_ARG" | tr ',' ' ')
  for t in $RUN_TARGETS; do
    case " $FUZZ_TARGETS " in
      *" $t "*) ;;
      *) die2 "unknown fuzz target: $t (none cannot be combined with names)" ;;
    esac
  done
fi

# --- tool preconditions -------------------------------------------------------------------------

[ -s ci/nightly-toolchain ] \
  || die2 "ci/nightly-toolchain missing or empty: the pinned nightly is a tool precondition"
NIGHTLY=$(tr -d '\r\n ' <ci/nightly-toolchain)
[ -n "$NIGHTLY" ] \
  || die2 "ci/nightly-toolchain missing or empty: the pinned nightly is a tool precondition"

command -v cargo-fuzz >/dev/null 2>&1 \
  || die2 "cargo-fuzz is not installed: cargo install cargo-fuzz --version $CARGO_FUZZ_VERSION --locked"
FUZZ_VERSION_OUT=$(cargo fuzz --version 2>&1) || die2 "cargo fuzz --version failed: $FUZZ_VERSION_OUT"
check_fuzz_version "$FUZZ_VERSION_OUT" "$CARGO_FUZZ_VERSION" || exit 2

check_wiring "." "$FUZZ_TARGETS" || exit 2

cargo "+$NIGHTLY" miri --version >/dev/null 2>&1 \
  || die2 "the miri component is missing for $NIGHTLY: rustup +$NIGHTLY component add miri rust-src"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
: >"$WORK/rows"
OVERALL=0
N_RUN=0

# --- fuzz stage ---------------------------------------------------------------------------------

if [ -n "$RUN_TARGETS" ]; then
  prepare_asan_path
fi
for t in $RUN_TARGETS; do
  N_RUN=$((N_RUN + 1))
  art="fuzz/artifacts/$t"
  ls -1 "$art" >"$WORK/before" 2>/dev/null || : >"$WORK/before"
  log="$WORK/$t.log"
  printf 'fuzz %s for %s s ...\n' "$t" "$RUN_SECONDS" >&2
  rc=0
  cargo "+$NIGHTLY" fuzz run "$t" -- "-max_total_time=$RUN_SECONDS" >"$log" 2>&1 || rc=$?
  ls -1 "$art" >"$WORK/after" 2>/dev/null || : >"$WORK/after"
  classify_exit "$t" "$rc" "$log" "$WORK/before" "$WORK/after"
  case "$CLS_CODE" in
    0) printf '%s | %s | ok\n' "$t" "$RUN_SECONDS" >>"$WORK/rows" ;;
    1)
      printf '%s | %s | %s\n' "$t" "$RUN_SECONDS" "$CLS_NOTE" >>"$WORK/rows"
      OVERALL=$(merge_exit "$OVERALL" 1)
      ;;
    *)
      printf '%s | %s | tool or runtime problem\n' "$t" "$RUN_SECONDS" >>"$WORK/rows"
      printf '%s\n' "$CLS_NOTE" >&2
      OVERALL=$(merge_exit "$OVERALL" 2)
      ;;
  esac
done

# --- Miri stage ---------------------------------------------------------------------------------

MIRI_LOG="$WORK/miri.log"
miri_rc=0
# shellcheck disable=SC2086 # MIRI_MODULES is a list of filters, split on purpose.
cargo "+$NIGHTLY" miri test --lib -- $MIRI_MODULES >"$MIRI_LOG" 2>&1 || miri_rc=$?
if [ "$miri_rc" -ne 0 ]; then
  printf 'miri | - | FAIL\n' >>"$WORK/rows"
  tail_of_log "$MIRI_LOG" >&2
  OVERALL=$(merge_exit "$OVERALL" 1)
elif check_miri_filters "$MIRI_LOG" "$MIRI_MODULES"; then
  printf 'miri | - | ok\n' >>"$WORK/rows"
else
  printf 'miri | - | filter matched no test\n' >>"$WORK/rows"
  OVERALL=$(merge_exit "$OVERALL" 2)
fi

# --- table --------------------------------------------------------------------------------------

evidence_line "$PROFILE" "$N_RUN" "$RUN_SECONDS" "$SHORTENED"
printf 'target | seconds | result\n'
cat "$WORK/rows"
exit "$OVERALL"
