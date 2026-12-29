# Historical removal decisions

The [source inventory](../../plans/partial/TEST-SUITE-2026-12-15-REMEDIATION.md#removal-list)
gives the original file for each row. Compare the declarations at
`5b77a55109` with `78b7eb9926` and the live owners at `4b299f5b90`.
All 112 declarations were already absent from their candidate files at
`78b7eb9926`. This pass removes zero tests.

Each row records a past removal and its current coverage owner. Names are
relative to the suite identified by the row. Equal names in different files
belong to different suites. A01 counts two macro definitions across five
strategies (linear, linear DF, log-linear, cubic Hermite and monotone convex).
A02 counts four individual cases. The historical split was 111 native default,
two native slow (A14) and seven pytest cases. All named Rust survivors below
ran under nextest default, including both replacements for A14. E uses fast
pytest. D10 also requires the independent JS checks in
`core_rust_owned.test.mjs`.

The last column describes the retained branch or a change of contract. This
is an owner check against the current runner. It cannot establish historical
line coverage or numerical equivalence across intervening product changes.

| Group | Cases | Retired declaration | Current owner | Evidence |
| --- | ---: | --- | --- | --- |
| A01 | 10 | `construction_succeeds`, `derivative_is_finite_interior` | `exact_knot_values_preserved`, `derivative_matches_analytic_reference`, `derivative_at_knots` | Five strategies, construction and interior knots |
| A02 | 4 | `interp_at_exact_knots_returns_exact_values`, `extrapolation_extend_values_left`, `extrapolation_extend_values_right`, `flat_fwd_roundtrip` | `exact_knot_values_preserved`, `extend_extrapolation_at_both_ends`, `log_linear_df_roundtrip` | Monotone-convex endpoints and log-linear round trip |
| A03 | 1 | `test_normal_cdf_inv_cdf_roundtrip` | `erf_inv_erfc_inv_and_norm_inv_hit_double_precision` | Stricter normal probability round trips and tails |
| A04 | 1 | `structural_identity_matches_identical_nodes` | `equality_same_structure` | RollingMean structural equality |
| A05 | 2 | `direction_after_finds_same_day`, `direction_before_finds_same_day` | `direction_same_day` | Both adjustment directions on 1 January 2025 |
| A06 | 1 | `test_calendar_by_id_strict_unknown_id` | `test_calendar_by_id_strict_unknown_id` | Unknown calendar error belongs in Core |
| A07 | 1 | `money_new_rejects_nan` | `try_new_returns_error_for_nan` | NaN amount rejected by Money |
| A08 | 1 | `validation_rejects_nan_payout_amount` | `try_new_returns_error_for_nan` | Payout fails during Money construction |
| A09 | 1 | `test_weekends_only_no_holidays` | `test_joint_business_days_no_holidays` | Joint calendar addition never reaches FX settlement |
| A10 | 1 | `test_lgd_calculation` | `constant_recovery_ignores_the_market_factor` | Constant recovery and loss fraction |
| A11 | 1 | `o_score_healthy_firm` | `o_score_pd_based_zone_cutoffs` | PD category with tighter probability bounds |
| A12 | 1 | `rate_from_decimal_rejects_non_finite` | `non_finite_constructors_reject_input` | Non-finite decimal rate input |
| A13 | 1 | `opposite_signs_handles_signed_zero_and_nan` | `opposite_signs_rejects_zeros_and_nan`, `bracket_solver_no_spurious_bracket_from_signed_zero` | Brent handles sign pairs, bracketing separately rejects spurious signed-zero brackets |
| A14 | 2 | `published_example_validates_clean`, `malformed_date_fails_validation_not_only_the_typed_loader` | `cached_validator_is_reused_and_trimmed_to_reachable_refs`, `valuation_schema_registry_matches_cached_documents_and_validates` | Default tests cover valid bond and malformed maturity with pointer |
| B01 | 3 | `test_namespace_listing`, `test_duplicate_metric_error`, `test_multiple_namespaces` | `test_namespace_listing`, `test_duplicate_metric_error`, `test_namespaces` | Registry listing, duplicate and multiple namespaces |
| B02 | 6 | `test_parse_parentheses`, `test_parse_function_call`, `test_parse_nested_functions`, `test_parse_if_then_else`, `test_operator_precedence`, `test_parse_error_on_invalid` | `operators_precedence_and_conditionals_parse_and_compile_consistently`, `function_names_arities_and_core_mappings_stay_in_sync`, `malformed_and_unsupported_formulas_fail_at_the_public_boundary` | Public parser covers grouping, lag, conditional, precedence and syntax errors |
| B03 | 1 | `test_parse_cs_invalid_format` | `malformed_and_unsupported_formulas_fail_at_the_public_boundary` | Malformed capital-structure expression |
| B04 | 1 | `test_amount_or_scalar_as_money` | `test_as_money` | Money conversion and scalar rejection |
| B05 | 1 | `test_from_f64` | `test_amount_or_scalar_from_conversions` | Scalar construction and amount |
| B06 | 1 | `test_lag_quarterly_periods` | `test_lag_function` | Quarterly lag with first period missing |
| B07 | 1 | `undrawn_ccf_scales_stage1_ecl` | `undrawn_ccf_scales_stage1_ecl` | Stage 1 at 75% conversion and 11,700 loss |
| B08 | 1 | `psd_check_accepts_registry_commodity_matrix` | `psd_check_accepts_embedded_registry` | Full PSD validation of v2.6 parameters |
| B09 | 1 | `default_haircuts` | `collateral_asset_class_haircuts` | Cash, gold and equity haircuts |
| B10 | 1 | `compose_rejects_mixed_resolution_modes` | `compose_rejects_mixed_resolution_modes` | Both original bodies rejected mixed resolution modes. Empty input is legal and covered in engine_edge_cases_test.rs. |
| B11 | 1 | `test_shock_nonexistent_market_data` | `test_warnings_missing_equity` | Missing target warning names the instrument |
| B12 | 1 | `calibration_rejects_none_in_issuer_series` | `calibration_rejects_missing_observation_and_names_the_issuer` | Missing observation fails before hierarchy selection |
| C01 | 1 | `test_value_method_returns_positive_pv` | `test_npv_matches_garman_kohlhagen` | Positive call PV |
| C02 | 2 | `test_price_with_metrics_matches_value`, `test_pricing_overrides_applied` | `test_price_with_metrics_matches_value`, `test_vol_override_used_in_pricing` | Delta and volatility override |
| C03 | 1 | `test_implied_vol_self_seeding_solver` | `test_implied_vol_recovers_market_vol` | Recover 15% volatility from unchanged starting point |
| C04 | 1 | `test_currency_mismatch_detected` | `test_currency_validation_rejects_mismatched_notional` | Reject currency mismatch |
| C05 | 2 | `test_standard_eurusd_t_plus_2_settlement`, `test_zero_value_at_par` | `test_settlement_lag_default`, `test_npv_with_default_notional`, `test_npv_from_fx_matrix` | T+2 exchange and EUR/USD value |
| C06 | 1 | `test_npv_without_rate_or_matrix_fails` | `test_missing_fx_matrix_error_message` | Missing market with error context |
| C07 | 2 | `test_effective_notional_default`, `test_fx_spot_creation` | `test_basic_construction` | FX spot builder checks both currencies and amount |
| C08 | 3 | `test_equity_dividend_yield_default`, `test_equity_effective_shares_default`, `test_equity_effective_shares_explicit` | `test_equity_dividend_yield_default`, `test_equity_new_defaults`, `test_equity_effective_shares_set` | Yield and quantity defaults, explicit quantity |
| C09 | 2 | `test_zero_rate_deposit`, `test_rate_exactly_equal_to_par` | `test_zero_rate_deposit_negative_pv`, `test_par_rate_makes_pv_zero` | Zero quote and par checks retain the holder perspective |
| C10 | 1 | `test_npv_matches_value_trait` | `test_deposit_value_is_finite_usd_and_repeatable` | Exact equality on repeated valuation |
| C11 | 1 | `test_dv01_zero_for_zero_period` | `deposit_builder_rejects_equal_start_and_maturity_without_rate` | Builder rejects equal dates before DV01 |
| C12 | 1 | `test_par_rate_zero_for_zero_period` | `deposit_builder_rejects_equal_start_and_maturity_without_rate` | Same invalid dates before par rate, keep explicit rate case |
| C13 | 1 | `test_par_rate_relationship_to_discount_factors` | `test_par_rate_formula_consistency` | Deposit par rate on the same inputs |
| C14 | 3 | `test_sign_convention_receive_fixed_positive_when_above_market`, `test_sign_convention_pay_fixed_negative_when_above_market`, `test_forward_rate_matches_par_rate` | `test_pv_result_matches_value`, `test_pay_fixed_off_market_negative_pv`, `test_par_rate_matches_forward_curve` | Off-market pay and receive signs, par versus forward |
| C15 | 1 | `test_default_contract_specs` | `future_contract_specs_default_is_infallible_and_matches_registry` | Default futures specification |
| C16 | 1 | `test_irs_different_frequencies` | `test_irs_fixed_leg_semiannual_schedule` | Twelve flows and both fixed and floating date sequences |
| C17 | 2 | `test_theta_computes`, `test_theta_reasonable_magnitude` | `test_theta_with_equal_fixed_and_continuous_projection_rates` | Five-year receiver theta pinned to −0.19704233012853663 within 1e-8 |
| C18 | 1 | `test_dv01_typical_range` | `test_dv01_formula_consistency`, `test_dv01_receive_vs_pay_opposite_signs` | Signed five-year DV01 and opposite sides |
| C19 | 1 | `test_pv_fixed_positive` | `test_pv_fixed_scales_with_rate`, `test_pv_fixed_independent_of_side` | Fixed PV references for rate, size and side |
| C20 | 1 | `test_cap_gamma_positive` | `test_gamma_finite_and_reasonable` | Cap gamma with finite result |
| C21 | 1 | `test_cap_theta_negative` | `test_theta_reasonable_magnitude` | Cap theta bound and finiteness |
| C22 | 1 | `test_cap_vega_positive` | `test_vega_reasonable_magnitude` | Cap vega with upper bound |
| C23 | 1 | `test_gamma_positive_for_long_option` | `test_gamma_reasonable_magnitude` | Payer gamma with finite range |
| C24 | 1 | `test_complete_explicit_hw1f_parameters_price_successfully` | `test_require_calibration_accepts_instrument_hw1f_overrides`, `test_tree_require_calibration_accepts_instrument_hw1f_overrides` | LSMC accepts complete instrument overrides. Separate tree and seed checks remain. The current constructor uses the production path budget. |
| C25 | 1 | `test_valuation_at_maturity` | `test_npv_at_maturity` | Same TIPS issue and maturity |
| C26 | 1 | `test_npv_positive_for_positive_coupons` | `test_npv_consistency_with_schedule` | USD sample TIPS between 500,000 and 3,000,000 with the schedule check |
| C27 | 1 | `test_ust_10y_specs` | `test_realistic_ust_10y_future_full_workflow`, `example_holds_the_bonds_of_its_basket` | Current deliverable basket and UST workflow supersede the former single specification |
| C28 | 1 | `test_currency_consistency_with_unitless_spot` | `test_itm_convertible_price_bounds` | USD currency and fixed NumPy price reference |
| C29 | 1 | `with_copula_rejects_invalid_student_t_degrees_of_freedom` | `pricer_rejects_invalid_direct_student_t_spec` | Reject Student-t with two degrees of freedom |
| C30 | 1 | `test_risky_pv01_computable` | `test_risky_pv01_positive` | Bounded CDS metric already excludes zero |
| C31 | 1 | `test_dv01_calculation` | `dv01_rebootstraps_calibrated_index_hazard_from_unchanged_spreads` | Independent replay DV01 at unchanged credit quotes |
| C32 | 3 | `test_cdx_ig_standard_coupon`, `test_cdx_series_numbering`, `test_itraxx_standard_coupon` | `test_cdx_na_ig_params`, `test_cdx_na_hy_params`, `test_itraxx_europe_params` | Separate IG, HY and iTraxx presets |
| C33 | 2 | `test_homogeneous_pool_assumption`, `test_heterogeneous_pool_extension` | `test_expected_loss_is_non_negative`, `test_heterogeneous_exact_convolution_expected_loss`, `test_hetero_matches_homogeneous_when_issuers_identical` | Homogeneous and 50-issuer loss cases, keep 10 issuers |
| D01 | 1 | `fiscal_config_default_is_calendar_year` | `fiscal_config_deserialization_validates_and_year_start_clamps` | Fiscal year compared to itself |
| D02 | 1 | `test_zero_overhead_when_disabled` | `test_explain_opts_default_is_disabled` | Branch in test code, keep disabled default |
| D03 | 2 | `test_risk_decomposition_total_matches_sum`, `test_relative_risk_sums_to_one_when_residual_risk_is_zero` | `test_parametric_variance_decomposition_uses_weighted_sensitivities_directly` | Local sums, retain actual parametric decomposition |
| D04 | 2 | `test_market_dependency_curve`, `test_market_dependency_credit_curve` | `test_dependency_filter_by_type` | Enum readback, retain matching and serialization |
| D05 | 1 | `test_factor_definition_construction` | `test_factor_id_from_string`, `mappings_that_name_no_market_object_are_rejected` | Literal fields, retain ID and configuration checks |
| D06 | 1 | `test_evaluate_model_with_cs_mock` | `test_evaluate_value_nodes`, `test_multiple_nodes` | Two scalar nodes never reach capital structure |
| D07 | 8 | `test_construction_with_rate`, `test_construction_with_notional`, `test_construction_with_settlement`, `test_construction_with_calendar`, `test_effective_notional_with_explicit_value`, `test_construction_with_large_notional`, `test_construction_with_small_notional`, `test_with_notional_valid_currency` | `test_basic_construction`, `test_construction_with_mismatched_currency_fails`, `test_construction_full_builder`, `test_extremely_large_notional`, `test_extremely_small_notional` | Eight direct field readbacks, retain builders, rejection and pricing |
| D08 | 2 | `test_sofr_specs`, `test_eurodollar_specs` | `test_eurodollar_convention`, `future_contract_specs_default_is_infallible_and_matches_registry` | Hard-coded SOFR and Eurodollar helper defaults |
| D09 | 2 | `test_standard_cdx_tranche_points`, `test_typical_tranche_widths` | `test_equity_tranche_parameters`, `test_mezzanine_tranche_parameters` | Tuple arithmetic, retain real tranche constructors |
| D10 | 1 | `case_insensitive` | `test_currency_from_str` | Core parsing plus JS Currency alphabetic surface and shared parser checks |
| E01 | 1 | `test_typed_from_json_reports_the_rust_type_mismatch` | `test_wrong_instrument_type_raises_value_error` | TermLoan rejected by Bond.from_json |
| E02 | 1 | `test_from_json_round_trip` | `test_from_json_requires_canonical_instrument_envelope` | InterestRateSwap canonical envelope, stable JSON, bare-payload rejection |
| E03 | 1 | `test_old_core_dtsm_namespace_is_removed` | `test_dtsm_removed_from_core_market_data` | Removed DTSM import and attribute |
| E04 | 3 | `test_validate_accepts_a_published_example`, `test_validate_always_uses_the_canonical_contract`, `test_validate_rejects_a_non_json_payload` | `test_instrument_schema_accepts_a_known_good_envelope`, `test_instrument_schema_rejects_non_json_text` | Instrument and bond selectors validate canonical JSON and reject invalid text. Field diagnostics remain separate. |
| E05 | 1 | `test_strict_python_comparison_accepts_exact_fresh_artifacts` | `test_checked_in_python_baseline_may_live_outside_runtime_artifacts` | Materialization checker with stronger path assertion |
