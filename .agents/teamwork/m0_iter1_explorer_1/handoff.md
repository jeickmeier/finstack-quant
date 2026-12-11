# M0 Iteration 1 — Explorer 1 Handoff: `pde_solvers` & `tree_pricing` Benchmark Blueprints

## Cargo Manifest Additions (`finstack-quant/models/Cargo.toml`)

`autobenches = false` is set in `finstack-quant/models/Cargo.toml:10`, so add two `[[bench]]` entries after line 73:

```toml
[[bench]]
name = "pde_solvers"
harness = false

[[bench]]
name = "tree_pricing"
harness = false
```

No new dependencies are required. Available crates already in `finstack-quant/models/Cargo.toml`:
- `criterion` (`[dev-dependencies]`, line 49)
- `finstack_quant_core` (`[dependencies]`, line 14)
- `finstack_quant_cashflows` (`[dependencies]`, line 15)
- `time` (`[dependencies]` line 24 and `[dev-dependencies]` with `macros` line 53)

### Clippy & Lint Notes for `benches/*.rs`
Verified from root `Cargo.toml:167-234` and `scripts/check_lint_suppressions.py:36-43`:
- `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::unreachable`, `clippy::float_cmp` are enforced **only** in `src/lib.rs`, NOT in workspace lints. Benches can use `.expect(...)` and `assert!`/`assert_eq!` **without** `#![allow(...)]`.
- **DO NOT** add `#![allow(clippy::expect_used)]`, `#![allow(clippy::unwrap_used)]`, `#![allow(dead_code)]`, `#![allow(unused_imports)]`, `#![allow(clippy::too_many_arguments)]`, or `#![allow(missing_docs)]` (forbidden by `scripts/check_lint_suppressions.py`).
- Workspace lints that DO apply to benches: `unsafe_code = "deny"`, `missing_docs = "deny"` (keep helper structs/fns private), `too_many_arguments = "deny"` (≤7 params), `lossy_float_literal = "deny"`, `needless_borrow = "deny"`, `redundant_clone = "deny"`, `manual_let_else = "deny"`, `manual_assert = "deny"`.

---

## Target 1: `finstack-quant/models/benches/pde_solvers.rs`

### 1.1 Exact Verified Imports

```rust
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::closed_form::{bs_price, heston_call_price_fourier};
use finstack_quant_models::pde::{
    BlackScholesPde, BoundaryCondition, Grid1D, Grid2D, HestonPde, McsStepper, PdeProblem1D,
    Solver1D, Solver2D, ThetaStepper,
};
use finstack_quant_models::trees::binomial_tree::{BinomialTree, TreeType};
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_models::volatility::heston::HestonParams;
use std::hint::black_box;
```

### 1.2 Critical Visibility Gotchas in `finstack_quant_models::pde`

All submodules of `src/pde/mod.rs:56-69` are **private** (`mod adi; mod operator; mod exercise; ...`). The **complete** public surface at `src/pde/mod.rs:71-81` is:
`McsStepper`, `BoundaryCondition`, `BlackScholesPde`, `HestonPde`, `Grid1D`, `Grid2D`, `PdeProblem1D`, `PdeProblem2D`, `PdeSolution`, `Solver1D`, `Solver1DBuilder`, `PdeSolution2D`, `Solver2D`, `ThetaStepper`.

Items that are **NOT** publicly reachable from `benches/` (and M0 **MUST NOT** edit `src/`):
1. **`TridiagOperator` (`src/pde/operator.rs:109`) — NOT public / NOT re-exported** (also note it is spelled `TridiagOperator`, not `TridiagonalOperator`). Its `solve_thomas`, `solve_thomas_into`, `solve_thomas_shifted_into`, `assemble`, `from_parts`, `apply` methods **cannot** be called directly from `benches/`.
   - **Canonical public workaround for `pde_1d_thomas_kernel/{200, 1000}`**: Use **`ThetaStepper::implicit(1).step(&problem, &grid, &mut u, dt, 0.0, 0)`** (`src/pde/stepper.rs:129-140`, re-exported at `src/pde/mod.rs:81`). This is the lowest-level public 1D implicit Thomas step: `theta = 1.0` sets `beta = 0.0`, assembles `TridiagOperator`, solves `(I - dt * A) u_new = u_old` via `solve_thomas`, and copies into `u` with zero `PdeSolution`/`Grid1D::clone()` overhead.
2. **`EarlyExercise` / `ExerciseType` (`src/pde/exercise.rs:51, 60`) — `pub(crate)`**. Configure American/Bermudan exercise exclusively via `Solver1DBuilder::american(payoff_values)` (`src/pde/solver.rs:78`) or `Solver1DBuilder::bermudan(payoff_values, exercise_times)` (`src/pde/solver.rs:90`).
3. **`McsStepper::step` (`src/pde/adi.rs:271`) — `pub(crate)`**, and `AdiWorkBuffers` / `Operators2D` are private. All 2D ADI solves MUST go through `Solver2D::new(grid, stepper).solve(&pde, maturity)`.
4. **Heston `v_min == 0.0` invariant (`src/pde/solver2d.rs:34-76`, `src/pde/bridge2d.rs:110-114`)**: `HestonPde::boundary_y_lower` returns `BoundaryCondition::Degenerate`. `Solver2D::solve` validates that `y_min` produces `diffusion_yy == 0.0 && mixed_diffusion == 0.0` and `grid.ny() >= 4`. Therefore `v_min` **MUST be exactly `0.0`** (any `v_min > 0.0` returns `Err(Error::Validation(...))`).

### 1.3 Verified Public Signatures & File:Line Citations

