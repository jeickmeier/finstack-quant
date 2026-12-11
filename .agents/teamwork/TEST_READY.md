# TEST_READY — Frozen Pre-Optimization (`pre-opt`) Criterion Baseline (`finstack-quant-models`)

**Status**: **READY FOR M1–M4 OPTIMIZATION** (`2026-12-07T02:51:15Z`)  
**Milestone M0 Gate**: **PASS (5/5 Unanimous)** — Auditor: `CLEAN`, Reviewer 1: `APPROVE`, Reviewer 2: `APPROVE`, Challenger 1: `APPROVE`, Challenger 2: `APPROVE`  
**`src/` Contamination Check**: **ZERO edits** under `finstack-quant/models/src/` or `finstack-quant/models/tests/` (`git diff` verified empty)  
**Baseline Archive**: `target/criterion/**/pre-opt/{estimates.json, benchmark.json, sample.json, raw.csv}` (**172 / 172** targets present, `688` files, aggregate JSON SHA-256 `b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00`)  
**Test Gate**: `mise run rust-test-crate -- finstack-quant-models` (`2115 passed, 24 skipped`), `rust-lint-crate` (0 warnings), `check_lint_suppressions.py` (0 findings), `check_loc.py` (2,657/2,657 <= 2,000 LOC), all **11 / 11** bench `--test` targets (**172 / 172 `Success`**, 0 warnings).

> **IMMUTABILITY RULE**: NEVER run `--save-baseline pre-opt` during M1–M5. Compare against this frozen baseline using:
> `mise run rust-bench-crate -- finstack-quant-models <bench> --baseline pre-opt` (executed serially, one target at a time).

---

## 1. Suite Summary & Top Pre-Optimization Hotspots for M1–M4

| # | Target | Preserved IDs | New IDs | Total IDs | Capture Window (UTC, Strictly Serial) |
|---|---|---:|---:|---:|---|
| 1 | `mc_hot_paths` | 13 | 0 | 13 | `2026-12-07T01:55:19Z` .. `01:56:27Z` |
| 2 | `mc_scaling` | 38 | 0 | 38 | `2026-12-07T01:56:30Z` .. `01:58:26Z` |
| 3 | `fourier_pricing` | 7 | 6 | 13 | `2026-12-07T01:47:33Z` .. `01:48:57Z` |
| 4 | `migration_matrix` | 4 | 4 | 8 | `2026-12-07T01:49:00Z` .. `01:49:17Z` |
| 5 | `liquidity` | 2 | 3 | 5 | `2026-12-07T02:34:15Z` .. `02:34:25Z` |
| 6 | `pde_solvers` | 0 | 8 | 8 | `2026-12-07T01:49:33Z` .. `01:49:55Z` |
| 7 | `tree_pricing` | 0 | 13 | 13 | `2026-12-07T02:34:29Z` .. `02:35:03Z` |
| 8 | `volatility_models` | 0 | 17 | 17 | `2026-12-07T02:35:06Z` .. `02:36:05Z` |
| 9 | `closed_form_and_rates` | 0 | 16 | 16 | `2026-12-07T02:36:08Z` .. `02:36:48Z` |
| 10 | `correlation_and_credit` | 0 | 17 | 17 | `2026-12-07T02:36:51Z` .. `02:37:36Z` |
| 11 | `mc_extended` | 0 | 24 | 24 | `2026-12-07T02:37:43Z` .. `02:39:22Z` |
| | **Total** | **64** | **108** | **172** | **0 overlaps, 11/11 strictly post-edit, median 95% CI width 1.90%** |

