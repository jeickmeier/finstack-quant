# Econ remediation evidence · 14 December 2026

The [review plan](../../../../docs/plans/partial/ECON-2026-12-14-REMEDIATION.md)
uses a 31-item inventory. These controls cover the uncommitted remediation
on `b18eeb8e9d`. The review preceded the module moves in that revision.
The original Rust baseline passed 262 regular tests. The independent
controls below use synthetic data. They do not qualify a lending model
or establish Julia parity.

## Where each review ID stands

Checked 29 December 2026. The forecast engine that several findings concerned
has been removed. "Retired" means the code with the defect is gone, and the
listed test covers the same rule in the kernel that remains. Test names are
Rust unless a host file is given.

| ID | Status | Current test |
| --- | --- | --- |
| Q1 | Covered | `iv::projected_rank_is_invariant_to_controls_in_the_excluded_instrument` |
| Q2 | Covered | `gmm::two_step_rejects_unsupported_moment_directions_before_scaling`, `gmm::response_translation_only_changes_the_intercept` |
| Q3 | Retired | `evaluation::tests::decisions_must_match_origin_and_target_fiscal_ends` |
| Q4 | Retired | `forecast::ardl::tests::fixed_window_excludes_earlier_lags_and_future_drivers` |
| Q5 | Covered | `linear::score_support_is_specific_to_the_coefficient_and_estimator`, `linear::roundoff_alone_cannot_make_coefficient_tests_significant` |
| Q6 | Covered | `dependence::exact_fit_issuers_stay_excluded_when_outcome_units_change` |
| Q7 | Covered | `var::var_stationarity_decision_has_a_margin_at_unit_roots`, `forecast::scenarios::tests::unit_root_with_innovations_withholds_the_macro_path` |
| Q8 | Covered | `state_space::exact_observations_leave_no_density_for_a_repeat_even_after_gaps`, `state_space::tiny_independent_noise_still_gives_a_density` |
| Q9 | Retired | `replay::late_values_of_unused_series_leave_the_forecast_unchanged` in the [replay tests](../forecast/replay.rs) |
| Q10 | Covered | `forecast::nowcast::tests::juniper_nowcast_uncertainty_tracks_the_current_monthly_outage`, `forecast::nowcast::tests::replay_matches_the_missing_feed_and_delayed_target_lag` |
| Q11 | Covered | `distant_guidance_preserves_the_conditioned_marginal_on_the_requested_dates` in the [goldens](../../../../goldens/rust/tests/econ/conditional.rs) and [quarterly_borrower.test.mjs](../../../../finstack-quant-wasm/tests/facade/quarterly_borrower.test.mjs) |
| Q12 | Covered | `evaluation::tests::crossing_tests::crossed_evidence_and_explicit_intervals_are_distinct` |
| Q13 | Covered | `evaluation::tests::contradictory_evidence_is_rejected_and_unknown_or_mixed_depth_is_descriptive`, `evaluation::scoring::tests::pure_loss_and_calibration_kernels_match_all_r_reference_depths` |
| Q14 | Covered | `evaluation::cohorts::tests::calendar_shift_preserves_seven_physical_dates_under_either_labeling` |
| B1 | Covered | [test_econ_masks.py](../../../../finstack-quant-py/tests/test_econ_masks.py) |
| B2 | Covered | [econ_serialization.test.mjs](../../../../finstack-quant-wasm/tests/facade/econ_serialization.test.mjs) |
| B3 | Covered | `pca::published_pca_fit_projects_and_reconstructs_after_schema_rounding` |
| B4 | Covered | `test_specs_and_saved_fits_require_named_dictionaries` in [test_econ.py](../../../../finstack-quant-py/tests/test_econ.py) |
| C1 | Retired | `kernels::nowcast_estimates_unfinished_macro_block_and_reconciles_updates` checks the source IDs that remain in nowcast rows |
| C2 | Covered | `io::inconsistent_ill_conditioned_baseline_is_rejected_before_extraction`, `balance::decomposition_checks_both_solved_baselines_before_switching` |
| C3 | Covered | `arima::arima_rejects_unresolved_innovations_on_the_common_scoring_sample` |
| C4 | Covered | `did::singleton_treatment_and_control_keep_effect_and_deterministic_reference`, `did::support_is_local_to_contributing_cohorts` |
| C5 | Covered | `bellman::discount_product_roundoff_cannot_certify_tight_absolute_tolerance` |
| F1 | Retired | Same as Q4 |
| F2 | Retired | `forecast::combination::tests::latest_eight_common_matured_decisions` |
| F3 | Covered | Same as Q3 and Q13 |
| F4 | Covered | `forecast::ardl::tests::borrowed_draws_reset_after_partial_failure_and_propagate_each_shock` |
| F5 | Covered | `series::var::tests::reduced_form_validates_the_design_without_reserving_reports` |
| F6 | Covered | `dependence::saved_fit_requires_original_sample_and_finite_residuals` |
| F7 | Retired | No parallel submission record exists. `evaluate_forecasts` takes one row per forecast. |
| F8 | Covered | `quantile::one_design_predicts_all_deciles_and_rejects_late_invalid_coefficients` |

