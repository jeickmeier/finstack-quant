# Explorer 2 Handoff — M0 Iteration 1

Complete, compiler-verified API and preflight blueprint for:
1. **Target 1**: `finstack-quant/models/benches/volatility_models.rs` (`[[bench]] name = "volatility_models"`)
2. **Target 2**: `finstack-quant/models/benches/closed_form_and_rates.rs` (`[[bench]] name = "closed_form_and_rates"`)
3. **Target 3**: `finstack-quant/models/benches/fourier_pricing.rs` (polish + `cos_merton_jump` + `cos_vg`)

---

## 0. Global Benchmark Rules & Workspace Lint Constraints

Verified from `Cargo.toml:182-234`, `finstack-quant/models/Cargo.toml:10-76`, and `finstack-quant/models/src/lib.rs:1-18`:

- **No `src/` edits in M0**: Only `finstack-quant/models/Cargo.toml` (`[[bench]]` entries with `harness = false`), `finstack-quant/models/benches/**`, and READMEs.
- **No `#![allow(...)]` needed in benches**: `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::unreachable`, and `clippy::float_cmp` are only in `src/lib.rs` (not `[workspace.lints]`). Follow `fourier_pricing.rs` and `liquidity.rs` — omit crate-level `#![allow(...)]`.
- **Workspace lints enforced on all targets (including benches)**:
  - `unsafe_code = "deny"`, `missing_docs = "deny"` (**keep all helper structs/fns/consts private**, or document them if `pub`!), `too_many_arguments = "deny"` (**max 7 args** on any helper fn), `lossy_float_literal = "deny"`, `needless_borrow = "deny"`, `redundant_clone = "deny"`, `redundant_field_names = "deny"`, `manual_assert = "deny"`, `manual_let_else = "deny"`, `map_clone = "deny"`.
- **Available crates in `models` benches** (from `finstack-quant/models/Cargo.toml:13-53`):
  - `criterion` (`0.8`), `finstack_quant_models`, `finstack_quant_core`, `nalgebra` (`0.35`), `time` (with `macros`, so `time::macros::date!(2025 - 01 - 01)` works!), `num_complex` (`0.4`).
- **Benchmark hygiene** (matching `benches/README.md:17-49`):
  - Build fixtures and run all numerical + `to_bits()` repeat preflight assertions **inside Criterion's selected-case closure, before `b.iter`**, so `--filter` skips unrelated preflights.
  - Consume complete outputs through `std::hint::black_box`.
  - Valid-case `Result`s use `.expect(...)` inside `b.iter` so unexpected errors fail loudly.
  - Set `group.throughput(Throughput::Elements(...))` on every group.
  - Keep every case fast (`~50 µs` to `~80 ms/iter`; use `group.sample_size(10)` or `group.sample_size(20)` on the two heavy iterative solvers: `rough_heston_fourier` and `local_vol_calibration`).

### Cargo.toml `[[bench]]` Additions Needed
Add to `finstack-quant/models/Cargo.toml` (after line 73):
```toml
[[bench]]
name = "volatility_models"
harness = false

[[bench]]
name = "closed_form_and_rates"
harness = false
```

---

## 1. Target 1: `finstack-quant/models/benches/volatility_models.rs`

### Verified Imports
```rust
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::surfaces::{
    FxAtmConvention, FxButterflyConvention, FxDeltaConvention, FxDeltaVolSurface, VolGridOpts,
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::money::fx::CurrencyPair;
use finstack_quant_models::closed_form::{
    bachelier_call, bachelier_put, black_call, black_put, bs_price_unchecked,
};
use finstack_quant_models::types::{OptionContractParams, OptionType};
use finstack_quant_models::volatility::arbitrage::{
    ArbitrageCheckConfig, ArbitrageStatus, check_surface,
};
use finstack_quant_models::volatility::local_vol::{LocalVolGridKind, LocalVolSurface};
use finstack_quant_models::volatility::rough_heston::{
    RoughHestonControls, RoughHestonFourierParams,
};
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};
use finstack_quant_models::volatility::svi::{SviParams, calibrate_svi};
use finstack_quant_models::volatility::variance_replication::carr_madan_forward_variance;
use finstack_quant_models::volatility::{
    delta_to_strike, get_fx_delta_pillar_vols, get_fx_delta_vol, get_surface_vol_clamped,
    implied_vol_bachelier, implied_vol_black, materialize_fx_delta_surface,
};
use std::hint::black_box;
```

### Shared Local Helper: SSVI Arbitrage-Free Surface (for LocalVol & Arbitrage Benchmarks)
> **Visibility gotcha**: `volatility::local_vol::test_support::Ssvi` (`src/volatility/local_vol.rs:613`) is `#[cfg(test)] pub(crate)`, so it is NOT accessible from `benches/`. Define a tiny 25-line private helper in `volatility_models.rs` with the exact same Gatheral & Jacquier (2014) SSVI formula (`sigma0 = 0.20, rho = -0.50, eta = 0.60`, which satisfies `eta * (1 + |rho|) = 0.90 <= 2.0` so it is strictly free of butterfly and calendar arbitrage everywhere!):
```rust
struct Ssvi {
    sigma0: f64,
    rho: f64,
    eta: f64,
}

const SKEWED_SSVI: Ssvi = Ssvi {
    sigma0: 0.20,
    rho: -0.50,
    eta: 0.60,
};

impl Ssvi {
    fn total_variance(&self, k: f64, t: f64) -> (f64, f64, f64, f64) {
        let theta = self.sigma0 * self.sigma0 * t;
        let phi = self.eta / theta.sqrt();
        let root = ((phi * k + self.rho).powi(2) + 1.0 - self.rho * self.rho).sqrt();
        let w = 0.5 * theta * (1.0 + self.rho * phi * k + root);
        let dw_dk = 0.5 * theta * phi * (self.rho + (phi * k + self.rho) / root);
        let d2w_dk2 = 0.5 * theta * phi * phi * (1.0 - self.rho * self.rho) / root.powi(3);
        let dw_dtheta = 0.5 * (1.0 + self.rho * phi * k + root)
            - 0.25 * phi * k * (self.rho + (phi * k + self.rho) / root);
        (w, self.sigma0 * self.sigma0 * dw_dtheta, dw_dk, d2w_dk2)
    }

    fn implied_vol(&self, k: f64, t: f64) -> f64 {
        (self.total_variance(k, t).0 / t).sqrt()
    }

    fn local_vol(&self, k: f64, t: f64) -> f64 {
        let (w, dw_dt, dw_dk, d2w_dk2) = self.total_variance(k, t);
        let density = 1.0 - k / w * dw_dk
            + 0.25 * (-0.25 - 1.0 / w + k * k / (w * w)) * dw_dk * dw_dk
            + 0.5 * d2w_dk2;
        (dw_dt / density).sqrt()
    }

    fn surface(&self, expiries: &[f64], strikes: &[f64], forwards: &[f64]) -> VolSurface {
        let mut vols = Vec::with_capacity(expiries.len() * strikes.len());
        for (&t, &forward) in expiries.iter().zip(forwards) {
            for &strike in strikes {
                vols.push(self.implied_vol((strike / forward).ln(), t));
            }
        }
        VolSurface::from_grid(
            "SSVI",
            expiries,
            strikes,
            &vols,
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("arbitrage-free SSVI surface")
    }
}
```

### Workload-by-Workload Verified Signatures & Blueprints (9 Groups)

#### 1.1 `sabr_smile_eval/{16, 64, 256}`
- **Verified APIs**:
  - `SabrParameters::new(alpha: f64, beta: f64, nu: f64, rho: f64) -> Result<SabrParameters>` (`src/volatility/sabr/parameters.rs:56`)
  - `SabrSmile::new(params: SabrParameters, forward: f64, time_to_expiry: f64, quote_type: VolQuoteType) -> SabrSmile` (`src/volatility/sabr/smile.rs:25`)
  - `SabrSmile::generate_smile(&self, strikes: &[f64]) -> Result<Vec<f64>>` (`src/volatility/sabr/smile.rs:145`)
  - `SabrParameters::implied_vol(&self, forward: f64, strike: f64, time_to_expiry: f64, quote_type: VolQuoteType) -> Result<f64>` (`src/volatility/sabr/expansion.rs:98`)
