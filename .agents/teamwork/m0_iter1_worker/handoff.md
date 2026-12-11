# Milestone M0 (Iteration 1 — Step b) Worker Handoff

## Executive Summary

- **Status**: COMPLETE — All 11 Criterion benchmark targets (172 total benchmark cases: **64 preserved verbatim** + **108 newly added**) compile with zero warnings, pass `--test` numerical & bit-exact determinism preflights 100%, pass crate lint/suppression/test gates, and have a clean, serially captured, uncontaminated `--save-baseline pre-opt` baseline archived under `target/criterion/**/pre-opt/estimates.json`.
- **Environment**: `rustc 1.97.1 (8bab26f4f 2026-07-14)`, 2 vCPUs, canonical `mise run rust-bench-crate` defaults (`--sample-size 10 --warm-up-time 1 --measurement-time 1 --nresamples 1000 --noplot`).
- **Write-Boundary Integrity**: **ZERO** files modified under `finstack-quant/models/src/` or `finstack-quant/models/tests/`. `finstack-quant/models/Cargo.toml` received ONLY the 6 new `[[bench]]` declarations (`harness = false`).

---

## 1. Created & Modified Files

### Modified Repository Files (6)
1. `finstack-quant/models/Cargo.toml` — Added 6 `[[bench]]` declarations (`pde_solvers`, `tree_pricing`, `volatility_models`, `closed_form_and_rates`, `correlation_and_credit`, `mc_extended`), `harness = false` only.
2. `finstack-quant/models/benches/fourier_pricing.rs` — Preserved all 7 existing IDs verbatim; fixed stale `cos_strip`/128-term doc comment; added `Throughput::Elements` and `to_bits()` repeat checks; added `cos_merton_jump/{16, 64, 256}` and `cos_vg/{16, 64, 256}`.
3. `finstack-quant/models/benches/migration_matrix.rs` — Preserved all 4 existing IDs verbatim; added `generator_from_transition/{5, 10}` and `projection_exp_qt/{5, 10}` with round-trip, generator-invariant, analytical CTMC, and `to_bits()` repeat preflights.
4. `finstack-quant/models/benches/liquidity.rs` — Preserved both existing IDs verbatim (with `black_box` and `to_bits()` repeat checks); added `models_liquidity_estimators/kyle_lambda_16384` and `almgren_chriss_trajectory/{20_steps, 252_steps}` (`delta = 1.0`).
5. `finstack-quant/models/benches/README.md` — Updated to accurately document all 11 targets, exact group/case IDs (172 total), `fourier_pricing` (`cos_batch`, 64 terms + Merton/VG), and canonical `mise run rust-bench-crate` commands.
6. `finstack-quant/models/README.md` — Fixed stale Cargo features and `rayon` dependency note (lines 36–39) to reflect `default = ["json-schema", ...]` and target-gated `rayon` (`cfg(not(target_arch = "wasm32"))`).

### Created Repository Files (6)
1. `finstack-quant/models/benches/pde_solvers.rs` — 4 groups, 8 cases (`pde_1d_bs_european`, `pde_1d_bs_american`, `pde_2d_heston_adi`, `pde_1d_thomas_kernel`).
2. `finstack-quant/models/benches/tree_pricing.rs` — 4 groups, 13 cases (`binomial_american_put`, `hw1f_trinomial_calibrate_and_price`, `short_rate_tree`, `rates_credit_2f_tree`).
3. `finstack-quant/models/benches/volatility_models.rs` — 10 groups, 17 cases (`sabr_smile_eval`, `sabr_calibration`, `svi_calibration`, `implied_vol_batch`, `local_vol_extract`, `local_vol_calibration`, `rough_heston_fourier`, `vol_surface_arbitrage`, `fx_delta_surface`, `variance_replication`).
4. `finstack-quant/models/benches/closed_form_and_rates.rs` — 5 groups, 16 cases (`closed_form_batch`, `closed_form_exotics`, `rates_hull_white_analytic`, `rates_hw1f_engines`, `rates_dtsm`).
5. `finstack-quant/models/benches/correlation_and_credit.rs` — 5 groups, 17 cases (`copula_conditional_pd`, `portfolio_loss_mc`, `merton_credit`, `credit_pool`, `credit_toggle_lgd_waterfall`).
6. `finstack-quant/models/benches/mc_extended.rs` — 6 groups, 24 cases (`mc_parallel_scaling`, `mc_payoffs`, `mc_processes`, `mc_greeks`, `mc_simulate_paths`, `mc_cholesky_fbm`).