### Key Measured Pre-Opt Hotspots (Guiding M1–M4)
- **M1 (`monte_carlo`)**: `hw1f_pricer/paths/20000` (`587.74 ms`), `heston_qe_pricer/paths/5000` (`327.99 ms`), `mc_parallel_scaling/heston_20000_serial` (`264.05 ms`, parallel `135.72 ms`), `lmm_caplet_terminal_measure/forwards40_estimators2048_steps8` (`187.85 ms`, `O(N²)` forward sweep `6.79 → 23.79 → 88.80 → 331.55 µs`), `european_pricer/paths/10000` (`167.61 ms`), `mc_parallel_scaling/gbm_40000_serial` (`154.21 ms`, parallel `76.14 ms`), `sobol_bridge_price/arithmetic_uniform32_points16384` (`89.06 ms`), `scaling_multi_gbm_assets/10` (`80.78 ms`), `rough_heston_step/steps/252` (`104.58 µs`), `scaling_volterra_steps/256` (`46.99 µs`), `scaling_lsq_observations/2000` (`78.09 µs`), `lsmc_pricer` (`10.52 ms`).
- **M2 (`pde`, `trees`)**: `pde_2d_heston_adi/101x41x100` (`46.46 ms`), `pde_1d_bs_american/200x200` (`1.70 ms`), `rates_credit_2f_tree/price_100` (`13.18 ms` vs `price_50` `1.70 ms` = `7.75×` `O(N³)`), `rates_credit_2f_tree/price_50_node_coupons` (`2.55 ms`), `binomial_american_put/1000` (`8.34 ms`), `short_rate_tree/bk_100` (`4.22 ms`), `hw1f_trinomial_calibrate_and_price/100` (`1.12 ms`).
- **M3 (`volatility`, `closed_form`, `fourier`)**: `heston_fourier_scalar_batch/256` (`1.476 s`, `/1` = `5.94 ms`), `rough_heston_fourier/atm_1y` (`407.32 ms`), `local_vol_calibration/2x5` (`118.24 ms`), `cos_vg/256` (`23.21 ms`), `cos_merton_jump/256` (`11.26 ms`), `cos_batch/256` (`7.20 ms`), `closed_form_batch/bs_price_many_256` (`42.55 µs`), `closed_form_exotics/barrier_64` (`31.72 µs`).
- **M4 (`rates`, `correlation`, `credit`, `liquidity`)**: `rates_hw1f_engines/lsmc_callable_2048_12q` (`53.07 ms`), `rates_hw1f_engines/mc_tarn_2048_20q` (`19.11 ms`), `portfolio_loss_mc/125x5000_gaussian_serial` (`45.29 ms`, parallel `22.87 ms`), `portfolio_loss_mc/125x5000_corr_recovery_parallel` (`44.38 ms`), `portfolio_loss_mc/125x5000_student_t_parallel` (`39.00 ms`), `copula_conditional_pd/rfl_125` (`2.53 ms`), `copula_conditional_pd/student_t_125` (`2.18 ms`), `migration/empirical_matrix_500_per_state_5000_physical_paths/10` (`274.56 µs`), `models_liquidity_estimators/amihud_illiquidity_16384` (`213.68 µs`), `models_liquidity_estimators/roll_effective_spread_16384` (`61.76 µs`).

---

## 2. Complete Frozen `pre-opt` Baseline Table (All 11 Targets, All 172 Benchmark IDs)

Every value below is the exact Criterion median (`median.point_estimate`) and 95% confidence interval (`[lower_bound, upper_bound]`) verified 1:1 against `target/criterion/**/pre-opt/estimates.json` (`0 / 516` mismatches).

### Target 1: `mc_hot_paths` (13 cases: 13 preserved, 0 new)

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

### Target 2: `mc_scaling` (38 cases: 38 preserved, 0 new)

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

### Target 3: `fourier_pricing` (13 cases: 7 preserved, 6 new)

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

### Target 4: `migration_matrix` (8 cases: 4 preserved, 4 new)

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

