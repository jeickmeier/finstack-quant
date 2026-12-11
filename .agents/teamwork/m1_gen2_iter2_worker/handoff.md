# Milestone M1 (`monte_carlo`) — Recovery Gen 2 Iteration 2 Worker Handoff

**Worker**: `m1_gen2_iter2_worker` (Surgical Remediation Worker)  
**Parent Sub-Orchestrator**: `sub_orch_m1_mc_gen2` (`150348c5ee6d22d1f95237607ef88f98`)  
**Status**: **COMPLETE — ALL 4 BLOCKERS + POLISH FIXED, 2,136 TESTS PASS, 72/75 BENCHMARKS IMPROVED (`1.707×` GEOMEAN), 0 REGRESSIONS**  
**Final Source Edit Timestamp (UTC)**: `2026-12-07T07:08:00.700186Z` (`finstack-quant/models/src/monte_carlo/pricer/lsq.rs`)  
**Write Boundary Audit**: **CLEAN** — Strictly inside `finstack-quant/models/src/monte_carlo/**` ONLY (7 files touched in Iteration 2; 53 total modified files under `src/monte_carlo/**` cumulative with Iteration 1). Zero edits to M0 files (`Cargo.toml`, `README.md`, `benches/**`), `tests/**`, or any `src/` file outside `src/monte_carlo/**`. Zero pre-existing test assertions, tolerances, or bit-pins weakened or removed.

---

## 1. Summary of Iteration 2 Fixes (All 4 Blockers + Polish Items)

### Blocker 1 (Reviewer 2) — `pricer/lsmc/engine.rs`: Panic on `BasisFunctions::num_basis() == 0`
- **Root Cause**: `LsmcEngine::train_exercise_policy` passed `k = basis.num_basis()` into `solve_least_squares_with_scratch` (which accepts `k == 0` and returns `Ok(Vec::new())`) and then unconditionally called `design.chunks_exact(k)`, panicking (`chunk size must be non-zero`) whenever `k == 0` and `itm_count > 10`.
- **Fix** (`finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs:559-585`): Guarded `if k == 0` outside the inner exercise loop to evaluate `continuation = 0.0` (immediate exercise for `immediate > 0.0`) without calling `chunks_exact(0)`, matching pre-M1 behavior with zero hot-path overhead for `k > 0`.
- **Regression Test** (`finstack-quant/models/src/monte_carlo/pricer/lsmc/tests.rs`): Added `lsmc_zero_basis_functions_exercises_immediately_without_panicking` exercising a custom `ZeroBasis` (`num_basis() == 0`, 64 paths, `itm_paths > 10`) through both `price_internal(..., diagnostics = true)` and `price_unbiased`, asserting no panic, `exercised_paths == itm_paths`, and empty `continuation_coeffs`.

### Blocker 2 (Challenger 1 & Challenger 2) — `process/gbm.rs`, `traits.rs`, `discretization/exact.rs`: Cross-Process Cache Staleness in `ExactMultiGbm` & `ExactGbm`
- **Root Cause**: `ExactMultiGbm` (`PreparedMultiGbm`) keyed cached drift/vol tables solely on `(dim, t.to_bits(), dt.to_bits())` without checking process identity, silently serving stale rates/vols on same-`dim` `MultiGbmProcess` swaps or cross-type 1D `MultiGbmProcess → GbmProcess` swaps (and returning `work_size == 0`). Pre-existing `ExactGbm` had the identical missing process-ID check.
- **Fix**:
  1. `finstack-quant/models/src/monte_carlo/process/gbm.rs`: Added one shared monotonic `static NEXT_GBM_PROCESS_ID: AtomicU64 = AtomicU64::new(1);` across BOTH `GbmProcess` and `MultiGbmProcess` (making cross-type ID collisions impossible). Added private `id: u64` on `GbmProcess` (initialized in `new`, refreshed in `with_drift_schedule`, exposed via `pub(crate) fn instance_id(&self) -> u64`) and `MultiGbmProcess` (initialized in `new`). Implemented `ProportionalDiffusion::cache_instance_id` returning `Some(self.id)` on both types.
  2. `finstack-quant/models/src/monte_carlo/traits.rs`: Added strictly backward-compatible defaulted method `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }` with full rustdoc (`-D missing_docs` & `check_public_api_input_docs.py` clean).
  3. `finstack-quant/models/src/monte_carlo/discretization/exact.rs`:
     - `ExactMultiGbm`: Stored `process_id: u64` in `PreparedMultiGbm`. In `prepare`, only populates `self.prepared` when `let Some(process_id) = process.cache_instance_id()` (custom external `ProportionalDiffusion` types returning `None` never cache and safely delegate to `step`). Guarded both `step_at` and `work_size` with `process.cache_instance_id() == Some(prep.process_id)`.
     - `ExactGbm`: Added `prepared_process_id: Option<u64>`, populated in `prepare` (cleared on empty grid), and guarded `step_at` with `self.prepared_process_id == Some(process.instance_id())` while leaving `ExactGbm::step` completely untouched.