- **Fixture & Timed Boundary**:
  - `params = SabrParameters::new(0.035, 0.5, 0.40, -0.25).expect("valid SABR")`, `forward = 0.04`, `expiry = 2.0`, `smile = SabrSmile::new(params, forward, expiry, VolQuoteType::BlackLognormal)`.
  - `strikes`: `n` linearly spaced points in `[0.015, 0.075]` (all strictly positive, straddling `forward = 0.04`).
  - Timed call: `smile.generate_smile(black_box(&strikes)).expect("SABR smile")`.
  - Throughput: `Throughput::Elements(n as u64)`.
  - Estimated runtime: `~1 µs` to `~20 µs`.
- **Preflight Assertions**:
  - `vols.len() == n`, all finite and strictly positive (`0.05 < v < 2.0`).
  - Negative skew check: `vols[0] > vols[n - 1]` (since `rho = -0.25 < 0` and `beta = 0.5 < 1`).
  - Independent Hagan (2002) eq. 2.18 ATM formula check:
    ```rust
    let f_beta = forward.powf(1.0 - 0.5);
    let expected_atm = 0.035 / f_beta
        * (1.0
            + expiry
                * ((1.0 - 0.5_f64).powi(2) / 24.0 * 0.035_f64.powi(2) / (f_beta * f_beta)
                    + 0.25 * (-0.25) * 0.5 * 0.40 * 0.035 / f_beta
                    + (2.0 - 3.0 * 0.25_f64.powi(2)) / 24.0 * 0.40_f64.powi(2)));
    let atm = smile.atm_vol().expect("ATM vol");
    assert!((atm - expected_atm).abs() < 1e-13);
    ```
  - Determinism: repeat `smile.generate_smile(&strikes)` and assert bitwise `to_bits()` equality on every element.

#### 1.2 `sabr_calibration/{7_strikes, 15_strikes}`
- **Verified APIs**:
  - `SabrCalibrator::new() -> SabrCalibrator` (`src/volatility/sabr/calibration/calibrator.rs:71`; 9 deterministic starts, `tolerance = 1e-4`, `max_iterations = 2000`)
  - `SabrCalibrator::calibrate(&self, forward: f64, strikes: &[f64], market_vols: &[f64], time_to_expiry: f64, beta: f64, quote_type: VolQuoteType) -> Result<SabrCalibrationOutcome>` (`src/volatility/sabr/calibration/calibrator.rs:177`)
  - `SabrCalibrationOutcome` fields (`src/volatility/sabr/calibration/calibrator.rs:39-58`): `pub parameters: SabrParameters`, `pub quote_errors: Vec<f64>`, `pub max_relative_quote_error: f64`, `pub total_iterations: usize`, `pub residual_evaluations: usize`.
- **Fixture & Timed Boundary**:
  - `true_params = SabrParameters::new(0.035, 0.5, 0.40, -0.25).expect("valid SABR")`, `forward = 0.04`, `expiry = 2.0`, `beta = 0.5`.
  - `strikes`: `n ∈ {7, 15}` linearly spaced in `[0.020, 0.065]` (includes `0.04` or brackets it cleanly; distinct positive strikes).
  - `market_vols`: evaluated from `SabrSmile::new(true_params.clone(), forward, expiry, VolQuoteType::BlackLognormal).generate_smile(&strikes)`.
  - `calibrator = SabrCalibrator::new()`.
  - Timed call: `calibrator.calibrate(black_box(forward), black_box(&strikes), black_box(&market_vols), black_box(expiry), black_box(beta), VolQuoteType::BlackLognormal).expect("SABR calibration")`.
  - Throughput: `Throughput::Elements(n as u64)`.
  - Estimated runtime: `~0.5 ms` to `~3 ms` (9 LM multi-starts × ~10-20 iters × analytical Jacobian).
- **Preflight Assertions**:
  - `outcome.max_relative_quote_error.is_finite() && outcome.max_relative_quote_error < 1e-4`.
  - Residual RMSE: `(outcome.quote_errors.iter().map(|e| e * e).sum::<f64>() / n as f64).sqrt() < 1e-5`.
  - Parameter recovery vs `true_params`: `alpha`, `nu`, `rho` each within `5e-3` of true values; `outcome.parameters.validate().expect("valid")`.
  - Determinism: repeat `calibrator.calibrate(...)` and assert `to_bits()` equality on `parameters.alpha`, `parameters.nu`, `parameters.rho`, and `max_relative_quote_error`.

#### 1.3 `svi_calibration/{11_strikes, 25_strikes}`
- **Verified APIs**:
  - `SviParams::new(a: f64, b: f64, rho: f64, m: f64, sigma: f64) -> Result<SviParams>` (`src/volatility/svi.rs:136`)
  - `SviParams::implied_vol(&self, k: f64, t: f64) -> Result<f64>` (`src/volatility/svi.rs:185`)
  - `SviParams::validate(&self) -> Result<()>` (`src/volatility/svi.rs:240`)
  - `SviParams::durrleman_g(&self, k: f64) -> f64` (`src/volatility/svi.rs:317`)
  - `SviParams::butterfly_violation(&self, k_lo: f64, k_hi: f64, n: usize, tol: f64) -> Option<(f64, f64)>` (`src/volatility/svi.rs:346`)
  - `calibrate_svi(strikes: &[f64], vols: &[f64], forward: f64, expiry: f64, max_vol_error: f64) -> Result<SviParams>` (`src/volatility/svi.rs:423`)
- **Fixture & Timed Boundary**:
  - `true_svi = SviParams::new(0.02, 0.15, -0.30, 0.02, 0.25).expect("valid SVI")` (verified butterfly-free!).
  - `forward = 100.0`, `expiry = 1.0`, `strikes`: `n ∈ {11, 25}` linearly spaced in `[70.0, 130.0]`.
  - `vols`: `strikes.iter().map(|&k| true_svi.implied_vol((k / forward).ln(), expiry).expect("svi vol")).collect()`.
  - Timed call: `calibrate_svi(black_box(&strikes), black_box(&vols), black_box(forward), black_box(expiry), 1e-3).expect("SVI calibration")`.
  - Throughput: `Throughput::Elements(n as u64)`.
  - Estimated runtime: `~100 µs` to `~500 µs`.
- **Preflight Assertions**:
  - `fitted.validate().expect("valid calibrated SVI")`.
  - Durrleman butterfly no-arbitrage check: `assert!(fitted.butterfly_violation(-1.5, 1.5, 201, 1e-10).is_none())` and `assert!(fitted.durrleman_g(0.0) > 0.0)`.
  - Max quote error across all strikes `< 1e-5` (exact SVI data recovery).
  - Determinism: repeat `calibrate_svi(...)` and assert `to_bits()` equality on `a, b, rho, m, sigma`.

#### 1.4 `implied_vol_batch/{black_64, bachelier_64}`
- **Verified APIs**:
  - `implied_vol_black(price: f64, forward: f64, strike: f64, t: f64, is_call: bool) -> Result<f64>` (`src/volatility/implied.rs:137`, re-exported at `volatility::implied_vol_black`)
  - `implied_vol_bachelier(price: f64, forward: f64, strike: f64, t: f64, is_call: bool) -> Result<f64>` (`src/volatility/implied.rs:293`, re-exported at `volatility::implied_vol_bachelier`)
  - Pricing generators: `black_call`, `black_put`, `bachelier_call`, `bachelier_put` (`src/closed_form/{black,bachelier}.rs`).
- **Fixtures & Timed Boundary**:
  - `black_64`: 64 options with `forward = 100.0`, `t = 1.0`, strikes linearly spaced in `[70.0, 130.0]`, smile vols `sigma_i = 0.18 + 0.25 * (k / forward - 1.0).powi(2) - 0.08 * (k / forward - 1.0)`, alternating `is_call = (i % 2 == 0)` (exercises both ITM/OTM conversion paths!). Precompute exact `price_i` via `black_call`/`black_put`.
  - `bachelier_64`: 64 options with `forward = 0.025`, `t = 2.0`, strikes linearly spaced in `[-0.01, 0.06]` (exercises negative strikes too!), `sigma_n_i = 0.006 + 0.002 * ((i % 5) as f64 / 4.0)`, alternating `is_call = (i % 2 == 0)`. Precompute exact `price_i` via `bachelier_call`/`bachelier_put`.
  - Timed call: iterate all 64 and sum or collect `Vec<f64>` (consume full vector via `black_box`).
  - Throughput: `Throughput::Elements(64)`.
  - Estimated runtime: `~20 µs` to `~80 µs`.
