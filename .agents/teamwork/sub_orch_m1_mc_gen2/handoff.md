# Milestone M1 Final Handoff — Monte Carlo & Linear Algebra Optimization (`sub_orch_m1_mc_gen2`)

- **Sub-Orchestrator**: `sub_orch_m1_mc_gen2` (`150348c5ee6d22d1f95237607ef88f98`)
- **Parent Orchestrator**: `82430e8d30335f2772ecb0fb0d62640f`
- **Completed At (UTC)**: `2026-12-07T07:48Z`
- **Final Gate Verdict**: **`PASS` (5/5 UNANIMOUS on Iteration 2)**
- **Scope**: Features #9–#13 (`finstack-quant/models/src/monte_carlo/**` ONLY)
- **Final Source Edit Timestamp (UTC)**: `2026-12-07T07:08:00.700186Z` (`finstack-quant/models/src/monte_carlo/pricer/lsq.rs`)
- **Cumulative Subagent Spawns (Gen 2)**: `12` (`2` Workers + `10` Verifiers across 2 iterations; all subagents terminated cleanly upon handoff)

---

## 1. Gate History & Verification Matrix

| Iteration | Step b Worker | Forensic Auditor (Binary Veto) | Reviewer 1 (Primary) | Reviewer 2 (Secondary) | Challenger 1 (Numerical) | Challenger 2 (Perf/Bench) | Gate Verdict |
|---|---|---|---|---|---|---|---|
| **1** | `m1_gen2_iter1_worker` (`c4bf5ca9`) | **`CLEAN`** (`6e0b91c0`) | **`APPROVE`** (`aa1313e7`) | **`REQUEST_CHANGES`** (`6f0deba6`) | **`REJECT`** (`e9e685fc`) | **`REJECT`** (`ea9cd4ce`) | **FAIL (2/5)** — 0 integrity/perf issues (`1.704×` geomean); 4 surgical edge-case defects caught |
| **2** | `m1_gen2_iter2_worker` (`1373aaa3`) | **`CLEAN`** (`040b8525`) | **`APPROVE`** (`fbbab6a9`) | **`APPROVE`** (`d2faa25c`) | **`APPROVE`** (`de83587d`) | **`APPROVE`** (`b4fa60b0`) | **`PASS` (5/5 UNANIMOUS)** |

### Iteration 1 → Iteration 2 Defect Resolution Summary
All 4 edge-case defects caught by the Iteration 1 Verification Wave were cleanly remediated and independently verified closed in Iteration 2 (plus 1 polish item and 6 dedicated new regression tests):
1. **`pricer/lsmc/engine.rs` (`BasisFunctions::num_basis() == 0` panic)**: Guarded `if k == 0` outside the inner exercise loop before `design.chunks_exact(k)` so zero-basis implementations evaluate `continuation = 0.0` cleanly without panicking (`lsmc_zero_basis_functions_exercises_immediately_without_panicking`).
2. **`discretization/exact.rs` + `process/gbm.rs` + `traits.rs` (Cross-process cache staleness in `ExactMultiGbm` & `ExactGbm`)**: Added shared monotonic `NEXT_GBM_PROCESS_ID: AtomicU64` across `GbmProcess` (refreshing in `with_drift_schedule`) and `MultiGbmProcess`, backward-compatible defaulted Rust-only `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }`, process-ID guards on `ExactMultiGbm::{prepare, step_at, work_size}` (skipping caching on `None`) and `ExactGbm::{prepare, step_at}` (`ExactGbm::step` untouched), plus comprehensive swap/cross-type/empty-grid unit tests (`exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache`, `test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache`).
3. **`discretization/qe_heston.rs` (`with_integrated_variance` stale cache & endpoint bit-identity)**: Cleared `prepared_process_id` and `prepared_steps` in `with_integrated_variance`, aligned `prepare` to `t + dt` matching `step` bit-for-bit on all non-uniform grids, verified all 9 M1 cached discretizations have zero uninvalidated mutators, and added `prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change`.
4. **`pricer/lsq.rs` (Column-order asymmetric overflow & `k == 0` non-finite `y` bypass)**: Added branchless 4-way unrolled IEEE-754 monotonic magnitude bit-max `max_abs_or_nonfinite`, validated `y` finiteness strictly BEFORE `if k == 0`, pre-scanned/pre-scaled `design` and `y` with exact zero-rounding `2^±512` before Householder QR (while keeping per-column scaled Householder as defense-in-depth), and added `chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation`. Bonus: sped up all 8 LSQ+LSMC benchmarks a further `-4.7%` to `-10.4%` beyond Iteration 1.
5. **Optional Polish (`traits.rs`)**: Added `if values.is_empty() { return; }` to `PathState::set_indexed_spots` + unit test `path_state_set_indexed_spots_empty_slice_does_not_allocate_extras`.

