# Milestone M1 (`monte_carlo`) — Iteration 2 Reviewer 1 (Primary Wave Verifier) Handoff

- **Reviewer**: `m1_gen2_iter2_reviewer_1`
- **Parent Sub-Orchestrator**: `sub_orch_m1_mc_gen2` (`150348c5ee6d22d1f95237607ef88f98`)
- **Completed At (UTC)**: `2026-12-07T07:41:30Z`
- **Verified Tree Snapshot**: `latest .rs` = `2026-12-07T07:08:00.700186Z` (`finstack-quant/models/src/monte_carlo/pricer/lsq.rs`), 59 tracked modified files (6 M0 benchmark/doc files + 53 files strictly inside `finstack-quant/models/src/monte_carlo/**`, 0 files under `src/` outside `src/monte_carlo/**`, 0 files under `tests/**`). Repository left 100% unmodified (`git status --short` and `latest .rs` mtime identical pre/post review).
- **Verdict**: **`APPROVE`**

---

## 1. Independent Verification Matrix (All 10 Scope Items — 100% Post-Final-Edit)

All commands were executed independently from `/home/antigravity/jeickmeier/finstack-quant` via canonical `mise run` / `uv run --no-sync` tooling strictly against the post-Iter-2 tree (`07:08:00.700186Z`):

| # | Check / Command | Status | Verified Output & Exact Counts |
|---|---|---|---|
| 1 | `mise run rust-lint-crate -- finstack-quant-models` | **PASS** | `exit 0`, **0 warnings** (`-D warnings` clean) |
| 2 | `uv run --no-sync python scripts/check_lint_suppressions.py` | **PASS** | `No forbidden lint suppressions or test-file names in production Rust.` |
| 3 | `uv run --no-sync python scripts/check_loc.py` | **PASS** | `All 2657 Rust source files are within the 2000-line limit.` (38 between 1000–2000) |
| 4 | `uv run --no-sync python scripts/check_ui_boundary.py` | **PASS** | `UI boundary check passed: no engine or binding file names the registry or the docs site.` |
| 5 | `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | **PASS** | `public input documentation: clean (1 packages)`. Note: 11 `rustdoc` warnings in `models` (`simulation.rs:140`, `sobol_bridge.rs:83`, `runner.rs:483`, etc.) were independently checked against `git show HEAD:...` and confirmed 100% pre-existing verbatim on `HEAD` (0 new doc warnings introduced by M1). |
| 6 | `mise run rust-test-crate -- finstack-quant-models` | **PASS** | **`2,136 tests run: 2,136 passed, 0 failed, 24 skipped`** (`56.319s`). Independently audited `git diff HEAD -- src/monte_carlo/` (`+21` added `#[test]`, `0` removed `#[test]`; `2,115 + 21 = 2,136`) and confirmed all **6/6** Iter 2 regression tests and all **15/15** Iter 1 unit tests (`21/21` total) explicitly logged `PASS`. |
| 7 | `mise run rust-test-crate -- finstack-quant-models --slow` | **PASS (23/23 runnable)** | **`24 tests run: 23 passed (1 slow), 1 failed, 2,136 skipped`** (`316.624s`). All 23 runnable slow tests passed (incl. `ccm_heston_probability_panel`, `cheyette_rough::stochastic_increment_sum_has_zero_mean`, `rough_bergomi::rbergomi_spot_is_a_martingale`, `rough_heston::mc_atm_price_matches_fourier_pricer`, `lookback::continuous_lookback_grid_and_seed_convergence_meets_one_bp_budget`, `performance_lmm::lmm_original_reference_numerical_panel`, `vol_models_quantlib_parity`, all 4 `pde::bridge2d`, all 10 `volatility::rough_heston`, `student_t`, `per_name`). Only pre-existing env-var-gated `performance_brownian_bridge::export_brownian_bridge_reference` (`tests/performance/brownian_bridge.rs:624`) failed on missing `CCM_MODELS_EXPORT_DIR`. |
| 8a | `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer` | **PASS** | **`1 test run: 1 passed, 1,388 skipped`** (`0.031s`, `ccm_lmm_consumer_fixtures_are_supported`) |
| 8b | `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer --slow` | **PASS** | **`1 test run: 1 passed, 1,388 skipped`** (`37.919s`, `ccm_lmm_consumer_panel`) |
| 9a | `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --test` | **PASS** | **`13 / 13 Success`**, **0 warnings** |
| 9b | `mise run rust-bench-crate -- finstack-quant-models mc_scaling --test` | **PASS** | **`38 / 38 Success`**, **0 warnings** |
| 9c | `mise run rust-bench-crate -- finstack-quant-models mc_extended --test` | **PASS** | **`24 / 24 Success`**, **0 warnings** |
| 10 | Non-destructive Criterion disk audit (`target/criterion/**/{pre-opt,new,change}/estimates.json`) | **PASS** | `75/75` post-edit `new/estimates.json`, **`0 / 450` table mismatches**, `0` overlaps, `172/172` frozen `pre-opt` SHA-256 intact, `72/75` improved (`1.707×` geomean), **0 genuine regressions** |