### Verbatim `git diff --stat` & `git status --short`

```text
 finstack-quant/models/Cargo.toml                  |  24 +++
 finstack-quant/models/README.md                   |   5 +-
 finstack-quant/models/benches/README.md           | 164 +++++++++++-----
 finstack-quant/models/benches/fourier_pricing.rs  | 226 +++++++++++++++++++++-
 finstack-quant/models/benches/liquidity.rs        | 124 +++++++++++-
 finstack-quant/models/benches/migration_matrix.rs | 123 +++++++++++-
 6 files changed, 598 insertions(+), 68 deletions(-)
```

```text
 M finstack-quant/models/Cargo.toml
 M finstack-quant/models/README.md
 M finstack-quant/models/benches/README.md
 M finstack-quant/models/benches/fourier_pricing.rs
 M finstack-quant/models/benches/liquidity.rs
 M finstack-quant/models/benches/migration_matrix.rs
?? .agents/teamwork/
?? finstack-quant/models/benches/closed_form_and_rates.rs
?? finstack-quant/models/benches/correlation_and_credit.rs
?? finstack-quant/models/benches/mc_extended.rs
?? finstack-quant/models/benches/pde_solvers.rs
?? finstack-quant/models/benches/tree_pricing.rs
?? finstack-quant/models/benches/volatility_models.rs
```

Confirmed: **0 modified or created files under `finstack-quant/models/src/` or `finstack-quant/models/tests/`**.

---

## 2. Verification Commands & Verbatim Results (All Run After Final Edit)

All commands ran from `/home/antigravity/jeickmeier/finstack-quant` using canonical `mise run` tasks (never raw `cargo test` or `cargo clippy`):

| Check | Exact Command | Result |
|---|---|---|
| Format | `mise run rust-fmt` | Exit 0 (`[rust-fmt] $ cargo fmt --all`, clean) |
| Crate Lint | `mise run rust-lint-crate -- finstack-quant-models` | Exit 0 (`Finished dev profile`, 0 warnings) |
| Lint Suppressions | `uv run --no-sync python scripts/check_lint_suppressions.py` | Exit 0 (`No forbidden lint suppressions or test-file names in production Rust.`) |
| Crate Unit + Integration Tests | `mise run rust-test-crate -- finstack-quant-models` | Exit 0 (`Summary [  49.174s] 2115 tests run: 2115 passed, 24 skipped`) |
| Bench `--test` (`mc_hot_paths`) | `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --test` | Exit 0 (13/13 `Success`, 0 warnings) |
| Bench `--test` (`mc_scaling`) | `mise run rust-bench-crate -- finstack-quant-models mc_scaling --test` | Exit 0 (38/38 `Success`, 0 warnings) |
| Bench `--test` (`fourier_pricing`) | `mise run rust-bench-crate -- finstack-quant-models fourier_pricing --test` | Exit 0 (13/13 `Success`, 0 warnings) |
| Bench `--test` (`migration_matrix`) | `mise run rust-bench-crate -- finstack-quant-models migration_matrix --test` | Exit 0 (8/8 `Success`, 0 warnings) |
| Bench `--test` (`liquidity`) | `mise run rust-bench-crate -- finstack-quant-models liquidity --test` | Exit 0 (5/5 `Success`, 0 warnings) |
| Bench `--test` (`pde_solvers`) | `mise run rust-bench-crate -- finstack-quant-models pde_solvers --test` | Exit 0 (8/8 `Success`, 0 warnings) |
| Bench `--test` (`tree_pricing`) | `mise run rust-bench-crate -- finstack-quant-models tree_pricing --test` | Exit 0 (13/13 `Success`, 0 warnings) |
| Bench `--test` (`volatility_models`) | `mise run rust-bench-crate -- finstack-quant-models volatility_models --test` | Exit 0 (17/17 `Success`, 0 warnings) |
| Bench `--test` (`closed_form_and_rates`) | `mise run rust-bench-crate -- finstack-quant-models closed_form_and_rates --test` | Exit 0 (16/16 `Success`, 0 warnings) |
| Bench `--test` (`correlation_and_credit`) | `mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --test` | Exit 0 (17/17 `Success`, 0 warnings) |
| Bench `--test` (`mc_extended`) | `mise run rust-bench-crate -- finstack-quant-models mc_extended --test` | Exit 0 (24/24 `Success`, 0 warnings) |