---

## 2. Features Delivered (#9–#13)

1. **Feature #9 — LMM Drift & Predictor-Corrector** (`process/lmm.rs`, `discretization/lmm_predictor_corrector.rs`):
   - Overflow/underflow-guarded (`[1e-90, 1e90]` + `NaN`/`Inf`-safe denominator parity) 2-factor/3-factor `O(N·K)` reverse factor-tail drift contraction with exact pairwise fallback (`compute_drift_rates_pairwise`), `0.0 - (...)` signed-zero `+0.0` preservation, fused `aligned_step_regime`, predictor/corrector deduplication keeping `work_size = 3 * n`, and terminal-forward shortcut.
   - **Result**: Collapsed LMM forward scaling from `O(N²)` to **`O(N)`** (doubling ratio `3.73× → 1.98×`, log-log exponent `0.99`), achieving **`10.47×` (`-90.45%`)** at `N = 80` and **`5.29×` (`-81.08%`)** on `lmm_caplet_terminal_measure`.
2. **Feature #10 — Rough Volatility & Fractional Brownian Motion** (`rng/{fbm,volterra}.rs`, `discretization/{rough,mod,rough_heston,rough_bergomi,cheyette_rough}.rs`, `process/{rough_bergomi,cheyette_rough/process}.rs`):
   - Safe deterministic 2×4-lane `dot_product`, packed lower-triangular `CholeskyFbm` / flat `WindowedConditionalFbm`, reversed-lag `RiemannLiouvilleVolterra::far_weight_rev` + `SmallVec<[f64; 512]>`, `RoughHestonHybrid` folded integrand + L1-resident `VolterraKernel::Uniform` 1D Toeplitz kernel (`VolterraKernel::General` non-uniform fallback), and atomic-ID–guarded `prepare`/`step_at` on `RoughBergomiEuler` & `CheyetteRoughEuler`.
   - **Result**: **`4.38×`** on `rough_heston_step/steps/252`, **`2.90×`** on `mc_cholesky_fbm/128`, **`2.57×`** on `scaling_volterra_steps/256`, **`1.23×`** on `rough_bergomi`, **`1.15×`** on `cheyette_rough`.
3. **Feature #11 — Shared SVD LSQ & LSMC Engine** (`pricer/lsq.rs`, `pricer/lsmc/{engine,pricer,tests}.rs`):
   - In-place Chan thin Householder QR + stack-allocated `SMatrix<f64, K, K>` SVD (`K ∈ 1..=6`, dynamic fallback `K > 6`), exact `n.max(k)` singular cutoff, exact `2^±512` cold-path normalization + branchless `max_abs_or_nonfinite`, reusable LSMC workspace, prepared `LsmcGbmStep` + batched 64-normal draws + `step_dfs` LUT + single-pass `design`.
   - **Result**: **`3.39×`** on `lsq_regression/observations/500`, **`3.12×`** on `scaling_lsq_observations/2000`, **`1.68×`** on `lsmc_pricer`, **`1.71×`** on `scaling_lsmc_estimators/5000`.
4. **Feature #12 — `QeHeston`, `QeCir`, `ExactHullWhite1F`** (`discretization/{qe_common,qe_heston,qe_cir,exact_hw1f}.rs`, `process/{heston,ou}.rs`):
   - `QeStepConstants` hoisting `exp_m1`/integrated decay, fused `QeRegime::sample_and_leverage`, atomic-ID / param-bit guarded `prepare`/`step_at` on `QeHeston`, `QeCir` (`CirProcess` & `CirPlusPlusProcess`), and `ExactHullWhite1F` (retaining existing `prepared` field contract alongside `prepared_grid`).
   - **Result**: **`2.27×`** on `hw1f_pricer/paths/20000` (`587.74 ms → 258.59 ms`), **`1.37×`** on `mc_processes/cir_qe`, **`1.14×`–`1.15×`** on Heston QE benchmarks.
