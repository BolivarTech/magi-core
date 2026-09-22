# Graph Report - MAGI-Core  (2026-09-21)

## Corpus Check
- 206 files · ~473,276 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 9 file(s) not represented in the graph (top: (none) 6, .toml 1, .example 1)

## Summary
- 4434 nodes · 10466 edges · 275 communities (196 shown, 79 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 182 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `5cc9385f`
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
- .new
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
- rotation.rs
- magi_report_v0_3_1.json fixture
- make_output
- [0.5.0] - 2026-05-16
- verdict_markers.rs
- [0.2.0] - 2026-04-18
- report.rs
- [0.4.0] - 2026-05-16
- openai_compat.rs
- Changelog
- [1.0.0] - 2026-05-24
- test_support.rs
- RoutingMockProvider
- build_user_prompt
- [1.0.1] - 2026-05-25
- e1.rs
- magi-core
- .new
- VerdictExtractionError
- .new
- config.rs
- Quick Start
- _
- LlmProvider
- reporting.rs
- String
- [0.3.0] - 2026-04-18
- backoff.rs
- String
- Voting rules + confidence formula
- Evangelion MAGI origin (Naoko Akagi)
- MAGI System Technical Documentation
- Structured disagreement rationale
- Why three perspectives (not 2 or 5)
- Severity
- prompts/mod.rs
- .parse
- r5.rs
- runner.rs
- paths.rs
- Manifest
- build_retry_prompt
- 6. Modes of Operation
- Model Rotation
- AgentName
- .build
- .new
- Finding
- .leak
- tempdir_with
- [3.1.0] - 2026-07-31
- 5. Data Schema and Consensus Protocol
- decoupled_probe.rs
- ollama_native.rs
- s15_degradation_is_honest
- digest_case
- .handle
- preflight.rs
- .build_request_body
- complete_against_stub
- TempDir
- .read_verdict_body
- fixtures.rs
- AssertionRow
- body_bounds.rs
- .start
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
- ReasoningState
- ProviderProbe
- [1.1.0] - 2026-05-25
- BTreeMap
- Default
- 1. Origin: The MAGI Supercomputers from Evangelion
- Send
- Sync
- upstream_reqwest_contract.rs
- Into
- Option
- Injection
- check_readme_version.sh
- 4. Library Architecture
- BTreeMap
- Drop
- F
- HashMap
- P
- 7. Design Philosophy
- .external
- Debug
- Duration
- abandon
- mark_within_cap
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
- .skip
- FallbackPool
- .probe
- .injected_response
- ResponseContractCause
- Verdict
- LazyLock
- Option
- [4.0.0] - 2026-08-24
- check_no_deprecated_ctors.sh
- .complete
- CompletionRecord
- pattern0strlit_bad.rs
- pattern0strlit_good.rs
- sync-fixtures.sh
- Drop
- [3.0.2] - 2026-07-30
- check_fixture_redaction.py
- .new
- Completion
- finding_id.rs
- basic_analysis.rs
- pattern1pretty_good.rs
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
- ProviderResponse
- check_warn_once.sh
- cross_milestone.rs
- smoke-certificate.md
- .new
- super
- claude_cli.rs
- common/mod.rs
- run
- scenarios/mod.rs
- balthasar_prompt
- claude.rs
- .default
- Result
- magi-smoke — the smoke harness
- .fmt
- ProviderError
- .new
- compose_transport_message
- prelude.rs
- magi-core
- MockProvider
- check_changelog_disclosures.py
- LineageRegistry
- RngLike
- [2.0.0] - 2026-07-25
- normalize_newlines
- [3.0.1] - 2026-07-30
- EventLog
- magi-smoke
- pattern8bconst_bad.rs
- ProviderError
- .new
- log_failure
- MAGI System — Complete Technical Documentation
- Duration
- .send
- described
- pattern8bnospace_bad.rs
- pattern8bnospace_good.rs
- ProviderRequest
- pattern8bcrate_good.rs
- check_prose_artifacts.sh
- infallible_to_box
- [4.1.0] - 2026-09-14
- .response_contract
- RetryConfig
- empty_with
- EC fixtures — captured responses from Ollama, both wire formats
- pattern7builderalias_bad.rs
- pattern7default_bad.rs
- pattern7default_good.rs
- [0.6.0] - 2026-05-21
- weakened.rs
- [3.0.0] - 2026-07-30
- 2. Translation to the Software Engineering Domain
- 3. The Three Agents in Detail
- 6. Modes of Operation
- Model Rotation
- [1.1.0] - 2026-05-25
- [1.1.1] - 2026-07-17
- .with_dialect
- MagiBuilder
- format_row
- ProviderError
- MagiReport
- check_pending.sh
- responsecontractcause
- Migrating from 3.2.0 to 4.0.0
- alias.rs
- check_packaged_consumer.sh

## God Nodes (most connected - your core abstractions)
1. `_` - 278 edges
2. `AgentName` - 109 edges
3. `_` - 84 edges
4. `RunContext` - 65 edges
5. `LlmProvider` - 62 edges
6. `blank_ctx()` - 60 edges
7. `Assertion` - 51 edges
8. `Completion` - 50 edges
9. `MagiError` - 48 edges
10. `MagiReport` - 45 edges

## Surprising Connections (you probably didn't know these)
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1display_good.rs → src/provider.rs
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1pretty_good.rs → src/provider.rs
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1tostring_good.rs → src/provider.rs
- `test_short_pool_yields_insufficient_agents_not_collapse()` --calls--> `build_two_failing_with_single_free_fallback()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `test_two_connection_failures_abort_with_endpoint_down()` --calls--> `build_two_network_failing_no_fallback()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs

## Import Cycles
- None detected.

## Communities (275 total, 79 thin omitted)

### Community 0 - "rotation_integration.rs"
Cohesion: 0.09
Nodes (20): extractionfailurecause, build_oversized_case(), build_schema_local_case(), build_trio_with_caspar(), a_seat_that_rotated_leaves_one_entry_per_model(), an_empty_completion_leaves_its_measurement_in_the_report(), an_external_failure_is_mage_local_and_never_trips_endpoint_down(), an_external_failure_rotates_the_seat_and_the_run_completes() (+12 more)

### Community 1 - "e2.rs"
Cohesion: 0.04
Nodes (81): requestrecord, content_failure_detail(), CONVERGED_TOKEN_CEILING, e2_scenarios(), erosion_ctx(), LEGACY_COMPAT_PATH, LIVE_FOOTPRINT, MEASURED_ZERO (+73 more)

### Community 2 - "consensus.rs"
Cohesion: 0.07
Nodes (84): clean_title, generate_finding_id, a_score_equal_to_epsilon_classifies_as_hold_deliberately(), agent(), Condition, CONFIDENCE_OF, ConsensusConfig, ConsensusEngine (+76 more)

### Community 3 - "validate.rs"
Cohesion: 0.06
Nodes (44): clean_title(), CONTROL_WHITESPACE_RE, finding_with_title(), INVISIBLE_AND_SEPARATOR_RE, output_with_confidence(), output_with_findings(), Default, LazyLock (+36 more)

### Community 4 - "ReportConfig"
Cohesion: 0.14
Nodes (13): ReportConfig, .MIN_BANNER_WIDTH, ReportError, Default, Display, Formatter, Result, test_new_checked_accepts_all_ascii_titles() (+5 more)

### Community 5 - "_"
Cohesion: 0.05
Nodes (49): lookup_prompt, routingmockprovider, _, a_hanging_seat_degrades_the_run_within_the_given_ceiling(), a_missing_key_is_a_malformed_object(), a_wrong_type_is_also_malformed_object_not_invalid_json(), an_oversized_response_routes_to_its_own_mage_local_outcome(), build_with() (+41 more)

### Community 6 - "migrate_openai_compat_constructors.py"
Cohesion: 0.14
Nodes (18): argparse, discover(), _find_matching_close_paren(), main(), Path, qualified_paths(), Return the index of the matching ``)`` starting from ``open_index``. Args:…, Split an argument list so the dialect can be inserted before the last arg.… (+10 more)

