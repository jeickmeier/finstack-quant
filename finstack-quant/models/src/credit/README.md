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
(`Pcg64Rng`, `poisson_quantile`),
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
| [`merton/default_probability.rs`](merton/default_probability.rs) | Terminal GBM distance, log tails, PD, jump truncation, explicit KMV default point |
| [`merton/spreads.rs`](merton/spreads.rs) | `implied_spread`, `debt_spread`, `cds_proxy_spread` |
| [`merton/calibration.rs`](merton/calibration.rs) | `from_cds_proxy_spread`, `credit_grades` |
| [`merton/equity.rs`](merton/equity.rs) | `from_equity`, `from_target_pd`, controls and diagnostics |
| [`merton/report.rs`](merton/report.rs) | `merton_report`, probability basis, fitted source and per-measure failures |
| [`lgd/mod.rs`](lgd/mod.rs) | Exposure, workout, downturn, seniority scenarios and beta recovery |
| [`merton/hazard_curve.rs`](merton/hazard_curve.rs) | `to_hazard_curve` |
| [`merton/simulation.rs`](merton/simulation.rs) | `SimulatedPaths`, `simulate_paths` |
| [`dynamic_recovery.rs`](dynamic_recovery.rs) | `DynamicRecoverySpec`, `DynamicRecoveryModel` |
| [`endogenous_hazard.rs`](endogenous_hazard.rs) | `EndogenousHazardSpec`, `LeverageHazardMap` |
| [`toggle_exercise/rules.rs`](toggle_exercise/rules.rs) | `ToggleExerciseModel`, `CreditState`, `ThresholdToggle`, `StochasticToggle` |
| [`toggle_exercise/equity.rs`](toggle_exercise/equity.rs) | `EquityComparison`, `EquityComparisonParams`, `EquityDecision` |
| [`market_anchored.rs`](market_anchored.rs) | Fractional-to-absolute credit-vol mappings (`cir_diffusion_coefficient`) |

These modules are private; their items are public only at the `credit` root:
`AssetDynamics`, `MertonBarrierType`, `MertonModel`, `SimulatedPaths`,
`DynamicRecoveryModel`, `DynamicRecoverySpec`, `EndogenousHazardSpec`,
`LeverageHazardMap`, `CreditState`, `CreditStateInput`, `CreditStateVariable`,
`EquityComparison`, `EquityComparisonParams`, `EquityDecision`,
`StochasticToggle`, `ThresholdDirection`, `ThresholdToggle`,
`ToggleExerciseModel`.

## Merton structural model (`merton/`)

A model requires explicit asset value, asset volatility, debt barrier,
risk-free rate, payout yield, monitoring law and dynamics. All amounts use
one monetary basis. Rates and volatilities are annual decimals. Probability
horizons are finite nonnegative model years. A negative horizon is invalid.

| Law | Observation and probability |
|-----|-----------------------------|
| Terminal GBM | At time zero default is `V ≤ B`. At positive time use the endpoint only. `distance_to_default` returns `d₂` here only. |
| First-passage GBM | Default includes any prior touch, starting at time zero. The barrier grows continuously at the supplied annual rate. |
| Terminal lognormal jumps | Condition on Poisson counts with integrated jump compensation. `jump_truncation` returns term count and log omitted probability. Zero intensity or identically zero marks use the GBM price and draws. |
| CreditGrades | Use the native driftless survival law with a flat barrier. The zero-time default mass may be positive. Barrier recovery and obligation recovery are separate inputs. |

`default_probability` uses the pricing measure for GBM and jump diffusion.
For `default_probability_with_drift` supply a physical total return and,
for jumps, construct the model with the physical jump law. Neither the
model probability nor the standardized distance is an empirical EDF.
`kmv_default_point` is an explicit debt convention a caller can select.

An active jump specification requires a finite omitted probability budget
in `(0, 0.5)` and a term limit in `1..=1_000_000`. The mixture retains
the smaller tail without rescaling captured weights. The mass bound covers
absolute truncation error for unit bounded payoffs. Derived spreads and
relative errors have separate numerical risks.

### Calibration, spreads and export

- `from_equity` solves for terminal GBM assets and volatility against the
  caller's barrier. `from_target_pd` infers a barrier on the requested
  measure. Both take explicit controls and return diagnostics with the model.
- `implied_spread` assumes externally supplied recovery at maturity.
  `debt_spread` values terminal debt with recovery from firm assets.
- `cds_proxy_spread` uses a time grid with explicit interval count, survival
  basis, ACT/365F elapsed time and ACT/360 premium accrual.
  `from_cds_proxy_spread` requires an explicit volatility bracket and
  repricing tolerance in basis points. Multiple local roots are possible.