- **Regression Tests** (`finstack-quant/models/src/monte_carlo/discretization/exact.rs`):
  - Added `exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache` (different `GbmProcess`, `with_drift_schedule`, and empty-grid `prepare`).
  - Added `test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache` (same-`dim` `MultiGbmProcess` swap + `work_size == 15`, cross-type 1D `MultiGbmProcess → GbmProcess` swap + `work_size == 5`, custom `ProportionalDiffusion` with default `cache_instance_id() == None`, and empty-grid `prepare` cache clear).

### Blocker 3 (Challenger 1) — `discretization/qe_heston.rs`: Stale Prepared Cache in `with_integrated_variance` & Endpoint Bit-Identity
- **Root Cause**: `QeHeston::with_integrated_variance` mutated `self.int_var_method` without clearing `self.prepared_process_id` and `self.prepared_steps`, serving stale `Trapezoidal` constants after switching to `MeanReversionAdjusted`. Additionally, `QeHeston::prepare` passed `grid.time(i + 1)` instead of `t + dt` to `interval`, allowing 1-ULP discrepancies vs `QeHeston::step` on non-uniform grids.
- **Fix** (`finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs`):
  1. Cleared `self.prepared_process_id = None; self.prepared_steps.clear();` in `QeHeston::with_integrated_variance`.
  2. Switched `QeHeston::prepare` to pass `t + dt` (`self.interval(process, t, t + dt, dt)`), matching `QeHeston::step` and `ExactGbm::prepare` for exact bit-identity on all grids.
- **Regression Test** (`finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs`): Added `prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change` covering bit-exact `step_at` vs `step` on a non-uniform grid containing `t = 0.381887309488307, t_next = 0.8920253619671504` (both `Trapezoidal` and `MeanReversionAdjusted`, with and without `DriftSchedule`), `HestonProcess` swap, `with_drift_schedule` invalidation, `with_integrated_variance` cache clear + bit-identity vs `QeHeston::exact_variance()`, mismatched interval fallback, and empty-grid cache clearing.