### Community 7 - "schema.rs"
Cohesion: 0.04
Nodes (10): btreemap, make_output(), LazyLock, Regex, test_agent_output_conditional_is_not_dissenting_from_an_approve_verdict(), test_agent_output_effective_verdict_maps_conditional_to_approve(), test_agent_output_empty_findings_valid(), test_agent_output_is_dissenting_when_verdict_differs_from_the_given_one() (+2 more)

### Community 8 - "ollama_wire.rs"
Cohesion: 0.06
Nodes (42): reasoningstate, a_backend_without_a_channel_declares_it_when_asked_to_reason(), a_control_the_model_ignored_is_declared_unsupported_on_the_native_wire(), a_native_empty_completion_carries_the_reasoning_it_burned(), a_native_empty_without_the_footprint_falls_back_to_empty_completion(), an_ignored_control_reaches_the_empty_completion_message(), an_overlong_done_reason_is_capped_as_it_is_deserialized(), disabled_with_no_thinking_is_a_measured_zero() (+34 more)

### Community 9 - "reqwest_as"
Cohesion: 0.07
Nodes (3): f(), f(), reqwest_as

### Community 10 - "user_prompt.rs"
Cohesion: 0.06
Nodes (8): invisible_and_separator_re, HEADER_RE, MAX_ERROR_CHARS, NEWLINE_RE, RETRY_FEEDBACK_DASH_VARIANTS, LazyLock, Regex, VERDICT_MARKER_TOKENS

### Community 11 - ".new"
Cohesion: 0.13
Nodes (39): a_529_is_retried_and_the_second_attempt_succeeds(), a_limited_class_stops_at_its_own_count_not_at_max_retries(), a_mage_local_class_survives_the_attempt_cap_exit_too(), a_mage_local_class_survives_the_retry_loop_unwrapped(), a_present_retry_after_meets_the_attempt_cap_for_a_configured_http_class(), a_refused_redirect_is_mage_local_and_never_retried(), a_retry_after_that_is_too_long_abandons_with_the_incremented_count(), a_run_wide_class_still_comes_out_wrapped() (+31 more)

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
Cohesion: 0.14
Nodes (10): digest_collision(), Lineage, RotationEvent, RotationKind, Cow, Display, Formatter, From (+2 more)

### Community 18 - "payload.rs"
Cohesion: 0.16
Nodes (25): a_root_that_exists_but_cannot_be_read_is_reported_while_an_absent_one_is_not(), a_subdirectory_that_cannot_be_read_is_an_error_not_a_silent_skip(), a_target_landing_inside_a_multibyte_character_still_returns_exactly_target_bytes(), an_entry_the_walk_cannot_read_is_an_error_not_a_dropped_file(), BOUNDARY_PAD, CAPACITY_HEADROOM_BYTES, collect_from_entries(), collect_rs() (+17 more)

### Community 19 - "main.rs"
Cohesion: 0.06
Nodes (56): a_genuine_skip_still_reports_exit_two(), a_healthy_run_can_reach_exit_zero(), a_run_that_could_not_start_is_never_a_verdict_about_the_crate(), a_scenario_filtered_out_by_no_backend_is_OUT_OF_SCOPE_not_omitted(), a_scenario_reading_one_run_never_sees_ANOTHER_runs_records(), absent_context(), BOTH_MODES_MARKER, build_outcome() (+48 more)

### Community 20 - "MAGI System Technical Documentation"
Cohesion: 0.40
Nodes (4): Exemption from CLAUDE.local.md §0.2 file-header rule, Local divergence from the pinned reference (F0, 2026-07-16), Regeneration, `src/prompts_md/` — Embedded prompt data

### Community 21 - "ollama.rs"
Cohesion: 0.07
Nodes (39): providerprobe, a_mounted_prefix_survives_both_spellings(), a_root_that_really_ends_in_v1_is_read_as_the_prefix(), construction_keeps_the_real_credentials_on_the_authority(), every_accepted_spelling_yields_the_same_endpoints(), MAX_SHOW_BODY_BYTES, OllamaProvider, OPENAI_COMPAT_PREFIX (+31 more)

### Community 22 - "r7.rs"
Cohesion: 0.12
Nodes (30): completiontelemetry, a_failed_completion_skips_naming_the_error(), both_dialect_scenarios_are_registered(), cut_at_the_cap(), evidence(), finish_label(), is_cut_at_the_cap(), NAME_DEFAULT_DIALECT_CUTS (+22 more)

### Community 23 - ".new"
Cohesion: 0.26
Nodes (14): Future, a_receipt_BEFORE_the_runs_is_refused_even_though_the_estimate_was_announced(), a_receipt_is_refused_when_the_intervals_do_not_MATCH_the_announced_runs(), a_run_that_ends_badly_is_still_measured_so_the_receipt_is_not_withheld(), backend_runs_of(), CostLedger, Default, Output (+6 more)

### Community 24 - "proxy.rs"
Cohesion: 0.07
Nodes (30): http_body_util, ACCEPT_ERROR_BACKOFF, accept_failure_action(), AcceptFailureAction, an_absurd_payload_target_does_not_overflow_the_recorded_body_cap(), BUILD_FAILED_BODY, CUT_BEFORE, HOP_BY_HOP_HEADERS (+22 more)

### Community 25 - "rotation.rs"
Cohesion: 0.08
Nodes (29): collections, a_caller_holding_real_seat_state_produces_the_three_mid_run_causes(), a_seat_with_no_candidates_gets_an_empty_entry_not_a_missing_one(), a_spent_rotation_budget_is_reported_rather_than_read_as_eligible(), ActiveEntry, an_unmeasured_candidate_under_a_strict_guard_says_so(), cand(), CandidateEligibility (+21 more)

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
Cohesion: 0.08
Nodes (26): a_body_without_choices_is_a_contract_failure_named_for_what_is_missing(), a_control_that_cannot_be_honoured_is_declared_even_when_reasoning_came_back(), a_control_that_was_never_put_on_the_wire_is_declared_unsupported(), a_filtered_reply_is_not_answered_with_raise_your_budget(), absent_usage_leaves_the_counters_unmeasured_rather_than_zero(), an_empty_completion_names_the_budget_that_cut_it(), BODY_AS_OF_4_2_0, COMPAT_BACKEND_NAME (+18 more)