- **Preflight Assertions**:
  - For every item: recovered vol matches `true_sigma` within `1e-11`, AND repriced option (`black_call`/`put` or `bachelier_call`/`put`) matches input `price` within `1e-11`.
  - Determinism: repeat batch and check elementwise `to_bits()` equality.

#### 1.5 `local_vol_extract/10x25` and `local_vol_calibration/2x5`
> **CRITICAL SIZING FINDING**: `LocalVolSurface::calibrate` on a skewed surface (`src/volatility/local_vol_calibration.rs:110-174`) runs Levenberg-Marquardt per expiry row with `strikes.len()` parameters, each residual calling a 321×40 1D PDE solve (plus a 641×80 fine replay). On `10x25`, that would run `~1,300+` PDE solves (`>1 s/iter`)! Meanwhile, M3 Feature #18 specifically targets `Bucket::convection` inside `local_vol_calibration.rs`, which is ONLY hit when `LocalVolSurface::calibrate` runs on a **skewed, nonzero-carry** surface (`Bucket::is_time_homogeneous()` at line 50 is `false` only when `start_forward != end_forward`).
> Therefore, split into **two complementary workloads**:
1. **`local_vol_extract/10x25`**:
   - **Verified API**: `LocalVolSurface::from_implied_vol(surface: &VolSurface, forwards: &[f64]) -> Result<LocalVolSurface>` (`src/volatility/local_vol.rs:384`).
   - Fixture: 10 expiries `[0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0]` × 25 strikes linearly spaced in `[70.0, 130.0]`, `spot = 100.0`, `carry = 0.03`, `forwards = expiries.map(|t| spot * (carry * t).exp())`, `surface = SKEWED_SSVI.surface(&expiries, &strikes, &forwards)`.
   - Throughput: `Throughput::Elements(250)`.
   - Estimated runtime: `~30 µs` to `~150 µs`.
   - Preflight: `lv.grid_shape() == (10, 25)`, `lv.kind() == LocalVolGridKind::Pointwise`, all `lv.local_vols()` finite & `> 0.0`; interior nodes (`ei in 1..9`, `si in 2..23`) agree with analytic `SKEWED_SSVI.local_vol((k / f).ln(), t)` within `5e-3`; negative skew check `lv.value(1.0, 85.0) > lv.value(1.0, 115.0)`; `to_bits()` repeat on `local_vols()`.
2. **`local_vol_calibration/2x5`**:
   - **Verified API**: `LocalVolSurface::calibrate(surface: &VolSurface, spot: f64, forwards: &[f64], discount_factors: &[f64], premium_tolerance: f64) -> Result<LocalVolSurface>` (`src/volatility/local_vol.rs:225`).
   - Fixture: `expiries = [0.5, 1.0]`, `strikes = [85.0, 92.5, 100.0, 107.5, 115.0]` (2×5 = 10 nodes), `spot = 100.0`, `rate = 0.05`, `div = 0.02`, `carry = 0.03` (**nonzero carry** so `is_time_homogeneous() == false`!), `forwards = [100.0 * (0.03 * 0.5).exp(), 100.0 * (0.03 * 1.0).exp()]`, `dfs = [(-0.05 * 0.5).exp(), (-0.05 * 1.0).exp()]`, `surface = SKEWED_SSVI.surface(&expiries, &strikes, &forwards)`, `premium_tolerance = 0.03` (verified in `src/monte_carlo/process/local_vol.rs:329,373` to converge on `refinement = 1` without mesh-doubling fallback!).
   - Set `group.sample_size(20)` so measurement completes quickly even if ~25-50 ms/iter.
   - Throughput: `Throughput::Elements(10)`.
   - Preflight: `lv.grid_shape() == (2, 5)`, `lv.kind() == LocalVolGridKind::Calibrated`, all `lv.local_vols()` finite & positive (`0.05 < v < 1.0`), `lv.value(0.25, 92.5) > lv.value(0.25, 107.5)`, `to_bits()` repeat on `local_vols()`.

