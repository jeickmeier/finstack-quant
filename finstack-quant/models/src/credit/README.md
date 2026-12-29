# models::credit

Structural default models and the PIK-toggle machinery built on top of them:
Merton / Black-Cox / CreditGrades default probabilities, notional-dependent
recovery, leverage-dependent hazard rates, cash-vs-PIK exercise rules, and the
market-anchored credit-volatility conversions the callable lattice and the
revolving-credit CIR process consume.

These models drive the Merton Monte Carlo bond pricer and are usable standalone
for credit analytics (distance-to-default, implied spread, hazard-curve
bootstrapping from a structural fit).

## Position in the stack

Depends on `finstack_quant_core` for `HazardCurve`, `math::random`
(`Pcg64Rng`, `poisson_inverse_cdf`),
`math::solver::BrentSolver`, `math::special_functions`, and `InputError`.
Nothing here reads a `MarketContext`.

Consumed by the Merton MC engine at
`instruments/fixed_income/bond/pricing/merton_mc/`; by the
revolving-credit path generator
(`instruments/fixed_income/revolving_credit/pricing/path_generator.rs`), which
routes through `market_anchored`; and by both host bindings — see
[Binding exposure](#binding-exposure).

## Layout

| File | Contents |
|------|----------|
| [`mod.rs`](mod.rs) | Re-exports |
| [`merton/mod.rs`](merton/mod.rs) | Re-exports `MertonModel`, `AssetDynamics`, `MertonBarrierType`, `SimulatedPaths` |
| [`merton/dynamics.rs`](merton/dynamics.rs) | `AssetDynamics`, `MertonBarrierType` |
| [`merton/model.rs`](merton/model.rs) | `MertonModel`, constructors, accessors |
| [`merton/default_probability.rs`](merton/default_probability.rs) | Distance-to-default, PD, KMV default point |
| [`merton/spreads.rs`](merton/spreads.rs) | `implied_spread`, `debt_spread`, `cds_par_spread` |
| [`merton/calibration.rs`](merton/calibration.rs) | `from_equity`, `from_cds_spread`, `from_target_pd`, `credit_grades` |
| [`merton/hazard_curve.rs`](merton/hazard_curve.rs) | `to_hazard_curve` |
| [`merton/simulation.rs`](merton/simulation.rs) | `SimulatedPaths`, `simulate_paths` |
| [`dynamic_recovery.rs`](dynamic_recovery.rs) | `DynamicRecoverySpec`, `DynamicRecoveryModel` |
| [`endogenous_hazard.rs`](endogenous_hazard.rs) | `EndogenousHazardSpec`, `LeverageHazardMap` |
| [`toggle_exercise/rules.rs`](toggle_exercise/rules.rs) | `ToggleExerciseModel`, `CreditState`, `ThresholdToggle`, `StochasticToggle` |
| [`toggle_exercise/equity.rs`](toggle_exercise/equity.rs) | `EquityComparison`, `EquityComparisonParams`, `EquityDecision` |
| [`market_anchored.rs`](market_anchored.rs) | Fractional-to-absolute credit-vol mappings (`conditional_average_hazard`, `cir_diffusion_coefficient`) |

These modules are private; their items are public only at the `credit` root:
`AssetDynamics`, `MertonBarrierType`, `MertonModel`, `SimulatedPaths`,
`DynamicRecoveryModel`, `DynamicRecoverySpec`, `EndogenousHazardSpec`,
`LeverageHazardMap`, `CreditState`, `CreditStateInput`, `CreditStateVariable`,
`EquityComparison`, `EquityComparisonParams`, `EquityDecision`,
`StochasticToggle`, `ThresholdDirection`, `ThresholdToggle`,
`ToggleExerciseModel`.

## Merton structural model (`merton/`)

Equity is a call option on firm assets; default is triggered when the asset
value crosses the debt barrier.

| Method | Formula / behaviour |
|--------|---------------------|
| `distance_to_default(horizon)` | `DD = [ln(V/B) + (r − q − σ²/2)T] / (σ√T)`; returns `+∞` for `horizon <= 0` |
| `distance_to_default_with_drift(asset_drift, horizon)` | Same with the physical asset return replacing `r` — the Moody's KMV DD |
| `default_probability(horizon)` | `Terminal`: `N(−DD)` under GBM, the Merton-1976 Poisson mixture under `JumpDiffusion`. `FirstPassage`: Black-Cox closed form. `CreditGrades`: driftless approximation with its own origin default probability |
| `default_probability_with_drift(asset_drift, horizon)` | Same dispatch under the physical measure — the theoretical EDF |
| `implied_spread(horizon, recovery)` | `s = −ln(1 − PD·(1−R)) / T`, a zero-coupon bond spread with exogenous recovery paid at maturity |
| `debt_spread(horizon)` | Merton (1974) endogenous spread `−ln(E_Q[min(V_T/B, 1)]) / T`; `Terminal` only |
| `cds_par_spread(maturity, recovery)` | Time-only CDS par spread proxy, with a premium leg, accrual on default, and discounting |
| `implied_equity(horizon)` | `-> Result<(equity_value, equity_vol)>` via Black-Scholes with a continuous payout rate for geometric Brownian assets and terminal default |
| `to_hazard_curve(id, base_date, &tenors, recovery, day_count)` | Unconditional piecewise-constant `HazardCurve` from sampled structural survival; CreditGrades requires ordered tenors and no origin default atom |
| `simulate_paths(num_paths, num_steps, horizon, seed, antithetic)` | `-> Result<SimulatedPaths>` from a PCG64 generator seeded by `seed`; the entry point both bindings expose |

Read-only accessors: `asset_value()`, `asset_vol()`, `debt_barrier()`,
`risk_free_rate()`, `payout_rate()`, `barrier_type()`, `dynamics()`.

### Measure

`distance_to_default`, `default_probability`, the spread methods, and
`to_hazard_curve` use the **risk-neutral** law for GBM and jump diffusion.
The `_with_drift` variants substitute the firm's expected physical asset return and give the
KMV/EDF quantities; pair them with the associated function
`MertonModel::kmv_default_point(short_term_debt, long_term_debt)`, which
returns the KMV default point `STD + 0.5·LTD`. `CreditGrades` is driftless by
construction, so both `_with_drift` methods reject it rather than silently
ignoring the drift.

### Spread conventions

The three spreads answer different questions and are not interchangeable:
`implied_spread` assumes an exogenous recovery paid at maturity,
`debt_spread` prices the capped terminal asset payoff directly, retaining the
complementary put loss when the debt is near par, and
`cds_par_spread` approximates both CDS legs on a time-only quarterly grid with
ACT/360 premium accrual and midpoint default. `from_cds_spread` calibrates
against that proxy, not a contractual CDS pricer or a zero-coupon bond.

### Asset dynamics

| Variant | Fields |
|---------|--------|
| `GeometricBrownian` | — |
| `JumpDiffusion` | `jump_intensity`, `jump_mean`, `jump_vol` (Merton 1976, Poisson-compensated) |
| `CreditGrades` | `barrier_uncertainty`, `mean_recovery` |

`CreditGrades::barrier_uncertainty` is the lognormal dispersion λ of the global
recovery rate. The survival formula uses `A = hypot(σ√T, λ)` and shifted log
distance `ln(V/B) + λ²`. With positive λ the formula retains its default
mass at origin, even if the scalar probability rounds to zero. Unconditional
hazard export and the CDS proxy reject that atom rather than assigning it to
the first interval. With zero λ the law is flat first passage, including
initial barrier touch or breach. The recovery of a priced obligation is
independent of the barrier mean recovery.

Every parameter is validated at construction: jump intensity and volatility
must be finite and non-negative, `barrier_uncertainty` finite and non-negative,
and `mean_recovery` within `[0, 1]`.

### Barrier

`MertonBarrierType::Terminal` (classic Merton, assessed at maturity only) or
`MertonBarrierType::FirstPassage { barrier_growth_rate }` (Black-Cox, continuous
monitoring with an exponentially growing barrier). It is distinct from the
barrier-option `finstack_quant_core::types::BarrierType`.

The barrier and the dynamics must agree, and mismatches are rejected at
construction:

- `JumpDiffusion` requires `Terminal` — first passage of a jump-diffusion has
  no elementary closed form.
- `CreditGrades` requires `FirstPassage { barrier_growth_rate: 0.0 }` — its
  survival function *is* a first-passage law with a stochastic flat barrier.

### Constructors and calibration

| Constructor | Arguments |
|-------------|-----------|
| `new` | `(asset_value, asset_vol, debt_barrier, risk_free_rate, payout_rate, barrier_type, dynamics)` with zero payout, terminal barrier, and GBM defaults |
| `from_equity` | `(equity_value, equity_vol, total_debt, risk_free_rate, payout_rate, maturity)` — KMV fixed-point |
| `from_cds_spread` | `(cds_spread_bp, recovery, total_debt, risk_free_rate, maturity, asset_value, payout_rate)` — scan-then-Brent solve on σ |
| `from_target_pd` | `(asset_value, asset_vol, risk_free_rate, payout_rate, target_pd, maturity)` — Brent solve on the barrier |
| `credit_grades` | `(equity_value, equity_vol, total_debt, risk_free_rate, barrier_uncertainty, mean_recovery)` |

All return `Result<Self>` and reject non-positive `asset_value`, `asset_vol`,
or `debt_barrier` with `InputError::NonPositiveValue`. Deserialization is
routed through `new` via `RawMertonModel`, so a model loaded from
JSON satisfies exactly the same invariants.

Starting at or below the barrier is permitted for terminal laws, which test
the endpoint. For CreditGrades with positive uncertainty, construction
requires a finite non-negative shifted log distance.

`from_equity` rejects an `equity_value` that is a negligible fraction of firm
value up front: the KMV inversion `σ_V = σ_E·E / (N(d₁)·e^{−qT}·V)` is
ill-conditioned there and would drive iterates to inf/NaN, silently defeating
the convergence test. The fixed point requires **both** `V` and `σ_V` to settle
before it returns.

`from_cds_spread` does not assume the par spread is monotonic in σ — for a firm
below its barrier, raising volatility first lowers the default probability. The
objective is scanned across `[0.01, 2.0]`; a unique sign change is refined with
Brent, while zero or several sign changes raise a descriptive error naming the
attainable spread range or the competing brackets.

### `SimulatedPaths`

Flat path storage with `values_per_path()`, `get(path_idx, time_idx)`,
`path(path_idx)`, and `to_nested()`. Seeded via the PCG64 seed given to
`simulate_paths`, so the same seed reproduces the same paths. `num_steps == 0` or `horizon <= 0` is a validation
error, not a degenerate grid.

`simulate_paths` returns the raw asset grid with no barrier applied. Inferring
first-passage default by testing `V_t <= B` at grid points alone understates
default, because a path can dip below the barrier and recover between steps;
apply the Brownian-bridge crossing probability
`exp(−2·ln(V_i/B)·ln(V_{i+1}/B) / (σ²·dt))` per surviving step, as the
PIK-toggle Monte Carlo bond engine does, to match the continuous-monitoring
`default_probability`.

## Dynamic recovery (`dynamic_recovery.rs`)

Recovery declines as PIK accrual inflates the outstanding notional.

| `DynamicRecoveryModel` | `recovery_at_notional(N)` |
|-----------------|---------------------------|
| `Constant` | `R₀` |
| `InverseLinear` | `R₀ · (N₀ / N)` |
| `InversePower { exponent }` | `R₀ · (N₀ / N)^α` |
| `FlooredInverse { floor }` | `max(floor, R₀ · (N₀ / N))` |
| `LinearDecline { sensitivity, floor }` | `max(floor, R₀ · (1 − β·(N/N₀ − 1)))` |

Constructors: `constant`, `inverse_linear`, `inverse_power`, `floored_inverse`,
`linear_decline` — all `-> Result<Self>`. `N <= 0` returns `0.0`; every other
result is clamped to `[0, base_recovery]`. Accessors: `base_recovery()`,
`base_notional()`, `model()`.

The clamp introduces a kink in recovery as a function of accreted notional;
paths far inside the clamped region all contribute the same floored or capped
recovery. No smoothed (logistic) rule is applied.

## Endogenous hazard (`endogenous_hazard.rs`)

Maps a finite, non-negative debt-to-assets ratio to annual decimal hazard.

| `LeverageHazardMap` | `hazard_at_leverage(L)` |
|---------------------|-------------------------|
| `PowerLaw { exponent }` | `λ₀ · (L / L₀)^β` |
| `Exponential { sensitivity }` | `λ₀ · exp(β·(L − L₀))` |
| `Tabular { leverage_points, hazard_points }` | Checked linear interpolation with exact authored knots and flat extrapolation |

Constructors `power_law`, `exponential`, `tabular` return `Result<Self>`.
Both evaluation methods return `Result<f64>` without a hazard cap. Parametric
maps evaluate the complete scaled product and reject a positive intensity
outside the representable range. Tables retain supplied hazard levels,
including a nonmonotone axis or a single constant knot.
`hazard_after_pik_accrual(accreted_notional, asset_value)` validates the
already-accreted balance, same-basis assets, and their quotient. If the
balance covers only part of issuer debt, the ratio is an instrument leverage proxy.

## Toggle exercise (`toggle_exercise/`)

The instrument supplies two eligible actions at one coupon date. The model
returns a conditional election. A tie always elects cash.

| Constructor | Required state and decision |
|-------------|-----------------------------|
| `threshold(variable, threshold, direction)` | Elect PIK strictly above or below the threshold. |
| `stochastic(variable, intercept, sensitivity)` | Compare a supplied uniform in `[0, 1)` with the conditional logistic probability. |
| `equity_comparison(params)` | Elect PIK when the paired mean of terminal PIK equity less cash equity is positive. |

For the first two rules, pass `CreditStateInput::Feature` to
`CreditState::new`. Supply the observed value, selected variable and its
basis. Hazard is a nonnegative annual decimal intensity, leverage is a
nonnegative ratio and distance to default is signed. Missing observations,
blank bases and mismatched variables fail. The logistic rule compares
log odds directly to a finite fused linear predictor. Zero draws elect PIK
even for a very negative finite predictor.

For `CreditStateInput::EquityComparison`, supply positive assets and debt
and separate nonnegative cash and PIK amounts, all in the same monetary
units. Paying cash reduces assets. PIK increases the debt barrier. Each
action loses its equity on first touch at origin or a monitoring knot.
A pair of origin breaches therefore elects cash. No barrier correction is
applied between knots.

`EquityComparisonParams` specifies the positive horizon in years, annual
decimal volatility, continuously compounded annual rate, paths, steps,
work budget and exact PCG seed and stream. Both replay identifiers use
unsigned 64-bit decimal strings on the wire. Path count times step count
must fit the budget. Common normals are consumed in path-major order even
after a breach. Zero volatility requires only one deterministic pair.
`compare_equity` reports both origin flags, the mean undiscounted
difference, the election and the replay controls. `should_pik` returns
just the election. Only the stochastic rule needs a uniform draw.

## Market-anchored credit volatility (`market_anchored.rs`)

Index CDS-option markets quote a **fractional** (relative, lognormal)
forward-spread volatility — `0.35` meaning 35% of the spread level. The
callable lattice wants an additive hazard-rate volatility in decimal hazard
points per √year, and the revolving-credit CIR process wants a square-root
diffusion coefficient. Feeding `0.35` into either is roughly an order of
magnitude wrong. This module owns the conversion so both consumers derive their
parameters from one place.

The credit triangle `s ≈ (1 − R)·λ` (O'Kane 2008, §5.4), differentiated at
fixed recovery, gives:

```text
σ_s,abs = σ_fractional · s_ref
σ_λ     = σ_fractional · λ_ref = σ_s,abs / (1 − R)
```

Recovery cancels from the hazard volatility exactly as it cancels from the
level relation.

| Item | Notes |
|------|-------|
| `conditional_average_hazard`, `cir_diffusion_coefficient` | The individual mappings |

This is an explicit first-order **local** mapping evaluated at one reference
hazard over one horizon. It is not a calibration: feeding the resulting `σ_λ`
into the callable lattice will not exactly reprice the index option it came
from. Term structure of credit volatility, skew, and issuer/index beta are out
of scope — applying an index-derived fractional vol to a single name is a
caller decision, made explicit by passing the target curve's own reference
hazard.

## Integration with the Merton MC engine

`MertonMcConfig`
(`instruments/fixed_income/bond/pricing/merton_mc`) assembles these
pieces:

```text
MertonMcConfig
├── merton: MertonModel                            ← dynamics, barrier, calibration
├── pik_schedule: PikSchedule                      ← Uniform(PikMode) | Stepped(Vec<(f64, PikMode)>)
├── endogenous_hazard: Option<EndogenousHazardSpec>
├── dynamic_recovery: Option<DynamicRecoverySpec>
├── toggle_model: Option<ToggleExerciseModel>      ← consulted only at PikMode::Toggle dates
├── steps_per_year
├── barrier_crossing: BarrierCrossing              ← Discrete | BrownianBridge
├── recovery_rate                                  ← used when dynamic_recovery is None
├── calibration: Option<MertonMcCalibrationSpec>
└── discount factors (optional term structure; otherwise a flat rate)
```

Structural default follows the outer Merton barrier. At each modeled
`PikMode::Toggle { cash_rate, pik_rate }` date a toggle model is required.
The rates replace the scheduled rate on that date. Each action amount is
the current accreted bond balance times its annual decimal rate times the
accrual fraction. The election and the no-default benchmark use these
same amounts. The leverage feature uses accreted bond debt over assets as
a proxy. An intensity feature requires an explicit leverage map. Distance
uses the terminal risk-neutral GBM model and requires positive remaining
maturity and volatility. Nested streams start at the configured stream
plus a checked offset for each outer path, antithetic leg and coupon.
A stochastic nested comparison must use a distinct PCG seed or disjoint
streams from the outer simulation. Logistic elections on paired outer
legs use reflected uniform draws.

`BarrierCrossing` defaults to `BrownianBridge` when the Merton model uses
`FirstPassage`, otherwise `Discrete`.

`Bond::price_merton_mc(&config, discount_rate, as_of)` overrides a default
`PikSchedule::Uniform(Cash)` from the bond's own `CouponType`; a non-default
schedule on the config takes precedence.

## Example

```rust
use finstack_quant_models::credit::{
    market_anchored::conditional_average_hazard,
    CreditStateVariable, DynamicRecoverySpec, EndogenousHazardSpec,
    MertonBarrierType, MertonModel, ThresholdDirection, ToggleExerciseModel,
};

// Direct construction.
let model = MertonModel::new(100.0, 0.20, 80.0, 0.05, None, None, None)?;
let dd = model.distance_to_default(1.0);
let pd = model.default_probability(1.0)?;
let spread = model.implied_spread(5.0, 0.40)?;
assert!(dd > 0.0 && (0.0..1.0).contains(&pd) && spread > 0.0);

// In this case the time-only CDS proxy exceeds the zero-coupon spread.
assert!(model.cds_par_spread(5.0, 0.40)? > spread);

// Real-world default rate: swap the risk-free rate for the physical asset
// return and put the barrier at the KMV default point.
let default_point = MertonModel::kmv_default_point(40.0, 80.0)?;
let kmv = MertonModel::new(100.0, 0.20, default_point, 0.05, None, None, None)?;
let edf = kmv.default_probability_with_drift(0.12, 1.0)?;
assert!(edf < kmv.default_probability(1.0)?);

// Calibrate the barrier to a 5-year cumulative PD implied by a 2% annual hazard.
let five_year_pd = 1.0 - (-0.02_f64 * 5.0).exp();
let calibrated = MertonModel::from_target_pd(200.0, 0.25, 0.045, 0.0, five_year_pd, 5.0)?;
assert!((calibrated.default_probability(5.0)? - five_year_pd).abs() < 1e-6);

// Black-Cox first passage with a growing barrier, same parameters as `model`.
let black_cox = MertonModel::new(
    100.0,
    0.20,
    80.0,
    0.05,
    None,
    Some(MertonBarrierType::FirstPassage { barrier_growth_rate: 0.02 }),
    None,
)?;
// Continuous monitoring can only default at least as often as terminal-only.
assert!(black_cox.default_probability(5.0)? >= model.default_probability(5.0)?);

// Structural PD -> hazard curve for the reduced-form engines.
let base_date = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 15).unwrap();
let hazard_curve = model.to_hazard_curve(
    "ISSUER_001",
    base_date,
    &[1.0, 3.0, 5.0, 10.0],
    0.40,
    finstack_quant_core::dates::DayCount::Act365F,
)?;

// PIK feedback components.
let recovery = DynamicRecoverySpec::floored_inverse(0.40, 100.0, 0.15)?;
assert!(recovery.recovery_at_notional(130.0) < 0.40);

let hazard = EndogenousHazardSpec::power_law(0.05, 0.60, 2.0)?;
assert!(hazard.hazard_at_leverage(0.75)? > 0.05);

let toggle = ToggleExerciseModel::threshold(
    CreditStateVariable::HazardRate,
    0.15,
    ThresholdDirection::Above,
)?;

// Conditional average hazard over a 5-year window.
let survival_end = (-0.03_f64 * 5.0).exp();
let avg_hazard = conditional_average_hazard(1.0, survival_end, 5.0)?;
assert!((avg_hazard - 0.03).abs() < 1e-12);
# Ok::<(), finstack_quant_core::Error>(())
```

## Conventions

- Rates, hazards, recoveries, and volatilities are decimals; `from_cds_spread`
  is the one exception and takes basis points.
- Horizons and maturities are year fractions.
- `MertonModel`, `AssetDynamics`, `MertonBarrierType`, `DynamicRecoverySpec`,
  `EndogenousHazardSpec`, `CreditState`, and `ToggleExerciseModel` all derive
  `Serialize`/`Deserialize`/`JsonSchema`, so a whole `MertonMcConfig`
  round-trips through the wire format. `MertonModel`, `DynamicRecoverySpec`
  and `EndogenousHazardSpec` deserialize through their validating
  constructors, so JSON cannot build a spec the constructors reject.
- Fallible constructors return `finstack_quant_core::Result<Self>` with
  `InputError` variants or `Error::Validation`.
- Recovery is clamped to `[0, base_recovery]`; hazard to
  the representable finite non-negative range.
- Simulation is deterministic given the seed: the same `Pcg64Rng`
  seed and streams reproduce the same paths and decisions for fixed controls.
- These are `f64` analytics, not `Money` — see
  [INVARIANTS.md](../../../../INVARIANTS.md) §1.

## Binding exposure

**Python** — `finstack_quant.models.credit` exposes `MertonModel`,
`AssetDynamics`, `MertonBarrierType`, `SimulatedPaths`, `DynamicRecoverySpec`,
`EndogenousHazardSpec`, `CreditState`, and `ToggleExerciseModel`.
`MertonMcConfig` and `MertonMcResult` live one namespace over in
`finstack_quant.valuations.instruments`; `MertonMcConfig` is a fluent builder
(`MertonMcConfig(merton, 0.4).steps_per_year(12)`), not a keyword constructor.
Path count, antithetic sampling and the seed label come from the bond's
`instrument_pricing_overrides.model_config` (`mc_paths`, `mc_antithetic`,
`mc_seed_scenario`).

The wire and export surface is not uniform across the eight classes:

| Class | `to_json` / `from_json` / `__reduce__` | `to_dataframe()` |
|-------|----------------------------------------|------------------|
| `MertonModel` | yes | yes |
| `DynamicRecoverySpec` | yes | yes |
| `EndogenousHazardSpec` | yes | yes |
| `CreditState` | yes | yes |
| `AssetDynamics` | yes | no |
| `MertonBarrierType` | yes | no |
| `ToggleExerciseModel` | yes | no |
| `SimulatedPaths` | no | no |

`SimulatedPaths` is a plain path container: `times()`, `asset_values()`,
`num_paths()`, `num_steps()`, `get()`, `path()`, `to_nested()`.

Every Rust constructor is bound: `DynamicRecoverySpec` (`constant`,
`inverse_linear`, `inverse_power`, `floored_inverse`, `linear_decline`),
`EndogenousHazardSpec` (`power_law`, `exponential`, `tabular`) and
`ToggleExerciseModel` (`threshold`, `stochastic`, `equity_comparison`).

**WASM** — bound as the `models.credit` namespace
([`finstack-quant-wasm/exports/models/credit.js`](../../../../finstack-quant-wasm/exports/models/credit.js)
over [`src/api/models/credit/`](../../../../finstack-quant-wasm/src/api/models/credit/))
with the same typed handles as Python: `MertonModel`, `MertonBarrierType`,
`AssetDynamics`, `SimulatedPaths`, `DynamicRecoverySpec`,
`EndogenousHazardSpec`, `ToggleExerciseModel` and `RatingFactorTable`, each
with the camelCase twin of every Python member and `toJson` / `fromJson`.
`MertonModel.toHazardCurve` returns a `core.HazardCurve`. `CreditState` is a
plain object validated by `models.credit.creditState` and passed to
`ToggleExerciseModel.shouldPik` or `ToggleExerciseModel.compareEquity`.

`market_anchored` is Rust-only in both hosts.

## Verification

```bash
mise run rust-test-filter -- finstack-quant-models credit::
mise run rust-test-filter -- finstack-quant-models credit::merton
mise run rust-test-filter -- finstack-quant-models credit::toggle_exercise
mise run rust-lint-crate -- finstack-quant-models
mise run python-build
mise run python-test-file -- finstack-quant-py/tests/models/test_merton_model.py
```

Coverage highlights: textbook DD/PD values, monotonicity in vol and leverage,
first-passage versus terminal ordering, implied-equity/KMV/CDS-spread/target-PD
round-trips, the CreditGrades survival formula, hazard-curve survival matching,
MC mean convergence, jump-diffusion versus GBM divergence; threshold
above/below, stochastic probability monotonicity, paired equity origin breaches,
strict ties, independent amounts, seeded reproducibility, zero-notional and zero-vol
guards; per-model recovery formulas with floor and cap enforcement, base leverage
identity, leverage monotonicity, PIK accrual effect, tabular
interpolation and extrapolation.

## Extending

**New recovery model.** Add a `DynamicRecoveryModel` variant, implement it in
`DynamicRecoverySpec::recovery_at_notional`, add a fallible convenience
constructor, and test the formula, its edge cases, and the `[0, base_recovery]`
clamp.

**New hazard mapping.** Add a `LeverageHazardMap` variant, implement it in
`EndogenousHazardSpec::hazard_at_leverage`, add a constructor, and test that
`hazard_at_leverage(base_leverage) == base_hazard_rate`, that the map is
monotonic where it should be, and that the `NaN`/`inf` guards hold.

**New toggle model.** Add a `ToggleExerciseModel` variant and its config
struct, implement the branch in `should_pik`, and test determinism under a
fixed replay inputs, boundary behaviour and contractual action amounts.

**New asset dynamics.** Add an `AssetDynamics` variant, handle it in
`simulate_paths` (including drift compensation), and either add an analytical
branch to `default_probability` or document that Monte Carlo is required. Test
mean convergence, path dimensions, and divergence from the existing dynamics.

Across all four: derive `Serialize, Deserialize, schemars::JsonSchema`; return
`finstack_quant_core::Result<T>` from validating constructors; and mirror the
new variant into the Python binding at
`finstack-quant-py/src/bindings/valuations/credit.rs` with a matching stub in
`finstack-quant-py/finstack_quant/valuations/models/credit/__init__.pyi`.

## References

| Concept | Source |
|---------|--------|
| Structural default | Merton, R. C. (1974). "On the Pricing of Corporate Debt: The Risk Structure of Interest Rates." *Journal of Finance*, 29(2), 449-470. |
| First-passage barrier | Black, F. & Cox, J. C. (1976). "Valuing Corporate Securities: Some Effects of Bond Indenture Provisions." *Journal of Finance*, 31(2), 351-367. |
| Jump diffusion | Merton, R. C. (1976). "Option Pricing When Underlying Stock Returns Are Discontinuous." *Journal of Financial Economics*, 3(1-2), 125-144. |
| CreditGrades | Finger, C., Finkelstein, V., Pan, G., Lardy, J.-P., Ta, T. & Tierney, J. (2002). *CreditGrades Technical Document*. RiskMetrics Group. |
| KMV calibration | Hull, J. C. *Options, Futures, and Other Derivatives*, ch. 17. |
| Physical DD, EDF, default point | Crosbie, P. & Bohn, J. (2003). *Modeling Default Risk*. Moody's KMV. |
| Credit triangle, CDS conventions | O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit Derivatives*. Wiley, §5.4. |

Full bibliography with stable anchors: [docs/REFERENCES.md](../../../../docs/REFERENCES.md).