### Community 34 - "Changelog"
Cohesion: 0.14
Nodes (14): [0.1.2] - 2026-04-05, [0.3.1] - 2026-04-19, [2.1.0] - 2026-07-27, [2.2.0] - 2026-07-27, [3.2.0] - 2026-08-10, Added, Added, Changed (+6 more)

### Community 35 - "[1.0.0] - 2026-05-24"
Cohesion: 0.40
Nodes (5): [1.0.0] - 2026-05-24, Added, Changed (breaking), Notes, Security

### Community 36 - "test_support.rs"
Cohesion: 0.10
Nodes (21): current_agent_identity, test_new_with_claudecode_env_returns_nested_session_error(), a_panicking_closure_restores_an_absent_variable_by_removing_it(), a_panicking_closure_still_restores_the_environment(), BAD_JSON, CAP_MARKER, CAPTURED_404, CAPTURED_SUCCESS (+13 more)

### Community 37 - "RoutingMockProvider"
Cohesion: 0.50
Nodes (3): leaky(), Error, String

### Community 38 - "build_user_prompt"
Cohesion: 0.14
Nodes (24): Sized, build_user_prompt(), fixed_nonce(), Result, Self, Vec, test_build_user_prompt_accepts_empty_content(), test_build_user_prompt_all_5_unicode_separators_positive_neutralization() (+16 more)

### Community 39 - "[1.0.1] - 2026-05-25"
Cohesion: 0.67
Nodes (3): [1.0.1] - 2026-05-25, Fixed, Internal

### Community 40 - "e1.rs"
Cohesion: 0.04
Nodes (107): sha256_hex(), a_typed_crate_failure_is_a_verdict_about_the_crate(), an_unclassified_failure_is_read_as_the_crate_s(), answered_probes(), blank_ctx(), CERT_PATH_SUFFIX, DEGRADED_REPORT_JSON, DEGRADED_REPORT_WITH_STRONG_LABEL_JSON (+99 more)

### Community 41 - "magi-core"
Cohesion: 0.13
Nodes (15): Architecture, Changelog, Consensus Labels, Contribution, Credentials in a provider URL, Example, Feature Flags, Features (+7 more)

### Community 42 - ".new"
Cohesion: 0.08
Nodes (40): Elapsed, JoinCounter, a_completion_record_is_built_in_exactly_one_place(), a_crate_defect_records_nothing_because_its_report_will_not_exist(), a_timed_out_attempt_is_recorded_with_nothing_measured(), echoed_example_response(), every_warning_owns_a_distinct_bit_inside_the_mask(), joined_before_abort() (+32 more)

### Community 43 - "VerdictExtractionError"
Cohesion: 0.16
Nodes (15): Fn, extract(), locate(), locate_block(), Display, Error, Formatter, Result (+7 more)

### Community 44 - ".new"
Cohesion: 0.20
Nodes (30): make_agent(), make_consensus(), test_agent_display_fallback_to_agent_name_methods(), test_agent_line_format(), test_banner_all_lines_are_exactly_banner_width(), test_banner_consensus_line_includes_split_for_go_with_caveats(), test_banner_labels_are_column_aligned_to_max_label_len(), test_banner_lines_are_exactly_52_bytes_wide() (+22 more)

### Community 45 - "config.rs"
Cohesion: 0.04
Nodes (71): Deserialize, FnOnce, a_budget_beyond_the_ceiling_is_rejected_and_the_field_is_named(), a_correctly_spelled_override_still_loads(), a_file_that_is_still_illegal_once_every_override_is_applied_is_refused(), a_file_that_omits_seats_and_fallbacks_gets_the_built_in_ones(), a_file_value_an_override_rescues_is_judged_on_the_final_set_not_the_file_alone(), a_set_of_overrides_that_is_still_illegal_at_the_end_is_refused() (+63 more)

### Community 46 - "Quick Start"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 47 - "_"
Cohesion: 0.05
Nodes (8): _, MAX_CONTRACT_DETAIL_CHARS, MAX_ERROR_BODY_PREFIX_BYTES, MAX_EXTERNAL_MESSAGE_BYTES, REMEDY_PRESCRIBES, REMEDY_RULED_OUT, REMEDY_UNKNOWN, TRUNCATION_MARKER

### Community 48 - "LlmProvider"
Cohesion: 0.07
Nodes (40): Agent, AGENT_FILES, agent_files_covers_every_agent_and_mode_with_distinct_names(), AgentFactory, ALL_MODES, lookup(), lookup_resolves_covered_pairs_and_rejects_uncovered_ones(), MockProvider (+32 more)

### Community 49 - "reporting.rs"
Cohesion: 0.05
Nodes (40): a_clean_run_gains_no_section_at_all(), a_completion_record_carries_the_control_that_was_asked_for(), a_fresh_record_measures_nothing_and_says_so(), a_report_from_before_this_version_also_gains_nothing(), a_report_from_the_previous_version_deserializes_as_none_not_zero(), a_report_with_no_completions_at_all_carries_no_key(), an_empty_pool_eligibility_is_still_written_to_the_wire(), an_exceeded_run_gains_exactly_one_section_naming_both_numbers() (+32 more)

### Community 50 - "String"
Cohesion: 0.20
Nodes (20): a_probe_that_is_slow_names_both_possible_causes(), audit_published_package(), check_lock_is_tracked(), check_workspace_isolation(), classify_probe_body(), harness_files_in_listing(), Inconclusive, listed_models() (+12 more)

### Community 52 - "[0.3.0] - 2026-04-18"
Cohesion: 0.33
Nodes (6): [0.3.0] - 2026-04-18, Added, Changed (breaking), Dependencies, Not included (deferred beyond v0.3.0), Security considerations

### Community 54 - "backoff.rs"
Cohesion: 0.14
Nodes (29): FnMut, CAP, fixed(), next_backoff(), parse_retry_after(), RETRY_AFTER_JITTER, RetryAfter, RetryClass (+21 more)

### Community 55 - "String"
Cohesion: 0.19
Nodes (18): OnceLock, a_candidate_with_a_measured_window_and_no_digest_still_rotates(), Candidate, cap_with_window(), EligibilityInputs, empty(), EMPTY_LINEAGES, EMPTY_PROGRESS (+10 more)

### Community 62 - "Severity"
Cohesion: 0.26
Nodes (7): Ord, Ordering, PartialOrd, Display, Option, Self, Severity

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
Cohesion: 0.05
Nodes (57): prompts, RunId, run_with(), SessionFacts, RunOutcome, a_timed_out_run_reports_its_cap_verbatim(), attempts_for(), BLIP_SEATS (+49 more)

### Community 69 - "paths.rs"
Cohesion: 0.22
Nodes (13): FEATURE_MATRIX_DIR, feature_matrix_target_dir(), metadata_target_dir(), nothing_the_harness_generates_lands_in_the_repo(), repo_root(), resolve_deepest_existing(), Path, PathBuf (+5 more)

