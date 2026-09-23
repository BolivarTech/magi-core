# Graph Report - MAGI-Core  (2026-09-23)

## Corpus Check
- 206 files · ~475,522 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 9 file(s) not represented in the graph (top: (none) 6, .toml 1, .example 1)

## Summary
- 4490 nodes · 10484 edges · 351 communities (194 shown, 157 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 182 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `4de94850`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- rotation_integration.rs
- e2.rs
- consensus.rs
- validate.rs
- ReportConfig
- _
- migrate_openai_compat_constructors.py
- schema.rs
- ollama_wire.rs
- reqwest_as
- user_prompt.rs
- test_support.rs
- provider_url.rs
- Balthasar — The Pragmatist
- gen_magi_ref_prompts.py
- Caspar — The Critic
- Melchior — The Scientist
- Lineage
- payload.rs
- main.rs
- MAGI System Technical Documentation
- ollama.rs
- r7.rs
- .new
- proxy.rs
- AgentName
- magi_report_v0_3_1.json fixture
- make_output
- [0.5.0] - 2026-05-16
- verdict_markers.rs
- [0.2.0] - 2026-04-18
- report.rs
- [0.4.0] - 2026-05-16
- openai_compat.rs
- Changelog
- main
- .start
- RoutingMockProvider
- build_user_prompt
- RunResult
- e1.rs
- magi-core
- String
- VerdictExtractionError
- .new
- config.rs
- Quick Start
- _
- agent.rs
- reporting.rs
- Self
- [0.3.0] - 2026-04-18
- backoff.rs
- compose_transport_message
- Voting rules + confidence formula
- Evangelion MAGI origin (Naoko Akagi)
- MAGI System Technical Documentation
- Structured disagreement rationale
- Why three perspectives (not 2 or 5)
- .new
- prompts/mod.rs
- .parse
- r5.rs
- runner.rs
- paths.rs
- Manifest
- build_retry_prompt
- 6. Modes of Operation
- Model Rotation
- external_provider.rs
- .build
- .new
- Finding
- .leak
- Injection
- [3.1.0] - 2026-07-31
- 5. Data Schema and Consensus Protocol
- basic_analysis.rs
- String
- s15_degradation_is_honest
- digest_case
- .handle
- preflight.rs
- Duration
- Config
- TempDir
- .read_verdict_body
- fixtures.rs
- AssertionRow
- body_bounds.rs
- AgentOutput
- self_test
- sample_results
- RunContext
- StubCli
- provider.rs
- Debug
- stub_cli.rs
- Formatter
- ProviderError
- outcome.rs
- Debug
- ProviderProbe
- [1.1.0] - 2026-05-25
- BTreeMap
- Default
- .new
- Send
- Sync
- upstream_reqwest_contract.rs
- Into
- Option
- super
- check_readme_version.sh
- 4. Library Architecture
- BTreeMap
- Drop
- F
- HashMap
- P
- MAGI System — Complete Technical Documentation
- .response_contract
- Debug
- Duration
- LineageRegistry
- MagiError
- testkit.rs
- String
- CertificateFacts
- check_calibration.sh
- redacted
- .leak
- redacted
- redacted
- SpyProxy
- redacted
- redacted
- .leak
- redacted
- redacted
- .leak
- redacted
- redaction_negative.rs
- Option
- .default
- analyze_with
- decoupled_probe.rs
- Duration
- RunId
- LazyLock
- MockProvider
- [4.0.0] - 2026-08-24
- check_no_deprecated_ctors.sh
- ProviderError
- CompletionRecord
- pattern0strlit_bad.rs
- pattern0strlit_good.rs
- sync-fixtures.sh
- Drop
- Arc
- check_fixture_redaction.py
- ConfigError
- .load_or_fail
- finding_id.rs
- ProviderError
- .from_str
- openai_compat_reasoning.rs
- provider_url.rs
- AgentName
- serial
- pattern0nonterminal_good.rs
- .new_checked
- check_header_sync.py
- ollamaprovider
- mock_server.rs
- retry_template
- AtomicU32
- run_preflight_within
- ProviderResponse
- check_warn_once.sh
- rotation.rs
- AtomicUsize
- D
- smoke-certificate.md
- .new
- ee.rs
- Default
- Duration
- Error
- Formatter
- From
- claude_cli.rs
- common/mod.rs
- retry_helpers.rs
- Mutex
- run
- scenarios/mod.rs
- Option
- claude.rs
- run_sync_from
- mark_within_cap
- magi-smoke — the smoke harness
- .skip
- ProviderError
- .new
- compose_transport_message
- prelude.rs
- magi-core
- Result
- Self
- check_changelog_disclosures.py
- Send
- String
- RngLike
- [2.0.0] - 2026-07-25
- format_row
- normalize_newlines
- [3.0.1] - 2026-07-30
- .new
- String
- Client
- EventLog
- magi-smoke
- Debug
- pattern8bconst_bad.rs
- ProviderError
- Self
- Duration
- log_failure
- Formatter
- Instant
- Into
- Option
- Sync
- ProviderError
- ProviderUrl
- Duration
- .send
- described
- Result
- Self
- String
- Value
- Vec
- pattern8bnospace_bad.rs
- pattern8bnospace_good.rs
- ProviderRequest
- pattern8bcrate_good.rs
- Vec
- check_prose_artifacts.sh
- [1.0.0] - 2026-05-24
- infallible_to_box
- [4.1.0] - 2026-09-14
- empty_with
- ollama_native.rs
- BTreeMap
- Option
- Display
- Client
- CONTROL_WHITESPACE_RE
- Duration
- Into
- EC fixtures — captured responses from Ollama, both wire formats
- ProviderError
- ProviderUrl
- pattern7builderalias_bad.rs
- BTreeMap
- pattern7default_bad.rs
- pattern7default_good.rs
- BTreeSet
- Default
- .format_dissent
- weakened.rs
- Display
- Formatter
- Vec
- Result
- Instant
- 7. Design Philosophy
- Model Rotation
- Client
- Debug
- Duration
- [4.2.0] - 2026-09-23
- Formatter
- Instant
- Into
- Option
- ProviderError
- Result
- Vec
- balthasar_prompt
- ProviderError
- String
- LlmProvider
- Vec
- ProviderUrl
- Result
- Error
- Formatter
- From
- Instant
- Into
- Option
- Result
- Self
- String
- Vec
- Self
- String
- MagiReport
- Vec
- [1.0.1] - 2026-05-25
- [1.1.1] - 2026-07-17
- [3.2.0] - 2026-08-10
- check_pending.sh
- responsecontractcause
- Migrating from 3.2.0 to 4.0.0
- alias.rs
- check_packaged_consumer.sh

## God Nodes (most connected - your core abstractions)
1. `_` - 278 edges
2. `AgentName` - 90 edges
3. `_` - 82 edges
4. `blank_ctx()` - 60 edges
5. `RunContext` - 59 edges
6. `LlmProvider` - 58 edges
7. `MagiError` - 48 edges
8. `Assertion` - 46 edges
9. `MagiBuilder` - 44 edges
10. `Completion` - 42 edges

## Surprising Connections (you probably didn't know these)
- `an_external_failure_is_mage_local_and_never_trips_endpoint_down()` --calls--> `build_two_external_failing_no_fallback()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `test_5xx_condemns_but_does_not_abort_endpoint_down()` --calls--> `build_two_5xx_with_local_fallbacks()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `test_short_pool_yields_insufficient_agents_not_collapse()` --calls--> `build_two_failing_with_single_free_fallback()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `test_two_connection_failures_abort_with_endpoint_down()` --calls--> `build_two_network_failing_no_fallback()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1debug_good.rs → src/provider.rs

## Import Cycles
- None detected.

## Communities (351 total, 157 thin omitted)

### Community 0 - "rotation_integration.rs"
Cohesion: 0.10
Nodes (19): build_oversized_case(), build_schema_local_case(), build_trio_with_caspar(), a_seat_that_rotated_leaves_one_entry_per_model(), an_empty_completion_leaves_its_measurement_in_the_report(), an_external_failure_is_mage_local_and_never_trips_endpoint_down(), an_external_failure_rotates_the_seat_and_the_run_completes(), an_oversized_response_is_mage_local_and_the_run_completes() (+11 more)

### Community 1 - "e2.rs"
Cohesion: 0.04
Nodes (79): requestrecord, content_failure_detail(), CONVERGED_TOKEN_CEILING, erosion_ctx(), LEGACY_COMPAT_PATH, LIVE_FOOTPRINT, MEASURED_ZERO, NAME_ABORTS (+71 more)

### Community 2 - "consensus.rs"
Cohesion: 0.07
Nodes (85): clean_title, generate_finding_id, a_score_equal_to_epsilon_classifies_as_hold_deliberately(), agent(), Condition, CONFIDENCE_OF, ConsensusConfig, ConsensusEngine (+77 more)

### Community 3 - "validate.rs"
Cohesion: 0.07
Nodes (28): finding_with_title(), output_with_confidence(), output_with_findings(), Vec, test_validate_accepts_confidence_at_boundaries(), test_validate_accepts_finding_with_normal_title(), test_validate_accepts_valid_agent_output(), test_validate_mut_collapses_control_whitespace_in_titles() (+20 more)

### Community 4 - "ReportConfig"
Cohesion: 0.16
Nodes (11): Default, ReportConfig, .MIN_BANNER_WIDTH, ReportError, Result, test_new_checked_accepts_all_ascii_titles(), test_new_checked_rejects_banner_width_too_small(), test_new_checked_rejects_non_ascii_display_name() (+3 more)

### Community 5 - "_"
Cohesion: 0.04
Nodes (75): lookup_prompt, routingmockprovider, _, a_hanging_seat_degrades_the_run_within_the_given_ceiling(), a_missing_key_is_a_malformed_object(), a_probe_declaring_another_model_is_named_not_rejected(), a_probe_declaring_its_own_model_is_quiet(), a_probe_that_claims_nothing_is_checked_against_nothing() (+67 more)

### Community 6 - "migrate_openai_compat_constructors.py"
Cohesion: 0.14
Nodes (18): argparse, discover(), _find_matching_close_paren(), main(), Path, qualified_paths(), Return the index of the matching ``)`` starting from ``open_index``. Args:…, Split an argument list so the dialect can be inserted before the last arg.… (+10 more)

