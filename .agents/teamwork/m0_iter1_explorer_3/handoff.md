# M0 Iteration 1 — Explorer 3 Handoff Blueprint

**Scope**: Complete verified API, import, visibility, runtime-sizing, and numerical preflight blueprint for:
1. **New Criterion Target 1**: `finstack-quant/models/benches/correlation_and_credit.rs` (`[[bench]] name = "correlation_and_credit"`, 17 cases across 5 groups)
2. **New Criterion Target 2**: `finstack-quant/models/benches/mc_extended.rs` (`[[bench]] name = "mc_extended"`, 24 cases across 6 groups)
3. **Existing Target Additions**:
   - `finstack-quant/models/benches/migration_matrix.rs` (+4 cases, preserving all 4 existing IDs)
   - `finstack-quant/models/benches/liquidity.rs` (+3 cases, preserving both existing IDs)
4. **Manifest, Docs & Runner**: `finstack-quant/models/Cargo.toml`, `finstack-quant/models/benches/README.md`, `finstack-quant/models/README.md`, and `mise.toml` runner syntax.

> **Hard M0 Guardrail**: Do NOT edit any file under `finstack-quant/models/src/`. Every signature and import path below is directly verified against the current public crate API.
>
> **Workspace Lint Gotchas for Benches** (`Cargo.toml:182-226`):
> - `missing_docs = "deny"` applies to `pub` items even in bench binaries — keep bench helpers private (`fn`, `struct`), or document any `pub` items. Include a top-level `//!` module doc comment.
> - `unsafe_code = "deny"`, `too_many_arguments = "deny"` (keep helper functions ≤ 7 args), `lossy_float_literal = "deny"`.
> - `unwrap_used` / `expect_used` are NOT denied in `[workspace.lints]` (only in `src/lib.rs`), and `scripts/check_lint_suppressions.py` only scans `src/` (`iter_rust_sources`). Prefer `.expect("descriptive reason")` without unnecessary `#![allow(...)]` attributes, matching `migration_matrix.rs` and `liquidity.rs` (note: `support/fixtures.rs` includes its own `#![allow(dead_code)]`).
> - `mise run rust-lint-crate -- finstack-quant-models` runs `cargo fmt --all -- --check` + `cargo clippy -p finstack-quant-models --lib --tests --bins --examples` (it skips benches). Validate bench compilation + preflights with `mise run rust-bench-crate -- finstack-quant-models <bench> --test`.

---

## Critical Gotchas Uncovered During Exploration (MUST READ FIRST)

1. **`PortfolioLossConfig` has NO `parallel` field** (`src/correlation/portfolio_loss.rs:48-61, 533, 832-855`):
   - Native builds always invoke Rayon `par_iter_mut()` inside `simulate_portfolio_loss`.
   - `rayon = "1.11"` is a direct native `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` dependency in `finstack-quant/models/Cargo.toml:33-34`, so bench files can directly use `rayon::ThreadPoolBuilder`!
   - For `125x5000_gaussian_serial`, build a 1-thread pool ONCE outside `b.iter`:
     `let serial_pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("single-thread rayon pool");`
     and run `serial_pool.install(|| simulate_portfolio_loss(&exposures, &cfg, None))`.
   - `125x5000_gaussian_parallel` calls `simulate_portfolio_loss(&exposures, &cfg, None)` on the global Rayon pool.
   - Preflight verifies **exact `to_bits()` identity** between `serial_pool.install(...)` and global-pool `simulate_portfolio_loss(...)`!
2. **`PortfolioLossConfig::recovery_factor_index` validation** (`src/correlation/portfolio_loss.rs:570-588`):
   - MUST be `None` when `recovery` is `None` or `RecoverySpec::Constant` or `factor_correlation == 0.0`.
   - MUST be `Some(0)` (valid factor index `< factor_count`) when `recovery` is `Some(&RecoverySpec::MarketCorrelated { factor_correlation != 0.0, .. })`.
3. **`RandomFactorLoadingCopula` 1-entry `location_cache` trap** (`src/correlation/copula/random_factor_loading.rs:94, 252-275`):
   - `location_cache: Mutex<Option<(u64, f64)>>` caches ONLY the last `correlation.to_bits()`.
   - Passing 125 different correlations would miss the cache on every name and invoke `BrentSolver` 50,000 times per iteration (multi-second iter!).
   - Use homogeneous `rho = 0.30` across the 125 names (matching market base-correlation tranche pricing) with heterogeneous PDs/thresholds `c_i` -> hits cache every call (~2–5 ms/iter) while still exercising the `Mutex` lock hot path for M4.
4. **Credit pool concrete structs are `pub(crate)`** (`src/credit/pool/mod.rs:12-17`, `default/mod.rs:26-28`, `prepayment/mod.rs:25-27`):
   - `CopulaBasedDefault` and `RichardRollPrepay` are NOT publicly importable!
   - MUST build them via the public specs:
     - `StochasticDefaultSpec::gaussian_copula(0.03, 0.25).build()?.expect("stochastic")` -> `Box<dyn StochasticDefault>`
     - `StochasticPrepaySpec::richard_roll(0.06, 2.0, 0.055, 0.15).build().expect("stochastic")` -> `Box<dyn StochasticPrepayment>`
   - `PerNameCopulaDefault` IS publicly re-exported at `finstack_quant_models::credit::pool::PerNameCopulaDefault`.
5. **`ToggleExerciseModel::optimal` short-circuit guard** (`src/credit/toggle_exercise.rs:295-300`):
   - If `asset_value - coupon_due <= accreted_notional` OR `asset_value <= accreted_notional + coupon_due`, `optimal_toggle_decision` returns immediately WITHOUT running the nested MC!
   - Choose solvent inputs where BOTH are strictly above barrier: e.g. `accreted_notional = 100.0`, `coupon_due = 8.0`, `asset_value = Some(140.0)` (`132 > 100` and `140 > 108`).
6. **`AutocallableParams` barrier fields are RATIOS of `initial_spot`, NOT spot units!** (`src/monte_carlo/payoff/autocallable.rs:268, 327, 340`):
   - Despite the doc comment on lines 48/50/58, the code multiplies `self.initial_spot * self.autocall_barriers[idx]`, `self.initial_spot * self.coupon_barriers[idx]`, and `self.initial_spot * self.final_barrier`!
   - Pass ratios: e.g. `autocall_barriers: vec![1.05; 12]`, `coupon_barriers: vec![0.80; 12]`, `final_barrier: 0.70`, `FinalPayoffType::KnockInPut { strike_ratio: 1.0 }`.
7. **Float alignment for date-driven payoffs (`AutocallablePayoff`, `CliquetCallPayoff`, `RangeAccrualPayoff`)**:
   - All three check `state.time >= target_date`. Derive `observation_dates` / `reset_dates` directly from `grid.times()[1..].to_vec()` (or exact sub-indices of `grid.times()`) so the terminal fixing never misses by 1 ULP.
8. **`CheyetteRoughVolProcess` writes `StateKey::ShortRate`, NOT `StateKey::Spot`** (`src/monte_carlo/process/cheyette_rough/process.rs:234-238`):
   - Note also the exact type names: `CheyetteRoughVolProcess`, `CheyetteRoughVolParams`, `BaseVolatility` (NOT `CheyetteRoughProcess`).
   - `European` reads `state.spot()` and errors if `SPOT` is absent! Pair `CheyetteRoughVolProcess` with a tiny local `ShortRateCallPayoff` implementing `Payoff` via `state.get_key(StateKey::ShortRate)`.
9. **`validity::check_estimate` asserts `median.is_none()`** (`benches/support/validity.rs:20-24`):
   - `McEngine::price_with_capture` populates `median`, `percentile_25`, `percentile_75`, `min`, `max` as `Some(...)`.
   - Do NOT pass `price_with_capture` results into `validity::check_estimate`! Write a small `check_captured_result` helper instead, and remember `PathCaptureConfig::sample(500, SEED)` uses deterministic Bernoulli sampling (captured count is `> 0` and deterministic on repeat, not necessarily `== 500`).
10. **`AlmgrenChrissModel::optimal_trajectory` requires `delta == 1.0`** (`src/liquidity/almgren_chriss.rs:243-251`):
    - `from_profile(...)` sets `delta = 0.5`, which `optimal_trajectory` rejects with a validation error!
    - MUST construct via `AlmgrenChrissModel::new(gamma, eta, 1.0)`!