## What the controls measure

| Area | Reproduction and interpretation |
| --- | --- |
| 02–03 · IV and GMM | The [eight-row designs](../data/host_rejections.json) contain an excluded direction orthogonal to treatment after control projection and a residual-weighted first-row indicator equal to zero. A large control loading or outcome translation must not turn rounding error into identification. [IV](../causal/iv.rs) and [GMM](../causal/gmm.rs) also cover the unshifted designs and identified controls. |
| 04–06 · Host inputs and PCA | [Python](../../../../finstack-quant-py/tests/test_econ.py) exercises active and inactive masks. [Facade cases](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs) check own properties, positional inputs and persisted fits. Test the published PCA axes through projection and reconstruction, separately from full-precision round trips. |
| 07–08 · Inference and panels | [Linear controls](../regression/linear.rs) cover unsupported terms and genuinely small resolved variation. [Panel controls](../panel/dependence.rs) keep pair identities with the estimated sample and reject malformed saved fits. |
| 09–13 · Dynamics and accounting | Check the exact unit root on the [public VAR](../series/var.rs) and conditional path. Check [singular observations](../series/state_space.rs) against the R calculation in [kalman.R](../../../../goldens/data/econ/kalman.R). Reject deterministic [ARIMA](../series/arima.rs) innovations and inconsistent [baseline outputs](../macro_econ/input_output.rs). The [Bellman test](../macro_econ/bellman.rs) uses exact rational arithmetic on the binary inputs to detect a rounded zero residual. |
| 14 · Adoption | [R comparison](../../../../goldens/data/econ/did_check.R) with did 2.5.1 and DRDID 1.4.1 verified 14 effects and 196 covariance entries. Largest absolute differences were 4.62e−14 and 2.64e−10 respectively. An unsupported comparison retains its estimate and raw covariance. Its standard error and confidence limits are absent. The normalized reference has a different meaning. |
| 15–18 · Borrower inputs | Historical dated issuer cases test the window boundary and delayed driver availability, and direct predictions retain the release positions needed to reconstruct features and labels (now exercised through the [kernel tests](../forecast/kernels.rs)). Delaying a prior filing must exclude an ineligible historical decision. |
| 19–21 · Evaluation | [Archived medians](../data/investment/crossed_medians.json) are the 13 original crossed submissions among 786 matched dynamic vs quantile rows, including three FCF rows. The fixed scoring check reuses only their IDs and medians. A separate live refit derives its denominators from the corrected sample. [Timing](../../../../docs/decisions/financial/econ/19-forecast-tests.md) uses independently checked Bartlett, calibration and paired loss calculations. The applied example reports one quarter and tests two steps. Its consecutive-origin statistic is −√(40/23) with p = 0.244419000965796. |
| 22–23 · Risk | [Independent QR replay](bridge.R) uses 11 closes from 2023Q1 to 2025Q3. On lag-only observations the conditional 80% bands covered 7/11 dates for lag one and 6/11 for lag two. The calendar sample covered 3/11 and 2/11. Both conditional results remain below 80%. See the [method note](../../../../docs/decisions/financial/econ/25-bridge-nowcasts.md) for support, width and tails. The [kernel tests](../forecast/kernels.rs) verify conditional uncertainty and base draws under restrictions or infeasible paths. |