### Community 7 - "schema.rs"
Cohesion: 0.04
Nodes (17): make_output(), LazyLock, Regex, test_agent_name_btreeset_orders_alphabetically(), test_agent_name_usable_as_btreemap_key(), test_agent_output_conditional_is_not_dissenting_from_an_approve_verdict(), test_agent_output_effective_verdict_maps_conditional_to_approve(), test_agent_output_empty_findings_valid() (+9 more)

### Community 8 - "ollama_wire.rs"
Cohesion: 0.06
Nodes (32): a_backend_without_a_channel_declares_it_when_asked_to_reason(), a_control_the_model_ignored_is_declared_unsupported_on_the_native_wire(), a_native_empty_completion_carries_the_reasoning_it_burned(), a_native_empty_without_the_footprint_falls_back_to_empty_completion(), an_ignored_control_reaches_the_empty_completion_message(), an_overlong_done_reason_is_capped_as_it_is_deserialized(), disabled_with_no_thinking_is_a_measured_zero(), done_reason_body() (+24 more)

### Community 9 - "reqwest_as"
Cohesion: 0.07
Nodes (5): f(), f(), f(), f(), reqwest_as

### Community 10 - "user_prompt.rs"
Cohesion: 0.06
Nodes (8): invisible_and_separator_re, HEADER_RE, MAX_ERROR_CHARS, NEWLINE_RE, RETRY_FEEDBACK_DASH_VARIANTS, LazyLock, Regex, VERDICT_MARKER_TOKENS

### Community 11 - "test_support.rs"
Cohesion: 0.07
Nodes (50): common, current_agent_identity, an_absent_api_status_is_distinguishable_from_an_unreadable_one(), an_out_of_range_api_error_status_is_not_an_http_error(), an_oversized_envelope_result_is_capped_and_says_so(), test_parse_cli_output_error_flag_returns_process_error(), the_cli_status_is_classified_like_the_http_path(), the_in_band_diagnosis_is_labelled_and_capped_like_its_sibling() (+42 more)

### Community 12 - "provider_url.rs"
Cohesion: 0.10
Nodes (15): fmt, max_error_body_prefix_bytes, a_partial_read_stays_within_the_cap_including_its_marker(), BYTES_PER_TOKEN_CEILING, diagnostic_truncation_is_announced_and_utf8_safe(), diagnostic_under_the_cap_is_untouched(), mark_truncated(), mark_truncated_at_exactly_the_cap_still_cuts_and_marks() (+7 more)

### Community 13 - "Balthasar — The Pragmatist"
Cohesion: 0.17
Nodes (11): Balthasar — The Pragmatist, Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Output format (+3 more)

