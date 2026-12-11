# Milestone M0 (Iteration 1) — Challenger 2 Handoff

## Final Verdict

**`APPROVE`**

All 4 adversarial challenge areas (multi-iteration mutable state contamination & interior mutability, anti-DCE & `black_box` hygiene, live non-destructive `--baseline pre-opt` comparability & integrity, and documentation-vs-disk-vs-handoff 172-ID parity) passed with **zero blocking defects**. Three minor non-blocking advisory hygiene notes are recorded in Section 5 for optional future polish; none affect numerical correctness, multi-iteration determinism, dead-code elimination immunity, or `pre-opt` baseline validity.

---

## 1. Multi-Iteration Mutable State Contamination & Interior Mutability Audit

Inspected **all 90 `b.iter` closures** across all 6 new + 3 edited benchmark files (`pde_solvers.rs`, `tree_pricing.rs`, `volatility_models.rs`, `closed_form_and_rates.rs`, `correlation_and_credit.rs`, `mc_extended.rs`, `fourier_pricing.rs`, `migration_matrix.rs`, `liquidity.rs`) and executed an exhaustive workspace-wide search for interior-mutability primitives (`Cell`, `RefCell`, `Mutex`, `RwLock`, `OnceLock`, `OnceCell`, `LazyLock`, `Atomic`, `thread_local!`, `UnsafeCell`, `static`) across `finstack-quant/models/src/` and `finstack-quant/core/src/{math,market_data}/`.

### 1.1 Closures Capturing `&mut` Buffers (3 / 90) — All Verified Safe

