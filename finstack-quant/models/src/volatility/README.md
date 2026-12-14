# models::volatility

Product-independent volatility evaluation, fitting, convention conversion,
arbitrage checks, and model parameterizations. The module owns SABR, SVI,
Heston, rough Heston, Dupire local volatility,
and concrete evaluation of the data-only volatility artifacts stored by core.
Black and Bachelier pricing formulas and implied-volatility inversion live in [`models::closed_form`](../closed_form/).

## Position in the stack

Depends on neutral core math and market-data artifacts. It does not resolve
artifacts from `MarketContext`; valuations owns lookup and override precedence,
then supplies a concrete `VolSource` to pricing code.

Consumed by [`models::closed_form`](../closed_form/) and
[`models::trees`](../trees/), by
`calibration::hull_white`, by
`calibration::targets::vol` (`SabrCalibrator::calibrate`, the
SABR slice fitter used by calibration's volatility surface step), and by the rates/FX/vol
instrument pricers — `rates/{swaption, cap_floor, cms_option, cms_swap}`,
the asset-owned futures-option instruments, `fx/fx_digital_option`,
`exotics/range_accrual` — which reach for `volatility::sabr::SabrParameters` /
`volatility::VolatilityConvention` here and for `closed_form::{d1_d2, d1_d2_black76,
bachelier_price}`.

## Layout

| File | Contents |
|------|----------|
| [`mod.rs`](mod.rs) | Facade: flat re-exports of the private children below, plus the public submodules |
| [`source.rs`](source.rs) | `VolSource` plus surface and cube evaluation/materialization (private, re-exported flat) |
| [`fx.rs`](fx.rs) | FX delta quotes: `get_fx_delta_vol`, `materialize_fx_delta_surface`, checked delta/strike conversion (private, re-exported flat) |
| [`convert.rs`](convert.rs) | `VolatilityConvention` and `convert_atm_volatility` (private, re-exported flat) |
| [`dupire.rs`](dupire.rs) | Crate-private Dupire kernel shared by `local_vol` and the arbitrage density check |
| [`sabr/`](sabr/) | `volatility::sabr::{SabrParameters, SabrCalibrator, SabrSmile, ...}`; children private |
| [`arbitrage/`](arbitrage/) | `volatility::arbitrage::{check_surface, ArbitrageCheckConfig, ArbitrageReport, ...}`; children private |
| [`heston.rs`](heston.rs), [`rough_heston.rs`](rough_heston.rs), [`local_vol.rs`](local_vol.rs), [`svi.rs`](svi.rs), [`variance_replication.rs`](variance_replication.rs) | Public submodules: stochastic/local volatility engines, fitting and variance replication |

Every item has exactly one public path: items of a private child are reached
through `volatility::`, items of a public submodule only through that submodule
(SABR is `volatility::sabr::SabrParameters`, never `volatility::SabrParameters`).
`norm_cdf` / `norm_pdf` live in `finstack_quant_core::math`.

## Black-Scholes helpers (`closed_form::d1_d2*`, in [`closed_form/black.rs`](../closed_form/black.rs))

Both functions are `#[inline]` — they sit inside Greeks and calibration
loops.

| Function | Formula | Argument order |
|----------|---------|----------------|
| `d1_d2` | `d₁ = [ln(S/K) + (r - q + σ²/2)T] / (σ√T)`, `d₂ = d₁ - σ√T` | `(spot, strike, r, sigma, t, q)` |
| `d1_d2_black76` | `d₁ = [ln(F/K) + σ²T/2] / (σ√T)`, `d₂ = d₁ - σ√T` | `(forward, strike, sigma, t)` |

`d1_d2` returns a checked pair for strictly positive spot, strike, volatility
and time. Pass finite rates as continuously compounded decimals. Handle
expiry and deterministic exercise in the payoff before requesting the pair.

Degenerate inputs (`t <= 0` or `σ <= 0`) return the limiting values:

| Moneyness | `d₁`, `d₂` | `N(d₁)` | Reading |
|-----------|-----------|---------|---------|
| ITM (S > K) | `+∞` | 1.0 | Delta = 1 |
| OTM (S < K) | `−∞` | 0.0 | Delta = 0 |
| ATM (S = K) | 0.0 | 0.5 | Mathematical limit as `t → 0` |

References: Black & Scholes (1973); Black (1976).

## Bachelier / normal model

Use `closed_form::bachelier_price(forward, strike, normal_vol, expiry, option_type)`
for the undiscounted unit premium. Negative forwards and strikes are valid.
Normal volatility is annualized in absolute rate or price units. Zero expiry
or volatility returns the intrinsic payoff.

```text
Call = (F − K)·N(d) + σ√T·n(d)
Put  = (K − F)·N(−d) + σ√T·n(d)
d = (F − K) / (σ√T)
```

A swaption pricer multiplies the unit premium by its discounted accrual
annuity and notional. A caplet pricer uses its own discounted accrual factor.
For implied volatility, divide the market premium by the same scale before
calling `closed_form::implied_vol` with `OptionModel::Bachelier` and explicit
`IvControls`.

## SABR (`sabr/`)

```text
dF = σ F^β dW₁
dσ = ν σ dW₂
⟨dW₁, dW₂⟩ = ρ dt
```

| Parameter | Role | Range |
|-----------|------|-------|
| α (`alpha`) | Initial volatility level | > 0 |
| β (`beta`) | CEV backbone exponent | `[0, 1]`; 0 = normal, 1 = lognormal |
| ν (`nu`) | Vol-of-vol / wing curvature | ≥ 0, typically 0.1-0.5 |
| ρ (`rho`) | Skew | `(-1, 1)`; equities ≈ −0.2, rates ≈ 0 |
| `shift` | `Option<f64>` displacement for negative rates | Finite signed amount in forward units |

### Volatility quoting convention

Pass a `VolQuoteType` when evaluating SABR, constructing a smile or calibrating
to market quotes. `Normal` expresses annualized Bachelier volatility in the
forward's units, and the Black variants express annualized relative volatility
as a decimal. `BlackLognormal` requires absent displacement.
`ShiftedBlackLognormal` requires a stored displacement. The CEV exponent β
sets the backbone for each quote type.

### `SabrParameters` (construction, [`sabr/parameters.rs`](sabr/parameters.rs))

| Constructor | β | Notes |
|-------------|---|-------|
| `new(α, β, ν, ρ)` | free | Validated, `-> Result<Self>` |
| `new_with_shift(α, β, ν, ρ, shift)` | free | Shifted variant |
| `rates_standard(α, ν, ρ)` | 0.5 | Mixed |
| `normal(α, ν, ρ)` / `lognormal(α, ν, ρ)` | 0 / 1 | Endpoint backbones |
| `shifted_normal(...)` / `shifted_lognormal(...)` | 0 / 1 | With displacement |
| `equity_default()` / `rates_default()` | 1 / 0.5 | `const fn` presets, infallible |

Accessors: `shift()`, `is_shifted()`, `validate()`.

### `SabrParameters` (Hagan expansion, [`sabr/expansion.rs`](sabr/expansion.rs))

Hagan et al. (2002) expansion **with the Obloj (2008) correction applied** to
the z/χ(z) ratio: geometric-mean moneyness replaces the difference-of-powers
form, cutting the error from O(ε²) to O(ε³) for intermediate β.

Residual accuracy limits after the correction. No error size is published
because no reproducible benchmark (revision, command, inputs, comparator, error
units) defines one:

- `T > 10Y`: material residual error remains.
- `ν > 1.0`: extreme vol-of-vol.
- Strikes 3+ standard deviations from ATM.

The expansion uses the supplied β without rounding near either endpoint.
Near ATM the χ(z) ratio blends between a Taylor series and the exact form via a
Hermite smoothstep, which keeps Greeks continuous. `implied_vol`
validates inputs up front (positive expiry, positive effective forward and
strike after any shift except for Normal quotes with β = 0) and returns `Result<f64>`. `implied_vol_lognormal` and
`implied_vol_normal` evaluate one convention explicitly.

### `SabrCalibrator`

Levenberg-Marquardt on normalized vega-weighted squared relative quote errors over
(α, ν, ρ), with β fixed by the caller.

| Method | Notes |
|--------|-------|
| `new()` | tolerance 1e-4, max 2000 iterations |
| `high_precision()` | tolerance 1e-8, max 200 iterations (Bloomberg VCUB territory) |
| `with_tolerance` / `with_max_iterations` | Fluent overrides |
| `with_shift(Option<f64>)` | A signed displacement in forward units. Black requires `None`, shifted Black requires `Some(s)` including explicit zero, and Normal accepts either |
| `with_atm_pinning(bool)` | Solves α numerically for an exact ATM match, then fits ν and ρ only |
| `calibrate(F, &strikes, &vols, T, β, quote_type)` | LM under the configured shift/pinning settings, returning `SabrCalibrationOutcome` with parameters and solver statistics |

The solve uses log(alpha), ensuring positive alpha without a quote-scale-dependent
upper or lower bound. Nu is bounded to [0.001, 2.0] and rho to [-0.99, 0.99].
The configured tolerance limits the maximum relative error of each final volatility
quote, independently of numerical solver convergence. The outcome reports signed
errors in the original quote units and the maximum relative quote error. A fit
outside this budget fails, including stalled and iteration-limited solves.

### `SabrSmile`

`SabrSmile::new(params, forward, time_to_expiry, quote_type)`.

| Method | Notes |
|--------|-------|
| `atm_vol()` | `-> Result<f64>` |
| `implied_vol(strike)` | `-> Result<f64>`; one strike |
| `generate_smile(&strikes)` | `-> Result<Vec<f64>>` |
| `strike_from_atm_delta(delta, is_call, delta_rel_tol)` | Premium-unadjusted absolute forward delta at the ATM quote, with relative tolerance on the smaller tail |
| `validate_no_arbitrage(&strikes, price_abs_tol)` | `-> Result<ArbitrageReport>` |
| `repair_arbitrage(&strikes, price_abs_tol, max_abs_reduction)` | Down-only convex premium repair |

`ArbitrageReport` carries a verdict, probe coverage, violations and counts by
type. Smile price checks use an absolute tolerance in unit-forward premium.
Smile tables use signed `strike_offset` (K−F) for Normal and `log_moneyness`
for Black, including any displacement.

## Stored quotes and sampled diagnostics

A shifted Black grid can interpolate only when the contributing rows share
one displacement. Exact knots remain valid. Clamping moves a coordinate to a
grid edge and propagates any error on the active rows.

Select at least one check in `arbitrage::check_surface`. Supply
`total_variance_abs_tol` to compare both rows’ knots on common forward-moneyness
support or `price_abs_tol` for call spreads in unit premium. Empty or point-only
calendar overlap leaves coverage incomplete. `check_butterfly` samples interior
density. `check_local_vol_density` checks positive Dupire density and nonnegative
time slope independently on observed support. Each requires one positive forward
per expiry. A `max_volatility` cap in the surface’s native annual units can run alone.

For pointwise extraction, choose `ImpliedWingPolicy::Strict` to require observed
support or `Flat` to extend the boundary implied volatility. Interior slopes
use the local quadratic through three expiries at fixed forward moneyness.
Use `LocalVolSurface::calibrate` for simulation.

## Model ownership

| Model | Home |
|-------|------|
| Heston parameters and characteristic function | `models::volatility::heston` |
| Heston Fourier *pricing* | [`models::closed_form::heston_price`](../closed_form/heston/) |
| Dupire local volatility (`LocalVolSurface::from_implied_vol(surface, forwards, finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat)`, one forward per expiry) | `models::volatility::local_vol` |
| SVI surface | `models::volatility::svi` |
| Rough Heston | `models::volatility::rough_heston` |
| SABR parameters, smile, and calibration | `models::volatility::sabr` |
| Black-76 / Bachelier pricing, vega and `d1`/`d2` | `models::closed_form` |
| ATM conversion with explicit absolute and relative premium tolerances | `models::volatility::convert_atm_volatility` |
| Bounded implied volatility inversion | `models::closed_form::implied_vol` |

## Model selection

| Model | Strength | Limitation | Use for |
|-------|----------|------------|---------|
| Black-Scholes / Black-76 | Closed form, exact Greeks | No smile | Vanillas, quick marks |
| Bachelier | Handles negative rates natively | No smile | Negative-rate swaptions and caps |
| SABR | Market-standard smile fit, fast to evaluate | Expansion degrades past ~10Y and for ν > 1 | Rates and FX smile interpolation |
| Heston (core + `closed_form::heston_price`) | Rich smile dynamics, semi-analytical | Five parameters to calibrate | Equity exotics, surface fitting |
| Local volatility (core) | Exact fit to the market surface | Unrealistic forward smile dynamics | Barrier pricing, local hedging |

## Example

```rust
use finstack_quant_models::types::OptionType;
use finstack_quant_core::math::norm_cdf;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_models::closed_form::{bachelier_price, d1_d2, d1_d2_black76};
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};
use finstack_quant_models::volatility::VolatilityConvention;

// Black-Scholes delta: note the (spot, strike, r, sigma, t, q) order.
let (d1, _d2) = d1_d2(100.0, 105.0, 0.05, 0.20, 0.5, 0.02).expect("regular spot option");
let call_delta = (-0.02_f64 * 0.5).exp() * norm_cdf(d1).expect("finite standardized moneyness");

// Black-76 for a forward-quoted swaption leg.
let (d1_76, d2_76) = d1_d2_black76(0.05, 0.045, 0.20, 2.0);

// Bachelier with a negative forward and strike.
let receiver = 9.5 * bachelier_price(-0.002, -0.003, 0.0050, 1.0, OptionType::Put)?;
assert!(receiver >= 0.0);

// SABR: build a rates smile at beta = 0.5 and read one vol off it.
let params = SabrParameters::rates_standard(0.02, 0.30, -0.10)?;
let quote_type = VolQuoteType::BlackLognormal;
assert_eq!(params.quote_convention(quote_type)?, VolatilityConvention::Lognormal);
let vol = params.implied_vol(0.03, 0.035, 1.0, quote_type)?;

// Calibrate to a market smile, then check the fit for butterfly arbitrage.
let strikes = [0.01, 0.02, 0.03, 0.04, 0.05];
let market_vols = SabrSmile::new(params, 0.03, 1.0, quote_type).generate_smile(&strikes)?;
let fitted = SabrCalibrator::high_precision()
    .calibrate(0.03, &strikes, &market_vols, 1.0, 0.5, quote_type)?;

let smile = SabrSmile::new(fitted.parameters, 0.03, 1.0, quote_type);
let vols = smile.generate_smile(&strikes)?;
let report = smile.validate_no_arbitrage(&strikes, 1e-8)?;
if !report.passed {
    let _repaired = smile.repair_arbitrage(&strikes, 1e-8, 0.01)?;
}
# Ok::<(), finstack_quant_core::Error>(())
```

## Conventions

- Black volatilities and rates are decimals (`0.20` = 20%). Normal volatilities
  are annualized in absolute forward units, including `bachelier_price`'s `normal_vol`.
- Time is a year fraction; the day-count basis is the caller's choice.
- Everything here is `f64` analytics, not `Money` — see
  [INVARIANTS.md](../../../../INVARIANTS.md) §1.
- `SabrParameters` derives serde and JSON schema traits with unknown-field
  rejection, per [docs/SERDE_STABILITY.md](../../../../docs/SERDE_STABILITY.md).
  Smile arbitrage validation returns the shared volatility `ArbitrageReport`.
  `SabrCalibrator` and `SabrSmile` are runtime types with no serde.
- Fallible constructors return `finstack_quant_core::Result<Self>` with
  `Error::Validation` messages that quote the offending value.

## Binding exposure

The SABR classes keep their Rust names on both hosts:

**Python** — `finstack_quant.models.volatility`: `SabrParameters`,
`SabrSmile`, `SabrCalibrator`. `SabrCalibrator` exposes `calibrate`, taking
`(forward, strikes, market_vols, t, beta, quote_type)` with an explicit market quote convention, plus
`high_precision()`, `with_tolerance()`, `with_shift(None | float)`
and `with_atm_pinning(bool)`.

**WASM** — `models.volatility` namespace: `SabrParameters`, `SabrSmile`,
`SabrCalibrator`.

Use `finstack_quant.models.bachelier_price` in Python and
`models.bachelierPrice` in WASM for the unit premium.

## Verification

```bash
# Tests matching this module (never `cargo test` directly).
mise run rust-test-filter -- finstack-quant-models volatility

# One area at a time.
mise run rust-test-filter -- finstack-quant-models volatility::sabr

mise run rust-test
mise run rust-lint

# Criterion: the `sabr_slice` bench drives `SabrCalibrator` through the
# calibration API (`sabr_slice_calibration`).
mise run rust-bench
```

The SABR tests are [`sabr/tests.rs`](sabr/tests.rs) plus `#[cfg(test)]`
blocks in [`sabr/parameters.rs`](sabr/parameters.rs). They cover parameter validation,
SABR ATM vol recovery, smile monotonicity, calibration round-trips, shifted
SABR on negative rates, arbitrage detection and repair, χ(z) series/exact
blending continuity, extreme ρ, the β ∈ {0, 0.5, 1} branches.

The [option contract tests](../../tests/models/option_contract.rs) check a normal
tail premium, explicit implied volatility bounds and ATM quote conversion.

## Adding a model

1. New file (or directory) under `volatility/`, declared in [`mod.rs`](mod.rs)
   with explicit re-exports.
2. Parameters struct deriving `Serialize, Deserialize, schemars::JsonSchema`,
   validated in a fallible `new()` returning
   `finstack_quant_core::Result<Self>`.
3. Model struct exposing `implied_vol()` and/or `price_*()`. Mark hot
   entry points `#[inline]` and `#[must_use]`.
4. If the model's vol output convention is β- or regime-dependent, expose a tag
   type the way `SabrParameters::quote_convention` does — an untagged vol is a unit bug waiting to
   happen.
5. Keep observed surface/cube data and structural validation in core; keep all
   evaluation, fitting, extrapolation, and pricing behavior in models.
6. Tests: parameter validation, known analytical limits (convergence to
   Black-Scholes), literature reference values, and ATM / deep-OTM / zero-vol /
   zero-time edge cases.
7. Cite the source in the module doc with author, year, journal, and a
   `docs/REFERENCES.md#anchor` where one exists.

## References

- Bachelier, L. (1900). "Théorie de la spéculation." *Annales Scientifiques de
  l'École Normale Supérieure*, 17, 21-86.
- Black, F. & Scholes, M. (1973). "The Pricing of Options and Corporate
  Liabilities." *Journal of Political Economy*, 81(3), 637-654.
- Black, F. (1976). "The Pricing of Commodity Contracts." *Journal of Financial
  Economics*, 3(1-2), 167-179.
- Hagan, P. S., Kumar, D., Lesniewski, A. S. & Woodward, D. E. (2002).
  "Managing Smile Risk." *Wilmott Magazine*, Sep, 84-108.
- Obloj, J. (2008). "Fine-tune your smile: Correction to Hagan et al."
  arXiv:0708.0998v2. (Applied.)
- Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic
  Volatility with Applications to Bond and Currency Options." *Review of
  Financial Studies*, 6(2), 327-343.
- Dupire, B. (1994). "Pricing with a Smile." *Risk Magazine*, 7(1), 18-20.

Full bibliography with stable anchors: [docs/REFERENCES.md](../../../../docs/REFERENCES.md).
