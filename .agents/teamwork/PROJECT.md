# Project: `finstack-quant-models` Performance Optimization & Benchmark Expansion

## Objective
Optimize the `finstack-quant-models` crate (`finstack-quant/models/`) performance against Criterion benchmarks and add comprehensive additional benchmarks covering all unbenchmarked domain modules and hot paths, while preserving 100% of numerical accuracy, determinism, bit-pin, schema, lint, and cross-language invariants.

- **Original Request**: `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/ORIGINAL_REQUEST.md`
- **Survey Evidence**:
  - Explorer 1 (Architecture, Inventory, Dependents, Benchmark Gaps): `.agents/teamwork/teamwork_preview_explorer_survey_1/handoff.md`
  - Explorer 2 (Deep Numerical Engine Performance Audit): `.agents/teamwork/teamwork_preview_explorer_survey_2/handoff.md`
  - Explorer 3 (Benchmarks, Full-Module Audit & Test/Schema Constraints): `.agents/teamwork/teamwork_preview_explorer_survey_3/handoff.md`

---

## Architecture

### Crate & Dependency Boundaries
- Target crate: `finstack-quant-models` (`finstack-quant/models/`, 286 `.rs` files / 127,923 LOC across 11 domain modules + 4 root files).
- Dependencies: ONLY `finstack-quant-core` and `finstack-quant-cashflows` (plus workspace external crates: `nalgebra`, `statrs`, `libm`, `num-complex`, `smallvec`, `indexmap`, `serde`, `schemars` [optional `json-schema`], target-gated `rayon` under `#[cfg(not(target_arch = "wasm32"))]`).
- Downstream consumers (17 workspace crates): umbrella `finstack-quant`, 9 `valuations` crates, `calibration`, `scenarios`, `attribution`, `statements-analytics`, `portfolio`, `finstack-quant-py`, `finstack-quant-wasm`.
- **No new Cargo features** (keep only `json-schema` in `default`).
- **No unnecessary public API / wire-schema breaking changes**: optimize internals so all 112 model schemas (`finstack-quant/models/schemas/`), 15 public traits, and Python/WASM parity (`finstack-quant-py/parity_contract.toml`) remain intact. Any cached runtime field added to a serializable struct MUST use `#[serde(skip)]` (and `#[schemars(skip)]` if `JsonSchema` is derived) and rebuild cleanly on deserialization / `TryFrom`.

### Code Layout
- `finstack-quant/models/Cargo.toml` — manifest and `[[bench]]` declarations (`autobenches = false`, `harness = false`)
- `finstack-quant/models/benches/` — Criterion 0.8 benchmarks (`support/{fixtures,validity}.rs` + 5 existing targets + 6 new targets) and `benches/README.md`
- `finstack-quant/models/src/monte_carlo/` — MC engine, processes, discretizations, RNG/fBM/Volterra, payoffs, pricers (LSMC, LSQ, path-dependent/Sobol), Greeks, simulate
- `finstack-quant/models/src/pde/` — 1D (`Solver1D`, `ThetaStepper`, `TridiagonalOperator`, `EarlyExercise`) & 2D (`Solver2D`, `McsStepper`, `Operators2D`, `HestonPde`) finite-difference solvers
- `finstack-quant/models/src/trees/` — `BinomialTree`, `tree_framework`, `kink_smoothing`, `HullWhiteTree`, `short_rate_tree`, `two_factor_rates_credit`
- `finstack-quant/models/src/volatility/` — Heston CF, Rough Heston Fourier, SABR expansion & calibration, SVI, implied vol, local vol & Dupire calibration, FX delta surface, arbitrage, variance replication, VolSource
- `finstack-quant/models/src/closed_form/` — BS/Black/Bachelier/Asian/Barrier/Lookback/Quanto/IV & `heston/{fourier_prices,strip_pricer}`
- `finstack-quant/models/src/fourier/` — COS method (`bs_cos_price`, `merton_jump_cos_price`, `vg_cos_price`, `Law`)
- `finstack-quant/models/src/rates/` — `hull_white`, `clock`, `hw1f/{mc,lsmc,fitted,curve}`, `dtsm/{diebold_li,pca}`
- `finstack-quant/models/src/correlation/` — copulas (`gaussian`, `student_t`, `multi_factor`, `random_factor_loading`), `latent_factor`, `recovery`, `portfolio_loss`
- `finstack-quant/models/src/credit/` — `migration`, `merton`, `pool/{default,prepayment,correlation}`, `toggle_exercise`, `lgd`, `pd`, `scoring`, `recovery_waterfall`, etc.
- `finstack-quant/models/src/liquidity/` — `estimators` (`roll_effective_spread`, `amihud_illiquidity`), `almgren_chriss`, `kyle`, `impact`, `lvar`
- `finstack-quant/models/tests/` — consolidated `models` integration test target (`tests/main.rs`) + frozen performance regression panels (`tests/performance/{lmm,lmm_extreme,lmm_reference,brownian_bridge,heston_probabilities}.rs`)