### Serial `--save-baseline pre-opt` Capture Commands (Zero Concurrency)

Executed strictly one target at a time in two sequential loops:
- Batch A (`2026-12-07T01:47:29Z` → `01:51:36Z`): `fourier_pricing`, `migration_matrix`, `liquidity`, `pde_solvers`, `tree_pricing`, `volatility_models`
- Batch B (`2026-12-07T01:51:53Z` → `01:58:26Z`): `closed_form_and_rates`, `correlation_and_credit`, `mc_extended`, `mc_hot_paths`, `mc_scaling`

Each invoked via:
```sh
mise run rust-bench-crate -- finstack-quant-models <bench> --save-baseline pre-opt
```

---

## 3. Complete `pre-opt` Baseline Inventory (11 Targets, 172 Benchmark IDs)

- **Preserved Existing Benchmark IDs**: **64 / 64** verified verbatim.
- **Newly Added Benchmark IDs**: **108** (13 added to existing targets + 95 across 6 new targets).
- **Total Archived `target/criterion/**/pre-opt/estimates.json` Files**: **172 / 172** verified present on disk.

All values below are the exact Criterion median (`median.point_estimate`) and 95% confidence interval (`[median.confidence_interval.lower_bound, upper_bound]`) read directly from `target/criterion/**/pre-opt/estimates.json`.

### Target Summary

| # | Target | Preserved | New | Total |
|---|---|---:|---:|---:|
| 1 | `mc_hot_paths` | 13 | 0 | 13 |
| 2 | `mc_scaling` | 38 | 0 | 38 |
| 3 | `fourier_pricing` | 7 | 6 | 13 |
| 4 | `migration_matrix` | 4 | 4 | 8 |
| 5 | `liquidity` | 2 | 3 | 5 |
| 6 | `pde_solvers` | 0 | 8 | 8 |
| 7 | `tree_pricing` | 0 | 13 | 13 |
| 8 | `volatility_models` | 0 | 17 | 17 |
| 9 | `closed_form_and_rates` | 0 | 16 | 16 |
| 10 | `correlation_and_credit` | 0 | 17 | 17 |
| 11 | `mc_extended` | 0 | 24 | 24 |
| | **Total** | **64** | **108** | **172** |

---

### `mc_hot_paths` (13 cases: 13 preserved, 0 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `european_pricer/paths/10000` | Preserved | 167.61 ms | [167.17 ms, 168.30 ms] |
| `heston_qe_pricer/paths/5000` | Preserved | 327.99 ms | [325.20 ms, 330.76 ms] |
| `hw1f_pricer/paths/20000` | Preserved | 587.74 ms | [581.39 ms, 590.66 ms] |
| `lsmc_pricer/estimators/5000_physical_paths_10000` | Preserved | 10.52 ms | [10.48 ms, 10.58 ms] |
| `lsq_regression/observations/500` | Preserved | 23.84 µs | [23.76 µs, 24.84 µs] |
| `rough_heston_step/steps/100` | Preserved | 17.43 µs | [17.39 µs, 17.54 µs] |
| `rough_heston_step/steps/252` | Preserved | 104.58 µs | [104.17 µs, 104.91 µs] |
| `sobol_bridge_price/arithmetic_irregular17_points4096` | Preserved | 13.70 ms | [13.59 ms, 13.87 ms] |
| `sobol_bridge_price/arithmetic_uniform32_points16384` | Preserved | 89.06 ms | [88.25 ms, 92.23 ms] |
| `sobol_bridge_price/arithmetic_uniform32_points4096` | Preserved | 24.04 ms | [23.65 ms, 24.34 ms] |
| `sobol_bridge_price/arithmetic_uniform32_points4096_no_bridge` | Preserved | 21.29 ms | [21.09 ms, 21.84 ms] |
| `sobol_bridge_price/arithmetic_uniform40_points4096` | Preserved | 29.43 ms | [29.34 ms, 30.31 ms] |
| `sobol_bridge_price/arithmetic_uniform8_points4096` | Preserved | 6.90 ms | [6.86 ms, 6.98 ms] |