| File & Line | Benchmark ID(s) | Captured `&mut` Buffer | Reset / Overwrite Verification | Status |
|---|---|---|---|---|
| `pde_solvers.rs:359` | `pde_1d_thomas_kernel/{200, 1000}` | `u: Vec<f64>` | Line 360 runs `u.copy_from_slice(black_box(&u_init));` on **every** iteration before `stepper.step(...)`. `ThetaStepper` is `Copy` and stateless (`src/pde/stepper.rs:33-41`); `Heat1D` is a stateless unit struct. | **PASS** |
| `tree_pricing.rs:658` | `rates_credit_2f_tree/sample_paths_2048x50` | `path: Vec<RatesCreditPathState>` | `RatesCreditTree::sample_path_into` delegates to `sample_path_segment_into` (`src/trees/two_factor_rates_credit/sampling.rs:152,157`), which constructs a fresh `PhiloxRng::with_stream_u01_offset(seed, path_index, draw_offset)` and calls `output.clear()` on every path. Preflight also calls `sample_all(&tree, &mut path)` twice reusing `path` and asserts bitwise equality. | **PASS** |
| `mc_extended.rs:1385` | `mc_cholesky_fbm/{64, 128}` | `out: Vec<f64>` | `CholeskyFbm::generate` (`src/monte_carlo/rng/fbm.rs:142-148`) unconditionally assigns `*out_i = sum` for every `i in 0..n` without reading prior values in `out`. (See minor Advisory #1 below regarding preflight buffer reuse.) | **PASS** |

### 1.2 Fresh Per-Iteration RNG & Scratch Construction in Helper Closures — Verified Safe

- **`tree_pricing.rs` (`hw1f_trinomial_calibrate_and_price`, `short_rate_tree`, `rates_credit_2f_tree/calibrate_50`)**: Reconstructs `HullWhiteTree`, `ShortRateTree`, `RatesCreditTree`, and local `caps: Vec<f64>` fresh inside `run_once` / `b.iter` on every iteration.
- **`correlation_and_credit.rs` (`credit_pool/per_name_100_60m`)**: Reconstructs `PhiloxRng::new(SEED)` and `out: Vec<bool>` fresh inside `run_once` on every Criterion iteration; `PerNameCopulaDefault::simulate_period` (`src/credit/pool/default/per_name.rs:186`) calls `out.clear()` on every period.
- **`correlation_and_credit.rs` (`credit_pool/richard_roll_prepay_60m`)**: Resets `state = model.initial_state(0, 0.5)` and `burnout = 1.0` per 60-month path inside `eval`.
- **`correlation_and_credit.rs` (`portfolio_loss_mc/*`, `merton_credit/simulate_2000x52`, `credit_toggle_lgd_waterfall/nested_mc_toggle_1000`)**: Pure functions / immutable structs deriving a fresh RNG per call from `cfg.seed` / `SEED` / `uniform_to_seed(u)` (`src/credit/toggle_exercise.rs:545`). `serial_pool` in `125x5000_gaussian_serial` is a stateless 1-thread Rayon pool.
- **`mc_extended.rs` (`mc_processes/{rough_bergomi, cheyette_rough}`)**: All scratch buffers (`root_rng`, `payoff`, `state`, `z`, `work`, `normals`, `fbm_increments`, `driving`, `stats`) are freshly constructed inside `run_paths` on every Criterion iteration. Inside `for path_id in 0..n_paths`, `run_path_loop` (`src/monte_carlo/engine/simulation.rs:179,185`) resets `state.copy_from_slice(initial_state)` and `work.fill(0.0)`, and `RiemannLiouvilleVolterra::generate` (`src/monte_carlo/rng/volterra.rs:267`) overwrites every `out[k - 1]`. (See minor Advisory #2 below regarding `payoff.reset()` between paths.)
- **`closed_form_and_rates.rs` (`rates_hw1f_engines/{mc_tarn_2048_20q, lsmc_callable_2048_12q}`)**: `Hw1fPaths::simulate` (`src/rates/hw1f/mc.rs:152,165-166`) creates a fresh `PhiloxRng::new(self.config.seed)` and fresh payoff via `payoff_factory()` + `payoff.reset()` per path leg.
- **`migration_matrix.rs`**: `MigrationSimulator::simulate` / `empirical_matrix` seed a fresh RNG per call from the explicit seed argument (`42` / `7`).

### 1.3 Production Interior Mutability Audit (`models/src/` & `core/src/{math,market_data}/`)

Every non-test interior-mutability primitive found in the crate tree was inspected:

1. **`RandomFactorLoadingCopula::location_cache: Mutex<Option<(u64, f64)>>`** (`src/correlation/copula/random_factor_loading.rs:94,252-275`, benchmarked in `correlation_and_credit.rs:142-167` `copula_conditional_pd/rfl_125`):
   - Preflight calls `let first = eval(&thresholds);` **before** `b.iter`, populating `location_cache` with `(0.30_f64.to_bits(), location)` once.
   - Every Criterion iteration observes the exact same pre-warmed cache entry bit-for-bit (zero iteration-1 vs iteration-2+ contamination). The 50,000 `Mutex` lock/unlock calls per iteration remain faithfully timed inside `rfl_125` (`2.54 ms`), making it an accurate steady-state workload and a prime M4 optimization signal.
2. **`StudentTCopula::gamma_quadrature: OnceLock<Result<Vec<(f64, f64)>>>`** (`src/correlation/copula/student_t.rs:102,185-190`, benchmarked in `correlation_and_credit.rs:115-140` `copula_conditional_pd/student_t_125`):
   - Preflight calls `let first = eval(&thresholds);` **before** `b.iter`, initializing the `OnceLock` once.
   - Every Criterion iteration executes the identical steady-state quadrature path with zero drift between iterations.
3. **`DEFAULT_QUADRATURE: OnceLock<Arc<GaussHermiteQuadrature>>`** (`src/correlation/copula/spec.rs:634`): Immutable process-wide quadrature table initialized once at construction.
4. **`sabr/calibration/calibrator.rs:386,536`**: Function-local `Cell::new(0)` per multi-start evaluation inside `calibrate()`; zero cross-call state.
5. **All other benchmarked types** (`Solver1D`, `Solver2D`, `McsStepper`, `ThetaStepper`, `BinomialTree`, `HullWhiteTree`, `ShortRateTree`, `RatesCreditTree`, `DiscountCurve`, `HazardCurve`, `VolSurface`, `FxDeltaVolSurface`, `LocalVolSurface`, `RoughHestonFourierParams`, `SabrSmile`, `SabrCalibrator`, `McEngine`, `FittedHullWhite`, `Hw1fMcPricer`, `Hw1fLsmcPricer`, `DieboldLi`, `YieldPca`, `MertonModel`, `PerNameCopulaDefault`, `ToggleExerciseModel`, `WorkoutLgd`, `MigrationSimulator`, `AlmgrenChrissModel`) contain **zero** interior mutability.

---

## 2. Anti-DCE & `black_box` Audit (All 90 `b.iter` Closures)

- **Output consumption**: **90 / 90** closures wrap their complete output (scalar, tuple, `Vec`, result struct, or mutated slice `u.as_slice()` / `&out`) in `std::hint::black_box(...)`. Zero results are discarded unobserved.
- **Input opacity**: **88 / 90** closures explicitly wrap primary runtime inputs in `black_box(...)`.
- **2 / 90 closures without input-side `black_box`**:
  - `closed_form_and_rates.rs:996` (`rates_hw1f_engines/mc_tarn_2048_20q`)
  - `closed_form_and_rates.rs:1075` (`rates_hw1f_engines/lsmc_callable_2048_12q`)
  Both wrap the full returned `MoneyEstimate` in `black_box(...)`, dispatch through `Arc<dyn Discounting>`, allocate heap `Vec`s, and run 2,048–4,096 Philox MC paths + 12 LSMC SVDs (`18.98 ms/iter` and `53.55 ms/iter`). Empirically, zero constant folding or DCE occurs. (Recorded as minor Advisory #3.)
- **Fastest new case sanity check**: `closed_form_exotics/asian_geom_252` (`closed_form_and_rates.rs:509`) wraps both `&market` and `252` and its `f64` return in `black_box(...)` and measures `95.90 ns/iter`, matching true O(1) closed-form log/sqrt/CDF evaluation (not constant-folded).

---

## 3. Live Non-Destructive `--baseline pre-opt` Comparability & Integrity Test

Executed sequentially via canonical `mise run rust-bench-crate` (no raw `cargo bench`, never `--save-baseline pre-opt`), bracketing all 4 runs with SHA-256 + mtime snapshots of all **688** files across all **172** `target/criterion/**/pre-opt/` directories:

| Target & Filter | `pre-opt` Median | Live Median (`new`) | Criterion Change vs `pre-opt` | Criterion Verdict |
|---|---:|---:|---|---|
| `liquidity` / `almgren_chriss_trajectory/20_steps` | 2.09 µs | 2.0626 µs `[2.0515, 2.0830]` | `-2.03%` `[-3.87%, -0.72%]` (p = 0.02) | Change within noise threshold |
| `pde_solvers` / `pde_1d_thomas_kernel/200` | 7.38 µs | 7.2958 µs `[7.2416, 7.3780]` | `+0.87%` `[-2.50%, +5.65%]` (p = 0.70) | No change in performance detected |
| `tree_pricing` / `binomial_american_put/200` | 333.33 µs | 328.39 µs `[327.65, 329.58]` | `-5.38%` `[-12.33%, -1.21%]` (p = 0.17) | No change in performance detected |
| `mc_extended` / `mc_cholesky_fbm/64` | 2.88 µs | 2.9547 µs `[2.8838, 3.1045]` | `+4.77%` `[+0.38%, +8.38%]` (p = 0.03) | Change within noise threshold |

### Baseline Integrity & Statistical Quality Verification
- **`pre-opt` immutability**: `PRE_OPT_INTEGRITY: IDENTICAL` — **0 / 688** files modified; all 172 `pre-opt/{benchmark.json, estimates.json, raw.csv, sample.json}` files retained identical SHA-256 digests and mtimes before and after the 4 live comparison runs.
- **Estimate sanity across all 172 baselines**: 172 / 172 have valid `benchmark.json`, `estimates.json`, and `sample.json`, with positive finite medians satisfying `0 < lower_bound <= median <= upper_bound`.
- **Sample counts**: `{10: 171, 20: 1}` (the single 20-sample entry is `local_vol_calibration/2x5`, which sets `group.sample_size(20)` at `volatility_models.rs:492`).
- **Confidence interval stability**: Median relative 95% CI width `(hi - lo) / med` across all 172 baselines is **2.02%**; maximum is **12.41%** (`generator_from_transition/5`); **0** baselines exceed 15%.

---

## 4. Documentation vs Disk vs Handoff Parity Audit (172 / 172 Exact Match)

Verified via an isolated temp-dir Python script (created with `mktemp -d` and automatically deleted on exit; confirmed `NO_TEMP_DIRS_LEFT`):

| Source | Benchmark ID Count | Missing vs `pre-opt` Disk | Extra vs `pre-opt` Disk |
|---|---:|---:|---:|
| `target/criterion/**/pre-opt/estimates.json` (and `benchmark.json` `full_id`) | **172** | — | — |
| `finstack-quant/models/benches/README.md` (brace-expanded IDs, excl. explicitly cross-referenced `valuations` `mc_lmm_consumer/*`) | **172** | **0** | **0** |
| `.agents/teamwork/m0_iter1_worker/handoff.md` | **172** | **0** | **0** |

Additional checks:
- **0 / 172** median formatting mismatches between `handoff.md` and `target/criterion/**/pre-opt/estimates.json`.
- `finstack-quant/models/README.md` accurately matches `finstack-quant/models/Cargo.toml` (`default = ["json-schema", "finstack-quant-core/default", "finstack-quant-cashflows/default"]`, target-gated `[target.'cfg(not(target_arch = "wasm32"))'.dependencies] rayon = "1.11"`).
- `git status --short` confirms **zero** modifications to `finstack-quant/models/src/`, **zero** modifications to `finstack-quant/models/tests/`, and **zero** working-tree edits by Challenger 2.

---

## 5. Non-Blocking Advisory Notes (Optional Future Polish)

1. **`mc_extended.rs:1346-1349` (`mc_cholesky_fbm` preflight)**: Preflight verifies repeat determinism into two separate zeroed buffers (`out1` and `out2`) rather than calling `generate` twice into one dirty buffer. Current `CholeskyFbm::generate` overwrites `*out_i = sum` cleanly (and unit test `src/monte_carlo/rng/fbm.rs:654-658` already tests buffer reuse), so this is safe today; reusing a dirty buffer in preflight would guard against any future M1 accumulating implementation forgetting to zero `out`.
2. **`mc_extended.rs:703-732, 781-812` (`mc_processes/{rough_bergomi, cheyette_rough}`)**: `simulate_path_fractional` documents `payoff — payoff accumulator (must be pre-reset by caller)` because `run_path_loop` does not call `payoff.reset()`. Calling `payoff.reset()` before `simulate_path_fractional` in the `for path_id in 0..n_paths` loop would honor that precondition explicitly. It causes **zero** numerical corruption today because both `European` and `ShortRateCallPayoff` unconditionally overwrite their single terminal field at `step == n_steps`.
3. **`closed_form_and_rates.rs:996, 1075` (`rates_hw1f_engines/{mc_tarn_2048_20q, lsmc_callable_2048_12q}`)**: Wrapping `black_box(&pricer)` as an input would align these 2 closures with the other 88 closures (pure consistency; no constant folding occurs today given `Arc<dyn Discounting>` and 19–54 ms runtimes).