### Community 14 - "gen_magi_ref_prompts.py"
Cohesion: 0.15
Nodes (19): datetime, hashlib, os, pathlib, subprocess, sys, main(), Extract MAGI Python reference prompts to src/prompts_md/. Uses `git show… (+11 more)

### Community 15 - "Caspar — The Critic"
Cohesion: 0.17
Nodes (11): Caspar — The Critic, Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Output format (+3 more)

### Community 16 - "Melchior — The Scientist"
Cohesion: 0.17
Nodes (11): Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Melchior — The Scientist, Output format (+3 more)

### Community 17 - "Lineage"
Cohesion: 0.12
Nodes (17): OnceLock, empty(), EMPTY_LINEAGES, EMPTY_PROGRESS, empty_s(), Lineage, RegistryInner, RotationEvent (+9 more)

### Community 18 - "payload.rs"
Cohesion: 0.16
Nodes (25): a_root_that_exists_but_cannot_be_read_is_reported_while_an_absent_one_is_not(), a_subdirectory_that_cannot_be_read_is_an_error_not_a_silent_skip(), a_target_landing_inside_a_multibyte_character_still_returns_exactly_target_bytes(), an_entry_the_walk_cannot_read_is_an_error_not_a_dropped_file(), BOUNDARY_PAD, CAPACITY_HEADROOM_BYTES, collect_from_entries(), collect_rs() (+17 more)

### Community 19 - "main.rs"
Cohesion: 0.07
Nodes (33): a_genuine_skip_still_reports_exit_two(), a_healthy_run_can_reach_exit_zero(), a_run_that_could_not_start_is_never_a_verdict_about_the_crate(), a_scenario_filtered_out_by_no_backend_is_OUT_OF_SCOPE_not_omitted(), a_scenario_reading_one_run_never_sees_ANOTHER_runs_records(), absent_context(), BOTH_MODES_MARKER, CARGO_COLOUR_OFF (+25 more)

### Community 20 - "MAGI System Technical Documentation"
Cohesion: 0.40
Nodes (4): Exemption from CLAUDE.local.md §0.2 file-header rule, Local divergence from the pinned reference (F0, 2026-07-16), Regeneration, `src/prompts_md/` — Embedded prompt data

### Community 21 - "ollama.rs"
Cohesion: 0.11
Nodes (20): Client, ProviderProbe, a_mounted_prefix_survives_both_spellings(), a_root_that_really_ends_in_v1_is_read_as_the_prefix(), construction_keeps_the_real_credentials_on_the_authority(), every_accepted_spelling_yields_the_same_endpoints(), MAX_SHOW_BODY_BYTES, OllamaProvider (+12 more)

### Community 22 - "r7.rs"
Cohesion: 0.12
Nodes (33): CompletionTelemetry, CompletionEvidence, a_failed_completion_skips_naming_the_error(), both_dialect_scenarios_are_registered(), cut_at_the_cap(), evidence(), finish_label(), is_cut_at_the_cap() (+25 more)

### Community 23 - ".new"
Cohesion: 0.28
Nodes (13): Future, a_receipt_BEFORE_the_runs_is_refused_even_though_the_estimate_was_announced(), a_receipt_is_refused_when_the_intervals_do_not_MATCH_the_announced_runs(), a_run_that_ends_badly_is_still_measured_so_the_receipt_is_not_withheld(), backend_runs_of(), CostLedger, Default, Output (+5 more)

### Community 24 - "proxy.rs"
Cohesion: 0.07
Nodes (30): http_body_util, ACCEPT_ERROR_BACKOFF, accept_failure_action(), AcceptFailureAction, an_absurd_payload_target_does_not_overflow_the_recorded_body_cap(), BUILD_FAILED_BODY, CUT_BEFORE, HOP_BY_HOP_HEADERS (+22 more)

### Community 25 - "AgentName"
Cohesion: 0.07
Nodes (52): AbortHandle, DispatchOutcome, JoinError, a_mage_local_rotation_detail_says_what_happened_and_not_its_scope(), a_one_shot_warning_is_emitted_once_however_often_it_is_asked(), AbortGuard, agent_timeout_message(), all_cases() (+44 more)

### Community 27 - "make_output"
Cohesion: 0.40
Nodes (4): Adding a pair, One pair per ALTERNATIVE, not per rule, Redaction-gate fixtures, Verifying a change

### Community 28 - "[0.5.0] - 2026-05-16"
Cohesion: 0.25
Nodes (8): [0.5.0] - 2026-05-16, Added, Backward compatibility, Changed (breaking), Documentation, Performance, Pre-merge gates (CLAUDE.local.md §6), Test count

### Community 29 - "verdict_markers.rs"
Cohesion: 0.06
Nodes (6): is_marker_line(), normalize_line(), Cow, test_locate_block_argument_order_is_not_symmetric(), VERDICT_CLOSE, VERDICT_OPEN

### Community 30 - "[0.2.0] - 2026-04-18"
Cohesion: 0.29
Nodes (7): [0.2.0] - 2026-04-18, Added, Changed (breaking), Dependencies, Deprecated, Not included (deferred to v0.3.0), Security considerations

### Community 31 - "report.rs"
Cohesion: 0.08
Nodes (26): a_certificate_is_refused_over_a_table_that_established_nothing(), a_clean_tree_gets_the_certificate_written_at_cert_path(), a_dirty_tree_gets_no_certificate_not_a_caveated_one(), a_fixture_repository_is_removed_when_its_guard_drops(), a_timeout_refuses_the_certificate_and_a_skip_still_does_not(), CERT_PATH, FAIL_MARKER, fixture_repo_at() (+18 more)

### Community 32 - "[0.4.0] - 2026-05-16"
Cohesion: 0.29
Nodes (7): [0.4.0] - 2026-05-16, Added, Backward compatibility, Changed, Documentation, Performance, Test count

### Community 33 - "openai_compat.rs"
Cohesion: 0.04
Nodes (79): BudgetBearing, Debug, Instant, Into, Option, ProviderUrl, empty_completion_remedy(), cell() (+71 more)

### Community 34 - "Changelog"
Cohesion: 0.07
Nodes (27): [0.1.2] - 2026-04-05, [0.3.1] - 2026-04-19, [0.6.0] - 2026-05-21, [1.1.0] - 2026-05-25, [2.1.0] - 2026-07-27, [2.2.0] - 2026-07-27, [3.0.0] - 2026-07-30, [3.0.2] - 2026-07-30 (+19 more)

### Community 35 - "main"
Cohesion: 0.14
Nodes (24): build_outcome(), Cli, crate_version(), cycle_run(), FEATURE_MATRIX, git_commit(), main(), payload_size_target() (+16 more)

### Community 36 - ".start"
Cohesion: 0.12
Nodes (20): IntoIterator, a_backend_that_never_answers_is_cut_by_the_proxys_own_bound(), a_broken_response_read_is_not_answered_as_an_empty_success(), a_dropped_connection_reaches_the_client_as_a_network_error(), a_method_the_proxy_cannot_parse_is_not_forwarded_as_a_post(), a_poisoned_injection_lock_keeps_injecting_and_marks_degraded(), a_poisoned_registry_degrades_but_the_proxy_keeps_serving(), a_poisoned_registry_does_not_report_a_zero_watermark() (+12 more)

### Community 37 - "RoutingMockProvider"
Cohesion: 0.50
Nodes (3): leaky(), Error, String

### Community 38 - "build_user_prompt"
Cohesion: 0.14
Nodes (24): Sized, build_user_prompt(), fixed_nonce(), Result, Self, Vec, test_build_user_prompt_accepts_empty_content(), test_build_user_prompt_all_5_unicode_separators_positive_neutralization() (+16 more)

### Community 39 - "RunResult"
Cohesion: 0.17
Nodes (17): RunOutcome, attempts_for(), build_magi_against(), ErosionProbe, injected_agent(), ProviderKind, render_error(), Option (+9 more)

### Community 40 - "e1.rs"
Cohesion: 0.05
Nodes (94): completions_path, sha256_hex(), a_typed_crate_failure_is_a_verdict_about_the_crate(), an_unclassified_failure_is_read_as_the_crate_s(), blank_ctx(), CERT_PATH_SUFFIX, DEGRADED_REPORT_JSON, DEGRADED_REPORT_WITH_STRONG_LABEL_JSON (+86 more)

### Community 41 - "magi-core"
Cohesion: 0.11
Nodes (15): Architecture, Changelog, Consensus Labels, Contribution, Credentials in a provider URL, Example, Feature Flags, Features (+7 more)

### Community 42 - "String"
Cohesion: 0.19
Nodes (19): a_probe_answered_with_404_names_both_possible_causes_too(), a_probe_that_is_slow_names_both_possible_causes(), an_unsuccessful_status_is_not_described_as_a_successful_answer(), audit_published_package(), classify_probe_body(), harness_files_in_listing(), Inconclusive, listed_models() (+11 more)

### Community 43 - "VerdictExtractionError"
Cohesion: 0.16
Nodes (15): Fn, extract(), locate(), locate_block(), Display, Error, Formatter, Result (+7 more)

### Community 44 - ".new"
Cohesion: 0.17
Nodes (33): make_agent(), make_consensus(), test_agent_display_fallback_to_agent_name_methods(), test_agent_line_format(), test_banner_all_lines_are_exactly_banner_width(), test_banner_consensus_line_includes_split_for_go_with_caveats(), test_banner_labels_are_column_aligned_to_max_label_len(), test_banner_lines_are_exactly_52_bytes_wide() (+25 more)

### Community 45 - "config.rs"
Cohesion: 0.10
Nodes (19): AUTHORITY_TERMINATORS, b_happy(), b_injected(), b_large(), b_nobackend(), ENDPOINT_SCHEMES, ENV_LOCK, ENV_OVERRIDES (+11 more)

### Community 46 - "Quick Start"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 47 - "_"
Cohesion: 0.05
Nodes (9): _, MAX_CONTRACT_DETAIL_CHARS, MAX_ERROR_BODY_PREFIX_BYTES, MAX_EXTERNAL_MESSAGE_BYTES, REMEDY_PRESCRIBES, REMEDY_RULED_OUT, REMEDY_UNKNOWN, suffix() (+1 more)

### Community 48 - "agent.rs"
Cohesion: 0.08
Nodes (36): Agent, AGENT_FILES, agent_files_covers_every_agent_and_mode_with_distinct_names(), AgentFactory, ALL_MODES, lookup(), lookup_resolves_covered_pairs_and_rejects_uncovered_ones(), MockProvider (+28 more)

### Community 49 - "reporting.rs"
Cohesion: 0.05
Nodes (38): DedupFinding, ExtractionFailureCause, a_clean_run_gains_no_section_at_all(), a_fresh_record_measures_nothing_and_says_so(), a_report_from_before_this_version_also_gains_nothing(), a_report_from_the_previous_version_deserializes_as_none_not_zero(), a_report_with_no_completions_at_all_carries_no_key(), an_empty_pool_eligibility_is_still_written_to_the_wire() (+30 more)

### Community 52 - "[0.3.0] - 2026-04-18"
Cohesion: 0.33
Nodes (6): [0.3.0] - 2026-04-18, Added, Changed (breaking), Dependencies, Not included (deferred beyond v0.3.0), Security considerations

### Community 54 - "backoff.rs"
Cohesion: 0.15
Nodes (28): FnMut, CAP, fixed(), next_backoff(), parse_retry_after(), RETRY_AFTER_JITTER, RetryAfter, RetryClass (+20 more)

### Community 55 - "compose_transport_message"
Cohesion: 0.13
Nodes (14): P, Self, Error, cause_chain(), cause_chain_skips_the_top_level_error(), client_build_error(), compose_at_exactly_the_cap_is_kept_whole(), compose_caps_the_head_even_with_no_cause_chain() (+6 more)

### Community 62 - ".new"
Cohesion: 0.06
Nodes (49): Elapsed, JoinCounter, Receiver, a_completion_record_is_built_in_exactly_one_place(), a_crate_defect_aborts_even_when_the_quorum_is_reachable(), a_crate_defect_outranks_a_simultaneous_endpoint_outage(), a_crate_defect_records_nothing_because_its_report_will_not_exist(), a_timed_out_attempt_is_recorded_with_nothing_measured() (+41 more)

### Community 65 - "prompts/mod.rs"
Cohesion: 0.10
Nodes (16): ECHO_CANARY_RECOMMENDATION, ECHO_CANARY_SUMMARY, lookup_prompt(), BTreeMap, Option, Result, String, test_guard_and_parser_agree_on_the_same_block() (+8 more)

### Community 66 - ".parse"
Cohesion: 0.11
Nodes (22): Method, canonicalizing_does_not_touch_the_query_or_the_fragment(), debug_and_display_are_both_redacted(), ends_with_segment_is_case_sensitive_and_ignores_a_trailing_slash(), join_path_is_idempotent_over_trailing_slash(), join_path_preserves_fragment(), join_path_preserves_query_and_appends_segments(), joining_a_segment_keeps_the_real_credentials() (+14 more)

### Community 67 - "r5.rs"
Cohesion: 0.14
Nodes (27): errorclass, AGENT_BALTHASAR, AGENT_CASPAR, AGENT_MELCHIOR, both_endpoint_scenarios_are_registered(), FULL_TRIO, NAME_BLIP_REALLY_HAPPENED, NAME_DEAD_ENDPOINT_ABORTS (+19 more)

### Community 68 - "runner.rs"
Cohesion: 0.07
Nodes (29): prompts, SessionFacts, a_timed_out_run_reports_its_cap_verbatim(), BLIP_SEATS, cannot_test_is_a_skip_with_a_reason_not_a_silent_empty_result(), classify_error(), COMPAT_COMPLETIONS_PATH, COMPLETION_PATHS (+21 more)

### Community 69 - "paths.rs"
Cohesion: 0.22
Nodes (13): FEATURE_MATRIX_DIR, feature_matrix_target_dir(), metadata_target_dir(), nothing_the_harness_generates_lands_in_the_repo(), repo_root(), resolve_deepest_existing(), Path, PathBuf (+5 more)

### Community 70 - "Manifest"
Cohesion: 0.19
Nodes (9): FixtureAudit, FixtureEntry, FixtureSummary, Manifest, Option, String, Vec, the_end_of_run_count_names_both_classes() (+1 more)

### Community 72 - "build_retry_prompt"
Cohesion: 0.10
Nodes (21): build_retry_prompt(), String, test_build_retry_prompt_appends_feedback_block_exact_format(), test_build_retry_prompt_does_not_neutralize_midline_tokens(), test_build_retry_prompt_does_not_resanitize_content(), test_build_retry_prompt_feedback_block_after_end_delimiter(), test_build_retry_prompt_includes_seven_keys_list(), test_build_retry_prompt_neutralizes_dash_variant_retry_markers() (+13 more)

### Community 73 - "6. Modes of Operation"
Cohesion: 0.43
Nodes (6): fail(), fixture_meta(), prod_only(), self_test(), check_redaction.sh script, skeleton()

### Community 74 - "Model Rotation"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 75 - "external_provider.rs"
Cohesion: 0.18
Nodes (6): async_trait, describe(), main(), MinimalProvider, MyBackend, String

### Community 76 - ".build"
Cohesion: 0.09
Nodes (56): a_completion_that_failed_is_recorded_too(), a_degenerate_digest_pool_is_named_once_per_instance(), a_mage_local_failure_does_not_condemn_the_lineage_for_the_other_seats(), a_measured_candidate_keeps_the_strict_guard_quiet(), a_pool_exhausted_by_mixed_causes_is_not_named_degenerate(), a_run_with_no_cuts_still_records_one_entry_per_completion(), a_single_colliding_candidate_is_not_named_degenerate(), a_strict_guard_with_nothing_measured_warns_and_still_completes() (+48 more)

### Community 77 - ".new"
Cohesion: 0.13
Nodes (20): ClaudeCliProvider, Into, Self, Vec, test_build_args_includes_required_cli_flags(), test_new_claude_prefix_passes_through(), test_new_haiku_maps_to_claude_haiku_model(), test_new_invalid_model_returns_auth_error() (+12 more)

### Community 78 - "Finding"
Cohesion: 0.17
Nodes (11): Ord, Ordering, PartialOrd, Finding, Display, Into, Option, Self (+3 more)

### Community 80 - "Injection"
Cohesion: 0.14
Nodes (16): Item, Iterator, a_redirect_is_relayed_verbatim_and_never_followed(), claims_drop(), Injection, model_of(), names_model(), Arc (+8 more)

### Community 81 - "[3.1.0] - 2026-07-31"
Cohesion: 0.40
Nodes (5): [3.1.0] - 2026-07-31, Changed, Documented, Fixed, Security

### Community 82 - "5. Data Schema and Consensus Protocol"
Cohesion: 0.40
Nodes (3): redacted(), String, X

### Community 83 - "basic_analysis.rs"
Cohesion: 0.29
Nodes (14): create_provider(), main(), parse_mode(), print_usage(), ProviderArgs, read_input(), Arc, Box (+6 more)

### Community 84 - "String"
Cohesion: 0.25
Nodes (16): Candidate, cap(), cap_with_window(), caps_map(), digest_case_self(), digest_case_two_active(), digest_collision(), empty_wr() (+8 more)

### Community 85 - "s15_degradation_is_honest"
Cohesion: 0.15
Nodes (27): a_fired_injection(), e1_contains_exactly_the_scenarios_valid_against_3_2_0(), e1_scenarios(), render_combinations(), report_from(), Into, Option, String (+19 more)

### Community 86 - "digest_case"
Cohesion: 0.13
Nodes (23): a_pool_exhausted_by_collisions_alone_is_recorded_as_degenerate(), a_pool_exhausted_by_mixed_causes_is_not_degenerate(), a_recorded_degenerate_pool_survives_a_later_healthy_pass(), a_single_colliding_candidate_is_not_a_degenerate_pool(), ae(), AgentRotationState, digest_case(), policy() (+15 more)

### Community 87 - ".handle"
Cohesion: 0.23
Nodes (14): B, Bytes, HeaderMap, Incoming, ProxyBody, boxed(), build_failed(), fixed() (+6 more)

### Community 88 - "preflight.rs"
Cohesion: 0.06
Nodes (49): seat, a_backend_holding_every_seat_model_passes_the_check(), a_config_that_is_not_a_full_trio_is_rejected_as_a_config_fault(), a_config_with_no_fallbacks_is_a_config_fault_not_a_crate_verdict(), a_config_with_one_fallback_is_a_config_fault_not_a_crate_verdict(), a_config_without_seats_is_rejected_by_name_in_the_config_step(), a_fallback_sharing_a_seats_lineage_is_rejected(), a_fallback_sharing_a_seats_model_is_rejected() (+41 more)

### Community 89 - "Duration"
Cohesion: 0.10
Nodes (15): Arc, Duration, RetryClass, AbandonReason, attempts_for(), DEFAULT_BASE_DELAY, DEFAULT_CAP, DEFAULT_CLIENT_TIMEOUT (+7 more)

### Community 90 - "Config"
Cohesion: 0.16
Nodes (15): Budgets, Config, default_endpoint(), default_fallbacks(), default_payload_target(), default_probe_timeout(), default_run_payload(), default_seats() (+7 more)

### Community 91 - "TempDir"
Cohesion: 0.10
Nodes (22): AsRef, Deref, a_backend_listing_the_whole_trio_gets_past_the_backend_step(), a_listing_larger_than_the_cap_is_not_held_in_memory(), pid_is_alive(), sweep_stale_temps(), the_preflight_itself_refuses_a_seat_model_the_backend_does_not_list(), the_startup_sweep_removes_only_temps_whose_pid_is_dead() (+14 more)

### Community 92 - ".read_verdict_body"
Cohesion: 0.29
Nodes (5): body_cap(), Formatter, ProviderError, Result, send_composes_a_redacted_error_on_connection_failure()

### Community 93 - "fixtures.rs"
Cohesion: 0.10
Nodes (33): Deserialize, fixture_dir, a_file_on_disk_that_nobody_declares_is_an_orphan_too(), a_fixture_whose_hash_changed_is_rejected(), a_manifest_path_that_escapes_the_corpus_is_refused(), a_missing_fixtures_directory_is_reported_not_silently_clean(), a_nested_corpus_is_refused_because_the_walk_does_not_recurse(), a_readable_entry_is_still_crossed_against_the_manifest() (+25 more)

### Community 94 - "AssertionRow"
Cohesion: 0.13
Nodes (14): a_harness_fault_reports_the_cycle_run_it_actually_was(), a_row_that_belongs_to_no_run_is_not_attributed_to_one(), a_time_failure_renders_visibly_different_from_an_assertion_failure(), a_verdict_about_the_crate_outranks_our_own_failure_to_certify(), AssertionRow, both_renderers_carry_the_scenario_id_its_field_promises(), cycle_run_label(), CycleRun (+6 more)

### Community 95 - "body_bounds.rs"
Cohesion: 0.18
Nodes (17): tcplistener, a_chunked_probe_body_degrades_from_the_streaming_branch(), a_chunked_probe_body_under_the_cap_is_read_and_parsed(), a_probe_body_over_the_cap_degrades_instead_of_failing(), a_success_body_at_the_cap_is_read_whole(), a_success_body_over_the_cap_fails_rather_than_arriving_truncated(), a_verdict_body_that_is_not_utf8_fails_instead_of_being_mangled(), an_error_body_over_the_cap_keeps_its_prefix_and_announces_the_cut() (+9 more)

### Community 96 - "AgentOutput"
Cohesion: 0.23
Nodes (5): AgentOutput, Formatter, Result, Vec, Verdict

### Community 97 - "self_test"
Cohesion: 0.37
Nodes (17): _commit(), git(), _repo(), self_test(), absent_root(), broken_diff(), deleted(), modified() (+9 more)

### Community 98 - "sample_results"
Cohesion: 0.30
Nodes (15): a_certificate_that_cannot_name_its_subject_or_its_cost_is_refused(), a_certificate_that_could_not_be_written_never_replaces_the_verdict(), a_certificate_with_no_large_payload_row_says_so_instead_of_omitting_it(), a_corpus_over_the_unverified_threshold_warns_in_the_certificate(), a_run_with_a_failed_assertion_gets_no_certificate_at_all(), clean_repo(), render_certificate(), sample_facts() (+7 more)

### Community 99 - "RunContext"
Cohesion: 0.09
Nodes (45): runid, scenariostate, assert_that(), Assertion, BackendNeed, RunContext, Scenario, Source (+37 more)

### Community 100 - "StubCli"
Cohesion: 0.24
Nodes (6): Drop, PathBuf, Self, Value, StubCli, write_blocks_without_a_drainer()

### Community 101 - "provider.rs"
Cohesion: 0.04
Nodes (87): Mode, Range, a_529_is_retried_and_the_second_attempt_succeeds(), a_budget_inside_the_window_says_nothing(), a_budget_under_the_floor_is_still_reported(), a_limited_class_gets_two_attempts_not_four(), a_limited_class_stops_at_its_own_count_not_at_max_retries(), a_limited_count_above_the_general_one_is_reported() (+79 more)

### Community 103 - "Debug"
Cohesion: 0.40
Nodes (3): redacted(), String, X

### Community 104 - "stub_cli.rs"
Cohesion: 0.24
Nodes (10): fs, io, R, load_config(), main(), MID_WRITE_EXIT, read_exactly(), ExitCode (+2 more)

### Community 107 - "outcome.rs"
Cohesion: 0.05
Nodes (29): path, a_hookless_unwind_cannot_inherit_an_earlier_panics_attribution(), a_panic_inside_a_run_is_caught_and_attributed_instead_of_killing_the_harness(), a_run_that_finishes_is_returned_untouched(), classify_panic(), crate_under_test_packages(), every_harness_only_dep_is_ABSENT_from_the_crate_under_tests_own_graph(), exit_code() (+21 more)

### Community 109 - "ProviderProbe"
Cohesion: 0.10
Nodes (12): Barrier, FailingProbe, MockProbe, MockProvider, OverlapProbe, ProviderProbe, AtomicUsize, Formatter (+4 more)

### Community 110 - "[1.1.0] - 2026-05-25"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 112 - "Default"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 113 - ".new"
Cohesion: 0.24
Nodes (19): a_caller_holding_real_seat_state_produces_the_three_mid_run_causes(), a_seat_with_no_candidates_gets_an_empty_entry_not_a_missing_one(), a_spent_rotation_budget_is_reported_rather_than_read_as_eligible(), ActiveEntry, an_unmeasured_candidate_under_a_strict_guard_says_so(), cand(), EligibilityInputs, inputs() (+11 more)

### Community 114 - "Send"
Cohesion: 0.50
Nodes (4): build(), other(), ProviderError, Self

### Community 115 - "Sync"
Cohesion: 0.29
Nodes (7): Basic Usage, Cost Control with Complexity Gate, Custom System Prompts, Quick Start, The Output Contract, Using the Built-in Claude CLI Provider, With Builder

### Community 116 - "upstream_reqwest_contract.rs"
Cohesion: 0.36
Nodes (10): a_client_configured_the_way_this_crate_does_it_leaks_nothing(), authorization_is_stripped_across_origins(), authorization_survives_a_same_origin_redirect(), OK_RESPONSE, redirect_to(), Option, String, TcpListener (+2 more)

### Community 117 - "Into"
Cohesion: 0.38
Nodes (5): build(), ProviderError, Error, From, Self

### Community 118 - "Option"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 119 - "super"
Cohesion: 0.25
Nodes (6): Path, Result, String, STATUS_ARGS, status_porcelain(), super

### Community 121 - "check_readme_version.sh"
Cohesion: 0.46
Nodes (7): _case(), check(), manifest_version(), readme_mentions(), readme_requirements(), self_test(), check_readme_version.sh script

### Community 122 - "4. Library Architecture"
Cohesion: 0.40
Nodes (5): 4.1 Module Structure, 4.2 Dependency Flow, 4.3 Execution Pipeline, 4.4 Concurrency Model, 4. Library Architecture

### Community 123 - "BTreeMap"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 124 - "Drop"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 125 - "F"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 126 - "HashMap"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 127 - "P"
Cohesion: 0.40
Nodes (5): 5.1 Agent Output Schema, 5.2 Voting Rules, 5.3 Confidence Formula, 5.4 Findings Deduplication, 5. Data Schema and Consensus Protocol

### Community 128 - "MAGI System — Complete Technical Documentation"
Cohesion: 0.09
Nodes (22): 1.1 Context in the Series, 1.2 The Three Units, 1.3 Decision Mechanism, 1.4 The Philosophical Principle, 1.5 Why Structured Disagreement Works, 1. Origin: The MAGI Supercomputers from Evangelion, 2.1 Conceptual Mapping, 2.2 Why Three Perspectives and Not Two or Five (+14 more)

### Community 129 - ".response_contract"
Cohesion: 0.33
Nodes (5): Display, a_contract_detail_is_capped_at_the_declared_length(), a_contract_detail_under_the_cap_is_untouched(), a_multi_byte_contract_detail_is_cut_without_panicking(), ResponseContractCause

### Community 132 - "LineageRegistry"
Cohesion: 0.10
Nodes (17): a_candidate_with_a_measured_window_and_no_digest_still_rotates(), AgentSlotGuard, LineageRegistry, reg(), Arc, Drop, Mutex, test_5xx_does_not_count_toward_endpoint_down() (+9 more)

### Community 133 - "MagiError"
Cohesion: 0.17
Nodes (15): From, Lineage, MagiError, clean_title(), Default, Result, Self, String (+7 more)

### Community 134 - "testkit.rs"
Cohesion: 0.06
Nodes (41): a_backend_that_does_not_hold_the_probe_model_is_INCONCLUSIVE_not_clear(), a_broken_proxy_makes_the_preflight_say_cannot_test_not_failed(), a_cold_model_passes_on_the_second_probe_attempt(), an_endpoint_slow_every_time_still_reports_cannot_test(), ALWAYS_SLOW_DELAY, AlwaysSlowStub, block_comment_depth_after(), BulkStub (+33 more)

### Community 137 - "String"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 138 - "CertificateFacts"
Cohesion: 0.25
Nodes (9): CertificateFacts, iso_date_utc(), large_payload_priority(), NO_RUN, Option, String, run_label(), unresolved() (+1 more)

### Community 144 - "SpyProxy"
Cohesion: 0.11
Nodes (13): AtomicBool, a_broken_response_read_is_not_recorded_as_an_empty_answer(), a_query_does_not_change_which_endpoint_a_record_names(), Injected, records_the_full_request_body_by_hash_not_just_the_path(), RequestRecord, Client, Mutex (+5 more)

### Community 152 - "redaction_negative.rs"
Cohesion: 0.27
Nodes (15): a_query_secret_never_appears_in_debug_but_its_name_does(), assert_clean(), both_forms_in_one_url_are_both_redacted_in_debug(), credentials_never_appear_in_a_transport_error(), credentials_never_reach_the_serialized_report(), ollama_credentials_never_appear_in_a_completion_error(), ollama_credentials_never_appear_in_a_probe_error(), ollama_credentials_never_reach_the_serialized_report() (+7 more)

### Community 157 - ".default"
Cohesion: 0.19
Nodes (14): FnOnce, a_budget_beyond_the_ceiling_is_rejected_and_the_field_is_named(), a_zero_budget_names_the_budget_and_not_the_probe_timeout(), an_absurd_probe_timeout_is_a_named_config_error_not_an_overflow(), an_endpoint_carrying_a_credential_is_refused_and_the_refusal_does_not_echo_it(), an_endpoint_that_is_not_a_url_is_rejected_and_the_field_is_named(), env_scoped(), env_values_go_through_the_same_range_validation_as_file_values() (+6 more)

### Community 159 - "analyze_with"
Cohesion: 0.23
Nodes (15): a_recovered_run_is_not_aborted(), a_truly_dead_endpoint_still_aborts_fast(), an_unreachable_quorum_without_the_latch_is_not_endpoint_down(), analyze_with(), blip_then_recover(), dead_endpoint(), latch_after_first_join(), min_agents() (+7 more)

### Community 160 - "decoupled_probe.rs"
Cohesion: 0.23
Nodes (6): HostedModel, Option, ProviderError, Result, String, SidecarProbe

### Community 162 - "RunId"
Cohesion: 0.23
Nodes (11): RunId, run_with(), build_with_absurd_timings(), chat_request(), probe_is_in_scope(), probe_window(), Duration, Error (+3 more)

### Community 163 - "LazyLock"
Cohesion: 0.60
Nodes (5): FENCE_RE, LINE_BREAK_RE, LazyLock, Regex, STRIPPED_CATEGORIES_RE

### Community 165 - "[4.0.0] - 2026-08-24"
Cohesion: 0.25
Nodes (8): [4.0.0] - 2026-08-24, Added, Changed, Fixed, Migration, One story, not two: the completion budget and the time budget, Removed, The defect this release exists for

### Community 166 - "check_no_deprecated_ctors.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_no_deprecated_ctors.sh script

### Community 167 - "ProviderError"
Cohesion: 0.03
Nodes (48): AbandonReason, AtomicU32, AtomicUsize, D, ProviderError, Result, Formatter, Mutex (+40 more)

### Community 168 - "CompletionRecord"
Cohesion: 0.19
Nodes (19): FinishReason, ReasoningControl, a_clean_run_renders_no_completions_section_and_is_byte_identical(), a_completion_record_carries_the_control_that_was_asked_for(), a_disabled_control_with_a_measured_zero_is_reported(), absent_counts_render_as_a_dash_and_the_three_states_are_distinguishable(), CompletionRecord, completions_for() (+11 more)

### Community 169 - "pattern0strlit_bad.rs"
Cohesion: 0.50
Nodes (3): D, P, String

### Community 170 - "pattern0strlit_good.rs"
Cohesion: 0.50
Nodes (3): D, P, ProviderUrl

### Community 174 - "check_fixture_redaction.py"
Cohesion: 0.18
Nodes (14): check(), git_knows(), key_paths(), main(), Return the findings for one fixture file, as ``(rule, detail)`` pairs., Whether ``root`` is registered in HEAD: True, False, or None if git failed.…, Run the guard. Returns ``(exit_code, rule, lines)``. ``exit_code`` is 0 for…, Yield the qualified path of every key reachable from ``node``. Arrays are… (+6 more)

### Community 175 - "ConfigError"
Cohesion: 0.22
Nodes (6): ConfigError, every_declared_env_override_is_actually_handled(), representative_value_for(), Display, Formatter, Result

### Community 176 - ".load_or_fail"
Cohesion: 0.17
Nodes (11): a_correctly_spelled_override_still_loads(), a_file_that_is_still_illegal_once_every_override_is_applied_is_refused(), a_file_that_omits_seats_and_fallbacks_gets_the_built_in_ones(), a_file_value_an_override_rescues_is_judged_on_the_final_set_not_the_file_alone(), a_set_of_overrides_that_is_still_illegal_at_the_end_is_refused(), a_zero_timeout_is_rejected_and_the_field_is_named(), absent_file_yields_defaults_and_says_so(), an_unmatched_magi_smoke_var_is_rejected_and_named() (+3 more)

### Community 177 - "finding_id.rs"
Cohesion: 0.18
Nodes (16): serde, sha2, de_category(), de_opt_file(), de_opt_line(), FINDING_ID_HEX_LEN, generate_finding_id(), normalize_category() (+8 more)

### Community 179 - "ProviderError"
Cohesion: 0.27
Nodes (10): a_message_of_exactly_the_cap_is_kept_whole(), a_short_external_message_survives_untouched(), an_empty_external_message_is_kept_empty(), an_oversized_external_message_is_cut_and_says_so(), external_message(), ExternalErrorKind, ProviderError, the_kind_reaches_the_rendered_message() (+2 more)

### Community 180 - ".from_str"
Cohesion: 0.25
Nodes (5): EnvVarGuard, Drop, Self, the_example_file_matches_the_built_in_defaults(), unknown_field_is_a_parse_error_not_a_warning()

### Community 181 - "openai_compat_reasoning.rs"
Cohesion: 0.14
Nodes (3): FIX_C, FIX_H, OK_BODY

### Community 183 - "provider_url.rs"
Cohesion: 0.50
Nodes (3): leaky(), Error, String

### Community 186 - "serial"
Cohesion: 0.40
Nodes (3): P, String, serial

### Community 188 - ".new_checked"
Cohesion: 0.40
Nodes (3): leaky(), Error, String

### Community 191 - "check_header_sync.py"
Cohesion: 0.22
Nodes (12): changed_since(), check(), in_scope(), last_tag(), main(), parse_version(), Paths modified since ``tag``, with deletions filtered out. `--diff-filter=d`…, Run the guard. Returns ``(exit_code, lines)``. (+4 more)

### Community 193 - "mock_server.rs"
Cohesion: 0.25
Nodes (12): CapturedRequest, Arc, JoinHandle, Mutex, Option, String, Value, Vec (+4 more)

### Community 194 - "retry_template"
Cohesion: 0.25
Nodes (8): a_budget_cut_before_the_opening_marker_is_also_attributed_to_the_budget(), a_cut_that_was_not_the_budget_also_keeps_the_old_wording(), a_known_budget_cut_stops_asking_the_model_not_to_stop(), an_unterminated_of_unknown_cause_keeps_the_old_wording(), missing_markers_without_a_budget_cut_keeps_its_own_wording(), retry_template(), Option, the_malformed_object_cause_reaches_the_schema_template()

### Community 196 - "run_preflight_within"
Cohesion: 0.40
Nodes (7): an_absurd_preflight_budget_does_not_panic(), DEFAULT_PREFLIGHT_TIMEOUT, InstrumentedProbe, Duration, run_preflight_within(), the_preflight_keeps_the_other_half_too(), the_preflight_keeps_what_it_did_measure()

### Community 197 - "ProviderResponse"
Cohesion: 0.17
Nodes (10): X, ProviderError, Result, X, ProviderResponse, push_within_cap(), Option, Response (+2 more)

### Community 198 - "check_warn_once.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_warn_once.sh script

### Community 199 - "rotation.rs"
Cohesion: 0.08
Nodes (20): collections, CandidateEligibility, DEFAULT_MAX_ROTATIONS, DIGEST_COLLISION_REASON, ENDPOINT_DOWN_LINEAGE_THRESHOLD, extract_item(), IneligibilityCause, MAX_PREFLIGHT_CONCURRENCY (+12 more)

### Community 204 - "ee.rs"
Cohesion: 0.15
Nodes (28): Assertion, CompletionEvidence, CompletionRecord, MagiReport, ReasoningState, RunContext, Scenario, completion_or_skip() (+20 more)

### Community 210 - "claude_cli.rs"
Cohesion: 0.07
Nodes (49): asyncwriteext, command, is_retryable, a_parse_failure_does_not_carry_the_whole_offending_value(), a_prefix_longer_than_the_cap_is_itself_capped(), an_envelope_without_a_stop_reason_leaves_finish_none(), an_unknown_stop_reason_is_not_mapped_to_stop(), ApiErrorStatus (+41 more)

### Community 211 - "common/mod.rs"
Cohesion: 0.10
Nodes (26): atomic, claudecliprovider, cli_stub, TcpStream, accept_one(), bind_loopback(), DEADLINE, DRAIN (+18 more)

### Community 212 - "retry_helpers.rs"
Cohesion: 0.28
Nodes (8): captured_warnings, scriptprovider, captured_warnings(), F, Vec, captured_warnings_sees_a_warning_that_was_emitted(), captured_warnings_stays_empty_when_nothing_warns(), with_config_actually_emits_the_dangerous_settings_warnings()

### Community 214 - "run"
Cohesion: 0.13
Nodes (21): Announcement, check_lock_is_tracked(), check_workspace_isolation(), no_backend_skips_the_backend_steps_and_nothing_else(), preflight_step_order(), PreflightError, raise_proxy(), Debug (+13 more)

### Community 215 - "scenarios/mod.rs"
Cohesion: 0.22
Nodes (7): e1_scenarios, e2_scenarios, e_scenarios, ee_scenarios, f_scenarios, r5_scenarios, r7_scenarios

### Community 217 - "claude.rs"
Cohesion: 0.06
Nodes (48): Completion, CompletionConfig, LlmProvider, a_non_text_block_with_a_normal_ending_is_not_reported_as_a_budget_cut(), a_non_text_contract_failure_names_the_shape_it_saw(), a_present_but_empty_thinking_payload_is_a_measured_zero_like_the_other_wire(), a_redacted_block_beside_a_readable_one_is_not_a_complete_measurement(), a_verdict_in_a_later_text_block_survives_an_empty_or_null_earlier_one() (+40 more)

### Community 218 - "run_sync_from"
Cohesion: 0.36
Nodes (8): a_sync_that_cannot_finish_leaves_the_tracked_manifest_alone(), Output, PathBuf, run_sync_from(), sync_fixtures_creates_nothing_beside_the_fixture_directory(), sync_fixtures_writes_the_same_place_from_any_directory(), sync_script_replica(), the_tracked_manifest_is_what_the_script_generates()

### Community 219 - "mark_within_cap"
Cohesion: 0.25
Nodes (8): mark_within_cap(), mark_within_cap_at_budget_minus_one_stays_uncut(), mark_within_cap_at_exactly_the_marker_length(), mark_within_cap_at_the_budget_stays_uncut(), mark_within_cap_cuts_on_a_char_boundary_and_reserves_the_marker(), mark_within_cap_marks_even_when_the_text_fits(), mark_within_cap_one_over_the_budget_cuts_by_one_byte(), mark_within_cap_survives_a_cap_smaller_than_the_marker()

### Community 220 - "magi-smoke — the smoke harness"
Cohesion: 0.10
Nodes (20): 10. `cargo audit` for the harness, 11.1 The captured measurements this harness is calibrated against, 11. The reproduction that justifies the harness, 1. Three exit codes, and the difference between two of them, 2. Two dependency modes, 3. What the proxy does, and why its red is never the crate's, 4. The contention probe, and its declared scope, 5. Where it fits in the cycle (+12 more)

### Community 221 - ".skip"
Cohesion: 0.29
Nodes (4): an_assertion_that_could_not_be_tested_carries_its_reason(), Into, Self, RunContext<'static>

### Community 222 - "ProviderError"
Cohesion: 0.40
Nodes (4): build(), ProviderError, From, Self

### Community 223 - ".new"
Cohesion: 0.11
Nodes (23): Beh, build_two_5xx_with_local_fallbacks(), build_two_external_failing_no_fallback(), build_two_failing_with_single_free_fallback(), build_two_network_failing_no_fallback(), MockProbe, ok(), RoutingMockProvider (+15 more)

### Community 224 - "compose_transport_message"
Cohesion: 0.50
Nodes (3): Error, String, spawn_failure()

### Community 229 - "check_changelog_disclosures.py"
Cohesion: 0.24
Nodes (13): check(), _full_section(), main(), present(), The `## [version]` section, up to the next `## [`. ``None`` when absent., Whether ``token`` appears in ``text`` as a whole token, not a substring. `in`…, Split a version section into ``{heading: body}`` by its `###` headings. The…, Run the floor. Returns ``(exit_code, lines)``. (+5 more)