| Type / Function | Exact Signature | Source |
|---|---|---|
| `Grid1D::uniform` | `pub fn uniform(x_min: f64, x_max: f64, n: usize) -> Result<Self>` (`n >= 3`) | `src/pde/grid.rs:33` |
| `Grid1D::sinh_concentrated` | `pub fn sinh_concentrated(x_min: f64, x_max: f64, n: usize, center: f64, intensity: f64) -> Result<Self>` | `src/pde/grid.rs:75-81` |
| `Grid1D::points` / `n` / `n_interior` | `pub fn points(&self) -> &[f64]`, `pub fn n(&self) -> usize`, `pub fn n_interior(&self) -> usize` (`= n - 2`) | `src/pde/grid.rs:182-196` |
| `Grid2D::new` | `pub fn new(x: Grid1D, y: Grid1D) -> Self` | `src/pde/grid2d.rs:26` |
| `BlackScholesPde` | `pub struct BlackScholesPde { pub sigma: f64, pub rate: f64, pub dividend: f64, pub strike: f64, pub is_call: bool }` (log-spot `x = ln(S)`, `is_time_homogeneous() == true`) | `src/pde/bridge.rs:65-76` |
| `HestonPde` | `pub struct HestonPde { pub r: f64, pub q: f64, pub kappa: f64, pub theta_v: f64, pub vol_of_vol: f64, pub rho: f64, pub strike: f64, pub is_call: bool }` (`x = ln(S)`, `y = v`, `is_time_homogeneous() == true`) | `src/pde/bridge2d.rs:45-62` |
| `Solver1D::builder` | `pub fn builder() -> Solver1DBuilder` | `src/pde/solver.rs:130` |
| `Solver1DBuilder` methods | `.grid(Grid1D)`, `.crank_nicolson(usize)`, `.implicit(usize)`, `.rannacher(usize, usize)`, `.american(Vec<f64>)` (len == `grid.n_interior()`), `.bermudan(Vec<f64>, Vec<f64>)`, `.build() -> Result<Solver1D>` | `src/pde/solver.rs:43-111` |
| `Solver1D::solve` | `pub fn solve(&self, problem: &dyn PdeProblem1D, maturity: f64) -> Result<PdeSolution>` | `src/pde/solver.rs:152` |
| `PdeSolution` | Fields: `pub grid: Grid1D`, `pub values: Vec<f64>`, `pub exercise_boundary: Option<Vec<(f64, f64)>>`, `pub n_time_steps: usize`. Methods: `pub fn interpolate(&self, x: f64) -> f64`, `delta(&self, x: f64) -> f64`, `gamma(&self, x: f64) -> f64` | `src/pde/solver.rs:415-462` |
| `ThetaStepper` | `pub fn implicit(n_steps: usize) -> Self`, `crank_nicolson(n_steps)`, `rannacher(implicit_steps, n_steps)`, `pub fn step(&self, problem: &dyn PdeProblem1D, grid: &Grid1D, u: &mut [f64], t_from: f64, t_to: f64, step_index: usize) -> Result<()>` | `src/pde/stepper.rs:49-140` |
| `McsStepper` | `pub fn new(n_steps: usize) -> Self`, `pub fn with_damping(implicit_start: usize, n_steps: usize) -> Self` (`theta = 1/3`) | `src/pde/adi.rs:185-217` |
| `Solver2D` | `pub fn new(grid: Grid2D, stepper: McsStepper) -> Self`; `pub fn solve<P: PdeProblem2D + ?Sized>(&self, problem: &P, maturity: f64) -> Result<PdeSolution2D>` | `src/pde/solver2d.rs:141-166` |
| `PdeSolution2D` | Fields: `pub grid: Grid2D`, `pub values: Vec<f64>`, `pub n_time_steps: usize`. Methods: `pub fn interpolate(&self, x: f64, y: f64) -> f64`, `delta_x(&self, x: f64, y: f64) -> f64`, `gamma_x(&self, x: f64, y: f64) -> f64` | `src/pde/solver2d.rs:220-259` |
| `bs_price` | `pub fn bs_price(market: &OptionMarketParams) -> Result<f64>` | `src/closed_form/vanilla.rs:337` |
| `HestonParams::new` | `pub fn new(v0: f64, kappa: f64, theta: f64, vol_of_vol: f64, rho: f64) -> Result<Self>` (NOTE arg order: `v0` first!) | `src/volatility/heston.rs:134-140` |
| `heston_call_price_fourier` | `pub fn heston_call_price_fourier(contract: &OptionContractParams, heston: &HestonParams, settings: Option<&HestonFourierSettings>) -> Result<f64>` | `src/closed_form/heston/fourier_prices.rs:288-292` |

### 1.4 Concrete Benchmark Plan for `pde_solvers.rs`

All fixture construction and preflight assertions run inside Criterion's selected-case closure **outside** `b.iter`.

#### Group 1: `pde_1d_bs_european`
- **IDs**: `BenchmarkId::new("grid", "100x100")` → or `BenchmarkId::from_parameter("100x100")` and `"200x200"` so full IDs are `pde_1d_bs_european/100x100` and `pde_1d_bs_european/200x200` (use `BenchmarkId::from_parameter(label)` for exact `group/100x100` ID!).
- **Parameters**: `spot = 100.0, strike = 100.0, rate = 0.05, dividend = 0.02, sigma = 0.20, maturity = 1.0, is_call = true`.
- **Grid & Solver** (matches production equity PDE in `src/pde/README.md:434`):
  - `spread = 5.0 * sigma * maturity.sqrt() + ((rate - dividend) * maturity).abs()`
  - `ln_k = strike.ln()`
  - `grid = Grid1D::sinh_concentrated(ln_k - spread, ln_k + spread, n_space, ln_k, 0.1).expect("valid 1D sinh grid")`
  - `solver = Solver1D::builder().grid(grid).rannacher(4, n_time).build().expect("valid 1D solver")`
- **Throughput**: `Throughput::Elements((n_space * n_time) as u64)` (spatial-node × time-step evaluations).
- **Untimed preflight**:
  1. `let sol1 = solver.solve(&pde, maturity).expect("1D BS European solve");`
  2. `let sol2 = solver.solve(&pde, maturity).expect("1D BS European repeat");`
  3. `let price = sol1.interpolate(spot.ln());`
  4. `let exact = bs_price(&OptionMarketParams { spot, strike, rate, volatility: sigma, time_to_expiry: maturity, dividend_yield: dividend, option_type: OptionType::Call }).expect("BS exact");`
  5. Assert `price.is_finite() && price > 0.0`, no-arbitrage bounds `(spot * (-dividend * maturity).exp() - strike * (-rate * maturity).exp()).max(0.0) <= price && price <= spot * (-dividend * maturity).exp()`.
  6. Assert `(price - exact).abs() / exact < 2e-3` (100×100 is well below 0.2%, 200×200 well below 0.05%).
  7. Assert `price.to_bits() == sol2.interpolate(spot.ln()).to_bits()` and `sol1.values.iter().map(|v| v.to_bits()).eq(sol2.values.iter().map(|v| v.to_bits()))`.