### Target 5: `liquidity` (5 cases: 2 preserved, 3 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `almgren_chriss_trajectory/20_steps` | New | 2.05 µs | [2.05 µs, 2.08 µs] |
| `almgren_chriss_trajectory/252_steps` | New | 25.56 µs | [25.46 µs, 25.80 µs] |
| `models_liquidity_estimators/amihud_illiquidity_16384` | Preserved | 213.68 µs | [209.04 µs, 217.71 µs] |
| `models_liquidity_estimators/kyle_lambda_16384` | New | 207.19 µs | [206.55 µs, 209.31 µs] |
| `models_liquidity_estimators/roll_effective_spread_16384` | Preserved | 61.76 µs | [61.51 µs, 62.29 µs] |

### Target 6: `pde_solvers` (8 cases: 0 preserved, 8 new)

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

### Target 7: `tree_pricing` (13 cases: 0 preserved, 13 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `binomial_american_put/1000` | New | 8.34 ms | [8.21 ms, 8.62 ms] |
| `binomial_american_put/200` | New | 329.73 µs | [327.96 µs, 331.68 µs] |
| `binomial_american_put/500` | New | 1.97 ms | [1.95 ms, 2.02 ms] |
| `hw1f_trinomial_calibrate_and_price/100` | New | 1.12 ms | [1.09 ms, 1.18 ms] |
| `hw1f_trinomial_calibrate_and_price/50` | New | 289.84 µs | [287.34 µs, 295.88 µs] |
| `rates_credit_2f_tree/calibrate_50` | New | 383.10 µs | [381.26 µs, 386.44 µs] |
| `rates_credit_2f_tree/price_100` | New | 13.18 ms | [13.13 ms, 13.44 ms] |
| `rates_credit_2f_tree/price_50` | New | 1.70 ms | [1.70 ms, 1.71 ms] |
| `rates_credit_2f_tree/price_50_node_coupons` | New | 2.55 ms | [2.54 ms, 2.58 ms] |
| `rates_credit_2f_tree/sample_paths_2048x50` | New | 5.69 ms | [5.67 ms, 5.74 ms] |
| `short_rate_tree/bdt_100` | New | 2.73 ms | [2.71 ms, 2.76 ms] |
| `short_rate_tree/bk_100` | New | 4.22 ms | [4.14 ms, 4.32 ms] |
| `short_rate_tree/ho_lee_100` | New | 901.37 µs | [891.33 µs, 909.37 µs] |

### Target 8: `volatility_models` (17 cases: 0 preserved, 17 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `fx_delta_surface/eval_batch_64` | New | 140.38 µs | [139.11 µs, 144.05 µs] |
| `fx_delta_surface/materialize_8x5` | New | 18.90 µs | [18.18 µs, 19.09 µs] |
| `implied_vol_batch/bachelier_64` | New | 130.38 µs | [129.80 µs, 130.52 µs] |
| `implied_vol_batch/black_64` | New | 141.86 µs | [141.56 µs, 142.26 µs] |
| `local_vol_calibration/2x5` | New | 118.24 ms | [115.88 ms, 120.76 ms] |
| `local_vol_extract/10x25` | New | 89.37 µs | [89.34 µs, 89.51 µs] |
| `rough_heston_fourier/atm_1y` | New | 407.32 ms | [406.70 ms, 407.87 ms] |
| `sabr_calibration/15_strikes` | New | 291.22 µs | [289.38 µs, 292.95 µs] |
| `sabr_calibration/7_strikes` | New | 162.95 µs | [161.41 µs, 166.01 µs] |
| `sabr_smile_eval/16` | New | 2.70 µs | [2.69 µs, 2.71 µs] |
| `sabr_smile_eval/256` | New | 40.88 µs | [40.82 µs, 41.03 µs] |
| `sabr_smile_eval/64` | New | 10.56 µs | [10.54 µs, 10.58 µs] |
| `svi_calibration/11_strikes` | New | 125.56 µs | [123.28 µs, 127.43 µs] |
| `svi_calibration/25_strikes` | New | 218.12 µs | [217.39 µs, 218.83 µs] |
| `variance_replication/256_strikes` | New | 59.04 µs | [58.76 µs, 59.48 µs] |
| `variance_replication/64_strikes` | New | 28.44 µs | [28.24 µs, 28.69 µs] |
| `vol_surface_arbitrage/10x25` | New | 153.80 µs | [153.22 µs, 155.05 µs] |

