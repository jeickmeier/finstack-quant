# CDS Option

European payer/receiver options (credit swaptions) on a single-name CDS or a
CDS index use the registered `ModelKey::CdsSpreadQuadrature` model.
The wire name is `cds_spread_quadrature`.

The instrument's `spread_model` selects how each simulated spread maps
to exercise cash. With the field omitted, non-knockout indices use
[`cdx_market`](#cdx-market-conventions). Single names and knockout
contracts use [`dated`](#dated-pricing). Set `"spread_model": "dated"`
on a non-knockout index to value the full dated CDS at every spread.
Both modes calculate all annuities internally.

Strikes are quoted either on the forward spread (single-name, CDX IG, iTraxx) or
on a clean index price (the CDX HY convention), with explicit control over
settlement, protection-start convention, knockout, index factors, realized index
loss and the underlying CDS coupon.

## Public surface

Import path:
`finstack_quant_valuations::instruments::credit_derivatives::cds_option`
(`CdsOption` is also re-exported at `finstack_quant_valuations::instruments`).

| Item | Purpose |
|------|---------|
| `CdsOption` | The instrument. Construct via `CdsOption::builder()` or `CdsOption::example()`. |
| `CdsOptionStrike` | `Spread(Decimal)` or `CleanPricePct(Decimal)`. |
| `CdsOptionSpreadModel` | `Dated` or `CdxMarket`. Only non-knockout indices admit `CdxMarket`. |
| `ProtectionStartConvention` | `Spot` (default) or `Forward`. |

Use `CdsOption::effective_spread_model()` to inspect the resolved convention.
Call `implied_vol(curves, as_of, target_price, premium_tolerance, initial_guess)` for volatility
inversion. Both premium inputs are Money in the notional currency. The total
premium must be nonnegative and the absolute tolerance strictly positive.
Expiry and flat payoffs do not identify a volatility. Use
`Instrument::price_with_metrics` for the Greeks.

## Strike and settlement conventions

- `Spread` uses a decimal annual rate. For example, `{"spread":"0.0325"}`
  means 325 bp. The running coupon is in basis points.
- `CleanPricePct` uses clean index price points. For example,
  `{"clean_price_pct":"107.0"}` means 107% of par. This convention requires a
  non-knockout index.
- Both index strike types require the original `strike_index_factor` and
  the running coupon. The current `index_factor` scales the surviving CDS.
  Confirmed unpaid losses belong to the original notional. A fully depleted
  non-knockout index has no forward diffusion. Only the positive part of
  the signed confirmed loss less strike cash remains, discounted at the
  model's exercise payment date.

### Model conversion of a spread strike

For each new valuation the model constructs the actual post-expiry CDS
periods and fits a flat nonnegative intensity that makes clean protection
equal to strike times clean annuity. The two legs share the discount
curve, recovery, settlement delay, accrued rebate and coupon dates. The
strike annuity is a calculation result. Callers supply only the trade
terms and the market. The live credit curve continues to determine the
forward, independently of this strike conversion.

For a spread strike `K`, decimal coupon `c` and original factor `f₀`, the
buyer pays clean cash `G = f₀ (K − c) A(K)` per original notional. A par
strike has zero clean payment. A price strike instead fixes
`G = f₀ (1 − price/100)`. Each risk calculation holds this payment fixed
across shocks. The dated convention fixes settlement cash and the CDX
market convention fixes expiry cash. Rates move the present value of
each through the corresponding discount factor.

### Dated pricing

The delivered contract covers the day after expiry close through the
unadjusted maturity inclusive. It includes scheduled coupons and rebates
earned premium through expiry. Protection and accrued premium on default
follow the underlying convention's settlement lag (three business days
for the USD index contracts). The clean protection `P` and annuity `A`
are in settlement units conditional on survival. The surviving clean
value is `F = P − c A`.

At every lognormal spread `s` in the integration, the model prices the
same dated CDS as in the strike conversion. It solves for a flat ACT/365F
intensity that gives `P(s) = s A(s)`. The clean exercise value is
`W(s) = P(s) − c A(s) = (s − c) A(s)`. At zero spread the model uses
zero intensity and the discounted clean coupon annuity. At `s = K`, the
base-market value equals the clean spread-strike payment per unit of
strike notional. Both spread and price strikes use this state valuation.

The model fits the mean spread so that the expected mark matches
`F` on a survival branch, or `Q F + g (1 − Q)` for a non-knockout index,
where `Q` is survival to expiry and `g` is loss given default. The latter
incorporates expected front-end loss once. The index payer receives the
positive part of `f W − G + L`, where `f` is the surviving factor and `L`
is confirmed unpaid loss. The receiver gets the positive part of
`G − L − f W`. The single-name non-knockout payer receives front-end
protection separately on pre-expiry default.

### CDX market conventions

The default for non-knockout indices uses conventions inferred from
CDX option quotes and matched payer and receiver pairs.
Bloomberg DOCS 2055833, sections 2.2–2.5, describes the mean fit,
payoff and upward shocks. The benchmark rate basis and treatment of
credit quotes during a rate shift remain unverified. The
[methodology record](../../../../../docs/decisions/financial/models-and-valuations-credit/15-cds-option-quadrature.md#cdx-market-conventions)
details the cash flows and assumptions.

For conventional index spreads use the calibration quote type
`cds_quoted_spread` with the same fields as `cds_par_spread` and the
index's running `coupon_bp`. Both `spread_bp` and `coupon_bp` are in
basis points. Calibration fits a flat intensity separately
at each maturity, converts the quote to clean upfront cash at that
coupon, then fits the term curve to those cash amounts. Use
`cds_par_spread` for actual par quotes. For price-quoted CDX use
`cds_upfront` with clean upfront fraction `(100 − price)/100` and set
`plan.settings.hazard_curve.index_settlement = true`. A
`cds_quoted_spread` selects this settlement convention automatically.
Pricing consumes the fitted curve.
For the USD benchmark replay, `USD-ISDA-OIS` selects annual ACT/360
swaps with T+2 effective dates and no additional payment lag. Discount
curve conventions are selected separately from `spread_model`.

The delivered forward and spread-strike payment still use dated CDS
legs. Protection pays at default, including defaults through expiry.
The market schedule adds half a day to ACT/360 accrued premium on
default only. Scheduled coupons and the clean rebate retain their
actual accrual days. Convert a fitted spread payment from settlement
to expiry by multiplying by `D(Z)/D(E)` at the base curve. Clean price
strikes directly specify expiry cash. The mean fit includes expected
front-end losses once. Confirmed unpaid losses enter the payoff at
expiry, as in [Bloomberg CDSO (2018), equation 2.8](../../../../../docs/REFERENCES.md#bloomberg-cdso).

The random state uses a discounted continuous premium approximation.
Let `E`, `M` and `Z` be expiry, maturity and exercise settlement, and
`D(t)` the discount factor from valuation to `t`. For decimal spread
`s`, coupon `c` and loss given default `g`, define
`H = days(E,M)/360`, `x = log(D(E)/D(M)) + s H/g` and
`φ(x) = (1 − exp(−x))/x`, with `φ(0) = 1`. The settlement value per
surviving notional is `W(s) = (s − c) H D(E)/D(Z) φ(x)`.
Fit the lognormal mean so that the discounted expected value matches
the dated forward including expected front-end losses. The diffusion
clock is ACT/360, compared with ACT/365F in the dated model.

### Integration

Both the mean and payoff use adaptive 16-point Gauss–Legendre quadrature
on the standard normal interval [−8, 8]. The payoff integral splits at
detected exercise crossings inside this interval. The omitted
probability is below 1.25e−15, so a zero on the retained interval can
still omit a small tail payoff. At zero variance the engine uses the
dated cash target directly. A failed par conversion or mean fit returns
a valuation error.

## Settlement

Cash- and physical-settled European options carry the same cash-equivalent model
NPV before expiry and route through the same quadrature. The clean payoff
excludes accrued, because the same underlying accrued appears on both sides
before exercise and cancels; a physical exercise cashflow at settlement is dirty
and includes accrued at exercise settlement.

At expiry and later, provide a confirmed `CdsOptionOutcome`. An expired
unexercised option, a settled claim and a transferred delivery have zero
remaining value. Unpaid signed holder cash is discounted to its exercise
payment date, including the full amount on that date. An overdue unresolved
claim is an error. Physical delivery before transfer carries the delivered
CDS or index and any distinct exercise cash. The delivered product must
exclude an upfront already reported as exercise cash. Earlier confirmed
single-name defaults use `KnockedOut` or `DefaultCash` as applicable.
Partial exercise is outside the European contract.

## Volatility

The quadrature consumes a **lognormal forward-spread model volatility** for both
strike conventions. Resolution is strict, with no clamped fallback:

1. An instrument implied-vol override has highest precedence and needs no
   surface.
2. Otherwise the `VolSurface` under `vol_surface_id` is evaluated with
   `models::volatility::get_surface_vol(t_expiry, native_strike_coordinate)` — the decimal spread
   (`0.0325`) for spread strikes, the percentage clean price (`107.0`) for price
   strikes. Expiry or strike extrapolation is an error.
3. The surface must carry `VolSurfaceAxis::Strike` and
   `VolQuoteType::BlackLognormal`. Stored values are model **spread** vols even
   on a price-quoted strike axis; provider premiums or provider-specific "price
   vols" must be inverted to model vol before a surface is materialized.

## Usage

```rust
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption;
use finstack_quant_valuations::instruments::Instrument;
use time::macros::date;

let option = CdsOption::example()?;
let as_of = date!(2024 - 01 - 05);
let pv = option.value(&market, as_of)?;
```

Building one explicitly:

```rust
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionStrike,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use rust_decimal::Decimal;
use time::macros::date;

// Payer (call on spread) struck at 100 bp.
let option = CdsOption::builder()
    .id(InstrumentId::new("CDSOPT-CALL-CORP-5Y"))
    .strike(CdsOptionStrike::Spread(Decimal::new(1, 2)))
    .option_type(OptionType::Call)
    .expiry(date!(2025 - 06 - 20))
    .underlying_maturity(date!(2030 - 06 - 20))
    .notional(Money::new(10_000_000.0, Currency::USD)?)
    .settlement(SettlementType::Cash)
    .recovery_rate(0.40)
    .discount_curve_id(CurveId::new("USD-OIS"))
    .credit_curve_id(CurveId::new("CORP-HAZARD"))
    .vol_surface_id(CurveId::new("CDSOPT-VOL"))
    .build()?;
```

## Metrics

| Metric | `dated` | `cdx_market` |
|---|---|---|
| `Delta` | Option PV change divided by clean delivered forward PV change under identical central quote shocks. | Derivative of option PV with respect to loss-adjusted forward PV. |
| `Gamma` | Unavailable for dated conversion. Use `SpreadGamma` for par-quote curvature. | Change in delta across ±5 bp moves of the quoted spot index spread. |
| `SpreadGamma` | Central PV curvature under parallel par-quote shocks in currency per decimal spread squared. | Same parallel par-quote experiment under CDX conversion. |
| `Vega` | Currency per 0.01 of annual spread volatility, central within [0, 5] and one-sided at the boundary. | Currency change for a +0.01 volatility move, using the backward difference at the upper boundary. |
| `Theta` | One fewer ACT/365F day of diffusion with a refitted mean. | Shorten diffusion by 1/365.25 model years and unwind the expiry discount over the same fraction. |
| `Cs01` | Central currency change per bp of credit quotes. | Currency change for a +1 bp shift in equivalent par spreads. |
| `Dv01` | Central currency change per bp of rates with credit quotes held fixed. | Currency change for a +1 bp benchmark shift at fixed equivalent par spreads. |
| `ParSpread` | Clean surviving forward in bp, `10,000 P/A`. | Forward in bp including expected front-end and confirmed unpaid losses. |
| `JumpToDefault` | Single name: `−PV` for a knockout option or a receiver; `(1 − R) N` discounted from exercise settlement, less PV, for a non-knockout payer. Index: reprice with one name defaulted (factor `−1/N`, confirmed loss `+(1 − R)/N`, `N = num_constituents`, required) less PV. | Same index state change under the CDX state. |

The table gives the default bumps. A replayable credit calibration is
required for CS01 and spread gamma in both modes and for delta in dated mode.
For CDX parallel DV01, divide the upward change by the configured
step in bp. Shift the calibration quotes on a fitted rate curve or
the rates directly on a curve without a calibration recipe.
Key-rate sensitivities retain central differences.
Rate and recovery shocks rebuild the affected legs while preserving
the base exercise payment. Volatility inversion and
vega refit the mean for each trial volatility. Inversion expands the
volatility bracket from zero within [0, 5]. With a rebate and some
discount curves, extreme spreads can have no par solution. A bracket
around the target avoids evaluating unrelated extreme states.
The Python and WASM typed builders and JSON pricing APIs use the same
Rust model. A vendor volatility requires qualification under this spread
law. Inversion of a benchmark premium cannot independently verify that
same premium.

## Verification

```bash
# Dated CDS legs, spread conversion and mean calibration
mise run rust-test-filter -- finstack-quant-valuations-credit cds_option --lib

# CDS-option pricing, Greeks, implied vol, moneyness, knockout and golden regressions
mise run rust-test-filter -- finstack-quant-valuations cds_option --integration valuations

# Whole workspace (never `cargo test` — it runs doctests)
mise run rust-test

# Lints
mise run rust-lint
```

Golden data and screenshots live in
[`goldens/data/pricing/bloomberg/cds_option/`](../../../../../goldens/data/pricing/bloomberg/cds_option/);
the regression suite is
[`tests/instruments/cds_option/`](../../../tests/instruments/cds_option/),
including `test_bloomberg_cdsw_parity.rs`, `test_cdx_hy_price_strike.rs` and
`test_cdx_ig_46_cdso_regressions.rs`.

## References

- Richard White, *Forward CDS, Indices and Options*, sections 6.7.1 and 7 —
  [spread quadrature and annuity conversion](../../../../../docs/REFERENCES.md#white-cds-options)
- Bloomberg L.P. Quantitative Analytics, *Pricing Credit Index Options*,
  DOCS 2055833 —
  [`docs/REFERENCES.md#bloomberg-cdso`](../../../../../docs/REFERENCES.md#bloomberg-cdso)
- Bloomberg L.P. Quantitative Analytics, *The Bloomberg CDS Model*,
  DOCS 2057273 —
  [`docs/REFERENCES.md#bloomberg-cds-model`](../../../../../docs/REFERENCES.md#bloomberg-cds-model)
- S&P Dow Jones Indices, *CDS Indices Primer* — clean-price strike factor/loss
  adjustment (the `107.0 → 107.9874` fixture) —
  [`docs/REFERENCES.md#sp-cds-indices-primer`](../../../../../docs/REFERENCES.md#sp-cds-indices-primer)
- O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit Derivatives*,
  ch. 11 —
  [`docs/REFERENCES.md#o-kane-2008`](../../../../../docs/REFERENCES.md#o-kane-2008)

## See also

- [`../cds/`](../cds/) — the underlying single-name CDS
- [`../cds_index/`](../cds_index/) — CDS index
- [Credit valuation](../../README.md) — supported instruments and pricing models
- [`INVARIANTS.md`](../../../../../INVARIANTS.md) — Decimal/f64, determinism and serde invariants