- **Timed loop**:
  ```rust
  b.iter(|| {
      let sol = solver.solve(black_box(&pde), black_box(maturity)).expect("bench: 1D BS European");
      black_box((sol.interpolate(spot.ln()), sol))
  });
  ```
- **Expected runtime**: ~80–400 µs/iter.

#### Group 2: `pde_1d_bs_american`
- **IDs**: `pde_1d_bs_american/100x100`, `pde_1d_bs_american/200x200` (via `BenchmarkId::from_parameter(label)`).
- **Parameters** (exact QuantLib-pinned fixture from `src/pde/solver.rs:1239-1268`):
  - `spot = 100.0, strike = 100.0, rate = 0.04, dividend = 0.02, sigma = 0.20, maturity = 1.0, is_call = false` (American Put).
  - `const ATM_AMERICAN_PUT_REF: f64 = 7.018_037_180_517_479;` (QuantLib 1.43 `QdFpAmericanEngine`, `src/pde/solver.rs:1268`).
- **Grid & Solver**:
  - `spread = 5.0 * sigma * maturity.sqrt() + ((rate - dividend) * maturity).abs()`
  - `grid = Grid1D::sinh_concentrated(strike.ln() - spread, strike.ln() + spread, n_space, strike.ln(), 0.1).expect("valid grid")`
  - `payoff: Vec<f64> = grid.points()[1..grid.n() - 1].iter().map(|&x| (strike - x.exp()).max(0.0)).collect();` (length `== grid.n_interior()`)
  - `solver = Solver1D::builder().grid(grid).rannacher(4, n_time).american(payoff).build().expect("valid American solver")`
- **Throughput**: `Throughput::Elements((n_space * n_time) as u64)`.
- **Untimed preflight**:
  1. Solve twice (`sol1`, `sol2`), `price = sol1.interpolate(spot.ln())`.
  2. Reference checks:
     - `let euro_bs = bs_price(&put_market).expect("BS put");`
     - `let crr_ref = BinomialTree::new(1200, TreeType::CRR).price_american(&put_market, &[]).expect("CRR-1200");`
     - Assert `price.is_finite() && price > euro_bs && price >= (strike - spot).max(0.0)`.
     - Assert `(price - ATM_AMERICAN_PUT_REF).abs() < 3e-3` (in `solver.rs:1276-1286`, `200x100` is `< 5e-4`, so `100x100` is `< 2e-3` and `200x200` is `< 5e-4`).
     - Assert `(price - crr_ref).abs() < 5e-3`.
     - Assert `sol1.exercise_boundary.is_some()`.
  3. Determinism: `price.to_bits() == sol2.interpolate(spot.ln()).to_bits()` and full `values` `to_bits()` equality.
- **Timed loop**:
  ```rust
  b.iter(|| {
      let sol = solver.solve(black_box(&pde), black_box(maturity)).expect("bench: 1D BS American");
      black_box((sol.interpolate(spot.ln()), sol))
  });
  ```
- **Expected runtime**: ~250 µs – 1.5 ms/iter (BDF2 + penalty iterates ~2–3 Thomas solves/step).

#### Group 3: `pde_2d_heston_adi`
- **IDs**: `pde_2d_heston_adi/51x25x50`, `pde_2d_heston_adi/101x41x100` (via `BenchmarkId::from_parameter(label)`).
- **Parameters** (Feller-satisfying ATM Heston call from `src/pde/bridge2d.rs:175-217`, `2*kappa*theta_v = 0.16 >= 0.09 = vol_of_vol^2`):
  - `spot = 100.0, strike = 100.0, maturity = 1.0, r = 0.05, q = 0.02, kappa = 2.0, theta_v = 0.04, vol_of_vol = 0.3, rho = -0.7, v0 = 0.04, is_call = true`.
- **Grid & Solver**:
  - `x_min = (spot * 0.05).ln()`, `x_max = (spot * 10.0).ln()`, `v_min = 0.0` (MANDATORY!), `v_max = 1.5`.
  - `gx = Grid1D::sinh_concentrated(x_min, x_max, nx, strike.ln(), 0.1).expect("x-grid")`
  - `gy = Grid1D::sinh_concentrated(v_min, v_max, ny, theta_v, 0.15).expect("v-grid")`
  - `solver = Solver2D::new(Grid2D::new(gx, gy), McsStepper::with_damping(4, n_steps))` (using `with_damping(4, n_steps)` exercises BOTH the implicit-Euler split damping halfstep path AND the full MCS path optimized in M2!).
- **Throughput**: `Throughput::Elements((nx * ny * n_steps) as u64)`.
- **Untimed preflight**:
  1. Solve twice (`sol1`, `sol2`), `price = sol1.interpolate(spot.ln(), v0)`.
  2. Reference:
     ```rust
     let contract = OptionContractParams {
         spot,
         strike,
         rate: r,
         time_to_expiry: maturity,
         dividend_yield: q,
         option_type: OptionType::Call,
     };
     let heston = HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho).expect("valid Heston");
     let exact = heston_call_price_fourier(&contract, &heston, None).expect("Heston Fourier");
     ```
  3. Assert finite, no-arbitrage call bounds, and `(price - exact).abs() / exact < rel_tol` (`rel_tol = 0.05` for `51x25x50`, `0.02` for `101x41x100`; actual ATM error is much smaller, ~0.2–1.5%).
  4. Determinism: `price.to_bits() == sol2.interpolate(spot.ln(), v0).to_bits()` and full `values` `to_bits()` equality.
- **Timed loop**:
  ```rust
  b.iter(|| {
      let sol = solver.solve(black_box(&pde), black_box(maturity)).expect("bench: 2D Heston ADI");
      black_box((sol.interpolate(spot.ln(), v0), sol))
  });
  ```