### Target 9: `closed_form_and_rates` (16 cases: 0 preserved, 16 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `closed_form_batch/bachelier_64` | New | 4.01 µs | [4.00 µs, 4.10 µs] |
| `closed_form_batch/black76_64` | New | 6.45 µs | [6.36 µs, 6.54 µs] |
| `closed_form_batch/bs_greeks_many_256` | New | 44.61 µs | [44.44 µs, 45.75 µs] |
| `closed_form_batch/bs_implied_vol_64` | New | 141.10 µs | [140.56 µs, 141.46 µs] |
| `closed_form_batch/bs_price_many_256` | New | 42.55 µs | [42.39 µs, 42.88 µs] |
| `closed_form_exotics/asian_geom_252` | New | 95.80 ns | [94.29 ns, 96.77 ns] |
| `closed_form_exotics/asian_tw_252` | New | 14.88 µs | [14.85 µs, 14.93 µs] |
| `closed_form_exotics/barrier_64` | New | 31.72 µs | [31.39 µs, 31.89 µs] |
| `closed_form_exotics/lookback_64` | New | 12.95 µs | [12.91 µs, 12.98 µs] |
| `closed_form_exotics/quanto_64` | New | 5.65 µs | [5.62 µs, 5.67 µs] |
| `rates_dtsm/diebold_li_fit_250x10` | New | 84.33 µs | [83.94 µs, 84.76 µs] |
| `rates_dtsm/pca_fit_250x10` | New | 28.93 µs | [28.32 µs, 29.93 µs] |
| `rates_hull_white_analytic/bond_option_64` | New | 5.65 µs | [5.64 µs, 5.66 µs] |
| `rates_hull_white_analytic/cap_floor_20y_80q` | New | 118.21 µs | [117.74 µs, 118.58 µs] |
| `rates_hw1f_engines/lsmc_callable_2048_12q` | New | 53.07 ms | [52.86 ms, 53.38 ms] |
| `rates_hw1f_engines/mc_tarn_2048_20q` | New | 19.11 ms | [19.04 ms, 19.21 ms] |

### Target 10: `correlation_and_credit` (17 cases: 0 preserved, 17 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `copula_conditional_pd/gaussian_125` | New | 97.65 µs | [97.15 µs, 98.70 µs] |
| `copula_conditional_pd/multi_factor_125` | New | 659.12 µs | [654.32 µs, 668.45 µs] |
| `copula_conditional_pd/rfl_125` | New | 2.53 ms | [2.52 ms, 2.61 ms] |
| `copula_conditional_pd/student_t_125` | New | 2.18 ms | [2.16 ms, 2.19 ms] |
| `credit_pool/copula_based_60m` | New | 312.82 µs | [309.15 µs, 317.24 µs] |
| `credit_pool/per_name_100_60m` | New | 748.34 µs | [732.52 µs, 786.38 µs] |
| `credit_pool/richard_roll_prepay_60m` | New | 458.94 µs | [446.23 µs, 486.18 µs] |
| `credit_toggle_lgd_waterfall/nested_mc_toggle_1000` | New | 1.02 ms | [1.01 ms, 1.02 ms] |
| `credit_toggle_lgd_waterfall/recovery_waterfall_50` | New | 11.59 µs | [11.58 µs, 11.67 µs] |
| `credit_toggle_lgd_waterfall/workout_lgd_100` | New | 4.13 µs | [4.12 µs, 4.14 µs] |
| `merton_credit/calibrate_from_equity_64` | New | 22.91 µs | [22.59 µs, 23.51 µs] |
| `merton_credit/default_prob_term_20` | New | 2.62 µs | [2.60 µs, 2.65 µs] |
| `merton_credit/simulate_2000x52` | New | 2.97 ms | [2.94 ms, 3.02 ms] |
| `portfolio_loss_mc/125x5000_corr_recovery_parallel` | New | 44.38 ms | [43.84 ms, 44.98 ms] |
| `portfolio_loss_mc/125x5000_gaussian_parallel` | New | 22.87 ms | [22.59 ms, 23.26 ms] |
| `portfolio_loss_mc/125x5000_gaussian_serial` | New | 45.29 ms | [44.49 ms, 45.85 ms] |
| `portfolio_loss_mc/125x5000_student_t_parallel` | New | 39.00 ms | [38.59 ms, 39.37 ms] |