### Community 70 - "Manifest"
Cohesion: 0.12
Nodes (15): an_entry_that_cannot_be_read_is_reported_not_silently_dropped(), FixtureAudit, FixtureEntry, FixtureSummary, Manifest, manifest_load_of_a_missing_file_is_an_empty_manifest_not_an_error(), BTreeSet, I (+7 more)

### Community 72 - "build_retry_prompt"
Cohesion: 0.10
Nodes (21): build_retry_prompt(), String, test_build_retry_prompt_appends_feedback_block_exact_format(), test_build_retry_prompt_does_not_neutralize_midline_tokens(), test_build_retry_prompt_does_not_resanitize_content(), test_build_retry_prompt_feedback_block_after_end_delimiter(), test_build_retry_prompt_includes_seven_keys_list(), test_build_retry_prompt_neutralizes_dash_variant_retry_markers() (+13 more)

### Community 73 - "6. Modes of Operation"
Cohesion: 0.43
Nodes (6): fail(), fixture_meta(), prod_only(), self_test(), check_redaction.sh script, skeleton()

### Community 74 - "Model Rotation"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 75 - "AgentName"
Cohesion: 0.08
Nodes (56): AbortHandle, DispatchOutcome, JoinError, Receiver, ExternalErrorKind, MagiError, From, a_crate_defect_aborts_even_when_the_quorum_is_reachable() (+48 more)

### Community 76 - ".build"
Cohesion: 0.08
Nodes (61): a_completion_that_failed_is_recorded_too(), a_degenerate_digest_pool_is_named_once_per_instance(), a_mage_local_failure_does_not_condemn_the_lineage_for_the_other_seats(), a_measured_candidate_keeps_the_strict_guard_quiet(), a_pool_exhausted_by_mixed_causes_is_not_named_degenerate(), a_replaced_provider_clears_the_probe_it_no_longer_matches(), a_run_with_no_cuts_still_records_one_entry_per_completion(), a_single_colliding_candidate_is_not_named_degenerate() (+53 more)

### Community 77 - ".new"
Cohesion: 0.17
Nodes (15): ClaudeCliProvider, Into, Self, Vec, test_build_args_includes_required_cli_flags(), test_new_claude_prefix_passes_through(), test_new_haiku_maps_to_claude_haiku_model(), test_new_invalid_model_returns_auth_error() (+7 more)

### Community 78 - "Finding"
Cohesion: 0.17
Nodes (12): Finding, Into, String, test_agent_name_btreeset_orders_alphabetically(), test_agent_name_usable_as_btreemap_key(), test_finding_new_constructs_three_field_finding(), test_finding_new_defaults_optional_fields(), test_finding_serde_roundtrip() (+4 more)

### Community 80 - "tempdir_with"
Cohesion: 0.21
Nodes (18): a_file_on_disk_that_nobody_declares_is_an_orphan_too(), a_fixture_whose_hash_changed_is_rejected(), a_manifest_path_that_escapes_the_corpus_is_refused(), a_missing_fixtures_directory_is_reported_not_silently_clean(), a_nested_corpus_is_refused_because_the_walk_does_not_recurse(), a_readable_entry_is_still_crossed_against_the_manifest(), a_verified_by_naming_a_live_scenario_is_accepted(), a_verified_by_naming_no_live_scenario_is_rejected() (+10 more)

### Community 81 - "[3.1.0] - 2026-07-31"
Cohesion: 0.40
Nodes (5): [3.1.0] - 2026-07-31, Changed, Documented, Fixed, Security

### Community 82 - "5. Data Schema and Consensus Protocol"
Cohesion: 0.40
Nodes (3): redacted(), String, X

### Community 83 - "decoupled_probe.rs"
Cohesion: 0.21
Nodes (7): async_trait, HostedModel, Option, ProviderError, Result, String, SidecarProbe

### Community 85 - "s15_degradation_is_honest"
Cohesion: 0.31
Nodes (15): a_fired_injection(), report_from(), s15_ctx(), s15_degradation_is_honest(), s15_fails_the_named_agent_check_when_a_different_agent_was_injected(), s15_fails_the_strong_label_check_on_an_illegitimate_strong_label(), s15_fails_when_analyze_returned_a_typed_failure(), s15_names_the_same_four_properties_whether_it_asserts_or_skips() (+7 more)

### Community 86 - "digest_case"
Cohesion: 0.13
Nodes (28): a_pool_exhausted_by_collisions_alone_is_recorded_as_degenerate(), a_pool_exhausted_by_mixed_causes_is_not_degenerate(), a_recorded_degenerate_pool_survives_a_later_healthy_pass(), a_single_colliding_candidate_is_not_a_degenerate_pool(), ae(), AgentRotationState, cap(), caps_map() (+20 more)

### Community 87 - ".handle"
Cohesion: 0.16
Nodes (18): B, Bytes, HeaderMap, Incoming, ProxyBody, boxed(), build_failed(), ConnectionDropped (+10 more)

### Community 88 - "preflight.rs"
Cohesion: 0.06
Nodes (49): completionconfig, completions_path, seat, a_backend_holding_every_seat_model_passes_the_check(), a_config_that_is_not_a_full_trio_is_rejected_as_a_config_fault(), a_config_with_no_fallbacks_is_a_config_fault_not_a_crate_verdict(), a_config_with_one_fallback_is_a_config_fault_not_a_crate_verdict(), a_config_without_seats_is_rejected_by_name_in_the_config_step() (+41 more)

### Community 89 - ".build_request_body"
Cohesion: 0.21
Nodes (13): body_with(), cfg(), provider_with(), ReasoningSpelling, Value, test_build_request_body_carries_config_values(), test_build_request_body_has_no_stream_field(), test_build_request_body_shape() (+5 more)

### Community 90 - "complete_against_stub"
Cohesion: 0.13
Nodes (25): providererror, an_absent_api_status_is_distinguishable_from_an_unreadable_one(), an_unknown_stop_reason_is_not_mapped_to_stop(), big_prompt(), cannot_test(), captured_envelope_with_stop_reason(), captured_failure_with_unusable_api_error_status(), captured_failure_without_api_error_status() (+17 more)

### Community 91 - "TempDir"
Cohesion: 0.12
Nodes (19): AsRef, Deref, pid_is_alive(), sweep_stale_temps(), the_preflight_stops_if_smoke_cargo_lock_is_not_actually_tracked(), the_startup_sweep_removes_only_temps_whose_pid_is_dead(), fresh_temp_dir(), is_privilege_refusal() (+11 more)

### Community 92 - ".read_verdict_body"
Cohesion: 0.29
Nodes (5): body_cap(), Formatter, ProviderError, Result, send_composes_a_redacted_error_on_connection_failure()

### Community 93 - "fixtures.rs"
Cohesion: 0.15
Nodes (16): fixture_dir, a_sync_that_cannot_finish_leaves_the_tracked_manifest_alone(), KNOWN_REASONS, MANIFEST_FILENAME, NON_FIXTURE_FILES, Output, PathBuf, run_sync_from() (+8 more)

### Community 94 - "AssertionRow"
Cohesion: 0.12
Nodes (15): cycle_run(), a_harness_fault_reports_the_cycle_run_it_actually_was(), a_row_that_belongs_to_no_run_is_not_attributed_to_one(), a_time_failure_renders_visibly_different_from_an_assertion_failure(), a_verdict_about_the_crate_outranks_our_own_failure_to_certify(), AssertionRow, both_renderers_carry_the_scenario_id_its_field_promises(), cycle_run_label() (+7 more)