### Blocker 4 (Challenger 1) — `pricer/lsq.rs`: Column-Order Asymmetric Overflow & `k == 0` Non-Finite `y` Bypass
- **Root Cause**: `k == 0` returned `Ok(Vec::new())` before validating `y` finiteness, and `X` extreme-scale rescaling was deferred until column `j` failed `fast_ok`, allowing an `O(1)` column `0` to apply `H_0` to an extreme column `1` (`1e308` at `n=3`, `1e307` at `n=400`) and overflow before rescaling.
- **Fix** (`finstack-quant/models/src/monte_carlo/pricer/lsq.rs`):
  1. Added branchless 4-way unrolled IEEE-754 monotonic magnitude bit-max helper `max_abs_or_nonfinite(&[f64]) -> f64` (`v.to_bits() & 0x7FFF_FFFF_FFFF_FFFF`): across IEEE-754 binary64 values with sign cleared, unsigned order matches magnitude order across all finite values (`<= 0x7FEF_FFFF_FFFF_FFFF`), while `±Inf` (`0x7FF0_0000_0000_0000`) and every `NaN` (`> 0x7FF0_0000_0000_0000`, including `-NaN` alongside `f64::MAX`) sort strictly above `f64::MAX` and return non-finite.
  2. Validated `y` finiteness via `max_abs_or_nonfinite(y)` **before** `if k == 0 { return Ok(Vec::new()); }`.
  3. Validated `design` finiteness and computed `x_max` via `max_abs_or_nonfinite(design)` **before** the QR loop, pre-scaling `cols_buf` once whenever `needs_extreme_rescale(x_max)` (`> 1e140` or `< 1e-140`, preventing `norm_sq` overflow for any 64-bit `n` while preserving zero-rounding `2^±512` scaling), keeping the per-column scaled Householder cold fallback as defense-in-depth for mixed-magnitude columns and simplifying the QR loop to `for j in 0..k`.
  4. **Performance win**: Scanning contiguous `y` and `design` with branchless 4-way bit-max (keeping the strided transpose loop pure) *improved* LSQ speed beyond Iteration 1: `lsq_regression/observations/500` **`7.45 µs → 7.04 µs` (`3.39×` vs `pre-opt`)**, `scaling_lsq_observations/2000` **`27.89 µs → 25.00 µs` (`3.12×` vs `pre-opt`)**, and `lsmc_pricer` **`6.74 ms → 6.27 ms` (`1.68×` vs `pre-opt`)**.
- **Regression Test** (`finstack-quant/models/src/monte_carlo/pricer/lsq.rs`): Added `chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation` covering `k == 0` with `NaN`, `-NaN` alongside `f64::MAX`, `+Inf`, and `-Inf`; column-order symmetry for `n=3, k=2` (`1e308`) and `n=400, k=2` (`1e307`); and `O(1)` `X` with extreme `y = [5e307, 8e307, 1.1e308]`.

### Optional Polish (Reviewer 2 #1) — `traits.rs`: Zero-Alloc Empty `PathState::set_indexed_spots`
- **Fix** (`finstack-quant/models/src/monte_carlo/traits.rs:375`): Added `if values.is_empty() { return; }` at top of `PathState::set_indexed_spots` so empty slices never allocate `Box<PathStateExtras>`.
- **Regression Test** (`finstack-quant/models/src/monte_carlo/traits.rs`): Added `path_state_set_indexed_spots_empty_slice_does_not_allocate_extras`.

---

## 2. Write Boundary & `git diff --stat` Audit

All Iteration 2 edits were strictly limited to 7 files under `finstack-quant/models/src/monte_carlo/**`:
- `finstack-quant/models/src/monte_carlo/pricer/lsmc/engine.rs`
- `finstack-quant/models/src/monte_carlo/pricer/lsmc/tests.rs`
- `finstack-quant/models/src/monte_carlo/traits.rs`
- `finstack-quant/models/src/monte_carlo/process/gbm.rs`
- `finstack-quant/models/src/monte_carlo/discretization/exact.rs`
- `finstack-quant/models/src/monte_carlo/discretization/qe_heston.rs`
- `finstack-quant/models/src/monte_carlo/pricer/lsq.rs`

Cumulative `git diff --stat`:
- `finstack-quant/models/src/`: **53 files changed, 5,174 insertions(+), 1,176 deletions(-)** — **100%** inside `finstack-quant/models/src/monte_carlo/**` (`0` files in `src/` outside `src/monte_carlo/**`).
- M0 benchmark/doc files (`Cargo.toml`, `README.md`, `benches/README.md`, `benches/{fourier_pricing,liquidity,migration_matrix}.rs` + 6 untracked M0 benches): **6 files changed, 608 insertions(+), 68 deletions(-)** — **100% untouched** from M0.
- `finstack-quant/models/tests/**`: **0 files changed**.

---

## 3. Complete Post-Final-Edit Validation Matrix

All checks below ran strictly AFTER the final source edit (`2026-12-07T07:08:00.700186Z`):