### `mc_scaling` (38 cases: 38 preserved, 0 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `lmm_caplet_terminal_measure/forwards40_estimators2048_steps8` | Preserved | 187.85 ms | [185.13 ms, 191.81 ms] |
| `scaling_european_paths/10000` | Preserved | 37.57 ms | [37.01 ms, 38.19 ms] |
| `scaling_european_paths/2500` | Preserved | 9.53 ms | [9.35 ms, 10.17 ms] |
| `scaling_european_paths/40000` | Preserved | 149.37 ms | [147.95 ms, 150.48 ms] |
| `scaling_european_steps/126` | Preserved | 17.77 ms | [17.19 ms, 18.19 ms] |
| `scaling_european_steps/252` | Preserved | 34.10 ms | [33.69 ms, 36.03 ms] |
| `scaling_european_steps/52` | Preserved | 7.51 ms | [7.42 ms, 7.82 ms] |
| `scaling_exact_gbm_steps/126` | Preserved | 1.89 µs | [1.88 µs, 1.91 µs] |
| `scaling_exact_gbm_steps/252` | Preserved | 3.77 µs | [3.76 µs, 3.80 µs] |
| `scaling_exact_gbm_steps/504` | Preserved | 7.59 µs | [7.54 µs, 7.72 µs] |
| `scaling_exact_gbm_steps/52` | Preserved | 803.25 ns | [791.79 ns, 816.86 ns] |
| `scaling_heston_paths/1000` | Preserved | 13.61 ms | [13.57 ms, 13.76 ms] |
| `scaling_heston_paths/4000` | Preserved | 54.38 ms | [54.23 ms, 54.79 ms] |
| `scaling_heston_paths/8000` | Preserved | 108.89 ms | [108.56 ms, 109.51 ms] |
| `scaling_lmm_controls_fixed_2y_8_steps/factors3_forwards40` | Preserved | 89.18 µs | [89.04 µs, 91.12 µs] |
| `scaling_lmm_controls_fixed_2y_8_steps/loading_knots_forwards20` | Preserved | 32.85 µs | [32.74 µs, 33.10 µs] |
| `scaling_lmm_forwards_fixed_2y_8_steps/10` | Preserved | 6.79 µs | [6.75 µs, 6.82 µs] |
| `scaling_lmm_forwards_fixed_2y_8_steps/20` | Preserved | 23.79 µs | [23.32 µs, 25.06 µs] |
| `scaling_lmm_forwards_fixed_2y_8_steps/40` | Preserved | 88.80 µs | [88.09 µs, 89.54 µs] |
| `scaling_lmm_forwards_fixed_2y_8_steps/80` | Preserved | 331.55 µs | [330.01 µs, 338.02 µs] |
| `scaling_lmm_steps_fixed_2y_20_forwards/16` | Preserved | 46.46 µs | [46.18 µs, 46.69 µs] |
| `scaling_lmm_steps_fixed_2y_20_forwards/32` | Preserved | 92.24 µs | [91.96 µs, 93.23 µs] |
| `scaling_lmm_steps_fixed_2y_20_forwards/8` | Preserved | 23.24 µs | [23.03 µs, 23.37 µs] |
| `scaling_lsmc_estimators/1000_estimators_2000_physical_paths` | Preserved | 2.07 ms | [2.05 ms, 2.11 ms] |
| `scaling_lsmc_estimators/2500_estimators_5000_physical_paths` | Preserved | 5.25 ms | [5.17 ms, 5.66 ms] |
| `scaling_lsmc_estimators/5000_estimators_10000_physical_paths` | Preserved | 10.91 ms | [10.76 ms, 11.23 ms] |
| `scaling_lsq_observations/100` | Preserved | 6.73 µs | [6.48 µs, 6.90 µs] |
| `scaling_lsq_observations/2000` | Preserved | 78.09 µs | [77.75 µs, 79.96 µs] |
| `scaling_lsq_observations/500` | Preserved | 23.41 µs | [23.30 µs, 23.79 µs] |
| `scaling_multi_gbm_assets/10` | Preserved | 80.78 ms | [79.34 ms, 83.54 ms] |
| `scaling_multi_gbm_assets/2` | Preserved | 19.28 ms | [19.19 ms, 19.61 ms] |
| `scaling_multi_gbm_assets/5` | Preserved | 42.73 ms | [42.43 ms, 44.73 ms] |
| `scaling_rough_heston_steps/100` | Preserved | 17.63 µs | [17.52 µs, 18.01 µs] |
| `scaling_rough_heston_steps/200` | Preserved | 66.48 µs | [66.04 µs, 66.76 µs] |
| `scaling_rough_heston_steps/50` | Preserved | 5.05 µs | [5.02 µs, 5.11 µs] |
| `scaling_volterra_steps/128` | Preserved | 11.52 µs | [11.43 µs, 12.03 µs] |
| `scaling_volterra_steps/256` | Preserved | 46.99 µs | [46.84 µs, 47.22 µs] |
| `scaling_volterra_steps/64` | Preserved | 3.18 µs | [3.11 µs, 3.22 µs] |