---

## 2. Detailed Audit of New M1 Unit Tests (21/21 Verified PASS in Live Run)

`git diff HEAD -- finstack-quant/models/src/monte_carlo/` confirms **+21 newly added `#[test]` functions** and **0 removed `#[test]` functions**. Every single one appeared as `PASS` in our live `mise run rust-test-crate -- finstack-quant-models` log (`2,136 passed`):

### Iteration 2 Regression Tests (6/6 PASS)
1. `discretization::exact::tests::exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache`
2. `discretization::exact::tests::test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache`
3. `discretization::qe_heston::tests::prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change`
4. `pricer::lsmc::tests::lsmc_zero_basis_functions_exercises_immediately_without_panicking`
5. `pricer::lsq::tests::chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation`
6. `traits::tests::path_state_set_indexed_spots_empty_slice_does_not_allocate_extras`

### Iteration 1 Unit Tests (15/15 PASS)
1. `discretization::cheyette_rough::tests::prepared_step_at_is_bit_identical_and_invalidates_on_process_or_grid_change`
2. `discretization::credit_line::tests::prepared_step_at_matches_direct_bits_across_rate_specs_and_invalidates`
3. `discretization::exact::tests::test_exact_multi_gbm_prepared_step_at_and_fallback`
4. `discretization::exact_hw1f::tests::prepared_step_at_is_bit_identical_and_invalidates_on_process_or_interval_mismatch`
5. `discretization::qe_cir::tests::prepared_qe_cir_matches_direct_bits_and_invalidates_on_change`
6. `discretization::rough_bergomi::tests::prepared_step_at_is_bit_identical_and_invalidates_on_process_or_grid_change`
7. `discretization::rough_heston::tests::uniform_and_non_uniform_kernels_match_direct_volterra_formula`
8. `discretization::schwartz_smith::tests::prepared_step_at_matches_direct_bits_on_uniform_52_and_invalidates_on_change`
9. `greeks::finite_diff::tests::crn_replay_matches_independent_per_path_engine_bits_across_plain_antithetic_and_barrier`
10. `payoff::state_check::tests::value_amount_helpers_match_money_bit_for_bit_across_domain_and_boundaries`
11. `pricer::lsq::tests::chan_qr_svd_matches_full_svd_across_shapes_ranks_and_edge_cases`
12. `pricer::path_dependent::tests::streaming_lrm_preserves_captured_quantiles_and_serial_parallel_bit_identity`
13. `process::lmm::tests::drift_contraction_falls_back_on_underflow_and_overflow_and_preserves_pos_zero`
14. `rng::volterra::tests::single_step_and_heap_spill_grids_are_finite_and_deterministic`
15. `traits::tests::path_state_reset_clears_fixed_indexed_dynamic_and_cashflows_while_retaining_capacity`

### Code Review Spot-Audit of Iteration 2 Blocker Fixes
- **Blocker 1 (`pricer/lsmc/engine.rs:559-585`)**: `if k == 0` guard sits outside the inner exercise loop, evaluating `immediate > 0.0` without calling `design.chunks_exact(0)`. Regression test verifies `itm_paths > 10`, `exercised_paths == itm_paths`, empty `continuation_coeffs`, and both `price_internal` and `price_unbiased`.
- **Blocker 2 (`process/gbm.rs`, `traits.rs`, `discretization/exact.rs`)**: Single shared monotonic `NEXT_GBM_PROCESS_ID: AtomicU64` across `GbmProcess` and `MultiGbmProcess` prevents cross-type ID collisions; `with_drift_schedule` refreshes `id`; backward-compatible defaulted `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }` ensures external custom types safely skip caching; `ExactMultiGbm::step_at` and `work_size` and `ExactGbm::step_at` all validate process identity and clear on empty grid.
- **Blocker 3 (`discretization/qe_heston.rs`)**: `with_integrated_variance` clears `prepared_process_id = None` and `prepared_steps.clear()`; `prepare` passes `t + dt` to `interval` matching `step` bit-for-bit on non-uniform grids (tested directly with `0.381887309488307 -> 0.8920253619671504`).
- **Blocker 4 (`pricer/lsq.rs`)**: 4-way unrolled IEEE-754 monotonic magnitude bit-max `max_abs_or_nonfinite` validates `y` before `k == 0` early return and validates/pre-scales `design` before the Householder QR loop so extreme column scaling is column-order invariant and `-NaN` alongside `f64::MAX` is rejected.
- **Polish (`traits.rs:375`)**: `PathState::set_indexed_spots` returns early on empty slice without allocating `Box<PathStateExtras>`.