### Community 233 - "RngLike"
Cohesion: 0.20
Nodes (7): FastrandSource, FixedRng, RngLike, Send, test_fastrand_source_returns_distinct_values_across_calls(), test_fixed_rng_panics_when_exhausted(), VecDeque

### Community 235 - "[2.0.0] - 2026-07-25"
Cohesion: 0.50
Nodes (4): [2.0.0] - 2026-07-25, Added, BREAKING, Changed

### Community 236 - "format_row"
Cohesion: 0.40
Nodes (6): an_observation_renders_its_marker_and_its_measurement(), both_renderers_name_the_cap_that_was_exceeded_rather_than_an_overrun(), format_row(), row_to_json(), Value, state_marker()

### Community 237 - "normalize_newlines"
Cohesion: 0.24
Nodes (10): neutralize_headers(), normalize_newlines(), Cow, sanitize_error_for_retry_feedback(), strip_invisibles(), test_neutralize_headers_not_bypassed_by_mongolian_vowel_separator(), test_neutralize_headers_preserves_unmatched_lines_borrowed(), test_normalize_newlines_handles_empty_string() (+2 more)

### Community 238 - "[3.0.1] - 2026-07-30"
Cohesion: 0.50
Nodes (4): [3.0.1] - 2026-07-30, Changed, Fixed, Notes