---

## Feature Inventory

Every feature/module discovered across Survey Explorers 1, 2, and 3 is assigned a milestone (zero unassigned entries):

| # | Feature / Module Area | Description | Milestone | Source |
|---|---|---|---|---|
| 1 | Existing Benchmarks Audit & Polish (`fourier_pricing`, `migration_matrix`, `liquidity`, `mc_hot_paths`, `mc_scaling`) | Preserve all 64 existing Criterion IDs; fix stale `fourier_pricing.rs`/`benches/README.md` doc drift + add `Throughput::Elements`; add Merton/VG COS, `generator_from_transition`/`projection_exp_qt`, and Almgren-Chriss/Kyle cases; fix stale `models/README.md` feature note | M0 (E2E Bench Track) | Survey 1, 3 |
| 2 | New Criterion Target: `pde_solvers` | Opaque-box benchmarks for 1D BS European/American penalty PDE, 2D Heston ADI PDE, and 1D Thomas kernel with validity preflight | M0 (E2E Bench Track) | Survey 1, 3 |
| 3 | New Criterion Target: `tree_pricing` | Opaque-box benchmarks for Binomial American/Bermudan, Hull-White trinomial calibrate+price, Short-Rate trees (Ho-Lee/BDT/BK), and 2F Rates-Credit tree (calibrate/price/sample) | M0 (E2E Bench Track) | Survey 1, 3 |
| 4 | New Criterion Target: `volatility_models` | Opaque-box benchmarks for SABR smile & calibration, SVI calibration, implied-vol batch (Black/Bachelier), LocalVol calibration, Rough Heston Fourier, arbitrage checks, FX delta surface, variance replication | M0 (E2E Bench Track) | Survey 1, 3 |
| 5 | New Criterion Target: `closed_form_and_rates` | Opaque-box benchmarks for BS/Black/Bachelier batch, Asian/Barrier/Lookback/Quanto exotics, analytic HW1F bond option/Jamshidian swaption, `Hw1fMcPricer`/`Hw1fLsmcPricer`, and DTSM Diebold-Li/PCA | M0 (E2E Bench Track) | Survey 1, 3 |
| 6 | New Criterion Target: `correlation_and_credit` | Opaque-box benchmarks for Copula conditional PD (Gaussian/Student-t/RFL/MultiFactor), `simulate_portfolio_loss` (serial/parallel/Student-t/correlated recovery), Merton calibrate/PD/simulate, credit pool default/prepay, toggle/LGD/waterfall | M0 (E2E Bench Track) | Survey 1, 3 |
| 7 | New Criterion Target: `mc_extended` | Opaque-box benchmarks for parallel Rayon MC scaling, unbenchmarked payoffs (Asian/Barrier/Lookback/Autocallable/Cliquet/RangeAccrual), unbenchmarked processes (Rough Bergomi, Cheyette Rough, Schwartz-Smith, CIR QE, LocalVol, CreditLine), LRM/CRN Greeks, `simulate_paths`, and `CholeskyFbm` | M0 (E2E Bench Track) | Survey 1, 3 |
| 8 | Clean `pre-opt` Baseline Freeze (`TEST_INFRA.md` & `TEST_READY.md`) | Capture & archive clean unmodified `--save-baseline pre-opt` timings on all 11 targets before any `src/` edits; publish `.agents/teamwork/TEST_READY.md` | M0 (E2E Bench Track) | Survey 1, 2, 3 |
| 9 | LMM Drift & Predictor-Corrector (`monte_carlo/process/lmm.rs`, `discretization/lmm_predictor_corrector.rs`) | Hoist `vol_period(t)` out of O(N²) loop, overflow-guarded O(N·K) reverse factor-tail contraction (`max_weight <= 1e100 && max_loading <= 1e100` + non-finite fallback to pairwise passing `lmm_extreme.rs` & `lmm.rs`), deduplicate predictor/corrector `lam`/`diff_sum`/`lam_sq`/`m_curr` | M1 | Survey 1, 2, 3 |
| 10 | Rough Heston Hybrid & Volterra / fBM / Rough Vol (`monte_carlo/discretization/{rough_heston,rough_bergomi,cheyette_rough}.rs`, `rng/{volterra,fbm}.rs`) | Fold `noise_weight` into `work[step]`, uniform 1D reversed Toeplitz lag kernel (510 KB → 2 KB L1), deduplicate `v_current.sqrt()`; zero-alloc `RiemannLiouvilleVolterra::generate` + `far_weight_rev` forward zip; row-major `CholeskyFbm`; `prepare()`/`step_at()` for `RoughBergomiEuler`/`CheyetteRoughEuler` | M1 | Survey 2, 3 |
| 11 | Shared SVD LSQ & LSMC Engine (`monte_carlo/pricer/lsq.rs`, `pricer/lsmc/{engine,pricer}.rs`) | Chan's thin Householder QR (in-place `Q^T y`, no `Q` materialization) + `k×k` SVD in `solve_least_squares`; `LsmcEngine` prepared `ExactGbm`, `step_dfs` LUT, single-pass `design` reuse | M1 | Survey 2, 3 |
| 12 | `QeHeston`, `QeCir`, `ExactHullWhite1F` (`monte_carlo/discretization/{qe_common,qe_heston,qe_cir,exact_hw1f}.rs`) | Hoist 3× `exp_m1()` + `sqrt(integrated_decay)` + `a_times_sigma` + `one_minus_rho_sq` + `sqrt_a` into `QeHeston`/`QeCir` prepared constants; wire `Vec<HullWhiteStep>` into `ExactHullWhite1F::prepare`/`step_at` (preserving process-match cache check & bit-identity) | M1 | Survey 2, 3 |
| 13 | MC Engine `PathState` Reuse, `ExactMultiGbm`, `Payoff` Round-Trip & Sobol Aux RNG (`monte_carlo/{engine,traits,discretization/exact,pricer/path_dependent,rng/philox}.rs`) | Hoist `PathState` into `PathScratch` with capacity-preserving reset; `ExactMultiGbm::prepare`/`step_at`; eliminate per-path `Money` float↔ASCII round-trip on normal-range ITM payoffs (preserving exact overflow/tiny-zeroing contract & public API parity); lazy `PhiloxRng` block in `SobolPathStream` + skip unused `process.metadata()` | M1 | Survey 2, 3 |
| 14 | 1D & 2D PDE Solvers (`pde/{stepper,solver,exercise,adi,operator,operator2d}.rs`) | Reuse scratch `Vec`s across 1D steps (preserving `STEPPER_PIN`/`LINUX_STEPPER_PIN` exact bits); carry `op_to` → next `op_from`; 2D `McsStepper` pre-factored tridiagonal LU per constant `alpha`, skip wasted `apply_x`/`apply_y` on damping halfsteps, direct contiguous y-slices | M2 | Survey 2, 3 |
| 15 | Lattice Trees (`trees/{two_factor_rates_credit/pricing,binomial_tree,tree_framework,hull_white_tree,short_rate_tree/*}.rs`) | `RatesCreditTree` hoist O(N³) `df`, `p_h`, `p_surv`, `sqrt(p*(1-p))` to O(N²) + fold buffer reuse; `BinomialTree` `Vec<u8>` replacing `FxHashSet` (preserving `binomial_tree_prices_are_bit_pinned`); zero-alloc `tree_framework::resolve_level` fast path (preserving `kink_smoothing` bits); `HullWhiteTree` per-node DF cache | M2 | Survey 2, 3 |
| 16 | COS Fourier Pricer (`fourier/{cos,law}.rs`) | Skip 50% dead odd iterations for `Law::Gaussian`, hoist `(-ell).exp_m1()` & `gap.exp()`, compute `log_modulus.exp()` once, `(0.5*z).sin_cos()`, deduplicate `a.exp_m1()`/`a.exp()` in `Law::Merton` | M3 | Survey 2, 3 |
| 17 | Heston Fourier CF & Scalar Pricer (`volatility/heston.rs`, `closed_form/heston/{strip_pricer,fourier_prices}.rs`) | Replace 5 `hypot` calls with `norm_sqr`/`L∞` fast guards, reuse `scaled_g = scaled_difference / g_denom`, direct `i*phi` div, zero-node skip, reuse discounted spot/strike, streaming single-strike path — **strictly passing** `tests/performance/heston_probabilities.rs` (including `--ignored` bit-pin checks!) | M3 | Survey 2, 3 |
| 18 | Rough Heston Fourier, Local Vol Calibration & Volatility Hot Paths (`volatility/{rough_heston,local_vol_calibration,sabr/*,svi,implied,source}.rs`) | Cache `FractionalRiccatiSolver` per `time_level`, reuse `(d, f_vals)` buffers, reversed `history_weights` zip, hoist loop-invariant complex divs & `norm_sqr`, deterministic Rayon over frequency nodes; eliminate duplicate `diffusion()` call in `LocalVolSurface` `Bucket::convection`; check SABR/SVI/implied-vol bottlenecks from M0 baseline | M3 | Survey 2, 3 |
| 19 | Closed-Form Pricers (`closed_form/{vanilla,barrier/pricing,asian,black,bachelier,lookback,quanto}.rs`) | Eliminate unused `norm_cdf` calls for puts & duplicate `exp(-qT)`/`exp(-rT)` in `bs_price_unchecked`/`bs_price`; eliminate unused branch computation in `barrier_helper`; check `bs_price_many`/`asian`/`lookback` against M0 baseline | M3 | Survey 3 |
| 20 | Credit Migration & Credit Models (`credit/migration/simulation.rs`, `credit/{merton/*,pool/*,toggle_exercise,lgd/*}.rs`) | Precompute row-major `lambda` + sparse `(cum_prob, dest)` jump table (`#[serde(skip)]`, schema-transparent), O(1) absorbing-state shortcut in `empirical_matrix`; check Merton/pool/toggle hotspots from M0 baseline | M4 | Survey 2, 3 |
| 21 | Liquidity Estimators (`liquidity/{estimators,almgren_chriss,kyle}.rs`) | SIMD-friendly direct `r.abs() / v` fast path in `amihud_illiquidity` for normal finite range `[1e-100, 1e100]` with `frexp`/`ldexp` fallback; 2-pass fused finiteness+mean + slice-zipped covariance in `roll_effective_spread` | M4 | Survey 2, 3 |
| 22 | Portfolio Credit-Loss & Copulas (`correlation/{portfolio_loss,copula/*,latent_factor}.rs`) | Per-chunk reusable `factors` scratch (zero per-path allocs), static copula dispatch fusing `β·Z` (no `/sqrt(rho)`*`sqrt(rho)` or vtable), precompute `(1-rho).sqrt()`, defer `sample_recovery` inside `if latent <= threshold` preserving **exact Philox draw order**; check copula quadrature hotspots from M0 baseline | M4 | Survey 2, 3 |
| 23 | Rates HW1F Engines & Analytic/DTSM (`rates/hw1f/{mc,lsmc}.rs`, `rates/{hull_white,dtsm/*}.rs`) | Advance primary+antithetic pairs from single RNG draw in `Hw1fPaths::simulate`; Chan's thin QR-SVD in `Policy::fit` + flattened `Snapshot::basis` storage in `Hw1fLsmcPricer` | M4 | Survey 2, 3 |
| 24 | Final Verification, Cross-Crate Consumer Benches, Tier-5 Adversarial Hardening & Full Gate | Re-benchmark all 11 `models` targets vs `pre-opt` + key downstream consumer benches (`valuations`/`calibration`); Phase 1 full E2E/test/slow-test pass; Phase 2 Tier-5 white-box adversarial verification & edge-case coverage hardening; `mise run all-fmt`, `mise run all`, `check_loc.py`, whole-project Forensic Audit | M5 (Final Milestone) | Survey 1, 2, 3 |