- **Expected runtime**: ~1–3 ms/iter (`51x25x50`), ~10–25 ms/iter (`101x41x100`) — well below 100 ms/iter.

#### Group 4: `pde_1d_thomas_kernel`
- **IDs**: `pde_1d_thomas_kernel/200`, `pde_1d_thomas_kernel/1000` (via `BenchmarkId::from_parameter(n)`).
- **Public API used** (since `TridiagOperator` is private): `ThetaStepper::implicit(1).step(&heat, &grid, &mut u, dt, 0.0, 0)` on a private `struct Heat1D;` implementing `PdeProblem1D` (`diffusion = 1.0`, `convection = 0.0`, `reaction = 0.0`, `terminal_condition(x) = x.sin()`, `Dirichlet(0.0)` both edges, `is_time_homogeneous = true`).
- **Grid & Parameters**:
  - `grid = Grid1D::uniform(0.0, std::f64::consts::PI, n + 2).expect("uniform grid")` → exact `n` interior unknowns (`grid.n_interior() == n`).
  - `dt = 1e-3_f64` (keeps `dt / h^2 ≈ 4.1` at `n = 200` and `≈ 101.5` at `n = 1000`, so rounding error stays well under `1e-12`!).
  - `u_init: Vec<f64> = grid.points()[1..=n].iter().map(|&x| x.sin()).collect();`
  - `stepper = ThetaStepper::implicit(1);`
- **Throughput**: `Throughput::Elements(n as u64)` (unknowns solved per step).
- **Untimed preflight**:
  1. Run step twice from `u_init` into `u1` and `u2`.
  2. Exact tridiagonal residual check (`(I - dt * A) u1 == u_init`, where `A` has `lower = upper = 1/h^2`, `main = -2/h^2`, verified from `src/pde/operator.rs:45-52, 157-160` and `src/pde/stepper.rs:252-273`):
     ```rust
     let h = std::f64::consts::PI / (n + 1) as f64;
     let inv_h2 = 1.0 / (h * h);
     let max_residual = (0..n)
         .map(|i| {
             let left = if i > 0 { u1[i - 1] } else { 0.0 };
             let right = if i + 1 < n { u1[i + 1] } else { 0.0 };
             let ax = (left - 2.0 * u1[i] + right) * inv_h2;
             ((u1[i] - dt * ax) - u_init[i]).abs()
         })
         .fold(0.0_f64, f64::max);
     assert!(max_residual < 1e-12, "Thomas linear residual too large: {max_residual:e}");
     ```
  3. Also check all entries finite & positive (`u1.iter().all(|v| v.is_finite() && *v > 0.0)`).
  4. Determinism: `u1.iter().map(|v| v.to_bits()).eq(u2.iter().map(|v| v.to_bits()))`.
- **Timed loop**:
  ```rust
  let mut u = vec![0.0; n];
  b.iter(|| {
      u.copy_from_slice(black_box(&u_init));
      stepper
          .step(black_box(&Heat1D), black_box(&grid), &mut u, dt, 0.0, 0)
          .expect("bench: 1D Thomas implicit step");
      black_box(u.as_slice());
  });
  ```
- **Expected runtime**: ~2–15 µs/iter.
- **Note**: Because `ThetaStepper::step` passes `cached_op = None` (`src/pde/stepper.rs:139`), each call runs 1 operator assembly + 1 `apply_explicit(0.0)` + 1 `solve_thomas` (all inside M2 optimization scope). Meanwhile `pde_1d_bs_european` covers cached-operator multi-step Thomas solves via `Solver1D`.

---

## Target 2: `finstack-quant/models/benches/tree_pricing.rs`

### 2.1 Exact Verified Imports

```rust
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::FloatingRateParams;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::trees::binomial_tree::{BinomialTree, TreeType};
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::kink_smoothing::smoothed_min;
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};
use finstack_quant_models::trees::tree_framework::{CallCap, NodeClaim, NodeState, TreeValuator};
use finstack_quant_models::trees::two_factor_rates_credit::{
    NodeCoupon, RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditPathState,
    RatesCreditTree,
};
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use std::hint::black_box;
use time::Month;
```

### 2.2 Critical API & Convention Gotchas in `finstack_quant_models::trees`

1. **`BinomialTree` (`src/trees/binomial_tree.rs`)**:
   - Enum is `TreeType::{CRR, LeisenReimer}` (NOT `BinomialTreeType`).
   - Method is `price_american(&self, market_params: &OptionMarketParams, dividends: &[(f64, f64)]) -> Result<f64>` (NOT `price_american_put`). Pass `&[]` for continuous-yield-only American options.
   - `TreeType::LeisenReimer` **rejects even step counts** (`binomial_tree.rs:159-167`). Use `TreeType::CRR` for `{200, 500, 1000}`!
2. **`HullWhiteTree` (`src/trees/hull_white_tree.rs`)**:
   - `HullWhiteTree::calibrate(config, &curve, time_to_maturity, mandatory_times)` takes `config` **by value** (derive `Clone` is present on `HullWhiteTreeConfig`, line 56).
   - `backward_induction(&self, terminal_values: &[f64], mut level_fn: impl FnMut(usize, &mut [f64])) -> Result<f64>` — `terminal_values.len()` MUST equal `tree.num_nodes(tree.num_steps())`.
   - `mandatory_times` (e.g., `&[1.0, 2.0, 3.0, 4.0]`) land exactly on grid nodes, lookable via `tree.step_at_time(t)?`. Note `tree.num_steps()` can differ slightly from `config.steps` when irregular mandatory times are passed, though for integer `[1.0, 2.0, 3.0, 4.0]` on `T = 5.0` with `steps ∈ {50, 100}`, `num_steps() == steps` exactly! Always size vectors using `tree.num_steps()` and `tree.num_nodes(...)` anyway.