### `fourier_pricing` (13 cases: 7 preserved, 6 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `cos_batch/16` | Preserved | 442.82 µs | [439.46 µs, 450.97 µs] |
| `cos_batch/256` | Preserved | 7.20 ms | [6.99 ms, 7.27 ms] |
| `cos_batch/64` | Preserved | 1.76 ms | [1.75 ms, 1.80 ms] |
| `cos_merton_jump/16` | New | 717.35 µs | [714.94 µs, 723.44 µs] |
| `cos_merton_jump/256` | New | 11.26 ms | [11.15 ms, 11.31 ms] |
| `cos_merton_jump/64` | New | 2.85 ms | [2.83 ms, 2.86 ms] |
| `cos_vg/16` | New | 1.50 ms | [1.49 ms, 1.52 ms] |
| `cos_vg/256` | New | 23.21 ms | [22.90 ms, 23.42 ms] |
| `cos_vg/64` | New | 5.86 ms | [5.83 ms, 5.87 ms] |
| `heston_fourier_scalar_batch/1` | Preserved | 5.94 ms | [5.88 ms, 5.99 ms] |
| `heston_fourier_scalar_batch/16` | Preserved | 90.84 ms | [90.51 ms, 92.00 ms] |
| `heston_fourier_scalar_batch/256` | Preserved | 1.476 s | [1.454 s, 1.525 s] |
| `heston_fourier_scalar_batch/64` | Preserved | 368.92 ms | [365.27 ms, 378.34 ms] |

### `migration_matrix` (8 cases: 4 preserved, 4 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `generator_from_transition/10` | New | 42.90 µs | [42.49 µs, 43.05 µs] |
| `generator_from_transition/5` | New | 12.46 µs | [12.20 µs, 13.75 µs] |
| `migration/empirical_matrix_500_per_state_2500_physical_paths/5` | Preserved | 85.00 µs | [82.42 µs, 90.48 µs] |
| `migration/empirical_matrix_500_per_state_5000_physical_paths/10` | Preserved | 274.56 µs | [273.06 µs, 278.93 µs] |
| `migration/simulate_1000_physical_paths/10` | Preserved | 156.05 µs | [155.09 µs, 156.93 µs] |
| `migration/simulate_1000_physical_paths/5` | Preserved | 111.63 µs | [111.37 µs, 113.50 µs] |
| `projection_exp_qt/10` | New | 10.66 µs | [10.49 µs, 10.86 µs] |
| `projection_exp_qt/5` | New | 3.36 µs | [3.12 µs, 3.43 µs] |

### `liquidity` (5 cases: 2 preserved, 3 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `almgren_chriss_trajectory/20_steps` | New | 2.09 µs | [2.08 µs, 2.11 µs] |
| `almgren_chriss_trajectory/252_steps` | New | 26.10 µs | [25.84 µs, 26.43 µs] |
| `models_liquidity_estimators/amihud_illiquidity_16384` | Preserved | 172.80 µs | [171.97 µs, 173.89 µs] |
| `models_liquidity_estimators/kyle_lambda_16384` | New | 173.28 µs | [171.62 µs, 176.36 µs] |
| `models_liquidity_estimators/roll_effective_spread_16384` | Preserved | 61.34 µs | [60.74 µs, 61.46 µs] |

### `pde_solvers` (8 cases: 0 preserved, 8 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `pde_1d_bs_american/100x100` | New | 468.26 µs | [462.18 µs, 477.99 µs] |
| `pde_1d_bs_american/200x200` | New | 1.70 ms | [1.70 ms, 1.71 ms] |
| `pde_1d_bs_european/100x100` | New | 262.49 µs | [261.39 µs, 270.32 µs] |
| `pde_1d_bs_european/200x200` | New | 909.89 µs | [900.83 µs, 919.70 µs] |
| `pde_1d_thomas_kernel/1000` | New | 36.75 µs | [36.10 µs, 37.48 µs] |
| `pde_1d_thomas_kernel/200` | New | 7.38 µs | [7.38 µs, 7.43 µs] |
| `pde_2d_heston_adi/101x41x100` | New | 46.46 ms | [46.14 ms, 46.92 ms] |
| `pde_2d_heston_adi/51x25x50` | New | 7.07 ms | [6.98 ms, 7.14 ms] |