The full [host replay](../../../../finstack-quant-wasm/tests/facade/econ_export.mjs)
includes an isolated September decision built from archived points, a
distant restriction, a monthly outage and a shortfall in historical
support. The [checker](host_check.py) requires identical keys, array
order, counts, eligibility and nulls. Floating results use
`1e-10 + 1e-8 × abs(reference)`. Negative cases also run directly in each
host so failures cannot be mistaken for missing successful calls.

## Recorded checks

The isolated remediation passed 313 regular and three slow Rust tests.
The credit workflow in the umbrella crate passed three tests. All 17
Criterion smoke cases completed. The regenerated Juniper input matched
the saved file. The ARIMA generator's additional exact-recurrence check
changed only its date and script fingerprint. The Kalman fixture adds an
exact linear observation with a remaining noisy direction.

In the shared checkout, 123 cross-host calls covered all 37 reviewed
operations. The combined run also exercised nine calls across five
concurrently added diagnostics. All 132 matched within tolerance,
with a maximum absolute difference of 0.015625 across scales including
squared USD. The Python suite passed 69 Econ cases, 143 runtime documentation
checks and 889 parity checks. The four Node test files passed 47 cases.
The standard 109 notebooks ran successfully. The browser checks passed for
the Econ examples, vintage forecasts, credit review and both sizes of
quarterly borrower replay.

Workspace checks on the shared tree passed 18,459 regular Rust tests
(including 332 Econ tests), 8,282 Python tests, 242 WASM tests and
1,496 Node tests. The default Rust profile omitted 204 tests across the
workspace. The three slow Econ cases ran separately. The documentation
checks included 406 WASM examples, Python stub checks and Rust public API
documentation. The generator check reproduced 625 workspace schemas.
These counts describe the combined checkout, including the concurrent
diagnostics work.

## Resource measurements

These measurements describe the removed forecast engine, except the VAR and
quantile rows. They are kept as history and cannot be reproduced from the
current kernels.

Apple silicon, Rust 1.97.1, CPython 3.14.8, Node 24.14.0 and R 4.6.1.
The [Juniper input](../../examples/quarterly_borrower.json) uses seed
20261214. Criterion timings use optimized binaries. The component
comparisons below hold the other work constant within each pair.
Concurrent compilation affected wall time, particularly the long paths.

| Change | Control | Result |
| --- | --- | --- |
| 25 · History lookup | Compare the scan and index on the same corrected 16-issuer book with 50 dates and six targets. | 93.15 ms (87.19–100.49) to 38.49 ms (36.29–40.22), ten samples. Juniper examined 71,424 candidates vs 3,704,418 exhaustive visits. The 160-issuer book with 48,000 schedules and 1,176,000 visits took 549 ms (526–585). The previous work guard rejected it. |
| 26 · Draw reuse | 35 decisions × two paths × 199 replications, 840 model rows per workload. Alternate the borrowed recursion with the map-based implementation for the same scenario axes. | Byte-identical output in all four cases. One-quarter summary and retained-draw times were 465 → 220 and 439 → 193 ms. Twelve-quarter times were 776 → 262 and 643 → 442 ms. Ten samples per case. |
| 27 · Conditional VAR | Compare 12 drivers with and without the unused public diagnostics. | Forecast output was byte-identical. Wall-clock estimates changed sign between runs. Elapsed-time effect inconclusive. Median peak process memory across eight runs went from 6,275,072 to 6,152,192 bytes. |
| 28 · Quantile design | 4,096 rows, 64 predictors, nine quantiles. Construct the augmented matrix once or borrow the original matrix. | Byte-identical predictions. 24 samples, five seconds of measurement. Augmented 5.29 → 3.82 ms (23–31% reduction), borrowed 4.65 → 3.23 ms (28–31%). Median peak RSS in bytes was 8,200,192 → 8,110,080 and 12,025,856 → 5,922,816. |