### Community 95 - "body_bounds.rs"
Cohesion: 0.17
Nodes (18): tcplistener, a_chunked_probe_body_degrades_from_the_streaming_branch(), a_chunked_probe_body_under_the_cap_is_read_and_parsed(), a_probe_body_over_the_cap_degrades_instead_of_failing(), a_success_body_at_the_cap_is_read_whole(), a_success_body_over_the_cap_fails_rather_than_arriving_truncated(), a_verdict_body_that_is_not_utf8_fails_instead_of_being_mangled(), an_error_body_over_the_cap_keeps_its_prefix_and_announces_the_cut() (+10 more)

### Community 96 - ".start"
Cohesion: 0.12
Nodes (20): IntoIterator, a_backend_that_never_answers_is_cut_by_the_proxys_own_bound(), a_broken_response_read_is_not_answered_as_an_empty_success(), a_dropped_connection_reaches_the_client_as_a_network_error(), a_method_the_proxy_cannot_parse_is_not_forwarded_as_a_post(), a_poisoned_injection_lock_keeps_injecting_and_marks_degraded(), a_poisoned_registry_degrades_but_the_proxy_keeps_serving(), a_poisoned_registry_does_not_report_a_zero_watermark() (+12 more)

### Community 97 - "self_test"
Cohesion: 0.37
Nodes (17): _commit(), git(), _repo(), self_test(), absent_root(), broken_diff(), deleted(), modified() (+9 more)

### Community 98 - "sample_results"
Cohesion: 0.30
Nodes (15): a_certificate_that_cannot_name_its_subject_or_its_cost_is_refused(), a_certificate_that_could_not_be_written_never_replaces_the_verdict(), a_certificate_with_no_large_payload_row_says_so_instead_of_omitting_it(), a_corpus_over_the_unverified_threshold_warns_in_the_certificate(), a_run_with_a_failed_assertion_gets_no_certificate_at_all(), clean_repo(), render_certificate(), sample_facts() (+7 more)

### Community 99 - "RunContext"
Cohesion: 0.07
Nodes (61): scenariostate, assert_that(), Assertion, BackendNeed, CompletionEvidence, RunContext, Scenario, analyze_produced_a_report() (+53 more)

### Community 100 - "StubCli"
Cohesion: 0.22
Nodes (7): Drop, Path, PathBuf, Self, Value, StubCli, write_blocks_without_a_drainer()

### Community 101 - "provider.rs"
Cohesion: 0.04
Nodes (59): f(), Range, a_budget_inside_the_window_says_nothing(), a_budget_under_the_floor_is_still_reported(), a_limited_class_gets_two_attempts_not_four(), a_limited_count_above_the_general_one_is_reported(), a_single_honoured_wait_that_eats_the_whole_budget_is_flagged(), a_wait_exactly_equal_to_the_budget_is_flagged_too() (+51 more)

### Community 103 - "Debug"
Cohesion: 0.40
Nodes (3): redacted(), String, X

### Community 104 - "stub_cli.rs"
Cohesion: 0.24
Nodes (10): fs, io, R, load_config(), main(), MID_WRITE_EXIT, read_exactly(), ExitCode (+2 more)

### Community 107 - "outcome.rs"
Cohesion: 0.05
Nodes (29): path, a_hookless_unwind_cannot_inherit_an_earlier_panics_attribution(), a_panic_inside_a_run_is_caught_and_attributed_instead_of_killing_the_harness(), a_run_that_finishes_is_returned_untouched(), classify_panic(), crate_under_test_packages(), every_harness_only_dep_is_ABSENT_from_the_crate_under_tests_own_graph(), exit_code() (+21 more)

### Community 108 - "ReasoningState"
Cohesion: 0.24
Nodes (12): cell(), ChannelAbsence, elided(), production_half(), ReasoningControl, ReasoningState, resolve_reasoning(), Debug (+4 more)

### Community 109 - "ProviderProbe"
Cohesion: 0.17
Nodes (12): Barrier, FailingProbe, MockProbe, OverlapProbe, ProviderProbe, AtomicUsize, Option, ProviderError (+4 more)

### Community 110 - "[1.1.0] - 2026-05-25"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 112 - "Default"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 113 - "1. Origin: The MAGI Supercomputers from Evangelion"
Cohesion: 0.33
Nodes (6): 1.1 Context in the Series, 1.2 The Three Units, 1.3 Decision Mechanism, 1.4 The Philosophical Principle, 1.5 Why Structured Disagreement Works, 1. Origin: The MAGI Supercomputers from Evangelion

### Community 114 - "Send"
Cohesion: 0.50
Nodes (4): build(), other(), ProviderError, Self

### Community 115 - "Sync"
Cohesion: 0.29
Nodes (7): Basic Usage, Cost Control with Complexity Gate, Custom System Prompts, Quick Start, The Output Contract, Using the Built-in Claude CLI Provider, With Builder

### Community 116 - "upstream_reqwest_contract.rs"
Cohesion: 0.32
Nodes (11): common, a_client_configured_the_way_this_crate_does_it_leaks_nothing(), authorization_is_stripped_across_origins(), authorization_survives_a_same_origin_redirect(), OK_RESPONSE, redirect_to(), Option, String (+3 more)

### Community 117 - "Into"
Cohesion: 0.38
Nodes (5): build(), ProviderError, Error, From, Self

### Community 118 - "Option"
Cohesion: 0.50
Nodes (3): build(), ProviderError, Self

### Community 119 - "Injection"
Cohesion: 0.18
Nodes (11): Item, Iterator, a_redirect_is_relayed_verbatim_and_never_followed(), Injection, Arc, AtomicUsize, BTreeMap, String (+3 more)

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

### Community 128 - "7. Design Philosophy"
Cohesion: 0.40
Nodes (5): 7.1 Dissent is a Feature, 7.2 Adversarial by Design, 7.3 Proportionality, 7.4 LLM-Agnostic Design, 7. Design Philosophy

### Community 129 - ".external"
Cohesion: 0.31
Nodes (8): a_message_of_exactly_the_cap_is_kept_whole(), a_short_external_message_survives_untouched(), an_empty_external_message_is_kept_empty(), an_oversized_external_message_is_cut_and_says_so(), external_message(), the_kind_reaches_the_rendered_message(), truncation_never_splits_a_four_byte_character(), truncation_never_splits_a_multibyte_character()

### Community 132 - "abandon"
Cohesion: 0.33
Nodes (10): AbandonReason, Duration, abandon(), abandon_keeps_the_typed_abandonment_for_run_wide_classes(), abandon_returns_the_original_error_for_a_mage_local_class(), abandon_returns_the_original_error_for_an_unreadable_response_contract(), abandon_without_an_original_error_is_loud_in_debug(), an_external_network_failure_stays_mage_local() (+2 more)