- `to_hazard_curve` validates survival at the supplied knots on the requested
  clock. Select terminal marginals as a proxy, unconditional survival, or
  CreditGrades survival conditional on being alive at the origin.
- `merton_report` preserves horizon order, records the probability basis and
  applicable diagnostics, and leaves an unavailable series empty with the
  failed horizon and reason. Failure of the required PD series aborts the request.

### Asset paths

`simulate_paths` requires physical path and step counts, positive elapsed
years, PCG seed and stream, and an explicit antithetic choice. Paired runs
need complete adjacent pairs. The simulation draws diffusion normals,
then active jump counts and one aggregate jump normal when needed. Partners
use opposite normals and reflected count uniforms. Stored knots and run
controls support replay. These paths carry no barrier monitoring or payout.
CreditGrades has no asset path simulation.

## Dynamic recovery (`dynamic_recovery.rs`)

Recovery declines as PIK accrual inflates the outstanding notional.

| `DynamicRecoveryModel` | `recovery_at_notional(N)` |
|-----------------|---------------------------|
| `Constant` | `R₀` |
| `InverseLinear` | `R₀ · (N₀ / N)` |
| `InversePower { exponent }` | `R₀ · (N₀ / N)^α` |
| `FlooredInverse { floor }` | `max(floor, R₀ · (N₀ / N))` |
| `LinearDecline { sensitivity, floor }` | `max(floor, R₀ · (1 − β·(N/N₀ − 1)))` |

`constant` omits the reference balance. All other laws require a positive
reference. A zero outstanding balance yields zero recovery. A positive
balance up to the reference receives base recovery. Above it the chosen
decline and explicit floor apply. Invalid balances and unrepresentable
positive fractions fail.

### Exposure and LGD

Exposure uses drawn balance, undrawn amount and an explicit conversion
factor. Workout recovery discounts signed net collateral proceeds before
bounding the final recovered fraction. Each collateral item needs its own
identifier. Downturn scenarios require caller-supplied adjustments.
Seniority scenarios are illustrative, versioned inputs. Beta recovery
restores its shape parameters from validated mean and deviation, and sampling
requires both PCG seed and stream.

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

`cir_diffusion_coefficient` matches local fractional spread volatility
to the square-root diffusion at the supplied annual decimal spread,
`σ_CIR = σ_fractional √s_ref`. Both inputs must be finite and nonnegative.
The revolver computes forward average hazard from its source curve integral
over the requested interval. Prior accumulated intensity drops out, even
when survival from the curve origin has rounded to zero. Converting this
hazard to a reference spread uses the caller's recovery assumption.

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
    AssetDynamics, DynamicRecoverySpec, EndogenousHazardSpec, MertonBarrierType,
    MertonModel, SurvivalBasis,
};

let model = MertonModel::new(
    100.0, 0.20, 80.0, 0.05, 0.0, MertonBarrierType::Terminal,
    AssetDynamics::GeometricBrownian,
)?;
let pd = model.default_probability(1.0)?;
let distance = model.distance_to_default(1.0)?;
let proxy = model.cds_proxy_spread(5.0, 0.4, 20, SurvivalBasis::TerminalProxy)?;
let paths = model.simulate_paths(100, 12, 1.0, 42, 7, true)?;
let recovery = DynamicRecoverySpec::floored_inverse(0.40, 100.0, 0.15)?;
let fraction = recovery.recovery_at_notional(130.0)?;
let hazard = EndogenousHazardSpec::power_law(0.05, 0.60, 2.0)?;
let intensity = hazard.hazard_at_leverage(0.75)?;
# Ok::<(), finstack_quant_core::Error>(())
```

## Conventions

- Rates, hazards, recoveries and volatilities use decimal units.
  `CdsProxyFit` quotes and residuals use basis points.
- Horizons and maturities are year fractions.
- `MertonModel`, `AssetDynamics`, `MertonBarrierType`, `DynamicRecoverySpec`,
  `EndogenousHazardSpec`, `CreditState`, and `ToggleExerciseModel` all derive
  `Serialize`/`Deserialize`/`JsonSchema`, so a whole `MertonMcConfig`
  round-trips through the wire format. `MertonModel`, `DynamicRecoverySpec`
  and `EndogenousHazardSpec` deserialize through their validating
  constructors, so JSON cannot build a spec the constructors reject.
- Fallible constructors return `finstack_quant_core::Result<Self>` with
  `InputError` variants or `Error::Validation`.
- Recovery lies in `[0, base_recovery]`. Out-of-range hazards fail.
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
| `SimulatedPaths` | yes | no |

`SimulatedPaths` is a plain path container: `times()`, `asset_values()`,
`num_paths()`, `num_steps()`, `get()`, `path()`, `to_nested()`.

Bound specification factories include `DynamicRecoverySpec` (`constant`,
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
