#!/usr/bin/env sh
# Author: Julian Bolivar
# Version: 1.0.0
# Date: 2026-12-19
#
# Purpose: run the CLI provider tests that compile the Windows-only code paths (the prompt
# temp file's delete-on-close handle and the Windows-only test helpers). The `windows-cli`
# job of ci.yml and of release.yml both call this script, so the filter and the floor
# below exist once: an edit on one side cannot make the merge gate and the publish gate
# run different tests.
#
# Usage, from the repository root:
#   sh ci/run_windows_cli_tests.sh          the gating run
#   sh ci/run_windows_cli_tests.sh dacl     the informative DACL check
#
# A filter can go quietly hollow: rename the integration binary or a group of tests and
# the selection shrinks while the run stays green. So the gating run first counts what the
# filter selects and refuses to run below MIN_TESTS. When a test is deliberately removed,
# lower MIN_TESTS in the same commit; adding tests needs no change. Both runs also pass
# `--no-tests=fail`, so an empty selection is red whatever nextest's default is.
set -eu

FEATURES=claude-cli,test-utils
FILTER='(test(/claude_cli/) | binary(/claude_cli_integration/)) & !test(/temp_file_dacl_on_windows_/)'
DACL_FILTER='test(/temp_file_dacl_on_windows_/)'
# Measured on Windows on 2026-12-19: the filter selects 88 tests.
MIN_TESTS=88

mode=${1:-gate}
case "$mode" in
gate)
    listing=$(cargo nextest list --features "$FEATURES" -E "$FILTER" --message-format oneline)
    selected=$(printf '%s\n' "$listing" | grep -c . || true)
    if [ "$selected" -lt "$MIN_TESTS" ]; then
        echo "run_windows_cli_tests: the filter selects $selected tests, fewer than MIN_TESTS=$MIN_TESTS" >&2
        echo "  filter: $FILTER" >&2
        exit 1
    fi
    echo "run_windows_cli_tests: the filter selects $selected tests (floor $MIN_TESTS)"
    cargo nextest run --no-tests=fail --features "$FEATURES" -E "$FILTER"
    ;;
dacl)
    cargo nextest run --no-tests=fail --features "$FEATURES" -E "$DACL_FILTER"
    ;;
*)
    echo "run_windows_cli_tests: unknown mode '$mode' (expected: gate or dacl)" >&2
    exit 2
    ;;
esac
