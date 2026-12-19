# Graph Report - MAGI-Core  (2026-12-19)

## Corpus Check
- 201 files · ~570,092 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 41 file(s) not represented in the graph (top: .stderr 24, (none) 9, .toml 6)

## Summary
- 3996 nodes · 9023 edges · 212 communities (181 shown, 31 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 216 edges (avg confidence: 0.85)
- Token cost: 0 input · 260,378 output

## Graph Freshness
- Built from commit: `23f5a722`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- rotation_integration.rs
- e2.rs
- consensus.rs
- prompts/mod.rs
- ReportConfig
- _
- migrate_openai_compat_constructors.py
- ollama_wire.rs
- test_support.rs
- user_prompt.rs
- ExtractionFailureCause
- provider_url.rs
- Balthasar — The Pragmatist
- common/mod.rs
- Caspar — The Critic
- Melchior — The Scientist
- run_invalid_key_against
- Completion
- main.rs
- MAGI System Technical Documentation
- ollama.rs
- r7.rs
- .new
- proxy.rs
- Magi
- magi_report_v0_3_1.json fixture
- without_claudecode
- [0.5.0] - 2026-05-16
- verdict_markers.rs
- [0.2.0] - 2026-04-18
- report.rs
- [0.4.0] - 2026-05-16
- openai_compat.rs
- Changelog
- ee.rs
- Injection
- Validator
- build_user_prompt
- RunResult
- e1.rs
- magi-core
- report_golden.rs
- RunSpec
- .new
- config.rs
- RetryClass
- _
- build_client
- reporting.rs
- .complete
- openai_compat_reasoning.rs
- [0.3.0] - 2026-04-18
- CompletionConfig
- backoff.rs
- .start
- ClaudeProvider
- Voting rules + confidence formula
- Evangelion MAGI origin (Naoko Akagi)
- MAGI System Technical Documentation
- decoupled_probe.rs
- OllamaProvider
- stub_cli.rs
- prompts/mod.rs
- output_ceiling_integration.rs
- r5.rs
- runner.rs
- paths.rs
- OpenAiCompatibleProvider
- build_retry_prompt
- IneligibilityCause
- SpyProxy
- next_step
- .build
- basic_analysis.rs
- body_bounds.rs
- ProviderError
- .new
- [3.1.0] - 2026-07-31
- upstream_reqwest_contract.rs
- BuildOutcome
- .map_status_to_error
- s15_degradation_is_honest
- .claim_next
- .forward
- preflight.rs
- git
- super
- TempDir
- with
- payload.rs
- dispatch_one_agent_rotating
- body_bounds.rs
- pool_eligibility_snapshot
- self_test
- attempt_model
- RunContext
- StubCli
- provider.rs
- EnvVarGuard
- ZERO_WIDTH_PATTERN
- outcome.rs
- catch_all_nested_named.rs
- Option
- BTreeMap
- prompts/mod.rs
- Sync
- ci
- ProviderError
- RecordingBody
- check_readme_version.sh
- 4. Library Architecture
- P
- 1. Origin: The MAGI Supercomputers from Evangelion
- .start
- LineageRegistry
- AgentName
- testkit.rs
- [4.2.0] - 2026-09-23
- check_calibration.sh
- RequestRecord
- External
- surface_string.rs
- Magi
- analyze_with
- [4.1.0] - 2026-09-14
- LazyLock
- 1. Origin: The MAGI Supercomputers from Evangelion
- [4.0.0] - 2026-08-24
- Outcome
- CompletionRecord
- sync-fixtures.sh
- run_hardening.sh
- check_fixture_redaction.py
- ProviderKind
- MAGI System — Complete Technical Documentation
- finding_id.rs
- fuzz_target
- [0.6.0] - 2026-05-21
- two_allows.rs
- check_header_sync.py
- FailingProvider
- mock_server.rs
- retry_template
- .with_reasoning
- empty_with
- ProviderResponse
- check_warn_once.sh
- rotation.rs
- .announce
- Manifest
- smoke-certificate.md
- mark_within_cap
- SeatBeh
- common/mod.rs
- claude_cli.rs
- 3. The Three Agents in Detail
- reasoning_field
- run
- scenarios/mod.rs
- make_output
- claude.rs
- CompletionTelemetry
- [3.0.0] - 2026-07-30
- magi-smoke — the smoke harness
- inner_allows_ok.rs
- .new
- .with_partial
- magi-core
- ProviderError
- NotDebug
- check_changelog_disclosures.py
- HEADER_RE
- [2.0.0] - 2026-07-25
- ProviderError
- [2.0.0] - 2026-07-25
- normalize_newlines
- [3.0.1] - 2026-07-30
- 2. Translation to the Software Engineering Domain
- [3.0.1] - 2026-07-30
- magi-smoke
- FallbackPool
- magi_lints/src/lib.rs
- Duration
- .request
- check_prose_artifacts.sh
- [1.0.0] - 2026-05-24
- ConnectionDropped
- [4.1.0] - 2026-09-14
- 3. The Three Agents in Detail
- 6. Modes of Operation
- EC fixtures — captured responses from Ollama, both wire formats
- [2.1.0] - 2026-07-27
- weakened.rs
- 7. Design Philosophy
- Model Rotation
- [4.2.0] - 2026-09-23
- balthasar_prompt
- LlmProvider
- AgentName
- [1.1.1] - 2026-07-17
- RunId
- .verify
- external_provider.rs
- check_pending.sh
- Migrating from 3.2.0 to 4.0.0
- alias.rs
- check_packaged_consumer.sh

## God Nodes (most connected - your core abstractions)
1. `AgentName` - 120 edges
2. `LlmProvider` - 70 edges
3. `RunContext` - 68 edges
4. `blank_ctx()` - 60 edges
5. `Completion` - 58 edges
6. `MagiError` - 58 edges
7. `Assertion` - 58 edges
8. `CompletionConfig` - 55 edges
9. `RunId` - 54 edges
10. `MagiReport` - 42 edges

## Surprising Connections (you probably didn't know these)
- `What a rotation looks like` --references--> `report()`  [INFERRED]
  README.md → ci/check_changelog_disclosures.py
- `build_with_absurd_timings()` --references--> `Magi`  [EXTRACTED]
  smoke/src/runner.rs → src/orchestrator.rs
- `an_oversized_response_is_mage_local_and_the_run_completes()` --calls--> `build_oversized_case()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `test_schema_fail_is_mage_local_not_run_wide()` --calls--> `build_schema_local_case()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs
- `an_external_failure_rotates_the_seat_and_the_run_completes()` --calls--> `build_trio_with_caspar()`  [INFERRED]
  tests/rotation_integration.rs → src/test_support.rs

## Import Cycles
- 2-file cycle: `src/orchestrator.rs -> src/test_support.rs -> src/orchestrator.rs`
- 2-file cycle: `src/error.rs -> src/provider.rs -> src/error.rs`

## Communities (212 total, 31 thin omitted)

### Community 0 - "rotation_integration.rs"
Cohesion: 0.07
Nodes (24): build_oversized_case(), build_schema_local_case(), build_trio_with_caspar(), build_two_5xx_with_local_fallbacks(), build_two_external_failing_no_fallback(), build_two_failing_with_single_free_fallback(), build_two_network_failing_no_fallback(), ok() (+16 more)

### Community 1 - "e2.rs"
Cohesion: 0.04
Nodes (79): content_failure_detail(), CONVERGED_TOKEN_CEILING, e2_scenarios(), erosion_ctx(), LEGACY_COMPAT_PATH, LIVE_FOOTPRINT, MEASURED_ZERO, NAME_ABORTS (+71 more)

### Community 2 - "consensus.rs"
Cohesion: 0.06
Nodes (73): a_score_equal_to_epsilon_classifies_as_hold_deliberately(), agent(), CONFIDENCE_OF, ConsensusConfig, ConsensusEngine, dedup_key(), DedupKey, Id (+65 more)

### Community 4 - "ReportConfig"
Cohesion: 0.14
Nodes (11): ReportConfig, .MIN_BANNER_WIDTH, ReportError, BannerTooSmall, NonAsciiTitle, test_new_checked_accepts_all_ascii_titles(), test_new_checked_rejects_banner_width_too_small(), test_new_checked_rejects_non_ascii_display_name() (+3 more)

### Community 5 - "_"
Cohesion: 0.03
Nodes (84): a_crate_defect_aborts_even_when_the_quorum_is_reachable(), a_crate_defect_outranks_a_simultaneous_endpoint_outage(), a_crate_defect_records_nothing_because_its_report_will_not_exist(), a_missing_key_is_a_malformed_object(), a_probe_declaring_another_model_is_named_not_rejected(), a_probe_declaring_its_own_model_is_quiet(), a_probe_that_claims_nothing_is_checked_against_nothing(), a_timed_out_attempt_is_recorded_with_nothing_measured() (+76 more)

### Community 6 - "migrate_openai_compat_constructors.py"
Cohesion: 0.12
Nodes (7): discover(), _find_matching_close_paren(), main(), qualified_paths(), rewrite_line(), Site, _split_last_argument()

### Community 8 - "ollama_wire.rs"
Cohesion: 0.07
Nodes (26): a_backend_without_a_channel_declares_it_when_asked_to_reason(), a_control_the_model_ignored_is_declared_unsupported_on_the_native_wire(), a_native_empty_completion_carries_the_reasoning_it_burned(), a_native_empty_without_the_footprint_falls_back_to_empty_completion(), an_ignored_control_reaches_the_empty_completion_message(), an_overlong_done_reason_is_capped_as_it_is_deserialized(), disabled_with_no_thinking_is_a_measured_zero(), done_reason_body() (+18 more)

### Community 9 - "test_support.rs"
Cohesion: 0.12
Nodes (17): an_absent_api_status_is_distinguishable_from_an_unreadable_one(), a_panicking_closure_still_restores_the_environment(), BAD_JSON, CAP_MARKER, captured_failure_with_unusable_api_error_status(), CAPTURED_SUCCESS, envelope_with_is_error_false(), envelope_with_is_error_false_and_status() (+9 more)

### Community 10 - "user_prompt.rs"
Cohesion: 0.06
Nodes (3): MAX_ERROR_CHARS, RETRY_FEEDBACK_DASH_VARIANTS, VERDICT_MARKER_TOKENS

### Community 11 - "ExtractionFailureCause"
Cohesion: 0.09
Nodes (18): an_unknown_stop_reason_is_not_mapped_to_stop(), test_parse_cli_output_error_flag_returns_process_error(), big_prompt(), cannot_test(), CAPTURED_404, captured_envelope_with_stop_reason(), captured_failure_without_api_error_status(), a_child_that_dies_mid_write_reports_the_process_not_the_broken_pipe() (+10 more)

### Community 12 - "provider_url.rs"
Cohesion: 0.10
Nodes (14): MAX_ERROR_BODY_PREFIX_BYTES, a_partial_read_stays_within_the_cap_including_its_marker(), BYTES_PER_TOKEN_CEILING, diagnostic_truncation_is_announced_and_utf8_safe(), diagnostic_under_the_cap_is_untouched(), mark_truncated(), mark_truncated_at_exactly_the_cap_still_cuts_and_marks(), marking_a_short_text_does_not_pad_it() (+6 more)

### Community 13 - "Balthasar — The Pragmatist"
Cohesion: 0.17
Nodes (11): Balthasar — The Pragmatist, Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Output format (+3 more)

### Community 14 - "common/mod.rs"
Cohesion: 0.13
Nodes (14): accept_one(), bind_loopback(), DEADLINE, DRAIN, ends_header(), hang_up(), HANGING_SEAT_CLIENT_TIMEOUT, INSTANCE (+6 more)

### Community 15 - "Caspar — The Critic"
Cohesion: 0.17
Nodes (11): Caspar — The Critic, Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Output format (+3 more)

### Community 16 - "Melchior — The Scientist"
Cohesion: 0.17
Nodes (11): Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Melchior — The Scientist, Output format (+3 more)

### Community 17 - "run_invalid_key_against"
Cohesion: 0.09
Nodes (13): RotationEvent, RotationKind, EmptyCompletion, ExternalFailure, OversizedResponse, ResponseContract, Schema, Timeout (+5 more)

### Community 18 - "Completion"
Cohesion: 0.08
Nodes (19): a_529_is_retried_and_the_second_attempt_succeeds(), a_refused_redirect_is_mage_local_and_never_retried(), an_oversized_response_is_not_retryable_and_has_its_own_class(), classify(), Completion, completion_new_takes_only_the_mandatory_field(), every_external_failure_shares_one_retry_class(), FailingProvider (+11 more)

### Community 19 - "main.rs"
Cohesion: 0.06
Nodes (35): a_genuine_skip_still_reports_exit_two(), a_healthy_run_can_reach_exit_zero(), a_run_that_could_not_start_is_never_a_verdict_about_the_crate(), a_scenario_filtered_out_by_no_backend_is_OUT_OF_SCOPE_not_omitted(), a_scenario_reading_one_run_never_sees_ANOTHER_runs_records(), absent_context(), BOTH_MODES_MARKER, CARGO_COLOUR_OFF (+27 more)

### Community 20 - "MAGI System Technical Documentation"
Cohesion: 0.40
Nodes (4): Exemption from CLAUDE.local.md §0.2 file-header rule, Local divergence from the pinned reference (F0, 2026-07-16), Regeneration, `src/prompts_md/` — Embedded prompt data

### Community 21 - "ollama.rs"
Cohesion: 0.12
Nodes (16): DEFAULT_CLIENT_TIMEOUT, a_mounted_prefix_survives_both_spellings(), a_root_that_really_ends_in_v1_is_read_as_the_prefix(), construction_keeps_the_real_credentials_on_the_authority(), every_accepted_spelling_yields_the_same_endpoints(), MAX_SHOW_BODY_BYTES, OPENAI_COMPAT_PREFIX, start_unresponsive_server() (+8 more)

### Community 22 - "r7.rs"
Cohesion: 0.14
Nodes (28): CompletionEvidence, DIALECT_PROBE_CAP, a_failed_completion_skips_naming_the_error(), both_dialect_scenarios_are_registered(), cut_at_the_cap(), evidence(), is_cut_at_the_cap(), measured() (+20 more)

### Community 23 - ".new"
Cohesion: 0.32
Nodes (9): a_receipt_BEFORE_the_runs_is_refused_even_though_the_estimate_was_announced(), a_receipt_is_refused_when_the_intervals_do_not_MATCH_the_announced_runs(), a_run_that_ends_badly_is_still_measured_so_the_receipt_is_not_withheld(), backend_runs_of(), CostLedger, the_cost_is_announced_BEFORE_the_runs_and_recorded_AFTER(), the_count_check_is_the_only_implementation_of_the_interval_invariant(), the_measured_interval_ENDS_with_the_runs_and_not_where_record_sits() (+1 more)

### Community 24 - "proxy.rs"
Cohesion: 0.06
Nodes (30): a_finite_drop_budget_is_spent_exactly_once_per_unit(), a_zero_drop_budget_claims_nothing(), ACCEPT_ERROR_BACKOFF, an_absurd_payload_target_does_not_overflow_the_recorded_body_cap(), an_always_budget_still_claims_after_the_counter_saturates(), BUILD_FAILED_BODY, claims_drop(), CUT_BEFORE (+22 more)

### Community 25 - "Magi"
Cohesion: 0.08
Nodes (20): a_hanging_seat_degrades_the_run_within_the_given_ceiling(), AbortGuard, build_with(), build_with_honours_the_three_values_it_takes(), default_rotations(), it_never_returns_err_no_matter_how_absurd_the_configuration(), joined_so_far(), Magi (+12 more)

### Community 27 - "without_claudecode"
Cohesion: 0.16
Nodes (15): test_build_args_includes_required_cli_flags(), test_new_claude_prefix_passes_through(), test_new_haiku_maps_to_claude_haiku_model(), test_new_invalid_model_returns_auth_error(), test_new_mixed_case_alias_returns_auth_error(), test_new_opus_maps_to_claude_opus_model(), test_new_sonnet_maps_to_claude_sonnet_model(), test_new_with_claudecode_env_returns_nested_session_error() (+7 more)

### Community 28 - "[0.5.0] - 2026-05-16"
Cohesion: 0.25
Nodes (8): [0.5.0] - 2026-05-16, Added, Backward compatibility, Changed (breaking), Documentation, Performance, Pre-merge gates (CLAUDE.local.md §6), Test count

### Community 29 - "verdict_markers.rs"
Cohesion: 0.06
Nodes (6): FENCE_RE, is_marker_line(), LINE_BREAK_RE, normalize_line(), STRIPPED_CATEGORIES_RE, test_locate_block_argument_order_is_not_symmetric()

### Community 30 - "[0.2.0] - 2026-04-18"
Cohesion: 0.29
Nodes (7): [0.2.0] - 2026-04-18, Added, Changed (breaking), Dependencies, Deprecated, Not included (deferred to v0.3.0), Security considerations

### Community 31 - "report.rs"
Cohesion: 0.05
Nodes (56): cycle_run(), a_certificate_is_refused_over_a_table_that_established_nothing(), a_certificate_that_cannot_name_its_subject_or_its_cost_is_refused(), a_certificate_that_could_not_be_written_never_replaces_the_verdict(), a_certificate_with_no_large_payload_row_says_so_instead_of_omitting_it(), a_clean_tree_gets_the_certificate_written_at_cert_path(), a_corpus_over_the_unverified_threshold_warns_in_the_certificate(), a_dirty_tree_gets_no_certificate_not_a_caveated_one() (+48 more)

### Community 32 - "[0.4.0] - 2026-05-16"
Cohesion: 0.29
Nodes (7): [0.4.0] - 2026-05-16, Added, Backward compatibility, Changed, Documentation, Performance, Test count

### Community 33 - "openai_compat.rs"
Cohesion: 0.07
Nodes (31): a_body_without_choices_is_a_contract_failure_named_for_what_is_missing(), a_control_that_cannot_be_honoured_is_declared_even_when_reasoning_came_back(), a_control_that_was_never_put_on_the_wire_is_declared_unsupported(), a_filtered_reply_is_not_answered_with_raise_your_budget(), absent_usage_leaves_the_counters_unmeasured_rather_than_zero(), an_empty_completion_names_the_budget_that_cut_it(), BODY_AS_OF_4_2_0, COMPAT_BACKEND_NAME (+23 more)

### Community 34 - "Changelog"
Cohesion: 0.14
Nodes (14): [0.1.2] - 2026-04-05, [0.3.1] - 2026-04-19, [1.0.1] - 2026-05-25, [1.1.0] - 2026-05-25, [3.2.0] - 2026-08-10, Added, Added, Changelog (+6 more)

### Community 35 - "ee.rs"
Cohesion: 0.21
Nodes (14): a_caller_holding_real_seat_state_produces_the_three_mid_run_causes(), a_seat_with_no_candidates_gets_an_empty_entry_not_a_missing_one(), a_spent_rotation_budget_is_reported_rather_than_read_as_eligible(), ActiveEntry, an_unmeasured_candidate_under_a_strict_guard_says_so(), cand(), EligibilityInputs, FallbackCandidate (+6 more)

### Community 36 - "Injection"
Cohesion: 0.17
Nodes (11): a_dropped_connection_reaches_the_client_as_a_network_error(), a_response_the_proxy_cannot_build_is_an_error_not_a_fabricated_success(), a_spent_drop_budget_forwards_the_next_request(), an_always_drop_budget_cuts_every_attempt(), an_injection_does_not_also_break_that_models_capability_probe(), an_unreadable_request_is_not_forwarded_as_an_empty_one(), fail_model_only_affects_the_named_model(), Injection (+3 more)

### Community 37 - "Validator"
Cohesion: 0.17
Nodes (9): Finding, test_finding_with_location_and_category(), clean_title(), finding_with_title(), test_clean_title_is_idempotent(), test_validate_mut_collapses_control_whitespace_in_titles(), test_validate_mut_preserves_order_of_findings(), test_validate_mut_replaces_title_with_cleaned_form() (+1 more)

### Community 38 - "build_user_prompt"
Cohesion: 0.15
Nodes (23): build_user_prompt(), fixed_nonce(), FixedRng, test_build_user_prompt_accepts_empty_content(), test_build_user_prompt_all_5_unicode_separators_positive_neutralization(), test_build_user_prompt_benign_content_canonical_format(), test_build_user_prompt_case_variant_headers_not_neutralized(), test_build_user_prompt_does_not_neutralize_wide_keywords() (+15 more)

### Community 39 - "RunResult"
Cohesion: 0.18
Nodes (14): dispatch_measured(), dispatching_alone_cannot_produce_a_receipt_the_estimate_never_preceded(), ExecutesRuns, RecordingRunner, runner::Runner, stage_specs(), the_dispatch_loop_bills_one_interval_per_backend_run(), ErosionProbe (+6 more)

### Community 40 - "e1.rs"
Cohesion: 0.05
Nodes (90): sha256_hex(), a_typed_crate_failure_is_a_verdict_about_the_crate(), an_unclassified_failure_is_read_as_the_crate_s(), blank_ctx(), CERT_PATH_SUFFIX, DEGRADED_REPORT_JSON, DEGRADED_REPORT_WITH_STRONG_LABEL_JSON, FIRST_NON_SUCCESS_STATUS (+82 more)

### Community 41 - "magi-core"
Cohesion: 0.13
Nodes (15): Architecture, Changelog, Consensus Labels, Contribution, Credentials in a provider URL, Example, Feature Flags, Features (+7 more)

### Community 42 - "report_golden.rs"
Cohesion: 0.17
Nodes (17): a_probe_answered_with_404_names_both_possible_causes_too(), an_unsuccessful_status_is_not_described_as_a_successful_answer(), classify_probe_body(), Inconclusive, NoGeneration, NotFound, UnsuccessfulStatus, Probe (+9 more)

### Community 43 - "RunSpec"
Cohesion: 0.22
Nodes (9): test_every_scripted_body_fails_and_succeeds_where_its_name_claims(), extract(), locate(), locate_block(), strip_fence(), test_extract_is_zero_copy_over_the_input(), test_locate_never_panics_on_adversarial_input(), test_locate_reports_1_based_lines_when_close_precedes_open() (+1 more)

### Community 44 - ".new"
Cohesion: 0.15
Nodes (32): make_agent(), make_consensus(), test_agent_display_fallback_to_agent_name_methods(), test_agent_line_format(), test_banner_all_lines_are_exactly_banner_width(), test_banner_consensus_line_includes_split_for_go_with_caveats(), test_banner_labels_are_column_aligned_to_max_label_len(), test_banner_lines_are_exactly_52_bytes_wide() (+24 more)

### Community 45 - "config.rs"
Cohesion: 0.05
Nodes (56): a_budget_beyond_the_ceiling_is_rejected_and_the_field_is_named(), a_correctly_spelled_override_still_loads(), a_file_that_is_still_illegal_once_every_override_is_applied_is_refused(), a_file_that_omits_seats_and_fallbacks_gets_the_built_in_ones(), a_file_value_an_override_rescues_is_judged_on_the_final_set_not_the_file_alone(), a_set_of_overrides_that_is_still_illegal_at_the_end_is_refused(), a_zero_budget_names_the_budget_and_not_the_probe_timeout(), a_zero_timeout_is_rejected_and_the_field_is_named() (+48 more)

### Community 46 - "RetryClass"
Cohesion: 0.12
Nodes (16): RetryClass, Auth, EmptyCompletion, External, Http, NestedSession, Network, NoGeneration (+8 more)

### Community 47 - "_"
Cohesion: 0.06
Nodes (5): MAX_CONTRACT_DETAIL_CHARS, REMEDY_PRESCRIBES, REMEDY_RULED_OUT, REMEDY_UNKNOWN, TRUNCATION_MARKER

### Community 48 - "build_client"
Cohesion: 0.08
Nodes (28): Agent, AGENT_FILES, agent_files_covers_every_agent_and_mode_with_distinct_names(), AgentFactory, ALL_MODES, lookup(), lookup_resolves_covered_pairs_and_rejects_uncovered_ones(), MockProvider (+20 more)

### Community 49 - "reporting.rs"
Cohesion: 0.06
Nodes (29): a_clean_run_gains_no_section_at_all(), a_fresh_record_measures_nothing_and_says_so(), a_report_from_before_this_version_also_gains_nothing(), a_report_from_the_previous_version_deserializes_as_none_not_zero(), a_report_with_no_completions_at_all_carries_no_key(), an_empty_pool_eligibility_is_still_written_to_the_wire(), an_exceeded_run_gains_exactly_one_section_naming_both_numbers(), an_older_report_without_the_field_still_deserializes() (+21 more)

### Community 50 - ".complete"
Cohesion: 0.18
Nodes (25): a_limited_class_stops_at_its_own_count_not_at_max_retries(), a_present_retry_after_meets_the_attempt_cap_for_a_configured_http_class(), test_base_zero_with_three_retries_emits_exactly_four_requests(), test_budget_exhaustion_abandons_with_typed_reason(), test_honored_retry_after_can_overrun_a_small_budget(), test_max_retries_zero_does_not_retry(), test_operation_budget_zero_yields_single_attempt(), test_retry_after_beyond_cap_abandons_with_typed_reason() (+17 more)

### Community 51 - "openai_compat_reasoning.rs"
Cohesion: 0.14
Nodes (3): FIX_C, FIX_H, OK_BODY

### Community 52 - "[0.3.0] - 2026-04-18"
Cohesion: 0.33
Nodes (6): [0.3.0] - 2026-04-18, Added, Changed (breaking), Dependencies, Not included (deferred beyond v0.3.0), Security considerations

### Community 53 - "CompletionConfig"
Cohesion: 0.19
Nodes (6): AlwaysFailsExternally, CompletionConfig, ReasoningControl, Default, Disabled, Enabled

### Community 54 - "backoff.rs"
Cohesion: 0.14
Nodes (25): CAP, fixed(), next_backoff(), parse_retry_after(), RETRY_AFTER_JITTER, RetryAfter, Absent, Honor (+17 more)

### Community 55 - ".start"
Cohesion: 0.15
Nodes (13): is_endpoint_down(), render_error(), MagiError, CrateDefect, Deserialization, EndpointDown, InputTooLarge, InsufficientAgents (+5 more)

### Community 56 - "ClaudeProvider"
Cohesion: 0.18
Nodes (4): ClaudeMessage, ClaudeProvider, ClaudeRequest, test_build_request_body_contains_all_required_fields()

### Community 64 - "stub_cli.rs"
Cohesion: 0.27
Nodes (4): load_config(), main(), MID_WRITE_EXIT, read_exactly()

### Community 65 - "prompts/mod.rs"
Cohesion: 0.09
Nodes (14): ECHO_CANARY_RECOMMENDATION, ECHO_CANARY_SUMMARY, test_guard_and_parser_agree_on_the_same_block(), test_seat_aware_validation_names_the_agent_and_mode(), test_the_error_is_actionable_on_its_own(), test_unassigned_validation_does_not_name_a_mage(), test_validate_prompt_accepts_exactly_one_ordered_pair(), test_validate_prompt_counts_markers_in_a_cr_only_prompt() (+6 more)

### Community 66 - "output_ceiling_integration.rs"
Cohesion: 0.19
Nodes (11): canonicalizing_does_not_touch_the_query_or_the_fragment(), debug_and_display_are_both_redacted(), join_path_is_idempotent_over_trailing_slash(), join_path_preserves_fragment(), join_path_preserves_query_and_appends_segments(), joining_a_segment_keeps_the_real_credentials(), joining_a_segment_produces_one_separator_not_two(), parse_error_never_echoes_the_raw_input() (+3 more)

### Community 67 - "r5.rs"
Cohesion: 0.15
Nodes (25): AGENT_BALTHASAR, AGENT_CASPAR, AGENT_MELCHIOR, both_endpoint_scenarios_are_registered(), FULL_TRIO, NAME_BLIP_REALLY_HAPPENED, NAME_DEAD_ENDPOINT_ABORTS, NAME_RECOVERED_RUN_COMPLETES (+17 more)

### Community 68 - "runner.rs"
Cohesion: 0.05
Nodes (27): SessionFacts, a_timed_out_run_reports_its_cap_verbatim(), an_assertion_that_could_not_be_tested_carries_its_reason(), BLIP_SEATS, build_with_absurd_timings(), cannot_test_is_a_skip_with_a_reason_not_a_silent_empty_result(), chat_request(), classify_error() (+19 more)

### Community 69 - "paths.rs"
Cohesion: 0.20
Nodes (9): FEATURE_MATRIX_DIR, feature_matrix_target_dir(), nothing_the_harness_generates_lands_in_the_repo(), repo_root(), resolve_deepest_existing(), smoke_dir(), the_certificate_is_the_one_declared_exception_and_it_is_named(), the_matrix_cache_is_built_outside_the_users_checkout() (+1 more)

### Community 70 - "OpenAiCompatibleProvider"
Cohesion: 0.43
Nodes (6): a_sync_that_cannot_finish_leaves_the_tracked_manifest_alone(), run_sync_from(), sync_fixtures_creates_nothing_beside_the_fixture_directory(), sync_fixtures_writes_the_same_place_from_any_directory(), sync_script_replica(), the_tracked_manifest_is_what_the_script_generates()

### Community 72 - "build_retry_prompt"
Cohesion: 0.10
Nodes (20): build_retry_prompt(), test_build_retry_prompt_appends_feedback_block_exact_format(), test_build_retry_prompt_does_not_neutralize_midline_tokens(), test_build_retry_prompt_does_not_resanitize_content(), test_build_retry_prompt_feedback_block_after_end_delimiter(), test_build_retry_prompt_includes_seven_keys_list(), test_build_retry_prompt_neutralizes_dash_variant_retry_markers(), test_build_retry_prompt_neutralizes_injected_retry_feedback_marker() (+12 more)

### Community 73 - "IneligibilityCause"
Cohesion: 0.20
Nodes (10): CandidateEligibility, IneligibilityCause, DigestCollision, LineageCondemnedRunWide, LineageFailedForThisMage, LineageHeldByAnotherMage, ModelAlreadyUsedByThisMage, RotationBudgetExhausted (+2 more)

### Community 75 - "next_step"
Cohesion: 0.29
Nodes (8): cell(), ChannelAbsence, MeansNoReasoning, MeansUnknown, default_with_an_absent_channel_is_a_measured_zero_natively_and_not_measured_on_compat(), resolve_reasoning(), the_resolution_table_has_six_cells_and_the_control_resolves_before_the_trace(), the_trace_is_carried_only_when_opted_in()

### Community 76 - ".build"
Cohesion: 0.09
Nodes (59): a_completion_record_is_built_in_exactly_one_place(), a_completion_that_failed_is_recorded_too(), a_degenerate_digest_pool_is_named_once_per_instance(), a_measured_candidate_keeps_the_strict_guard_quiet(), a_one_shot_warning_is_emitted_once_however_often_it_is_asked(), a_pool_exhausted_by_mixed_causes_is_not_named_degenerate(), a_run_with_no_cuts_still_records_one_entry_per_completion(), a_single_colliding_candidate_is_not_named_degenerate() (+51 more)

### Community 77 - "basic_analysis.rs"
Cohesion: 0.42
Nodes (8): create_provider(), main(), parse_mode(), print_usage(), ProviderArgs, read_input(), setup_console_encoding(), test_setup_console_encoding_runs_without_panic()

### Community 78 - "body_bounds.rs"
Cohesion: 0.12
Nodes (8): Severity, Critical, Info, Warning, Verdict, Approve, Conditional, Reject

### Community 79 - "ProviderError"
Cohesion: 0.22
Nodes (6): ClaudeResponse, ClaudeUsage, ContentBlock, parse_any(), parse_ok(), test_parse_claude_response_extracts_text_content()

### Community 80 - ".new"
Cohesion: 0.22
Nodes (8): test_claude_provider_model_returns_configured_model(), test_claude_provider_name_returns_claude(), test_claude_provider_new_creates_with_key_and_model(), test_claude_provider_new_rejects_unknown_model(), test_claude_provider_new_resolves_alias(), test_claude_provider_usable_without_public_request_types(), test_client_is_stored_in_struct(), test_debug_does_not_expose_api_key()

### Community 81 - "[3.1.0] - 2026-07-31"
Cohesion: 0.40
Nodes (5): [3.1.0] - 2026-07-31, Changed, Documented, Fixed, Security

### Community 82 - "upstream_reqwest_contract.rs"
Cohesion: 0.47
Nodes (7): a_client_configured_the_way_this_crate_does_it_leaks_nothing(), authorization_is_stripped_across_origins(), authorization_survives_a_same_origin_redirect(), OK_RESPONSE, redirect_to(), serve_once(), the_default_client_does_leak_a_query_secret_through_referer()

### Community 83 - "BuildOutcome"
Cohesion: 0.33
Nodes (6): build_outcome(), run_feature_matrix(), BuildOutcome, Built, CouldNotRun, DidNotBuild

### Community 84 - ".map_status_to_error"
Cohesion: 0.33
Nodes (5): test_claude_map_status_429_carries_retry_after_header(), test_map_status_401_to_auth_error(), test_map_status_403_to_auth_error(), test_map_status_429_to_http_error(), test_map_status_500_to_http_error()

### Community 85 - "s15_degradation_is_honest"
Cohesion: 0.20
Nodes (21): a_fired_injection(), analyze_produced_a_report(), report_from(), s15_ctx(), s15_degradation_is_honest(), s15_fails_the_named_agent_check_when_a_different_agent_was_injected(), s15_fails_the_strong_label_check_on_an_illegitimate_strong_label(), s15_fails_when_analyze_returned_a_typed_failure() (+13 more)

### Community 86 - ".claim_next"
Cohesion: 0.11
Nodes (34): a_candidate_with_a_measured_window_and_no_digest_still_rotates(), a_pool_exhausted_by_collisions_alone_is_recorded_as_degenerate(), a_pool_exhausted_by_mixed_causes_is_not_degenerate(), a_recorded_degenerate_pool_survives_a_later_healthy_pass(), a_single_colliding_candidate_is_not_a_degenerate_pool(), ae(), AgentRotationState, Candidate (+26 more)

### Community 87 - ".forward"
Cohesion: 0.22
Nodes (6): a_query_does_not_change_which_endpoint_a_record_names(), boxed(), build_failed(), fixed(), ProxyBody, response_chunk_stream()

### Community 88 - "preflight.rs"
Cohesion: 0.05
Nodes (43): a_config_that_is_not_a_full_trio_is_rejected_as_a_config_fault(), a_config_with_no_fallbacks_is_a_config_fault_not_a_crate_verdict(), a_config_with_one_fallback_is_a_config_fault_not_a_crate_verdict(), a_config_without_seats_is_rejected_by_name_in_the_config_step(), a_fallback_sharing_a_seats_lineage_is_rejected(), a_fallback_sharing_a_seats_model_is_rejected(), a_probe_that_is_slow_names_both_possible_causes(), a_rotation_candidate_the_backend_does_not_hold_is_refused_too() (+35 more)

### Community 91 - "TempDir"
Cohesion: 0.25
Nodes (6): check_lock_is_tracked(), the_preflight_stops_if_smoke_cargo_lock_is_not_actually_tracked(), fresh_temp_dir(), repo_where_the_negation_was_removed(), temp_root_with(), TempDir

### Community 92 - "with"
Cohesion: 0.20
Nodes (6): ends_with_segment_is_case_sensitive_and_ignores_a_trailing_slash(), parent_climbs_one_level_and_stops_at_the_root(), ProviderUrl, redacted_hides_all_query_values_and_keeps_names(), redacted_hides_userinfo_and_keeps_host(), redacted_placeholder_is_url_safe_and_not_percent_encoded()

### Community 93 - "payload.rs"
Cohesion: 0.17
Nodes (19): a_root_that_exists_but_cannot_be_read_is_reported_while_an_absent_one_is_not(), a_subdirectory_that_cannot_be_read_is_an_error_not_a_silent_skip(), a_target_landing_inside_a_multibyte_character_still_returns_exactly_target_bytes(), an_entry_the_walk_cannot_read_is_an_error_not_a_dropped_file(), BOUNDARY_PAD, CAPACITY_HEADROOM_BYTES, collect_from_entries(), collect_rs() (+11 more)

### Community 94 - "dispatch_one_agent_rotating"
Cohesion: 0.15
Nodes (15): a_mage_local_failure_does_not_condemn_the_lineage_for_the_other_seats(), a_mage_local_rotation_detail_says_what_happened_and_not_its_scope(), dispatch_one_agent_rotating(), external_failure_detail(), oversized_detail(), reasoning_tracing_fields(), test_analyze_all_agents_fail_returns_insufficient_agents(), test_analyze_no_retry_on_timeout_keeps_retried_empty() (+7 more)

### Community 95 - "body_bounds.rs"
Cohesion: 0.16
Nodes (15): a_chunked_probe_body_degrades_from_the_streaming_branch(), a_chunked_probe_body_under_the_cap_is_read_and_parsed(), a_probe_body_over_the_cap_degrades_instead_of_failing(), a_success_body_at_the_cap_is_read_whole(), a_success_body_over_the_cap_fails_rather_than_arriving_truncated(), a_verdict_body_that_is_not_utf8_fails_instead_of_being_mangled(), an_error_body_over_the_cap_keeps_its_prefix_and_announces_the_cut(), CHUNK_BYTES (+7 more)

### Community 96 - "pool_eligibility_snapshot"
Cohesion: 0.15
Nodes (24): output_with_confidence(), output_with_findings(), test_validate_accepts_confidence_at_boundaries(), test_validate_accepts_finding_with_normal_title(), test_validate_accepts_valid_agent_output(), test_validate_mut_strips_zero_width_from_titles(), test_validate_rejects_confidence_above_one(), test_validate_rejects_confidence_below_zero() (+16 more)

### Community 97 - "self_test"
Cohesion: 0.37
Nodes (17): _commit(), git(), _repo(), self_test(), absent_root(), broken_diff(), deleted(), modified() (+9 more)

### Community 98 - "attempt_model"
Cohesion: 0.06
Nodes (33): all_cases(), all_errors(), an_oversized_response_routes_to_its_own_mage_local_outcome(), attempt_model(), Condemnation, AbortsRun, MageLocal, NotAFailure (+25 more)

### Community 99 - "RunContext"
Cohesion: 0.08
Nodes (44): assert_that(), Assertion, BackendNeed, None, Required, RunContext, Scenario, Source (+36 more)

### Community 100 - "StubCli"
Cohesion: 0.16
Nodes (7): drain_stderr(), StubCli, write_blocks_without_a_drainer(), WriteProbe, Absorbed, Blocked, Failed

### Community 101 - "provider.rs"
Cohesion: 0.04
Nodes (61): a_budget_inside_the_window_says_nothing(), budget_window(), cause_chain(), cause_chain_skips_the_top_level_error(), client_build_error(), compose_at_exactly_the_cap_is_kept_whole(), compose_caps_the_head_even_with_no_cause_chain(), compose_does_not_truncate_when_under_the_cap() (+53 more)

### Community 107 - "outcome.rs"
Cohesion: 0.06
Nodes (26): a_hookless_unwind_cannot_inherit_an_earlier_panics_attribution(), a_panic_inside_a_run_is_caught_and_attributed_instead_of_killing_the_harness(), an_observation_does_not_affect_the_exit_code(), classify_panic(), crate_under_test_packages(), every_harness_only_dep_is_ABSENT_from_the_crate_under_tests_own_graph(), exit_code(), EXIT_FAILED (+18 more)

### Community 108 - "catch_all_nested_named.rs"
Cohesion: 0.12
Nodes (17): Category, BufferOverflow, DeprecatedApi, Documentation, ErrorHandling, HardcodedSecret, Injection, IntegerOverflow (+9 more)

### Community 109 - "Option"
Cohesion: 0.09
Nodes (9): an_absurd_preflight_budget_does_not_panic(), FailingProbe, InstrumentedProbe, MockProbe, MockProvider, OverlapProbe, run_preflight_within(), the_preflight_keeps_the_other_half_too() (+1 more)

### Community 113 - "prompts/mod.rs"
Cohesion: 0.33
Nodes (3): finish_reason_keeps_an_unknown_wire_value_instead_of_dropping_it(), finish_reason_other_is_capped_at_64_chars_on_a_char_boundary(), Other

### Community 115 - "Sync"
Cohesion: 0.29
Nodes (7): Basic Usage, Cost Control with Complexity Gate, Custom System Prompts, Quick Start, The Output Contract, Using the Built-in Claude CLI Provider, With Builder

### Community 116 - "ci"
Cohesion: 0.50
Nodes (3): LOCAL_BUILD_FAILED_STATUS, METHOD_UNRELAYABLE_STATUS, RELAY_BUILD_FAILED_STATUS

### Community 119 - "ProviderError"
Cohesion: 0.31
Nodes (9): a_message_of_exactly_the_cap_is_kept_whole(), a_short_external_message_survives_untouched(), an_empty_external_message_is_kept_empty(), an_oversized_external_message_is_cut_and_says_so(), external_message(), External, the_kind_reaches_the_rendered_message(), truncation_never_splits_a_four_byte_character() (+1 more)

### Community 120 - "RecordingBody"
Cohesion: 0.16
Nodes (14): Dialect, MaxCompletionTokens, MaxTokens, test_auth_header_none_when_key_absent(), test_auth_header_some_when_key_present(), test_build_request_body_carries_config_values(), test_build_request_body_has_no_stream_field(), test_build_request_body_shape() (+6 more)

### Community 121 - "check_readme_version.sh"
Cohesion: 0.46
Nodes (7): _case(), check(), manifest_version(), readme_mentions(), readme_requirements(), self_test(), check_readme_version.sh script

### Community 122 - "4. Library Architecture"
Cohesion: 0.40
Nodes (5): 4.1 Module Structure, 4.2 Dependency Flow, 4.3 Execution Pipeline, 4.4 Concurrency Model, 4. Library Architecture

### Community 127 - "P"
Cohesion: 0.40
Nodes (5): 5.1 Agent Output Schema, 5.2 Voting Rules, 5.3 Confidence Formula, 5.4 Findings Deduplication, 5. Data Schema and Consensus Protocol

### Community 128 - "1. Origin: The MAGI Supercomputers from Evangelion"
Cohesion: 0.33
Nodes (6): 1.1 Context in the Series, 1.2 The Three Units, 1.3 Decision Mechanism, 1.4 The Philosophical Principle, 1.5 Why Structured Disagreement Works, 1. Origin: The MAGI Supercomputers from Evangelion

### Community 129 - ".start"
Cohesion: 0.14
Nodes (14): a_backend_that_never_answers_is_cut_by_the_proxys_own_bound(), a_broken_response_read_is_not_answered_as_an_empty_success(), a_broken_response_read_is_not_recorded_as_an_empty_answer(), a_method_the_proxy_cannot_parse_is_not_forwarded_as_a_post(), a_poisoned_registry_degrades_but_the_proxy_keeps_serving(), a_poisoned_registry_does_not_report_a_zero_watermark(), a_poisoned_registry_makes_records_since_report_degraded_too(), a_redirect_is_relayed_verbatim_and_never_followed() (+6 more)

### Community 132 - "LineageRegistry"
Cohesion: 0.13
Nodes (13): AgentSlotGuard, LineageRegistry, reg(), test_5xx_does_not_count_toward_endpoint_down(), test_digest_collisions_cleared_so_dynamic_r5a_reevaluated(), test_endpoint_down_latch_exactly_one_true_concurrent(), test_in_play_excludes_self(), test_register_transport_condemns_run_wide() (+5 more)

### Community 133 - "AgentName"
Cohesion: 0.14
Nodes (12): cause_label(), ExtractionFailureCause, AgentIdentity, Ambiguous, EchoedExample, InvalidJson, MalformedObject, MissingMarkers (+4 more)

### Community 134 - "testkit.rs"
Cohesion: 0.06
Nodes (33): a_backend_that_does_not_hold_the_probe_model_is_INCONCLUSIVE_not_clear(), a_broken_proxy_makes_the_preflight_say_cannot_test_not_failed(), a_cold_model_passes_on_the_second_probe_attempt(), an_endpoint_slow_every_time_still_reports_cannot_test(), ALWAYS_SLOW_DELAY, AlwaysSlowStub, block_comment_depth_after(), BulkStub (+25 more)

### Community 138 - "[4.2.0] - 2026-09-23"
Cohesion: 0.29
Nodes (14): a_query_secret_never_appears_in_debug_but_its_name_does(), assert_clean(), both_forms_in_one_url_are_both_redacted_in_debug(), credentials_never_appear_in_a_transport_error(), credentials_never_reach_the_serialized_report(), ollama_credentials_never_appear_in_a_completion_error(), ollama_credentials_never_appear_in_a_probe_error(), ollama_credentials_never_reach_the_serialized_report() (+6 more)

### Community 144 - "RequestRecord"
Cohesion: 0.25
Nodes (3): RequestRecord, answered_probes(), record()

### Community 152 - "External"
Cohesion: 0.22
Nodes (12): body_with(), cfg(), provider_with(), ReasoningSpelling, EffortMinimal, EffortNone, ReasoningEnabledObject, the_declared_spelling_puts_exactly_its_key_on_the_wire_and_default_puts_none() (+4 more)

### Community 153 - "surface_string.rs"
Cohesion: 0.18
Nodes (19): AbandonReason, OperationBudgetExhausted, RetryAfterTooLong, RetryAfterUnintelligible, a_mage_local_class_survives_the_attempt_cap_exit_too(), a_mage_local_class_survives_the_retry_loop_unwrapped(), a_retry_after_that_is_too_long_abandons_with_the_incremented_count(), a_run_wide_class_still_comes_out_wrapped() (+11 more)

### Community 157 - "Magi"
Cohesion: 0.17
Nodes (12): ProviderError, Auth, EmptyCompletion, Http, NestedSession, Network, NoGeneration, Process (+4 more)

### Community 159 - "analyze_with"
Cohesion: 0.14
Nodes (19): a_recovered_run_is_not_aborted(), a_seat_provider_honours_its_three_rules(), a_truly_dead_endpoint_still_aborts_fast(), an_unreachable_quorum_without_the_latch_is_not_endpoint_down(), analyze_with(), blip_then_recover(), dead_endpoint(), joined_before_abort() (+11 more)

### Community 160 - "[4.1.0] - 2026-09-14"
Cohesion: 0.12
Nodes (13): Beh, BadJson, EmptyCompletion, External, Http5xx, Network, NoGeneration, Ok (+5 more)

### Community 163 - "LazyLock"
Cohesion: 0.24
Nodes (10): OpenAiMessage, OpenAiRequest, reasoning_field(), ReasoningField, Effort, Reasoning, ReasoningObject, TokenCap (+2 more)

### Community 164 - "1. Origin: The MAGI Supercomputers from Evangelion"
Cohesion: 0.29
Nodes (6): test_finding_new_constructs_three_field_finding(), test_finding_new_defaults_optional_fields(), test_finding_serde_roundtrip(), test_finding_serializes_file_line_null_category_always(), test_finding_stripped_title_preserves_normal_text(), test_finding_stripped_title_removes_zero_width_characters()

### Community 165 - "[4.0.0] - 2026-08-24"
Cohesion: 0.25
Nodes (8): [4.0.0] - 2026-08-24, Added, Changed, Fixed, Migration, One story, not two: the completion budget and the time budget, Removed, The defect this release exists for

### Community 167 - "Outcome"
Cohesion: 0.25
Nodes (7): completion_with_a_valid_verdict(), Outcome, ConnectionFailure, Ok, Panic, SchemaFailure, valid_verdict_text()

### Community 168 - "CompletionRecord"
Cohesion: 0.22
Nodes (17): a_clean_run_renders_no_completions_section_and_is_byte_identical(), a_completion_record_carries_the_control_that_was_asked_for(), a_disabled_control_with_a_measured_zero_is_reported(), absent_counts_render_as_a_dash_and_the_three_states_are_distinguishable(), clean_agents_and_consensus(), CompletionRecord, completions_for(), control_label() (+9 more)

### Community 173 - "run_hardening.sh"
Cohesion: 0.22
Nodes (9): an_empty_completion_prescribes_the_cap_only_where_the_cap_is_the_fix(), ExternalErrorKind, Auth, Network, Other, RateLimit, ServerError, Timeout (+1 more)

### Community 174 - "check_fixture_redaction.py"
Cohesion: 0.19
Nodes (7): check(), git_knows(), key_paths(), main(), scan_file(), self_test(), _write()

### Community 175 - "ProviderKind"
Cohesion: 0.33
Nodes (6): ProviderKind, ExternalStub, Mixed, Ollama, SingleCompletion, SingleCompletionNative

### Community 176 - "MAGI System — Complete Technical Documentation"
Cohesion: 0.29
Nodes (4): 8. Evangelion Correspondence Table, 9. Relationship to the MAGI Python Plugin, MAGI System — Complete Technical Documentation, Multi-Perspective Analysis Library for Rust

### Community 177 - "finding_id.rs"
Cohesion: 0.15
Nodes (7): de_category(), de_opt_file(), de_opt_line(), FINDING_ID_HEX_LEN, generate_finding_id(), normalize_category(), test_generate_finding_id_shape()

### Community 179 - "fuzz_target"
Cohesion: 0.20
Nodes (7): a_contract_detail_is_capped_at_the_declared_length(), a_contract_detail_under_the_cap_is_untouched(), a_multi_byte_contract_detail_is_cut_without_panicking(), ResponseContractCause, NoMessage, RedirectRefused, Unreadable

### Community 180 - "[0.6.0] - 2026-05-21"
Cohesion: 0.33
Nodes (6): [0.6.0] - 2026-05-21, Backward compatibility, Changed, Pre-merge gates (CLAUDE.local.md §6), Security, Test count

### Community 187 - "two_allows.rs"
Cohesion: 0.22
Nodes (5): an_entry_that_cannot_be_read_is_reported_not_silently_dropped(), FixtureAudit, FixtureEntry, Manifest, manifest_load_of_a_missing_file_is_an_empty_manifest_not_an_error()

### Community 191 - "check_header_sync.py"
Cohesion: 0.24
Nodes (7): changed_since(), check(), in_scope(), last_tag(), main(), parse_version(), case()

### Community 192 - "FailingProvider"
Cohesion: 0.25
Nodes (6): NativeMessage, NativeOptions, NativeRequest, the_default_control_omits_think_entirely(), the_native_request_serialises_the_four_fields_the_endpoint_needs(), the_three_controls_serialise_to_true_absent_and_false()

### Community 193 - "mock_server.rs"
Cohesion: 0.14
Nodes (6): NATIVE_OK, CapturedRequest, spawn_429_then_hang(), spawn_429_with_retry_after(), spawn_capturing(), spawn_hanging_headers()

### Community 194 - "retry_template"
Cohesion: 0.29
Nodes (7): a_budget_cut_before_the_opening_marker_is_also_attributed_to_the_budget(), a_cut_that_was_not_the_budget_also_keeps_the_old_wording(), a_known_budget_cut_stops_asking_the_model_not_to_stop(), an_unterminated_of_unknown_cause_keeps_the_old_wording(), missing_markers_without_a_budget_cut_keeps_its_own_wording(), retry_template(), the_malformed_object_cause_reaches_the_schema_template()

### Community 195 - ".with_reasoning"
Cohesion: 0.16
Nodes (6): AlwaysFails, RetryConfig, RetryProvider, test_retry_provider_default_config(), test_retry_provider_delegates_model(), test_retry_provider_delegates_name()

### Community 196 - "empty_with"
Cohesion: 0.33
Nodes (6): a_measured_zero_is_printed_not_omitted(), an_empty_completion_ends_with_the_reasoning_measurement_in_one_of_four_forms(), empty_with(), the_clause_is_appended_after_the_remedy(), the_message_never_carries_the_reasoning_text(), the_unsupported_clause_never_carries_the_reasoning_text_either()

### Community 197 - "ProviderResponse"
Cohesion: 0.24
Nodes (3): body_cap(), ProviderResponse, push_within_cap()

### Community 198 - "check_warn_once.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_warn_once.sh script

### Community 199 - "rotation.rs"
Cohesion: 0.06
Nodes (27): DEFAULT_MAX_ROTATIONS, DEFAULT_PREFLIGHT_TIMEOUT, DIGEST_COLLISION_REASON, empty(), EMPTY_LINEAGES, EMPTY_PROGRESS, empty_s(), empty_wr() (+19 more)

### Community 200 - ".announce"
Cohesion: 0.17
Nodes (9): a_run_that_finishes_is_returned_untouched(), run_catching(), RunOutcome, CannotTest, Complete, PanickedInCrate, PanickedInHarness, TimedOut (+1 more)

### Community 201 - "Manifest"
Cohesion: 0.25
Nodes (8): mark_within_cap(), mark_within_cap_at_budget_minus_one_stays_uncut(), mark_within_cap_at_exactly_the_marker_length(), mark_within_cap_at_the_budget_stays_uncut(), mark_within_cap_cuts_on_a_char_boundary_and_reserves_the_marker(), mark_within_cap_marks_even_when_the_text_fits(), mark_within_cap_one_over_the_budget_cuts_by_one_byte(), mark_within_cap_survives_a_cap_smaller_than_the_marker()

### Community 204 - "mark_within_cap"
Cohesion: 0.12
Nodes (26): completion_or_skip(), ee_scenarios(), evidence(), measured(), NAME_CUT_ARRIVES_AS_CUT, NAME_DISABLED_ON_IGNORING_MODEL, NAME_ENABLED_ON_REASONING_MODEL, NEVER_HAPPENED (+18 more)

### Community 206 - "SeatBeh"
Cohesion: 0.43
Nodes (4): test_title_length_checked_after_strip_zero_width(), test_validate_mut_atomic_no_partial_mutation_on_error(), test_validator_with_limits_uses_custom_limits(), ValidationLimits

### Community 209 - "common/mod.rs"
Cohesion: 0.33
Nodes (5): ApiErrorStatus, Absent, Unreadable, Value, de_api_error_status()

### Community 210 - "claude_cli.rs"
Cohesion: 0.06
Nodes (44): a_parse_failure_does_not_carry_the_whole_offending_value(), a_prefix_longer_than_the_cap_is_itself_capped(), an_envelope_without_a_stop_reason_leaves_finish_none(), an_out_of_range_api_error_status_is_not_an_http_error(), an_oversized_envelope_result_is_capped_and_says_so(), cap_to_error_budget(), classify_child_failure(), classify_envelope_error() (+36 more)

### Community 212 - "3. The Three Agents in Detail"
Cohesion: 0.10
Nodes (4): captured_warnings(), captured_warnings_sees_a_warning_that_was_emitted(), captured_warnings_stays_empty_when_nothing_warns(), with_config_actually_emits_the_dangerous_settings_warnings()

### Community 213 - "reasoning_field"
Cohesion: 0.33
Nodes (3): FixtureSummary, the_end_of_run_count_names_both_classes(), the_thirty_percent_warning_fires_only_strictly_above_the_threshold()

### Community 214 - "run"
Cohesion: 0.10
Nodes (22): a_backend_listing_the_whole_trio_gets_past_the_backend_step(), a_listing_larger_than_the_cap_is_not_held_in_memory(), Announcement, listed_models(), no_backend_skips_the_backend_steps_and_nothing_else(), preflight_step_order(), PreflightError, raise_proxy() (+14 more)

### Community 215 - "scenarios/mod.rs"
Cohesion: 0.18
Nodes (3): e1_contains_exactly_the_scenarios_valid_against_3_2_0(), e1_scenarios(), the_no_backend_partition_is_neither_empty_nor_everything()

### Community 216 - "make_output"
Cohesion: 0.40
Nodes (5): Injected, Drop, Respond, model_of(), names_model()

### Community 217 - "claude.rs"
Cohesion: 0.12
Nodes (22): a_non_text_block_with_a_normal_ending_is_not_reported_as_a_budget_cut(), a_non_text_contract_failure_names_the_shape_it_saw(), a_present_but_empty_thinking_payload_is_a_measured_zero_like_the_other_wire(), a_redacted_block_beside_a_readable_one_is_not_a_complete_measurement(), a_verdict_in_a_later_text_block_survives_an_empty_or_null_earlier_one(), an_anthropic_budget_cut_with_no_text_block_names_the_budget_not_a_broken_contract(), an_empty_text_block_beside_a_tool_use_is_not_a_budget_cut(), an_empty_text_block_is_an_empty_completion_like_the_other_wire() (+14 more)

### Community 218 - "CompletionTelemetry"
Cohesion: 0.14
Nodes (9): empty_completion_remedy(), an_external_implementor_can_report_real_telemetry_not_only_unmeasured(), BudgetBearing, MayExplain, RuledOut, Unknown, CompletionTelemetry, every_contract_variant_has_its_own_retry_class() (+1 more)

### Community 219 - "[3.0.0] - 2026-07-30"
Cohesion: 0.50
Nodes (4): [3.0.0] - 2026-07-30, Added, BREAKING, Changed

### Community 220 - "magi-smoke — the smoke harness"
Cohesion: 0.10
Nodes (20): 10. `cargo audit` for the harness, 11.1 The captured measurements this harness is calibrated against, 11. The reproduction that justifies the harness, 1. Three exit codes, and the difference between two of them, 2. Two dependency modes, 3. What the proxy does, and why its red is never the crate's, 4. The contention probe, and its declared scope, 5. Where it fits in the cycle (+12 more)

### Community 221 - "inner_allows_ok.rs"
Cohesion: 0.33
Nodes (6): make_output(), test_agent_output_conditional_is_not_dissenting_from_an_approve_verdict(), test_agent_output_effective_verdict_maps_conditional_to_approve(), test_agent_output_empty_findings_valid(), test_agent_output_is_dissenting_when_verdict_differs_from_the_given_one(), test_agent_output_is_not_dissenting_when_verdict_matches_the_given_one()

### Community 223 - ".new"
Cohesion: 0.14
Nodes (7): MockProbe, RoutingMockProvider, test_routing_mock_provider_can_inject_provider_errors(), test_routing_mock_provider_exhausted_sequence_errors(), test_routing_mock_provider_fails_when_no_task_local_scope(), test_routing_mock_provider_routes_by_task_local_identity(), valid_verdict_for_current_agent()

### Community 225 - ".with_partial"
Cohesion: 0.07
Nodes (12): finish_label(), MAX_EXTERNAL_MESSAGE_BYTES, DEFAULT_INPUT_WARN_TOKENS, DEFAULT_MAX_INPUT_LEN, FinishReason, Length, Load, Stop (+4 more)

### Community 227 - "ProviderError"
Cohesion: 0.17
Nodes (6): CapturingMockProvider, test_analyze_nonce_collision_returns_invalid_input(), test_analyze_shares_same_nonce_across_all_three_agents(), test_with_rng_source_injects_nonce_observable_in_user_prompt(), FastrandSource, RngLike

### Community 228 - "NotDebug"
Cohesion: 0.40
Nodes (5): a_persistent_accept_failure_backs_off_and_then_gives_up(), accept_failure_action(), AcceptFailureAction, BackOff, GiveUp

### Community 229 - "check_changelog_disclosures.py"
Cohesion: 0.21
Nodes (10): check(), _full_section(), main(), present(), _row_line(), self_test(), case(), report() (+2 more)

### Community 233 - "[2.0.0] - 2026-07-25"
Cohesion: 0.67
Nodes (3): [2.2.0] - 2026-07-27, Changed, Fixed

### Community 234 - "ProviderError"
Cohesion: 0.67
Nodes (3): [3.0.2] - 2026-07-30, Changed, Fixed

### Community 235 - "[2.0.0] - 2026-07-25"
Cohesion: 0.50
Nodes (4): [2.0.0] - 2026-07-25, Added, BREAKING, Changed

### Community 237 - "normalize_newlines"
Cohesion: 0.22
Nodes (9): neutralize_headers(), normalize_newlines(), sanitize_error_for_retry_feedback(), strip_invisibles(), test_neutralize_headers_not_bypassed_by_mongolian_vowel_separator(), test_neutralize_headers_preserves_unmatched_lines_borrowed(), test_normalize_newlines_handles_empty_string(), test_normalize_newlines_preserves_existing_lf_borrows() (+1 more)

### Community 238 - "[3.0.1] - 2026-07-30"
Cohesion: 0.50
Nodes (4): [3.0.1] - 2026-07-30, Changed, Fixed, Notes

### Community 239 - "2. Translation to the Software Engineering Domain"
Cohesion: 0.50
Nodes (4): 2.1 Conceptual Mapping, 2.2 Why Three Perspectives and Not Two or Five, 2.3 Addressing Cognitive Biases, 2. Translation to the Software Engineering Domain

### Community 251 - "FallbackPool"
Cohesion: 0.27
Nodes (10): FallbackPoolBuilder, test_duplicate_lineage_warns_but_builds(), test_empty_pool_is_valid_and_keeps_max_rotations(), test_lineage_ord_for_btree_keys(), test_push_probing_stores_both_views(), test_push_with_probe_accepts_a_provider_that_cannot_probe(), test_push_with_probe_matches_push_probing_for_the_same_object(), test_push_with_probe_mixes_with_plain_push_in_declared_order() (+2 more)

### Community 276 - "check_prose_artifacts.sh"
Cohesion: 0.57
Nodes (6): assert_no_whitespace_paths(), assert_roots_exist(), canonical_root(), scan(), scan_targets(), check_prose_artifacts.sh script

### Community 277 - "[1.0.0] - 2026-05-24"
Cohesion: 0.40
Nodes (5): [1.0.0] - 2026-05-24, Added, Changed (breaking), Notes, Security

### Community 279 - "[4.1.0] - 2026-09-14"
Cohesion: 0.50
Nodes (4): [4.1.0] - 2026-09-14, Added, Changed, Deprecated

### Community 280 - "3. The Three Agents in Detail"
Cohesion: 0.50
Nodes (4): 3.1 Melchior — The Scientist, 3.2 Balthasar — The Pragmatist, 3.3 Caspar — The Critic, 3. The Three Agents in Detail

### Community 281 - "6. Modes of Operation"
Cohesion: 0.50
Nodes (4): 6.1 Code Review, 6.2 Design, 6.3 Analysis, 6. Modes of Operation

### Community 290 - "EC fixtures — captured responses from Ollama, both wire formats"
Cohesion: 0.29
Nodes (6): EC fixtures — captured responses from Ollama, both wire formats, Files, The cold-start experiment: **GO**, The two `Enabled`/`Unsupported` captures (Task 2, 4.2.0), The two `think: false` captures, and what they are evidence FOR, Two findings the experiment was not looking for

### Community 299 - "[2.1.0] - 2026-07-27"
Cohesion: 0.67
Nodes (3): [2.1.0] - 2026-07-27, Added, Compatibility

### Community 301 - "weakened.rs"
Cohesion: 0.11
Nodes (14): is_privilege_refusal(), make_dir_link(), a_directory_link_is_skipped_rather_than_followed_out_of_the_tree(), A_MALFORMED_MARK, a_source_file_that_cannot_be_decoded_is_reported_too(), an_unreadable_path_is_reported_and_never_skipped(), COMMENT_OPENS, every_mark_outside_this_guards_own_fixtures_is_well_formed() (+6 more)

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
Cohesion: 0.38
Nodes (10): test_lookup_prompt_falls_back_to_embedded_default_when_no_override(), balthasar_prompt(), caspar_prompt(), embedded_prompt_for(), lookup_prompt(), melchior_prompt(), test_echo_canary_values_are_present_in_every_shipped_prompt(), test_prompts_match_pinned_reference_sha256() (+2 more)

### Community 323 - "LlmProvider"
Cohesion: 0.16
Nodes (13): a_replaced_provider_clears_the_probe_it_no_longer_matches(), collect_probe_targets(), default_provider(), MagiBuilder, provider_a_with_probe(), provider_b(), test_a_probe_measuring_another_model_is_filed_under_the_provider_model(), test_either_registration_door_produces_equal_builder_state() (+5 more)

### Community 339 - "AgentName"
Cohesion: 0.10
Nodes (20): Condition, ConsensusResult, DedupFinding, Dissent, RotatingDispatch, ExtractionFailure, InputSize, ReportFormatter (+12 more)

### Community 342 - "[1.1.1] - 2026-07-17"
Cohesion: 0.67
Nodes (3): [1.1.1] - 2026-07-17, Changed, Fixed

### Community 347 - "RunId"
Cohesion: 0.08
Nodes (31): RunId, CrateDefect, Degradation, DialectMaxCompletionTokens, DialectMaxTokens, EndpointBlip, EndpointDown, HappySmall (+23 more)

### Community 349 - ".verify"
Cohesion: 0.17
Nodes (20): a_file_on_disk_that_nobody_declares_is_an_orphan_too(), a_fixture_whose_hash_changed_is_rejected(), a_manifest_path_that_escapes_the_corpus_is_refused(), a_missing_fixtures_directory_is_reported_not_silently_clean(), a_nested_corpus_is_refused_because_the_walk_does_not_recurse(), a_readable_entry_is_still_crossed_against_the_manifest(), a_verified_by_naming_a_live_scenario_is_accepted(), a_verified_by_naming_no_live_scenario_is_rejected() (+12 more)

### Community 350 - "external_provider.rs"
Cohesion: 0.21
Nodes (4): describe(), main(), MinimalProvider, MyBackend

### Community 353 - "check_pending.sh"
Cohesion: 0.60
Nodes (5): resolve_self(), run_crossing(), self_test(), check_pending.sh script, six_crossings_test()

### Community 387 - "Migrating from 3.2.0 to 4.0.0"
Cohesion: 0.12
Nodes (16): 1. `complete()` returns `Completion`, not `String`, 2. `RotationKind` gains four variants and becomes `#[non_exhaustive]`, 3. `ProviderError::Http { status: 0 }` no longer exists, 4. `OllamaProvider` completes on `/api/chat`, 5. `CompletionConfig::max_tokens` defaults to `16_384`, 6. `MagiReport` gains `completions`, 7. The vendor termination vocabularies are fully translated, 8. `ClaudeProvider::parse_response` is gone (+8 more)

## Knowledge Gaps
- **222 isolated node(s):** `Absorbed`, `Blocked`, `AbortsRun`, `MageLocal`, `NotAFailure` (+217 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1400 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **31 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AgentName` connect `AgentName` to `consensus.rs`, `ReportConfig`, `_`, `LineageRegistry`, `schema.rs`, `test_support.rs`, `Magi`, `analyze_with`, `ee.rs`, `RunResult`, `e1.rs`, `Outcome`, `CompletionRecord`, `.new`, `config.rs`, `build_client`, `reporting.rs`, `.start`, `balthasar_prompt`, `prompts/mod.rs`, `LlmProvider`, `runner.rs`, `r5.rs`, `rotation.rs`, `mark_within_cap`, `.build`, `.claim_next`, `.new`, `.with_partial`, `attempt_model`, `RunContext`, `ProviderError`?**
  _High betweenness centrality (0.042) - this node is a cross-community bridge._
- **What connects `Absorbed`, `Blocked`, `AbortsRun` to the rest of the system?**
  _222 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `rotation_integration.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06866002214839424 - nodes in this community are weakly interconnected._
- **Why does `LlmProvider` connect `LlmProvider` to `rotation_integration.rs`, `_`, `test_support.rs`, `common/mod.rs`, `Completion`, `ollama.rs`, `analyze_with`, `[4.1.0] - 2026-09-14`, `openai_compat.rs`, `ee.rs`, `build_client`, `.complete`, `CompletionConfig`, `ClaudeProvider`, `decoupled_probe.rs`, `OllamaProvider`, `.with_reasoning`, `runner.rs`, `rotation.rs`, `.build`, `basic_analysis.rs`, `claude_cli.rs`, `git`, `claude.rs`, `dispatch_one_agent_rotating`, `external_provider.rs`, `.new`, `.with_partial`, `attempt_model`, `ProviderError`, `provider.rs`, `Option`, `[3.0.1] - 2026-07-30`, `FallbackPool`?**
  _High betweenness centrality (0.035) - this node is a cross-community bridge._
- **Should `e2.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.036414565826330535 - nodes in this community are weakly interconnected._
- **Why does `CompletionConfig` connect `CompletionConfig` to `_`, `test_support.rs`, `common/mod.rs`, `Completion`, `ollama.rs`, `External`, `surface_string.rs`, `analyze_with`, `openai_compat.rs`, `build_client`, `.complete`, `ClaudeProvider`, `decoupled_probe.rs`, `runner.rs`, `rotation.rs`, `claude_cli.rs`, `preflight.rs`, `claude.rs`, `dispatch_one_agent_rotating`, `external_provider.rs`, `.new`, `.with_partial`, `attempt_model`, `ProviderError`, `provider.rs`, `Option`, `[3.0.1] - 2026-07-30`, `RecordingBody`?**
  _High betweenness centrality (0.028) - this node is a cross-community bridge._
- **Should `consensus.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05998763141620284 - nodes in this community are weakly interconnected._