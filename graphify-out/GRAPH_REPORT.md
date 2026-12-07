# Graph Report - MAGI-Core  (2026-12-03)

## Corpus Check
- 208 files · ~475,080 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 9 file(s) not represented in the graph (top: (none) 6, .toml 1, .example 1)

## Summary
- 4397 nodes · 9416 edges · 293 communities (193 shown, 100 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 221 edges (avg confidence: 0.85)
- Token cost: 0 input · 260,378 output

## Graph Freshness
- Built from commit: `a541135f`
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
- claude_cli_integration.rs
- provider_url.rs
- Balthasar — The Pragmatist
- gen_magi_ref_prompts.py
- Caspar — The Critic
- Melchior — The Scientist
- Lineage
- ProviderError
- main.rs
- MAGI System Technical Documentation
- ollama.rs
- r7.rs
- .new
- proxy.rs
- .dispatch_with_rotation
- magi_report_v0_3_1.json fixture
- make_output
- [0.5.0] - 2026-05-16
- verdict_markers.rs
- [0.2.0] - 2026-04-18
- report.rs
- [0.4.0] - 2026-05-16
- openai_compat.rs
- Changelog
- FallbackPool
- Injection
- build_user_prompt
- RunResult
- e1.rs
- magi-core
- Inconclusive
- locate_block
- .new
- config.rs
- ProviderError
- _
- agent.rs
- reporting.rs
- .complete
- [0.3.0] - 2026-04-18
- backoff.rs
- MagiError
- Voting rules + confidence formula
- Evangelion MAGI origin (Naoko Akagi)
- MAGI System Technical Documentation
- sample_results
- CycleRun
- prompts/mod.rs
- .parse
- r5.rs
- runner.rs
- paths.rs
- run_sync_from
- build_retry_prompt
- 6. Modes of Operation
- ProviderError
- resolve_reasoning
- .build
- Report
- Severity
- .leak
- stub_that_redirects_once
- [3.1.0] - 2026-07-31
- WarnOnce
- InstrumentedProbe
- s15_degradation_is_honest
- .claim_next
- SpyProxy
- preflight.rs
- SlowFailingProvider
- super
- TempDir
- ProviderUrl
- payload.rs
- .new
- body_bounds.rs
- .new
- self_test
- attempt_model
- RunContext
- StubCli
- provider.rs
- X
- Condemnation
- outcome.rs
- Category
- Option
- [1.1.0] - 2026-05-25
- BTreeMap
- Default
- .from_wire
- ProviderError
- Sync
- StatusCode
- ProviderError
- ProviderError
- ProviderError
- .with_dialect
- check_readme_version.sh
- 4. Library Architecture
- BTreeMap
- ProviderError
- ProviderError
- ProviderError
- P
- 1. Origin: The MAGI Supercomputers from Evangelion
- .start
- Debug
- Duration
- LineageRegistry
- ExtractionFailureCause
- testkit.rs
- String
- redaction_negative.rs
- check_calibration.sh
- .leak
- RequestRecord
- .leak
- .leak
- ReasoningSpelling
- abandon
- ProviderError
- analyze_with
- Beh
- .validate
- probe
- reasoning_field
- .new
- [4.0.0] - 2026-08-24
- check_no_deprecated_ctors.sh
- Completion
- CompletionRecord
- pattern0strlit_bad.rs
- pattern0strlit_good.rs
- sync-fixtures.sh
- Drop
- ExternalErrorKind
- check_fixture_redaction.py
- Seat
- MAGI System — Complete Technical Documentation
- finding_id.rs
- ResponseContractCause
- [0.6.0] - 2026-05-21
- serial
- Manifest
- check_header_sync.py
- NativeMessage
- duration
- retry_template
- MockProvider
- empty_with
- ProviderResponse
- check_warn_once.sh
- rotation.rs
- RunOutcome
- mark_within_cap
- smoke-certificate.md
- .new
- super
- audit_published_package
- ValidationLimits
- Value
- claude_cli.rs
- duration
- FixtureSummary
- run
- .injected_response
- claude.rs
- BudgetBearing
- [3.0.0] - 2026-07-30
- magi-smoke — the smoke harness
- make_output
- ProviderError
- .new
- prelude.rs
- magi-core
- CapturingMockProvider
- AcceptFailureAction
- check_changelog_disclosures.py
- HEADER_RE
- [2.2.0] - 2026-07-27
- [3.0.2] - 2026-07-30
- [2.0.0] - 2026-07-25
- normalize_newlines
- [3.0.1] - 2026-07-30
- 2. Translation to the Software Engineering Domain
- OpenAiCompatibleProvider
- pattern1debug_good.rs
- magi-smoke
- ProviderError
- FallbackPool
- pattern1pretty_good.rs
- pattern1tostring_good.rs
- X
- Validation
- Duration
- .send
- ProviderError
- ProviderError
- ProviderRequest
- ProviderError
- check_prose_artifacts.sh
- [1.0.0] - 2026-05-24
- ConnectionDropped
- [4.1.0] - 2026-09-14
- 3. The Three Agents in Detail
- 6. Modes of Operation
- EC fixtures — captured responses from Ollama, both wire formats
- pattern7builderalias_bad.rs
- pattern7default_bad.rs
- pattern7default_good.rs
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
- decoupled_probe.rs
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
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1debug_good.rs → src/provider.rs
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1display_good.rs → src/provider.rs
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1pretty_good.rs → src/provider.rs
- `f()` --calls--> `compose_transport_message()`  [INFERRED]
  ci/fixtures/redaction/pattern1tostring_good.rs → src/provider.rs

## Import Cycles
- 2-file cycle: `src/error.rs -> src/provider.rs -> src/error.rs`
- 2-file cycle: `src/orchestrator.rs -> src/test_support.rs -> src/orchestrator.rs`

## Communities (293 total, 100 thin omitted)

### Community 0 - "rotation_integration.rs"
Cohesion: 0.06
Nodes (26): build_with_absurd_timings(), Magi, build_oversized_case(), build_schema_local_case(), build_trio_with_caspar(), build_two_5xx_with_local_fallbacks(), build_two_external_failing_no_fallback(), build_two_failing_with_single_free_fallback() (+18 more)

### Community 1 - "e2.rs"
Cohesion: 0.04
Nodes (79): content_failure_detail(), CONVERGED_TOKEN_CEILING, e2_scenarios(), erosion_ctx(), LEGACY_COMPAT_PATH, LIVE_FOOTPRINT, MEASURED_ZERO, NAME_ABORTS (+71 more)

### Community 2 - "consensus.rs"
Cohesion: 0.05
Nodes (77): a_score_equal_to_epsilon_classifies_as_hold_deliberately(), agent(), CONFIDENCE_OF, ConsensusConfig, ConsensusEngine, dedup_key(), DedupKey, Id (+69 more)

### Community 3 - "validate.rs"
Cohesion: 0.07
Nodes (4): clean_title(), CONTROL_WHITESPACE_RE, INVISIBLE_AND_SEPARATOR_RE, test_clean_title_is_idempotent()

### Community 4 - "ReportConfig"
Cohesion: 0.14
Nodes (12): ReportConfig, .MIN_BANNER_WIDTH, ReportError, BannerTooSmall, NonAsciiTitle, test_banner_verdict_preserved_when_label_exceeds_width(), test_new_checked_accepts_all_ascii_titles(), test_new_checked_rejects_banner_width_too_small() (+4 more)

### Community 5 - "_"
Cohesion: 0.03
Nodes (90): a_completion_record_is_built_in_exactly_one_place(), a_crate_defect_records_nothing_because_its_report_will_not_exist(), a_missing_key_is_a_malformed_object(), a_timed_out_attempt_is_recorded_with_nothing_measured(), a_wrong_type_is_also_malformed_object_not_invalid_json(), agent_timeout_message(), all_cases(), all_errors() (+82 more)

### Community 6 - "migrate_openai_compat_constructors.py"
Cohesion: 0.14
Nodes (7): discover(), _find_matching_close_paren(), main(), qualified_paths(), rewrite_line(), Site, _split_last_argument()

### Community 8 - "ollama_wire.rs"
Cohesion: 0.07
Nodes (29): a_backend_without_a_channel_declares_it_when_asked_to_reason(), a_control_the_model_ignored_is_declared_unsupported_on_the_native_wire(), a_native_empty_completion_carries_the_reasoning_it_burned(), a_native_empty_without_the_footprint_falls_back_to_empty_completion(), an_ignored_control_reaches_the_empty_completion_message(), an_overlong_done_reason_is_capped_as_it_is_deserialized(), disabled_with_no_thinking_is_a_measured_zero(), done_reason_body() (+21 more)

### Community 10 - "user_prompt.rs"
Cohesion: 0.06
Nodes (3): MAX_ERROR_CHARS, RETRY_FEEDBACK_DASH_VARIANTS, VERDICT_MARKER_TOKENS

### Community 11 - "claude_cli_integration.rs"
Cohesion: 0.08
Nodes (29): an_absent_api_status_is_distinguishable_from_an_unreadable_one(), an_out_of_range_api_error_status_is_not_an_http_error(), an_unknown_stop_reason_is_not_mapped_to_stop(), test_parse_cli_output_error_flag_returns_process_error(), the_cli_status_is_classified_like_the_http_path(), big_prompt(), cannot_test(), CAPTURED_404 (+21 more)

### Community 12 - "provider_url.rs"
Cohesion: 0.10
Nodes (14): MAX_ERROR_BODY_PREFIX_BYTES, a_partial_read_stays_within_the_cap_including_its_marker(), BYTES_PER_TOKEN_CEILING, diagnostic_truncation_is_announced_and_utf8_safe(), diagnostic_under_the_cap_is_untouched(), mark_truncated(), mark_truncated_at_exactly_the_cap_still_cuts_and_marks(), marking_a_short_text_does_not_pad_it() (+6 more)

### Community 13 - "Balthasar — The Pragmatist"
Cohesion: 0.17
Nodes (11): Balthasar — The Pragmatist, Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Output format (+3 more)

### Community 14 - "gen_magi_ref_prompts.py"
Cohesion: 0.16
Nodes (5): main(), main(), verify_sha_exists(), apply_divergences(), read_blob()

### Community 15 - "Caspar — The Critic"
Cohesion: 0.17
Nodes (11): Caspar — The Critic, Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Output format (+3 more)

### Community 16 - "Melchior — The Scientist"
Cohesion: 0.17
Nodes (11): Constraints, Finding calibration (code-review mode only), In analysis mode, In code review mode, In design mode, Input format, Melchior — The Scientist, Output format (+3 more)

### Community 17 - "Lineage"
Cohesion: 0.08
Nodes (18): digest_collision(), EMPTY_LINEAGES, EMPTY_PROGRESS, Lineage, RotationEvent, RotationKind, EmptyCompletion, ExternalFailure (+10 more)

### Community 18 - "ProviderError"
Cohesion: 0.10
Nodes (18): a_refused_redirect_is_mage_local_and_never_retried(), an_oversized_response_is_not_retryable_and_has_its_own_class(), cause_chain(), cause_chain_skips_the_top_level_error(), classify(), client_build_error(), every_contract_variant_has_its_own_retry_class(), every_external_failure_shares_one_retry_class() (+10 more)

### Community 19 - "main.rs"
Cohesion: 0.05
Nodes (42): a_genuine_skip_still_reports_exit_two(), a_healthy_run_can_reach_exit_zero(), a_run_that_could_not_start_is_never_a_verdict_about_the_crate(), a_scenario_filtered_out_by_no_backend_is_OUT_OF_SCOPE_not_omitted(), a_scenario_reading_one_run_never_sees_ANOTHER_runs_records(), absent_context(), BOTH_MODES_MARKER, build_outcome() (+34 more)

### Community 20 - "MAGI System Technical Documentation"
Cohesion: 0.40
Nodes (4): Exemption from CLAUDE.local.md §0.2 file-header rule, Local divergence from the pinned reference (F0, 2026-07-16), Regeneration, `src/prompts_md/` — Embedded prompt data

### Community 21 - "ollama.rs"
Cohesion: 0.10
Nodes (14): DEFAULT_CLIENT_TIMEOUT, a_mounted_prefix_survives_both_spellings(), a_root_that_really_ends_in_v1_is_read_as_the_prefix(), construction_keeps_the_real_credentials_on_the_authority(), every_accepted_spelling_yields_the_same_endpoints(), MAX_SHOW_BODY_BYTES, OllamaProvider, OPENAI_COMPAT_PREFIX (+6 more)

### Community 22 - "r7.rs"
Cohesion: 0.14
Nodes (27): CompletionEvidence, DIALECT_PROBE_CAP, a_failed_completion_skips_naming_the_error(), both_dialect_scenarios_are_registered(), cut_at_the_cap(), evidence(), is_cut_at_the_cap(), NAME_DEFAULT_DIALECT_CUTS (+19 more)

### Community 23 - ".new"
Cohesion: 0.32
Nodes (9): a_receipt_BEFORE_the_runs_is_refused_even_though_the_estimate_was_announced(), a_receipt_is_refused_when_the_intervals_do_not_MATCH_the_announced_runs(), a_run_that_ends_badly_is_still_measured_so_the_receipt_is_not_withheld(), backend_runs_of(), CostLedger, the_cost_is_announced_BEFORE_the_runs_and_recorded_AFTER(), the_count_check_is_the_only_implementation_of_the_interval_invariant(), the_measured_interval_ENDS_with_the_runs_and_not_where_record_sits() (+1 more)

### Community 24 - "proxy.rs"
Cohesion: 0.06
Nodes (30): a_finite_drop_budget_is_spent_exactly_once_per_unit(), a_zero_drop_budget_claims_nothing(), ACCEPT_ERROR_BACKOFF, an_absurd_payload_target_does_not_overflow_the_recorded_body_cap(), an_always_budget_still_claims_after_the_counter_saturates(), BUILD_FAILED_BODY, claims_drop(), CUT_BEFORE (+22 more)

### Community 25 - ".dispatch_with_rotation"
Cohesion: 0.11
Nodes (19): a_crate_defect_aborts_even_when_the_quorum_is_reachable(), a_crate_defect_outranks_a_simultaneous_endpoint_outage(), a_mage_local_failure_does_not_condemn_the_lineage_for_the_other_seats(), a_mage_local_rotation_detail_says_what_happened_and_not_its_scope(), AbortGuard, default_rotations(), dispatch_one_agent_rotating(), external_failure_detail() (+11 more)

### Community 27 - "make_output"
Cohesion: 0.40
Nodes (4): Adding a pair, One pair per ALTERNATIVE, not per rule, Redaction-gate fixtures, Verifying a change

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
Cohesion: 0.09
Nodes (23): a_certificate_that_could_not_be_written_never_replaces_the_verdict(), a_clean_tree_gets_the_certificate_written_at_cert_path(), a_dirty_tree_gets_no_certificate_not_a_caveated_one(), a_fixture_repository_is_removed_when_its_guard_drops(), an_observation_renders_its_marker_and_its_measurement(), both_renderers_name_the_cap_that_was_exceeded_rather_than_an_overrun(), CERT_PATH, FAIL_MARKER (+15 more)

### Community 32 - "[0.4.0] - 2026-05-16"
Cohesion: 0.29
Nodes (7): [0.4.0] - 2026-05-16, Added, Backward compatibility, Changed, Documentation, Performance, Test count

### Community 33 - "openai_compat.rs"
Cohesion: 0.07
Nodes (31): a_body_without_choices_is_a_contract_failure_named_for_what_is_missing(), a_control_that_cannot_be_honoured_is_declared_even_when_reasoning_came_back(), a_control_that_was_never_put_on_the_wire_is_declared_unsupported(), a_filtered_reply_is_not_answered_with_raise_your_budget(), absent_usage_leaves_the_counters_unmeasured_rather_than_zero(), an_empty_completion_names_the_budget_that_cut_it(), BODY_AS_OF_4_2_0, COMPAT_BACKEND_NAME (+23 more)

### Community 34 - "Changelog"
Cohesion: 0.14
Nodes (14): [0.1.2] - 2026-04-05, [0.3.1] - 2026-04-19, [1.0.1] - 2026-05-25, [1.1.0] - 2026-05-25, [3.2.0] - 2026-08-10, Added, Added, Changelog (+6 more)

### Community 35 - "FallbackPool"
Cohesion: 0.21
Nodes (14): a_caller_holding_real_seat_state_produces_the_three_mid_run_causes(), a_seat_with_no_candidates_gets_an_empty_entry_not_a_missing_one(), a_spent_rotation_budget_is_reported_rather_than_read_as_eligible(), ActiveEntry, an_unmeasured_candidate_under_a_strict_guard_says_so(), cand(), EligibilityInputs, FallbackCandidate (+6 more)

### Community 36 - "Injection"
Cohesion: 0.15
Nodes (12): a_dropped_connection_reaches_the_client_as_a_network_error(), a_poisoned_injection_lock_keeps_injecting_and_marks_degraded(), a_response_the_proxy_cannot_build_is_an_error_not_a_fabricated_success(), a_spent_drop_budget_forwards_the_next_request(), an_always_drop_budget_cuts_every_attempt(), an_injection_does_not_also_break_that_models_capability_probe(), an_unreadable_request_is_not_forwarded_as_an_empty_one(), fail_model_only_affects_the_named_model() (+4 more)

### Community 38 - "build_user_prompt"
Cohesion: 0.15
Nodes (23): build_user_prompt(), fixed_nonce(), FixedRng, test_build_user_prompt_accepts_empty_content(), test_build_user_prompt_all_5_unicode_separators_positive_neutralization(), test_build_user_prompt_benign_content_canonical_format(), test_build_user_prompt_case_variant_headers_not_neutralized(), test_build_user_prompt_does_not_neutralize_wide_keywords() (+15 more)

### Community 39 - "RunResult"
Cohesion: 0.17
Nodes (15): dispatch_measured(), dispatching_alone_cannot_produce_a_receipt_the_estimate_never_preceded(), ExecutesRuns, RecordingRunner, runner::Runner, stage_specs(), the_dispatch_loop_bills_one_interval_per_backend_run(), cannot_test_is_a_skip_with_a_reason_not_a_silent_empty_result() (+7 more)

### Community 40 - "e1.rs"
Cohesion: 0.05
Nodes (87): a_typed_crate_failure_is_a_verdict_about_the_crate(), an_unclassified_failure_is_read_as_the_crate_s(), blank_ctx(), CERT_PATH_SUFFIX, DEGRADED_REPORT_JSON, DEGRADED_REPORT_WITH_STRONG_LABEL_JSON, e1_contains_exactly_the_scenarios_valid_against_3_2_0(), e1_scenarios() (+79 more)

### Community 41 - "magi-core"
Cohesion: 0.13
Nodes (15): Architecture, Changelog, Consensus Labels, Contribution, Credentials in a provider URL, Example, Feature Flags, Features (+7 more)

### Community 42 - "Inconclusive"
Cohesion: 0.24
Nodes (12): a_probe_answered_with_404_names_both_possible_causes_too(), an_unsuccessful_status_is_not_described_as_a_successful_answer(), classify_probe_body(), Inconclusive, NoGeneration, NotFound, UnsuccessfulStatus, Probe (+4 more)

### Community 43 - "locate_block"
Cohesion: 0.20
Nodes (9): extract(), locate(), locate_block(), strip_fence(), test_extract_is_zero_copy_over_the_input(), test_locate_never_panics_on_adversarial_input(), test_locate_reports_1_based_lines_when_close_precedes_open(), VerdictExtractionError (+1 more)

### Community 44 - ".new"
Cohesion: 0.16
Nodes (31): make_agent(), make_consensus(), test_agent_display_fallback_to_agent_name_methods(), test_agent_line_format(), test_banner_all_lines_are_exactly_banner_width(), test_banner_consensus_line_includes_split_for_go_with_caveats(), test_banner_labels_are_column_aligned_to_max_label_len(), test_banner_lines_are_exactly_52_bytes_wide() (+23 more)

### Community 45 - "config.rs"
Cohesion: 0.05
Nodes (51): a_budget_beyond_the_ceiling_is_rejected_and_the_field_is_named(), a_correctly_spelled_override_still_loads(), a_file_that_is_still_illegal_once_every_override_is_applied_is_refused(), a_file_that_omits_seats_and_fallbacks_gets_the_built_in_ones(), a_file_value_an_override_rescues_is_judged_on_the_final_set_not_the_file_alone(), a_set_of_overrides_that_is_still_illegal_at_the_end_is_refused(), a_zero_budget_names_the_budget_and_not_the_probe_timeout(), a_zero_timeout_is_rejected_and_the_field_is_named() (+43 more)

### Community 46 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Process, ResponseTooLarge, RetryAbandoned, Timeout (+1 more)

### Community 47 - "_"
Cohesion: 0.06
Nodes (5): MAX_CONTRACT_DETAIL_CHARS, REMEDY_PRESCRIBES, REMEDY_RULED_OUT, REMEDY_UNKNOWN, TRUNCATION_MARKER

### Community 48 - "agent.rs"
Cohesion: 0.08
Nodes (28): Agent, AGENT_FILES, agent_files_covers_every_agent_and_mode_with_distinct_names(), AgentFactory, ALL_MODES, lookup(), lookup_resolves_covered_pairs_and_rejects_uncovered_ones(), MockProvider (+20 more)

### Community 49 - "reporting.rs"
Cohesion: 0.06
Nodes (30): DedupFinding, a_clean_run_gains_no_section_at_all(), a_fresh_record_measures_nothing_and_says_so(), a_report_from_before_this_version_also_gains_nothing(), a_report_from_the_previous_version_deserializes_as_none_not_zero(), a_report_with_no_completions_at_all_carries_no_key(), an_empty_pool_eligibility_is_still_written_to_the_wire(), an_exceeded_run_gains_exactly_one_section_naming_both_numbers() (+22 more)

### Community 50 - ".complete"
Cohesion: 0.18
Nodes (25): a_limited_class_stops_at_its_own_count_not_at_max_retries(), a_present_retry_after_meets_the_attempt_cap_for_a_configured_http_class(), test_base_zero_with_three_retries_emits_exactly_four_requests(), test_budget_exhaustion_abandons_with_typed_reason(), test_honored_retry_after_can_overrun_a_small_budget(), test_max_retries_zero_does_not_retry(), test_operation_budget_zero_yields_single_attempt(), test_retry_after_beyond_cap_abandons_with_typed_reason() (+17 more)

### Community 52 - "[0.3.0] - 2026-04-18"
Cohesion: 0.33
Nodes (6): [0.3.0] - 2026-04-18, Added, Changed (breaking), Dependencies, Not included (deferred beyond v0.3.0), Security considerations

### Community 54 - "backoff.rs"
Cohesion: 0.08
Nodes (38): CAP, fixed(), next_backoff(), parse_retry_after(), RETRY_AFTER_JITTER, RetryAfter, Absent, Honor (+30 more)

### Community 55 - "MagiError"
Cohesion: 0.12
Nodes (15): is_endpoint_down(), render_error(), MagiError, CrateDefect, Deserialization, EndpointDown, InputTooLarge, InsufficientAgents (+7 more)

### Community 62 - "sample_results"
Cohesion: 0.23
Nodes (17): a_certificate_is_refused_over_a_table_that_established_nothing(), a_certificate_that_cannot_name_its_subject_or_its_cost_is_refused(), a_certificate_with_no_large_payload_row_says_so_instead_of_omitting_it(), a_corpus_over_the_unverified_threshold_warns_in_the_certificate(), a_run_with_a_failed_assertion_gets_no_certificate_at_all(), a_timeout_refuses_the_certificate_and_a_skip_still_does_not(), clean_repo(), only_the_second_cycle_run_emits_a_certificate() (+9 more)

### Community 63 - "CycleRun"
Cohesion: 0.15
Nodes (11): cycle_run(), a_harness_fault_reports_the_cycle_run_it_actually_was(), a_row_that_belongs_to_no_run_is_not_attributed_to_one(), a_time_failure_renders_visibly_different_from_an_assertion_failure(), both_renderers_carry_the_scenario_id_its_field_promises(), cycle_run_label(), CycleRun, First (+3 more)

### Community 65 - "prompts/mod.rs"
Cohesion: 0.09
Nodes (14): ECHO_CANARY_RECOMMENDATION, ECHO_CANARY_SUMMARY, test_guard_and_parser_agree_on_the_same_block(), test_seat_aware_validation_names_the_agent_and_mode(), test_the_error_is_actionable_on_its_own(), test_unassigned_validation_does_not_name_a_mage(), test_validate_prompt_accepts_exactly_one_ordered_pair(), test_validate_prompt_counts_markers_in_a_cr_only_prompt() (+6 more)

### Community 66 - ".parse"
Cohesion: 0.19
Nodes (11): canonicalizing_does_not_touch_the_query_or_the_fragment(), debug_and_display_are_both_redacted(), join_path_is_idempotent_over_trailing_slash(), join_path_preserves_fragment(), join_path_preserves_query_and_appends_segments(), joining_a_segment_keeps_the_real_credentials(), joining_a_segment_produces_one_separator_not_two(), parse_error_never_echoes_the_raw_input() (+3 more)

### Community 67 - "r5.rs"
Cohesion: 0.14
Nodes (25): BLIP_SEATS, AGENT_BALTHASAR, AGENT_CASPAR, AGENT_MELCHIOR, both_endpoint_scenarios_are_registered(), FULL_TRIO, NAME_BLIP_REALLY_HAPPENED, NAME_DEAD_ENDPOINT_ABORTS (+17 more)

### Community 68 - "runner.rs"
Cohesion: 0.06
Nodes (21): SessionFacts, a_timed_out_run_reports_its_cap_verbatim(), an_assertion_that_could_not_be_tested_carries_its_reason(), classify_error(), COMPAT_COMPLETIONS_PATH, COMPLETION_PATHS, COMPLETIONS_PATH, CRATE_DEFECT_BODY (+13 more)

### Community 69 - "paths.rs"
Cohesion: 0.20
Nodes (9): FEATURE_MATRIX_DIR, feature_matrix_target_dir(), nothing_the_harness_generates_lands_in_the_repo(), repo_root(), resolve_deepest_existing(), smoke_dir(), the_certificate_is_the_one_declared_exception_and_it_is_named(), the_matrix_cache_is_built_outside_the_users_checkout() (+1 more)

### Community 70 - "run_sync_from"
Cohesion: 0.43
Nodes (6): a_sync_that_cannot_finish_leaves_the_tracked_manifest_alone(), run_sync_from(), sync_fixtures_creates_nothing_beside_the_fixture_directory(), sync_fixtures_writes_the_same_place_from_any_directory(), sync_script_replica(), the_tracked_manifest_is_what_the_script_generates()

### Community 72 - "build_retry_prompt"
Cohesion: 0.10
Nodes (20): build_retry_prompt(), test_build_retry_prompt_appends_feedback_block_exact_format(), test_build_retry_prompt_does_not_neutralize_midline_tokens(), test_build_retry_prompt_does_not_resanitize_content(), test_build_retry_prompt_feedback_block_after_end_delimiter(), test_build_retry_prompt_includes_seven_keys_list(), test_build_retry_prompt_neutralizes_dash_variant_retry_markers(), test_build_retry_prompt_neutralizes_injected_retry_feedback_marker() (+12 more)

### Community 73 - "6. Modes of Operation"
Cohesion: 0.43
Nodes (6): fail(), fixture_meta(), prod_only(), self_test(), check_redaction.sh script, skeleton()

### Community 74 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 75 - "resolve_reasoning"
Cohesion: 0.29
Nodes (8): cell(), ChannelAbsence, MeansNoReasoning, MeansUnknown, default_with_an_absent_channel_is_a_measured_zero_natively_and_not_measured_on_compat(), resolve_reasoning(), the_resolution_table_has_six_cells_and_the_control_resolves_before_the_trace(), the_trace_is_carried_only_when_opted_in()

### Community 76 - ".build"
Cohesion: 0.10
Nodes (53): a_completion_that_failed_is_recorded_too(), a_degenerate_digest_pool_is_named_once_per_instance(), a_measured_candidate_keeps_the_strict_guard_quiet(), a_pool_exhausted_by_mixed_causes_is_not_named_degenerate(), a_run_with_no_cuts_still_records_one_entry_per_completion(), a_single_colliding_candidate_is_not_named_degenerate(), a_strict_guard_with_nothing_measured_warns_and_still_completes(), contract_prompt() (+45 more)

### Community 77 - "Report"
Cohesion: 0.26
Nodes (4): a_verdict_about_the_crate_outranks_our_own_failure_to_certify(), AssertionRow, CertificateFacts, Report

### Community 78 - "Severity"
Cohesion: 0.20
Nodes (4): Severity, Critical, Info, Warning

### Community 81 - "[3.1.0] - 2026-07-31"
Cohesion: 0.40
Nodes (5): [3.1.0] - 2026-07-31, Changed, Documented, Fixed, Security

### Community 83 - "WarnOnce"
Cohesion: 0.13
Nodes (14): a_one_shot_warning_is_emitted_once_however_often_it_is_asked(), a_probe_declaring_another_model_is_named_not_rejected(), a_probe_declaring_its_own_model_is_quiet(), a_probe_that_claims_nothing_is_checked_against_nothing(), DeclaringProbe, two_probes_for_one_model_are_named(), warn_bit_mask(), warn_on_probe_disagreement() (+6 more)

### Community 84 - "InstrumentedProbe"
Cohesion: 0.47
Nodes (5): an_absurd_preflight_budget_does_not_panic(), InstrumentedProbe, run_preflight_within(), the_preflight_keeps_the_other_half_too(), the_preflight_keeps_what_it_did_measure()

### Community 85 - "s15_degradation_is_honest"
Cohesion: 0.35
Nodes (14): a_fired_injection(), report_from(), s15_ctx(), s15_degradation_is_honest(), s15_fails_the_named_agent_check_when_a_different_agent_was_injected(), s15_fails_the_strong_label_check_on_an_illegitimate_strong_label(), s15_names_the_same_four_properties_whether_it_asserts_or_skips(), s15_passes_all_four_on_a_correctly_degraded_report() (+6 more)

### Community 86 - ".claim_next"
Cohesion: 0.11
Nodes (34): a_candidate_with_a_measured_window_and_no_digest_still_rotates(), a_pool_exhausted_by_collisions_alone_is_recorded_as_degenerate(), a_pool_exhausted_by_mixed_causes_is_not_degenerate(), a_recorded_degenerate_pool_survives_a_later_healthy_pass(), a_single_colliding_candidate_is_not_a_degenerate_pool(), ae(), AgentRotationState, Candidate (+26 more)

### Community 87 - "SpyProxy"
Cohesion: 0.14
Nodes (7): a_query_does_not_change_which_endpoint_a_record_names(), boxed(), build_failed(), fixed(), ProxyBody, response_chunk_stream(), SpyProxy

### Community 88 - "preflight.rs"
Cohesion: 0.06
Nodes (40): a_config_that_is_not_a_full_trio_is_rejected_as_a_config_fault(), a_config_with_no_fallbacks_is_a_config_fault_not_a_crate_verdict(), a_config_with_one_fallback_is_a_config_fault_not_a_crate_verdict(), a_config_without_seats_is_rejected_by_name_in_the_config_step(), a_fallback_sharing_a_seats_lineage_is_rejected(), a_fallback_sharing_a_seats_model_is_rejected(), a_rotation_candidate_the_backend_does_not_hold_is_refused_too(), a_seat_model_the_backend_does_not_hold_is_refused_before_any_scenario_runs() (+32 more)

### Community 91 - "TempDir"
Cohesion: 0.19
Nodes (9): check_lock_is_tracked(), pid_is_alive(), sweep_stale_temps(), the_preflight_stops_if_smoke_cargo_lock_is_not_actually_tracked(), the_startup_sweep_removes_only_temps_whose_pid_is_dead(), fresh_temp_dir(), repo_where_the_negation_was_removed(), temp_root_with() (+1 more)

### Community 92 - "ProviderUrl"
Cohesion: 0.16
Nodes (6): ends_with_segment_is_case_sensitive_and_ignores_a_trailing_slash(), parent_climbs_one_level_and_stops_at_the_root(), ProviderUrl, redacted_hides_all_query_values_and_keeps_names(), redacted_hides_userinfo_and_keeps_host(), redacted_placeholder_is_url_safe_and_not_percent_encoded()

### Community 93 - "payload.rs"
Cohesion: 0.16
Nodes (20): a_root_that_exists_but_cannot_be_read_is_reported_while_an_absent_one_is_not(), a_subdirectory_that_cannot_be_read_is_an_error_not_a_silent_skip(), a_target_landing_inside_a_multibyte_character_still_returns_exactly_target_bytes(), an_entry_the_walk_cannot_read_is_an_error_not_a_dropped_file(), BOUNDARY_PAD, CAPACITY_HEADROOM_BYTES, collect_from_entries(), collect_rs() (+12 more)

### Community 94 - ".new"
Cohesion: 0.12
Nodes (13): MockProvider, test_a_clean_run_adds_no_section_to_the_human_report(), test_analyze_all_agents_fail_returns_insufficient_agents(), test_analyze_no_retry_on_timeout_keeps_retried_empty(), test_analyze_one_agent_timeout_degrades_gracefully(), test_analyze_populates_retried_agents_on_recovery(), test_analyze_retry_also_fails_lands_in_both_sets(), test_analyze_two_agents_fail_returns_insufficient_agents() (+5 more)

### Community 95 - "body_bounds.rs"
Cohesion: 0.08
Nodes (29): load_config(), main(), MID_WRITE_EXIT, read_exactly(), a_chunked_probe_body_degrades_from_the_streaming_branch(), a_chunked_probe_body_under_the_cap_is_read_and_parsed(), a_probe_body_over_the_cap_degrades_instead_of_failing(), a_success_body_at_the_cap_is_read_whole() (+21 more)

### Community 96 - ".new"
Cohesion: 0.18
Nodes (17): finding_with_title(), output_with_findings(), test_validate_accepts_confidence_at_boundaries(), test_validate_accepts_finding_with_normal_title(), test_validate_accepts_valid_agent_output(), test_validate_mut_collapses_control_whitespace_in_titles(), test_validate_mut_preserves_order_of_findings(), test_validate_mut_replaces_title_with_cleaned_form() (+9 more)

### Community 97 - "self_test"
Cohesion: 0.37
Nodes (17): _commit(), git(), _repo(), self_test(), absent_root(), broken_diff(), deleted(), modified() (+9 more)

### Community 98 - "attempt_model"
Cohesion: 0.24
Nodes (11): attempt_model(), ModelOutcome, CrateDefect, ExternalFailure, MageLocal, OversizedResponse, Schema, Success (+3 more)

### Community 99 - "RunContext"
Cohesion: 0.11
Nodes (38): assert_that(), Assertion, RunContext, analyze_produced_a_report(), s15_four_assertions(), s15_inconclusive(), s15_skips(), s16_no_trace_left_in_the_repo() (+30 more)

### Community 100 - "StubCli"
Cohesion: 0.08
Nodes (18): bind_loopback(), DEADLINE, DRAIN, drain_stderr(), HANGING_SEAT_CLIENT_TIMEOUT, INSTANCE, MAX_HEAD, MODEL (+10 more)

### Community 101 - "provider.rs"
Cohesion: 0.03
Nodes (62): P, a_budget_inside_the_window_says_nothing(), a_limited_class_gets_two_attempts_not_four(), attempts_for(), budget_window(), compose_at_exactly_the_cap_is_kept_whole(), compose_caps_the_head_even_with_no_cause_chain(), compose_does_not_truncate_when_under_the_cap() (+54 more)

### Community 104 - "Condemnation"
Cohesion: 0.40
Nodes (5): Condemnation, AbortsRun, MageLocal, NotAFailure, RunWide

### Community 107 - "outcome.rs"
Cohesion: 0.05
Nodes (28): a_hookless_unwind_cannot_inherit_an_earlier_panics_attribution(), a_panic_inside_a_run_is_caught_and_attributed_instead_of_killing_the_harness(), a_run_that_finishes_is_returned_untouched(), an_observation_does_not_affect_the_exit_code(), classify_panic(), crate_under_test_packages(), every_harness_only_dep_is_ABSENT_from_the_crate_under_tests_own_graph(), exit_code() (+20 more)

### Community 108 - "Category"
Cohesion: 0.12
Nodes (17): Category, BufferOverflow, DeprecatedApi, Documentation, ErrorHandling, HardcodedSecret, Injection, IntegerOverflow (+9 more)

### Community 109 - "Option"
Cohesion: 0.14
Nodes (3): FailingProbe, MockProbe, OverlapProbe

### Community 113 - ".from_wire"
Cohesion: 0.33
Nodes (3): finish_reason_keeps_an_unknown_wire_value_instead_of_dropping_it(), finish_reason_other_is_capped_at_64_chars_on_a_char_boundary(), Other

### Community 114 - "ProviderError"
Cohesion: 0.17
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 115 - "Sync"
Cohesion: 0.29
Nodes (7): Basic Usage, Cost Control with Complexity Gate, Custom System Prompts, Quick Start, The Output Contract, Using the Built-in Claude CLI Provider, With Builder

### Community 116 - "StatusCode"
Cohesion: 0.50
Nodes (3): LOCAL_BUILD_FAILED_STATUS, METHOD_UNRELAYABLE_STATUS, RELAY_BUILD_FAILED_STATUS

### Community 117 - "ProviderError"
Cohesion: 0.17
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 118 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 119 - "ProviderError"
Cohesion: 0.31
Nodes (9): a_message_of_exactly_the_cap_is_kept_whole(), a_short_external_message_survives_untouched(), an_empty_external_message_is_kept_empty(), an_oversized_external_message_is_cut_and_says_so(), external_message(), External, the_kind_reaches_the_rendered_message(), truncation_never_splits_a_four_byte_character() (+1 more)

### Community 120 - ".with_dialect"
Cohesion: 0.16
Nodes (14): Dialect, MaxCompletionTokens, MaxTokens, test_auth_header_none_when_key_absent(), test_auth_header_some_when_key_present(), test_build_request_body_carries_config_values(), test_build_request_body_has_no_stream_field(), test_build_request_body_shape() (+6 more)

### Community 121 - "check_readme_version.sh"
Cohesion: 0.46
Nodes (7): _case(), check(), manifest_version(), readme_mentions(), readme_requirements(), self_test(), check_readme_version.sh script

### Community 122 - "4. Library Architecture"
Cohesion: 0.40
Nodes (5): 4.1 Module Structure, 4.2 Dependency Flow, 4.3 Execution Pipeline, 4.4 Concurrency Model, 4. Library Architecture

### Community 124 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 125 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 126 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 127 - "P"
Cohesion: 0.40
Nodes (5): 5.1 Agent Output Schema, 5.2 Voting Rules, 5.3 Confidence Formula, 5.4 Findings Deduplication, 5. Data Schema and Consensus Protocol

### Community 128 - "1. Origin: The MAGI Supercomputers from Evangelion"
Cohesion: 0.33
Nodes (6): 1.1 Context in the Series, 1.2 The Three Units, 1.3 Decision Mechanism, 1.4 The Philosophical Principle, 1.5 Why Structured Disagreement Works, 1. Origin: The MAGI Supercomputers from Evangelion

### Community 129 - ".start"
Cohesion: 0.17
Nodes (12): a_backend_that_never_answers_is_cut_by_the_proxys_own_bound(), a_broken_response_read_is_not_answered_as_an_empty_success(), a_broken_response_read_is_not_recorded_as_an_empty_answer(), a_method_the_proxy_cannot_parse_is_not_forwarded_as_a_post(), a_poisoned_registry_degrades_but_the_proxy_keeps_serving(), a_poisoned_registry_does_not_report_a_zero_watermark(), a_poisoned_registry_makes_records_since_report_degraded_too(), a_response_larger_than_the_cap_is_refused_instead_of_held_whole() (+4 more)

### Community 132 - "LineageRegistry"
Cohesion: 0.13
Nodes (14): AgentSlotGuard, LineageRegistry, reg(), RegistryInner, test_5xx_does_not_count_toward_endpoint_down(), test_digest_collisions_cleared_so_dynamic_r5a_reevaluated(), test_endpoint_down_latch_exactly_one_true_concurrent(), test_in_play_excludes_self() (+6 more)

### Community 133 - "ExtractionFailureCause"
Cohesion: 0.18
Nodes (11): cause_label(), ExtractionFailureCause, AgentIdentity, Ambiguous, EchoedExample, InvalidJson, MalformedObject, MissingMarkers (+3 more)

### Community 134 - "testkit.rs"
Cohesion: 0.06
Nodes (33): a_backend_that_does_not_hold_the_probe_model_is_INCONCLUSIVE_not_clear(), a_broken_proxy_makes_the_preflight_say_cannot_test_not_failed(), a_cold_model_passes_on_the_second_probe_attempt(), an_endpoint_slow_every_time_still_reports_cannot_test(), ALWAYS_SLOW_DELAY, AlwaysSlowStub, block_comment_depth_after(), BulkStub (+25 more)

### Community 138 - "redaction_negative.rs"
Cohesion: 0.29
Nodes (14): a_query_secret_never_appears_in_debug_but_its_name_does(), assert_clean(), both_forms_in_one_url_are_both_redacted_in_debug(), credentials_never_appear_in_a_transport_error(), credentials_never_reach_the_serialized_report(), ollama_credentials_never_appear_in_a_completion_error(), ollama_credentials_never_appear_in_a_probe_error(), ollama_credentials_never_reach_the_serialized_report() (+6 more)

### Community 144 - "RequestRecord"
Cohesion: 0.20
Nodes (12): RequestRecord, sha256_hex(), answered_probes(), record(), recorded_response(), s2b_fails_when_the_recorded_request_body_hash_disagrees(), s2b_fails_when_the_relayed_status_differs_from_the_one_the_backend_gave(), s2b_passes_when_both_hashes_and_the_status_match() (+4 more)

### Community 152 - "ReasoningSpelling"
Cohesion: 0.22
Nodes (12): body_with(), cfg(), provider_with(), ReasoningSpelling, EffortMinimal, EffortNone, ReasoningEnabledObject, the_declared_spelling_puts_exactly_its_key_on_the_wire_and_default_puts_none() (+4 more)

### Community 153 - "abandon"
Cohesion: 0.18
Nodes (19): AbandonReason, OperationBudgetExhausted, RetryAfterTooLong, RetryAfterUnintelligible, a_mage_local_class_survives_the_attempt_cap_exit_too(), a_mage_local_class_survives_the_retry_loop_unwrapped(), a_retry_after_that_is_too_long_abandons_with_the_incremented_count(), a_run_wide_class_still_comes_out_wrapped() (+11 more)

### Community 157 - "ProviderError"
Cohesion: 0.17
Nodes (12): ProviderError, Auth, EmptyCompletion, Http, NestedSession, Network, NoGeneration, Process (+4 more)

### Community 159 - "analyze_with"
Cohesion: 0.16
Nodes (18): a_recovered_run_is_not_aborted(), a_seat_provider_honours_its_three_rules(), a_truly_dead_endpoint_still_aborts_fast(), an_unreachable_quorum_without_the_latch_is_not_endpoint_down(), analyze_with(), blip_then_recover(), dead_endpoint(), joined_before_abort() (+10 more)

### Community 160 - "Beh"
Cohesion: 0.12
Nodes (13): Beh, BadJson, EmptyCompletion, External, Http5xx, Network, NoGeneration, Ok (+5 more)

### Community 161 - ".validate"
Cohesion: 0.27
Nodes (11): output_with_confidence(), test_validate_rejects_confidence_above_one(), test_validate_rejects_confidence_below_zero(), test_validate_rejects_nan_confidence(), test_validate_rejects_reasoning_exceeding_max_text_len(), test_validate_rejects_recommendation_exceeding_max_text_len(), test_validate_rejects_summary_exceeding_max_text_len(), test_validation_order_confidence_checked_before_text_fields() (+3 more)

### Community 162 - "probe"
Cohesion: 0.22
Nodes (10): a_listing_larger_than_the_cap_is_not_held_in_memory(), a_probe_that_is_slow_names_both_possible_causes(), listed_models(), probe(), probe_failure_message(), reachable(), the_backend_step_and_the_probe_step_ask_different_questions(), the_contention_probe_sends_a_real_completion_not_a_manifest_listing() (+2 more)

### Community 163 - "reasoning_field"
Cohesion: 0.24
Nodes (10): OpenAiMessage, OpenAiRequest, reasoning_field(), ReasoningField, Effort, Reasoning, ReasoningObject, TokenCap (+2 more)

### Community 164 - ".new"
Cohesion: 0.20
Nodes (7): test_finding_new_constructs_three_field_finding(), test_finding_new_defaults_optional_fields(), test_finding_serde_roundtrip(), test_finding_serializes_file_line_null_category_always(), test_finding_stripped_title_preserves_normal_text(), test_finding_stripped_title_removes_zero_width_characters(), test_finding_with_location_and_category()

### Community 165 - "[4.0.0] - 2026-08-24"
Cohesion: 0.25
Nodes (8): [4.0.0] - 2026-08-24, Added, Changed, Fixed, Migration, One story, not two: the completion budget and the time budget, Removed, The defect this release exists for

### Community 166 - "check_no_deprecated_ctors.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_no_deprecated_ctors.sh script

### Community 167 - "Completion"
Cohesion: 0.09
Nodes (12): AlwaysFailsExternally, completion_with_a_valid_verdict(), Outcome, ConnectionFailure, Ok, Panic, SchemaFailure, valid_verdict_text() (+4 more)

### Community 168 - "CompletionRecord"
Cohesion: 0.12
Nodes (26): finish_label(), FinishReason, Length, Load, Stop, ReasoningControl, Default, Disabled (+18 more)

### Community 173 - "ExternalErrorKind"
Cohesion: 0.22
Nodes (9): an_empty_completion_prescribes_the_cap_only_where_the_cap_is_the_fix(), ExternalErrorKind, Auth, Network, Other, RateLimit, ServerError, Timeout (+1 more)

### Community 174 - "check_fixture_redaction.py"
Cohesion: 0.20
Nodes (7): check(), git_knows(), key_paths(), main(), scan_file(), self_test(), _write()

### Community 175 - "Seat"
Cohesion: 0.14
Nodes (12): default_fallbacks(), default_seats(), Fallback, Seat, build_magi_against(), native_reasoning_seat(), ProviderKind, ExternalStub (+4 more)

### Community 176 - "MAGI System — Complete Technical Documentation"
Cohesion: 0.29
Nodes (4): 8. Evangelion Correspondence Table, 9. Relationship to the MAGI Python Plugin, MAGI System — Complete Technical Documentation, Multi-Perspective Analysis Library for Rust

### Community 177 - "finding_id.rs"
Cohesion: 0.15
Nodes (7): de_category(), de_opt_file(), de_opt_line(), FINDING_ID_HEX_LEN, generate_finding_id(), normalize_category(), test_generate_finding_id_shape()

### Community 179 - "ResponseContractCause"
Cohesion: 0.20
Nodes (7): a_contract_detail_is_capped_at_the_declared_length(), a_contract_detail_under_the_cap_is_untouched(), a_multi_byte_contract_detail_is_cut_without_panicking(), ResponseContractCause, NoMessage, RedirectRefused, Unreadable

### Community 180 - "[0.6.0] - 2026-05-21"
Cohesion: 0.33
Nodes (6): [0.6.0] - 2026-05-21, Backward compatibility, Changed, Pre-merge gates (CLAUDE.local.md §6), Security, Test count

### Community 187 - "Manifest"
Cohesion: 0.22
Nodes (5): an_entry_that_cannot_be_read_is_reported_not_silently_dropped(), FixtureAudit, FixtureEntry, Manifest, manifest_load_of_a_missing_file_is_an_empty_manifest_not_an_error()

### Community 191 - "check_header_sync.py"
Cohesion: 0.24
Nodes (7): changed_since(), check(), in_scope(), last_tag(), main(), parse_version(), case()

### Community 192 - "NativeMessage"
Cohesion: 0.25
Nodes (6): NativeMessage, NativeOptions, NativeRequest, the_default_control_omits_think_entirely(), the_native_request_serialises_the_four_fields_the_endpoint_needs(), the_three_controls_serialise_to_true_absent_and_false()

### Community 193 - "duration"
Cohesion: 0.05
Nodes (17): create_provider(), main(), parse_mode(), print_usage(), ProviderArgs, read_input(), setup_console_encoding(), test_setup_console_encoding_runs_without_panic() (+9 more)

### Community 194 - "retry_template"
Cohesion: 0.29
Nodes (7): a_budget_cut_before_the_opening_marker_is_also_attributed_to_the_budget(), a_cut_that_was_not_the_budget_also_keeps_the_old_wording(), a_known_budget_cut_stops_asking_the_model_not_to_stop(), an_unterminated_of_unknown_cause_keeps_the_old_wording(), missing_markers_without_a_budget_cut_keeps_its_own_wording(), retry_template(), the_malformed_object_cause_reaches_the_schema_template()

### Community 195 - "MockProvider"
Cohesion: 0.09
Nodes (10): a_529_is_retried_and_the_second_attempt_succeeds(), AlwaysFails, fast_retry_cfg(), MockProvider, RetryConfig, RetryProvider, ScriptedHttp, test_retry_provider_default_config() (+2 more)

### Community 196 - "empty_with"
Cohesion: 0.33
Nodes (6): a_measured_zero_is_printed_not_omitted(), an_empty_completion_ends_with_the_reasoning_measurement_in_one_of_four_forms(), empty_with(), the_clause_is_appended_after_the_remedy(), the_message_never_carries_the_reasoning_text(), the_unsupported_clause_never_carries_the_reasoning_text_either()

### Community 197 - "ProviderResponse"
Cohesion: 0.14
Nodes (6): X, X, body_cap(), ProviderResponse, push_within_cap(), send_composes_a_redacted_error_on_connection_failure()

### Community 198 - "check_warn_once.sh"
Cohesion: 0.36
Nodes (5): fail(), resolve_self(), scan(), self_test(), check_warn_once.sh script

### Community 199 - "rotation.rs"
Cohesion: 0.07
Nodes (24): DEFAULT_MAX_ROTATIONS, DEFAULT_PREFLIGHT_TIMEOUT, DIGEST_COLLISION_REASON, empty(), empty_s(), empty_wr(), ENDPOINT_DOWN_LINEAGE_THRESHOLD, extract_item() (+16 more)

### Community 200 - "RunOutcome"
Cohesion: 0.25
Nodes (7): RunOutcome, CannotTest, Complete, PanickedInCrate, PanickedInHarness, TimedOut, attempts_for()

### Community 201 - "mark_within_cap"
Cohesion: 0.25
Nodes (8): mark_within_cap(), mark_within_cap_at_budget_minus_one_stays_uncut(), mark_within_cap_at_exactly_the_marker_length(), mark_within_cap_at_the_budget_stays_uncut(), mark_within_cap_cuts_on_a_char_boundary_and_reserves_the_marker(), mark_within_cap_marks_even_when_the_text_fits(), mark_within_cap_one_over_the_budget_cuts_by_one_byte(), mark_within_cap_survives_a_cap_smaller_than_the_marker()

### Community 204 - "super"
Cohesion: 0.08
Nodes (36): BackendNeed, None, Required, Scenario, Source, Build, Preflight, Run (+28 more)

### Community 205 - "audit_published_package"
Cohesion: 0.38
Nodes (7): audit_published_package(), harness_files_in_listing(), nothing_under_the_harness_reaches_the_published_crate(), PackageAudit, Clean, Contaminated, Unverified

### Community 206 - "ValidationLimits"
Cohesion: 0.43
Nodes (4): test_title_length_checked_after_strip_zero_width(), test_validate_mut_atomic_no_partial_mutation_on_error(), test_validator_with_limits_uses_custom_limits(), ValidationLimits

### Community 209 - "Value"
Cohesion: 0.40
Nodes (4): ApiErrorStatus, Absent, Unreadable, de_api_error_status()

### Community 210 - "claude_cli.rs"
Cohesion: 0.05
Nodes (56): a_parse_failure_does_not_carry_the_whole_offending_value(), a_prefix_longer_than_the_cap_is_itself_capped(), an_envelope_without_a_stop_reason_leaves_finish_none(), an_oversized_envelope_result_is_capped_and_says_so(), cap_to_error_budget(), classify_child_failure(), classify_envelope_error(), ClaudeCliProvider (+48 more)

### Community 212 - "duration"
Cohesion: 0.15
Nodes (4): captured_warnings(), captured_warnings_sees_a_warning_that_was_emitted(), captured_warnings_stays_empty_when_nothing_warns(), with_config_actually_emits_the_dangerous_settings_warnings()

### Community 213 - "FixtureSummary"
Cohesion: 0.33
Nodes (3): FixtureSummary, the_end_of_run_count_names_both_classes(), the_thirty_percent_warning_fires_only_strictly_above_the_threshold()

### Community 214 - "run"
Cohesion: 0.10
Nodes (21): a_backend_listing_the_whole_trio_gets_past_the_backend_step(), Announcement, check_workspace_isolation(), no_backend_skips_the_backend_steps_and_nothing_else(), preflight_step_order(), PreflightError, raise_proxy(), run() (+13 more)

### Community 216 - ".injected_response"
Cohesion: 0.40
Nodes (5): Injected, Drop, Respond, model_of(), names_model()

### Community 217 - "claude.rs"
Cohesion: 0.05
Nodes (47): an_external_implementor_can_report_real_telemetry_not_only_unmeasured(), CompletionTelemetry, a_non_text_block_with_a_normal_ending_is_not_reported_as_a_budget_cut(), a_non_text_contract_failure_names_the_shape_it_saw(), a_present_but_empty_thinking_payload_is_a_measured_zero_like_the_other_wire(), a_redacted_block_beside_a_readable_one_is_not_a_complete_measurement(), a_verdict_in_a_later_text_block_survives_an_empty_or_null_earlier_one(), an_anthropic_budget_cut_with_no_text_block_names_the_budget_not_a_broken_contract() (+39 more)

### Community 218 - "BudgetBearing"
Cohesion: 0.33
Nodes (5): empty_completion_remedy(), BudgetBearing, MayExplain, RuledOut, Unknown

### Community 219 - "[3.0.0] - 2026-07-30"
Cohesion: 0.50
Nodes (4): [3.0.0] - 2026-07-30, Added, BREAKING, Changed

### Community 220 - "magi-smoke — the smoke harness"
Cohesion: 0.10
Nodes (20): 10. `cargo audit` for the harness, 11.1 The captured measurements this harness is calibrated against, 11. The reproduction that justifies the harness, 1. Three exit codes, and the difference between two of them, 2. Two dependency modes, 3. What the proxy does, and why its red is never the crate's, 4. The contention probe, and its declared scope, 5. Where it fits in the cycle (+12 more)

### Community 221 - "make_output"
Cohesion: 0.33
Nodes (6): make_output(), test_agent_output_conditional_is_not_dissenting_from_an_approve_verdict(), test_agent_output_effective_verdict_maps_conditional_to_approve(), test_agent_output_empty_findings_valid(), test_agent_output_is_dissenting_when_verdict_differs_from_the_given_one(), test_agent_output_is_not_dissenting_when_verdict_matches_the_given_one()

### Community 222 - "ProviderError"
Cohesion: 0.17
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 223 - ".new"
Cohesion: 0.09
Nodes (17): BAD_JSON, CAP_MARKER, CAPTURED_SUCCESS, ERROR_BODY_CAP, FAILURE_KEEP_LIST, MockProbe, report_run_failed(), RoutingMockProvider (+9 more)

### Community 225 - "prelude.rs"
Cohesion: 0.07
Nodes (16): MAX_EXTERNAL_MESSAGE_BYTES, DEFAULT_INPUT_WARN_TOKENS, DEFAULT_MAX_INPUT_LEN, BANNER_INNER, BANNER_WIDTH, TOKENS_PER_BYTE_DIVISOR, CandidateEligibility, IneligibilityCause (+8 more)

### Community 227 - "CapturingMockProvider"
Cohesion: 0.19
Nodes (6): CapturingMockProvider, test_analyze_nonce_collision_returns_invalid_input(), test_analyze_shares_same_nonce_across_all_three_agents(), test_with_rng_source_injects_nonce_observable_in_user_prompt(), FastrandSource, RngLike

### Community 228 - "AcceptFailureAction"
Cohesion: 0.40
Nodes (5): a_persistent_accept_failure_backs_off_and_then_gives_up(), accept_failure_action(), AcceptFailureAction, BackOff, GiveUp

### Community 229 - "check_changelog_disclosures.py"
Cohesion: 0.21
Nodes (10): check(), _full_section(), main(), present(), _row_line(), self_test(), case(), report() (+2 more)

### Community 233 - "[2.2.0] - 2026-07-27"
Cohesion: 0.67
Nodes (3): [2.2.0] - 2026-07-27, Changed, Fixed

### Community 234 - "[3.0.2] - 2026-07-30"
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

### Community 245 - "ProviderError"
Cohesion: 0.17
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 251 - "FallbackPool"
Cohesion: 0.22
Nodes (11): FallbackPoolBuilder, MockProvider, test_duplicate_lineage_warns_but_builds(), test_empty_pool_is_valid_and_keeps_max_rotations(), test_lineage_ord_for_btree_keys(), test_push_probing_stores_both_views(), test_push_with_probe_accepts_a_provider_that_cannot_probe(), test_push_with_probe_matches_push_probing_for_the_same_object() (+3 more)

### Community 271 - "ProviderError"
Cohesion: 0.17
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 272 - "ProviderError"
Cohesion: 0.18
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

### Community 273 - "ProviderRequest"
Cohesion: 0.22
Nodes (3): X, X, ProviderRequest

### Community 274 - "ProviderError"
Cohesion: 0.17
Nodes (9): ProviderError, Auth, External, Http, Network, Process, ResponseTooLarge, RetryAbandoned (+1 more)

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

### Community 293 - "pattern7builderalias_bad.rs"
Cohesion: 0.33
Nodes (4): bare(), configured(), also_configured(), configured()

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
Cohesion: 0.10
Nodes (16): a_hanging_seat_degrades_the_run_within_the_given_ceiling(), a_replaced_provider_clears_the_probe_it_no_longer_matches(), collect_probe_targets(), default_provider(), HangingProvider, MagiBuilder, provider_a_with_probe(), provider_b() (+8 more)

### Community 339 - "AgentName"
Cohesion: 0.12
Nodes (21): Condition, ConsensusResult, Dissent, RotatingDispatch, clean_agents_and_consensus(), ExtractionFailure, InputSize, MagiReport (+13 more)

### Community 342 - "[1.1.1] - 2026-07-17"
Cohesion: 0.67
Nodes (3): [1.1.1] - 2026-07-17, Changed, Fixed

### Community 347 - "RunId"
Cohesion: 0.08
Nodes (23): RunId, CrateDefect, Degradation, DialectMaxCompletionTokens, DialectMaxTokens, EndpointBlip, EndpointDown, HappySmall (+15 more)

### Community 349 - ".verify"
Cohesion: 0.16
Nodes (20): a_file_on_disk_that_nobody_declares_is_an_orphan_too(), a_fixture_whose_hash_changed_is_rejected(), a_manifest_path_that_escapes_the_corpus_is_refused(), a_missing_fixtures_directory_is_reported_not_silently_clean(), a_nested_corpus_is_refused_because_the_walk_does_not_recurse(), a_readable_entry_is_still_crossed_against_the_manifest(), a_verified_by_naming_a_live_scenario_is_accepted(), a_verified_by_naming_no_live_scenario_is_rejected() (+12 more)

### Community 350 - "decoupled_probe.rs"
Cohesion: 0.11
Nodes (6): HostedModel, SidecarProbe, describe(), main(), MinimalProvider, MyBackend

### Community 353 - "check_pending.sh"
Cohesion: 0.60
Nodes (5): resolve_self(), run_crossing(), self_test(), check_pending.sh script, six_crossings_test()

### Community 387 - "Migrating from 3.2.0 to 4.0.0"
Cohesion: 0.12
Nodes (16): 1. `complete()` returns `Completion`, not `String`, 2. `RotationKind` gains four variants and becomes `#[non_exhaustive]`, 3. `ProviderError::Http { status: 0 }` no longer exists, 4. `OllamaProvider` completes on `/api/chat`, 5. `CompletionConfig::max_tokens` defaults to `16_384`, 6. `MagiReport` gains `completions`, 7. The vendor termination vocabularies are fully translated, 8. `ClaudeProvider::parse_response` is gone (+8 more)

## Knowledge Gaps
- **338 isolated node(s):** `magi-core`, `FailModel`, `ReplayBody`, `DropConnection`, `Respond` (+333 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1661 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **100 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AgentName` connect `AgentName` to `rotation_integration.rs`, `consensus.rs`, `ReportConfig`, `_`, `LineageRegistry`, `schema.rs`, `Lineage`, `.dispatch_with_rotation`, `cross_milestone.rs`, `analyze_with`, `FallbackPool`, `RunResult`, `e1.rs`, `Completion`, `CompletionRecord`, `.new`, `config.rs`, `Seat`, `agent.rs`, `reporting.rs`, `MagiError`, `balthasar_prompt`, `prompts/mod.rs`, `LlmProvider`, `runner.rs`, `rotation.rs`, `super`, `.build`, `WarnOnce`, `.claim_next`, `.new`, `prelude.rs`, `RunContext`, `CapturingMockProvider`?**
  _High betweenness centrality (0.057) - this node is a cross-community bridge._
- **What connects `magi-core`, `FailModel`, `ReplayBody` to the rest of the system?**
  _338 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `rotation_integration.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06471631205673758 - nodes in this community are weakly interconnected._
- **Why does `CompletionConfig` connect `Completion` to `_`, `ProviderError`, `ollama.rs`, `ReasoningSpelling`, `abandon`, `.dispatch_with_rotation`, `openai_compat.rs`, `CompletionRecord`, `agent.rs`, `.complete`, `MockProvider`, `runner.rs`, `rotation.rs`, `claude_cli.rs`, `preflight.rs`, `SlowFailingProvider`, `claude.rs`, `decoupled_probe.rs`, `.new`, `prelude.rs`, `attempt_model`, `StubCli`, `provider.rs`, `Option`, `OpenAiCompatibleProvider`, `.with_dialect`?**
  _High betweenness centrality (0.040) - this node is a cross-community bridge._
- **Should `e2.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.036414565826330535 - nodes in this community are weakly interconnected._
- **Why does `LlmProvider` connect `LlmProvider` to `rotation_integration.rs`, `_`, `ProviderError`, `ollama.rs`, `analyze_with`, `Beh`, `openai_compat.rs`, `FallbackPool`, `Completion`, `agent.rs`, `.complete`, `duration`, `MockProvider`, `runner.rs`, `rotation.rs`, `.build`, `claude_cli.rs`, `SlowFailingProvider`, `claude.rs`, `.new`, `decoupled_probe.rs`, `.new`, `prelude.rs`, `attempt_model`, `CapturingMockProvider`, `StubCli`, `provider.rs`, `Option`, `OpenAiCompatibleProvider`, `FallbackPool`?**
  _High betweenness centrality (0.037) - this node is a cross-community bridge._
- **Should `consensus.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.053606065949567974 - nodes in this community are weakly interconnected._