| Command | Result | Exact Count / Output |
|---|---|---|
| `mise run rust-fmt` | **PASS** | Clean formatting (`exit 0`) |
| `mise run rust-lint-crate -- finstack-quant-models` | **PASS** | **0 warnings**, `-D warnings` clean (`exit 0`) |
| `uv run --no-sync python scripts/check_lint_suppressions.py` | **PASS** | `No forbidden lint suppressions or test-file names in production Rust.` |
| `uv run --no-sync python scripts/check_loc.py` | **PASS** | `All 2657 Rust source files are within the 2000-line limit.` |
| `uv run --no-sync python scripts/check_ui_boundary.py` | **PASS** | `UI boundary check passed` |
| `uv run --no-sync python scripts/check_public_api_input_docs.py -p finstack-quant-models` | **PASS** | `public input documentation: clean (1 packages)` |
| `mise run rust-test-crate -- finstack-quant-models` | **PASS** | **`2,136 passed, 0 failed, 24 skipped`** (`47.824s`, `+6` new tests over Iter 1's `2,130`) |
| `mise run rust-test-filter -- finstack-quant-models lmm_extreme` | **PASS** | `2 passed, 2158 skipped` (`0.025s`) |
| `mise run rust-test-filter -- finstack-quant-models lmm` | **PASS** | `26 passed, 2134 skipped` (`0.261s`) |
| `mise run rust-test-filter -- finstack-quant-models brownian_bridge` | **PASS** | `5 passed, 2155 skipped` (`0.458s`) |
| `mise run rust-test-filter -- finstack-quant-models prepared_hw1f` | **PASS** | `2 passed, 2158 skipped` (`0.017s`) |
| `mise run rust-test-filter -- finstack-quant-models philox` | **PASS** | `12 passed, 2148 skipped` (`0.105s`) |
| `mise run rust-test-filter -- finstack-quant-models engine` | **PASS** | `50 passed, 2110 skipped` (`1.657s`) |
| `mise run rust-test-filter -- finstack-quant-models model_schema_contract` | **PASS** | `6 passed, 2154 skipped` (`0.407s`) |
| `mise run rust-test-filter -- finstack-quant-models lsq` | **PASS** | `8 passed, 2152 skipped` (`0.055s`) |
| `mise run rust-test-filter -- finstack-quant-models lsmc` | **PASS** | `36 passed, 2124 skipped` (`0.493s`) |
| `mise run rust-test-filter -- finstack-quant-models qe_` | **PASS** | `44 passed, 2116 skipped` (`1.502s`) |
| `mise run rust-test-filter -- finstack-quant-models exact` | **PASS** | `76 passed, 2084 skipped` (`0.872s`) |
| `mise run rust-test-filter -- finstack-quant-models lmm_original_reference_numerical_panel --slow` | **PASS** | `1 passed, 2159 skipped` (`4.158s`) |
| `mise run rust-test-filter -- finstack-quant-models monte_carlo --slow` | **PASS** | `4 passed, 2156 skipped` (`160.693s`) |
| `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer` | **PASS** | `1 passed, 1388 skipped` (`0.014s`) |
| `mise run rust-test-filter -- finstack-quant-valuations-rates lmm_consumer --slow` | **PASS** | `1 passed, 1388 skipped` (`26.492s`) |
| `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --test` | **PASS** | `13 / 13 Success`, **0 warnings** |
| `mise run rust-bench-crate -- finstack-quant-models mc_scaling --test` | **PASS** | `38 / 38 Success`, **0 warnings** |
| `mise run rust-bench-crate -- finstack-quant-models mc_extended --test` | **PASS** | `24 / 24 Success`, **0 warnings** |

---

## 4. Immutable `pre-opt` Baseline & Strictly Serial Post-Edit Capture Proof

- **Never ran `--save-baseline pre-opt`**.
- **Frozen `pre-opt` Archive Integrity**:
  - Directories: **`172 / 172`**
  - Files: **`688 / 688`** (`benchmark.json`, `estimates.json`, `sample.json`, `tukey.json` × 172)
  - OS inode `ctime_ns == mtime_ns`: **`688 / 688`** (`0` mismatches)
  - `mtime` range: **`2026-12-07T01:47:33.749816Z .. 2026-12-07T02:39:22.227863Z`** (`<= 02:39:22.227863Z`)
  - Canonical sorted 688-file `sha256sum`: **`f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`** (exact match)
- **Strictly Post-Edit Serial `new` Capture Windows** (`latest .rs` = `2026-12-07T07:08:00.700186Z`, `75/75` `post_edit = True`, `0` overlaps):
  1. `mc_hot_paths` (`13/13`): `2026-12-07T07:20:26.475883Z .. 07:21:20.575928Z` (`geomean = 1.586×`, `min = 1.077×`, `max = 4.384×`)
  2. `mc_scaling` (`38/38`): `2026-12-07T07:21:23.988183Z .. 07:23:15.556526Z` (`gap +3.412 s`, `geomean = 1.980×`, `min = 0.995×`, `max = 10.472×`)
  3. `mc_extended` (`24/24`): `2026-12-07T07:23:22.249027Z .. 07:24:54.423921Z` (`gap +6.693 s`, `geomean = 1.404×`, `min = 0.992×`, `max = 4.423×`)

---

## 5. Complete Before / After Criterion Table (All 75 M1 Benchmark IDs)

Exact medians (`median.point_estimate`) and `new` 95% CIs read directly from `target/criterion/**/{pre-opt,new}/estimates.json`:

- **Overall Summary**: **`72 / 75` improved (`-0.41%` to `-90.45%`, up to `10.47×`)**, **geometric mean speedup `1.707×`** (median `1.213×`, min `0.992×`, max `10.472×`), **`0` regressions** — all 3 non-improved cases are untouched/flat within `< 0.85%` with Criterion 95% CIs cleanly spanning `0%`:
  - `scaling_exact_gbm_steps/126`: `+0.48%` (`change` 95% CI `[-0.49%, +0.99%]`)
  - `scaling_exact_gbm_steps/252`: `+0.49%` (`change` 95% CI `[-0.86%, +1.23%]`)
  - `mc_simulate_paths/gbm_5000x100`: `+0.84%` (`change` 95% CI `[-4.75%, +4.77%]`, `p = 0.94 > 0.05`)

| Target | Benchmark ID | `pre-opt` Median | `new` Median | Speedup | Δ (%) | `new` 95% CI |
|---|---|---:|---:|---:|---:|---|
| `mc_hot_paths` | `european_pricer/paths/10000` | 167.61 ms | 152.35 ms | 1.10× | -9.10% | [151.80 ms, 154.31 ms] |
| `mc_hot_paths` | `heston_qe_pricer/paths/5000` | 327.99 ms | 288.39 ms | 1.14× | -12.07% | [285.12 ms, 290.29 ms] |
| `mc_hot_paths` | `hw1f_pricer/paths/20000` | 587.74 ms | 258.59 ms | 2.27× | -56.00% | [257.56 ms, 259.68 ms] |
| `mc_hot_paths` | `lsmc_pricer/estimators/5000_physical_paths_10000` | 10.52 ms | 6.27 ms | 1.68× | -40.37% | [6.20 ms, 6.40 ms] |
| `mc_hot_paths` | `lsq_regression/observations/500` | 23.84 µs | 7.04 µs | 3.39× | -70.50% | [7.01 µs, 7.05 µs] |
| `mc_hot_paths` | `rough_heston_step/steps/100` | 17.43 µs | 5.68 µs | 3.07× | -67.43% | [5.66 µs, 5.96 µs] |
| `mc_hot_paths` | `rough_heston_step/steps/252` | 104.58 µs | 23.85 µs | 4.38× | -77.19% | [23.55 µs, 24.08 µs] |
| `mc_hot_paths` | `sobol_bridge_price/arithmetic_irregular17_points4096` | 13.70 ms | 12.43 ms | 1.10× | -9.23% | [12.25 ms, 12.84 ms] |
| `mc_hot_paths` | `sobol_bridge_price/arithmetic_uniform32_points16384` | 89.06 ms | 82.67 ms | 1.08× | -7.18% | [82.18 ms, 84.11 ms] |
| `mc_hot_paths` | `sobol_bridge_price/arithmetic_uniform32_points4096` | 24.04 ms | 21.72 ms | 1.11× | -9.65% | [21.68 ms, 21.86 ms] |
| `mc_hot_paths` | `sobol_bridge_price/arithmetic_uniform32_points4096_no_bridge` | 21.29 ms | 19.52 ms | 1.09× | -8.32% | [19.44 ms, 19.65 ms] |
| `mc_hot_paths` | `sobol_bridge_price/arithmetic_uniform40_points4096` | 29.43 ms | 27.30 ms | 1.08× | -7.24% | [27.20 ms, 27.65 ms] |
| `mc_hot_paths` | `sobol_bridge_price/arithmetic_uniform8_points4096` | 6.90 ms | 5.75 ms | 1.20× | -16.56% | [5.72 ms, 5.81 ms] |
| `mc_scaling` | `lmm_caplet_terminal_measure/forwards40_estimators2048_steps8` | 187.85 ms | 35.54 ms | 5.29× | -81.08% | [34.50 ms, 36.82 ms] |
| `mc_scaling` | `scaling_european_paths/2500` | 9.53 ms | 7.92 ms | 1.20× | -16.84% | [7.89 ms, 8.02 ms] |
| `mc_scaling` | `scaling_european_paths/10000` | 37.57 ms | 31.97 ms | 1.18× | -14.90% | [31.80 ms, 32.11 ms] |
| `mc_scaling` | `scaling_european_paths/40000` | 149.37 ms | 127.26 ms | 1.17× | -14.80% | [126.56 ms, 127.98 ms] |
| `mc_scaling` | `scaling_european_steps/52` | 7.51 ms | 6.40 ms | 1.17× | -14.81% | [6.36 ms, 6.71 ms] |
| `mc_scaling` | `scaling_european_steps/126` | 17.77 ms | 15.33 ms | 1.16× | -13.77% | [15.17 ms, 15.69 ms] |
| `mc_scaling` | `scaling_european_steps/252` | 34.10 ms | 30.89 ms | 1.10× | -9.42% | [30.48 ms, 31.59 ms] |
| `mc_scaling` | `scaling_exact_gbm_steps/52` | 803.25 ns | 795.22 ns | 1.01× | -1.00% | [789.34 ns, 813.48 ns] |
| `mc_scaling` | `scaling_exact_gbm_steps/126` | 1.89 µs | 1.89 µs | 1.00× | +0.48% | [1.89 µs, 1.90 µs] |
| `mc_scaling` | `scaling_exact_gbm_steps/252` | 3.77 µs | 3.79 µs | 1.00× | +0.49% | [3.76 µs, 3.81 µs] |
| `mc_scaling` | `scaling_exact_gbm_steps/504` | 7.59 µs | 7.54 µs | 1.01× | -0.65% | [7.50 µs, 7.81 µs] |
| `mc_scaling` | `scaling_heston_paths/1000` | 13.61 ms | 11.90 ms | 1.14× | -12.59% | [11.82 ms, 11.97 ms] |
| `mc_scaling` | `scaling_heston_paths/4000` | 54.38 ms | 47.35 ms | 1.15× | -12.94% | [47.26 ms, 47.60 ms] |
| `mc_scaling` | `scaling_heston_paths/8000` | 108.89 ms | 95.72 ms | 1.14× | -12.09% | [94.95 ms, 97.28 ms] |
| `mc_scaling` | `scaling_lmm_controls_fixed_2y_8_steps/factors3_forwards40` | 89.18 µs | 17.27 µs | 5.16× | -80.64% | [17.17 µs, 17.35 µs] |
| `mc_scaling` | `scaling_lmm_controls_fixed_2y_8_steps/loading_knots_forwards20` | 32.85 µs | 7.88 µs | 4.17× | -76.01% | [7.79 µs, 8.16 µs] |
| `mc_scaling` | `scaling_lmm_forwards_fixed_2y_8_steps/10` | 6.79 µs | 3.55 µs | 1.91× | -47.67% | [3.55 µs, 3.57 µs] |
| `mc_scaling` | `scaling_lmm_forwards_fixed_2y_8_steps/20` | 23.79 µs | 8.06 µs | 2.95× | -66.10% | [7.82 µs, 8.16 µs] |
| `mc_scaling` | `scaling_lmm_forwards_fixed_2y_8_steps/40` | 88.80 µs | 15.98 µs | 5.56× | -82.01% | [15.83 µs, 16.05 µs] |
| `mc_scaling` | `scaling_lmm_forwards_fixed_2y_8_steps/80` | 331.55 µs | 31.66 µs | 10.47× | -90.45% | [31.21 µs, 32.66 µs] |
| `mc_scaling` | `scaling_lmm_steps_fixed_2y_20_forwards/8` | 23.24 µs | 8.13 µs | 2.86× | -65.03% | [7.97 µs, 8.31 µs] |
| `mc_scaling` | `scaling_lmm_steps_fixed_2y_20_forwards/16` | 46.46 µs | 15.98 µs | 2.91× | -65.61% | [15.71 µs, 16.28 µs] |
| `mc_scaling` | `scaling_lmm_steps_fixed_2y_20_forwards/32` | 92.24 µs | 30.98 µs | 2.98× | -66.41% | [30.52 µs, 31.91 µs] |
| `mc_scaling` | `scaling_lsmc_estimators/1000_estimators_2000_physical_paths` | 2.07 ms | 1.26 ms | 1.63× | -38.77% | [1.26 ms, 1.29 ms] |
| `mc_scaling` | `scaling_lsmc_estimators/2500_estimators_5000_physical_paths` | 5.25 ms | 3.19 ms | 1.64× | -39.18% | [3.17 ms, 3.22 ms] |
| `mc_scaling` | `scaling_lsmc_estimators/5000_estimators_10000_physical_paths` | 10.91 ms | 6.38 ms | 1.71× | -41.53% | [6.32 ms, 6.44 ms] |
| `mc_scaling` | `scaling_lsq_observations/100` | 6.73 µs | 2.41 µs | 2.79× | -64.18% | [2.39 µs, 2.42 µs] |
| `mc_scaling` | `scaling_lsq_observations/500` | 23.41 µs | 7.02 µs | 3.34× | -70.02% | [7.00 µs, 7.07 µs] |
| `mc_scaling` | `scaling_lsq_observations/2000` | 78.09 µs | 25.00 µs | 3.12× | -67.99% | [24.97 µs, 25.18 µs] |
| `mc_scaling` | `scaling_multi_gbm_assets/2` | 19.28 ms | 16.32 ms | 1.18× | -15.36% | [16.22 ms, 16.35 ms] |
| `mc_scaling` | `scaling_multi_gbm_assets/5` | 42.73 ms | 38.03 ms | 1.12× | -10.99% | [37.63 ms, 39.04 ms] |
| `mc_scaling` | `scaling_multi_gbm_assets/10` | 80.78 ms | 68.53 ms | 1.18× | -15.16% | [68.29 ms, 68.71 ms] |
| `mc_scaling` | `scaling_rough_heston_steps/50` | 5.05 µs | 2.35 µs | 2.14× | -53.38% | [2.32 µs, 2.50 µs] |
| `mc_scaling` | `scaling_rough_heston_steps/100` | 17.63 µs | 5.83 µs | 3.02× | -66.92% | [5.78 µs, 6.10 µs] |
| `mc_scaling` | `scaling_rough_heston_steps/200` | 66.48 µs | 19.30 µs | 3.44× | -70.97% | [19.24 µs, 19.88 µs] |
| `mc_scaling` | `scaling_volterra_steps/64` | 3.18 µs | 1.53 µs | 2.08× | -51.88% | [1.52 µs, 1.53 µs] |
| `mc_scaling` | `scaling_volterra_steps/128` | 11.52 µs | 5.35 µs | 2.15× | -53.53% | [5.25 µs, 5.43 µs] |
| `mc_scaling` | `scaling_volterra_steps/256` | 46.99 µs | 18.29 µs | 2.57× | -61.08% | [18.23 µs, 18.38 µs] |
| `mc_extended` | `mc_cholesky_fbm/64` | 2.91 µs | 1.14 µs | 2.55× | -60.73% | [1.14 µs, 1.15 µs] |
| `mc_extended` | `mc_cholesky_fbm/128` | 12.02 µs | 4.15 µs | 2.90× | -65.49% | [4.14 µs, 4.17 µs] |
| `mc_extended` | `mc_greeks/finite_diff_delta_crn` | 36.85 ms | 20.62 ms | 1.79× | -44.05% | [20.50 ms, 20.86 ms] |
| `mc_extended` | `mc_greeks/finite_diff_gamma_crn` | 54.63 ms | 25.23 ms | 2.17× | -53.82% | [24.51 ms, 27.12 ms] |
| `mc_extended` | `mc_greeks/lrm_delta_vega` | 70.88 ms | 16.03 ms | 4.42× | -77.39% | [15.94 ms, 16.11 ms] |
| `mc_extended` | `mc_parallel_scaling/gbm_40000_serial` | 154.21 ms | 127.12 ms | 1.21× | -17.57% | [126.75 ms, 127.38 ms] |
| `mc_extended` | `mc_parallel_scaling/gbm_40000_parallel` | 76.14 ms | 65.06 ms | 1.17× | -14.55% | [64.20 ms, 68.45 ms] |
| `mc_extended` | `mc_parallel_scaling/heston_20000_serial` | 264.05 ms | 238.47 ms | 1.11× | -9.69% | [238.20 ms, 238.66 ms] |
| `mc_extended` | `mc_parallel_scaling/heston_20000_parallel` | 135.72 ms | 120.36 ms | 1.13× | -11.32% | [119.70 ms, 128.11 ms] |
| `mc_extended` | `mc_payoffs/asian_arith` | 20.54 ms | 18.76 ms | 1.10× | -8.68% | [18.61 ms, 19.21 ms] |
| `mc_extended` | `mc_payoffs/autocallable_12q` | 16.84 ms | 14.16 ms | 1.19× | -15.90% | [14.08 ms, 14.27 ms] |
| `mc_extended` | `mc_payoffs/barrier_cont` | 28.19 ms | 26.81 ms | 1.05× | -4.89% | [26.68 ms, 27.27 ms] |
| `mc_extended` | `mc_payoffs/cliquet_12m` | 20.82 ms | 17.68 ms | 1.18× | -15.09% | [17.55 ms, 18.09 ms] |
| `mc_extended` | `mc_payoffs/lookback_cont` | 32.77 ms | 29.97 ms | 1.09× | -8.56% | [29.74 ms, 30.23 ms] |
| `mc_extended` | `mc_payoffs/range_accrual_252` | 37.83 ms | 37.67 ms | 1.00× | -0.41% | [36.94 ms, 38.13 ms] |
| `mc_extended` | `mc_processes/cheyette_rough` | 11.93 ms | 10.36 ms | 1.15× | -13.17% | [9.84 ms, 11.02 ms] |
| `mc_extended` | `mc_processes/cir_qe` | 38.12 ms | 27.84 ms | 1.37× | -26.96% | [27.77 ms, 27.98 ms] |
| `mc_extended` | `mc_processes/credit_line` | 47.11 ms | 24.16 ms | 1.95× | -48.71% | [23.96 ms, 24.64 ms] |
| `mc_extended` | `mc_processes/local_vol` | 27.73 ms | 24.76 ms | 1.12× | -10.70% | [24.50 ms, 25.43 ms] |
| `mc_extended` | `mc_processes/rough_bergomi` | 12.14 ms | 9.84 ms | 1.23× | -18.99% | [9.77 ms, 9.91 ms] |
| `mc_extended` | `mc_processes/schwartz_smith` | 49.65 ms | 34.85 ms | 1.42× | -29.80% | [33.19 ms, 36.48 ms] |
| `mc_extended` | `mc_simulate_paths/gbm_5000x100` | 21.04 ms | 21.22 ms | 0.99× | +0.84% | [20.92 ms, 22.31 ms] |
| `mc_extended` | `mc_simulate_paths/heston_2000x52` | 14.66 ms | 12.48 ms | 1.17× | -14.88% | [12.38 ms, 13.17 ms] |
| `mc_extended` | `mc_simulate_paths/path_capture_500_of_5000` | 21.28 ms | 17.26 ms | 1.23× | -18.91% | [16.96 ms, 18.70 ms] |