5. **Feature #13 — Engine Loop, `PhiloxRng`, `Payoff::value_amount`, Multi-Asset/CreditLine/Schwartz-Smith, Streaming LRM & CRN Greeks**:
   - Backward-compatible defaulted `Payoff::value_amount` bypassing `f64 ↔ Decimal` round-trip strictly on `{0.0} ∪ [1e-12, 1e28]` across all 11 built-in payoffs (bit-verified across ~320k floats), lazy `PhiloxRng` + outlined refill helpers, `fill_shocks` fast-path split, cold-error outlining, process-ID guarded `prepare`/`step_at` on `ExactMultiGbm`/`ExactGbm`/`ExactSchwartzSmith`/`CreditLineDiscretization`, `simulate/runner.rs` `step_at` activation, streaming single-pass LRM preserving exact quantiles & serial≡parallel bit-identity, and single-draw CRN shock/uniform replay.
   - **Result**: **`4.42×`** on `mc_greeks/lrm_delta_vega` (`70.88 ms → 16.03 ms`), **`2.17×`** on `finite_diff_gamma_crn`, **`1.95×`** on `credit_line`, **`1.79×`** on `finite_diff_delta_crn`, **`1.42×`** on `schwartz_smith`, **`1.23×`** on `path_capture`, **`1.21×`** on `gbm_40000_serial`, **`1.18×`** on `multi_gbm_assets/{2,10}`, **`1.10×`** on `european_pricer/10000`.

---

## 3. Independently Verified Post-Final-Edit Validation Summary

All checks verified independently by Iteration 2 Reviewers 1–2, Challengers 1–2, and Forensic Auditor strictly after final source edit (`2026-12-07T07:08:00.700186Z`):