### `tree_pricing` (13 cases: 0 preserved, 13 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `binomial_american_put/1000` | New | 8.21 ms | [8.20 ms, 8.24 ms] |
| `binomial_american_put/200` | New | 333.33 µs | [332.42 µs, 337.58 µs] |
| `binomial_american_put/500` | New | 1.97 ms | [1.96 ms, 2.01 ms] |
| `hw1f_trinomial_calibrate_and_price/100` | New | 1.10 ms | [1.08 ms, 1.15 ms] |
| `hw1f_trinomial_calibrate_and_price/50` | New | 298.45 µs | [287.93 µs, 303.02 µs] |
| `rates_credit_2f_tree/calibrate_50` | New | 424.14 µs | [423.46 µs, 425.10 µs] |
| `rates_credit_2f_tree/price_100` | New | 14.34 ms | [14.27 ms, 14.42 ms] |
| `rates_credit_2f_tree/price_50` | New | 1.85 ms | [1.84 ms, 1.86 ms] |
| `rates_credit_2f_tree/price_50_node_coupons` | New | 2.53 ms | [2.52 ms, 2.71 ms] |
| `rates_credit_2f_tree/sample_paths_2048x50` | New | 6.23 ms | [6.20 ms, 6.27 ms] |
| `short_rate_tree/bdt_100` | New | 2.79 ms | [2.76 ms, 2.81 ms] |
| `short_rate_tree/bk_100` | New | 4.03 ms | [4.01 ms, 4.07 ms] |
| `short_rate_tree/ho_lee_100` | New | 912.67 µs | [893.82 µs, 926.66 µs] |

### `volatility_models` (17 cases: 0 preserved, 17 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `fx_delta_surface/eval_batch_64` | New | 138.67 µs | [138.33 µs, 139.22 µs] |
| `fx_delta_surface/materialize_8x5` | New | 19.47 µs | [19.23 µs, 20.11 µs] |
| `implied_vol_batch/bachelier_64` | New | 129.52 µs | [128.81 µs, 131.48 µs] |
| `implied_vol_batch/black_64` | New | 142.50 µs | [141.69 µs, 142.82 µs] |
| `local_vol_calibration/2x5` | New | 119.69 ms | [118.67 ms, 121.11 ms] |
| `local_vol_extract/10x25` | New | 91.80 µs | [89.61 µs, 92.58 µs] |
| `rough_heston_fourier/atm_1y` | New | 412.95 ms | [409.79 ms, 417.56 ms] |
| `sabr_calibration/15_strikes` | New | 291.38 µs | [290.53 µs, 295.50 µs] |
| `sabr_calibration/7_strikes` | New | 171.43 µs | [163.48 µs, 175.13 µs] |
| `sabr_smile_eval/16` | New | 2.72 µs | [2.71 µs, 2.75 µs] |
| `sabr_smile_eval/256` | New | 43.36 µs | [41.91 µs, 43.81 µs] |
| `sabr_smile_eval/64` | New | 10.59 µs | [10.55 µs, 10.92 µs] |
| `svi_calibration/11_strikes` | New | 122.73 µs | [122.43 µs, 123.21 µs] |
| `svi_calibration/25_strikes` | New | 222.18 µs | [221.58 µs, 227.07 µs] |
| `variance_replication/256_strikes` | New | 58.50 µs | [58.47 µs, 58.65 µs] |
| `variance_replication/64_strikes` | New | 27.97 µs | [27.70 µs, 28.84 µs] |
| `vol_surface_arbitrage/10x25` | New | 158.09 µs | [157.48 µs, 160.34 µs] |