### Community 133 - "mark_within_cap"
Cohesion: 0.25
Nodes (8): mark_within_cap(), mark_within_cap_at_budget_minus_one_stays_uncut(), mark_within_cap_at_exactly_the_marker_length(), mark_within_cap_at_the_budget_stays_uncut(), mark_within_cap_cuts_on_a_char_boundary_and_reserves_the_marker(), mark_within_cap_marks_even_when_the_text_fits(), mark_within_cap_one_over_the_budget_cuts_by_one_byte(), mark_within_cap_survives_a_cap_smaller_than_the_marker()

### Community 134 - "testkit.rs"
Cohesion: 0.06
Nodes (37): atomic, a_cold_model_passes_on_the_second_probe_attempt(), an_endpoint_slow_every_time_still_reports_cannot_test(), ALWAYS_SLOW_DELAY, AlwaysSlowStub, block_comment_depth_after(), BulkStub, EchoServer (+29 more)

### Community 137 - "String"
Cohesion: 0.50
Nodes (3): ProviderUrl, redacted(), String

### Community 138 - "CertificateFacts"
Cohesion: 0.25
Nodes (9): CertificateFacts, iso_date_utc(), large_payload_priority(), NO_RUN, Option, String, run_label(), unresolved() (+1 more)

### Community 144 - "SpyProxy"
Cohesion: 0.13
Nodes (11): AtomicBool, a_broken_response_read_is_not_recorded_as_an_empty_answer(), a_query_does_not_change_which_endpoint_a_record_names(), Injected, records_the_full_request_body_by_hash_not_just_the_path(), RequestRecord, Client, Mutex (+3 more)

### Community 152 - ".skip"
Cohesion: 0.29
Nodes (4): an_assertion_that_could_not_be_tested_carries_its_reason(), Into, Self, RunContext<'static>

### Community 157 - ".probe"
Cohesion: 0.33
Nodes (6): a_backend_that_does_not_hold_the_probe_model_is_INCONCLUSIVE_not_clear(), the_backend_step_and_the_probe_step_ask_different_questions(), the_contention_probe_sends_a_real_completion_not_a_manifest_listing(), the_window_bound_has_one_entry_per_request_the_preflight_makes(), stub_that_holds_no_model(), stub_that_records_requests()

### Community 159 - ".injected_response"
Cohesion: 0.47
Nodes (5): claims_drop(), model_of(), names_model(), AtomicU32, Option

### Community 160 - "ResponseContractCause"
Cohesion: 0.40
Nodes (4): ResponseContractCause, Display, Formatter, Result

### Community 163 - "LazyLock"
Cohesion: 0.60
Nodes (5): FENCE_RE, LINE_BREAK_RE, LazyLock, Regex, STRIPPED_CATEGORIES_RE

### Community 164 - "Option"
Cohesion: 0.23
Nodes (13): OpenAiChoice, OpenAiMessage, OpenAiRequest, OpenAiRespMessage, OpenAiResponse, OpenAiUsage, reasoning_field(), ReasoningField (+5 more)

### Community 165 - "[4.0.0] - 2026-08-24"
Cohesion: 0.25
Nodes (8): [4.0.0] - 2026-08-24, Added, Changed, Fixed, Migration, One story, not two: the completion budget and the time budget, Removed, The defect this release exists for

### Community 166 - "check_no_deprecated_ctors.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_no_deprecated_ctors.sh script

### Community 167 - ".complete"
Cohesion: 0.19
Nodes (7): describe(), main(), MinimalProvider, MyBackend, ProviderError, Result, String

### Community 168 - "CompletionRecord"
Cohesion: 0.21
Nodes (17): Serialize, report_with(), String, FinishReason, a_clean_run_renders_no_completions_section_and_is_byte_identical(), a_disabled_control_with_a_measured_zero_is_reported(), absent_counts_render_as_a_dash_and_the_three_states_are_distinguishable(), CompletionRecord (+9 more)

### Community 169 - "pattern0strlit_bad.rs"
Cohesion: 0.50
Nodes (3): D, P, String

### Community 170 - "pattern0strlit_good.rs"
Cohesion: 0.50
Nodes (3): D, P, ProviderUrl

### Community 173 - "[3.0.2] - 2026-07-30"
Cohesion: 0.67
Nodes (3): [3.0.2] - 2026-07-30, Changed, Fixed

### Community 174 - "check_fixture_redaction.py"
Cohesion: 0.18
Nodes (14): check(), git_knows(), key_paths(), main(), Return the findings for one fixture file, as ``(rule, detail)`` pairs., Whether ``root`` is registered in HEAD: True, False, or None if git failed.…, Run the guard. Returns ``(exit_code, rule, lines)``. ``exit_code`` is 0 for…, Yield the qualified path of every key reachable from ``node``. Arrays are… (+6 more)

### Community 176 - "Completion"
Cohesion: 0.06
Nodes (19): AlwaysFailsExternally, ProviderError, Result, an_external_implementor_can_report_real_telemetry_not_only_unmeasured(), BudgetBearing, Completion, CompletionConfig, CompletionTelemetry (+11 more)

### Community 177 - "finding_id.rs"
Cohesion: 0.18
Nodes (16): serde, sha2, de_category(), de_opt_file(), de_opt_line(), FINDING_ID_HEX_LEN, generate_finding_id(), normalize_category() (+8 more)

### Community 179 - "basic_analysis.rs"
Cohesion: 0.29
Nodes (14): create_provider(), main(), parse_mode(), print_usage(), ProviderArgs, read_input(), Arc, Box (+6 more)

### Community 181 - "openai_compat_reasoning.rs"
Cohesion: 0.17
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

### Community 197 - "ProviderResponse"
Cohesion: 0.17
Nodes (10): X, ProviderError, Result, X, ProviderResponse, push_within_cap(), Option, Response (+2 more)

### Community 198 - "check_warn_once.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_warn_once.sh script

### Community 204 - "super"
Cohesion: 0.14
Nodes (12): runid, Path, Result, String, STATUS_ARGS, status_porcelain(), NAME_ALL_CONDITIONS, NAME_WHY_INELIGIBLE (+4 more)

### Community 210 - "claude_cli.rs"
Cohesion: 0.06
Nodes (57): asyncwriteext, command, finishreason, is_retryable, a_parse_failure_does_not_carry_the_whole_offending_value(), a_prefix_longer_than_the_cap_is_itself_capped(), an_envelope_without_a_stop_reason_leaves_finish_none(), an_out_of_range_api_error_status_is_not_an_http_error() (+49 more)

### Community 211 - "common/mod.rs"
Cohesion: 0.08
Nodes (35): captured_warnings, Child, cli_stub, scriptprovider, TcpStream, accept_one(), bind_loopback(), captured_warnings() (+27 more)

### Community 214 - "run"
Cohesion: 0.10
Nodes (23): a_backend_listing_the_whole_trio_gets_past_the_backend_step(), a_broken_proxy_makes_the_preflight_say_cannot_test_not_failed(), a_listing_larger_than_the_cap_is_not_held_in_memory(), Announcement, no_backend_skips_the_backend_steps_and_nothing_else(), preflight_step_order(), PreflightError, raise_proxy() (+15 more)

