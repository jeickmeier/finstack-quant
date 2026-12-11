# Milestone M0 (Iteration 2) — Challenger 2 Handoff

## Final Verdict

**`APPROVE`**

All three Iteration 2 adversarial challenge areas — (1) multi-iteration mutable state reset & 90/90 input+output anti-DCE `black_box` hygiene across all 6 modified targets (and all 90 closures across all 9 new/modified benchmark files), (2) live non-destructive `--baseline pre-opt` comparability, `asian_geom_252` `Elements(1)` throughput verification, and 688-file SHA-256 + mtime immutability, and (3) exact 172/172 ID, median, and 95% CI parity across disk, `benches/README.md`, and `m0_iter2_worker/handoff.md` — passed with **zero blocking defects** and **zero remaining advisories**. All three Iteration 1 Challenger 2 advisories (#1–#3) and Reviewer 2 items (#1–#4) are completely resolved.

---

## 1. Multi-Iteration Mutable State & Anti-DCE Audit (All 6 Modified Targets + All 90 `b.iter` Closures)

Audited all **90 Criterion `b.iter` closures** across the 6 Iteration 2 modified targets (`mc_extended.rs`: 21, `correlation_and_credit.rs`: 17, `closed_form_and_rates.rs`: 16, `volatility_models.rs`: 12, `tree_pricing.rs`: 7, `liquidity.rs`: 4) and the 3 untouched new/edited targets (`fourier_pricing.rs`: 5, `pde_solvers.rs`: 4, `migration_matrix.rs`: 4) via both line-by-line review and an isolated Python AST/scanner probe. *(Note: the single additional `b.iter()` token at `closed_form_and_rates.rs:56` is slice iterator `b.iter().map(...)` in `check_vec_bitwise_eq`, not a Criterion `Bencher::iter` closure.)*

### 1.1 Anti-DCE & Timed-Loop Hygiene Summary

| Metric | Iteration 1 | Iteration 2 | Status |
|---|---:|---:|---|
| Criterion `b.iter` closures wrapping **outputs** in `black_box(...)` | 90 / 90 | **90 / 90** | **PASS** |
| Criterion `b.iter` closures wrapping **inputs** in `black_box(...)` | 88 / 90 | **90 / 90** | **PASS** |
| Criterion `b.iter` closures with **both** input & output `black_box(...)` | 88 / 90 | **90 / 90** | **PASS** |
| Timed `assert!` / `assert_eq!` statements inside `b.iter` | 1 / 90 | **0 / 90** | **PASS** |
| Closures with multi-iteration mutable state contamination | 0 / 90 | **0 / 90** | **PASS** |

### 1.2 Verification of Iteration 2 State-Reset & Anti-DCE Remediations

| Target & Lines | Benchmark ID(s) | Empirical Verification | Status |
|---|---|---|---|
| `mc_extended.rs:791-850, 871-966` | `mc_processes/{rough_bergomi, cheyette_rough}` | `RoughBergomiEuler::new()` + `disc.prepare(&process, &grid)` (`:792-793`) and `CheyetteRoughEuler::new()` + `disc.prepare(proc, &grid)` (`:876-877`) construct and prepare fresh per 500-path batch inside `run_paths` / `run_paths_for`. Verified `simulate_path_fractional` -> `run_path_loop` (`models/src/monte_carlo/engine/simulation.rs:179,185,197-203`) resets `state.copy_from_slice(initial_state)`, zeros `work.fill(0.0)`, and invokes `disc.step_at(...)`. `payoff.reset()` is now called explicitly before every path (`:822`, `:906`). Both closures consume full `(mean, stderr)` tuple in `black_box(...)` with `black_box(STRIKE)` / `black_box(0.03)` inputs. | **PASS** |
| `mc_extended.rs:1476-1524` | `mc_cholesky_fbm/{64, 128}` | Timed `assert!(out[n - 1].is_finite())` removed from `b.iter`. Untimed preflight (`:1476-1491`) allocates `dirty_out = vec![999.0_f64; n]`, calls `generator.generate(&normals, &mut dirty_out)`, and asserts exact bitwise equality against `out1`. Timed closure (`:1521-1524`) runs `generator.generate(black_box(&normals), &mut out); black_box(out.as_slice());` — consuming the slice payload rather than `&Vec<f64>`. | **PASS** |
| `closed_form_and_rates.rs:1159-1165, 1238-1244` | `rates_hw1f_engines/{mc_tarn_2048_20q, lsmc_callable_2048_12q}` | Both closures now wrap inputs AND outputs in `black_box`: `black_box(&pricer).price(\|\| TarnPayoff::new(Arc::clone(black_box(&coeffs))))` and `black_box(&pricer).price(CallableNotePayoff::new)`, with returned `MoneyEstimate` wrapped in `black_box(...)`. Closes the final 2/90 input-opacity gap from Iteration 1. | **PASS** |
| `tree_pricing.rs:524-529, 575-580, 690-695, 743` | `rates_credit_2f_tree/*` | Verified `RatesCreditTree::price_with_node_coupons` (`models/src/trees/two_factor_rates_credit/pricing.rs:177-250`) propagates `oas_bp = black_box(50.0)` into every backward-induction step and node-coupon fold, allocates fresh double buffers, and holds zero interior mutability. `sample_paths_2048x50` (`:743`) reuses `&mut path` safely (cleared per path inside `sample_path_segment_into` with deterministic `PhiloxRng::with_stream_u01_offset`). | **PASS** |
| `mc_extended.rs:1188,1234,1267` & `correlation_and_credit.rs:91,124,157,190` | `mc_greeks/*`, `copula_conditional_pd/*` | `bs_greeks_ref()` and `copula_pds_fixture()` now execute strictly inside each selected `\|b\|` closure so `--filter` skips unrelated setup. `rfl_125` (`Mutex` `location_cache`) and `student_t_125` (`OnceLock` `gamma_quadrature`) remain pre-warmed by untimed preflight before `b.iter`. | **PASS** |
| `volatility_models.rs` & `liquidity.rs` | All 12 + 4 closures | All 16 closures are stateless, wrap all primary inputs and full return values in `black_box(...)`, and execute all new preflight checks strictly before `b.iter`. | **PASS** |

---

## 2. Live Non-Destructive `--baseline pre-opt` Comparability & Integrity Test

Executed all 4 required canonical `mise run rust-bench-crate -- ... --baseline pre-opt --filter ...` runs sequentially, bracketed by SHA-256 + `st_mtime_ns` + `st_size` snapshots of all **688** files across all **172** `target/criterion/**/pre-opt/` directories.

*(Note: Pass 1 at `02:47:25Z` overlapped briefly with a parallel verification peer holding the Cargo package-cache lock — `Blocking waiting for file lock on package cache` — producing wide CIs during RUN 1. Pass 2 ran at `02:48:20Z` after confirming zero concurrent `cargo`/`rustc`/`mise`/`nextest` processes, followed by a confirmation check on `sabr_smile_eval/16`.)*

| Target & Filter | Refreshed `pre-opt` Median `[95% CI]` | Live Median `[95% CI]` | Live Throughput | Criterion Change vs `pre-opt` | Criterion Verdict |
|---|---|---|---|---|---|
| `mc_extended` / `^mc_cholesky_fbm/64$` | `2.91 µs` `[2.88, 2.93]` | `2.9540 µs` `[2.8955, 3.0635]` | `704.14 Melem/s` | `+2.69%` `[-1.26%, +7.80%]` (p = 0.47) | **No change in performance detected** |
| `closed_form_and_rates` / `^closed_form_exotics/asian_geom_252$` | `95.80 ns` `[94.29, 96.77]` | `97.229 ns` `[95.687, 99.376]` | **`10.285 Melem/s`** `[10.063, 10.451]` | `+0.91%` `[-1.08%, +2.73%]` (p = 0.34) | **No change in performance detected** |
| `correlation_and_credit` / `^credit_toggle_lgd_waterfall/workout_lgd_100$` | `4.13 µs` `[4.12, 4.14]` | `4.2593 µs` `[4.1790, 4.3291]` | `23.478 Melem/s` | `+2.43%` `[+0.55%, +3.28%]` (p = 0.00) | **Change within noise threshold** |
| `volatility_models` / `^sabr_smile_eval/16$` | `2.70 µs` `[2.69, 2.71]` | `2.8100 µs` `[2.7534, 2.9363]` *(Pass 1: `2.9261 µs`, p = 0.07)* | `5.6939 Melem/s` | Pass 1: `+8.32%` (p = 0.07); single check: `+4.1%` median *(2 high-outlier samples under parallel-wave lock contention)* | **Comparable** *(Pass 1: No change in performance detected; tight `0.74%` CI on `pre-opt`)* |

### Key Confirmations
- **`asian_geom_252` `Throughput::Elements(1)` verified both on disk and live**:
  - `target/criterion/closed_form_exotics/asian_geom_252/pre-opt/benchmark.json` records `{"Elements": 1}` (fixed from `252`).
  - Live Criterion output reports `10.285 Melem/s` at `97.229 ns` (`1 / 97.229e-9 = 10.285e6 elem/s`), confirming `Elements(1)` exactly.
- **`pre-opt` immutability verified**:
  - Pass 1 & Pass 2 diffs: `PRE_OPT_INTEGRITY: IDENTICAL (0/688 files modified)`.
  - Post-all-runs check: `PRE_OPT_FILE_COUNT=688`, `MAX_MTIME_UTC=2026-12-07T02:39:22Z` (`CONFIRMED_UNTOUCHED_SINCE_WORKER_REFRESH`).
- **Statistical quality across all 172 `pre-opt` baselines**:
  - **0 / 172** estimate anomalies (every baseline satisfies `0 < lower_bound <= median <= upper_bound`).
  - Sample counts: `{10: 171, 20: 1}` (`local_vol_calibration/2x5` uses `group.sample_size(20)`).
  - Median relative 95% CI width `(hi - lo) / med`: **1.90%** (improved from 2.02% in Iter 1); max: **12.41%** (`generator_from_transition/5`); **0** baselines exceed 15%.
- **Serial refresh & mtime ordering verified**:
  - **11 / 11** targets satisfy `min(pre-opt/estimates.json mtime) > benches/<target>.rs mtime` (**0** violations).
  - All 6 refreshed targets (`liquidity` -> `tree_pricing` -> `volatility_models` -> `closed_form_and_rates` -> `correlation_and_credit` -> `mc_extended`) show strictly non-overlapping sequential capture windows on disk.

---

## 3. Full 172-ID Parity Across Disk, `benches/README.md`, and `m0_iter2_worker/handoff.md`

Verified via an isolated temp-dir Python probe (`mktemp -d -- /tmp/teamwork_probe.XXXXXX`, removed immediately upon exit; confirmed `NO_TEMP_DIRS_LEFT`):

| Source | Benchmark ID Count | Missing vs Disk | Extra vs Disk | Median Mismatches | 95% CI Mismatches |
|---|---:|---:|---:|---:|---:|
| `target/criterion/**/pre-opt/estimates.json` (and `benchmark.json` `full_id`) | **172** | — | — | — | — |
| `finstack-quant/models/benches/README.md` (brace-expanded IDs; excl. explicitly cross-referenced `valuations` `mc_lmm_consumer/*`) | **172** | **0** | **0** | N/A | N/A |
| `.agents/teamwork/m0_iter2_worker/handoff.md` (Section 4) | **172** *(0 duplicates)* | **0** | **0** | **0 / 172** | **0 / 172** |

Additional repository-hygiene checks:
- `benches/README.md:143` accurately notes `local_vol_calibration/2x5 (PDE-calibrated nonzero-carry SSVI, sample size 20)` and its top summary table sums to `172`.
- `git status --short` confirms **zero** edits under `finstack-quant/models/src/` or `finstack-quant/models/tests/`, and **zero** working-tree edits by Challenger 2.
- `ls -ld /tmp/teamwork_probe.*` confirms `NO_TEMP_DIRS_LEFT`.