### `closed_form_and_rates` (16 cases: 0 preserved, 16 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `closed_form_batch/bachelier_64` | New | 4.01 µs | [3.99 µs, 4.04 µs] |
| `closed_form_batch/black76_64` | New | 6.23 µs | [6.16 µs, 6.44 µs] |
| `closed_form_batch/bs_greeks_many_256` | New | 44.37 µs | [44.12 µs, 47.93 µs] |
| `closed_form_batch/bs_implied_vol_64` | New | 142.46 µs | [141.54 µs, 142.99 µs] |
| `closed_form_batch/bs_price_many_256` | New | 42.33 µs | [41.82 µs, 42.92 µs] |
| `closed_form_exotics/asian_geom_252` | New | 95.90 ns | [95.39 ns, 96.62 ns] |
| `closed_form_exotics/asian_tw_252` | New | 14.09 µs | [14.04 µs, 14.24 µs] |
| `closed_form_exotics/barrier_64` | New | 32.86 µs | [31.28 µs, 33.34 µs] |
| `closed_form_exotics/lookback_64` | New | 12.90 µs | [12.84 µs, 12.92 µs] |
| `closed_form_exotics/quanto_64` | New | 5.66 µs | [5.64 µs, 5.89 µs] |
| `rates_dtsm/diebold_li_fit_250x10` | New | 84.84 µs | [84.29 µs, 86.78 µs] |
| `rates_dtsm/pca_fit_250x10` | New | 29.30 µs | [28.75 µs, 30.34 µs] |
| `rates_hull_white_analytic/bond_option_64` | New | 5.72 µs | [5.67 µs, 6.07 µs] |
| `rates_hull_white_analytic/cap_floor_20y_80q` | New | 118.00 µs | [117.70 µs, 124.05 µs] |
| `rates_hw1f_engines/lsmc_callable_2048_12q` | New | 53.55 ms | [53.32 ms, 53.89 ms] |
| `rates_hw1f_engines/mc_tarn_2048_20q` | New | 18.98 ms | [18.89 ms, 19.04 ms] |

### `correlation_and_credit` (17 cases: 0 preserved, 17 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `copula_conditional_pd/gaussian_125` | New | 98.36 µs | [97.81 µs, 99.58 µs] |
| `copula_conditional_pd/multi_factor_125` | New | 655.14 µs | [652.59 µs, 661.63 µs] |
| `copula_conditional_pd/rfl_125` | New | 2.54 ms | [2.51 ms, 2.55 ms] |
| `copula_conditional_pd/student_t_125` | New | 2.12 ms | [2.11 ms, 2.13 ms] |
| `credit_pool/copula_based_60m` | New | 310.66 µs | [307.04 µs, 315.81 µs] |
| `credit_pool/per_name_100_60m` | New | 732.75 µs | [726.45 µs, 738.38 µs] |
| `credit_pool/richard_roll_prepay_60m` | New | 442.66 µs | [438.66 µs, 485.17 µs] |
| `credit_toggle_lgd_waterfall/nested_mc_toggle_1000` | New | 1.01 ms | [1.01 ms, 1.03 ms] |
| `credit_toggle_lgd_waterfall/recovery_waterfall_50` | New | 11.84 µs | [11.77 µs, 11.92 µs] |
| `credit_toggle_lgd_waterfall/workout_lgd_100` | New | 4.14 µs | [4.13 µs, 4.16 µs] |
| `merton_credit/calibrate_from_equity_64` | New | 22.72 µs | [22.51 µs, 22.98 µs] |
| `merton_credit/default_prob_term_20` | New | 2.60 µs | [2.58 µs, 2.63 µs] |
| `merton_credit/simulate_2000x52` | New | 3.09 ms | [3.04 ms, 3.33 ms] |
| `portfolio_loss_mc/125x5000_corr_recovery_parallel` | New | 47.26 ms | [45.49 ms, 48.48 ms] |
| `portfolio_loss_mc/125x5000_gaussian_parallel` | New | 23.37 ms | [23.28 ms, 23.66 ms] |
| `portfolio_loss_mc/125x5000_gaussian_serial` | New | 43.72 ms | [43.17 ms, 44.68 ms] |
| `portfolio_loss_mc/125x5000_student_t_parallel` | New | 39.01 ms | [38.24 ms, 41.24 ms] |