### Community 215 - "scenarios/mod.rs"
Cohesion: 0.22
Nodes (7): e1_scenarios, e2_scenarios, e_scenarios, ee_scenarios, f_scenarios, r5_scenarios, r7_scenarios

### Community 216 - "balthasar_prompt"
Cohesion: 0.54
Nodes (8): balthasar_prompt(), caspar_prompt(), embedded_prompt_for(), melchior_prompt(), test_echo_canary_values_are_present_in_every_shipped_prompt(), test_prompts_match_pinned_reference_sha256(), test_shipped_prompts_satisfy_the_verdict_marker_contract(), the_embedded_prompts_match_the_sizes_the_rustdoc_publishes()

### Community 217 - "claude.rs"
Cohesion: 0.06
Nodes (56): a_non_text_block_with_a_normal_ending_is_not_reported_as_a_budget_cut(), a_non_text_contract_failure_names_the_shape_it_saw(), a_present_but_empty_thinking_payload_is_a_measured_zero_like_the_other_wire(), a_redacted_block_beside_a_readable_one_is_not_a_complete_measurement(), a_verdict_in_a_later_text_block_survives_an_empty_or_null_earlier_one(), an_anthropic_budget_cut_with_no_text_block_names_the_budget_not_a_broken_contract(), an_empty_text_block_beside_a_tool_use_is_not_a_budget_cut(), an_empty_text_block_is_an_empty_completion_like_the_other_wire() (+48 more)

### Community 218 - ".default"
Cohesion: 0.09
Nodes (29): a_one_shot_warning_is_emitted_once_however_often_it_is_asked(), a_probe_declaring_another_model_is_named_not_rejected(), a_probe_declaring_its_own_model_is_quiet(), a_probe_that_claims_nothing_is_checked_against_nothing(), a_threshold_is_unreachable_when_the_smallest_warning_input_is_already_rejected(), a_threshold_that_can_never_fire_is_detected(), a_zero_threshold_warns_always_and_does_not_disable(), an_empty_input_never_exceeds_even_a_zero_threshold() (+21 more)

### Community 219 - "Result"
Cohesion: 0.16
Nodes (12): a_seat_provider_honours_its_three_rules(), all_cases(), all_errors(), DeclaringProbe, enumerated(), MockProvider, Outcome, provider_err_outcome_is_unchanged_for_every_variant() (+4 more)

### Community 220 - "magi-smoke — the smoke harness"
Cohesion: 0.10
Nodes (20): 10. `cargo audit` for the harness, 11.1 The captured measurements this harness is calibrated against, 11. The reproduction that justifies the harness, 1. Three exit codes, and the difference between two of them, 2. Two dependency modes, 3. What the proxy does, and why its red is never the crate's, 4. The contention probe, and its declared scope, 5. Where it fits in the cycle (+12 more)

### Community 222 - "ProviderError"
Cohesion: 0.40
Nodes (4): build(), ProviderError, From, Self

### Community 223 - ".new"
Cohesion: 0.10
Nodes (25): Beh, build_two_5xx_with_local_fallbacks(), build_two_external_failing_no_fallback(), build_two_failing_with_single_free_fallback(), build_two_network_failing_no_fallback(), ClaudecodeGuard, MockProbe, ok() (+17 more)

### Community 224 - "compose_transport_message"
Cohesion: 0.50
Nodes (3): Error, String, spawn_failure()

### Community 225 - "prelude.rs"
Cohesion: 0.08
Nodes (5): arc, claudecliprovider, claudeprovider, duration, time

### Community 229 - "check_changelog_disclosures.py"
Cohesion: 0.24
Nodes (13): check(), _full_section(), main(), present(), The `## [version]` section, up to the next `## [`. ``None`` when absent., Whether ``token`` appears in ``text`` as a whole token, not a substring. `in`…, Split a version section into ``{heading: body}`` by its `###` headings. The…, Run the floor. Returns ``(exit_code, lines)``. (+5 more)

### Community 230 - "LineageRegistry"
Cohesion: 0.09
Nodes (21): AgentSlotGuard, CrateDefectRecord, LineageRegistry, reg(), RegistryInner, Drop, Mutex, test_5xx_does_not_count_toward_endpoint_down() (+13 more)

### Community 233 - "RngLike"
Cohesion: 0.20
Nodes (7): FastrandSource, FixedRng, RngLike, Send, test_fastrand_source_returns_distinct_values_across_calls(), test_fixed_rng_panics_when_exhausted(), VecDeque

### Community 235 - "[2.0.0] - 2026-07-25"
Cohesion: 0.50
Nodes (4): [2.0.0] - 2026-07-25, Added, BREAKING, Changed

### Community 237 - "normalize_newlines"
Cohesion: 0.24
Nodes (10): neutralize_headers(), normalize_newlines(), Cow, sanitize_error_for_retry_feedback(), strip_invisibles(), test_neutralize_headers_not_bypassed_by_mongolian_vowel_separator(), test_neutralize_headers_preserves_unmatched_lines_borrowed(), test_normalize_newlines_handles_empty_string() (+2 more)

### Community 238 - "[3.0.1] - 2026-07-30"
Cohesion: 0.50
Nodes (4): [3.0.1] - 2026-07-30, Changed, Fixed, Notes

### Community 242 - "EventLog"
Cohesion: 0.13
Nodes (11): Attributes, Event, Field, Id, Metadata, Record, EventLog, FieldWriter (+3 more)

### Community 245 - "pattern8bconst_bad.rs"
Cohesion: 0.50
Nodes (4): build(), ProviderError, Self, sneak()

### Community 249 - "ProviderError"
Cohesion: 0.08
Nodes (24): Ok, S, cause_chain(), cause_chain_skips_the_top_level_error(), classify(), client_build_error(), FailingProvider, http() (+16 more)

### Community 251 - ".new"
Cohesion: 0.14
Nodes (24): an_absurd_preflight_budget_does_not_panic(), DEFAULT_PREFLIGHT_TIMEOUT, FallbackPoolBuilder, InstrumentedProbe, Arc, Duration, P, Self (+16 more)

### Community 260 - "MAGI System — Complete Technical Documentation"
Cohesion: 0.29
Nodes (4): 8. Evangelion Correspondence Table, 9. Relationship to the MAGI Python Plugin, MAGI System — Complete Technical Documentation, Multi-Perspective Analysis Library for Rust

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

### Community 278 - "infallible_to_box"
Cohesion: 0.40
Nodes (5): Infallible, infallible_to_box(), Box, Send, Sync

### Community 279 - "[4.1.0] - 2026-09-14"
Cohesion: 0.50
Nodes (4): [4.1.0] - 2026-09-14, Added, Changed, Deprecated

### Community 281 - ".response_contract"
Cohesion: 0.25
Nodes (6): a_contract_detail_is_capped_at_the_declared_length(), a_contract_detail_under_the_cap_is_untouched(), a_multi_byte_contract_detail_is_cut_without_panicking(), Error, Into, Self

### Community 287 - "RetryConfig"
Cohesion: 0.12
Nodes (8): MockProvider, AlwaysFails, RetryConfig, RetryProvider, Arc, AtomicUsize, Default, ScriptedHttp

