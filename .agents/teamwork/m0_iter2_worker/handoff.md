# Milestone M0 (Iteration 2 — Step b) Worker Handoff

## Executive Summary

- **Status**: **COMPLETE** — All Iteration 1 blocking findings (**Reviewer 2 #1–#3 + Minor #4**, **Challenger 1 B1–B6 + Polish #1–#8**, **Challenger 2 Advisories #1–#3**, and **Reviewer 1 Note #1**) have been resolved cleanly across the **7 allowed repository files ONLY** (`mc_extended.rs`, `closed_form_and_rates.rs`, `correlation_and_credit.rs`, `tree_pricing.rs`, `volatility_models.rs`, `liquidity.rs`, `benches/README.md`).
- **Write-Boundary Integrity**: **ZERO** edits under `finstack-quant/models/src/`, `finstack-quant/models/tests/`, `Cargo.toml`, `models/README.md`, `mc_hot_paths.rs`, `mc_scaling.rs`, `fourier_pricing.rs`, `migration_matrix.rs`, `pde_solvers.rs`, or `benches/support/*`.
- **172 / 172 Benchmark IDs Preserved Verbatim**: Exact 1:1 ID parity with Iteration 1 (**64 pre-existing** + **108 new** = **172**).
- **Post-Final-Edit Verification**: `mise run rust-fmt`, `mise run rust-lint-crate -- finstack-quant-models` (0 warnings), `scripts/check_lint_suppressions.py` (0 findings), `scripts/check_loc.py` (all 2,657 Rust files <= 2,000 LOC), `mise run rust-test-crate -- finstack-quant-models` (`2115 passed, 24 skipped`), and all **11 / 11** benchmark targets `--test` (**172 / 172 `Success`**, 0 warnings).
- **Serial `pre-opt` Baseline Refresh**: Strictly serial (one target at a time, zero concurrency) `--save-baseline pre-opt` refresh completed on all **6 modified targets** (`02:34:12Z` → `02:39:22Z`), while the 5 untouched targets retain their verified Iteration 1 `pre-opt` baselines. All **172 / 172** `target/criterion/**/pre-opt/estimates.json` files exist on disk with **0 anomalies** and EVERY target's `pre-opt` mtime strictly after its `.rs` mtime.

---

## 1. Point-by-Point Remediation Resolution Table

| Finding ID | Source | Severity | File & Exact Lines | Resolution Applied |
|---|---|---|---|---|
| **B1** | Challenger 1 + Challenger 2 Adv #2 | CRITICAL | `finstack-quant/models/benches/mc_extended.rs:791-835, 875-958` | Moved `RoughBergomiEuler::new()` + `disc.prepare(&process, &grid)` (`:792-793`) and `CheyetteRoughEuler::new()` + `disc.prepare(proc, &grid)` (`:876-877`) inside `run_paths` / `run_paths_for` once per 500-path batch so M1 Feature #10's `prepare()`/`step_at()` optimization is exercised; added `payoff.reset()` before every `simulate_path_fractional` call (`:822, :906`); added zero-base-vol (`sigma_base = 0.0`) controls on `cheyette_rough` asserting `r(1.0) == phi(1.0) == 0.03` (`< 1e-12`, `:944-949`) and exact Euler drift integration from `x0 = 0.01` (`< 1e-12`, `:950-956`). |
| **B2** | Challenger 1 | CRITICAL | `finstack-quant/models/benches/correlation_and_credit.rs:681-697` | Added three non-short-circuiting solvent deterministic controls (`asset_value = 140.0, accreted_notional = 100.0, coupon_due = 8.0, asset_vol = 0.0`) that traverse `nested_equity_mc`: `r = +0.05 -> true` (`:682-686`), `r = -0.05 -> false` (`:687-691`), `r = 0.0 -> false` exact tie (`:692-696`). |
| **B3** | Challenger 1 | CRITICAL | `finstack-quant/models/benches/tree_pricing.rs:620-694` | Computed `p_no_coupons = tree.price_with_node_coupons(50.0, &valuator, &[])` (`:620-622`) and asserted strict wrong-way covariance sign `p1 < p_no_coupons - 1e-6` (`:633-636`); added 12-step zero-vol interior-coupon equivalence check verifying `folded_det` matches `direct_det` within `1e-8` (`:640-694`). |
| **B4** | Challenger 1 | CRITICAL | `finstack-quant/models/benches/closed_form_and_rates.rs:62-81, 281-303, 495-507, 542-553, 677-729, 926-947` | Added independent `independent_bs` using core `norm_cdf` (`:62-81`, never calls `bs_price`). `bs_price_many_256`: checks all 128 call & 128 put strikes vs `independent_bs` `< 1e-10` plus ATM strictly positive time value `> 5.0` (`:281-303`). `black76_64`: checks ATM call & put vs `df * F * (2 * norm_cdf(0.5 * vol * sqrt(t)) - 1)` `< 1e-10` (`> 5.0`, `:495-507`). `bachelier_64`: checks ATM call & put vs `vol_n * sqrt(t / (2*PI))` `< 1e-12` (`> 1e-3`, `:542-553`). `bond_option_64`: independently checks `hw_bond_vol` `< 1e-13` and ATM bond call & put vs `p0_mat * (2 * norm_cdf(0.5 * vol_ind) - 1)` `< 1e-12` (`> 1e-4`, `:926-947`). `barrier_64`: strengthened all 32 pairs to strict `pair[0] > 0.0 && pair[1] > 0.0` (`:677-686`) plus independent Reiner-Rubinstein reflection checks for Down-and-In/Out call (`H=80`) and Up-and-In/Out put (`H=125`) `< 1e-10` (`:705-729`). |
| **B5** | Challenger 1 | HIGH | `finstack-quant/models/benches/mc_extended.rs:546-578, 644-674, 730-748`; `finstack-quant/models/benches/volatility_models.rs:726-764` | `autocallable_12q`: added zero-vol (`sigma = 0.0`) control verifying exact autocall at quarter 7 (`t = 1.75`) plus 7 quarterly discounted coupons and `payment_df_ratios` to `< 1e-10` (`:546-578`). `cliquet_12m`: added `first.stderr > 0.0` plus zero-vol control verifying exact `100 * 12 * (exp(0.03/12) - 1) * df` to `< 1e-10` (`:644-674`). `range_accrual_252`: added `first.stderr > 0.0` plus exact closed-form GBM `norm_cdf` expectation checked via `check_against_reference(..., 1e-8)` (`:730-748`). `fx_delta_surface/eval_batch_64`: verified exact 1Y pillar vol recovery (`25P, 25C, 10P, 10C`) via `get_fx_delta_vol` against `get_fx_delta_pillar_vols` to `< 1e-12` (`:726-764`). |
| **B6** | Challenger 1 | MEDIUM | `finstack-quant/models/benches/closed_form_and_rates.rs:564-608` | Changed `asian_geom_252` throughput from `Throughput::Elements(252)` to `Throughput::Elements(1)` (`:565`, confirmed `{"Elements": 1}` in `benchmark.json`); verified `geometric_asian_price(&market, 1) == bs_price(&market)` `< 1e-12` and 252-fixing value matches independent Kemna-Vorst adjusted-BS formula `< 1e-10` (`:582-607`). |
| **Rev 2 #1** | Reviewer 2 | BLOCKING | `finstack-quant/models/benches/mc_extended.rs:139-154, 1188, 1234, 1267` | Extracted `fn bs_greeks_ref() -> BsGreeks` (`:139-154`) and moved calls inside each of the three `|b|` closures (`lrm_delta_vega` `:1188`, `finite_diff_delta_crn` `:1234`, `finite_diff_gamma_crn` `:1267`) so `--filter` skips unrelated reference computation. |
| **Rev 2 #2** | Reviewer 2 + Challenger 2 Adv #3 | BLOCKING | `finstack-quant/models/benches/closed_form_and_rates.rs:1160-1164, 1239-1243` | Wrapped inputs in `black_box`: `black_box(&pricer).price(|| TarnPayoff::new(Arc::clone(black_box(&coeffs))))` (`:1161-1162`) and `black_box(&pricer).price(CallableNotePayoff::new)` (`:1240-1241`). |
| **Rev 2 #3** | Reviewer 2 + Challenger 1 Polish #6 + Challenger 2 Adv #1 | BLOCKING | `finstack-quant/models/benches/mc_extended.rs:1476-1492, 1521-1524` | Removed timed `assert!(out[n - 1].is_finite())` from inside `b.iter`, changed `black_box(&out)` to `black_box(out.as_slice())` (`:1523`), and added dirty-buffer (`vec![999.0; n]`) bitwise overwrite determinism check in untimed preflight (`:1476-1492`). |
| **Rev 2 #4** | Reviewer 2 | MINOR | `finstack-quant/models/benches/correlation_and_credit.rs:78-84, 91, 124, 157, 190` | Extracted `fn copula_pds_fixture() -> (Vec<f64>, f64, f64)` (`:78-84`) and moved calls inside each of the 4 selected `|b|` closures (`:91, :124, :157, :190`). |
| **Polish #1** | Challenger 1 | POLISH | `finstack-quant/models/benches/volatility_models.rs:519-529` | Compared PDE-calibrated `local_vol_calibration/2x5` interior nodes (`t_mid ∈ {0.25, 0.75}`, `K ∈ {92.5, 100.0, 107.5}`) against analytical `SKEWED_SSVI.local_vol` within `0.03`. |
| **Polish #2** | Challenger 1 | POLISH | `finstack-quant/models/benches/volatility_models.rs:621` | Added `cov.evaluated > 0` inside `.all(...)` check in `vol_surface_arbitrage/10x25`. |
| **Polish #3** | Challenger 1 | POLISH | `finstack-quant/models/benches/correlation_and_credit.rs:114-118, 147-151, 180-184, 213-217` | Added strict factor-monotonicity check (`cond_pd(th, low_z) > cond_pd(th, high_z)`) across all 4 copulas (`gaussian_125`, `student_t_125`, `rfl_125`, `multi_factor_125`). |
| **Polish #4** | Challenger 1 | POLISH | `finstack-quant/models/benches/closed_form_and_rates.rs:346-364` | Extended `bs_greeks_many_256` bitwise repeat checks to both `cg` and `pg` across all 6 `BsGreeks` fields (`delta, gamma, vega, theta, rho_r, rho_q`). |
| **Polish #5** | Challenger 1 | POLISH | `finstack-quant/models/benches/closed_form_and_rates.rs:766, 800-813` | Added `bs_p_max` floating-strike lookback put check and strict `>` over vanilla across all 4 lookback payoffs in `lookback_64`. |
| **Polish #7** | Challenger 1 | POLISH | `finstack-quant/models/benches/liquidity.rs:137-146` | Added zero-risk-aversion (`risk_aversion = 0.0`) TWAP analytical check (`quantities[i] == 250_000.0 / n as f64` within `1e-9`) in `almgren_chriss_trajectory/{20_steps,252_steps}`. |
| **Polish #8** | Challenger 1 | POLISH | `finstack-quant/models/benches/tree_pricing.rs:92-109, 507-514` | Added `SurvivalOnlyValuator` (`:92-109`) and verified calibrated 5Y survival probability reproduction (`< 1e-8`) in `rates_credit_2f_tree/calibrate_50` (`:507-514`). |
| **Rev 1 Note #1** | Reviewer 1 | POLISH | `finstack-quant/models/benches/README.md:143` | Noted `(PDE-calibrated nonzero-carry SSVI, sample size 20)` on `local_vol_calibration/2x5` while keeping all 172 IDs 100% accurate. |

---

## 2. Write-Boundary Verification (Verbatim `git diff --stat` & `git status --short`)

```text
 finstack-quant/models/Cargo.toml                  |  24 +++
 finstack-quant/models/README.md                   |   5 +-
 finstack-quant/models/benches/README.md           | 164 +++++++++++-----
 finstack-quant/models/benches/fourier_pricing.rs  | 226 +++++++++++++++++++++-
 finstack-quant/models/benches/liquidity.rs        | 134 ++++++++++++-
 finstack-quant/models/benches/migration_matrix.rs | 123 +++++++++++-
 6 files changed, 608 insertions(+), 68 deletions(-)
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

Confirmed: **0 modified or created files under `finstack-quant/models/src/` or `finstack-quant/models/tests/`**, and Iteration 2 touched ONLY the 7 allowed files (`Cargo.toml`, `models/README.md`, `fourier_pricing.rs`, `migration_matrix.rs`, `pde_solvers.rs`, `mc_hot_paths.rs`, `mc_scaling.rs`, and `benches/support/*` were NOT modified in Iteration 2).

---

## 3. Post-Final-Edit Verification Commands & Verbatim Results

All checks executed from `/home/antigravity/jeickmeier/finstack-quant` strictly AFTER the final source edit (`2026-12-07T02:26:31Z`) and formatting (`2026-12-07T02:30:33Z`) using canonical `mise run` tasks (zero direct `cargo test` / `cargo clippy`):

| Check | Exact Command | Verbatim Result |
|---|---|---|
| Format | `mise run rust-fmt` | Exit 0 (`[rust-fmt] $ cargo fmt --all`) |
| Crate Lint | `mise run rust-lint-crate -- finstack-quant-models` | Exit 0 (`[rust-lint-crate] $ status=0`, ``Finished `dev` profile [optimized + debuginfo] target(s) in 0.35s``, 0 warnings) |
| Lint Suppressions | `uv run --no-sync python scripts/check_lint_suppressions.py` | Exit 0 (`No forbidden lint suppressions or test-file names in production Rust.`) |
| File LOC Limit | `uv run --no-sync python scripts/check_loc.py` | Exit 0 (`All 2657 Rust source files are within the 2000-line limit.`) |
| Crate Tests | `mise run rust-test-crate -- finstack-quant-models` | Exit 0 (`Summary [  49.783s] 2115 tests run: 2115 passed, 24 skipped`) |
| Bench `--test` (`mc_hot_paths`) | `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --test` | Exit 0 (13 / 13 `Success`, 0 warnings) |
| Bench `--test` (`mc_scaling`) | `mise run rust-bench-crate -- finstack-quant-models mc_scaling --test` | Exit 0 (38 / 38 `Success`, 0 warnings) |
| Bench `--test` (`fourier_pricing`) | `mise run rust-bench-crate -- finstack-quant-models fourier_pricing --test` | Exit 0 (13 / 13 `Success`, 0 warnings) |
| Bench `--test` (`migration_matrix`) | `mise run rust-bench-crate -- finstack-quant-models migration_matrix --test` | Exit 0 (8 / 8 `Success`, 0 warnings) |
| Bench `--test` (`liquidity`) | `mise run rust-bench-crate -- finstack-quant-models liquidity --test` | Exit 0 (5 / 5 `Success`, 0 warnings) |
| Bench `--test` (`pde_solvers`) | `mise run rust-bench-crate -- finstack-quant-models pde_solvers --test` | Exit 0 (8 / 8 `Success`, 0 warnings) |
| Bench `--test` (`tree_pricing`) | `mise run rust-bench-crate -- finstack-quant-models tree_pricing --test` | Exit 0 (13 / 13 `Success`, 0 warnings) |
| Bench `--test` (`volatility_models`) | `mise run rust-bench-crate -- finstack-quant-models volatility_models --test` | Exit 0 (17 / 17 `Success`, 0 warnings) |
| Bench `--test` (`closed_form_and_rates`) | `mise run rust-bench-crate -- finstack-quant-models closed_form_and_rates --test` | Exit 0 (16 / 16 `Success`, 0 warnings) |
| Bench `--test` (`correlation_and_credit`) | `mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --test` | Exit 0 (17 / 17 `Success`, 0 warnings) |
| Bench `--test` (`mc_extended`) | `mise run rust-bench-crate -- finstack-quant-models mc_extended --test` | Exit 0 (24 / 24 `Success`, 0 warnings) |
| **Total `--test`** | All 11 targets | **172 / 172 `Success`**, **0 warnings** |

### Strictly Serial `pre-opt` Baseline Refresh (6 Modified Targets, Zero Concurrency)

Command:
```sh
for b in liquidity tree_pricing volatility_models closed_form_and_rates correlation_and_credit mc_extended; do
  mise run rust-bench-crate -- finstack-quant-models "$b" --save-baseline pre-opt || exit 1
done
```

| Target | `.rs` mtime (UTC) | `pre-opt` Capture Window (UTC) | Cases | `pre-opt` Strictly After `.rs`? |
|---|---|---|---:|---|
| `mc_hot_paths` *(untouched)* | `2026-12-07T00:13:11Z` | `01:55:19Z` .. `01:56:27Z` | 13 | YES |
| `mc_scaling` *(untouched)* | `2026-12-07T00:13:11Z` | `01:56:30Z` .. `01:58:26Z` | 38 | YES |
| `fourier_pricing` *(untouched)* | `2026-12-07T01:06:09Z` | `01:47:33Z` .. `01:48:57Z` | 13 | YES |
| `migration_matrix` *(untouched)* | `2026-12-07T01:06:09Z` | `01:49:00Z` .. `01:49:17Z` | 8 | YES |
| `pde_solvers` *(untouched)* | `2026-12-07T01:06:09Z` | `01:49:33Z` .. `01:49:55Z` | 8 | YES |
| `liquidity` *(refreshed)* | `2026-12-07T02:20:49Z` | `02:34:15Z` .. `02:34:25Z` | 5 | YES |
| `tree_pricing` *(refreshed)* | `2026-12-07T02:20:45Z` | `02:34:29Z` .. `02:35:03Z` | 13 | YES |
| `volatility_models` *(refreshed)* | `2026-12-07T02:20:47Z` | `02:35:06Z` .. `02:36:05Z` | 17 | YES |
| `closed_form_and_rates` *(refreshed)* | `2026-12-07T02:26:31Z` | `02:36:08Z` .. `02:36:48Z` | 16 | YES |
| `correlation_and_credit` *(refreshed)* | `2026-12-07T02:20:32Z` | `02:36:51Z` .. `02:37:36Z` | 17 | YES |
| `mc_extended` *(refreshed)* | `2026-12-07T02:21:15Z` | `02:37:43Z` .. `02:39:22Z` | 24 | YES |
| **Total** | — | — | **172** | **11 / 11 YES (0 anomalies)** |

---

## 4. Complete Updated `pre-opt` Baseline Table (All 11 Targets, All 172 Benchmark IDs)

Every value below is read directly from `target/criterion/**/pre-opt/estimates.json` on disk (`median.point_estimate` and `[median.confidence_interval.lower_bound, upper_bound]`).

### `mc_hot_paths` (13 cases: 13 preserved, 0 new — Untouched (Iter 1 verified))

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

### `mc_scaling` (38 cases: 38 preserved, 0 new — Untouched (Iter 1 verified))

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

### `fourier_pricing` (13 cases: 7 preserved, 6 new — Untouched (Iter 1 verified))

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

### `migration_matrix` (8 cases: 4 preserved, 4 new — Untouched (Iter 1 verified))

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

### `liquidity` (5 cases: 2 preserved, 3 new — Refreshed in Iter 2)

| Benchmark ID | Status | Iter 2 Median (`pre-opt`) | Iter 2 95% CI | Iter 1 Median |
|---|---|---|---|---|
| `almgren_chriss_trajectory/20_steps` | New | 2.05 µs | [2.05 µs, 2.08 µs] | 2.09 µs |
| `almgren_chriss_trajectory/252_steps` | New | 25.56 µs | [25.46 µs, 25.80 µs] | 26.10 µs |
| `models_liquidity_estimators/amihud_illiquidity_16384` | Preserved | 213.68 µs | [209.04 µs, 217.71 µs] | 172.80 µs |
| `models_liquidity_estimators/kyle_lambda_16384` | New | 207.19 µs | [206.55 µs, 209.31 µs] | 173.28 µs |
| `models_liquidity_estimators/roll_effective_spread_16384` | Preserved | 61.76 µs | [61.51 µs, 62.29 µs] | 61.34 µs |

### `pde_solvers` (8 cases: 0 preserved, 8 new — Untouched (Iter 1 verified))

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

### `tree_pricing` (13 cases: 0 preserved, 13 new — Refreshed in Iter 2)

| Benchmark ID | Status | Iter 2 Median (`pre-opt`) | Iter 2 95% CI | Iter 1 Median |
|---|---|---|---|---|
| `binomial_american_put/1000` | New | 8.34 ms | [8.21 ms, 8.62 ms] | 8.21 ms |
| `binomial_american_put/200` | New | 329.73 µs | [327.96 µs, 331.68 µs] | 333.33 µs |
| `binomial_american_put/500` | New | 1.97 ms | [1.95 ms, 2.02 ms] | 1.97 ms |
| `hw1f_trinomial_calibrate_and_price/100` | New | 1.12 ms | [1.09 ms, 1.18 ms] | 1.10 ms |
| `hw1f_trinomial_calibrate_and_price/50` | New | 289.84 µs | [287.34 µs, 295.88 µs] | 298.45 µs |
| `rates_credit_2f_tree/calibrate_50` | New | 383.10 µs | [381.26 µs, 386.44 µs] | 424.14 µs |
| `rates_credit_2f_tree/price_100` | New | 13.18 ms | [13.13 ms, 13.44 ms] | 14.34 ms |
| `rates_credit_2f_tree/price_50` | New | 1.70 ms | [1.70 ms, 1.71 ms] | 1.85 ms |
| `rates_credit_2f_tree/price_50_node_coupons` | New | 2.55 ms | [2.54 ms, 2.58 ms] | 2.53 ms |
| `rates_credit_2f_tree/sample_paths_2048x50` | New | 5.69 ms | [5.67 ms, 5.74 ms] | 6.23 ms |
| `short_rate_tree/bdt_100` | New | 2.73 ms | [2.71 ms, 2.76 ms] | 2.79 ms |
| `short_rate_tree/bk_100` | New | 4.22 ms | [4.14 ms, 4.32 ms] | 4.03 ms |
| `short_rate_tree/ho_lee_100` | New | 901.37 µs | [891.33 µs, 909.37 µs] | 912.67 µs |

### `volatility_models` (17 cases: 0 preserved, 17 new — Refreshed in Iter 2)

| Benchmark ID | Status | Iter 2 Median (`pre-opt`) | Iter 2 95% CI | Iter 1 Median |
|---|---|---|---|---|
| `fx_delta_surface/eval_batch_64` | New | 140.38 µs | [139.11 µs, 144.05 µs] | 138.67 µs |
| `fx_delta_surface/materialize_8x5` | New | 18.90 µs | [18.18 µs, 19.09 µs] | 19.47 µs |
| `implied_vol_batch/bachelier_64` | New | 130.38 µs | [129.80 µs, 130.52 µs] | 129.52 µs |
| `implied_vol_batch/black_64` | New | 141.86 µs | [141.56 µs, 142.26 µs] | 142.50 µs |
| `local_vol_calibration/2x5` | New | 118.24 ms | [115.88 ms, 120.76 ms] | 119.69 ms |
| `local_vol_extract/10x25` | New | 89.37 µs | [89.34 µs, 89.51 µs] | 91.80 µs |
| `rough_heston_fourier/atm_1y` | New | 407.32 ms | [406.70 ms, 407.87 ms] | 412.95 ms |
| `sabr_calibration/15_strikes` | New | 291.22 µs | [289.38 µs, 292.95 µs] | 291.38 µs |
| `sabr_calibration/7_strikes` | New | 162.95 µs | [161.41 µs, 166.01 µs] | 171.43 µs |
| `sabr_smile_eval/16` | New | 2.70 µs | [2.69 µs, 2.71 µs] | 2.72 µs |
| `sabr_smile_eval/256` | New | 40.88 µs | [40.82 µs, 41.03 µs] | 43.36 µs |
| `sabr_smile_eval/64` | New | 10.56 µs | [10.54 µs, 10.58 µs] | 10.59 µs |
| `svi_calibration/11_strikes` | New | 125.56 µs | [123.28 µs, 127.43 µs] | 122.73 µs |
| `svi_calibration/25_strikes` | New | 218.12 µs | [217.39 µs, 218.83 µs] | 222.18 µs |
| `variance_replication/256_strikes` | New | 59.04 µs | [58.76 µs, 59.48 µs] | 58.50 µs |
| `variance_replication/64_strikes` | New | 28.44 µs | [28.24 µs, 28.69 µs] | 27.97 µs |
| `vol_surface_arbitrage/10x25` | New | 153.80 µs | [153.22 µs, 155.05 µs] | 158.09 µs |

### `closed_form_and_rates` (16 cases: 0 preserved, 16 new — Refreshed in Iter 2)

| Benchmark ID | Status | Iter 2 Median (`pre-opt`) | Iter 2 95% CI | Iter 1 Median |
|---|---|---|---|---|
| `closed_form_batch/bachelier_64` | New | 4.01 µs | [4.00 µs, 4.10 µs] | 4.01 µs |
| `closed_form_batch/black76_64` | New | 6.45 µs | [6.36 µs, 6.54 µs] | 6.23 µs |
| `closed_form_batch/bs_greeks_many_256` | New | 44.61 µs | [44.44 µs, 45.75 µs] | 44.37 µs |
| `closed_form_batch/bs_implied_vol_64` | New | 141.10 µs | [140.56 µs, 141.46 µs] | 142.46 µs |
| `closed_form_batch/bs_price_many_256` | New | 42.55 µs | [42.39 µs, 42.88 µs] | 42.33 µs |
| `closed_form_exotics/asian_geom_252` | New | 95.80 ns | [94.29 ns, 96.77 ns] | 95.90 ns |
| `closed_form_exotics/asian_tw_252` | New | 14.88 µs | [14.85 µs, 14.93 µs] | 14.09 µs |
| `closed_form_exotics/barrier_64` | New | 31.72 µs | [31.39 µs, 31.89 µs] | 32.86 µs |
| `closed_form_exotics/lookback_64` | New | 12.95 µs | [12.91 µs, 12.98 µs] | 12.90 µs |
| `closed_form_exotics/quanto_64` | New | 5.65 µs | [5.62 µs, 5.67 µs] | 5.66 µs |
| `rates_dtsm/diebold_li_fit_250x10` | New | 84.33 µs | [83.94 µs, 84.76 µs] | 84.84 µs |
| `rates_dtsm/pca_fit_250x10` | New | 28.93 µs | [28.32 µs, 29.93 µs] | 29.30 µs |
| `rates_hull_white_analytic/bond_option_64` | New | 5.65 µs | [5.64 µs, 5.66 µs] | 5.72 µs |
| `rates_hull_white_analytic/cap_floor_20y_80q` | New | 118.21 µs | [117.74 µs, 118.58 µs] | 118.00 µs |
| `rates_hw1f_engines/lsmc_callable_2048_12q` | New | 53.07 ms | [52.86 ms, 53.38 ms] | 53.55 ms |
| `rates_hw1f_engines/mc_tarn_2048_20q` | New | 19.11 ms | [19.04 ms, 19.21 ms] | 18.98 ms |

### `correlation_and_credit` (17 cases: 0 preserved, 17 new — Refreshed in Iter 2)

| Benchmark ID | Status | Iter 2 Median (`pre-opt`) | Iter 2 95% CI | Iter 1 Median |
|---|---|---|---|---|
| `copula_conditional_pd/gaussian_125` | New | 97.65 µs | [97.15 µs, 98.70 µs] | 98.36 µs |
| `copula_conditional_pd/multi_factor_125` | New | 659.12 µs | [654.32 µs, 668.45 µs] | 655.14 µs |
| `copula_conditional_pd/rfl_125` | New | 2.53 ms | [2.52 ms, 2.61 ms] | 2.54 ms |
| `copula_conditional_pd/student_t_125` | New | 2.18 ms | [2.16 ms, 2.19 ms] | 2.12 ms |
| `credit_pool/copula_based_60m` | New | 312.82 µs | [309.15 µs, 317.24 µs] | 310.66 µs |
| `credit_pool/per_name_100_60m` | New | 748.34 µs | [732.52 µs, 786.38 µs] | 732.75 µs |
| `credit_pool/richard_roll_prepay_60m` | New | 458.94 µs | [446.23 µs, 486.18 µs] | 442.66 µs |
| `credit_toggle_lgd_waterfall/nested_mc_toggle_1000` | New | 1.02 ms | [1.01 ms, 1.02 ms] | 1.01 ms |
| `credit_toggle_lgd_waterfall/recovery_waterfall_50` | New | 11.59 µs | [11.58 µs, 11.67 µs] | 11.84 µs |
| `credit_toggle_lgd_waterfall/workout_lgd_100` | New | 4.13 µs | [4.12 µs, 4.14 µs] | 4.14 µs |
| `merton_credit/calibrate_from_equity_64` | New | 22.91 µs | [22.59 µs, 23.51 µs] | 22.72 µs |
| `merton_credit/default_prob_term_20` | New | 2.62 µs | [2.60 µs, 2.65 µs] | 2.60 µs |
| `merton_credit/simulate_2000x52` | New | 2.97 ms | [2.94 ms, 3.02 ms] | 3.09 ms |
| `portfolio_loss_mc/125x5000_corr_recovery_parallel` | New | 44.38 ms | [43.84 ms, 44.98 ms] | 47.26 ms |
| `portfolio_loss_mc/125x5000_gaussian_parallel` | New | 22.87 ms | [22.59 ms, 23.26 ms] | 23.37 ms |
| `portfolio_loss_mc/125x5000_gaussian_serial` | New | 45.29 ms | [44.49 ms, 45.85 ms] | 43.72 ms |
| `portfolio_loss_mc/125x5000_student_t_parallel` | New | 39.00 ms | [38.59 ms, 39.37 ms] | 39.01 ms |

### `mc_extended` (24 cases: 0 preserved, 24 new — Refreshed in Iter 2)

| Benchmark ID | Status | Iter 2 Median (`pre-opt`) | Iter 2 95% CI | Iter 1 Median |
|---|---|---|---|---|
| `mc_cholesky_fbm/128` | New | 12.02 µs | [11.97 µs, 12.53 µs] | 12.47 µs |
| `mc_cholesky_fbm/64` | New | 2.91 µs | [2.88 µs, 2.93 µs] | 2.88 µs |
| `mc_greeks/finite_diff_delta_crn` | New | 36.85 ms | [36.76 ms, 37.20 ms] | 36.74 ms |
| `mc_greeks/finite_diff_gamma_crn` | New | 54.63 ms | [54.53 ms, 54.97 ms] | 56.57 ms |
| `mc_greeks/lrm_delta_vega` | New | 70.88 ms | [70.47 ms, 71.21 ms] | 71.01 ms |
| `mc_parallel_scaling/gbm_40000_parallel` | New | 76.14 ms | [75.63 ms, 78.59 ms] | 77.99 ms |
| `mc_parallel_scaling/gbm_40000_serial` | New | 154.21 ms | [151.17 ms, 155.54 ms] | 147.97 ms |
| `mc_parallel_scaling/heston_20000_parallel` | New | 135.72 ms | [135.02 ms, 137.11 ms] | 137.58 ms |
| `mc_parallel_scaling/heston_20000_serial` | New | 264.05 ms | [263.60 ms, 266.36 ms] | 268.68 ms |
| `mc_payoffs/asian_arith` | New | 20.54 ms | [20.49 ms, 20.62 ms] | 20.83 ms |
| `mc_payoffs/autocallable_12q` | New | 16.84 ms | [16.76 ms, 16.92 ms] | 17.15 ms |
| `mc_payoffs/barrier_cont` | New | 28.19 ms | [28.07 ms, 28.38 ms] | 28.22 ms |
| `mc_payoffs/cliquet_12m` | New | 20.82 ms | [19.65 ms, 22.18 ms] | 19.79 ms |
| `mc_payoffs/lookback_cont` | New | 32.77 ms | [32.70 ms, 33.01 ms] | 32.70 ms |
| `mc_payoffs/range_accrual_252` | New | 37.83 ms | [37.71 ms, 38.46 ms] | 38.59 ms |
| `mc_processes/cheyette_rough` | New | 11.93 ms | [11.89 ms, 12.03 ms] | 12.08 ms |
| `mc_processes/cir_qe` | New | 38.12 ms | [37.95 ms, 38.27 ms] | 37.88 ms |
| `mc_processes/credit_line` | New | 47.11 ms | [46.99 ms, 47.29 ms] | 47.08 ms |
| `mc_processes/local_vol` | New | 27.73 ms | [27.45 ms, 27.88 ms] | 27.20 ms |
| `mc_processes/rough_bergomi` | New | 12.14 ms | [12.11 ms, 12.17 ms] | 12.27 ms |
| `mc_processes/schwartz_smith` | New | 49.65 ms | [48.27 ms, 50.62 ms] | 48.87 ms |
| `mc_simulate_paths/gbm_5000x100` | New | 21.04 ms | [20.72 ms, 22.45 ms] | 21.16 ms |
| `mc_simulate_paths/heston_2000x52` | New | 14.66 ms | [14.51 ms, 15.16 ms] | 15.01 ms |
| `mc_simulate_paths/path_capture_500_of_5000` | New | 21.28 ms | [20.47 ms, 21.96 ms] | 20.73 ms |