### Community 239 - ".new"
Cohesion: 0.47
Nodes (5): Child, drain_stderr(), Result, run_against_a_hanging_backend(), run_where_the_first_response_fails_schema_and_the_retry_succeeds()

### Community 242 - "EventLog"
Cohesion: 0.13
Nodes (11): Attributes, Event, Field, Id, Metadata, Record, EventLog, FieldWriter (+3 more)

### Community 245 - "pattern8bconst_bad.rs"
Cohesion: 0.50
Nodes (4): build(), ProviderError, Self, sneak()

### Community 251 - "Self"
Cohesion: 0.17
Nodes (13): FallbackCandidate, FallbackPool, FallbackPoolBuilder, P, Self, test_duplicate_lineage_warns_but_builds(), test_empty_pool_is_valid_and_keeps_max_rotations(), test_push_probing_stores_both_views() (+5 more)

### Community 271 - "pattern8bnospace_bad.rs"
Cohesion: 0.50
Nodes (4): build(), ProviderError, Self, sneak()

### Community 272 - "pattern8bnospace_good.rs"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 273 - "ProviderRequest"
Cohesion: 0.22
Nodes (6): X, X, ProviderRequest, RequestBuilder, Self, T

### Community 274 - "pattern8bcrate_good.rs"
Cohesion: 0.50
Nodes (4): bound_it(), build(), ProviderError, Self