### Community 289 - "empty_with"
Cohesion: 0.40
Nodes (5): a_measured_zero_is_printed_not_omitted(), an_empty_completion_ends_with_the_reasoning_measurement_in_one_of_four_forms(), empty_with(), the_clause_is_appended_after_the_remedy(), the_message_never_carries_the_reasoning_text()

### Community 290 - "EC fixtures — captured responses from Ollama, both wire formats"
Cohesion: 0.29
Nodes (6): EC fixtures — captured responses from Ollama, both wire formats, Files, The cold-start experiment: **GO**, The two `Enabled`/`Unsupported` captures (Task 2, 4.2.0), The two `think: false` captures, and what they are evidence FOR, Two findings the experiment was not looking for

### Community 293 - "pattern7builderalias_bad.rs"
Cohesion: 0.28
Nodes (7): bare(), configured(), Client, also_configured(), configured(), Client, reqwest

### Community 299 - "[0.6.0] - 2026-05-21"
Cohesion: 0.33
Nodes (6): [0.6.0] - 2026-05-21, Backward compatibility, Changed, Pre-merge gates (CLAUDE.local.md §6), Security, Test count

### Community 301 - "weakened.rs"
Cohesion: 0.12
Nodes (15): A_MALFORMED_MARK, a_source_file_that_cannot_be_decoded_is_reported_too(), an_unreadable_path_is_reported_and_never_skipped(), COMMENT_OPENS, every_mark_outside_this_guards_own_fixtures_is_well_formed(), GUARD_OWN_FILE, MARK, Path (+7 more)

### Community 302 - "[3.0.0] - 2026-07-30"
Cohesion: 0.50
Nodes (4): [3.0.0] - 2026-07-30, Added, BREAKING, Changed

### Community 303 - "2. Translation to the Software Engineering Domain"
Cohesion: 0.50
Nodes (4): 2.1 Conceptual Mapping, 2.2 Why Three Perspectives and Not Two or Five, 2.3 Addressing Cognitive Biases, 2. Translation to the Software Engineering Domain

### Community 304 - "3. The Three Agents in Detail"
Cohesion: 0.50
Nodes (4): 3.1 Melchior — The Scientist, 3.2 Balthasar — The Pragmatist, 3.3 Caspar — The Critic, 3. The Three Agents in Detail

### Community 306 - "6. Modes of Operation"
Cohesion: 0.50
Nodes (4): 6.1 Code Review, 6.2 Design, 6.3 Analysis, 6. Modes of Operation

### Community 307 - "Model Rotation"
Cohesion: 0.40
Nodes (5): Declaring a reasoning spelling for the OpenAI-compatible provider, Declaring fallbacks, Model Rotation, Ollama probe (feature `ollama`), What a rotation looks like

### Community 312 - "[1.1.0] - 2026-05-25"
Cohesion: 0.67
Nodes (3): [1.1.0] - 2026-05-25, Added, Notes

### Community 313 - "[1.1.1] - 2026-07-17"
Cohesion: 0.67
Nodes (3): [1.1.1] - 2026-07-17, Changed, Fixed

### Community 315 - ".with_dialect"
Cohesion: 0.13
Nodes (21): Dialect, OpenAiCompatibleProvider, Client, Debug, Duration, Formatter, Instant, Into (+13 more)

### Community 323 - "MagiBuilder"
Cohesion: 0.08
Nodes (29): ComplexityGate, MockProbe, CapturingMockProvider, contract_prompt(), MagiBuilder, provider_a_with_probe(), Arc, Box (+21 more)

### Community 326 - "format_row"
Cohesion: 0.40
Nodes (6): an_observation_renders_its_marker_and_its_measurement(), both_renderers_name_the_cap_that_was_exceeded_rather_than_an_overrun(), format_row(), row_to_json(), Value, state_marker()

### Community 334 - "ProviderError"
Cohesion: 0.29
Nodes (8): empty_completion_remedy(), ProviderError, reasoning_clause(), Instant, Option, String, Vec, suffix()

### Community 339 - "MagiReport"
Cohesion: 0.15
Nodes (22): ConsensusResult, clean_agents_and_consensus(), count_or_dash(), ExtractionFailure, finish_label(), InputSize, MagiReport, reasoning_label() (+14 more)

### Community 353 - "check_pending.sh"
Cohesion: 0.60
Nodes (5): resolve_self(), run_crossing(), self_test(), check_pending.sh script, six_crossings_test()

### Community 387 - "Migrating from 3.2.0 to 4.0.0"
Cohesion: 0.12
Nodes (16): 1. `complete()` returns `Completion`, not `String`, 2. `RotationKind` gains four variants and becomes `#[non_exhaustive]`, 3. `ProviderError::Http { status: 0 }` no longer exists, 4. `OllamaProvider` completes on `/api/chat`, 5. `CompletionConfig::max_tokens` defaults to `16_384`, 6. `MagiReport` gains `completions`, 7. The vendor termination vocabularies are fully translated, 8. `ClaudeProvider::parse_response` is gone (+8 more)

## Knowledge Gaps
- **514 isolated node(s):** `magi-core`, `check_packaged_consumer.sh script`, `check_r0.sh script`, `D`, `D` (+509 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1411 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **79 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `_` connect `_` to `consensus.rs`, `validate.rs`, `testkit.rs`, `schema.rs`, `user_prompt.rs`, `rotation.rs`, `verdict_markers.rs`, `ResponseContractCause`, `test_support.rs`, `.new`, `_`, `LlmProvider`, `reporting.rs`, `Completion`, `MagiBuilder`, `runner.rs`, `AgentName`, `.build`, `super`, `.default`, `Result`, `prelude.rs`, `provider.rs`, `EventLog`?**
  _High betweenness centrality (0.158) - this node is a cross-community bridge._
- **Why does `AgentName` connect `AgentName` to `consensus.rs`, `ReportConfig`, `schema.rs`, `rotation.rs`, `test_support.rs`, `CompletionRecord`, `.new`, `.new`, `config.rs`, `LlmProvider`, `String`, `Severity`, `prompts/mod.rs`, `MagiBuilder`, `runner.rs`, `.build`, `MagiReport`, `digest_case`, `balthasar_prompt`, `.default`, `Result`, `.new`, `RunContext`, `LineageRegistry`, `.new`?**
  _High betweenness centrality (0.059) - this node is a cross-community bridge._
- **Why does `_` connect `_` to `.external`, `abandon`, `mark_within_cap`, `_`, `provider_url.rs`, `ollama.rs`, `.response_contract`, `ResponseContractCause`, `empty_with`, `openai_compat.rs`, `test_support.rs`, `CompletionRecord`, `Completion`, `LlmProvider`, `AgentName`, `super`, `ProviderError`, `claude.rs`, `prelude.rs`, `ReasoningState`?**
  _High betweenness centrality (0.030) - this node is a cross-community bridge._
- **What connects `magi-core`, `check_packaged_consumer.sh script`, `check_r0.sh script` to the rest of the system?**
  _514 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `rotation_integration.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.09359605911330049 - nodes in this community are weakly interconnected._
- **Should `e2.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.03528468323977546 - nodes in this community are weakly interconnected._
- **Should `consensus.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07035998129967275 - nodes in this community are weakly interconnected._