### 24 · One submission record

Full Juniper replay, 35 decisions, 1,572 scheduled comparisons and 17,292
model attempts, including 7,321 unavailable attempts in both versions.
Use compact Python JSON with no whitespace between fields. Counts exclude
enclosing keys and punctuation in the per-field rows.

| Field | Baseline bytes | Revised bytes |
| --- | ---: | ---: |
| Decisions | 3,146,415 | 5,880,413 |
| Model rows | 11,591,188 | 14,238,139 |
| Schedule | 431,063 | 460,931 |
| Parallel predictions | 4,512,729 | 0 |
| Actual releases | 27,046 | 28,513 |
| Entire response | 19,708,499 | 20,608,041 |

The full payload grew 4.6%. Direct-fit evidence alone accounts for
2,719,926 bytes. Peak process RSS during a single Python forecast plus JSON
serialization grew from 217,071,616 to 238,239,744 bytes.

For a same-evidence comparison, reconstruct the previous two-record layout
from the corrected output. Move each point to the parallel array, copy its
model, schedule ID, value and reason back onto the row, and copy its
quantiles and crossing evidence into the distribution. Keep all fitted
evidence and timestamps. This produces 23,680,824 bytes compared with
20,608,041 using one record, a 13.0% saving. Median peak process memory
for three fresh Python reloads and encodings of each layout was
192,413,696 and 163,119,104 bytes respectively. This isolates the shape
of the response. It does not measure the native allocator during fitting.

### End-to-end cost

The original ten-sample Criterion comparison on one review and the full
replay measured 12.08 → 17.99 ms and 0.77 → 1.38 s. Repeat measurements
changed direction after reversing binary order on the busy host. One pair
measured 13.46 → 11.59 ms and 0.91 → 1.01 s. The other measured
19.92 → 20.66 ms and 1.54 → 1.06 s. Overall elapsed time remains
inconclusive. Six fresh alternating processes in Criterion smoke mode,
filtered to the full replay, had median peak RSS of 79,265,792 →
91,062,272 bytes, including setup and validation.

For the [Node benchmark](../../../../finstack-quant-wasm/benchmarks/econ.mjs)
use one warm-up and three measured calls per fresh process. Development
WASM binaries were `0ed6dad01c47` and `5f40a2f53de5` (SHA-256 prefixes).
Timing ranges include interference from other builds. Re-measure on a
dedicated machine before setting latency or memory targets.

| Workload | JSON bytes before → after | WASM memory growth in bytes | Peak process RSS in KiB | Median ms |
| --- | ---: | ---: | ---: | ---: |
| One review, two targets, 49 replications | 246,012 → 265,244 | 1,966,080 → 2,490,368 | 481,936 → 482,672 | 164 → 72 |
| Full replay, 199 replications | 19,677,354 → 20,578,419 | 33,882,112 → 99,876,864 | 760,976 → 893,888 | 2,894 → 2,613 |

The full WASM replay has a higher memory cost. The issuer-keyed conversion
now creates a transient JSON buffer so that arbitrary labels survive as
own properties. The output also contains additional release evidence.
The table measures their combined impact.

### Reproduction

Run from the workspace root after regenerating and rebuilding both hosts.
The [reference inventory](EVIDENCE.md) provides the other R and Python
generators. Keep each WASM benchmark in a fresh process.

```sh
uv run --no-sync python finstack-quant/econ/tests/data/investment/quarterly_borrower.py --check
Rscript --vanilla finstack-quant/econ/tests/reference/bridge.R
node finstack-quant-wasm/tests/facade/econ_export.mjs --full |
  uv run --no-sync python finstack-quant/econ/tests/reference/host_check.py
mise run rust-bench-crate -- finstack-quant-econ econ
node finstack-quant-wasm/benchmarks/econ.mjs quarterly_review
node finstack-quant-wasm/benchmarks/econ.mjs quarterly_replay
```