3. **`ShortRateTree` (`src/trees/short_rate_tree/`)**:
   - **Volatility convention trap** (`short_rate_tree/config.rs:113-124`):
     - `ShortRateTreeConfig::ho_lee(steps, 0.01)` → **normal** vol (100 bp/yr), `mean_reversion = 0.0`.
     - `ShortRateTreeConfig::bdt(steps, 0.20)` → **lognormal** vol (20%/yr; `0.01` is far too low!), `mean_reversion = 0.0`.
     - `ShortRateTreeConfig::black_karasinski(steps, 0.20, 0.03)` → **lognormal** vol (20%/yr) + strictly positive `mean_reversion > 0.0` (trinomial lattice).
   - `ShortRateTree::new(config)` then `tree.calibrate(&curve, maturity)?`, then `tree.price(oas_bp, Compounding::Continuous, &valuator)?`.
   - `TreeValuator::claim_at_node` invariant (`tree_framework.rs:48-49`): if overriding `claim_at_node` to enable kink smoothing in `resolve_level`, implement `value_at_node` as `Ok(self.claim_at_node(state, continuation_value, dt)?.value())` so the two can never drift!
4. **`RatesCreditTree` (`src/trees/two_factor_rates_credit/`)**:
   - **No `price()` or `price_callable_bond()` method exists** — the sole public pricing method is `price_with_node_coupons<V: TreeValuator>(&self, oas_bp: f64, valuator: &V, node_coupons: &[NodeCoupon]) -> Result<f64>` (`pricing.rs:177-182`). Pass `&[]` for fixed/plain payoffs.
   - **Survival weighting is the valuator's responsibility** (`pricing.rs:262-282`, `tests.rs:905-920`): `price_with_node_coupons` discounts `cont` by `df = exp(-(r + oas) * dt)` and hands `state.hazard_rate = Some(effective_hazard)` and `state.df = Some(df)` to `valuator.value_at_node(&state, cont, dt)`. The valuator multiplies `cont` by `exp(-h * dt)` (and adds default recovery `(1 - exp(-h * dt)) * recovery * df` if modeling recovery)! Passing continuation unchanged yields the **risk-free** ZCB price (great for exact discount-curve calibration verification!).
   - **No batch `sample_paths()` method exists** — the public sampling API is `sample_path_into(&self, seed: u64, path_index: u64, antithetic: bool, output: &mut Vec<RatesCreditPathState>) -> Result<()>` (`sampling.rs:81-87`). Reuse one `Vec<RatesCreditPathState>` across `path_index in 0..2048_u64`.
   - **Calibration inputs**: `RatesCreditTree::calibrate(&mut self, targets: &RatesCreditCalibrationTargets) -> Result<()>` takes explicit evenly-spaced `times`, `discount_factors`, `survival_probabilities` (length `steps + 1`, starting at `times[0] = 0.0`, `df[0] = 1.0`, `sp[0] = 1.0`), and `recovery_rate` in `[0, 1]`.
   - **Hazard vol & kappa constraints**: `hazard_vol` is **absolute normal** hazard vol (use e.g. `0.015`, NOT `0.25` which causes heavy floor saturation), and `rate_mean_reversion`, `hazard_mean_reversion <= KAPPA_MAX (0.15)` (`calibration.rs:183`). Use `0.05` so `kappa * T = 0.25` and `correlation = 0.30` is well inside Fréchet feasibility bounds!
   - `RatesCreditTransition` (`mod.rs:157`) and `transition_probabilities` (`sampling.rs:24`) are `pub(crate)` / `#[cfg(test)]` — not public.

### 2.3 Verified Public Signatures & File:Line Citations

| Type / Function | Exact Signature | Source |
|---|---|---|
| `BinomialTree::new` | `pub fn new(steps: usize, tree_type: TreeType) -> Self` | `src/trees/binomial_tree.rs:130` |
| `BinomialTree::price_american` | `pub fn price_american(&self, market_params: &OptionMarketParams, dividends: &[(f64, f64)]) -> Result<f64>` | `src/trees/binomial_tree.rs:438-442` |
| `HullWhiteTreeConfig::new` | `pub fn new(kappa: f64, sigma: f64, steps: usize) -> Self` (`#[derive(Debug, Clone)]`) | `src/trees/hull_white_tree.rs:104` |
| `HullWhiteTree::calibrate` | `pub fn calibrate(config: HullWhiteTreeConfig, discount_curve: &dyn Discounting, time_to_maturity: f64, mandatory_times: &[f64]) -> Result<Self>` | `src/trees/hull_white_tree.rs:250-255` |
| `HullWhiteTree::backward_induction` | `pub fn backward_induction<F: FnMut(usize, &mut [f64])>(&self, terminal_values: &[f64], mut level_fn: F) -> Result<f64>` | `src/trees/hull_white_tree.rs:835-842` |
| `HullWhiteTree` accessors | `num_steps(&self) -> usize`, `num_nodes(&self, step: usize) -> usize`, `time_at_step(&self, step: usize) -> f64`, `state_price(&self, step: usize, node_idx: usize) -> f64`, `step_at_time(&self, time: f64) -> Result<usize>`, `bond_price(&self, step: usize, node_idx: usize, maturity_time: f64, discount_curve: &dyn Discounting) -> f64` | `src/trees/hull_white_tree.rs:676-939` |
| `smoothed_min` / `smoothed_max` | `pub fn smoothed_min(values: &mut [f64], alternatives: &[f64])` | `src/trees/kink_smoothing.rs:155, 182` |
| `ShortRateTreeConfig` | `ho_lee(steps, normal_vol)`, `bdt(steps, lognormal_vol)`, `black_karasinski(steps, lognormal_vol, mean_reversion)` (`#[derive(Debug, Clone)]`) | `src/trees/short_rate_tree/config.rs:220-296` |
| `ShortRateTree` | `new(config) -> Self`, `calibrate(&mut self, discount_curve: &dyn Discounting, time_to_maturity: f64) -> Result<()>`, `calibration_result(&self) -> Option<&TreeCalibrationResult>`, `price<V: TreeValuator>(&self, oas_bp: f64, oas_compounding: Compounding, valuator: &V) -> Result<f64>` | `src/trees/short_rate_tree/tree.rs:44-90`, `pricing.rs:124-129` |
| `TreeValuator`, `NodeClaim`, `CallCap` | `trait TreeValuator: Send + Sync { fn value_at_maturity(&self, state: &NodeState) -> Result<f64>; fn value_at_node(&self, state: &NodeState, cont: f64, dt: f64) -> Result<f64>; fn claim_at_node(&self, state: &NodeState, cont: f64, dt: f64) -> Result<NodeClaim>; }` | `src/trees/tree_framework.rs:25-133` |
| `RatesCreditConfig` | `pub struct RatesCreditConfig { pub steps: usize, pub rate_vol: f64, pub hazard_vol: f64, pub correlation: f64, pub rate_mean_reversion: f64, pub hazard_mean_reversion: f64 }` (`#[derive(Debug, Clone)]`, `Default`) | `src/trees/two_factor_rates_credit/tree.rs:169-208` |
| `RatesCreditCalibrationTargets` | `pub struct RatesCreditCalibrationTargets { pub times: Vec<f64>, pub discount_factors: Vec<f64>, pub survival_probabilities: Vec<f64>, pub recovery_rate: f64 }` | `src/trees/two_factor_rates_credit/tree.rs:73-84` |
| `RatesCreditTree` | `new(config) -> Self`, `calibrate(&mut self, targets: &RatesCreditCalibrationTargets) -> Result<()>`, `price_with_node_coupons<V: TreeValuator>(&self, oas_bp: f64, valuator: &V, node_coupons: &[NodeCoupon]) -> Result<f64>`, `sample_path_into(&self, seed: u64, path_index: u64, antithetic: bool, output: &mut Vec<RatesCreditPathState>) -> Result<()>` | `tree.rs:574`, `calibration.rs:215`, `pricing.rs:177`, `sampling.rs:81` |
| `RatesCreditPathState` | `pub struct RatesCreditPathState { pub step: usize, pub time: f64, pub rate_node: usize, pub hazard_node: usize, pub short_rate: f64, pub hazard_rate: f64, pub discount_to_next: f64, pub survival_to_next: f64, pub default_to_next: f64 }` | `src/trees/two_factor_rates_credit/tree.rs:114-133` |
| `NodeCoupon` | `pub struct NodeCoupon { pub reset_step: usize, pub payment_step: usize, pub accrual: f64, pub notional: f64, pub base_index_rate: f64, pub base_discount_forward: f64, pub timing_scale: f64, pub params: FloatingRateParams }` | `src/trees/two_factor_rates_credit/tree.rs:395-419` |