### Community 276 - "check_prose_artifacts.sh"
Cohesion: 0.57
Nodes (6): assert_no_whitespace_paths(), assert_roots_exist(), canonical_root(), scan(), scan_targets(), check_prose_artifacts.sh script

### Community 277 - "[1.0.0] - 2026-05-24"
Cohesion: 0.40
Nodes (5): [1.0.0] - 2026-05-24, Added, Changed (breaking), Notes, Security

### Community 278 - "infallible_to_box"
Cohesion: 0.20
Nodes (9): Infallible, ConnectionDropped, infallible_to_box(), Box, Display, Error, Formatter, Send (+1 more)

### Community 279 - "[4.1.0] - 2026-09-14"
Cohesion: 0.50
Nodes (4): [4.1.0] - 2026-09-14, Added, Changed, Deprecated

### Community 280 - "empty_with"
Cohesion: 0.33
Nodes (6): a_measured_zero_is_printed_not_omitted(), an_empty_completion_ends_with_the_reasoning_measurement_in_one_of_four_forms(), empty_with(), the_clause_is_appended_after_the_remedy(), the_message_never_carries_the_reasoning_text(), the_unsupported_clause_never_carries_the_reasoning_text_either()

### Community 287 - "CONTROL_WHITESPACE_RE"
Cohesion: 0.67
Nodes (4): CONTROL_WHITESPACE_RE, INVISIBLE_AND_SEPARATOR_RE, LazyLock, Regex