### Target 11: `mc_extended` (24 cases: 0 preserved, 24 new)

| Benchmark ID | Status | Median (`pre-opt`) | 95% CI |
|---|---|---|---|
| `mc_cholesky_fbm/128` | New | 12.02 µs | [11.97 µs, 12.53 µs] |
| `mc_cholesky_fbm/64` | New | 2.91 µs | [2.88 µs, 2.93 µs] |
| `mc_greeks/finite_diff_delta_crn` | New | 36.85 ms | [36.76 ms, 37.20 ms] |
| `mc_greeks/finite_diff_gamma_crn` | New | 54.63 ms | [54.53 ms, 54.97 ms] |
| `mc_greeks/lrm_delta_vega` | New | 70.88 ms | [70.47 ms, 71.21 ms] |
| `mc_parallel_scaling/gbm_40000_parallel` | New | 76.14 ms | [75.63 ms, 78.59 ms] |
| `mc_parallel_scaling/gbm_40000_serial` | New | 154.21 ms | [151.17 ms, 155.54 ms] |
| `mc_parallel_scaling/heston_20000_parallel` | New | 135.72 ms | [135.02 ms, 137.11 ms] |
| `mc_parallel_scaling/heston_20000_serial` | New | 264.05 ms | [263.60 ms, 266.36 ms] |
| `mc_payoffs/asian_arith` | New | 20.54 ms | [20.49 ms, 20.62 ms] |
| `mc_payoffs/autocallable_12q` | New | 16.84 ms | [16.76 ms, 16.92 ms] |
| `mc_payoffs/barrier_cont` | New | 28.19 ms | [28.07 ms, 28.38 ms] |
| `mc_payoffs/cliquet_12m` | New | 20.82 ms | [19.65 ms, 22.18 ms] |
| `mc_payoffs/lookback_cont` | New | 32.77 ms | [32.70 ms, 33.01 ms] |
| `mc_payoffs/range_accrual_252` | New | 37.83 ms | [37.71 ms, 38.46 ms] |
| `mc_processes/cheyette_rough` | New | 11.93 ms | [11.89 ms, 12.03 ms] |
| `mc_processes/cir_qe` | New | 38.12 ms | [37.95 ms, 38.27 ms] |
| `mc_processes/credit_line` | New | 47.11 ms | [46.99 ms, 47.29 ms] |
| `mc_processes/local_vol` | New | 27.73 ms | [27.45 ms, 27.88 ms] |
| `mc_processes/rough_bergomi` | New | 12.14 ms | [12.11 ms, 12.17 ms] |
| `mc_processes/schwartz_smith` | New | 49.65 ms | [48.27 ms, 50.62 ms] |
| `mc_simulate_paths/gbm_5000x100` | New | 21.04 ms | [20.72 ms, 22.45 ms] |
| `mc_simulate_paths/heston_2000x52` | New | 14.66 ms | [14.51 ms, 15.16 ms] |
| `mc_simulate_paths/path_capture_500_of_5000` | New | 21.28 ms | [20.47 ms, 21.96 ms] |