- **Write Boundary**: **`53` modified files strictly inside `finstack-quant/models/src/monte_carlo/**`** (`+5,174 / -1,176` lines). `0` staged files, `0` edits in `tests/**`, `0` edits in `schemas/**` (117 JSONs intact), `0` edits outside `src/monte_carlo/**`, `12/12` M0 files (`Cargo.toml`, `README.md`, `benches/**`) untouched down to microsecond M0 mtimes (`<= 2026-12-07T02:26:31.508353Z`), `0` non-`.md` files in `.agents/teamwork/`.
- **Lint & Hygiene**: `mise run rust-lint-crate -- finstack-quant-models` (**0 warnings**), `check_lint_suppressions.py` (PASS), `check_loc.py` (`2,657/2,657 <= 2,000` LOC, PASS), `check_ui_boundary.py` (PASS), `check_public_api_input_docs.py -p finstack-quant-models` (PASS, clean). Zero `unsafe`, zero forbidden `#[allow]`/`#[expect]`, zero weakened pre-existing tests.
- **Tests**:
  - `mise run rust-test-crate -- finstack-quant-models`: **`2,136 passed, 0 failed, 24 skipped`** (`+21` new unit/regression tests on top of M0's `2,115`, `0` removed).
  - `mise run rust-test-crate -- finstack-quant-models --slow`: **`23 / 23` runnable slow tests PASS** (only pre-existing env-var-gated `export_brownian_bridge_reference` fails when `CCM_MODELS_EXPORT_DIR` is unset).
  - Downstream `finstack-quant-valuations-rates`: `lmm_consumer` **`1/1` PASS** + `lmm_consumer --slow` (`ccm_lmm_consumer_panel`) **`1/1` PASS**.
  - Serial bench `--test` validity preflights: `mc_hot_paths` (`13/13`), `mc_scaling` (`38/38`), `mc_extended` (`24/24`) = **`75 / 75 Success`, `0` warnings**.
- **Frozen `pre-opt` Immutability Proof**:
  - `172/172` directories, `688/688` files, OS kernel `st_ctime_ns == st_mtime_ns` (`0/688` mismatches), `mtime` strictly in `[2026-12-07T01:47:33.749816Z .. 2026-12-07T02:39:22.227863Z]`.
  - `516/516` exact value parity vs `TEST_READY.md`, `0/172` `sample.json` anomalies, canonical sorted 688-file `sha256sum` = **`f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`** (note for M2–M5: standardize on this reproducible canonical `sha256sum` command alongside `st_ctime == st_mtime <= 02:39:22.227863Z`, since M0's `b7ff5287...` omitted its inline delimiter framing).

---

## 4. Complete Verified 75-Case Criterion Before / After Summary (`--baseline pre-opt`, Strictly Serial)

- **Overall Aggregate (75 Cases)**: **`1.707×` geometric mean speedup** (median `1.213×`, min `0.992×`, max `10.472×`), **`72 / 75` improved**, **`3 / 75` flat/noise** (`< +0.85%` with Criterion 95% CIs cleanly spanning `0%`), **`0` regressions**, **`0 / 450` disk JSON mismatches**, **`75 / 75` strictly post-edit** (`07:20:26Z .. 07:24:54Z`, `0` window overlaps).
- **Per-Suite Geometric Mean Speedups**:
  - `mc_hot_paths` (`13` cases): **`1.586×`** (`13/13` faster, `1.08×`–`4.38×`)
  - `mc_scaling` (`38` cases): **`1.980×`** (`36/38` faster, `1.00×`–`10.47×`)
  - `mc_extended` (`24` cases): **`1.404×`** (`23/24` faster, `0.99×`–`4.42×`)
- **Rayon 2-vCPU Parallel Efficiency Preserved**: GBM 40k `1.954×` (`97.7%`), Heston 20k `1.981×` (`99.1%`).

### Key Benchmark Highlights (Full 75-Row Table in `m1_gen2_iter2_worker/handoff.md` Section 5)

| Target | Benchmark ID | `pre-opt` Median | Final M1 `new` Median | Speedup | Δ (%) |
|---|---|---:|---:|---:|---:|
| `mc_scaling` | `scaling_lmm_forwards_fixed_2y_8_steps/80` | 331.55 µs | **31.66 µs** | **10.47×** | **-90.45%** |
| `mc_scaling` | `scaling_lmm_forwards_fixed_2y_8_steps/40` | 88.80 µs | **15.98 µs** | **5.56×** | **-82.01%** |
| `mc_scaling` | `lmm_caplet_terminal_measure/forwards40_estimators2048_steps8` | 187.85 ms | **35.54 ms** | **5.29×** | **-81.08%** |
| `mc_scaling` | `scaling_lmm_controls_fixed_2y_8_steps/factors3_forwards40` | 89.18 µs | **17.27 µs** | **5.16×** | **-80.64%** |
| `mc_extended` | `mc_greeks/lrm_delta_vega` | 70.88 ms | **16.03 ms** | **4.42×** | **-77.39%** |
| `mc_hot_paths` | `rough_heston_step/steps/252` | 104.58 µs | **23.85 µs** | **4.38×** | **-77.19%** |
| `mc_scaling` | `scaling_lmm_controls_fixed_2y_8_steps/loading_knots_forwards20` | 32.85 µs | **7.88 µs** | **4.17×** | **-76.01%** |
| `mc_scaling` | `scaling_rough_heston_steps/200` | 66.48 µs | **19.30 µs** | **3.44×** | **-70.97%** |
| `mc_hot_paths` | `lsq_regression/observations/500` | 23.84 µs | **7.04 µs** | **3.39×** | **-70.50%** |
| `mc_scaling` | `scaling_lsq_observations/500` | 23.41 µs | **7.02 µs** | **3.34×** | **-70.02%** |
| `mc_scaling` | `scaling_lsq_observations/2000` | 78.09 µs | **25.00 µs** | **3.12×** | **-67.99%** |
| `mc_extended` | `mc_cholesky_fbm/128` | 12.02 µs | **4.15 µs** | **2.90×** | **-65.49%** |
| `mc_scaling` | `scaling_volterra_steps/256` | 46.99 µs | **18.29 µs** | **2.57×** | **-61.08%** |
| `mc_hot_paths` | `hw1f_pricer/paths/20000` | 587.74 ms | **258.59 ms** | **2.27×** | **-56.00%** |
| `mc_extended` | `mc_greeks/finite_diff_gamma_crn` | 54.63 ms | **25.23 ms** | **2.17×** | **-53.82%** |
| `mc_extended` | `mc_processes/credit_line` | 47.11 ms | **24.16 ms** | **1.95×** | **-48.71%** |
| `mc_extended` | `mc_greeks/finite_diff_delta_crn` | 36.85 ms | **20.62 ms** | **1.79×** | **-44.05%** |
| `mc_scaling` | `scaling_lsmc_estimators/5000_estimators_10000_physical_paths` | 10.91 ms | **6.38 ms** | **1.71×** | **-41.53%** |
| `mc_hot_paths` | `lsmc_pricer/estimators/5000_physical_paths_10000` | 10.52 ms | **6.27 ms** | **1.68×** | **-40.37%** |
| `mc_extended` | `mc_processes/schwartz_smith` | 49.65 ms | **34.85 ms** | **1.42×** | **-29.80%** |
| `mc_extended` | `mc_processes/cir_qe` | 38.12 ms | **27.84 ms** | **1.37×** | **-26.96%** |
| `mc_extended` | `mc_processes/rough_bergomi` | 12.14 ms | **9.84 ms** | **1.23×** | **-18.99%** |
| `mc_extended` | `mc_simulate_paths/path_capture_500_of_5000` | 21.28 ms | **17.26 ms** | **1.23×** | **-18.91%** |
| `mc_extended` | `mc_parallel_scaling/gbm_40000_serial` | 154.21 ms | **127.12 ms** | **1.21×** | **-17.57%** |
| `mc_scaling` | `scaling_multi_gbm_assets/10` | 80.78 ms | **68.53 ms** | **1.18×** | **-15.16%** |
| `mc_hot_paths` | `heston_qe_pricer/paths/5000` | 327.99 ms | **288.39 ms** | **1.14×** | **-12.07%** |
| `mc_hot_paths` | `european_pricer/paths/10000` | 167.61 ms | **152.35 ms** | **1.10×** | **-9.10%** |

---

## 5. Complete List of 53 Modified Files (Strictly Under `finstack-quant/models/src/monte_carlo/**`)

1. `captured_path_stats.rs`
2. `discretization/cheyette_rough.rs`
3. `discretization/credit_line.rs`
4. `discretization/euler.rs`
5. `discretization/exact.rs`
6. `discretization/exact_hw1f.rs`
7. `discretization/lmm_predictor_corrector.rs`
8. `discretization/mod.rs`
9. `discretization/qe_cir.rs`
10. `discretization/qe_common.rs`
11. `discretization/qe_heston.rs`
12. `discretization/rough.rs`
13. `discretization/rough_bergomi.rs`
14. `discretization/rough_heston.rs`
15. `discretization/schwartz_smith.rs`
16. `engine/mod.rs`
17. `engine/path_capture.rs`
18. `engine/pricing.rs`
19. `engine/simulation.rs`
20. `greeks/finite_diff.rs`
21. `payoff/asian.rs`
22. `payoff/autocallable.rs`
23. `payoff/barrier.rs`
24. `payoff/cliquet.rs`
25. `payoff/lookback.rs`
26. `payoff/mod.rs`
27. `payoff/range_accrual.rs`
28. `payoff/state_check.rs`
29. `payoff/vanilla.rs`
30. `pricer/european.rs`
31. `pricer/lsmc/engine.rs`
32. `pricer/lsmc/pricer.rs`
33. `pricer/lsmc/tests.rs`
34. `pricer/lsq.rs`
35. `pricer/path_dependent/pricer.rs`
36. `pricer/path_dependent/sobol_bridge.rs`
37. `pricer/path_dependent/tests.rs`
38. `process/cheyette_rough/process.rs`
39. `process/cir.rs`
40. `process/credit_line.rs`
41. `process/gbm.rs`
42. `process/heston.rs`
43. `process/lmm.rs`
44. `process/local_vol.rs`
45. `process/ou.rs`
46. `process/rough_bergomi.rs`
47. `process/schwartz_smith.rs`
48. `rng/fbm.rs`
49. `rng/philox.rs`
50. `rng/volterra.rs`
51. `simulate/runner.rs`
52. `simulate/tests/core.rs`
53. `traits.rs`

---

## 6. Advisory Notes for Downstream Milestones (M2–M5)
- **Canonical Frozen `pre-opt` Digest for M2–M5**: In addition to OS kernel `st_ctime_ns == st_mtime_ns <= 2026-12-07T02:39:22.227863Z` and `516/516` `TEST_READY.md` parity, standardize on the reproducible sorted 688-file `sha256sum` digest **`f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`** across all `target/criterion/**/pre-opt/*.json`.
- **Pre-existing non-M1 notes for M5 awareness**:
  - `check_public_api_input_docs.py` passed clean (`exit 0`), while `cargo doc` noted 11 pre-existing `rustdoc` intra-doc link warnings verbatim on `HEAD` (0 introduced by M1).
  - `process/piecewise_gbm.rs::PiecewiseExactGbm` (untouched in M1) predates M1 without a process-parameter guard on `step_at`.
  - M5 final full-suite Criterion run will cleanly recapture `mc_extended` (which had a brief 43s VM noisy-neighbor burst on `range_accrual_252`/`schwartz_smith`/`cheyette_rough` during Iter 2 capture, though all still beat `pre-opt`).

**Milestone M1 is ready to advance immediately to Milestone M2 (PDE & Tree Solvers Optimization).**