#### 1.6 `rough_heston_fourier/atm_1y`
> **CRITICAL VISIBILITY & TIMING FINDING**:
> - `FractionalRiccatiSolver` (`src/volatility/rough_heston.rs:72`) is **private**; `char_func` (`line 574`) is `#[cfg(test)]`. Thus `RoughHestonFourierParams::price_european` (`line 637`) is the ONLY public computation API!
> - **Counter-intuitive maturity scaling**: In `tail_bound()` (`line 786`), shorter expiry (`1m`) has much smaller `v0 * t` so frequency decay `g(u)` is ~10× smaller, forcing `cutoff` to 1024+ and multiple panel doublings (10× slower!). Conversely, `T = 1.0` converges on the **very first 3×3 grid** (`steps = [128, 256, 512]`, `panels = [1, 2, 4]`, `cutoff = 128.0`) when `tau = controls.price_abs_tol / scale >= 2e-4` (58M complex Kahan iterations total, `~150–250 ms/iter` pre-M3, dropping to `~15–30 ms/iter` after M3 Feature #18!).
> - Use `group.sample_size(10)` so Criterion takes only ~2–3 seconds total even pre-optimization!
- **Verified APIs**:
  - `RoughHestonFourierParams::new(v0: f64, kappa: f64, theta: f64, vol_of_vol: f64, rho: f64, hurst: f64) -> Result<RoughHestonFourierParams>` (`src/volatility/rough_heston.rs:509`)
  - `RoughHestonControls::new(price_abs_tol: f64, price_rel_tol: f64) -> Result<RoughHestonControls>` (`src/volatility/rough_heston.rs:463`)
  - `RoughHestonFourierParams::price_european(&self, contract: &OptionContractParams, controls: &RoughHestonControls) -> Result<f64>` (`src/volatility/rough_heston.rs:637`)
- **Fixture & Timed Boundary**:
  - `params = RoughHestonFourierParams::new(0.04, 2.0, 0.04, 0.3, -0.7, 0.1).expect("valid rough Heston")`.
  - `contract = OptionContractParams { spot: 1.0, strike: 1.0, rate: 0.0, dividend_yield: 0.0, time_to_expiry: 1.0, option_type: OptionType::Call }`.
  - `controls = RoughHestonControls::new(5e-4, 5e-3).expect("valid controls")` (guarantees first-pass convergence at `cutoff = 128.0`, `steps = 128`, `panels = 1`!).
  - Timed call: `params.price_european(black_box(&contract), black_box(&controls)).expect("rough Heston call")`.
  - Throughput: `Throughput::Elements(1)`.
- **Preflight Assertions**:
  - Exact published independent reference from `src/volatility/rough_heston.rs:1396`: `(price - 0.075_750_688_498).abs() < 5e-4`.
  - Strictly inside `(0.0, 1.0)`.
  - Determinism: repeat `params.price_european(&contract, &controls)` and assert `to_bits()` equality.

#### 1.7 `vol_surface_arbitrage/10x25`
- **Verified APIs**:
  - `ArbitrageCheckConfig` (`src/volatility/arbitrage/engine.rs:17`, implements `Default` at line 52; fields: `check_butterfly`, `check_calendar_spread`, `check_local_vol_density`, `check_call_price_spreads`, `calendar_probe_scope`, `max_volatility`, `forward_prices`, `tolerance`).
  - `check_surface(surface: &VolSurface, config: &ArbitrageCheckConfig) -> Result<ArbitrageReport>` (`src/volatility/arbitrage/engine.rs:149`).
  - `ArbitrageReport` (`src/volatility/arbitrage/types.rs:124`): `pub status: ArbitrageStatus`, `pub violations: Vec<ArbitrageViolation>`, `pub coverage: Vec<CheckCoverage>`.
- **Fixture & Timed Boundary**:
  - Reuse the 10×25 `SKEWED_SSVI` surface & `forwards` from 1.5 (`expiries = [0.25..7.0]`, 25 strikes `[70..130]`).
  - `config = ArbitrageCheckConfig { check_call_price_spreads: true, forward_prices: Some(forwards), ..Default::default() }` (enables all 4 checks: butterfly, calendar spread, Dupire local-vol density, and call-price spreads!).
  - Timed call: `check_surface(black_box(&surface), black_box(&config)).expect("arbitrage check")`.
  - Throughput: `Throughput::Elements(250)`.
  - Estimated runtime: `~40 µs` to `~200 µs`.
- **Preflight Assertions**:
  - `assert_eq!(report.status, ArbitrageStatus::Passed)`.
  - `assert!(report.violations.is_empty())`.
  - `assert!(!report.coverage.is_empty() && report.coverage.iter().all(|c| c.status == ArbitrageStatus::Passed))`.
  - Determinism: repeat `check_surface` and assert identical `status`, `violations.len()`, and per-coverage `(check, evaluated, required, breaches, status)`.

#### 1.8 `fx_delta_surface/{materialize_8x5, eval_batch_64}`
- **Verified APIs**:
  - `FxDeltaVolSurface::builder(id, pair)` (`tests/fx_delta_vol_tests.rs:37-48`): `.delta_convention(FxDeltaConvention::ForwardUnadjusted).atm_convention(FxAtmConvention::DeltaNeutralStraddle).butterfly_convention(FxButterflyConvention::Smile).expiries(&...).atm_vols(&...).rr_25d(&...).bf_25d(&...).rr_10d(&...).bf_10d(&...).build()`.
  - `materialize_fx_delta_surface(surface: &FxDeltaVolSurface, delivery_forwards: &[f64], interpolation_mode: VolInterpolationMode) -> Result<VolSurface>` (`src/volatility/fx.rs:309`).
  - `get_fx_delta_vol(surface: &FxDeltaVolSurface, expiry: f64, strike: f64, forward: f64) -> Result<f64>` (`src/volatility/fx.rs:218`).
  - `get_fx_delta_pillar_vols(surface: &FxDeltaVolSurface, expiry_index: usize) -> Result<Vec<f64>>` (`src/volatility/fx.rs:262`).
  - `delta_to_strike(is_call: bool, delta_abs: f64, forward: f64, vol: f64, expiry: f64) -> Result<f64>` (`src/volatility/fx.rs:120`).
- **Fixture & Timed Boundary**:
  - `pair = CurrencyPair::new(Currency::EUR, Currency::USD).expect("EUR/USD")`.
  - 8 expiries: `[1.0/12.0, 0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0]`, 5-point smile (ATM `[0.085, 0.090, 0.095, 0.100, 0.105, 0.108, 0.110, 0.112]`, RR25 `[0.008..0.015]`, BF25 `[0.002..0.004]`, RR10 `[0.015..0.028]`, BF10 `[0.004..0.008]`).
  - `delivery_forwards`: `expiries.map(|t| 1.10 * ((0.03 - 0.01) * t).exp())`.
  - Case 1 (`materialize_8x5`): `materialize_fx_delta_surface(black_box(&delta_surface), black_box(&delivery_forwards), VolInterpolationMode::Vol).expect("materialize")`. Throughput: `Throughput::Elements(8 * 5)` (40 delta pillars).
  - Case 2 (`eval_batch_64`): 64 `(expiry, strike, forward)` queries spanning `[0.15, 6.5]` and `[0.95, 1.30]` calling `get_fx_delta_vol(&delta_surface, t, k, f)`. Throughput: `Throughput::Elements(64)`.
  - Estimated runtime: `~15 µs` to `~100 µs`.
- **Preflight Assertions**:
  - `materialize_8x5`: `mat.expiries() == expiries`, `mat.secondary_values().len() >= 5`; at `t = 1.0` (index 3), pillar strikes from `delta_to_strike` match `get_fx_delta_pillar_vols` and `get_surface_vol_clamped(&mat, 1.0, k)` within `1e-12`; `to_bits()` repeat on `mat.vols()`.
  - `eval_batch_64`: all 64 vols finite in `(0.05, 0.30)`; `to_bits()` repeat.

#### 1.9 `variance_replication/{64_strikes, 256_strikes}`
- **Verified API**:
  - `carr_madan_forward_variance(strikes: &[f64], forward: f64, risk_free_rate: f64, time_to_expiry: f64, vol_fn: impl Fn(f64, f64) -> f64, bs_price_fn: impl Fn(f64, f64, OptionType) -> f64) -> Option<f64>` (`src/volatility/variance_replication.rs:100`).
- **Fixture & Timed Boundary**:
  - `spot = 100.0`, `r = 0.03`, `q = 0.0`, `t = 1.0`, `forward = spot * (r * t).exp()`.
  - `strikes`: `n ∈ {64, 256}` linearly spaced in `[40.0, 220.0]` (`ln(F/40) ≈ 0.95 > 0.35`, `ln(220/F) ≈ 0.76 > 0.35` -> avoids `MIN_WING_LOG_MONEYNESS` warning!).
  - Timed smile: `svi = SviParams::new(0.02, 0.15, -0.30, 0.02, 0.25).expect("valid SVI")`, `vol_fn = |_t: f64, k: f64| svi.implied_vol((k / forward).ln(), t).expect("svi vol")`, `bs_fn = |k: f64, v: f64, opt: OptionType| bs_price_unchecked(spot, k, r, q, v, t, opt)`.
  - Throughput: `Throughput::Elements(n as u64)`.
  - Estimated runtime: `~15 µs` to `~60 µs`.
- **Preflight Assertions**:
  - Flat-vol exact control (`vol_fn = |_, _| 0.20`): replicated variance agrees with `0.04` within `1e-3`.
  - Skewed SVI variance: finite, strictly positive, exceeds `svi.total_variance(0.0) * 0.5`, and `to_bits()` repeat exact!

---

## 2. Target 2: `finstack-quant/models/benches/closed_form_and_rates.rs`

### Verified Imports
```rust
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::closed_form::{
    BarrierParams, DEFAULT_THETA_DAYS_PER_YEAR, arithmetic_asian_tw_price, bachelier_price,
    barrier_price, black76_price, bs_greeks_many, bs_implied_vol, bs_price, bs_price_many,
    fixed_strike_lookback_call, fixed_strike_lookback_put, floating_strike_lookback_call,
    floating_strike_lookback_put, geometric_asian_price, quanto_price,
};
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::dtsm::{DieboldLi, YieldPanel, YieldPca};
use finstack_quant_models::rates::hull_white::{
    HullWhiteCalibrationParams, HullWhiteParams, hw_bond_vol, hw1f_cap_floor_price,
    hw1f_zcb_option_price,
};
use finstack_quant_models::rates::hw1f::{
    ExerciseBoundaryPayoff, FittedHullWhite, Hw1fLsmcPricer, Hw1fMcConfig, Hw1fMcPricer,
    Hw1fTermForward, PeriodForwardCoeffs, ShortRateBasis,
};
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use nalgebra::DMatrix;
use std::hint::black_box;
use std::sync::Arc;
```

### Workload-by-Workload Verified Signatures & Blueprints (5 Groups)

#### 2.1 `closed_form_batch/{bs_price_many_256, bs_greeks_many_256, bs_implied_vol_64, black76_64, bachelier_64}`
All functions re-exported directly from `finstack_quant_models::closed_form`:
1. **`bs_price_many_256`**:
   - Signature (`src/closed_form/vanilla.rs:588`): `bs_price_many(market: &OptionMarketParams, spots: Option<&[f64]>, strikes: Option<&[f64]>) -> Result<Vec<f64>>`.
   - Fixture: `call_market` (`spot=100, strike=100, rate=0.05, dividend_yield=0.02, volatility=0.20, time_to_expiry=1.0, option_type=OptionType::Call`) and `put_market` (identical with `OptionType::Put`), 128 strikes linearly spaced in `[70.0, 130.0]` (`spots = None`, `strikes = Some(&strikes)`). Calling `bs_price_many` on 128 calls + 128 puts = **256 options** exercises BOTH call and put code paths (directly measuring M3 Feature #19's put `norm_cdf` + hoisted `exp` optimization!).
   - Throughput: `Throughput::Elements(256)`.
   - Preflight: exact put-call parity `call[i] - put[i] == S*exp(-qT) - K_i*exp(-rT)` within `1e-11`, calls non-increasing / puts non-decreasing, `to_bits()` repeat!
2. **`bs_greeks_many_256`**:
   - Signature (`src/closed_form/vanilla.rs:609`): `bs_greeks_many(market: &OptionMarketParams, spots: Option<&[f64]>, strikes: Option<&[f64]>, theta_days_per_year: f64) -> Result<Vec<Option<BsGreeks>>>`.
   - Fixture: 128 calls + 128 puts across `strikes_128`, `theta_days_per_year = DEFAULT_THETA_DAYS_PER_YEAR` (`365.0`).
   - Throughput: `Throughput::Elements(256)`.
   - Preflight: every `Option<BsGreeks>` is `Some(g)` with `g.is_valid()`, put-call delta parity `call.delta - put.delta == exp(-qT)` within `1e-12`, identical gamma & vega within `1e-12`, central finite-difference delta/vega check at ATM within `1e-5`, `to_bits()` repeat!
3. **`bs_implied_vol_64`**:
   - Signature (`src/closed_form/implied_vol.rs:89`): `bs_implied_vol(spot: f64, strike: f64, rate: f64, div_yield: f64, expiry: f64, price: f64, option_type: OptionType) -> Result<f64>`.
   - Fixture: 64 options (32 calls + 32 puts, strikes `[75.0, 125.0]`, smile vols `0.16..0.32`), precomputed `price_i = bs_price(&market_i)?`.
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: recovered vol within `1e-11` of true vol for all 64 options, `to_bits()` repeat!
4. **`black76_64`**:
   - Signature (`src/closed_form/forward.rs:168`): `black76_price(forward: f64, strike: f64, df: f64, vol: f64, expiry: f64, option_type: OptionType) -> Result<f64>`.
   - Fixture: 32 strikes in `[75.0, 125.0]`, `forward = 100.0`, `df = (-0.04_f64).exp()`, `vol = 0.22`, `expiry = 1.0`, pricing 32 calls + 32 puts (= 64).
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: exact Black-76 put-call parity `C - P == df * (forward - strike)` within `1e-12`, `to_bits()` repeat!
5. **`bachelier_64`**:
   - Signature (`src/closed_form/forward.rs:254`): `bachelier_price(forward: f64, strike: f64, normal_vol: f64, expiry: f64, option_type: OptionType) -> Result<f64>`.
   - Fixture: 32 strikes in `[-0.01, 0.06]`, `forward = 0.025`, `normal_vol = 0.0075`, `expiry = 2.0`, pricing 32 calls + 32 puts (= 64).
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: exact Bachelier put-call parity `C - P == forward - strike` within `1e-13`, `to_bits()` repeat!

#### 2.2 `closed_form_exotics/{asian_geom_252, asian_tw_252, barrier_64, lookback_64, quanto_64}`
1. **`asian_geom_252`**:
   - Signature (`src/closed_form/asian.rs:207`): `geometric_asian_price(market: &OptionMarketParams, num_fixings: usize) -> f64` (returns `f64`, NOT `Result`!).
   - Fixture: `OptionMarketParams { spot: 100.0, strike: 100.0, rate: 0.05, dividend_yield: 0.02, volatility: 0.20, time_to_expiry: 1.0, option_type: OptionType::Call }`, `num_fixings = 252`.
   - Throughput: `Throughput::Elements(252)` (fixings) or `1` option — use `Throughput::Elements(1)` for single option (or batch 16 strikes? Wait: keep `Throughput::Elements(252)` on both `asian_geom_252` and `asian_tw_252` to represent fixings, or `1` — `Throughput::Elements(252)` matches the `252` suffix cleanly!).
   - Preflight: finite, `0.0 < geom < bs_call`, `geom <= tw + 1e-12` (Jensen's inequality: geometric mean ≤ arithmetic mean!), `to_bits()` repeat!
2. **`asian_tw_252`**:
   - Signature (`src/closed_form/asian.rs:312`): `arithmetic_asian_tw_price(market: &OptionMarketParams, num_fixings: usize) -> f64` (returns `f64`, O(n) moment loop over 252 fixings!).
   - Same `OptionMarketParams` and `num_fixings = 252`.
   - Preflight: `geom < tw < bs_call` (strictly between geometric Asian and European vanilla call!), finite, `to_bits()` repeat!
3. **`barrier_64`**:
   - Signatures (`src/closed_form/barrier/pricing.rs:37,726`):
     - `BarrierParams::new(spot, strike, barrier, time, rate, div_yield, vol) -> BarrierParams`
     - `barrier_price(params: &BarrierParams, barrier_type: BarrierType, option_type: OptionType) -> f64` (returns `f64`!).
   - Fixture: 8 strikes in `[85.0, 115.0]` × 8 `(BarrierType, OptionType)` combinations = **64 options** (`DownAndOut`/`DownAndIn` with `barrier = 80.0`; `UpAndOut`/`UpAndIn` with `barrier = 125.0`; `spot = 100.0, time = 1.0, rate = 0.05, div_yield = 0.02, vol = 0.20`). Directly exercises all branches of `barrier_helper` for M3 Feature #19!
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: exact **in-out parity** for every `(strike, up/down, call/put)` pair: `(knock_in + knock_out - bs_price).abs() < 1e-11`, all non-negative finite, `to_bits()` repeat!
4. **`lookback_64`**:
   - Signatures (`src/closed_form/lookback.rs:70,158,253,336` — all return `f64`):
     - `fixed_strike_lookback_call(spot, strike, time, rate, div_yield, vol, spot_max) -> f64`
     - `fixed_strike_lookback_put(spot, strike, time, rate, div_yield, vol, spot_min) -> f64`
     - `floating_strike_lookback_call(spot, time, rate, div_yield, vol, spot_min) -> f64`
     - `floating_strike_lookback_put(spot, time, rate, div_yield, vol, spot_max) -> f64`
   - Fixture: 16 parameter tuples (varying strike `[85..115]`, vol `[0.15..0.30]`, and including `rate == div_yield = 0.03` on every 4th item to exercise the L'Hôpital branch!) × 4 functions = **64 options**.
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: all finite & `>= 0.0`, `fixed_call >= bs_call`, `fixed_put >= bs_put`, `floating_call >= bs_call(K=spot_min)` (within `1e-11`), `to_bits()` repeat!
5. **`quanto_64`**:
   - Signature (`src/closed_form/quanto.rs:85`): `quanto_price(market: &OptionMarketParams, rate_foreign: f64, vol_fx: f64, correlation: f64) -> f64` (returns `f64`!).
   - Fixture: 32 strikes in `[75.0, 125.0]` × `{Call, Put}` = **64 options** (`spot = 100.0, rate = 0.05 (domestic), dividend_yield = 0.015, volatility = 0.20, time_to_expiry = 1.0, rate_foreign = 0.02, vol_fx = 0.12, correlation = -0.35`).
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: exact quanto put-call parity `C - P == (-r_dom * T).exp() * (S * ((r_for - q - rho * vol_s * vol_fx) * T).exp() - K)` within `1e-11`, AND when `rho = 0.0, r_for = r_dom` matches `bs_price` within `1e-11`, `to_bits()` repeat!

#### 2.3 `rates_hull_white_analytic/{bond_option_64, cap_floor_20y_80q}`
> **CRITICAL API DISCOVERY**: There is **NO Jamshidian swaption function** anywhere in `finstack-quant-models` (verified via `rg -n "jamshidian|swaption" finstack-quant/models/src/`). Jamshidian swaption pricing lives downstream in `valuations`/`calibration`. The canonical multi-period analytic HW1F pricer in `models::rates::hull_white` is **`hw1f_cap_floor_price`** (`src/rates/hull_white.rs:677`) paired with `HullWhiteParams::piecewise` and `ModelDiscountCurve`!
1. **`bond_option_64`**:
   - Verified APIs:
     - `hw_bond_vol(kappa: f64, sigma: f64, t: f64, expiry: f64, maturity: f64) -> f64` (`src/rates/hull_white.rs:384`)
     - `hw1f_zcb_option_price(p0_expiry: f64, p0_maturity: f64, strike: f64, bond_vol: f64, is_call: bool) -> f64` (`src/rates/hull_white.rs:514`)
   - Fixture: 32 `(expiry, maturity, strike)` tuples (`expiry` in `0.5..8.0`, `maturity = expiry + 2.0..10.0`, `strike ≈ P(0, mat)/P(0, exp) * (0.95..1.05)` on a 3.5% flat curve, `kappa = 0.05, sigma = 0.012`) × `{call, put}` = **64 ZCB options**.
   - Throughput: `Throughput::Elements(64)`.
   - Preflight: exact put-call parity `C - P == P(0, mat) - strike * P(0, exp)` within `1e-13`, non-negative finite, `to_bits()` repeat!
2. **`cap_floor_20y_80q`**:
   - Verified APIs:
     - `HullWhiteParams::piecewise(kappa: f64, times: Vec<f64>, values: Vec<f64>) -> Result<HullWhiteParams>` (`src/rates/hull_white.rs:185`)
     - `ModelDiscountCurve::new(curve: &dyn Discounting, as_of: Date) -> Result<ModelDiscountCurve>` (`src/rates/clock.rs:111`) + `.get_df(t: f64) -> Result<f64>` (`line 140`)
     - `hw1f_cap_floor_price(params: &HullWhiteParams, discount_df: &dyn Fn(f64) -> Result<f64>, forward_df: &dyn Fn(f64) -> Result<f64>, periods: &[(f64, f64, f64, f64, f64)], strike: f64, is_cap: bool) -> Result<f64>` (`src/rates/hull_white.rs:677`)
   - Fixture: `as_of = time::macros::date!(2025 - 01 - 01)`, `DiscountCurve::builder("USD-OIS").base_date(as_of).day_count(DayCount::Act365F).interp(InterpStyle::LogLinear).extrapolation(ExtrapolationPolicy::Extend).knots([(0.0, 1.0), (5.0, (-0.175_f64).exp()), (10.0, (-0.38_f64).exp()), (25.0, (-1.00_f64).exp())]).build()?`.
     `model_curve = ModelDiscountCurve::new(&curve, as_of)?`.
     `params = HullWhiteParams::piecewise(0.05, vec![0.0, 2.0, 5.0, 10.0], vec![0.012, 0.010, 0.0085, 0.0075])?`.
     `periods`: 80 quarterly periods `i = 0..80`: `t_fix = 0.25 * (i + 1)`, `t_start = t_fix`, `t_end = t_fix + 0.25`, `t_pay = t_end`, `accrual = 0.25`. `strike = 0.04`.
     `df_fn = |t: f64| model_curve.get_df(t)`.
   - Timed call: `hw1f_cap_floor_price(black_box(&params), &df_fn, &df_fn, black_box(&periods), black_box(strike), true).expect("20Y cap")`.
   - Throughput: `Throughput::Elements(80)` (caplets).
   - Estimated runtime: `~20 µs` to `~80 µs`.
   - Preflight: exact cap-floor parity `cap - floor == sum_i (P(0, t_start_i) - (1 + strike * tau_i) * P(0, t_end_i))` within `1e-12`, `cap > 0.0`, `floor > 0.0`, `to_bits()` repeat!

#### 2.4 `rates_hw1f_engines/{mc_tarn_2048_20q, lsmc_callable_2048_12q}`
Directly targets **M4 Feature #23** (`Hw1fPaths::simulate` antithetic single-draw pair stepping, Chan's thin QR-SVD in `Policy::fit`, flattened `Snapshot::basis`).

- **Shared Curve & Model Setup**:
  ```rust
  let as_of = time::macros::date!(2025 - 01 - 01);
  let rate = 0.03_f64;
  let curve = Arc::new(
      DiscountCurve::builder("USD-OIS")
          .base_date(as_of)
          .day_count(DayCount::Act365F)
          .interp(InterpStyle::LogLinear)
          .extrapolation(ExtrapolationPolicy::Extend)
          .knots([(0.0, 1.0), (10.0, (-10.0 * rate).exp())])
          .build()
          .expect("flat curve"),
  );
  let model = FittedHullWhite::new(
      HullWhiteParams::constant(0.05, 0.015).expect("valid HW1F"),
      Arc::clone(&curve) as Arc<dyn finstack_quant_core::market_data::traits::Discounting>,
      as_of,
  )
  .expect("fitted HW1F");
  ```
  > **Import note**: Include `use finstack_quant_core::market_data::traits::Discounting;` for the `Arc<dyn Discounting>` coercion (or pass `Arc::clone(&curve)` directly if typed `Arc<dyn Discounting>`).

1. **`mc_tarn_2048_20q`**:
   - **Verified APIs**:
     - `Hw1fTermForward::new(HullWhiteCalibrationParams::new(0.05, 0.015)?, curve.as_ref(), as_of)?` + `.period_coeffs(fixing_t, 0.25)?` (`src/rates/hw1f/curve.rs:122,149`)
     - `PeriodForwardCoeffs::simple_forward(&self, short_rate: f64) -> f64` (`src/rates/hw1f/curve.rs:39`)
     - `Hw1fMcPricer { model, event_times, config, currency: Currency::USD }` (`src/rates/hw1f/mc.rs:37`) + `.price(payoff_factory) -> Result<MoneyEstimate>` (`line 63`).
   - **Config**: `Hw1fMcConfig { num_paths: 1_024, seed: 42, antithetic: true, min_steps_between_events: 4, basis_degree: 2, oos_lsmc: false }` -> **1,024 antithetic pairs = 2,048 physical paths** × 20 quarterly events (80 steps).
   - **Event times**: `(1..=20).map(|i| 0.25 * i as f64).collect()` (`0.25..=5.00`, strictly positive!).
   - **Custom private `TarnPayoff` (`#[derive(Clone)]`, implements `Payoff`)**:
     - Holds `coeffs: Arc<[PeriodForwardCoeffs]>` (zero-cost clone per path!), `notional: 100.0`, `target_cap: 15.0`, `accrual: 0.25`, `event_idx: usize`, `acc_coupons: f64`, `pv: f64`, `redeemed: bool`.
     - `on_event`: if `self.redeemed`, advance `event_idx` and return `Ok(())`. Read `r = state.get_key(StateKey::ShortRate).unwrap_or(0.0)` and `bank = state.get_key(StateKey::BankAccount).unwrap_or(1.0)`. Compute `fwd = self.coeffs[self.event_idx].simple_forward(r)`, `raw_coupon = self.notional * (0.08 - 1.5 * fwd).max(0.0) * self.accrual`. If `self.acc_coupons + raw_coupon >= self.target_cap`, pay `((self.target_cap - self.acc_coupons).max(0.0) + self.notional) / bank`, set `self.redeemed = true`; else pay `raw_coupon / bank`, add `raw_coupon` to `acc_coupons`, and if `self.event_idx + 1 == self.coeffs.len()`, also add `self.notional / bank`. Increment `self.event_idx`.
     - `value(ccy)`: `Money::new(self.pv, ccy)`.
     - `reset()`: zero `event_idx`, `acc_coupons`, `pv`, set `redeemed = false`.
   - Throughput: `Throughput::Elements(2_048)` (physical paths).
   - Estimated runtime: `~5 ms` to `~15 ms`.
   - **Preflight Assertions**:
     - `est.num_paths == 1_024`, `est.num_simulated_paths == 2_048`, `est.mean.currency() == Currency::USD`, `est.mean.amount().is_finite()`, `est.stderr > 0.0`, `est.ci_95.0.amount() <= est.mean.amount() && est.mean.amount() <= est.ci_95.1.amount()`.
     - Financial no-arbitrage bounds: `est.mean.amount() > 100.0 * (-0.03 * 5.0_f64).exp()` (`> 86.07`) and `< 115.0`.
     - Independent deterministic-limit control (`sigma = 1e-12`, 8 estimators): matches exact closed-form deterministic TARN PV within `1e-6`.
     - Determinism: repeat `pricer.price(...)` and assert `to_bits()` equality on `mean.amount()`, `stderr`, `ci_95`.

2. **`lsmc_callable_2048_12q`**:
   - **Verified APIs**:
     - `Hw1fLsmcPricer { model, training_groups: 1_024, rank_tolerance: 1e-12, svd_iterations: 1_000, event_times, exercise_times, config, currency: Currency::USD }` (`src/rates/hw1f/lsmc.rs:15`) + `.price(payoff_factory) -> Result<MoneyEstimate>` (`line 163`).
     - `ExerciseBoundaryPayoff` (`src/rates/hw1f/exercise.rs:17`): `intrinsic_at`, `continuation_basis`, `value_after`.
     - `ShortRateBasis::new(2)?` + `.row(r)` (`src/rates/hw1f/exercise.rs:118,132`).
   - **Config**: `training_groups = 1_024`, `config.num_paths = 1_024`, `antithetic = true`, `min_steps_between_events = 4`, `seed = 42`, `oos_lsmc = false`.
     - Note `Hw1fLsmcPricer` ALWAYS uses separate training and pricing streams: `1,024` training pairs (`2,048` training legs -> `2048 × 3` SVD at each of 12 exercise dates!) + `1,024` pricing pairs (`2,048` pricing legs) = `4,096` total simulated paths (`est.num_paths == 1_024`, `est.num_simulated_paths == 4_096`).
   - **Schedule**: 13 quarterly coupon events `event_times = (1..=13).map(|i| 0.25 * i as f64).collect()` (`0.25..=3.25`); 12 quarterly call dates strictly before maturity `exercise_times = (1..=12).map(|i| 0.25 * i as f64).collect()` (`0.25..=3.00`, guaranteed subset of `event_times`!).
   - **Custom private `CallableNotePayoff` (`#[derive(Clone)]`, implements `Payoff` + `ExerciseBoundaryPayoff`)**:
     - Fixed 5% quarterly coupon (`coupon = 1.25`) on `notional = 100.0`, callable at par (`100.0`) on each of the 12 call dates.
     - Holds `basis: ShortRateBasis` (pre-built once via `ShortRateBasis::new(2).expect("deg 2")`), `cashflow_pvs: [f64; 13]`, `event_idx: usize`.
     - `on_event`: read `bank = state.get_key(StateKey::BankAccount).unwrap_or(1.0)`. Compute `cf = if self.event_idx == 12 { 101.25 } else { 1.25 }`, store `self.cashflow_pvs[self.event_idx] = cf / bank`, increment `self.event_idx`.
     - `value(ccy)`: `Money::new(self.cashflow_pvs.iter().sum(), ccy)`.
     - `reset()`: `self.cashflow_pvs = [0.0; 13]; self.event_idx = 0;`.
     - `intrinsic_at(_ex, _r, ccy)`: `Money::new(100.0, ccy)` (undiscounted par call settlement; harness discounts by `1/bank`!).
     - `continuation_basis(_ex, _t, r)`: `self.basis.row(r)`.
     - `value_after(ex, ccy)`: `Money::new(self.cashflow_pvs[(ex + 1)..].iter().sum(), ccy)` (strictly post-exercise cashflows; keeps coupon paid at `ex` as retained cash!).
   - Throughput: `Throughput::Elements(4_096)` (total physical paths simulated; `2,048` training + `2,048` pricing).
   - Estimated runtime: `~10 ms` to `~25 ms`.
   - **Preflight Assertions**:
     - `est.num_paths == 1_024`, `est.num_simulated_paths == 4_096`, `est.mean.currency() == Currency::USD`, `est.stderr > 0.0`, `ci_95.0 <= mean <= ci_95.1`.
     - Exact straight-bond analytical PV: `v_straight = (1..=13).map(|i| 1.25 * (-0.03 * 0.25 * i as f64).exp()).sum::<f64>() + 100.0 * (-0.03 * 3.25_f64).exp()` (`≈ 106.03`).
     - Immediate first-call PV bound: `v_first_call = (1.25 + 100.0) * (-0.03 * 0.25_f64).exp()` (`≈ 100.49`).
     - Callable bond MUST satisfy: `est.mean.amount() > 90.0` AND `est.mean.amount() < v_straight` (strictly below straight bond, proving issuer call option has positive value!) AND `est.mean.amount() <= v_first_call + 6.0 * est.stderr`.
     - Determinism: repeat `pricer.price(...)` and assert `to_bits()` equality on `mean.amount()`, `stderr`, `ci_95`.

#### 2.5 `rates_dtsm/{diebold_li_fit_250x10, pca_fit_250x10}`
- **Verified APIs**:
  - `YieldPanel::new(yields: DMatrix<f64>, tenors: Vec<f64>, dates: Option<Vec<Date>>) -> Result<YieldPanel>` (`src/rates/dtsm/types.rs:196`)
  - `DieboldLi::new(lambda: Option<f64>) -> Result<DieboldLi>` (`src/rates/dtsm/diebold_li.rs:195`)
  - `DieboldLi::fit(self, panel: &YieldPanel) -> Result<DieboldLi>` (`src/rates/dtsm/diebold_li.rs:331` — calls `extract_factors` + `fit_var`)
  - `DieboldLi::forecast(&self, horizon: usize) -> Result<YieldForecast>` (`src/rates/dtsm/diebold_li.rs:431`)
  - `YieldPca::fit(panel: &YieldPanel) -> Result<YieldPca>` (`src/rates/dtsm/pca.rs:296`)
  - Accessors: `DieboldLi::{factors, phi, mu, q_cov}`, `YieldPca::{num_components, eigenvalues, loadings, variance_explained, cumulative_variance}`.
- **Shared 250×10 Deterministic `YieldPanel` Fixture**:
  - `tenors = vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0]` (`N = 10`), `T = 250` dates, `lambda = 0.7308`.
  - Generate stationary AR(1) factor paths `(b0, b1, b2)` with deterministic non-collinear pseudo-shocks (e.g., mixed prime-frequency trig or simple LCG) plus tiny `1e-4` idiosyncratic tenor measurement noise so BOTH `Z'Z` and `I - Phi` in Diebold-Li VAR(1) AND the 10×10 covariance matrix in PCA are strictly full-rank and well-conditioned:
    ```rust
    let mut b0 = 0.045_f64;
    let mut b1 = -0.015_f64;
    let mut b2 = 0.008_f64;
    // Per step i in 0..250:
    // b0 = 0.045 + 0.92 * (b0 - 0.045) + 0.0012 * ((i as f64) * 0.71).sin() + 0.0005 * ((i as f64) * 1.93).cos();
    // b1 = -0.015 + 0.85 * (b1 + 0.015) + 0.0010 * ((i as f64) * 1.13).cos() - 0.0004 * ((i as f64) * 2.41).sin();
    // b2 = 0.008 + 0.78 * (b2 - 0.008) + 0.0015 * ((i as f64) * 1.57).sin() + 0.0006 * ((i as f64) * 0.43).cos();
    // y(i, j) = b0 + b1 * slope_j + b2 * curv_j + 1e-4 * (((i * 7 + j * 13) as f64) * 0.61).sin();
    ```
    Notice `|phi_diag| < 0.95` => `I - Phi` is strictly invertible, 3-factor R² > 0.99, and 10×10 yield-change covariance has full rank 10!
- **Case 1: `diebold_li_fit_250x10`**:
  - Timed call: `DieboldLi::new(Some(0.7308)).expect("valid lambda").fit(black_box(&panel)).expect("Diebold-Li fit")` (optionally chaining `.forecast(12).expect("forecast")` or returning the fitted `DieboldLi` — returning the fitted `DieboldLi` matches the ID `diebold_li_fit_250x10` cleanly; test `forecast(12)` in preflight!).
  - Throughput: `Throughput::Elements(250 * 10)`.
  - Estimated runtime: `~25 µs` to `~100 µs`.
  - Preflight: `fitted.factors().unwrap().r_squared_avg > 0.95`, `fitted.phi()`, `fitted.mu()`, `fitted.q_cov()` all `Some` and finite, `forecast(12)` yields finite and inside `[lower_95, upper_95]`, `to_bits()` repeat on `mu` and `phi`!
- **Case 2: `pca_fit_250x10`**:
  - Timed call: `YieldPca::fit(black_box(&panel)).expect("YieldPca fit")`.
  - Throughput: `Throughput::Elements(250 * 10)`.
  - Estimated runtime: `~20 µs` to `~80 µs`.
  - Preflight:
    - `pca.num_components() == 10`.
    - Eigenvalues descending, finite, `>= 0.0`, and `pca.eigenvalues()[0] > 0.0`.
    - `(pca.variance_explained().iter().sum::<f64>() - 1.0).abs() < 1e-12`.
    - `(*pca.cumulative_variance().last().unwrap() - 1.0).abs() < 1e-12`.
    - All loadings finite and orthonormal: `(pca.loadings().transpose() * pca.loadings() - DMatrix::identity(10, 10)).abs().max() < 1e-11`.
    - `to_bits()` repeat on `eigenvalues()` and `loadings()`.

---

## 3. Target 3: Polish & Additions to `finstack-quant/models/benches/fourier_pricing.rs`

### 3.1 Existing Criterion IDs — MUST BE PRESERVED VERBATIM (All 7)
1. `cos_batch/16`
2. `cos_batch/64`
3. `cos_batch/256`
4. `heston_fourier_scalar_batch/1`
5. `heston_fourier_scalar_batch/16`
6. `heston_fourier_scalar_batch/64`
7. `heston_fourier_scalar_batch/256`

### 3.2 Exact Stale Comments to Fix
1. **`finstack-quant/models/benches/fourier_pricing.rs` lines 6–8**:
   - Currently:
     ```rust
     //! - **COS strip pricing** (`fourier::cos`): the strike-independent coefficient
     //!   `aₖ = Re[φ(uₖ)·exp(-i·uₖ·a)]` is precomputed once per strip instead of once
     //!   per strike inside `put_price`.
     ```
   - **Why stale**: `fourier::cos` has no `put_price` and no shared-strip coefficient precomputation; `bs_cos_price`, `merton_jump_cos_price`, and `vg_cos_price` are checked scalar Fourier-cosine pricers called per strike (`CosConfig::new(64, 10.0, 1e-8)`).
   - **Replace lines 6–8** with accurate documentation describing scalar COS batches across Black-Scholes (`cos_batch`), Merton jump-diffusion (`cos_merton_jump`), and Variance Gamma (`cos_vg`), each invoked per strike with `CosConfig::new(64, 10.0, 1e-8)`.
2. **`finstack-quant/models/benches/README.md` lines 12 and 91–92** (also stale!):
   - Line 12: says `7 | COS strips and repeated independent scalar Heston calls` -> update case count (13) and say `COS batches (Black-Scholes, Merton jump, Variance Gamma) and repeated independent scalar Heston calls`.
   - Line 91–92: says ``cos_strip/{16,64,256}`: Black-Scholes CF, 128 COS terms, L=10` -> fix to `cos_batch/{16,64,256}` with `CosConfig(64, 10.0, 1e-8)` and document `cos_merton_jump/{16,64,256}` and `cos_vg/{16,64,256}`.

### 3.3 Exact Locations for `Throughput::Elements`
- Line 19: change `use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};` to:
  ```rust
  use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
  ```
- In `bench_cos_batch` (right after `for &n in &[16_usize, 64, 256] {`, line 170):
  ```rust
  group.throughput(Throughput::Elements(n as u64));
  ```
- In `bench_heston_fourier_scalar_batch` (right after `for &n in &[1_usize, 16, 64, 256] {`, line 225):
  ```rust
  group.throughput(Throughput::Elements(n as u64));
  ```
- Also add `to_bits()` repeat assertion in `bench_cos_batch` untimed preflight (after line 213).

### 3.4 New Benchmark Groups: `cos_merton_jump/{16, 64, 256}` and `cos_vg/{16, 64, 256}`

- **Verified Imports**:
  ```rust
  use finstack_quant_models::fourier::cos::{
      CosConfig, bs_cos_price, merton_jump_cos_price, vg_cos_price,
  };
  use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
  ```
- **Verified Signatures**:
  - `merton_jump_cos_price(contract: &OptionContractParams, sigma: f64, mu_jump: f64, sigma_jump: f64, lambda: f64, config: &CosConfig) -> Result<f64>` (`src/fourier/cos.rs:93`)
  - `vg_cos_price(contract: &OptionContractParams, sigma: f64, theta: f64, nu: f64, config: &CosConfig) -> Result<f64>` (`src/fourier/cos.rs:121`)

1. **`cos_merton_jump/{16, 64, 256}`** (`fn bench_cos_merton_jump(c: &mut Criterion)`):
   - Parameters: `spot = 100.0`, `r = 0.03`, `q = 0.01`, `t = 1.0`, `sigma = 0.20`, `mu_jump = -0.10`, `sigma_jump = 0.25`, `lambda = 0.40`, `config = CosConfig::new(64, 10.0, 1e-8).expect("valid controls")`.
   - `strikes = make_strikes(spot, n)`.
   - Throughput: `group.throughput(Throughput::Elements(n as u64))`.
   - Timed closure: `price_batch(&strikes)` mapping `merton_jump_cos_price(&contract, sigma, mu_jump, sigma_jump, lambda, &config).expect("Merton COS premium")` to `Vec<f64>`.
   - **Preflight Assertions** (untimed):
     - `validate_call_prices(spot, &strikes, &prices, r, q, t)` (discounted no-arb bounds + strict strike monotonicity).
     - Independent published reference (`src/fourier/cos.rs:491`, exact same model params at `K = 110.0`):
       ```rust
       let ref_contract = OptionContractParams {
           spot: 100.0, strike: 110.0, rate: 0.03, dividend_yield: 0.01,
           time_to_expiry: 1.0, option_type: OptionType::Call,
       };
       let ref_price = merton_jump_cos_price(&ref_contract, sigma, mu_jump, sigma_jump, lambda, &config)
           .expect("Merton reference call");
       assert!((ref_price - 6.612_743_286_008).abs() < 1e-8);
       ```
     - Black-Scholes limit (both exact `lambda = 0.0` AND tiny active jump `lambda = 1e-9` exercising `Law::Merton`):
       ```rust
       let bs_ref = bs_price(&ref_contract.with_volatility(sigma).expect("valid BS")).expect("BS ref");
       let merton_zero = merton_jump_cos_price(&ref_contract, sigma, mu_jump, sigma_jump, 0.0, &config)
           .expect("Merton zero-jump");
       assert!((merton_zero - bs_ref).abs() < 1e-7);
       let merton_tiny = merton_jump_cos_price(&ref_contract, sigma, mu_jump, sigma_jump, 1e-9, &config)
           .expect("Merton near-BS");
       assert!((merton_tiny - bs_ref).abs() < 1e-5);
       ```
     - Determinism: `let repeat = price_batch(&strikes);` -> elementwise `to_bits()` equality.

2. **`cos_vg/{16, 64, 256}`** (`fn bench_cos_vg(c: &mut Criterion)`):
   - Parameters: `spot = 100.0`, `r = 0.03`, `q = 0.01`, `t = 1.0`, `sigma = 0.20`, `theta = -0.10`, `nu = 0.20`, `config = CosConfig::new(64, 10.0, 1e-8).expect("valid controls")`.
     (Verified algebraically in `src/fourier/law.rs:87`: `d = 1 - nu*theta - 0.5*nu*sigma^2 = 1.016 > 0`, `shape = t / nu = 5.0`, converges smoothly in `~512–2048` COS terms -> `~0.5–10 ms` across 16–256 strikes!)
   - `strikes = make_strikes(spot, n)`.
   - Throughput: `group.throughput(Throughput::Elements(n as u64))`.
   - Timed closure: `price_batch(&strikes)` mapping `vg_cos_price(&contract, sigma, theta, nu, &config).expect("VG COS premium")` to `Vec<f64>`.
   - **Preflight Assertions** (untimed):
     - `validate_call_prices(spot, &strikes, &prices, r, q, t)` (no-arb bounds + monotonicity).
     - Independent exact analytical VG reference (`src/fourier/cos.rs:503-511`):
       ```rust
       let exact_vg = vg_cos_price(
           &OptionContractParams {
               spot: 1.0, strike: 1.0, rate: 0.0, dividend_yield: 0.0,
               time_to_expiry: 4.0, option_type: OptionType::Call,
           },
           0.5, -0.125, 4.0, &config,
       ).expect("exact VG reference");
       assert!((exact_vg - 1.0 / 3.0).abs() < 1e-8);
       ```
     - Black-Scholes limit (`theta = 0.0, nu = 1e-4` -> Gaussian limit of VG):
       ```rust
       let atm_contract = OptionContractParams {
           spot, strike: spot, rate: r, dividend_yield: q,
           time_to_expiry: t, option_type: OptionType::Call,
       };
       let bs_atm = bs_price(&atm_contract.with_volatility(sigma).expect("valid BS")).expect("BS ref");
       let vg_bs_limit = vg_cos_price(&atm_contract, sigma, 0.0, 1e-4, &config).expect("VG BS limit");
       assert!((vg_bs_limit - bs_atm).abs() < 1e-3);
       ```
     - Determinism: `let repeat = price_batch(&strikes);` -> elementwise `to_bits()` equality.

- **Update `criterion_group!` (line 313)**:
  ```rust
  criterion_group!(
      benches,
      bench_cos_batch,
      bench_cos_merton_jump,
      bench_cos_vg,
      bench_heston_fourier_scalar_batch
  );
  ```

---

## 4. Verification Commands for the Worker
After implementing all three targets (and updating `finstack-quant/models/Cargo.toml` and `benches/README.md`), run:
```sh
mise run rust-bench-crate -- finstack-quant-models volatility_models --test
mise run rust-bench-crate -- finstack-quant-models closed_form_and_rates --test
mise run rust-bench-crate -- finstack-quant-models fourier_pricing --test
mise run rust-fmt
```
Verify every preflight passes with zero warnings, and spot-check iteration times on `rough_heston_fourier/atm_1y` and `local_vol_calibration/2x5` during baseline capture.