### Community 290 - "EC fixtures — captured responses from Ollama, both wire formats"
Cohesion: 0.29
Nodes (6): EC fixtures — captured responses from Ollama, both wire formats, Files, The cold-start experiment: **GO**, The two `Enabled`/`Unsupported` captures (Task 2, 4.2.0), The two `think: false` captures, and what they are evidence FOR, Two findings the experiment was not looking for

### Community 293 - "pattern7builderalias_bad.rs"
Cohesion: 0.28
Nodes (7): bare(), configured(), Client, also_configured(), configured(), Client, reqwest

### Community 299 - ".format_dissent"
Cohesion: 0.40
Nodes (4): Dissent, test_dissent_line_contains_summary_not_reasoning(), test_dissent_section_has_blank_line_after(), test_dissent_shows_one_line_per_dissenter()

### Community 301 - "weakened.rs"
Cohesion: 0.12
Nodes (15): A_MALFORMED_MARK, a_source_file_that_cannot_be_decoded_is_reported_too(), an_unreadable_path_is_reported_and_never_skipped(), COMMENT_OPENS, every_mark_outside_this_guards_own_fixtures_is_well_formed(), GUARD_OWN_FILE, MARK, Path (+7 more)

### Community 307 - "7. Design Philosophy"
Cohesion: 0.40
Nodes (5): 7.1 Dissent is a Feature, 7.2 Adversarial by Design, 7.3 Proportionality, 7.4 LLM-Agnostic Design, 7. Design Philosophy