11. **`Kyle` 16,384-element estimator is `kyle_volume_proxy`** (`src/liquidity/kyle.rs:63-69`, re-exported at `finstack_quant_models::liquidity::kyle_volume_proxy`):
    - Shares `estimators::mean_return_per_volume` with `amihud_illiquidity` (so M4's SIMD fast path optimizes both).

---

## Target 1: `finstack-quant/models/benches/correlation_and_credit.rs`

### Exact Verified `use` Imports

```rust
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::math::special_functions::{norm_cdf, standard_normal_inv_cdf};
use finstack_quant_models::correlation::{
    Copula, CopulaSpec, CreditExposure, GaussianCopula, MultiFactorCopula, PortfolioLossConfig,
    PortfolioLossResult, RandomFactorLoadingCopula, RecoverySpec, StudentTCopula,
    simulate_portfolio_loss,
};
use finstack_quant_models::credit::lgd::{
    CollateralPiece, WorkoutCollateralType, WorkoutCosts, WorkoutLgd,
};
use finstack_quant_models::credit::pool::{
    PerNameCopulaDefault, PrepaymentState, StochasticDefault, StochasticDefaultSpec,
    StochasticPrepaySpec, StochasticPrepayment,
};
use finstack_quant_models::credit::recovery_waterfall::{RecoveryClaim, allocate_recovery};
use finstack_quant_models::credit::{
    AssetDynamics, CreditState, MertonBarrierType, MertonModel, ToggleExerciseModel,
};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use std::hint::black_box;
```

### Exact Public Signatures & Citations

| Component | Exact Signature | Source Citation |
|---|---|---|
| `GaussianCopula` | `GaussianCopula::new() -> Self` (20 GH nodes, 1 factor) | `src/correlation/copula/gaussian.rs:128` |
| `StudentTCopula` | `StudentTCopula::new(df: f64) -> crate::correlation::Result<Self>` (20×20 Laguerre×Hermite, 2 factors `[z, w]`; `gamma_quadrature: OnceLock` initialized on first `integrate_fn`) | `src/correlation/copula/student_t.rs:149` |
| `RandomFactorLoadingCopula` | `RandomFactorLoadingCopula::new(loading_vol: f64) -> crate::correlation::Result<Self>` (20×20 GH, 2 factors `[z, eta]`) | `src/correlation/copula/random_factor_loading.rs:146` |
| `MultiFactorCopula` | `MultiFactorCopula::new() -> Self` (10×10 2D GH, 2 factors `[z_g, z_s]`) | `src/correlation/copula/multi_factor.rs:79` |
| `CopulaSpec` | `CopulaSpec::gaussian()`, `CopulaSpec::student_t(df) -> Result<Self>`, `CopulaSpec::random_factor_loading(vol)`, `CopulaSpec::multi_factor()`, `CopulaSpec::default_threshold(&self, pd) -> core::Result<f64>` | `src/correlation/copula/spec.rs:452-572` |
| `Copula` trait | `conditional_default_prob(&self, default_threshold: f64, factor_realization: &[f64], correlation: f64) -> f64`; `integrate_fn(&self, f: &dyn Fn(&[f64]) -> core::Result<f64>) -> core::Result<f64>` | `src/correlation/copula/spec.rs:46-124` |
| `simulate_portfolio_loss` | `simulate_portfolio_loss(exposures: &[CreditExposure], config: &PortfolioLossConfig, recovery: Option<&RecoverySpec>) -> core::Result<PortfolioLossResult>` | `src/correlation/portfolio_loss.rs:514-518` |
| `CreditExposure` | `pub struct CreditExposure { pub id: String, pub notional: f64, pub default_probability: f64, pub lgd: f64, pub factor_loadings: Vec<f64> }` | `src/correlation/portfolio_loss.rs:32-43` |
| `PortfolioLossConfig` | `pub struct PortfolioLossConfig { pub num_paths: usize, pub seed: u64, pub confidence: f64, pub copula: CopulaSpec, pub recovery_factor_index: Option<usize> }` | `src/correlation/portfolio_loss.rs:48-61` |
| `PortfolioLossResult` | `pub struct PortfolioLossResult { pub losses: Vec<f64>, pub expected_loss: f64, pub var: f64, pub expected_shortfall: f64, pub confidence: f64 }` | `src/correlation/portfolio_loss.rs:84-96` |
| `RecoverySpec` | `RecoverySpec::market_correlated(mean: f64, vol: f64, corr: f64) -> crate::correlation::Result<Self>` | `src/correlation/recovery/spec.rs:276` |
| `MertonModel::new` | `MertonModel::new(asset_value, asset_vol, debt_barrier, risk_free_rate, payout_rate: Option<f64>, barrier_type: Option<MertonBarrierType>, dynamics: Option<AssetDynamics>) -> core::Result<Self>` | `src/credit/merton/model.rs:142-150` |
| `MertonModel::from_equity` | `MertonModel::from_equity(equity_value, equity_vol, total_debt, risk_free_rate, payout_rate, maturity) -> core::Result<Self>` | `src/credit/merton/calibration.rs:136-143` |
| `MertonModel::implied_equity` | `implied_equity(&self, horizon: f64) -> core::Result<(f64, f64)>` | `src/credit/merton/calibration.rs:61` |
| `MertonModel::default_probabilities` | `default_probabilities(&self, horizons: &[f64]) -> core::Result<Vec<f64>>` | `src/credit/merton/default_probability.rs:391` |
| `MertonModel::simulate_paths` | `simulate_paths(&self, num_paths: usize, num_steps: usize, horizon: f64, seed: u64, antithetic: bool) -> core::Result<SimulatedPaths>` | `src/credit/merton/simulation.rs:171-178` |
| `PerNameCopulaDefault` | `PerNameCopulaDefault::new(copula_spec: &CopulaSpec, correlation: f64) -> core::Result<Self>`; `simulate_period(&self, systematic: f64, marginal_pd: &[f64], rng: &mut PhiloxRng, out: &mut Vec<bool>, antithetic: bool) -> core::Result<()>` | `src/credit/pool/default/per_name.rs:91, 178-185` |
| `StochasticDefaultSpec` | `StochasticDefaultSpec::gaussian_copula(base_cdr: f64, correlation: f64) -> Self`; `.build() -> core::Result<Option<Box<dyn StochasticDefault>>>`; trait: `conditional_mdr(&self, seasoning: u32, factors: &[f64]) -> f64`, `expected_mdr(&self, seasoning: u32) -> core::Result<f64>` | `src/credit/pool/default/spec.rs:88, 156`, `traits.rs:35, 49` |
| `StochasticPrepaySpec` | `StochasticPrepaySpec::richard_roll(base_cpr, refi_sensitivity, pool_coupon, burnout_rate) -> Self`; `.build() -> Option<Box<dyn StochasticPrepayment>>`; trait: `initial_state(&self, seasoning: u32, uniform: f64) -> PrepaymentState`, `sample_smm(&self, seasoning: u32, factors: &[f64], market_rate: f64, burnout: f64, state: &mut PrepaymentState, uniform: f64) -> f64`, `update_burnout(&self, current_burnout, realized_smm, expected_smm) -> f64`, `expected_smm(&self, seasoning: u32) -> core::Result<f64>` | `src/credit/pool/prepayment/spec.rs:109, 160`, `traits.rs:46-150` |
| `ToggleExerciseModel` | `ToggleExerciseModel::optimal(nested_paths: usize, asset_vol: f64, risk_free_rate: f64, horizon: f64) -> core::Result<Self>`; `should_pik(&self, state: &CreditState, u: f64) -> core::Result<bool>` | `src/credit/toggle_exercise.rs:483, 527` |
| `CreditState` | `CreditState::new(hazard_rate, distance_to_default: Option<f64>, leverage, accreted_notional, coupon_due, asset_value: Option<f64>) -> core::Result<Self>` | `src/credit/toggle_exercise.rs:74-81` |
| `WorkoutLgd` | `WorkoutLgd::builder().collateral_pieces(vec).workout_years(f64).discount_rate(f64).costs(WorkoutCosts::new(f64, f64)?).build() -> core::Result<WorkoutLgd>`; `evaluate(&self, ead: f64) -> core::Result<WorkoutLgdResult>` (`net_recovery`, `lgd`, `recovery_rate`) | `src/credit/lgd/workout.rs:95, 162, 299, 313, 381-417` |
| `allocate_recovery` | `allocate_recovery(estate_value: f64, claims: &[RecoveryClaim]) -> core::Result<RecoveryWaterfallResult>` (`total_distributed`, `undistributed_estate`, `apr_satisfied`, `allocations`) | `src/credit/recovery_waterfall.rs:25-114` |

### Group-by-Group Blueprint (5 Groups, 17 Cases)

1. **Group `copula_conditional_pd`** (4 cases, `Throughput::Elements(125)`):
   - Fixture (125 CDX-like names): heterogeneous PDs `pd_i = 0.01 + 0.0008 * i as f64` (`0.01..0.1092`), homogeneous correlation `RHO = 0.30` (critical for RFL cache!). Precompute `thresholds: Vec<f64>` via `spec.default_threshold(pd)`.
   - Timed closure: `copula.integrate_fn(&|factors| { let mut sum = 0.0; for &th in &thresholds { sum += copula.conditional_default_prob(th, factors, RHO); } Ok(sum / 125.0) })`.
   - Cases & expected runtime:
     - `gaussian_125`: `GaussianCopula::new()` (20 × 125 = 2,500 evals, ~100 µs/iter)
     - `student_t_125`: `StudentTCopula::new(5.0)` (400 × 125 = 50,000 evals, ~2 ms/iter; preflight initializes `gamma_quadrature` `OnceLock` before `b.iter`)
     - `rfl_125`: `RandomFactorLoadingCopula::new(0.15)` (400 × 125 = 50,000 evals, ~3 ms/iter; preflight warms `location_cache` for `RHO = 0.30`)
     - `multi_factor_125`: `MultiFactorCopula::new()` (100 × 125 = 12,500 evals, ~500 µs/iter)
   - **Preflight**:
     - `let avg_pd: f64 = pds.iter().sum::<f64>() / pds.len() as f64;`
     - `first = run(); second = run();`
     - `assert!(first.is_finite() && (0.0..=1.0).contains(&first));`
     - `assert_eq!(first.to_bits(), second.to_bits());`
     - `E[P(default | M)] == unconditional PD`: `(first - avg_pd).abs() < tol` (`1e-3` for Gaussian, `5e-3` for Student-t, `1e-2` for RFL and MultiFactor — matching `student_t.rs:716`, `random_factor_loading.rs:507`, `multi_factor.rs:268`).

2. **Group `portfolio_loss_mc`** (4 cases, `Throughput::Elements(5_000)` paths):
   - Fixture (125 names × 5,000 paths):
     `CreditExposure { id: format!("name_{i:03}"), notional: 1_000_000.0 + (i % 5) as f64 * 250_000.0, default_probability: 0.01 + 0.0006 * i as f64, lgd: 0.60, factor_loadings: vec![0.45, 0.25] }` (squared norm = `0.265 <= 1.0`; 2 factors works with Gaussian, Student-t, and `recovery_factor_index: Some(0)`).
   - Cases & expected runtime:
     - `125x5000_gaussian_serial`: `serial_pool.install(|| simulate_portfolio_loss(&exposures, &cfg_gauss, None))` (~15–30 ms/iter)
     - `125x5000_gaussian_parallel`: `simulate_portfolio_loss(&exposures, &cfg_gauss, None)` (~3–10 ms/iter)
     - `125x5000_student_t_parallel`: `CopulaSpec::student_t(5.0)?`, `recovery: None`, `recovery_factor_index: None` (~5–15 ms/iter)
     - `125x5000_corr_recovery_parallel`: `CopulaSpec::gaussian()`, `recovery_factor_index: Some(0)`, `Some(&RecoverySpec::market_correlated(0.40, 0.25, 0.40)?)` (~5–15 ms/iter)
   - **Preflight**:
     - Every case: `res.losses.len() == 5_000`, all finite & `>= 0.0`, `0.0 <= res.expected_loss <= res.var <= res.expected_shortfall <= total_notional`, exact `to_bits()` repeat on `expected_loss`, `var`, `expected_shortfall`, and every element of `losses`.
     - For `125x5000_gaussian_serial` and `125x5000_gaussian_parallel`: run BOTH serial & parallel in preflight and assert **exact `to_bits()` identity** on `expected_loss`, `var`, `expected_shortfall`, and `losses`!
     - Analytical expected loss check for constant-LGD cases (`gaussian_*`, `student_t_*`):
       `let analytic_el: f64 = exposures.iter().map(|e| e.notional * e.default_probability * e.lgd).sum();`
       Compute sample `stderr` from `res.losses`, assert `(res.expected_loss - analytic_el).abs() <= 6.0 * stderr`.
     - Wrong-way risk check for `corr_recovery_parallel`: `let rec_model = recovery.build().expect("valid recovery");` verify `res.expected_loss > 0.0` and `res.expected_loss` exceeds the independent-recovery baseline `exposures.iter().map(|e| e.notional * e.default_probability * rec_model.lgd()).sum::<f64>()` (or is within sensible bounds; with `factor_correlation = 0.40` and 5,000 paths, positive correlation between low factor and low recovery strictly increases expected loss above unconditional `PD * LGD`, confirm in `--test`!).

3. **Group `merton_credit`** (3 cases):
   - `calibrate_from_equity_64` (`Throughput::Elements(64)`): 64 firms with `equity = 40.0 + i as f64 * 2.0`, `equity_vol = 0.25 + (i % 10) as f64 * 0.02`, `debt = 60.0 + (i % 8) as f64 * 5.0`, `r = 0.04`, `q = 0.01`, `maturity = 1.0`. Timed loop calls `MertonModel::from_equity(e, se, b, 0.04, 0.01, 1.0)` for all 64 firms (~100–250 µs/iter).
     - Preflight: for every calibrated model, `let (e_rt, se_rt) = model.implied_equity(1.0)?;` assert `(e_rt - e).abs() <= 1e-5 * e` and `(se_rt - se).abs() <= 1e-5 * se`, plus exact `to_bits()` repeat.
   - `default_prob_term_20` (`Throughput::Elements(20)`): `MertonModel::new(100.0, 0.25, 75.0, 0.04, Some(0.01), Some(MertonBarrierType::FirstPassage { barrier_growth_rate: 0.0 }), Some(AssetDynamics::GeometricBrownian))?`, horizons `(1..=20).map(|k| k as f64 * 0.5).collect::<Vec<_>>()` (`0.5..=10.0` years). Timed call: `model.default_probabilities(black_box(&horizons))` (~5–20 µs/iter).
     - Preflight: `pds.len() == 20`, all finite in `(0.0, 1.0)`, strictly non-decreasing `pds.windows(2).all(|w| w[1] >= w[0])`, first-passage PD strictly exceeds terminal GBM PD `norm_cdf(-d2)` at every horizon, exact `to_bits()` repeat.
   - `simulate_2000x52` (`Throughput::Elements(2_000)` paths): `MertonModel::new(100.0, 0.25, 75.0, 0.04, Some(0.01), None, None)?`. Timed call: `model.simulate_paths(black_box(2_000), black_box(52), black_box(1.0), black_box(42), black_box(true))` (~2–6 ms/iter).
     - Preflight: `paths.num_paths == 2_000`, `paths.num_steps == 52`, `paths.times.len() == 53`, all `asset_values` finite and `> 0.0`, martingale check on `terminal_values()`: sample mean within `6 * stderr` of `100.0 * ((0.04_f64 - 0.01) * 1.0).exp()`, exact `to_bits()` repeat on `asset_values`.

4. **Group `credit_pool`** (3 cases):
   - `per_name_100_60m` (`Throughput::Elements(6_000)` name-months = 100 × 60):
     - `sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.25)?`; heterogeneous 100-name monthly PDs `pds: Vec<f64> = (0..100).map(|i| 0.001 + 0.00004 * i as f64).collect()`; pre-drawn 60 systematic factors `z_factors: Vec<f64>` from `PhiloxRng::new(100)`.
     - Timed loop: fresh `let mut rng = PhiloxRng::new(42); let mut out = Vec::with_capacity(100); let mut total_defaults = 0usize;` over 60 months calling `sim.simulate_period(z, &pds, &mut rng, &mut out, false)` and counting defaults (~300–900 µs/iter).
     - Preflight: `out.len() == 100`, `total_defaults <= 6_000`, exact repeat match on default count & final mask, plus verify an untimed 200-trial check recovers mean monthly PD within binomial envelope.
   - `copula_based_60m` (`Throughput::Elements(6_000)` factor-months = 100 scenarios × 60 months):
     - `model: Box<dyn StochasticDefault> = StochasticDefaultSpec::gaussian_copula(0.03, 0.25).build()?.expect("stochastic")`.
     - Pre-draw 6,000 standard normals (100 paths × 60 months) from `PhiloxRng::new(42)` outside `b.iter`.
     - Timed loop: evaluate `model.conditional_mdr(month, &[z])` across 100 × 60 = 6,000 calls and accumulate sum (~200–400 µs/iter).
     - Preflight: every MDR finite in `(0.0, 1.0)`, stress monotonicity `model.conditional_mdr(12, &[-2.0]) > model.conditional_mdr(12, &[2.0])`, mean MDR across the 6,000 draws within `6 * stderr` of `model.expected_mdr(12)?`, exact `to_bits()` repeat.
   - `richard_roll_prepay_60m` (`Throughput::Elements(6_000)` path-months = 100 scenarios × 60 months):
     - `model: Box<dyn StochasticPrepayment> = StochasticPrepaySpec::richard_roll(0.06, 2.0, 0.055, 0.15).build().expect("stochastic")`.
     - Pre-draw 100 × 60 `(z, rate)` pairs (`rate = (0.045 + 0.005 * z).clamp(0.01, 0.12)`) and expected SMM LUT `expected_smms: Vec<f64> = (1..=60).map(|m| model.expected_smm(m).expect("smm")).collect()` outside `b.iter`.
     - Timed loop: for each of 100 paths, initialize `let mut state = model.initial_state(0, 0.5); let mut burnout = 1.0;` and step `m = 1..=60` calling `sample_smm(m, &[z], rate, burnout, &mut state, 0.5)` and `burnout = model.update_burnout(burnout, smm, expected_smms[(m - 1) as usize])` (~150–400 µs/iter).
     - Preflight: all SMMs finite in `[0.0, 1.0]`, final `burnout` finite in `[0.0, 1.0]`, refi monotonicity (`conditional_smm(36, &[0.0], 0.035, 1.0) > conditional_smm(36, &[0.0], 0.075, 1.0)`), exact `to_bits()` repeat.

5. **Group `credit_toggle_lgd_waterfall`** (3 cases):
   - `nested_mc_toggle_1000` (`Throughput::Elements(1_000)` nested paths):
     - `model = ToggleExerciseModel::optimal(1_000, 0.30, 0.04, 1.0)?`;
     - `state = CreditState::new(0.08, Some(1.5), 0.714, 100.0, 8.0, Some(140.0))?` (NOTE: `140 - 8 > 100` AND `140 > 108` so BOTH nested MC loops actually run: 2 × 1,000 × 12 = 24,000 GBM steps, ~1–2 ms/iter!).
     - Timed call: `model.should_pik(black_box(&state), black_box(0.42))`.
     - Preflight: determinism `first == second`, boundary checks (distressed `asset_value = Some(105.0)` returns `true` for PIK; zero coupon returns `false`).
   - `workout_lgd_100` (`Throughput::Elements(100)` EAD evaluations):
     - Build `WorkoutLgd` with 6 `CollateralPiece`s (`Cash`, `Securities`, `Receivables`, `Inventory`, `Equipment`, `RealEstate`), `workout_years(2.5)`, `discount_rate(0.06)`, `costs(WorkoutCosts::new(0.05, 0.03)?)`.
     - Pre-build 100 EAD values `(1..=100).map(|i| 50.0 + i as f64 * 5.0)`.
     - Timed loop: call `model.evaluate(ead)` across all 100 EADs (~5–15 µs/iter).
     - Preflight: for every `res`, `0.0 <= res.lgd <= 1.0`, `(res.lgd + res.recovery_rate - 1.0).abs() < 1e-14`, `res.net_recovery >= 0.0`, closed-form check on `ead = 200.0`, exact `to_bits()` repeat.
   - `recovery_waterfall_50` (`Throughput::Elements(50)` claims):
     - 50 `RecoveryClaim`s across 5 priority tiers (`priority = (i / 10) as u32 + 1`), interleaved in reverse priority order so sorting is exercised; tier 1–2 claims carry pledged collateral (`collateral_value = Some(40.0)`, `collateral_haircut = 0.25`), tier 3–5 unsecured (`None`, `0.0`), `principal = 100.0`, `accrued = 4.0`, `penalties = 1.0`. Set `estate_value = 2_400.0` (total net collateral = `20 * 30 = 600.0 < 2_400.0`, total claims = `50 * 105 = 5_250.0`, so tiers 1–2 are paid in full, tier 3 receives partial pro-rata recovery, tiers 4–5 receive 0).
     - Timed call: `allocate_recovery(black_box(estate_value), black_box(&claims))` (~5–20 µs/iter).
     - Preflight: `res.apr_satisfied`, `res.allocations.len() == 50`, conservation `(res.total_distributed + res.undistributed_estate - estate_value).abs() < 1e-11`, every allocation `0.0 <= total_recovery <= total_claim + 1e-12`, tier 4–5 allocations equal `0.0`, exact `to_bits()` repeat on `total_distributed`, `undistributed_estate`, and per-claim `total_recovery`.

---

## Target 2: `finstack-quant/models/benches/mc_extended.rs`

### Reusable Helpers Already in `benches/support/{fixtures,validity}.rs`

Include via:
```rust
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/validity.rs"]
mod validity;
```
Already available in `fixtures.rs` (do NOT duplicate!):
- Constants: `SPOT` (100.0), `STRIKE` (100.0), `RATE` (0.05), `DIV` (0.02), `VOL` (0.20), `SEED` (42), `SS_RHO` (-0.3)
- Processes: `gbm()`, `heston()`, `cir()`, `schwartz_smith()`
- Discretizations: `exact_gbm()`, `qe_heston()`, `qe_cir()`, `exact_ss(SS_RHO)`
- Payoffs: `european_call(num_steps)`, `asian_call(num_steps)`, `lookback_call(num_steps)`, `barrier_up_out(num_steps)`
- Engines/RNG: `serial_engine(num_paths, num_steps)`, `capture_engine(num_paths, num_steps, sample)`, `philox()`, `discount()`, `path_dependent_pricer(num_paths)`

Already available in `validity.rs`:
- `check_estimate(&estimate, estimators, physical)` (ONLY for non-capture runs where `median.is_none()`!)
- `check_against_reference(&estimate, expected, absolute_bias)`
- `check_repeat(&first, &second)` (checks `to_bits()` on `mean`, `stderr`, `ci_95`, `std_dev` + path counts)

### Exact Verified `use` Imports

```rust
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::{HurstExponent, fbm_increment_covariance};
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::closed_form::{
    BarrierParams, arithmetic_asian_tw_price, barrier_price, bs_greeks, bs_price,
    fixed_strike_lookback_call, heston_call_price_fourier,
};
use finstack_quant_models::monte_carlo::discretization::cheyette_rough::CheyetteRoughEuler;
use finstack_quant_models::monte_carlo::discretization::credit_line::CreditLineDiscretization;
use finstack_quant_models::monte_carlo::discretization::euler::LogEuler;
use finstack_quant_models::monte_carlo::discretization::rough_bergomi::RoughBergomiEuler;
use finstack_quant_models::monte_carlo::engine::{
    FractionalPath, McEngine, McEngineConfig, McPricingInputs, PathCaptureConfig,
    simulate_path_fractional,
};
use finstack_quant_models::monte_carlo::greeks::finite_diff::{
    FiniteDiffInputs, finite_diff_delta_from_inputs, finite_diff_gamma_from_inputs,
};
use finstack_quant_models::monte_carlo::payoff::autocallable::{
    AutocallableParams, AutocallablePayoff, FinalPayoffType,
};
use finstack_quant_models::monte_carlo::payoff::cliquet::{
    CliquetCallParams, CliquetCallPayoff, CliquetPayoffType,
};
use finstack_quant_models::monte_carlo::payoff::lookback::Lookback;
use finstack_quant_models::monte_carlo::payoff::range_accrual::RangeAccrualPayoff;
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::cheyette_rough::{
    BaseVolatility, CheyetteRoughVolParams, CheyetteRoughVolProcess,
};
use finstack_quant_models::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
    UtilizationParams,
};
use finstack_quant_models::monte_carlo::process::gbm::GbmParams;
use finstack_quant_models::monte_carlo::process::heston::HestonProcessParams;
use finstack_quant_models::monte_carlo::process::local_vol::{LocalVolParams, LocalVolProcess};
use finstack_quant_models::monte_carlo::process::ou::HullWhite1FParams;
use finstack_quant_models::monte_carlo::process::rough_bergomi::{
    RoughBergomiParams, RoughBergomiProcess,
};
use finstack_quant_models::monte_carlo::rng::fbm::{CholeskyFbm, FractionalNoiseGenerator};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;
use finstack_quant_models::monte_carlo::simulate::{
    PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
};
use finstack_quant_models::monte_carlo::traits::{
    Discretization, PathState, Payoff, ProcessMetadata, RandomStream, StateKey, StochasticProcess,
};
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_models::volatility::local_vol::LocalVolSurface;
use std::hint::black_box;
```

### Exact Public Signatures & Citations

| Component | Exact Signature | Source Citation |
|---|---|---|
| `McEngineConfig::uniform` | `McEngineConfig::uniform(num_paths, t_max, num_steps) -> Result<Self>`; `.parallel(bool)`, `.antithetic(bool)`, `.path_capture(PathCaptureConfig)` | `src/monte_carlo/engine/config.rs:102-141` |
| `McEngine::price_with_capture` | `price_with_capture(&self, inputs: McPricingInputs<...>, process_params: ProcessParams) -> Result<MonteCarloResult>` | `src/monte_carlo/engine/pricing.rs:642-646` |
| `simulate_path_fractional` | `simulate_path_fractional(rng: &mut R, path: &FractionalPath<'_, P, D>, payoff: &mut F, state: &mut [f64], z: &mut [f64], work: &mut [f64]) -> Result<f64>` | `src/monte_carlo/engine/fractional.rs:40-93` |
| `Lookback::with_continuous_monitoring` | `Lookback::new(OptionType::Call, strike, notional, num_steps).with_continuous_monitoring(vol) -> Result<Self>` | `src/monte_carlo/payoff/lookback.rs:175, 255-262` |
| `AutocallablePayoff::new` | `AutocallablePayoff::new(AutocallableParams { ... }) -> Result<Self>` (barrier fields are ratios of `initial_spot`!) | `src/monte_carlo/payoff/autocallable.rs:44-69, 145` |
| `CliquetCallPayoff::new` | `CliquetCallPayoff::new(CliquetCallParams { ... }) -> Result<Self>` | `src/monte_carlo/payoff/cliquet.rs:27-47, 115` |
| `RangeAccrualPayoff::new` | `RangeAccrualPayoff::new(observation_dates, lower_bound, upper_bound, coupon_rate, notional) -> Result<Self>` | `src/monte_carlo/payoff/range_accrual.rs:71-77` |
| `RoughBergomiProcess` + `RoughBergomiEuler` | `RoughBergomiParams::new(r, q, hurst, eta, rho, xi) -> Result<Self>`; `RoughBergomiProcess::new(params)`; `RoughBergomiEuler::new()` (`dim=1`, `num_factors=3`, `fbm_z_index=1`, `aux=Some((2, &driving))`) | `src/monte_carlo/process/rough_bergomi.rs:132, 200`; `discretization/rough_bergomi.rs:75` |
| `CheyetteRoughVolProcess` + `CheyetteRoughEuler` | `CheyetteRoughVolParams::new(kappa, BaseVolatility::flat(0.005)?, hurst, eta, rho, &[(0.0, 0.02), (5.0, 0.03)]) -> Result<Self>`; `CheyetteRoughVolProcess::new(params)`; `CheyetteRoughEuler::new()` (`dim=2` `[x, y]`, `num_factors=3`, populates `StateKey::ShortRate`) | `src/monte_carlo/process/cheyette_rough/process.rs:86, 189`; `discretization/cheyette_rough.rs:94` |
| `LocalVolProcess` + `LogEuler` | `LocalVolSurface::new(expiries, strikes, local_vols)?`; `LocalVolParams::new(r, q, surface)?`; `LocalVolProcess::new(params)?`; `LogEuler::new()` | `src/volatility/local_vol.rs:272`; `src/monte_carlo/process/local_vol.rs:82, 138`; `discretization/euler.rs:102` |
| `CreditLineProcess` + `CreditLineDiscretization` | `UtilizationParams::new(kappa, theta, sigma)?`; `InterestRateSpec::Floating { params: HullWhite1FParams::new(...)?, initial }`; `CreditSpreadParams::new(kappa, theta, sigma, initial)?`; `CreditLineProcessParams::new(util, rate, spread).with_correlation(corr)`; `CreditLineProcess::new(params)`; `CreditLineDiscretization::new(Some(&corr))?` | `src/monte_carlo/process/credit_line.rs:54, 125, 228, 243, 335`; `discretization/credit_line.rs:43` |
| `PathDependentPricer::price_with_lrm_greeks_from_payoff` | `price_with_lrm_greeks_from_payoff(&self, process: &GbmProcess, initial_spot, time_grid, payoff: &P, currency, discount_factor) -> Result<LrmGreeks>` (`price: MoneyEstimate`, `delta: Estimate`, `vega: Estimate` scaled per 1% vol!) | `src/monte_carlo/pricer/path_dependent/pricer.rs:755-763`, `greeks/lrm.rs:37-45` |
| `finite_diff_delta_from_inputs` / `gamma` | `finite_diff_delta_from_inputs(inputs: &FiniteDiffInputs<...>, initial_spot, bump_size) -> Result<(f64, f64)>`; `finite_diff_gamma_from_inputs(...) -> Result<(f64, f64)>` | `src/monte_carlo/greeks/finite_diff.rs:46-61, 247-251, 313-317` |
| `simulate_paths` | `simulate_paths(spec: &PathSimulationSpec) -> Result<PathSummary>` (note: `ProcessSpec::Heston` takes 1-element `initial_state: vec![100.0]` and derives `v0` from params!) | `src/monte_carlo/simulate/spec.rs:112-115, 254-303`, `simulate/mod.rs:68` |
| `CholeskyFbm` | `CholeskyFbm::new(times: &[f64], hurst: f64) -> Result<Self>`; `FractionalNoiseGenerator::generate(&self, normals: &[f64], out: &mut [f64])` | `src/monte_carlo/rng/fbm.rs:113, 136` |

### Group-by-Group Blueprint (6 Groups, 24 Cases)

1. **Group `mc_parallel_scaling`** (4 cases, `52` steps — keeps serial brisk at ~15–60 ms/iter!):
   - `gbm_40000_serial` (`Throughput::Elements(40_000)`): `McEngineConfig::uniform(40_000, 1.0, 52)?.parallel(false).antithetic(false)` with `gbm()`, `exact_gbm()`, `european_call(52)`, `philox()`, `&[SPOT]`, `discount()`.
   - `gbm_40000_parallel` (`Throughput::Elements(40_000)`): identical config with `.parallel(true)`.
   - `heston_20000_serial` (`Throughput::Elements(20_000)`): `McEngineConfig::uniform(20_000, 1.0, 52)?.parallel(false).antithetic(false)` with `heston()`, `qe_heston()`, `european_call(52)`, `philox()`, `&[SPOT, 0.04]`, `(-0.03_f64).exp()`.
   - `heston_20000_parallel` (`Throughput::Elements(20_000)`): identical config with `.parallel(true)`.
   - **Preflight**:
     - Run BOTH serial and parallel engines in preflight and call `validity::check_repeat(&serial, &parallel)` (**asserts exact `to_bits()` identity** on `mean`, `stderr`, `ci_95`, `std_dev`!).
     - Call `validity::check_estimate(&checked, num_paths, num_paths)`.
     - Check against `bs_price` (tolerance `1e-8` bias) for GBM and `heston_call_price_fourier` (tolerance `0.05` bias for 52-step QE) for Heston!

2. **Group `mc_payoffs`** (6 cases, all serial GBM/`ExactGbm` with `philox()`, sized to ~5–30 ms/iter):
   - `asian_arith`: `5_000` paths × `52` steps (`Throughput::Elements(5_000)`), `fixtures::asian_call(52)`.
     - Preflight: `check_estimate`, `check_repeat`, `check_against_reference` vs `arithmetic_asian_tw_price(&market, 52)` with `0.15` bias allowance (Turnbull-Wakeman approx).
   - `barrier_cont`: `5_000` paths × `52` steps (`Throughput::Elements(5_000)`), `fixtures::barrier_up_out(52)` (Up-and-Out Call, barrier 120.0, continuous Brownian bridge).
     - Preflight: `check_estimate`, `check_repeat`, `check_against_reference` vs `barrier_price(&BarrierParams::new(SPOT, STRIKE, 120.0, 1.0, RATE, DIV, VOL), BarrierType::UpAndOut, OptionType::Call)` with `0.05` bias allowance.
   - `lookback_cont`: `5_000` paths × `52` steps (`Throughput::Elements(5_000)`), `Lookback::new(OptionType::Call, STRIKE, 1.0, 52).with_continuous_monitoring(VOL)?`.
     - Preflight: `check_estimate`, `check_repeat`, `check_against_reference` vs `fixed_strike_lookback_call(SPOT, STRIKE, 1.0, RATE, DIV, VOL, SPOT)` with `0.15` bias allowance.
   - `autocallable_12q`: `5_000` paths × `36` steps over `3.0` years (`TimeGrid::uniform(3.0, 36)`, `Throughput::Elements(5_000)`). Quarterly observation dates `obs_dates: Vec<f64> = (1..=12).map(|q| grid.times()[q * 3]).collect()`, `autocall_barriers: vec![1.05; 12]`, `coupon_barriers: vec![0.80; 12]`, `coupons: vec![0.02; 12]`, `memory_coupons: true`, `final_barrier: 0.70`, `final_payoff_type: FinalPayoffType::KnockInPut { strike_ratio: 1.0 }`, `cap_level: 1.5`, `notional: 100.0`, `initial_spot: SPOT`, `payment_df_ratios: obs_dates.iter().map(|&t| (-RATE * (t - 3.0)).exp()).collect()`, `discount_factor = (-RATE * 3.0).exp()`.
     - Preflight: `check_estimate`, `check_repeat`, bounds `0.0 < mean < 100.0 * (1.0 + 12.0 * 0.02)` (strictly positive & bounded by max principal + coupons), `stderr > 0.0`.
   - `cliquet_12m`: `5_000` paths × `48` steps over `1.0` year (`TimeGrid::uniform(1.0, 48)`, `Throughput::Elements(5_000)`). Monthly reset dates `reset_dates: Vec<f64> = (1..=12).map(|m| grid.times()[m * 4]).collect()`, `local_cap: 0.05`, `local_floor: -0.03`, `global_cap: 0.25`, `global_floor: 0.0`, `notional: 100.0`, `initial_spot: SPOT`, `payoff_type: CliquetPayoffType::Additive`.
     - Preflight: `check_estimate`, `check_repeat`, bounds `0.0 < mean < 100.0 * 0.25 * discount()` (capped by discounted global cap).
   - `range_accrual_252`: `2_000` paths × `252` steps over `1.0` year (`TimeGrid::uniform(1.0, 252)`, `Throughput::Elements(2_000)`). `obs_dates = grid.times()[1..].to_vec()`, `RangeAccrualPayoff::new(obs_dates, 85.0, 115.0, 0.08, 100.0)?`.
     - Preflight: `check_estimate`, `check_repeat`, bounds `0.0 < mean < 100.0 * 0.08 * discount()`.

3. **Group `mc_processes`** (6 cases, ~5–40 ms/iter each):
   - `rough_bergomi` (`Throughput::Elements(500)` paths, `500` paths × `64` steps):
     - `RoughBergomiParams::new(RATE, DIV, HurstExponent::new(0.1)?, 1.9, -0.9, ForwardVarianceCurve::flat(0.04)?)?`, `RoughBergomiEuler::new()`, `RiemannLiouvilleVolterra::new(1.0, 64, 0.1)?`, `TimeGrid::uniform(1.0, 64)?`, `European::new(OptionType::Call, STRIKE, 1.0, 64)`.
     - Timed loop: 500 paths using `PhiloxRng::new(SEED).split(path_id)`, generating `normals` (len `128`), `volterra.generate(&normals, &mut fbm_increments)`, extracting `driving[s] = normals[2 * s]`, calling `simulate_path_fractional(&mut path_rng, &FractionalPath { time_grid, process, disc, initial_state: &[SPOT], currency: Currency::USD, fbm_increments: &fbm_increments, fbm_z_index: 1, aux: Some((2, &driving)) }, &mut payoff, &mut state, &mut z, &mut work)` and accumulating discounted payoff into `OnlineStats` (~5–15 ms/iter).
     - Preflight: finite mean > 0, positive stderr, exact `to_bits()` repeat, and martingale spot check (separate untimed run with `strike = 0.0` or forward check: `E[S_1] ≈ 100 * exp(0.03)` within `6 * stderr + 0.5`).
   - `cheyette_rough` (`Throughput::Elements(500)` paths, `500` paths × `64` steps):
     - `CheyetteRoughVolParams::new(0.03, BaseVolatility::flat(0.005)?, HurstExponent::new(0.1)?, 1.5, -0.3, &[(0.0, 0.025), (1.0, 0.03), (5.0, 0.035)])?`, `CheyetteRoughVolProcess::new(params)`, `CheyetteRoughEuler::new()`, `RiemannLiouvilleVolterra::new(1.0, 64, 0.1)?`, `initial_state = &[0.0, 0.0]`, local `ShortRateCallPayoff { strike: 0.03, maturity_step: 64, last: 0.0 }` reading `state.get_key(StateKey::ShortRate)`.
     - Timed loop: 500 paths via `simulate_path_fractional` + `OnlineStats` (~5–15 ms/iter).
     - Preflight: finite mean > 0, `stderr > 0.0`, `mean < 0.05` (reasonable short-rate call), exact `to_bits()` repeat.
   - `schwartz_smith` (`Throughput::Elements(5_000)` paths, `5_000` paths × `52` steps):
     - `fixtures::schwartz_smith()`, `fixtures::exact_ss(SS_RHO)`, `initial_state = &[0.0, SPOT.ln()]`, `fixtures::european_call(52)`, `serial_engine(5_000, 52)` (~5–15 ms/iter).
     - Preflight: `check_estimate`, `check_repeat`, and verify `futures_price(1.0)` martingale consistency (`strike = 0.0` untimed call mean / `discount()` ≈ `process.futures_price(1.0)` within `6 * stderr`).
   - `cir_qe` (`Throughput::Elements(5_000)` paths, `5_000` paths × `52` steps):
     - `fixtures::cir()` (`kappa=2.0, theta=0.04, sigma=0.3`), `fixtures::qe_cir()`, `initial_state = &[0.04]`, `European::new(OptionType::Call, 0.04, 1.0, 52)`, `serial_engine(5_000, 52)`, `discount_factor = (-0.04_f64).exp()` (~5–15 ms/iter).
     - Preflight: `check_estimate`, `check_repeat`, `0.0 < mean < 0.04` (at-the-money CIR rate call), plus untimed `strike = 0.0` mean check `E[v_1] == theta + (v_0 - theta)*exp(-kappa*T) = 0.04` within `6 * stderr`.
   - `local_vol` (`Throughput::Elements(2_000)` paths, `2_000` paths × `100` steps):
     - Flat `LocalVolSurface::new(vec![0.5, 1.0], vec![80.0, 100.0, 120.0], vec![0.20; 6])?` (using flat 20% local vol lets preflight compare directly against exact `bs_price` with 100-step LogEuler allowance, OR skewed `vec![0.25, 0.20, 0.16, 0.24, 0.20, 0.17]` — wait: flat 20% STILL runs the full bilinear interpolation lookup in `LocalVolSurface::value(t, s)` on every step AND has an exact Black-Scholes analytical reference! Even better: vary slightly or keep flat 20% for exact BS reference — let's use flat 20% with 3 expiries × 5 strikes `[70, 85, 100, 115, 130]` so binary-search + bilinear interpolation runs identically to a skewed surface AND BS is exact!).
     - `LocalVolProcess::new(LocalVolParams::new(RATE, DIV, surface)?)?`, `LogEuler::new()`, `european_call(100)`, `serial_engine(2_000, 100)` (~8–20 ms/iter).
     - Preflight: `check_estimate`, `check_repeat`, `check_against_reference` vs `bs_price` with `0.05` bias allowance.
   - `credit_line` (`Throughput::Elements(2_000)` paths, `2_000` paths × `52` steps):
     - `corr = [[1.0, 0.15, 0.35], [0.15, 1.0, -0.10], [0.35, -0.10, 1.0]]` (verify PSD: det = `1 - 0.0225 - 0.1225 - 0.01 - 0.0105 = 0.8345 > 0`, strictly PD!).
     - `util = UtilizationParams::new(0.8, 0.50, 0.15)?.with_spread_sensitivity(0.20)?`;
     - `rate = InterestRateSpec::Floating { params: HullWhite1FParams::new(0.10, 0.01, 0.03)?, initial: 0.03 }`;
     - `spread = CreditSpreadParams::new(0.50, 0.02, 0.08, 0.02)?`;
     - `params = CreditLineProcessParams::new(util, rate, spread).with_correlation(corr)`;
     - `initial_state = params.initial_state(0.40)`;
     - `process = CreditLineProcess::new(params)`; `disc = CreditLineDiscretization::new(Some(&corr))?`;
     - `payoff = European::new(OptionType::Call, 0.50, 1.0, 52)` (reads `SPOT = utilization` in `[0, 1]`), `serial_engine(2_000, 52)` (~10–25 ms/iter).
     - Preflight: `check_estimate`, `check_repeat`, bounds `0.0 < mean < 0.50`.

4. **Group `mc_greeks`** (3 cases, `5_000` paths × `52` steps, serial GBM/`ExactGbm`, ~5–30 ms/iter):
   - Reference: `bs = bs_greeks(&OptionMarketParams { spot: SPOT, strike: STRIKE, rate: RATE, dividend_yield: DIV, volatility: VOL, time_to_expiry: 1.0, option_type: OptionType::Call }, 365.0)?.expect("regular domain")` (NOTE: `bs.vega` is per 1% vol, matching `LrmGreeks.vega`!).
   - `lrm_delta_vega` (`Throughput::Elements(5_000)` paths):
     - `pricer = PathDependentPricer::new(PathDependentPricerConfig::new(5_000).with_seed(SEED).with_parallel(false))` (note: default `antithetic = false`, `use_sobol = false`, `5_000 * 53 = 265_000 <= 4_000_000` limit!).
     - Timed call: `pricer.price_with_lrm_greeks_from_payoff(&process, SPOT, TimeGrid::uniform(1.0, 52)?, &european_call(52), Currency::USD, discount())` (~10–25 ms/iter).
     - Preflight: `res.price.mean.amount()` vs `bs_price` within `6 * res.price.stderr + 1e-8`; `(res.delta.mean - bs.delta).abs() <= 6.0 * res.delta.stderr + 1e-6`; `(res.vega.mean - bs.vega).abs() <= 6.0 * res.vega.stderr + 1e-6`; exact `to_bits()` repeat on `price.mean`, `delta.mean`, `vega.mean`.
   - `finite_diff_delta_crn` (`Throughput::Elements(5_000)` paired paths):
     - `engine = serial_engine(5_000, 52)`, `inputs = FiniteDiffInputs { engine: &engine, rng: &rng, process: &process, disc: &disc, payoff: &payoff, currency: Currency::USD, discount_factor: discount() }`.
     - Timed call: `finite_diff_delta_from_inputs(&inputs, black_box(SPOT), black_box(0.01))` (~10–25 ms/iter).
     - Preflight: `delta.is_finite()`, `stderr > 0.0`, `(delta - bs.delta).abs() <= 6.0 * stderr + 0.002`, exact `to_bits()` repeat.
   - `finite_diff_gamma_crn` (`Throughput::Elements(5_000)` paired paths):
     - Same `FiniteDiffInputs`, timed call: `finite_diff_gamma_from_inputs(&inputs, black_box(SPOT), black_box(0.02))` (2% bump stabilizes piecewise-linear call gamma; ~15–35 ms/iter).
     - Preflight: `gamma.is_finite()`, `stderr > 0.0`, `(gamma - bs.gamma).abs() <= 6.0 * stderr + 0.005`, exact `to_bits()` repeat.

5. **Group `mc_simulate_paths`** (3 cases, ~5–30 ms/iter):
   - `gbm_5000x100` (`Throughput::Elements(5_000)` paths):
     - `PathSimulationSpec { process: ProcessSpec::Gbm(GbmParams::new(RATE, DIV, VOL)?), scheme: SchemeSpec::Default, initial_state: vec![SPOT], time_grid: TimeGridSpec::Uniform { expiry: 1.0, num_steps: 100 }, num_paths: 5_000, seed: SEED, antithetic: false, fbm: None }`.
     - Timed call: `simulate_paths(black_box(&spec))`.
     - Preflight: `summary.validate()? == [5_000, 101, 1]`, `summary.terminal_values(0)?.unwrap()` mean within `6 * stderr` of `SPOT * ((RATE - DIV) * 1.0).exp()`, exact `to_bits()` repeat on `summary.values`.
   - `heston_2000x52` (`Throughput::Elements(2_000)` paths):
     - `PathSimulationSpec { process: ProcessSpec::Heston(HestonProcessParams::new(0.03, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04)?), scheme: SchemeSpec::Default, initial_state: vec![SPOT], time_grid: TimeGridSpec::Uniform { expiry: 1.0, num_steps: 52 }, num_paths: 2_000, seed: SEED, antithetic: false, fbm: None }` (NOTE: 1-element `initial_state: vec![SPOT]`, Heston reads `v0` from params and returns `dim = 2` `[spot, variance]`!).
     - Timed call: `simulate_paths(black_box(&spec))`.
     - Preflight: `summary.validate()? == [2_000, 53, 2]`, terminal spot mean within `6 * stderr + 0.5` of `SPOT * 0.03_f64.exp()`, all variances `>= 0.0`, exact `to_bits()` repeat on `summary.values`.
   - `path_capture_500_of_5000` (`Throughput::Elements(5_000)` paths):
     - `engine = fixtures::capture_engine(5_000, 52, 500)`, `process = fixtures::gbm()`, `disc = fixtures::exact_gbm()`, `payoff = fixtures::european_call(52)`, `rng = fixtures::philox()`, `process_params = process.metadata()`.
     - Timed call: `engine.price_with_capture(McPricingInputs { ... }, process_params.clone())`.
     - Preflight (do NOT call `validity::check_estimate` because `median` is `Some`!):
       - `res.estimate.num_paths == 5_000`, `res.estimate.num_simulated_paths == 5_000`, `res.estimate.mean.currency() == Currency::USD`, `res.estimate.median.is_some()`, `res.estimate.min <= res.estimate.percentile_25 <= res.estimate.median <= res.estimate.percentile_75 <= res.estimate.max`.
       - `let ds = res.paths.as_ref().expect("captured paths"); assert_eq!(ds.num_paths_total, 5_000); assert!(ds.paths.len() > 250 && ds.paths.len() < 750);` (deterministic Bernoulli around 500).
       - `check_against_reference(&res.estimate, bs_ref, 1e-8)` and exact `to_bits()` repeat on `estimate.mean`, `estimate.stderr`, `estimate.median`, and captured path count.

6. **Group `mc_cholesky_fbm`** (2 cases: `64`, `128`, mirroring `mc_scaling.rs:643-676`):
   - `Throughput::Elements((n * (n + 1) / 2) as u64)` (triangular kernel terms), `BenchmarkId::from_parameter(n)`.
   - Fixture: `times = (0..=n).map(|i| i as f64 / n as f64).collect::<Vec<_>>()`, `gen = CholeskyFbm::new(&times, 0.1)?`, `normals` drawn from `philox()` outside `b.iter`, `out = vec![0.0; n]`.
   - Timed call: `gen.generate(black_box(&normals), &mut out); assert!(out[n - 1].is_finite()); black_box(&out);` (~2 µs for 64, ~10 µs for 128).
   - **Preflight**:
     - `assert_eq!(gen.num_steps(), n); assert_eq!(gen.normals_per_step(), 1);`
     - Exact `to_bits()` repeat on `out`.
     - Exact algebraic covariance check (`L L^T == Σ`): run `gen.generate(&e_col, &mut col_out)` across all `n` basis vectors `e_0..e_{n-1}` (64 or 128 calls, <1 ms total!) to recover `L`, then check for selected `(i, j)` pairs (or full `i <= j`) that `(L L^T)_{i,j}` matches `fbm_increment_covariance(times[i], times[i + 1], times[j], times[j + 1], HurstExponent::new(0.1)?)` within `1e-12` — verifies variance `dt^(2H)`, negative lag-1 autocorrelation (`H = 0.1 < 0.5`), and full covariance matrix with ZERO sampling noise!

---

## Target 3: Existing Targets, Manifest, Docs & `mise.toml`

### 3.1 `finstack-quant/models/benches/migration_matrix.rs`
- **4 Existing Criterion IDs to preserve verbatim** (group `"migration"`, lines 156–215):
  1. `migration/simulate_1000_physical_paths/5`
  2. `migration/simulate_1000_physical_paths/10`
  3. `migration/empirical_matrix_500_per_state_2500_physical_paths/5`
  4. `migration/empirical_matrix_500_per_state_5000_physical_paths/10`
- **New imports to add**: `project` from `finstack_quant_models::credit::migration::{GeneratorMatrix, MigrationSimulator, RatingPath, RatingScale, TransitionMatrix, project};`.
- **4 New Cases to add** (2 new groups or sub-IDs — recommended separate groups so `--filter` is crisp and existing `migration/` untouched):
  - Group `generator_from_transition` with `BenchmarkId::from_parameter(n)` for `n in [5usize, 10]`, `Throughput::Elements((n * n) as u64)`:
    - Fixture: `let gen_true = build_generator(n); let p1 = project(&gen_true, 1.0).expect("valid 1y projection");`
    - Timed call: `GeneratorMatrix::from_transition_matrix(black_box(&p1), black_box(Some(1e-6)))` (~50–250 µs/iter).
    - Preflight: `q = run()?; q2 = run()?;` check `q.n_states() == n`, `q.round_trip_error() < 1e-6`, `let p_rt = project(&q, 1.0)?;` verify `||p_rt - p1||_inf < 1e-6`, every row of `q.to_rows()` sums to `0.0` within `1e-9`, absorbing row is all `0.0`, exact `to_bits()` repeat on `q.to_rows()`.
  - Group `projection_exp_qt` with `BenchmarkId::from_parameter(n)` for `n in [5usize, 10]`, `Throughput::Elements((n * n) as u64)`:
    - Fixture: `let gen_mat = build_generator(n);`
    - Timed call: `project(black_box(&gen_mat), black_box(HORIZON))` (`HORIZON = 5.0`, ~10–60 µs/iter).
    - Preflight: `p = run()?; p2 = run()?;` check `p.n_states() == n`, `p.horizon() == HORIZON`, every row sums to `1.0` within `1e-12`, every entry `(from, to)` matches the existing analytical `expected_probability(from, to, n)` within `1e-11`! (Our `build_generator(n)` already has the exact closed-form `expected_probability` right there in `migration_matrix.rs:42-68`!), exact `to_bits()` repeat on `p.to_rows()`.
  - Register in `criterion_group!(benches, benchmark_migration, benchmark_generator_and_projection);`.

### 3.2 `finstack-quant/models/benches/liquidity.rs`
- **2 Existing Criterion IDs to preserve verbatim** (group `"models_liquidity_estimators"`, lines 8–40):
  1. `models_liquidity_estimators/roll_effective_spread_16384`
  2. `models_liquidity_estimators/amihud_illiquidity_16384`
- **New imports to add**:
  `use finstack_quant_models::liquidity::{AlmgrenChrissModel, LiquidityProfile, TradeParams, amihud_illiquidity, kyle_volume_proxy, roll_effective_spread};`
- **3 New Cases to add**:
  - Group `almgren_chriss_trajectory` with IDs `20_steps` (`num_buckets = 20`) and `252_steps` (`num_buckets = 252`), `Throughput::Elements(num_buckets as u64)`:
    - Fixture: `profile = LiquidityProfile::new("BENCH-EQ", 100.0, 99.95, 100.05, 1_000_000.0, 500.0, 0.0005)?;`
    - `params = TradeParams { quantity: 250_000.0, horizon_days: 5.0, daily_volatility: 0.02, profile, reference_price: Some(100.0) };`
    - `model = AlmgrenChrissModel::new(1e-7, 2e-6, 1.0)?;` (**CRITICAL**: `delta` MUST be `1.0`!)
    - `risk_aversion = 1e-6_f64;`
    - Timed call: `model.optimal_trajectory(black_box(&params), black_box(num_buckets), black_box(risk_aversion))` (~1–15 µs/iter).
    - Preflight: `traj.quantities.len() == num_buckets`, `traj.remaining.len() == num_buckets + 1`, `traj.remaining[0] == 250_000.0`, `traj.remaining[num_buckets] == 0.0`, conservation `(traj.quantities.iter().sum::<f64>() - 250_000.0).abs() < 1e-6`, front-loading monotonicity (with `risk_aversion > 0`, `traj.quantities[0] > traj.quantities[num_buckets - 1]`), `traj.expected_cost > 0.0 && traj.cost_variance > 0.0`, exact `to_bits()` repeat on `expected_cost`, `cost_variance`, and `quantities`.
  - In `models_liquidity_estimators` (or separate group — check ID requested: `kyle_lambda_16384` inside `models_liquidity_estimators`, matching `roll_effective_spread_16384` & `amihud_illiquidity_16384`, `Throughput::Elements(16_384)`):
    - Fixture: same 16,384 `returns` (`+/- 0.01`) and `share_volumes: Vec<f64> = (0..16_384).map(|i| 10_000.0 + i as f64).collect()`, `reference_price = 100.0`.
    - Timed call: `kyle_volume_proxy(black_box(&returns), black_box(&share_volumes), black_box(100.0))` (~150–400 µs/iter).
    - Preflight: compare against direct sum `100.0 * (0..16_384).map(|i| 0.01 / (10_000.0 + i as f64)).sum::<f64>() / 16_384.0` within `expected * 1e-12`, plus exact `to_bits()` repeat.

### 3.3 `finstack-quant/models/Cargo.toml`
Current `[[bench]]` block is at lines 55–74 (`autobenches = false` at line 10). Add the 6 new targets cleanly right after line 73:
```toml
[[bench]]
name = "pde_solvers"
harness = false

[[bench]]
name = "tree_pricing"
harness = false

[[bench]]
name = "volatility_models"
harness = false

[[bench]]
name = "closed_form_and_rates"
harness = false

[[bench]]
name = "correlation_and_credit"
harness = false

[[bench]]
name = "mc_extended"
harness = false
```
(Coordinate with the worker so all 6 new `[[bench]]` entries are added without duplicates.)

### 3.4 Documentation Fixes (`README.md` & `benches/README.md`)
1. **`finstack-quant/models/README.md` lines 36–39** (currently stale!):
   - Currently reads:
     > `The crate has **no cargo features**; [features] default = []. Rayon is an unconditional dependency. A few convenience entry points (`EuropeanPricer`, `pricer::heston`, `greeks::gbm_european`) force serial execution under `#[cfg(target_arch = "wasm32")]` because no thread pool exists there.`
   - Ground truth in `finstack-quant/models/Cargo.toml:31-46`:
     - Optional/default feature: `json-schema` (`default = ["json-schema", "finstack-quant-core/default", "finstack-quant-cashflows/default"]`). There is no `mc` feature; all numerical modules including Monte Carlo are always compiled.
     - `rayon = "1.11"` is target-gated under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` (NOT unconditional; wasm32 builds exclude rayon and run serially).
   - Update lines 36–39 accurately while keeping all doctest code blocks intact (`src/lib.rs:64-66` compiles `README.md` under `#[cfg(doctest)]`!).
2. **`finstack-quant/models/benches/README.md`**:
   - Update line 3 ("five Criterion targets" -> "eleven Criterion targets") and lines 8–15 summary table to list all 11 targets with exact case counts (updating `fourier_pricing`, `migration_matrix` [4 -> 8], `liquidity` [2 -> 5], plus the 6 new targets: `pde_solvers`, `tree_pricing`, `volatility_models`, `closed_form_and_rates`, `correlation_and_credit` [17], `mc_extended` [24]).
   - Document the new benchmark groups, throughput units, seeds, and preflight checks in the same concise, accurate style as lines 50–106.
   - Fix any stale `fourier_pricing` notes if modified by other M0 targets.

### 3.5 `mise.toml` Exact Runner Syntax (`mise.toml:304-312, 363-377, 434-478`)
- **Smoke / preflight check (no timing baseline written)**:
  ```sh
  mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --test
  mise run rust-bench-crate -- finstack-quant-models mc_extended --test
  mise run rust-bench-crate -- finstack-quant-models migration_matrix --test
  mise run rust-bench-crate -- finstack-quant-models liquidity --test
  ```
- **Filter specific group/case**:
  ```sh
  mise run rust-bench-crate -- finstack-quant-models mc_extended --test --filter '^mc_parallel_scaling/'
  ```
- **Capture & save `pre-opt` baseline** (writes JSON/raw data under `target/criterion/<group>/<id>/pre-opt/estimates.json`):
  ```sh
  mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --save-baseline pre-opt
  ```
- **Compare against `pre-opt` baseline** (later milestones):
  ```sh
  mise run rust-bench-crate -- finstack-quant-models correlation_and_credit --baseline pre-opt
  ```
- **Supported env overrides** (defaults shown):
  - `FQ_BENCH_SAMPLE_SIZE=10`
  - `FQ_BENCH_WARM_UP_TIME=1` (seconds)
  - `FQ_BENCH_MEASUREMENT_TIME=1` (seconds)
  - `FQ_BENCH_NRESAMPLES=1000`
  - Always passes `--noplot`. `--save-baseline` and `--baseline` are mutually exclusive and cannot accompany `--test`.
- **Crate lint & test**:
  - `mise run rust-lint-crate -- finstack-quant-models` (fmt + clippy `-D warnings` on lib/tests/bins/examples; skips benches)
  - `mise run rust-test-crate -- finstack-quant-models` (lib + consolidated `models` integration test via nextest; add `--slow` for ignored tests)