### `mc_extended` (24 cases: 0 preserved, 24 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `mc_cholesky_fbm/128` | New | 12.47 µs | [12.17 µs, 12.65 µs] |
| `mc_cholesky_fbm/64` | New | 2.88 µs | [2.86 µs, 2.92 µs] |
| `mc_greeks/finite_diff_delta_crn` | New | 36.74 ms | [36.63 ms, 36.87 ms] |
| `mc_greeks/finite_diff_gamma_crn` | New | 56.57 ms | [54.92 ms, 57.54 ms] |
| `mc_greeks/lrm_delta_vega` | New | 71.01 ms | [70.66 ms, 71.12 ms] |
| `mc_parallel_scaling/gbm_40000_parallel` | New | 77.99 ms | [76.16 ms, 83.34 ms] |
| `mc_parallel_scaling/gbm_40000_serial` | New | 147.97 ms | [147.81 ms, 148.74 ms] |
| `mc_parallel_scaling/heston_20000_parallel` | New | 137.58 ms | [136.00 ms, 145.49 ms] |
| `mc_parallel_scaling/heston_20000_serial` | New | 268.68 ms | [265.11 ms, 271.85 ms] |
| `mc_payoffs/asian_arith` | New | 20.83 ms | [20.58 ms, 21.64 ms] |
| `mc_payoffs/autocallable_12q` | New | 17.15 ms | [17.09 ms, 17.30 ms] |
| `mc_payoffs/barrier_cont` | New | 28.22 ms | [28.16 ms, 28.55 ms] |
| `mc_payoffs/cliquet_12m` | New | 19.79 ms | [19.71 ms, 19.91 ms] |
| `mc_payoffs/lookback_cont` | New | 32.70 ms | [32.67 ms, 32.76 ms] |
| `mc_payoffs/range_accrual_252` | New | 38.59 ms | [38.40 ms, 38.66 ms] |
| `mc_processes/cheyette_rough` | New | 12.08 ms | [12.02 ms, 12.21 ms] |
| `mc_processes/cir_qe` | New | 37.88 ms | [37.78 ms, 38.32 ms] |
| `mc_processes/credit_line` | New | 47.08 ms | [46.86 ms, 49.25 ms] |
| `mc_processes/local_vol` | New | 27.20 ms | [27.10 ms, 27.64 ms] |
| `mc_processes/rough_bergomi` | New | 12.27 ms | [12.18 ms, 12.74 ms] |
| `mc_processes/schwartz_smith` | New | 48.87 ms | [48.50 ms, 49.13 ms] |
| `mc_simulate_paths/gbm_5000x100` | New | 21.16 ms | [20.82 ms, 22.72 ms] |
| `mc_simulate_paths/heston_2000x52` | New | 15.01 ms | [14.87 ms, 15.09 ms] |
| `mc_simulate_paths/path_capture_500_of_5000` | New | 20.73 ms | [20.38 ms, 21.16 ms] |

---

## 4. Runtime Sizing & Preflight Notes

- **Zero runtime stalls**: All 11 targets completed serial `--save-baseline pre-opt` capture in **10m 57s** total (`01:47:29Z` → `01:58:26Z`), and all 11 `--test` preflights complete in **~13 seconds** total once built.
- **Sizing assessment**:
  - 106 of 108 new cases run in `95.9 ns` – `147.97 ms/iter`, with tight ~0.5–2% 95% confidence intervals.
  - The only two new cases above 150 ms/iter are:
    1. `rough_heston_fourier/atm_1y` (`412.95 ms/iter`, 4.1 s total at `sample_size(10)`): minimum valid grid for `RoughHestonFourierParams::price_european` (`cutoff=128`, `steps=[128,256,512]`, `panels=[1,2,4]`), directly tracking M3 Feature #18.
    2. `mc_parallel_scaling/heston_20000_serial` (`268.68 ms/iter`, 2.7 s total): paired directly with `heston_20000_parallel` (`137.58 ms/iter`, 1.95× speedup on 2 vCPUs with bit-identical preflight).
  - No further dial-downs were needed.
- **Fixture & preflight refinements made during `--test` validation**:
  - `vol_surface_arbitrage/10x25`: switched to flat-forward (`forwards = vec![100.0; 10]`) 10×25 skewed SSVI surface so 100% of strict fixed-moneyness calendar/Dupire-slope probes land inside `[70, 130]` (`ArbitrageStatus::Passed` across all 4 check families, while `local_vol_extract/10x25` and `local_vol_calibration/2x5` retain nonzero carry so `Bucket::convection` is exercised).
  - `fx_delta_surface/materialize_8x5`: aligned preflight assertions with `get_fx_delta_pillar_vols`'s exact `[atm, sp25, sc25, sp10, sc10]` ordering, verifying all four 1Y wing pillars to `< 1e-12`.
  - `workout_lgd_100`: matched `WorkoutLgd::net_recovery`'s exact Basel annual discounting `(1 + r)^(-t)` and EAD cap in the independent closed-form preflight check.
  - Confirmed `target/criterion/**/pre-opt/estimates.json` exists for every single one of the **172** benchmark IDs.