### Community 308 - "Model Rotation"
Cohesion: 0.40
Nodes (5): Declaring a reasoning spelling for the OpenAI-compatible provider, Declaring fallbacks, Model Rotation, Ollama probe (feature `ollama`), What a rotation looks like

### Community 312 - "[4.2.0] - 2026-09-23"
Cohesion: 0.50
Nodes (4): [4.2.0] - 2026-09-23, Added, Changed, Documentation

### Community 320 - "balthasar_prompt"
Cohesion: 0.54
Nodes (8): balthasar_prompt(), caspar_prompt(), embedded_prompt_for(), melchior_prompt(), test_echo_canary_values_are_present_in_every_shipped_prompt(), test_prompts_match_pinned_reference_sha256(), test_shipped_prompts_satisfy_the_verdict_marker_contract(), the_embedded_prompts_match_the_sizes_the_rustdoc_publishes()

### Community 323 - "LlmProvider"
Cohesion: 0.07
Nodes (32): ComplexityGate, MockProbe, Send, a_replaced_provider_clears_the_probe_it_no_longer_matches(), CapturingMockProvider, contract_prompt(), default_provider(), HangingProvider (+24 more)

### Community 339 - "MagiReport"
Cohesion: 0.21
Nodes (19): AgentName, AgentOutput, AgentRotation, BTreeMap, BTreeSet, CandidateEligibility, Condition, ConsensusResult (+11 more)

### Community 341 - "[1.0.1] - 2026-05-25"
Cohesion: 0.67
Nodes (3): [1.0.1] - 2026-05-25, Fixed, Internal

### Community 342 - "[1.1.1] - 2026-07-17"
Cohesion: 0.67
Nodes (3): [1.1.1] - 2026-07-17, Changed, Fixed

### Community 343 - "[3.2.0] - 2026-08-10"
Cohesion: 0.67
Nodes (3): [3.2.0] - 2026-08-10, Added, Fixed

### Community 353 - "check_pending.sh"
Cohesion: 0.60
Nodes (5): resolve_self(), run_crossing(), self_test(), check_pending.sh script, six_crossings_test()

### Community 387 - "Migrating from 3.2.0 to 4.0.0"
Cohesion: 0.12
Nodes (16): 1. `complete()` returns `Completion`, not `String`, 2. `RotationKind` gains four variants and becomes `#[non_exhaustive]`, 3. `ProviderError::Http { status: 0 }` no longer exists, 4. `OllamaProvider` completes on `/api/chat`, 5. `CompletionConfig::max_tokens` defaults to `16_384`, 6. `MagiReport` gains `completions`, 7. The vendor termination vocabularies are fully translated, 8. `ClaudeProvider::parse_response` is gone (+8 more)

## Knowledge Gaps
- **517 isolated node(s):** `magi-core`, `Features`, `Basic Usage`, `With Builder`, `Custom System Prompts` (+512 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1474 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **157 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `_` connect `_` to `.response_contract`, `consensus.rs`, `validate.rs`, `schema.rs`, `user_prompt.rs`, `test_support.rs`, `AgentName`, `verdict_markers.rs`, `analyze_with`, `ProviderError`, `_`, `agent.rs`, `reporting.rs`, `.new`, `LlmProvider`, `runner.rs`, `rotation.rs`, `.build`, `common/mod.rs`, `prelude.rs`, `provider.rs`, `EventLog`, `super`?**
  _High betweenness centrality (0.116) - this node is a cross-community bridge._
- **Why does `_` connect `_` to `.response_contract`, `openai_compat.rs`, `prelude.rs`, `MagiError`, `_`, `ProviderError`, `CompletionRecord`, `test_support.rs`, `provider_url.rs`, `ee.rs`, `agent.rs`, `ProviderError`, `super`, `compose_transport_message`, `empty_with`, `Duration`, `mark_within_cap`?**
  _High betweenness centrality (0.026) - this node is a cross-community bridge._
- **Why does `AgentName` connect `AgentName` to `consensus.rs`, `LineageRegistry`, `schema.rs`, `test_support.rs`, `Lineage`, `RunResult`, `config.rs`, `ConfigError`, `agent.rs`, `.new`, `balthasar_prompt`, `prompts/mod.rs`, `LlmProvider`, `rotation.rs`, `.build`, `Finding`, `digest_case`, `.new`, `AgentOutput`, `RunContext`, `.new`?**
  _High betweenness centrality (0.025) - this node is a cross-community bridge._
- **What connects `magi-core`, `Features`, `Basic Usage` to the rest of the system?**
  _517 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `rotation_integration.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.09788359788359788 - nodes in this community are weakly interconnected._
- **Should `e2.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.03613445378151261 - nodes in this community are weakly interconnected._
- **Should `consensus.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07069320521619767 - nodes in this community are weakly interconnected._