### 2.4 Shared Curve Helpers for `tree_pricing.rs`

Verified verbatim against `hull_white_tree.rs:949-968` and `tests/rates_credit_tree.rs:44-99`:

```rust
fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid benchmark date")
}

fn benchmark_discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, (-0.032_f64 * 0.5).exp()),
            (1.0, (-0.035_f64 * 1.0).exp()),
            (2.0, (-0.040_f64 * 2.0).exp()),
            (5.0, (-0.045_f64 * 5.0).exp()),
            (10.0, (-0.050_f64 * 10.0).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid benchmark discount curve")
}

fn benchmark_hazard_curve() -> HazardCurve {
    HazardCurve::builder("CORP-HAZ")
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(2.0, 0.025), (5.0, 0.030), (10.0, 0.035)])
        .build()
        .expect("valid benchmark hazard curve")
}
```

### 2.5 Concrete Benchmark Plan for `tree_pricing.rs`

#### Group 1: `binomial_american_put`
- **IDs**: `binomial_american_put/200`, `binomial_american_put/500`, `binomial_american_put/1000` (via `BenchmarkId::from_parameter(steps)`).
- **Parameters**: `OptionMarketParams { spot: 100.0, strike: 100.0, rate: 0.04, volatility: 0.20, time_to_expiry: 1.0, dividend_yield: 0.02, option_type: OptionType::Put }` (QuantLib reference `7.018_037_180_517_479` from `src/pde/solver.rs:1268`).
- **Tree**: `BinomialTree::new(steps, TreeType::CRR)`.
- **Throughput**: `Throughput::Elements(((steps + 1) * (steps + 2) / 2) as u64)` (total binomial lattice nodes).
- **Untimed preflight**:
  1. `let p1 = tree.price_american(&market, &[]).expect("CRR American put");`
  2. `let p2 = tree.price_american(&market, &[]).expect("CRR repeat");`
  3. `let euro_bs = bs_price(&market).expect("BS European put");`
  4. `let crr_fine = BinomialTree::new(2000, TreeType::CRR).price_american(&market, &[]).expect("CRR-2000");`
  5. Assert `p1.is_finite() && p1 > euro_bs && p1 >= (market.strike - market.spot).max(0.0)`.
  6. Assert `(p1 - 7.018_037_180_517_479).abs() < 0.02` and `(p1 - crr_fine).abs() < 0.015`.
  7. Assert `p1.to_bits() == p2.to_bits()`.
- **Timed loop**: `b.iter(|| black_box(tree.price_american(black_box(&market), &[]).expect("bench: binomial American put")));`
- **Expected runtime**: ~100 µs (200), ~1 ms (500), ~4 ms (1000).

#### Group 2: `hw1f_trinomial_calibrate_and_price`
- **IDs**: `hw1f_trinomial_calibrate_and_price/50`, `hw1f_trinomial_calibrate_and_price/100` (via `BenchmarkId::from_parameter(steps)`).
- **Parameters**: `curve = benchmark_discount_curve()`, `maturity = 5.0`, `coupon = 0.05`, `call_times = [1.0, 2.0, 3.0, 4.0]`, `config = HullWhiteTreeConfig::new(0.03, 0.01, steps)`.
- **Workload** (5Y callable 5% annual coupon bond, callable at par `1.0` on years 1..=4):
  ```rust
  let run_once = |curve: &DiscountCurve| -> f64 {
      let tree = HullWhiteTree::calibrate(config.clone(), curve, maturity, &call_times)
          .expect("HW1F calibrate");
      let n_steps = tree.num_steps();
      let mut is_call = vec![false; n_steps];
      for &t in &call_times {
          let s = tree.step_at_time(t).expect("mandatory call time on grid");
          is_call[s] = true;
      }
      let terminal = vec![1.0 + coupon; tree.num_nodes(n_steps)];
      let mut caps = Vec::new();
      tree.backward_induction(&terminal, |step, values| {
          if is_call[step] {
              caps.resize(values.len(), 1.0);
              smoothed_min(values, &caps[..values.len()]);
              for v in values.iter_mut() {
                  *v += coupon;
              }
          }
      })
      .expect("HW1F backward induction")
  };
  ```