---

## Milestones

Sequential execution on the shared Cargo workspace avoids concurrent crate compile collisions, `git diff` contamination across audits, and CPU contention during Criterion benchmarking (while running parallel Explorers and parallel `[2 Reviewers + 2 Challengers + 1 Forensic Auditor]` verification waves inside every milestone):

| # | Name | Scope & Exclusive File Ownership | Dependencies | Status | Sub-Orch Conv ID |
|---|---|---|---|---|---|
| **M0** | **E2E Benchmark Suite & Pre-Opt Baseline Freeze** | Build 6 new Criterion targets (`pde_solvers`, `tree_pricing`, `volatility_models`, `closed_form_and_rates`, `correlation_and_credit`, `mc_extended`) + targeted additions to `fourier_pricing`, `migration_matrix`, `liquidity`; fix stale `benches/README.md` & `models/README.md`; run `--test` on all 11 targets; freeze `--save-baseline pre-opt` on unmodified `src/`; publish `.agents/teamwork/TEST_INFRA.md` & `.agents/teamwork/TEST_READY.md`. **Outputs**: 11 targets / 172 IDs (64 preserved + 108 new), 0 `src/` edits, `pre-opt` SHA-256 `b7ff5287...`, 5/5 Gate PASS. | none | DONE | `91d35df910f5a07e3297818f8efe2705` |
| **M1** | **Monte Carlo & Linear Algebra Optimization** | Optimize `finstack-quant/models/src/monte_carlo/**` (Features #9–#13). **Outputs**: 53 files strictly under `src/monte_carlo/**`, 5/5 Gate PASS (Iter 2), `1.707×` geomean across 75 cases (`72/75` faster, max `10.47×` LMM, `0` regressions), `2,136/2,136` crate tests + `23/23` slow + `2/2` LMM consumer + `75/75` bench `--test` PASS, `pre-opt` canonical SHA-256 `f9ffe12f...` verified immutable. | M0 | DONE | `150348c5ee6d22d1f95237607ef88f98` (`sub_orch_m1_mc_gen2`) |
| **M2** | **PDE & Tree Solvers Optimization** | Optimize `finstack-quant/models/src/pde/**` and `finstack-quant/models/src/trees/**` (Features #14–#15). **Outputs**: `21/21` benches improved vs `pre-opt` (`0` regressions; `pde_solvers` `-32.9%` to `-79.4%`, `tree_pricing` `-27.3%` to `-81.8%`), `2,144/2,144` crate tests + `23/23` runnable slow tests + all bit-pins (`stepper_bit_pin`, `binomial_tree_prices_are_bit_pinned`, `short_rate_tree_prices_are_bit_pinned`, `kink_smoothing`, `barrier_pde_stepper_bit_pin`) PASS, `pre-opt` SHA-256 `7308e127...` immutable. | M1 | DONE | `b85f3e02f2d60ae7c1c0521a9a2a2aa6` (`sub_orch_m2_pde_trees`) |
| **M3** | **Volatility, Closed-Form & Fourier Optimization** | Optimize `finstack-quant/models/src/volatility/**`, `finstack-quant/models/src/closed_form/**`, `finstack-quant/models/src/fourier/**` (Features #16–#19). **Outputs**: Zero regressions vs `pre-opt` on quiet host (`cos_batch/*` -75.4% to -79.6%, `cos_merton_jump/*` -46.4% to -48.1%, `cos_vg/*` -25.0% to -33.5%, `heston_fourier_scalar_batch/{1,16,64}` -7.1% to -14.8%, `implied_vol_batch/{black_64,bachelier_64}` -79.7% / -82.2%, `local_vol_calibration/2x5` -56.9%, `rough_heston_fourier/atm_1y` -91.6%, `closed_form_batch/{bs_price_many_256,bs_greeks_many_256,bs_implied_vol_64}` -58.4% / -54.8% / -81.6%, `asian_tw_252` -13.6%, `barrier_64` -30.9%); 7/7 `mise run slice-gate` stages, `equal_spacing_asian_prices_are_bit_stable`, `ccm_heston_probability_panel --slow`, `vol_models_quantlib_tests`, `sabr_golden`, and 23/23 runnable slow tests PASS. | M2 | DONE | — |
| **M4** | **Rates, Correlation, Credit & Liquidity Optimization** | Optimize `finstack-quant/models/src/rates/**`, `finstack-quant/models/src/correlation/**`, `finstack-quant/models/src/credit/**`, `finstack-quant/models/src/liquidity/**` (Features #20–#23). **Outputs**: Zero touched regressions vs `pre-opt` (`rates_hw1f_engines/{mc_tarn_2048_20q,lsmc_callable_2048_12q}` -48.9% / -12.4%, `copula_conditional_pd/{gaussian,student_t,rfl,multi_factor}_125` -17.9% / -29.4% / -56.2% / -15.2%, `portfolio_loss_mc/125x5000_{gaussian_serial,gaussian_parallel,student_t_parallel,corr_recovery_parallel}` -54.8% / -58.6% / -42.1% / -39.0%, `merton_credit/{calibrate_from_equity_64,default_prob_term_20,simulate_2000x52}` -17.3% / -14.2% / -25.5%, `credit_pool/per_name_100_60m` -50.3%, `credit_toggle_lgd_waterfall/{nested_mc_toggle_1000,workout_lgd_100}` -34.4% / -9.6%, `migration/*` -15.1% to -78.0%, `generator_from_transition/*` -14.4% / -34.7%, `projection_exp_qt/*` -18.5% / -24.8%, `models_liquidity_estimators/{roll,amihud,kyle}_16384` -77.1% / -70.4% / -71.3%, `almgren_chriss_trajectory/{20,252}_steps` -33.4% / -32.1%); 7/7 `mise run slice-gate` stages, `rust-test-crate`, `model_schema_contract`, `merton_reference_tests`, and 23/23 runnable `--slow` tests PASS. | M3 | DONE | — |
| **M5** | **Final Milestone: E2E/Bench Pass, Tier-5 Adversarial Hardening & Full Gate** | **Phase 1**: Full Criterion before/after comparison across all 11 `models` targets (`--baseline pre-opt`) + key downstream consumer benches (`valuations`/`calibration`) + 100% pass on `rust-test-crate --slow`, `mise run all-fmt`, `mise run all`, `scripts/check_loc.py`. **Phase 2 (Tier-5)**: White-box adversarial Challengers inspect all modified code & tests to hunt numerical/edge-case/determinism/overflow/regression gaps and harden tests until zero gaps remain, followed by whole-project Forensic Audit. | M4 | PLANNED | — |

---

## Interface Contracts & Invariants (Hard Guardrails)

### Public API, Trait & Wire-Schema Stability
1. **15 Public Traits (signatures immutable unless strictly backward-compatible defaulted methods checked against docs/parity)**:
   - `monte_carlo`: `RandomStream`, `StochasticProcess`, `ProcessMetadata`, `ProportionalDiffusion`, `Discretization<P>`, `Payoff`, `BasisFunctions`, `FractionalNoiseGenerator`
   - `rates::hw1f`: `ExerciseBoundaryPayoff`
   - `pde`: `PdeProblem1D`, `PdeProblem2D`
   - `trees`: `TreeValuator`
   - `correlation`: `Copula`
   - `credit::pool`: `StochasticDefault`, `StochasticPrepayment`
2. **112 Model JSON Schemas (`finstack-quant/models/schemas/`)**: Wire representations MUST remain byte-identical (`tests/model_schema_contract.rs` & `mise run gen-check`). Any cached lookup tables added to serialized types MUST use `#[serde(skip)]` (and `#[schemars(skip)]` when `JsonSchema` is derived) and rebuild on deserialize/`TryFrom`.
3. **Zero Clippy/Doc/Safety Violations**: `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`, `-D warnings`, `-D missing_docs`, no forbidden `#[allow]`/`#[expect]` outside `#[cfg(test)]`, `too_many_arguments <= 7`, `# Arguments` on every public function/method with inputs, LOC `< 2,000` hard limit (`pricing.rs` and `source.rs` watch list).
4. **Canonical Commands**: NEVER run `cargo test` or `cargo clippy` directly; use `mise run rust-lint-crate -- finstack-quant-models`, `mise run rust-test-crate -- finstack-quant-models`, `mise run rust-test-filter -- finstack-quant-models <filter>`, `mise run rust-bench-crate -- finstack-quant-models <bench> ...`, `mise run slice-gate`, `mise run all`.

### Non-Negotiable Numerical & Determinism Bit-Pins
| Guardrail | Test Location | Requirement |
|---|---|---|
| LMM extreme cancellation | `tests/performance/lmm_extreme.rs` | Must return exact finite `[0, 0]` and `[0, -1e160]` (overflow-guarded O(N·K) with pairwise fallback) |
| LMM drift panel | `tests/performance/lmm.rs` + `lmm_reference.rs` | `512 * EPSILON * scale + 1e-18` and exact `to_bits()` zero for dead/terminal forwards |
| Heston probabilities | `tests/performance/heston_probabilities.rs` (incl. `#[ignore]`) | `to_bits()` match on `HestonStripPricer::probability` and `heston_call_price_fourier` |
| Brownian bridge | `tests/performance/brownian_bridge.rs` | `to_bits()` match on captured times, states, payoffs, final value |
| MC serial ≡ parallel & Philox KAT | `monte_carlo/engine/tests.rs`, `rng/philox.rs` | Bit-identical serial vs Rayon parallel; Random123 KAT unchanged; `adaptive_chunk_size` & merge tree unchanged |
| Exact HW1F preparation | `monte_carlo/discretization/exact_hw1f.rs` | Bit-exact prepared vs direct transitions; process-match cache invalidation test green |
| 1D PDE stepper bit-pin | `pde/solver.rs` (`stepper_bit_pin`) | Exact `STEPPER_PIN`/`LINUX_STEPPER_PIN` `to_bits()` |
| Binomial & kink smoothing | `trees/binomial_tree.rs`, `trees/kink_smoothing.rs` | Exact `binomial_tree_prices_are_bit_pinned` & non-crossing `to_bits()` |
| Portfolio loss RNG order | `tests/portfolio_loss.rs` | Exact Philox draw order (`mixing u01`, `factors`, per-name default + recovery normals); serial ≡ parallel |
| QuantLib / SABR / Merton goldens | `tests/{vol_models_quantlib_tests,sabr_golden,merton_reference_tests}.rs` | All existing tolerances (`5e-9`, `1e-10`, `1e-6`, `1e-8`, `1e-12`, `0.5%`) |
| No speculative complexity | `AGENTS.md` & `finstack-performance-reviewer` | Revert any optimization that does not show clear measurable Criterion improvement or that regresses a control workload |
