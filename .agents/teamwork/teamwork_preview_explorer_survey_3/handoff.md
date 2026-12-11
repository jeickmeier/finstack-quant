# Survey Explorer 3 Handoff Report — Benchmarks, Full-Module Performance Audit & Test Constraints (`finstack-quant-models`)

**Executive Summary:** Across `finstack-quant-models` (286 `.rs` files / 127,923 LOC across 10 domain modules + 4 root files), the 5 existing Criterion targets (64 cases) leave 6 entire compute-heavy modules completely unbenchmarked (`pde`, `trees`, `volatility`, `correlation`, `rates`, and non-migration `credit`), while our full-module source audit uncovered **15 high-ROI, evidence-backed optimization targets** (spanning 2×–10× expected gains) alongside exact bit-identity, schema, and golden-tolerance pins that govern safe refactoring. Importantly, the prior campaign (`benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md`) landed **zero** `models` optimizations and provides both recorded baseline timings and the exact `1e160` overflow edge case (`tests/performance/lmm_extreme.rs`) needed to ship an overflow-safe `O(N·K)` LMM drift contraction immediately.

---

## Prioritized Quick-Reference Summary

| Rank | Target | Module / File & Lines | Mechanism | Est. Speedup | Benchmarked Today? | Hard Constraint / Risk |
|---|---|---|---|---|---|---|
| **1** | **LMM Drift Contraction + Step Cache** | `monte_carlo/process/lmm.rs:287-326`; `discretization/lmm_predictor_corrector.rs:61-147` | `O(N²·K)` → `O(N·K)` reverse suffix sum + overflow fallback; hoist `vol_period`, cache step diffusion | **2.1×–11×** (`−51%` to `−91%` proven on C5) | Yes (`mc_scaling/scaling_lmm_*`, `lmm_caplet_terminal_measure`) | **Must guard overflow** (`tests/performance/lmm_extreme.rs:22-59`); exact zero-drift bit pin (`tests/performance/lmm.rs:217-224`) |
| **2** | **QE-Heston & QE-CIR Step Constants** | `monte_carlo/discretization/qe_common.rs:67-87,123-201,256-306`; `qe_heston.rs:99-107,274-361` | Hoist 3× per-step `exp_m1()` + `sqrt(integrated_decay)` + `a_times_sigma` into `prepare()`; reuse `sqrt_a = σ·sqrt_a_per_sigma` & `sqrt_mean_sq` (eliminates 3 `exp_m1` + 4 `sqrt` per step) | **1.8×–3×** | Yes (`mc_hot_paths/heston_qe_pricer`, `mc_scaling/scaling_heston_paths`) | Keep serial == parallel bit identity & martingale tests |
| **3** | **Exact HW1F `step_at` Preparation** | `monte_carlo/discretization/exact_hw1f.rs:48-55,223-274`; `process/ou.rs:238-256` | Implement `step_at` over `Vec<HullWhiteStep>` precomputed in `prepare()` (eliminates per-step `exp()`, `exp_m1()`, and `theta_at_time` binary search — 5.04M× in `hw1f_pricer`) | **2.5×–4×** | Yes (`mc_hot_paths/hw1f_pricer/paths/20000`) | Bit-check `(t, dt)` like `ExactGbm`/`QeHeston` |
| **4** | **Tall-Skinny LSMC Least Squares (Chan R-SVD)** | `monte_carlo/pricer/lsq.rs:37-68`; `rates/hw1f/lsmc.rs:99-118` | Replace full `N×K` `nalgebra` SVD (`U` materialized) with Householder QR (`Q^T y` in-place) + `K×K` SVD (`3×3` / `4×4`) | **3×–10×** on LSQ; **1.5×–2.5×** on LSMC | Yes (`mc_hot_paths/lsq_regression`, `lsmc_pricer`, `mc_scaling/scaling_lsq_*`) | Preserves exact `Σ`, `κ(R)=κ(X)`, and `eps = σ_max·ε·max(n,k)` |
| **5** | **2F Rates-Credit Tree `O(N³)` Hoisting** | `trees/two_factor_rates_credit/pricing.rs:65-95,226-285` | Hoist `df = exp(-(r+oas)*dt)` out of inner `for j` loop (67×–134× fewer `exp()`); precompute `(p_h[j], eff_h[j], p_surv[j])` once per step `k` | **4×–10×** | **No** (add `trees.rs`) | Exact curve repricing & `rates_credit_tree.rs` tests |
| **6** | **Portfolio Credit Loss MC Inner Loop** | `correlation/portfolio_loss.rs:637-715` | Eliminate per-path `Vec<f64>` alloc; fuse `β·Z` directly into latent variable (removes `/sqrt(ρ)` then `*sqrt(ρ)` + `dyn Copula` vtable + `sqrt(1-ρ)` per name); defer `sample_recovery` inside `if latent <= threshold` | **3×–6×** | **No** (add `correlation_credit.rs`) | **Must keep exact Philox draw order** (`tests/portfolio_loss.rs:80-120`) |
| **7** | **Rough Heston Fourier Pricing** | `volatility/rough_heston.rs:246-269,307-315,690-720` | Cache `FractionalRiccatiSolver` per `time_level` (3× fewer inits); reuse `(d, f_vals)` buffers (eliminates 2,016 allocs/price); Rayon-parallelize frequency nodes with deterministic ordered `NeumaierAccumulator` | **4×–10×** native (`1.5×–2×` serial) | **No** (add `volatility_calibration.rs`) | Preserve deterministic ordered sum & QuantLib limit (`0.5%` rel) |
| **8** | **1D & 2D PDE Solvers + Local-Vol Calibration** | `pde/{stepper.rs:248-273,solver.rs:249-343,exercise.rs:188-207,adi.rs:385-410,556-659}`; `volatility/local_vol_calibration.rs:24-31` | Reuse scratch buffers (eliminates 3–11 allocs/step); carry `op_to` → next `op_from` (2× less assembly); pre-factor Thomas `(w, inv_d)` for time-homogeneous 1D/2D ADI; direct y-slice ops (4 fewer full-grid copies/step); eliminate duplicate `diffusion()` call in `Bucket::convection` | **2×–4×** | **No** (add `pde_solvers.rs`) | Preserve Dirichlet/Neumann/Degenerate BC & penalty convergence |
| **9** | **Heston Fourier CF & Strip Pricer** | `volatility/heston.rs:366-465`; `closed_form/heston/strip_pricer.rs:93-254` | Replace 5 `hypot` (`norm()`) calls/node with `norm_sqr()`; reuse `scaled_difference / g_denom`; simplify `scaled_w * ln(1+w)/w`; fuse `p1/p2` phase & expose public strip API | **1.5×–2.5×** scalar; **20×–100×** multi-strike strip | Yes (`fourier_pricing/heston_fourier_scalar_batch/*`) | **Hard bit-pin** on `probability()` vs `original_probability()` in `tests/performance/heston_probabilities.rs:211` (see Caveats!) |
| **10** | **LSMC Engine Path Gen & Backward Induction** | `monte_carlo/pricer/lsmc/{engine.rs:166,513-561, pricer.rs:15-65}` | Prepare `ExactGbm` (+ 1-`exp` antithetic pair); replace `O(N·M)` `exp(-r*(t_ex - t))` with `step_dfs` lookup table; reuse `design` buffer and predict from `design` rows (eliminates 2nd `basis.evaluate` pass) | **2×–4×** (with #4) | Yes (`mc_hot_paths/lsmc_pricer`, `mc_scaling/scaling_lsmc_estimators`) | `check_repeat` bit-identical repeats; `monthly_bermudan_put_reference` |
| **11** | **Credit Migration Gillespie Jump Table** | `credit/migration/simulation.rs:543-583` | Precompute row-major `inv_lambda[s]` + sparse `(cum_prob, dest)` per state (eliminates stride-`n` column-major `DMatrix` row sums and per-state divisions on every jump) | **2×–4×** | Yes (`migration_matrix`) | Preserve exact `Pcg64Rng` draw sequence (`u1`, `u2`) |
| **12** | **Amihud Illiquidity Safe-Band Fast Path** | `liquidity/estimators.rs:83-138` | Fast SIMD-vectorizable `r.abs() / v` loop for normal finite exponents (`1e-100..=1e100`), falling back to `libm::frexp`/`ldexp` only on extreme exponents | **4×–8×** | Yes (`liquidity/amihud_illiquidity_16384`) | Must match extreme-scale overflow/underflow tests |
| **13** | **Multi-Asset GBM + Reusable `PathState`** | `monte_carlo/discretization/exact.rs:186-240`; `engine/{simulation.rs:187,pricing.rs:1146}`; `process/gbm.rs:456-463` | Reuse `PathState` inside `PathScratch` (eliminates 2,000–4,000 heap allocs per `MultiGbm` run); precompute per-asset `(drift, vol_sqrt_dt)` in `ExactMultiGbm::prepare` (removes `2·dim` divisions/step) | **2×–3×** | Yes (`mc_scaling/scaling_multi_gbm_assets/{2,5,10}`) | Keep `PathState::reset()` semantics clean |
| **14** | **Rough Vol & Volterra/fBM + Sobol Aux RNG** | `monte_carlo/rng/{volterra.rs:233-270,fbm.rs:135-149}`; `discretization/{rough_heston.rs:240-279,rough_bergomi.rs:81-135,cheyette_rough.rs:100-157}`; `pricer/path_dependent/pricer.rs:280-286` | Remove 2 `Vec` allocs/path in `Volterra::generate` + reverse far weights for SIMD; row-major packed lower triangle in `CholeskyFbm`; single `v_current.sqrt()` in `RoughHestonHybrid` (currently 3×/step); prepare `t^(2H)` & `xi(t)` in `RoughBergomiEuler`/`CheyetteRoughEuler`; lazy `PhiloxRng` in `SobolPathStream` | **1.3×–3×** | Partial (`scaling_volterra_steps`, `rough_heston_step`, `sobol_bridge_price`) | Preserve `check_volterra_reference` (`1e-11`) and `check_rough_first_step` (`1e-12`) |
| **15** | **Trees (`resolve_level`, `HullWhiteTree`), `Hw1fPaths` & Closed-Form Micro-Waste** | `trees/{tree_framework.rs:151-187,hull_white_tree.rs:388,621,882}`; `rates/hw1f/mc.rs:159-207`; `closed_form/{vanilla.rs:296-309,barrier/pricing.rs:243-288}` | Zero-alloc `resolve_level` fast path; cache per-node `df` on `HullWhiteTree` (speeds up pricing + OAS solving 2×+); advance primary+antithetic together in `Hw1fPaths::simulate` (halves Philox/Box-Muller); stop computing unused `N(d1),N(d2)` for puts in `bs_price_unchecked` and unused terms in `barrier_helper` | **1.3×–2.5×** | **No** (add `trees.rs`, `closed_form.rs`, `rates_hw1f.rs`) | Preserve `kink_smoothing` exact bits & `bs_price` QuantLib parity (`5e-9` rel) |

---

## 1. Observation

### 1.1 Complete `finstack-quant-models` Source Inventory (100% Directory Coverage)

Verified by walking `finstack-quant/models/src/`: **286 `.rs` files, 127,923 lines** across 10 domain modules + 4 root files (`lib.rs`, `types.rs`, `gaussian.rs`, `schema.rs`):

| Module | `.rs` Files | LOC | Primary Algorithms / Hot Paths | Current Benchmark Coverage |
|---|---:|---:|---|---|
| `monte_carlo` | 96 | 41,478 | `McEngine` (serial/parallel/capture), `PhiloxRng`, `ExactGbm`/`ExactMultiGbm`, `QeHeston`/`QeCir`, `ExactHullWhite1F`, `LmmProcess`+`LmmPredictorCorrector`, `RoughHestonHybrid`/`RoughBergomiEuler`/`CheyetteRoughEuler`, `RiemannLiouvilleVolterra`/`CholeskyFbm`, `LsmcEngine`+`solve_least_squares`, `PathDependentPricer`+`SobolBridge`, payoffs (`European`, `Asian`, `Barrier`, `Lookback`, `Autocallable`, `Cliquet`, `RangeAccrual`) | **Partial** (`mc_hot_paths`, `mc_scaling` — serial only; no parallel, no `Barrier`/`Lookback`/`Autocallable`, no `QeCir`, no `RoughBergomi`/`Cheyette`, no `CholeskyFbm`, no `ExactSchwartzSmith`) |
| `credit` | 59 | 20,603 | CTMC rating `MigrationSimulator` (Gillespie), `GeneratorMatrix` (Schur `matrix_log` + Padé `expm`), `MertonModel` (KMV, Black-Cox, CDS calibration, MC paths), PD master scale, LGD/workout, pool default/prepayment/recovery, liability management | **Minimal** (`migration_matrix` covers only Gillespie `simulate` & `empirical_matrix`; no `GeneratorMatrix::from_transition_matrix`, no `MertonModel`, no pool models) |
| `volatility` | 30 | 17,819 | `heston_pj_characteristic_function`, `RoughHestonFourierParams` (Adams-Bashforth-Moulton Volterra Riccati), `LocalVolSurface::calibrate` (Dupire forward PDE), `SabrParameters` + calibration, `SviParams`, implied-vol solvers (`implied_vol_black`, `implied_vol_bachelier`) | **Indirect only** (`heston_pj_characteristic_function` via `fourier_pricing`; **zero** benches for `rough_heston`, `local_vol_calibration`, `sabr`, `svi`, `implied_vol_*`) |
| `closed_form` | 19 | 11,586 | `bs_price`/`bs_greeks`, `black_call`/`put`/`greeks`, `bachelier_*`, `heston_call_price_fourier`/`HestonStripPricer`, `geometric_asian_*`/`arithmetic_asian_tw_*`, `barrier_*`, `lookback_*`, `quanto_price`, `bs_implied_vol` | **Minimal** (`fourier_pricing` covers only `heston_call_price_fourier`; **zero** benches for BS/Black/Bachelier/Asian/Barrier/Lookback/Quanto/IV) |
| `trees` | 20 | 11,151 | `BinomialTree` (CRR/JR/LR/Tian + `resolve_level`/`kink_smoothing`), `ShortRateTree` (BDT/BK/Ho-Lee), `HullWhiteTree` (trinomial calibration + backward induction + OAS), `RatesCreditTree` (2D O(steps³) joint rates-credit lattice) | **None** (`0` benchmarks) |
| `pde` | 15 | 7,135 | `Solver1D` (Crank-Nicolson / Rannacher / American penalty `EarlyExercise`), `Solver2D` (`McsStepper` Hundsdorfer-Verwer / Modified Craig-Sneyd ADI for Heston 2D PDE), `TridiagonalOperator` (Thomas solver), `Operators2D` | **None** (`0` benchmarks) |
| `correlation` | 16 | 7,052 | `GaussianCopula`, `StudentTCopula` (Gauss-Hermite × Gauss-Laguerre Golub-Welsch), `MultiFactorCopula`, `RandomFactorLoadingCopula`, `simulate_portfolio_loss` (up to 1M-path parallel MC + VaR/ES + tranche stats), `CorrelatedRecovery` | **None** (`0` benchmarks) |
| `rates` | 15 | 6,557 | `HullWhiteParams`, `FittedHullWhite`, `Hw1fMcPricer`/`Hw1fPaths`, `Hw1fLsmcPricer` (callable rate exotics), `DieboldLi`, `YieldPca` | **None** (`0` benchmarks) |
| `liquidity` | 8 | 2,435 | `roll_effective_spread`, `amihud_illiquidity`, Almgren-Chriss liquidation/impact/metrics | **Partial** (`liquidity.rs` covers only Roll & Amihud; no Almgren-Chriss / `LiquidityProfile`) |
| `fourier` | 4 | 774 | `bs_cos_price`, `merton_jump_cos_price`, `vg_cos_price`, `Law` | **Partial** (`fourier_pricing/cos_batch` covers only `bs_cos_price`; no Merton jump or VG COS) |
| `(root)` | 4 | 1,333 | `lib.rs`, `types.rs`, `gaussian.rs`, `schema.rs` | Indirect |
| **TOTAL** | **286** | **127,923** | | **5 targets, 64 cases** |

---

### 1.2 Audit of All 5 Existing Criterion Benchmark Files (`finstack-quant/models/benches/`)

All 5 targets declared in `finstack-quant/models/Cargo.toml:55-73` with `autobenches = false` and `harness = false`:

1. **`benches/mc_hot_paths.rs` (424 lines, 7 groups, 13 cases)**
   - `european_pricer/paths/10000`: 10k paths × 252 steps serial GBM (`ExactGbm`). Deliberately includes `TimeGrid::uniform(1.0, 252)` inside `b.iter`. Recorded F1 median: **57.13 ms**.
   - `lsmc_pricer/estimators/5000_physical_paths_10000`: 5,000 antithetic pairs (10k physical paths), 12 monthly Bermudan dates, `PolynomialBasis(2)`. Preflights against independent 1,200-step CRR tree (`support/validity.rs:80-109`).
   - `lsq_regression/observations/500`: 500×3 full-rank `solve_least_squares`. Uses `black_box(&design)` and `black_box(&y)`.
   - `heston_qe_pricer/paths/5000`: 5k paths × 252 steps serial `QeHeston`. Recorded F1 median: **86.47 ms**.
   - `rough_heston_step/steps/{100,252}`: Single synthetic path with fixed `z = [0.5, -0.3, 0.2]`; excludes `RoughHestonHybrid::new`.
   - `hw1f_pricer/paths/20000`: 20k paths × 252 steps serial `ExactHullWhite1F`.
   - `sobol_bridge_price/{uniform8_4096, uniform32_4096, uniform40_4096, uniform32_16384, irregular17_4096, uniform32_4096_no_bridge}`: Arithmetic Asian via `PathDependentPricer` (`use_sobol = true`, 16 replicates, serial). Recorded F1 medians: **4.03 ms** (`8×4096`), **15.21 ms** (`32×4096`), **14.83 ms** (`no_bridge`), **61.98 ms** (`32×16384`).
   - **Quality findings**: Strong untimed preflight (`check_estimate`, `check_repeat`, `check_against_reference`, `check_lsq`, `check_rough_first_step`). All serial (`use_parallel = false`). Uses `#![allow(clippy::unwrap_used, clippy::expect_used)]` at lines 7–8 (acceptable in benches; `rust-lint-crate` skips benches).

2. **`benches/mc_scaling.rs` (727 lines, 13 groups, 38 cases)**
   - `scaling_european_paths/{2500,10000,40000}` (52 steps), `scaling_european_steps/{52,126,252}` (2k paths), `scaling_heston_paths/{1000,4000,8000}` (52 steps), `scaling_lsmc_estimators/{1000,2500,5000}` (12 steps), `scaling_lsq_observations/{100,500,2000}` (k=3), `scaling_rough_heston_steps/{50,100,200}`.
   - `scaling_lmm_forwards_fixed_2y_8_steps/{10,20,40,80}` (recorded F1: **0.0014 / 0.0046 / 0.0179 / 0.0723 ms** — clear `O(N²)` 4× jump per 2× forwards!), `scaling_lmm_steps_fixed_2y_20_forwards/{8,16,32}` (**0.0092 / 0.0189 ms** for 16/32), `scaling_lmm_controls_fixed_2y_8_steps/{factors3_forwards40, loading_knots_forwards20}` (**0.0195 / 0.0060 ms**), `lmm_caplet_terminal_measure/forwards40_estimators2048_steps8` (**38.75 ms**).
   - `scaling_multi_gbm_assets/{2,5,10}` (2k paths × 52 steps, ρ=0.30).
   - `scaling_volterra_steps/{64,128,256}` (`RiemannLiouvilleVolterra::generate`).
   - `scaling_exact_gbm_steps/{52,126,252,504}` (single synthetic path).
   - **Quality findings**:
     - `bench_lmm_case` (`mc_scaling.rs:355`) clones `initial: Vec<f64>` inside `b.iter` (documented intentional boundary), and calls `scheme.step(...)` directly rather than `scheme.prepare()` + `scheme.step_at(...)` — note that optimizations to `LmmProcess::compute_drift` improve BOTH `step` and `step_at`, whereas `prepare()`-only optimizations would not show up in `scaling_lmm_*` unless `bench_lmm_case` or `McEngine` uses `step_at`.
     - `scaling_exact_gbm_steps` (`mc_scaling.rs:692`) also calls unprepared `scheme.step(...)`, so it measures the uncached inline path rather than `McEngine`'s prepared `step_at` path.
     - `support/fixtures.rs` defines unused helpers (`cir`, `schwartz_smith`, `lookback_call`, `barrier_up_out`, `antithetic_engine`, `capture_engine`, `IndexedSpotCall`) gated by `#![allow(dead_code)]` (`fixtures.rs:10`) — clear leftover scaffolding for unimplemented MC benches!

3. **`benches/fourier_pricing.rs` (315 lines, 2 groups, 7 cases)**
   - `cos_batch/{16,64,256}`: Calls scalar `bs_cos_price` in a loop with `CosConfig::new(64, 10.0, 1e-8)`.
   - `heston_fourier_scalar_batch/{1,16,64,256}`: Calls scalar `heston_call_price_fourier` independently per strike. Recorded F1 medians: **1.337 ms** (`1`), **21.43 ms** (`16`), **88.31 ms** (`64`), **342.78 ms** (`256`).
   - **Quality issues found**:
     - **Doc/Code Drift**: Both `fourier_pricing.rs:6-8` and `benches/README.md:91` state the group is `cos_strip` with 128 terms precomputing strike-independent `a_k`, whereas lines `168-195` actually register `cos_batch` with `initial_terms = 64` calling scalar `bs_cos_price` per strike! (Note: `benchmarks/core-cashflow-model-performance-results.json` still had historical `cos_strip/16` = 0.0141 ms, `cos_strip/256` = 0.1956 ms before the API refactor removed `cos_strip`.)
     - **Missing Throughput**: Neither `cos_batch` nor `heston_fourier_scalar_batch` calls `group.throughput(Throughput::Elements(n as u64))`.
     - **Unexercised COS models**: `merton_jump_cos_price` and `vg_cos_price` (`fourier/cos.rs:93,121`) have zero benchmarks.

4. **`benches/migration_matrix.rs` (220 lines, 1 group, 4 cases)**
   - `migration/simulate_1000_physical_paths/{5,10}` and `migration/empirical_matrix_500_per_state_{2500,5000}_physical_paths/{5,10}` (`HORIZON = 5.0`).
   - **Quality findings**: Clean preflight (`check_paths`, `check_matrix` vs analytic Poisson/killing-clock probabilities), proper `black_box`, proper `Throughput::Elements`. Only tests a sparse 2-transition-per-row generator (real S&P/Moody's 8-state matrices are denser); does not benchmark `GeneratorMatrix::from_transition_matrix` (`matrix_log` + `pade_expm`).

5. **`benches/liquidity.rs` (45 lines, 1 group, 2 cases)**
   - `models_liquidity_estimators/{roll_effective_spread_16384, amihud_illiquidity_16384}`.
   - **Quality findings**: Clean preflight & `black_box`, proper `Throughput::Elements(16_384)`. Only covers 2 of 8 files in `liquidity/` (does not cover Almgren-Chriss or `LiquidityProfile` stress/liquidation metrics).

---

### 1.3 Concrete Source-Code Hotspots (Direct File & Line Observations)

1. **`monte_carlo/process/lmm.rs:287-326` & `discretization/lmm_predictor_corrector.rs:61-147`**
   - `LmmProcess::compute_drift` loops `for i in first..n` × `for j in (i+1)..n`, calling `self.params.factor_loadings(j, t)` (which binary-searches `vol_times` at line 200-208) inside the `O(N²)` inner loop and performing `N(N-1)/2` floating-point divisions (`tau_j * (f_j + d_j) / denom` at line 321).
   - `LmmPredictorCorrector::step` checks `process.step_is_aligned(t, dt)` (line 70, two `partition_point` calls per step) and computes `params.factor_loadings(i, t)`, `diff_sum`, and `lam_sq` **twice** per alive forward per step (lines 103-109 and 127-133).
   - `LmmProcess::populate_path_state` (`lmm.rs:410-413`) sets string keys `"lmm_numeraire"` and `"lmm_first_alive"` which are not in `StateKey`, triggering `Box<PathStateExtras>` + `FxHashMap` allocation on every path.
   - Prior rejection evidence (`benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md:89-101`, `tests/performance/lmm_extreme.rs:22-59`): C5 achieved **−82.4%** (`37.37 → 6.59 ms`) on 40-forward caplet and **−51.5%** (`196.5 → 95.3 ms`) on 20-forward Bermudan consumer, but failed only on `lmm_extreme.rs` where `loadings = [[small, small], [large, -large]]` (`large ≈ 9e307` or `1e150`, `disp = 1e160`) overflowed `w * lam_j` in the suffix accumulator before pairwise cancellation (`+2 - 2 = 0`).

2. **`monte_carlo/discretization/qe_common.rs:67-87,123-201,256-306` & `qe_heston.rs:99-107,274-361`**
   - `QeHestonStepConstants` caches `exp_kappa_dt`, yet `qe_conditional_moments_with_exp` calls `-(-kappa_dt).exp_m1()` at line 76, and `qe_regime_with_exp` (Quadratic branch) calls `-(-kappa * dt).exp_m1()` **twice more** at lines 280 and 284 plus `integrated_decay.sqrt()` at line 286 — **3× `exp_m1()` + 1× `sqrt()` of pure interval constants on every step!**
   - `QeHeston::advance` (`qe_heston.rs:339-343`) recomputes interval constants `a_times_sigma` and `(1.0 - rho) * (1.0 + rho)` on every step.
   - `QeRegime::sample` (`qe_common.rs:132`) and `QeRegime::normalized_leverage` (`qe_common.rs:172,176-177`) compute `mean_square.sqrt()` **twice** and `a.sqrt()` **three times**, even though `a = (sigma * sqrt_a_per_sigma)^2` so `sqrt_a = sigma * sqrt_a_per_sigma` is already computed!
   - `QeCir` (`discretization/qe_cir.rs:76-98`) does not implement `prepare()`/`step_at()` at all, recomputing `(-kappa * dt).exp()` as well as all 3 `exp_m1()` calls on every step.

3. **`monte_carlo/discretization/exact_hw1f.rs:48-55,223-274` & `process/ou.rs:238-256`**
   - `ExactHullWhite1F::prepare` caches only one scalar `Hw1fStepConstants` and does not implement `step_at`. Every call to `step` calls `HullWhiteStep::compute` → `params.theta_mean_contribution(t, dt)` (`ou.rs:238-256`), executing `exp()`, `exp_m1()`, and `theta_at_time` binary search on every step (`5,040,000` times in `mc_hot_paths/hw1f_pricer/paths/20000`) despite `ExactHullWhite1F::prepare_grid` (`exact_hw1f.rs:223-240`) already existing right above it!

4. **`monte_carlo/pricer/lsq.rs:37-68` & `rates/hw1f/lsmc.rs:99-118`**
   - `solve_least_squares` copies row-major `design` into column-major `DMatrix::from_row_slice(n, k, design)` and runs `x_matrix.svd(true, true)` on all `n` rows (`n = 100..20,000`, `k = 3..6`), explicitly materializing the full `n × k` orthogonal `U`.
   - `rates/hw1f/lsmc.rs:99-118` (`Policy::fit`) performs the identical full `n × width` `design.try_svd(true, true, ...)` on every exercise date, and `Hw1fLsmcPricer::price` (`rates/hw1f/lsmc.rs:204-242`) allocates `n_paths * n_ex` individual `Snapshot { basis: Vec<f64>, ... }` heap vectors.

5. **`trees/two_factor_rates_credit/pricing.rs:65-95,226-285`**
   - In `price_with_node_coupons` (lines 226-285, `O(steps³)`): line 263 computes `let df = (-(r_t + oas_decimal) * dt).exp();` **inside `for j in 0..=k`** even though `r_t` depends only on `(k, i)`! Lines 247 & 277 compute `p_h = mean_reverting_up_prob(...)` and `effective_hazard(h_t)` inside `for i` × `for j` even though `h_t` depends only on `(k, j)`.
   - In `folded_increment_values` (lines 65-95): line 90 computes `let p_surv = (-Self::effective_hazard(h) * dt).exp();` inside `for i` × `for j` even though `h` depends only on `j`.

6. **`correlation/portfolio_loss.rs:637-715`**
   - `ValidatedSimulation::path_loss` allocates a fresh `Vec<f64>` (`factors`, lines 653-662) on **every path** (up to `1,000,000` allocations).
   - For every exposure on every path: line 679 computes `dot / rho.sqrt()`, then line 685 invokes `self.copula.latent_variable(systematic, ..., rho)` via a `dyn Copula` vtable which multiplies `systematic` back by `rho.sqrt()` and recomputes `(1.0 - rho).sqrt()`.
   - Lines 693-702 compute `model.sample_recovery(recovery_factor, eps)` for **every** exposure before checking `if latent <= *threshold` (line 703), burning recovery math on 95–99% surviving names.

7. **`volatility/rough_heston.rs:246-269,307-315,690-720`**
   - `price_european` (lines 704-705) calls `lewis_grid` over a 3×3 `(time_level, mesh_level)` grid, constructing `FractionalRiccatiSolver::new` (with `O(n)` `powf` history weights) **3 times per `time_level`**.
   - `solve_d` (lines 246-247) allocates 2 `Vec<Complex64>` of length `n + 1` per frequency node (~2,016 heap allocations per price) and runs the independent frequency quadrature serially.

8. **`pde/` (`stepper.rs:248-273`, `solver.rs:249-343`, `exercise.rs:188-207`, `adi.rs:385-410,556-659`) & `volatility/local_vol_calibration.rs:24-31`**
   - `theta_step` (`stepper.rs:254,272`) allocates 3 `Vec<f64>` per step (`apply_explicit` + `solve_thomas` instead of `solve_thomas_into`), and for time-inhomogeneous PDEs assembles both `op_from` and `op_to` on every step (+8 `Vec`s/step, 2× assembly).
   - `LocalVolSurface::calibrate` (`local_vol_calibration.rs:30-31`): `Bucket::convection` calls `-self.diffusion(x, remaining)`, executing `exp()` and `linear_clamped()` **twice** per spatial node per step.
   - `Solver1D::march_american` + `EarlyExercise::penalized_solve` (`solver.rs:321,341`, `exercise.rs:193-196`) allocate **7 `Vec`s per time step**.
   - `McsStepper` (`adi.rs:385-410,556-659`): runs full unfactored Thomas elimination (`n` divisions/line) **4× per step** on constant `(op_x, op_y, alpha)` in time-homogeneous 2D solves (Heston PDE); re-assembles `ops_from` and `ops_to` on every step when time-inhomogeneous; copies contiguous y-lines into/out of `y_line`/`line_out` in `apply_y_operator` and `implicit_y_sweep` (4 full-grid copies/step).

9. **`volatility/heston.rs:366-465` & `closed_form/heston/strip_pricer.rs:93-254`**
   - `heston_pj_characteristic_function` executes 4 `Complex::norm()` (`f64::hypot`) calls at lines 409, 410, 426, 438 (plus 2 more at `strip_pricer.rs:123`), divides `scaled_difference / g_denom` twice (lines 416 & 436), and computes `scaled_w * ((one + w).ln() / w)` at lines 441-443.
   - `HestonStripPricer::price_call` traverses `self.grid` twice (lines 210-211), computing `(-i * phi * log_strike).exp()` (including `exp(0.0)`) twice per node even on underflowed zero tail nodes, and computes `spot * (-q*t).exp()` & `strike * (-r*t).exp()` twice (lines 213-214 and 235-236). `heston_call_prices_fourier` (`fourier_prices.rs:90`) is `pub(crate)`, leaving public batch callers with no strip API.

10. **`monte_carlo/pricer/lsmc/engine.rs:166,513-561` & `pricer.rs:15-65`**
    - `generate_paths_with_seed` never calls `disc.prepare()`, and `fill_gbm_row`/`fill_gbm_antithetic_pair` call `disc.step()` (recomputing `dt.sqrt()`, `0.5*σ²*dt`, and 2× `exp()` per antithetic step).
    - `train_exercise_policy` calls `(-discount_rate * (exercise_times[i] - t)).exp()` on every ITM path at every exercise step (line 519), allocates `design` per step inside `regression_coefficients_with_basis`, and calls `basis.evaluate` a **second time** per ITM path at line 550.

11. **`credit/migration/simulation.rs:543-583`**
    - `next_jump` scans row `state` of the column-major `DMatrix<f64>` (stride `n`) twice per jump — first summing `lambda` (lines 551-554), then dividing `q_{state,j} / lambda` per state (lines 570-575).

12. **`liquidity/estimators.rs:83-138`**
    - `mean_return_per_volume` (backing `amihud_illiquidity`) invokes `libm::frexp(r.abs())`, `libm::frexp(v)`, and `libm::ldexp(...)` on every single observation (`16,384` elements in `benches/liquidity.rs`).

13. **`monte_carlo/discretization/exact.rs:186-240`, `engine/simulation.rs:187`, `process/gbm.rs:456-463`**
    - `ExactMultiGbm::step` computes `drift` (`(r-q)*x`) and `diffusion` (`σ*x`), then divides both back by `x[i]` (lines 165, 227) and recomputes `dt.sqrt()` and `(mu - 0.5*σ²)*dt` on every step.
    - `run_path_loop` allocates a fresh `PathState::new(0, 0.0)` on every path; `MultiGbmProcess::populate_path_state` calls `set_indexed_spot`, allocating `Box<PathStateExtras>` on every path (plus spilling `SmallVec<[Option<f64>; 4]>` for `dim >= 5`).

14. **`monte_carlo/rng/{volterra.rs:233-270,fbm.rs:135-149}`, `discretization/{rough_heston.rs:240-279,rough_bergomi.rs:81-135,cheyette_rough.rs:100-157}`, `pricer/path_dependent/pricer.rs:280-286`**
    - `RiemannLiouvilleVolterra::generate` allocates two `Vec<f64>` (`dw`, `near`, lines 244-245) per path and indexes `far_weight[k - j]` backwards.
    - `CholeskyFbm::generate` traverses column-major `DMatrix` row-by-row (stride `n`, line 145).
    - `RoughHestonHybrid::step` computes `v_current.sqrt()` **3 times** per step (`lines 247, 268, 273`) plus `(1 - rho²).sqrt()` and `dt.sqrt()` on every step.
    - `RoughBergomiEuler::step` and `CheyetteRoughEuler::step` compute `xi(t)`/`sigma_base(t)`, `t.powf(2H)`, `sqrt(1 - rho²)`, and `sqrt(dt)` on every step of every path (no `prepare()`/`step_at()`).
    - `PathDependentPricer::for_each_sobol_path` (`pricer.rs:282`) eagerly constructs `PhiloxRng::with_stream(...)` (running 10 rounds of Philox `generate_block()`) on every Sobol path even when `payoff.needs_uniform_random() == false` (all `Asian` / `European` / `Lookback` paths!).

15. **`trees/{tree_framework.rs:151-187,hull_white_tree.rs:388,621,882}`, `rates/hw1f/mc.rs:159-207`, `closed_form/{vanilla.rs:296-309,barrier/pricing.rs:243-288}`**
    - `tree_framework::resolve_level` allocates up to 4 `Vec`s (`floors`, `caps`, `prices`, `frictions`) and runs 4 full passes on every step of `BinomialTree` & `ShortRateTree`.
    - `HullWhiteTree` computes `tree_df` (`exp`) twice during `calibrate()` (`lines 388, 621`) and again on every `backward_induction` (`line 882`, repeated ~20× per OAS solve) instead of caching node DFs.
    - `Hw1fPaths::simulate` (`rates/hw1f/mc.rs:160-207`) runs serially and re-generates the entire `PhiloxRng` + Box-Muller normal stream twice per antithetic pair (`for anti in 0..multiplicity`).
    - `bs_price_unchecked` (`vanilla.rs:296-308`) computes `norm_cdf(d1)` and `norm_cdf(d2)` and discards both on the `Put` branch (4 `erfc` calls instead of 2); `bs_price` computes `exp(-qT)` and `exp(-rT)` twice (validation + unchecked). `barrier_helper` (`barrier/pricing.rs:243-288`) eagerly computes all 4 terms `a, b, c, d` (12 transcendentals) when half the branches only return `a` or `c`.

---

### 1.4 Test Suite Constraints: Determinism, Tolerances, & Schema Contracts

Inspected `finstack-quant/models/tests/` (44 files, consolidated via `tests/main.rs`) and inline `#[cfg(test)]`:

| Constraint Category | Exact Test File & Lines | Enforced Contract | Refactoring Impact |
|---|---|---|---|
| **Bit-exact Heston probability & constants pin** | `tests/performance/heston_probabilities.rs:207-223, 572-586` (attached to `strip_pricer.rs:11-13`) | `assert_eq!(current.to_bits(), original.to_bits())` comparing `HestonStripPricer::probability` vs frozen `original_probability`; pins `HESTON_TAIL_DIAGNOSTIC_THRESHOLD == 1e-9`, `HESTON_TAIL_WINDOW_FRACTION == 0.1`, `HESTON_TAIL_LOG_TARGET == 27.631_021_115_928_547`. | **Hard pin**: Fusing `probability()` must either produce bit-identical `cos`/`sin` (`(-phi*log_strike).cos()` / `.sin()` or update the test adapter `current_probabilities` only if authorized). CF optimizations inside `HestonStripPricer::new` are checked via `original_public_call` (which calls `HestonStripPricer::new`) and `1e-9` convergence / `1e-6` QuantLib parity (`vol_models_quantlib_tests.rs:54`). |
| **LMM extreme overflow & drift bounds** | `tests/performance/lmm_extreme.rs:22-59`; `tests/performance/lmm.rs:208-225` | `lmm_extreme.rs` asserts exact finite `[0, 0]` and `[0, -1e160]` for `loadings ≈ 1e150 / 9e307`; `lmm.rs` enforces `512 * f64::EPSILON * scale + 1e-18` against `lmm_reference::drift` and exact `to_bits()` zero for dead/terminal forwards. | **Hard pin**: Reverse factor-tail contraction **must** include an overflow guard falling back to pairwise drift when any `accum[k]` or `out[i]` is non-finite. |
| **Brownian bridge bit-exact capture** | `tests/performance/brownian_bridge.rs:402-417` | Asserts `to_bits()` identity of captured times, states, payoffs, and `final_value`. | Any `SobolBridge` / `SobolPathStream` optimization must preserve exact increments and `PathState` updates (lazy `PhiloxRng` does this 100%). |
| **MC serial ≡ parallel & Philox KAT** | `monte_carlo/rng/philox.rs:280-287`; `monte_carlo/engine/pricing.rs:363-373`; `engine/tests.rs`; `benches/support/validity.rs:40-60` | Philox4x32-10 matches Random123 KAT `[0x6627e8d5, 0xe169c58d, 0xbc57ac4c, 0x9b00dbd8]`; `McEngine` serial == parallel bit-identical via fixed chunk merge tree (`adaptive_chunk_size` pure function of `num_paths`); `check_repeat` asserts `to_bits()` repeatability. | **Do NOT** change Philox counter/block layout, `adaptive_chunk_size`, or `OnlineStats::merge` reduction tree order. |
| **Portfolio loss Philox draw order** | `tests/portfolio_loss.rs:65-120` | `assert_eq!(first, second)`; `constant_recovery` == direct LGD bit-for-bit; `common_recovery` pins exact Philox draw order (`mixing u01`, then `factors`, then per-name default + recovery normals). | Keep exact RNG draw order; defer only the `sample_recovery()` math until `if latent <= threshold`. |
| **Kink smoothing & Binomial bit pins** | `trees/kink_smoothing.rs:302-309,438-451`; `trees/binomial_tree.rs:539`; `trees/short_rate_tree/tests.rs:1164` | Bit-exact equality on non-crossing levels and repeatability. | Zero-alloc `resolve_level` must invoke identical `smoothed_max`/`smoothed_call` arithmetic. |
| **QuantLib & Merton Golden tolerances** | `tests/vol_models_quantlib_tests.rs:34-63`; `tests/merton_reference_tests.rs:53-62`; `tests/sabr_golden.rs` | Closed-form BS/Black/Bachelier: `5e-9` rel; SABR: `1e-10` rel; Heston: `1e-6` rel; IV round-trip: `1e-8` abs; SVI: `1e-12` rel; Rough Heston H=0.499: `0.5%` rel; Black-Cox Merton: `5e-9`. | Every math simplification must stay well inside these tolerances (typically `< 1e-14`). |
| **Serde / JSON Schema wire contracts** | `tests/model_schema_contract.rs:1-242` (`json-schema` feature) | Validates serialized JSON against `finstack_quant_models::schema::ARTIFACTS` for `RatingScale`, `TransitionMatrix`, `GeneratorMatrix`, `MigrationSimulator`, `MasterScale`, `YieldPanel`, `YieldPca`, `DieboldLi`, `HullWhiteParams`, `HullWhite1FParams`, `RoughHestonFourierParams`, `SviParams`, `LiquidityProfile`, `PathPoint`, etc. (including `nalgebra::DMatrix` as `[data, nrows, ncols]`). | Any cached runtime fields added to serializable structs (e.g. jump tables on `MigrationSimulator` or `OnceLock`/cached data) **MUST** use `#[serde(skip)]` (and `#[schemars(skip)]` if `JsonSchema` is derived) so wire format & schema artifacts remain byte-identical! |
| **Workspace invariants** | `INVARIANTS.md` (§1.1–1.7) | `Money` uses `Decimal` + `Currency`; `NeumaierAccumulator` for mixed-sign/wide-range sums; finiteness validated before Kahan/Neumaier; no `unwrap`/`expect`/`panic`/`unsafe` outside `#[cfg(test)]`. | Keep `#[deny(clippy::unwrap_used, clippy::panic)]` and `NeumaierAccumulator` ordering in parallel reductions. |

---

## 2. Logic Chain

1. **Prior campaign gap creates immediate low-risk wins**: From `benchmarks/CORE_CASHFLOW_MODEL_PERFORMANCE.md:3-6,89-105`, zero optimizations landed in `finstack-quant-models` during the previous campaign. In particular, **LMM drift contraction (I5)** already demonstrated **−51% to −91%** speedups in Criterion confirmation runs and failed solely on an extreme-magnitude overflow (`lmm_extreme.rs`). Adding a zero-cost non-finite fallback (`if !accum_k.is_finite() || !out[i].is_finite()`) retains 100% of the proven `O(N·K)` speedup while matching pairwise drift bit-for-bit on extreme inputs.
2. **Transcendental hoisting & preparation dominate MC step kernels**: Comparing recorded F1 latencies (`european_pricer`: 22.7 ns/step vs `heston_qe_pricer`: 68.6 ns/step) with `qe_common.rs:76,280,284` and `exact_hw1f.rs:244-256` shows that both `QeHeston` (3 redundant `exp_m1` + 4 redundant `sqrt` per step) and `ExactHullWhite1F` (unprepared `theta_mean_contribution` with `exp`/`exp_m1`/binary-search per step) spend the majority of each step recomputing grid constants that depend only on `(process, step_index)`. Hoisting them into `prepare()`/`step_at()` requires zero algorithmic approximation.
3. **Tall-skinny SVD dominates LSMC regression scaling**: In `monte_carlo/pricer/lsq.rs:48` and `rates/hw1f/lsmc.rs:100`, calling `nalgebra::DMatrix::svd(true, true)` on `n × k` (`n >> k`, `k ∈ [3, 6]`) performs full `n`-row Householder bidiagonalization + `n × k` `U` accumulation. By Golub & Van Loan §5.4.5 (Chan R-SVD), thin Householder QR (`Q^T [X | y]` without forming `Q`) + `k × k` SVD has the **exact same singular values `Σ`**, exact same condition number `κ(R) = κ(X)` (never squaring `κ` like normal equations), and exact same relative singular-value cutoff, while reducing SVD work from `O(n·k²)` + `U` allocation to `O(k³)`.
4. **Unbenchmarked modules hide the highest algorithmic multipliers**: Because 6 entire modules (`trees`, `pde`, `volatility`, `correlation`, `rates`, and non-migration `credit`) have **zero** crate-level Criterion benchmarks, glaring `O(steps³)` inner-loop `exp()` calls (`two_factor_rates_credit/pricing.rs:263`), 1M-path per-path heap allocations + `sqrt(ρ)/sqrt(ρ)` cancellation (`correlation/portfolio_loss.rs:653-685`), 2× PDE operator assembly + unfactored repeated Thomas solves (`pde/{stepper,adi,exercise}.rs`), and serial uncached `RoughHestonFourierParams` (`volatility/rough_heston.rs:704`) escaped detection. Adding targeted Criterion benchmarks for these 6 modules first is essential to measure and lock in gains.
5. **Heston Fourier requires attacking CF cost, not just strike phase**: `CORE_CASHFLOW_MODEL_PERFORMANCE.md:105` confirms profiling closed `I6` because strike-phase reuse alone is dwarfed by CF preparation on scalar calls (`heston_fourier_scalar_batch/1` = 1.337 ms). Optimizing `heston_pj_characteristic_function` (`volatility/heston.rs:366-465`: 5 `hypot` calls + 2 redundant complex divisions per node × 24,000 calls/strike) attacks the true dominant cost, while exposing a public `heston_call_prices_fourier` strip API unlocks 20×–100× gains for multi-strike smiles.

---

## 3. Caveats

1. **No live Criterion profiling executed in this turn**: Release benchmark binaries were not prebuilt in `target/release/deps/`; latency citations (`57.13 ms`, `86.47 ms`, `38.75 ms`, `193.75 ms`, `1.337 ms`, `342.78 ms`, etc.) come verbatim from the pinned repo artifact `benchmarks/core-cashflow-model-performance-results.json` (measured on Apple M-series arm64, Rust 1.97.1 / LLVM 22.1.6). Linux x86_64 timings and speedup ratios must be measured fresh before/after each optimization slice.
2. **Bit-exact pin in `tests/performance/heston_probabilities.rs:211`**: Changing `HestonStripPricer::probability` from `(-i * phi * log_strike).exp()` to `sin_cos()` may differ by 1 ULP on `-0.0` or across libm implementations and trip `assert_eq!(current.to_bits(), original.to_bits())`. Either verify bit-exactness with `(theta.cos(), theta.sin())` (skipping `(0.0).exp()`) or scope Heston scalar work first to `heston_pj_characteristic_function` (which is tested against `1e-9`/`1e-6` tolerances, not `original_probability` bit identity).
3. **Serde / JSON Schema compatibility**: Any optimization adding precomputed lookup tables (e.g., jump table on `MigrationSimulator`, cached node DFs on `HullWhiteTree` if ever serialized) MUST mark derived caches `#[serde(skip)]` (and rebuild on `TryFrom<*Wire>`), verified by `tests/model_schema_contract.rs` and `mise run gen-check`.
4. **Cross-crate consumer impacts**: `valuations` crates (e.g. `mc_lmm_consumer/*`, callable bond/loan pricers using `RatesCreditTree` / `HullWhiteTree`, local-vol pricing using `LocalVolSurface::calibrate`, Heston PDE/Fourier) are the primary end-to-end consumers of `finstack-quant-models`; changes to public signatures (e.g., exposing public `heston_call_prices_fourier` or `ExactMultiGbm::prepare`) must check `finstack-quant-py/parity_contract.toml` and `AGENTS.md` binding-parity rules.
5. **Unexplored micro-details**: Individual credit workout/LGD/PD helpers (`credit/lgd/*`, `credit/pd/*`, `credit/liability_management.rs`), `rates/dtsm/*` (small panel PCA/Diebold-Li), and `credit/merton/calibration.rs` (128-point CDS scan + Brent) were surveyed at module level and deprioritized relative to the 15 compute-heavy numerical engines above because their per-call iteration counts are small.

---

## 4. Conclusion & Actionable Plan

### 4.1 Recommended New Benchmarks (Close All 6 Module Gaps First)

Before editing `src/`, add **6 focused Criterion targets** (registered in `finstack-quant/models/Cargo.toml`, following `benches/support/validity.rs` preflight conventions) and repair **2 minor gaps in existing benches**:

| New Target / Edit | Criterion Groups & Workloads | Code Paths Covered | Why It Matters |
|---|---|---|---|
| **1. `benches/pde_solvers.rs`** | `pde_1d_european/{100x100,200x200}`, `pde_1d_american_penalty/{100x100,200x200}`, `pde_2d_heston_adi/{60x30x50,100x50x100}` | `Solver1D::march_theta`, `march_american`, `EarlyExercise::penalized_solve`, `Solver2D`/`McsStepper` | Zero PDE coverage today; validates Thomas pre-factoring, buffer reuse, and y-slice direct ops. |
| **2. `benches/trees.rs`** | `binomial_american/{200,500,1000}`, `hull_white_calibrate_and_price/{50,100}`, `rates_credit_2f/{25,50,100}` | `BinomialTree` + `resolve_level`, `HullWhiteTree` calibrate + backward induction, `RatesCreditTree::price_with_node_coupons` | Zero tree coverage today; `RatesCreditTree` is `O(steps³)` and backs callable credit bonds/loans. |
| **3. `benches/volatility_models.rs`** | `rough_heston_fourier/{1m,1y}`, `local_vol_calibrate/{5x15,10x21}`, `sabr_calibrate_smile/{9,21}`, `implied_vol_batch/{1000}` | `RoughHestonFourierParams::price_european`, `LocalVolSurface::calibrate`, `SabrCalibrator`, `implied_vol_black`/`bachelier` | Captures the heaviest non-MC calibration & rough-vol Fourier workloads. |
| **4. `benches/correlation_credit.rs`** | `portfolio_loss_mc/{125x10000_gaussian,125x10000_student_t,125x10000_corr_recovery}`, `student_t_copula_integrate`, `generator_from_transition/{8,15}` | `simulate_portfolio_loss`, `StudentTCopula::integrate_fn`, `GeneratorMatrix::from_transition_matrix` | Benchmarks 1M-path VaR/ES engine and Schur `matrix_log` generator extraction. |
| **5. `benches/rates_hw1f.rs`** | `hw1f_mc_pricer/{4096_antithetic}`, `hw1f_lsmc_callable/{2048x10ex,4096x20ex}` | `Hw1fPaths::simulate`, `Hw1fLsmcPricer::price` + `Policy::fit` | Benchmarks callable rate exotic LSMC and antithetic HW1F path generation. |
| **6. `benches/closed_form.rs`** | `bs_call_put_batch/10000`, `barrier_batch/10000`, `asian_tw_times/{12,252}` | `bs_price_unchecked`, `barrier_helper`, `arithmetic_asian_tw_price_times` | Locks down analytical option pricing hot paths used inside calibrations and Greeks. |
| **7. Existing bench polish** | `benches/fourier_pricing.rs`: fix stale `cos_strip`/128-term comment, add `Throughput::Elements`, add `merton_jump_cos_price` + `vg_cos_price`; `benches/mc_hot_paths.rs`: add parallel MC & continuous `BarrierOptionPayoff` / `RoughBergomiEuler` cases using existing `support/fixtures.rs` helpers. | Eliminates dead fixtures in `support/fixtures.rs` and covers parallel scaling + jump/VG COS. | |

### 4.2 Recommended Optimization Implementation Sequence (Disjoint, High-ROI Batches)

1. **Wave 1 — Benchmarked MC Core (Highest Immediate Measured ROI)**:
   - **W1a**: Overflow-guarded `O(N·K)` reverse-tail `LmmProcess::compute_drift` + `LmmPredictorCorrector` diffusion caching (`lmm.rs`, `lmm_predictor_corrector.rs`).
   - **W1b**: `QeHeston` / `QeCir` interval-constant hoisting (`3× exp_m1` + `4× sqrt` eliminated in `qe_common.rs`, `qe_heston.rs`, `qe_cir.rs`).
   - **W1c**: `ExactHullWhite1F::prepare` + `step_at` using `Vec<HullWhiteStep>` (`exact_hw1f.rs`).
   - **W1d**: Chan R-SVD (Householder QR + `K×K` SVD) in `lsq.rs` + `LsmcEngine` prepared `ExactGbm`, `step_dfs` LUT, and single-pass `design` reuse (`lsmc/{engine,pricer}.rs`).
   - **W1e**: `ExactMultiGbm` preparation + reusable `PathState` in `PathScratch` (`exact.rs`, `engine/{simulation,pricing}.rs`, `traits.rs`) + lazy `PhiloxRng` in `SobolPathStream` (`path_dependent/pricer.rs`) + `Volterra`/`CholeskyFbm`/`RoughHeston`/`RoughBergomi` step hoisting.
2. **Wave 2 — Fourier, Credit Migration & Liquidity (Benchmarked Non-MC)**:
   - **W2a**: `heston_pj_characteristic_function` `norm_sqr` & algebraic simplification (`volatility/heston.rs`) + optional public batch strip API (`closed_form/heston/fourier_prices.rs`).
   - **W2b**: `MigrationSimulator` precomputed row-major jump table (`credit/migration/simulation.rs`, `#[serde(skip)]` or built per call).
   - **W2c**: `amihud_illiquidity` safe-exponent SIMD fast path (`liquidity/estimators.rs`).
3. **Wave 3 — High-Impact Unbenchmarked Engines (After Adding New Benches)**:
   - **W3a**: `RatesCreditTree` `O(steps³)` `df` and hazard hoisting (`trees/two_factor_rates_credit/pricing.rs`) + zero-alloc `tree_framework::resolve_level` + `HullWhiteTree` DF cache.
   - **W3b**: `simulate_portfolio_loss` zero-alloc factors, fused `β·Z`, static copula dispatch, and deferred `sample_recovery` (`correlation/portfolio_loss.rs`).
   - **W3c**: `RoughHestonFourierParams` solver caching, buffer reuse, and deterministic Rayon parallelization (`volatility/rough_heston.rs`).
   - **W3d**: `Solver1D`/`EarlyExercise`/`McsStepper` buffer reuse, operator carry-forward, pre-factored Thomas solves, direct y-slices (`pde/*`), and `LocalVolSurface` `Bucket::convection` dedupe (`volatility/local_vol_calibration.rs`).
   - **W3e**: `Hw1fPaths` paired antithetic stepping + `Hw1fLsmcPricer` Chan R-SVD & flat snapshot storage (`rates/hw1f/{mc,lsmc}.rs`) + `bs_price_unchecked`/`barrier_helper` dead-branch elimination (`closed_form/*`).

---

## 5. Verification Method

All observations and future optimization slices can be independently verified using the project's canonical `mise` tasks (per `AGENTS.md`):

1. **Verify crate lint & full `finstack-quant-models` test suite** (including all determinism, QuantLib golden, Merton golden, SABR golden, schema contract, and LMM/Heston performance-oracle gates):
   ```sh
   mise run rust-lint-crate -- finstack-quant-models
   mise run rust-test-crate -- finstack-quant-models
   ```
2. **Targeted verification of hard numerical/determinism/schema pins**:
   ```sh
   mise run rust-test-filter -- finstack-quant-models lmm_extreme
   mise run rust-test-filter -- finstack-quant-models performance_lmm
   mise run rust-test-filter -- finstack-quant-models heston_probabilities
   mise run rust-test-filter -- finstack-quant-models portfolio_loss
   mise run rust-test-filter -- finstack-quant-models model_schema_contract
   mise run rust-test-filter -- finstack-quant-models vol_models_quantlib
   mise run rust-test-filter -- finstack-quant-models rates_credit_tree
   ```
3. **Verify benchmark smoke correctness & record before/after baselines**:
   ```sh
   mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --test
   mise run rust-bench-crate -- finstack-quant-models mc_scaling --test
   mise run rust-bench-crate -- finstack-quant-models fourier_pricing --test
   mise run rust-bench-crate -- finstack-quant-models migration_matrix --test
   mise run rust-bench-crate -- finstack-quant-models liquidity --test
   # For timing comparisons:
   mise run rust-bench-crate -- finstack-quant-models <target> --save-baseline before
   # (apply change)
   mise run rust-bench-crate -- finstack-quant-models <target> --baseline before
   ```
4. **Invalidation conditions**:
   - Any non-finite drift/step in `tests/performance/lmm_extreme.rs` invalidates an LMM drift refactor.
   - Any `to_bits()` mismatch in `tests/performance/heston_probabilities.rs`, `tests/performance/brownian_bridge.rs`, or serial-vs-parallel `McEngine` tests invalidates bit-exactness claims.
   - Any schema diff in `tests/model_schema_contract.rs` or `mise run gen-check` invalidates serialization-transparent caching.
   - Any benchmark showing `< 10%` median reduction or regressing a control workload should be reverted rather than kept for speculative complexity (`AGENTS.md`, `CORE_CASHFLOW_MODEL_PERFORMANCE.md`).