---

## 3. Non-Destructive Criterion Disk Audit (All 75 M1 Cases & Frozen `pre-opt`)

Audited strictly read-only from `target/criterion/**/{pre-opt,new,change}/estimates.json` (and re-verified unchanged after serial `--test` preflights):

### Frozen `pre-opt` Baseline Integrity
- **Directories**: `172 / 172` present
- **Files**: `688 / 688` present
- **Inode immutability (`ctime_ns == mtime_ns`)**: `688 / 688` (`0` mismatches)
- **`mtime` range**: `2026-12-07T01:47:33.749816Z .. 2026-12-07T02:39:22.227863Z`
- **Canonical sorted 688-file `sha256sum`**: `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (exact match pre- and post-review)

### Post-Final-Edit `new/estimates.json` & Handoff Table Parity
- **ID Set Parity vs `TEST_READY.md`**: Exact 1:1 match (`mc_hot_paths`: 13, `mc_scaling`: 38, `mc_extended`: 24; 0 missing, 0 extra, 0 duplicates).
- **Post-Edit Freshness**: **`75 / 75`** `new/estimates.json` `mtime_ns` strictly greater than latest `.rs` `mtime_ns` (`2026-12-07T07:08:00.700186Z`).
- **Strictly Serial Capture Windows (`0` overlaps)**:
  - `mc_hot_paths` (`13/13`): `2026-12-07T07:20:26.475883Z .. 07:21:20.575928Z` (`geomean = 1.586×`, `min = 1.077×`, `max = 4.384×`)
  - `mc_scaling` (`38/38`): `2026-12-07T07:21:23.988183Z .. 07:23:15.556526Z` (gap `+3.412 s`, `geomean = 1.980×`, `min = 0.995×`, `max = 10.472×`)
  - `mc_extended` (`24/24`): `2026-12-07T07:23:22.249027Z .. 07:24:54.423921Z` (gap `+6.693 s`, `geomean = 1.404×`, `min = 0.992×`, `max = 4.423×`)
- **Table Value Accuracy**: **`0 / 450` mismatches** across all 6 formatted numeric columns (`pre-opt` median, `new` median, speedup, Δ%, `new` 95% CI lower, `new` 95% CI upper) × 75 rows in `m1_gen2_iter2_worker/handoff.md`.
- **Aggregate Speedup & Regression Audit**:
  - **`72 / 75` improved**, **geometric mean speedup `1.707×`** (median `1.213×`, min `0.992×`, max `10.472×`).
  - **0 genuine regressions**: All 3 non-improved cases have tiny raw median deltas (`< +0.85%`) whose Criterion `change/estimates.json` 95% confidence intervals (both median and mean) cleanly span `0%`:
    1. `scaling_exact_gbm_steps/126`: `+0.48%` (`change.median` 95% CI `[-0.49%, +0.99%]`, `change.mean` CI `[-0.75%, +0.69%]`)
    2. `scaling_exact_gbm_steps/252`: `+0.49%` (`change.median` 95% CI `[-0.86%, +1.23%]`, `change.mean` CI `[-1.34%, +0.77%]`)
    3. `mc_simulate_paths/gbm_5000x100`: `+0.84%` (`change.median` 95% CI `[-4.75%, +4.77%]`, `change.mean` CI `[-7.31%, +5.27%]`)

---

## 4. Verdict

**`APPROVE`** — Every required lint, repo checker, full unit/integration suite (`2,136 passed`), slow suite (`23/23` runnable slow tests passed), downstream `lmm_consumer` regression check (`1/1` regular + `1/1` `--slow`), serial bench `--test` validity preflight (`75/75 Success`), Iteration 2 blocker fix review, and non-destructive Criterion disk audit (`0/450` mismatches, `172/172` frozen `pre-opt` intact, `72/75` improved at `1.707×` geomean, `0` regressions) passed cleanly with zero findings.