- **Throughput**: `Throughput::Elements(steps as u64)`.
- **Untimed preflight**:
  1. Calibrate `tree` once and verify for every `step in 1..=tree.num_steps()`:
     `let sum_q: f64 = (0..tree.num_nodes(step)).map(|j| tree.state_price(step, j)).sum();`
     `let target_df = curve.df(tree.time_at_step(step)).expect("df");`
     `assert!((sum_q - target_df).abs() < 1e-8);`
  2. Unit ZCB via `backward_induction(&vec![1.0; tree.num_nodes(n_steps)], |_, _| {})` matches `curve.df(maturity)?` within `1e-8`.
  3. Straight 5% annual bond (same coupons, no `smoothed_min` call cap) matches analytical `coupon * (df(1)+df(2)+df(3)+df(4)+df(5)) + df(5)` within `1e-8`.
  4. Callable price `p1 = run_once(&curve)` satisfies `p1.is_finite() && p1 > 0.0 && p1 < straight_analytical` (strict positive call option value!).
  5. Repeat `p2 = run_once(&curve)`: `assert_eq!(p1.to_bits(), p2.to_bits())`.
- **Timed loop**: `b.iter(|| black_box(run_once(black_box(&curve))));`
- **Expected runtime**: ~80–450 µs/iter.

#### Group 3: `short_rate_tree`
- **IDs**: `short_rate_tree/ho_lee_100`, `short_rate_tree/bdt_100`, `short_rate_tree/bk_100` (via `BenchmarkId::from_parameter(label)`).
- **Configs** (5Y horizon, `steps = 100`, `dt = 0.05`):
  - `("ho_lee_100", ShortRateTreeConfig::ho_lee(100, 0.01))` (100 bp normal vol)
  - `("bdt_100", ShortRateTreeConfig::bdt(100, 0.20))` (20% lognormal vol)
  - `("bk_100", ShortRateTreeConfig::black_karasinski(100, 0.20, 0.03))` (20% lognormal vol, κ = 0.03)
- **Valuator**: Private `CallableBondValuator { steps: 100, coupon: 0.05, coupon_stride: 20, call_price: 1.0 }` implementing `TreeValuator`:
  - `value_at_maturity`: `Ok(1.0 + self.coupon)`
  - `claim_at_node`: at interior steps where `state.step > 0 && state.step % self.coupon_stride == 0` (steps `20, 40, 60, 80` = years `1, 2, 3, 4`), returns `NodeClaim { hold: continuation_value, floor: None, cap: Some(CallCap { price: self.call_price, friction: 0.0 }), cashflow: self.coupon }`; on all other steps returns `NodeClaim::settled(continuation_value)`! (Exercises both the zero-alloc `resolve_level` fast path on non-call steps AND `smoothed_call` on call steps!)
  - `value_at_node`: `Ok(self.claim_at_node(state, continuation_value, dt)?.value())`.
- **Workload** (calibrate + price):
  ```rust
  let run_once = |curve: &DiscountCurve| -> f64 {
      let mut tree = ShortRateTree::new(config.clone());
      tree.calibrate(curve, maturity).expect("short-rate calibrate");
      tree.price(0.0, Compounding::Continuous, &valuator).expect("short-rate price")
  };
  ```
- **Throughput**: `Throughput::Elements(100)`.
- **Untimed preflight** (for each of Ho-Lee, BDT, Black-Karasinski):
  1. Calibrate `tree` once: assert `tree.calibration_result().expect("cal result").max_error_bp < 0.1`.
  2. Zero-coupon `tree.price(0.0, Compounding::Continuous, &ZeroCouponValuator)?` matches `curve.df(5.0)?` within `1e-6`.
  3. Straight 5% annual bond matches analytical `straight_analytical` within `1e-5` (slightly wider than 1e-8 for BDT/BK Brent solver tolerance of `1e-12` accumulated over 100 steps; still `< 1e-6` in practice).
  4. Callable price `p1 = run_once(&curve)` satisfies `p1.is_finite() && p1 > 0.0 && p1 < straight_analytical`.
  5. Determinism: `p1.to_bits() == run_once(&curve).to_bits()`.
- **Timed loop**: `b.iter(|| black_box(run_once(black_box(&curve))));`
- **Expected runtime**: ~100 µs (Ho-Lee), ~1–2 ms (BDT), ~2–5 ms (BK).

#### Group 4: `rates_credit_2f_tree`
- **IDs**:
  1. `rates_credit_2f_tree/calibrate_50`
  2. `rates_credit_2f_tree/price_50`
  3. `rates_credit_2f_tree/price_100`
  4. `rates_credit_2f_tree/price_50_node_coupons` *(recommended 5th case to cover M2 `folded_increment_values` hoisting + fold buffer reuse!)*
  5. `rates_credit_2f_tree/sample_paths_2048x50`
- **Shared parameters**:
  - `horizon = 5.0`, `disc = benchmark_discount_curve()`, `haz = benchmark_hazard_curve()` (recovery = 0.40, hazard 2.5–3.5%).
  - `RatesCreditConfig { steps, rate_vol: 0.012, hazard_vol: 0.015, correlation: 0.30, rate_mean_reversion: 0.05, hazard_mean_reversion: 0.05 }`.
  - Targets helper builds `RatesCreditCalibrationTargets` with `steps + 1` evenly spaced `times`, `discount_factors[k] = disc.df(t)? / disc.df(0.0)?`, `survival_probabilities[k] = haz.sp(t)? / haz.sp(0.0)?`, `recovery_rate = haz.recovery_rate()`.
