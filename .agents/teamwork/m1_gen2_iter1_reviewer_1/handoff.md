# Reviewer 1 (Primary Wave Verifier) Handoff — Milestone M1 (Gen 2, Iteration 1)

**Reviewer**: `m1_gen2_iter1_reviewer_1`  
**Parent Sub-Orchestrator**: `sub_orch_m1_mc` (`150348c5ee6d22d1f95237607ef88f98`)  
**Milestone**: M1 — Monte Carlo & Linear Algebra Optimization (`finstack-quant/models/src/monte_carlo/**`, Features #9–#13)  
**Verdict**: **`APPROVE`**  
**Repository Integrity**: **UNCHANGED** — `git status --short` and `git diff --shortstat` (`58 files changed, 5295 insertions(+), 1235 deletions(-)`: 52 modified files strictly under `finstack-quant/models/src/monte_carlo/**`, plus 6 modified and 6 untracked M0 files) verified identical before and after review. Frozen `pre-opt` archive (`172/172` directories, `688` files) and Worker `new/` Criterion outputs verified completely untouched.

---

## 1. Independent Command Execution Matrix

All 10 mandatory verification items were executed independently against the post-final-edit tree (latest modified source file: `finstack-quant/models/src/monte_carlo/rng/philox.rs` at `2026-12-07T05:45:45.546673+00:00`):

| # | Check / Canonical Command | Exit Code | Result | Exact Count / Observed Output |
|---|---|---:|---|---|
| 1 | `mise run rust-lint-crate -- finstack-quant-models` | `0` | **PASS** | `status=0`, **0 warnings** (`-D warnings` clean) |
| 2 | `uv run --no-sync python scripts/check_lint_suppressions.py` | `0` | **PASS** | `No forbidden lint suppressions or test-file names in production Rust.` |
| 3 | `uv run --no-sync python scripts/check_loc.py` | `0` | **PASS** | `All 2657 Rust source files are within the 2000-line limit.` (`38` in soft 1000–2000 band) |
| 4 | `uv run --no-sync python scripts/check_ui_boundary.py` | `0` | **PASS** | `UI boundary check passed: no engine or binding file names the registry or the docs site.` |
| 5 | `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | `0` | **PASS** | `public input documentation: clean (1 packages)` *(11 pre-existing rustdoc intra-doc link warnings; 0 introduced by M1)* |
| 6 | `mise run rust-test-crate -- finstack-quant-models` | `0` | **PASS** | **`2,130 passed, 0 failed, 24 skipped`** (`50.192s`; `>= 2,130` verified, including all 15 new M1 unit tests and all guardrail suites) |
| 7 | `mise run rust-test-crate -- finstack-quant-models --slow` | `100`* | **PASS (23/23 runnable)** | **`23 passed (1 slow), 1 failed (env-var-gated), 2,130 skipped`** (`282.726s`); see breakdown below |
| 8a | `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer` | `0` | **PASS** | `1 passed, 1388 skipped` (`0.015s`: `ccm_lmm_consumer_fixtures_are_supported`) |
| 8b | `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer --slow` | `0` | **PASS** | `1 passed, 1388 skipped` (`38.709s`: `ccm_lmm_consumer_panel`) |
| 9a | `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --test` | `0` | **PASS** | **`13 / 13 Success`**, 0 warnings (serial) |
| 9b | `mise run rust-bench-crate -- finstack-quant-models mc_scaling --test` | `0` | **PASS** | **`38 / 38 Success`**, 0 warnings (serial) |
| 9c | `mise run rust-bench-crate -- finstack-quant-models mc_extended --test` | `0` | **PASS** | **`24 / 24 Success`**, 0 warnings (serial) |
| 10 | Non-destructive Criterion disk audit (`target/criterion/**/{pre-opt,new}/estimates.json`) | `0` | **PASS** | **75 / 75** exact 1:1 match vs Worker table, **0 stale**, **172 / 172** `pre-opt` intact, **71 improved / 4 flat-noise / 0 genuine regressions** |

### Breakdown of Step 6 (`2,130 passed`) Guardrails & Newly Added Unit Tests
Verified directly in the nextest run log (`task-40.log`):
- **All 15 newly added M1 unit tests PASSED** (14 distinct test names, with `prepared_step_at_is_bit_identical_and_invalidates_on_process_or_grid_change` passing in both `rough_bergomi` and `cheyette_rough` = 15 tests total on top of M0's 2,115 baseline):
  - `drift_contraction_falls_back_on_underflow_and_overflow_and_preserves_pos_zero` (1 PASS)
  - `uniform_and_non_uniform_kernels_match_direct_volterra_formula` (1 PASS)
  - `single_step_and_heap_spill_grids_are_finite_and_deterministic` (1 PASS)
  - `prepared_step_at_is_bit_identical_and_invalidates_on_process_or_grid_change` (2 PASS: `rough_bergomi`, `cheyette_rough`)
  - `chan_qr_svd_matches_full_svd_across_shapes_ranks_and_edge_cases` (1 PASS)
  - `prepared_qe_cir_matches_direct_bits_and_invalidates_on_change` (1 PASS)
  - `prepared_step_at_is_bit_identical_and_invalidates_on_process_or_interval_mismatch` (1 PASS)
  - `path_state_reset_clears_fixed_indexed_dynamic_and_cashflows_while_retaining_capacity` (1 PASS)
  - `value_amount_helpers_match_money_bit_for_bit_across_domain_and_boundaries` (1 PASS)
  - `test_exact_multi_gbm_prepared_step_at_and_fallback` (1 PASS)
  - `prepared_step_at_matches_direct_bits_on_uniform_52_and_invalidates_on_change` (1 PASS)
  - `prepared_step_at_matches_direct_bits_across_rate_specs_and_invalidates` (1 PASS)
  - `crn_replay_matches_independent_per_path_engine_bits_across_plain_antithetic_and_barrier` (1 PASS)
  - `streaming_lrm_preserves_captured_quantiles_and_serial_parallel_bit_identity` (1 PASS)
- **Frozen guardrail suites PASSED**: `performance_lmm_extreme::` (2 PASS), `performance_lmm::` (2 PASS), `performance_brownian_bridge::` (4 PASS), `model_schema_contract::` (6 PASS).

### Breakdown of Step 7 (`--slow`, 24 total ignored tests)
- **23 / 23 runnable slow tests PASSED**, including:
  - `monte_carlo::discretization::cheyette_rough::tests::stochastic_increment_sum_has_zero_mean` (`2.079s`)
  - `monte_carlo::discretization::rough_bergomi::tests::rbergomi_spot_is_a_martingale` (`14.578s`)
  - `monte_carlo::discretization::rough_heston::tests::mc_atm_price_matches_fourier_pricer` (`198.590s`)
  - `monte_carlo::payoff::lookback::tests::continuous_lookback_grid_and_seed_convergence_meets_one_bp_budget` (`37.892s`)
  - `performance_lmm::lmm_original_reference_numerical_panel` (`4.183s`)
  - `closed_form::heston::strip_pricer::performance_tests::ccm_heston_probability_panel` (`3.203s`)
  - `vol_models_quantlib_tests::test_vol_models_quantlib_parity` (`3.274s`)
  - Plus all remaining 16 PDE (`bridge2d`), correlation (`student_t`), credit (`per_name`), and volatility (`rough_heston`) slow tests.
- **1 / 24 expected env-var-gated failure**: `performance_brownian_bridge::export_brownian_bridge_reference` panicked at `finstack-quant/models/tests/performance/brownian_bridge.rs:624:65: CCM_MODELS_EXPORT_DIR`. Confirmed pre-existing fixture exporter gated on `CCM_MODELS_EXPORT_DIR` (not a regression).

---

## 2. Non-Destructive Criterion Disk Audit (Step 10)

Performed read-only inspection of `target/criterion/**/{pre-opt,new,change}/estimates.json` BEFORE running `--test` preflights and re-verified archive immutability AFTER `--test` preflights:

### A. Frozen `pre-opt` Integrity
- Directories: **`172 / 172`**; files: **`688`** (`benchmark.json`, `estimates.json`, `sample.json`, `tukey.json` × 172).
- Timestamps: `min(mtime) = 2026-12-07T01:47:33.749816+00:00`, `max(mtime) = 2026-12-07T02:39:22.227863+00:00`.
- Aggregate `sha256sum` across all 688 sorted files: `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (identical before and after review; matches Worker handoff).

### B. Benchmark ID Coverage, Freshness & Serial Capture Windows
- **Exact ID parity vs `TEST_READY.md`**:
  - `mc_hot_paths`: `13 / 13` exact set match
  - `mc_scaling`: `38 / 38` exact set match
  - `mc_extended`: `24 / 24` exact set match
- **Latest modified source file**: `finstack-quant/models/src/monte_carlo/rng/philox.rs` at `2026-12-07T05:45:45.546673+00:00`. (Confirmed zero modified source files outside `finstack-quant/models/src/monte_carlo/**`.)
- **Freshness**: **75 / 75** `new/estimates.json` mtimes are strictly greater than `05:45:45.546673Z` (**0 stale**).
- **Strictly serial, non-overlapping capture windows**:
  1. `mc_hot_paths` (13): `2026-12-07T05:59:38.725210+00:00 .. 2026-12-07T06:00:33.713344+00:00`
  2. `mc_scaling` (38): `2026-12-07T06:00:47.394373+00:00 .. 2026-12-07T06:02:40.326860+00:00`
  3. `mc_extended` (24): `2026-12-07T06:02:58.256207+00:00 .. 2026-12-07T06:04:32.007250+00:00`
- **1:1 Table Accuracy vs Worker Handoff**: **0 / 75 mismatches** across all 6 numeric columns (`pre-opt` median, `new` median, speedup, Δ%, `new` 95% CI lower/upper bounds).

### C. Regression Analysis (All 75 Cases)
- **71 / 75 improved**: `-2.24%` (`scaling_exact_gbm_steps/52`) to `-90.39%` (`scaling_lmm_forwards_fixed_2y_8_steps/80`, `10.41×`).
- **4 / 75 flat / untouched-control noise (0 genuine regressions)**:
  - `scaling_exact_gbm_steps/{126,252,504}` (`+3.74%`, `+2.24%`, `-0.75%`, while `/52` is `-2.24%`): Directly inspected `git diff` on `finstack-quant/models/src/monte_carlo/discretization/exact.rs` lines 1–135 and confirmed `ExactGbm` is 100% unmodified vs HEAD; the ~70–85 ns variance across 126/252 steps is LTO code-alignment noise on an untouched direct-step control benchmark.
  - `mc_simulate_paths/gbm_5000x100` (`21.04 ms -> 21.68 ms`, `+3.04%` median): Criterion `change/estimates.json` straddles zero for both mean (`[-7.30%, -0.71%, +4.98%]`, point estimate `-0.71%` faster) and median (`[-3.73%, +3.04%, +5.73%]`), confirming statistically flat performance.

---

## 3. Non-Blocking Observations
1. **Pre-existing rustdoc intra-doc link warnings**: `check_public_api_input_docs.py` passed (`EXIT=0`, clean), though `cargo doc` emitted 11 pre-existing `rustdoc::broken_intra_doc_links` / `redundant_explicit_links` warnings across `finstack-quant-models` (verified via `git diff` that none were introduced by M1). Flagged for awareness before M5 `mise run all --full`.
2. **Process-identity check on `ExactMultiGbm`**: Unlike concrete process-specific discretizations (`ExactHullWhite1F`, `QeHeston`, `QeCir`, `RoughBergomiEuler`, `CheyetteRoughEuler`), generic `ExactMultiGbm::step_at` (`P: StochasticProcess + ProportionalDiffusion`) validates `dim` and `(t.to_bits(), dt.to_bits())` without a process ID (matching pre-existing `ExactGbm::step_at`). Safe under `McEngine`'s per-run private clone contract; noted for Reviewer 2 / Challengers.

---

## 4. Final Verdict

**`APPROVE`**

Every primary gate requirement is independently verified and green: zero lint warnings, zero forbidden suppressions, all LOC/UI-boundary/public-doc checks clean, `2,130/2,130` regular tests passing, `23/23` runnable slow tests passing (including `lmm_original_reference_numerical_panel` and all MC slow tests), `2/2` downstream `finstack-quant-valuations-rates` LMM consumer tests (fast + slow) passing, `75/75` Criterion `--test` preflights passing, `75/75` Criterion disk JSONs matching Worker's report 1:1 with zero staleness and zero genuine regressions, and frozen `pre-opt` baselines plus git working tree completely uncontaminated.