- **Private valuators**:
  - `RiskFreeZcbValuator`: `value_at_maturity -> Ok(1.0)`, `value_at_node -> Ok(continuation_value)` (exact discount-curve check!).
  - `RiskyCallableBondValuator { steps, coupon: 0.06, coupon_stride: steps / 5, call_price: 1.0, recovery: 0.40 }`:
    - `value_at_maturity`: `Ok(1.0 + self.coupon)`
    - `value_at_node`:
      ```rust
      let h = state.hazard_rate.unwrap_or(0.0).max(0.0);
      let df = state.df.unwrap_or(1.0);
      let surv = (-h * dt).exp();
      let default_prob = -(-h * dt).exp_m1();
      let mut value = surv * continuation_value + default_prob * self.recovery * df;
      if state.step > 0 && state.step < self.steps && state.step % self.coupon_stride == 0 {
          value = value.min(self.call_price) + self.coupon;
      }
      Ok(value)
      ```
  - `SurvivalCashflowValuator { cashflows: Vec<f64> }` (for `price_50_node_coupons`, matches `two_factor_rates_credit/tests.rs:905-920`): `value_at_maturity -> Ok(cashflows[step])`, `value_at_node -> Ok(cashflows[step] + (-h.max(0.0) * dt).exp() * continuation_value)`.
- **Per-case details**:
  1. **`calibrate_50`**:
     - `Throughput::Elements(50)`.
     - Preflight: calibrate twice (`t1`, `t2`); check `t1.hazard_floor_saturation().unreachable_steps == 0`, `t1.rate_variance_retention().clamped_nodes == 0`, `t1.time_grid().expect("grid").len() == 51`, risk-free ZCB `t1.price_with_node_coupons(0.0, &RiskFreeZcbValuator, &[])?` matches `targets.discount_factors[50]` within `1e-8`, and `t1.rate_at_node(50, 25)?.to_bits() == t2.rate_at_node(50, 25)?.to_bits()` + `t1.hazard_at_node(50, 25)?.to_bits() == t2.hazard_at_node(50, 25)?.to_bits()`.
     - Timed loop: `let mut tree = RatesCreditTree::new(config.clone()); tree.calibrate(black_box(&targets)).expect("bench: 2F calibrate"); black_box(tree)` (~300 µs – 1 ms/iter).
  2. **`price_50`** and **`price_100`**:
     - Pre-calibrate `tree` outside `b.iter`.
     - `Throughput::Elements((steps * (steps + 1) * (2 * steps + 1) / 6) as u64)` (total 3D joint lattice node evaluations `Σ_{k=0}^{N-1} (k+1)^2`: 42,925 for N=50; 338,350 for N=100).
     - Preflight:
       - Risk-free ZCB matches `targets.discount_factors[steps]` within `1e-8`.
       - Straight risky bond (same coupon + recovery, no call cap, `oas_bp = 50.0`) > callable risky bond (`oas_bp = 50.0`) > 0.0, both finite.
       - `p1.to_bits() == p2.to_bits()`.
     - Timed loop: `b.iter(|| black_box(tree.price_with_node_coupons(black_box(50.0), &valuator, &[]).expect("bench: 2F price")));`
     - Expected runtime: ~1.5–2.5 ms (`price_50`), ~12–20 ms (`price_100`).
  3. **`price_50_node_coupons`**:
     - Pre-calibrated 50-step tree (`dt = 0.1`), 4 annual floating `NodeCoupon`s for `(reset_step, payment_step)` in `[(10, 20), (20, 30), (30, 40), (40, 50)]`, each with `accrual = 1.0`, `notional = 1.0`, `base_discount_forward = (df(reset) / df(pay) - 1.0) / 1.0`, `base_index_rate = base_discount_forward`, `timing_scale = 1.0`, `params = FloatingRateParams::default()`.
     - `cashflows`: deterministic projections booked on steps `10, 20, 30, 40, 50` + principal `1.0` at step `50`.
     - `Throughput::Elements(4 * 10)` (or `(50 * 51 * 101 / 6) as u64`).
     - Preflight: finite, positive (`0.5 < price < 1.2`), and `p1.to_bits() == p2.to_bits()`.
     - Timed loop: `b.iter(|| black_box(tree.price_with_node_coupons(black_box(50.0), &valuator, black_box(&coupons)).expect("bench: 2F node coupons")));` (~3–4 ms/iter).
  4. **`sample_paths_2048x50`**:
     - Pre-calibrated 50-step tree outside `b.iter`. `num_paths = 2048_u64`, `seed = 42_u64`.
     - `Throughput::Elements(2048 * 50)` (sampled path-steps).
     - Helper `sample_all(&tree, &mut path)`:
       ```rust
       let mut sum_df = 0.0_f64;
       let mut sum_sp = 0.0_f64;
       for path_idx in 0..2048_u64 {
           tree.sample_path_into(42, path_idx, false, &mut path)
               .expect("sample 2F path");
           let mut df_prod = 1.0_f64;
           let mut sp_prod = 1.0_f64;
           for state in &path[..50] {
               df_prod *= state.discount_to_next;
               sp_prod *= state.survival_to_next;
           }
           sum_df += df_prod;
           sum_sp += sp_prod;
       }
       (sum_df / 2048.0, sum_sp / 2048.0)
       ```
     - Preflight:
       - Assert `path.len() == 51`.
       - Assert `mean_df.is_finite() && (mean_df - targets.discount_factors[50]).abs() < 0.02`.
       - Assert `mean_sp.is_finite() && (mean_sp - targets.survival_probabilities[50]).abs() < 0.02`.
       - Repeat call `(mean_df_2, mean_sp_2)`: assert `mean_df.to_bits() == mean_df_2.to_bits()` and `mean_sp.to_bits() == mean_sp_2.to_bits()`.
     - Timed loop: allocate `let mut path: Vec<RatesCreditPathState> = Vec::with_capacity(51);` outside `b.iter`, run `sample_all(black_box(&tree), &mut path)` inside `b.iter` and `black_box` the returned `(f64, f64)` tuple.
     - Expected runtime: ~2–4 ms/iter.

### 2.6 Verification Commands (for Worker after implementation)
```sh
mise run rust-bench-crate -- finstack-quant-models pde_solvers --test
mise run rust-bench-crate -- finstack-quant-models tree_pricing --test
```
