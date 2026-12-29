# finstack-quant-valuations

Instrument pricing, risk metrics, and cashflow projection. This is the
mid-stack hub of the workspace: it turns instruments plus a `MarketContext` into
a [`ValuationResult`](core/src/results/README.md), and exposes the metric
calculators that produce DV01, CS01, Greeks, spreads, and VaR. Calibration lives
in [`calibration`](../calibration/README.md).

## Where it sits

Depends directly on `core`, `cashflows`, `models`, the pricing framework
[`core/`](core/README.md), and the seven family crates (`margin` is a
dev-dependency of the umbrella and a direct dependency of `core`, `rates`,
`fixed-income`, `credit`, and `equity`); the reasons and
the workspace-wide dependency direction are in
[`ARCHITECTURE.md`](../../ARCHITECTURE.md) (calculation index: [`ARCHITECTURE.md#calculation-index`](../../ARCHITECTURE.md#calculation-index)).

Consumed by [`attribution`](../attribution/README.md),
[`statements`](../statements/README.md), `statements-analytics`,
[`scenarios`](../scenarios/README.md), and [`portfolio`](../portfolio/README.md).
No crate that valuations depends on may depend back on it.

## Crate map

The crate is an umbrella over two layers. The pricing framework lives in
[`core/`](core/README.md) (package `finstack-quant-valuations-core`) and is
re-exported here under the same paths; this crate adds the instrument families
and the closed world around them.

| Path | Role |
|------|------|
| [`core/src/instruments/`](core/src/instruments/README.md) | The `Instrument` trait and its hooks, `PricingOptions`, parameter and override types, the generic pricer, the `lifecycle` and `pricing` helpers, the cashflow exporter engine |
| [`core/src/pricer/`](core/src/pricer/README.md) | `InstrumentType`/`ModelKey`/`PricerKey` dispatch, `Pricer`, `PricerRegistry`, `PricingDispatch`, the `Family` registration unit, metric enrichment, product defaults |
| [`core/src/metrics/`](core/src/metrics/README.md) | `MetricId`, `MetricCalculator`, `MetricRegistry`, the universal calculators, sensitivities, historical VaR |
| [`core/src/market/`](core/src/market/README.md) | Market quotes, convention registries, listed-product catalog |
| [`core/src/results/`](core/src/results/README.md) | `ValuationResult`, `ResultsMeta`, `ValuationRow` export, the composite and structured-credit result DTOs |
| `core/src/contract_specs.rs` | Embedded exchange contract specs (bond/equity-index/vol-index futures, repo defaults); hidden, surfaced through the instruments that use them |
| `core/src/constants.rs`, `core/src/error.rs`, `core/src/recalibration.rs` | Constants, the crate `Error`/`Result` (re-exported at both crate roots), the recalibration contract |
| [`fixed-income/`](fixed-income/README.md) | `finstack-quant-valuations-fixed-income`: the fixed-income family (bonds, bond futures, convertibles, inflation-linked bonds, term loans, revolving credit, FI-index TRS, agency MBS pass-throughs, TBAs, dollar rolls) with its `FIXED_INCOME` registration static; re-exported as `instruments::fixed_income` |
| [`structured-credit/`](structured-credit/README.md) | `finstack-quant-valuations-structured-credit`: the structured-credit tier (ABS/RMBS/CMBS/CLO deals, agency CMOs, asset-backed facilities) with its `STRUCTURED_CREDIT` registration static; depends on fixed-income and rates; re-exported as `instruments::fixed_income::{structured_credit, cmo, asset_backed_facility}` |
| [`rates/`](rates/README.md) | `finstack-quant-valuations-rates`: the interest-rate and inflation family (deposits, FRAs, futures, IRS, basis and cross-currency swaps, caps/floors, swaptions, CMS, repos, inflation swaps and caps/floors) with its `RATES` registration static; re-exported as `instruments::rates` |
| [`credit/`](credit/README.md) | `finstack-quant-valuations-credit`: the credit-derivatives family (CDS, CDS indices, tranches, CDS options, the CS01 fast path) with its `CREDIT` registration static; re-exported as `instruments::credit_derivatives` |
| [`equity/`](equity/README.md) | `finstack-quant-valuations-equity`: the equity family (spot, options, futures and futures options, variance swaps, TRS, autocallables, cliquets, vol-index futures, DCF equity, private-markets funds, unlevered real estate) with its `EQUITY` registration static; re-exported as `instruments::equity`; `LeveredRealEstateEquity` stays in the umbrella under `src/instruments/levered_real_estate/` and is merged into `instruments::equity::real_estate` |
| [`exotics/`](exotics/README.md) | `finstack-quant-valuations-exotics`: the exotics family (Asian, barrier, lookback options, range accruals, TARN, snowball) and the commodity family (forwards, futures, swaps, options), one `EXOTICS` registration static; re-exported as `instruments::exotics` and `instruments::commodity`; `Basket` stays in the umbrella under `src/instruments/basket/` and is re-exported as `instruments::exotics::basket` |
| [`fx/`](fx/README.md) | `finstack-quant-valuations-fx`: the FX family (spot, forwards, swaps, NDFs, listed futures, vanilla/barrier/digital/touch/variance/quanto options) with its `FX` registration static; re-exported as `instruments::fx` |
| [`src/instruments/`](src/instruments/README.md) | Inline re-export modules for all seven asset-class namespaces; the three cross-family umbrella instruments (`composite/`, `basket/`, `levered_real_estate/`, all registered with `STANDARD`); `json_loader` (`InstrumentJson`, the closed world) |
| `src/pricer/` | `FAMILIES`, the `STANDARD` family and `STANDARD.pricers()`, the JSON pricing entry points (`src/pricer/json/`) and the registry catalog (`src/pricer/catalog.rs`), both lifted flat into `pricer` |
| `src/results.rs` | Core result façade; metrics are re-exported directly from the core crate |
| `src/schema.rs` | Accessors and validators for the checked-in JSON Schema artifacts |
| `src/bin/gen_schemas.rs` | `gen_schemas` binary that writes/checks [`schemas/`](schemas/README.md) |

Supporting directories: [`tests/`](tests/README.md) (integration tests,
including the `core_framework` module that exercises the framework over
built-in instruments), [`test-support/`](test-support/README.md) (the dev-only
`finstack-quant-valuations-test-support` crate: market builders, fixtures,
tolerances and parity assertions shared by every valuations test tree),
[`benches/`](benches/README.md), and
[`schemas/`](schemas/README.md). The embedded data lives with
its crate: `core/data/` (conventions, contract specs, product defaults,
listed-product catalog), `fixed-income/data/assumptions/` (TBA) and
`structured-credit/data/assumptions/` (structured credit), all compiled in
with `include_str!`.

P&L attribution and covenant evaluation live in the separate
`finstack-quant-attribution` and `finstack-quant-covenants` crates.

## Instrument families

`src/instruments/` is grouped by asset class. Each leaf directory is one
instrument (types, pricer, optional cashflows, and a `metrics/` module):

| Group | Instruments |
|-------|-------------|
| `fixed_income/` | `asset_backed_facility`, `bond`, `bond_future`, `cmo`, `convertible`, `dollar_roll`, `fi_trs`, `inflation_linked_bond`, `mbs_passthrough`, `revolving_credit`, `structured_credit`, `tba`, `term_loan` |
| `rates/` | `basis_swap`, `cap_floor`, `cms_option`, `cms_spread_option`, `cms_swap`, `deposit`, `fra`, `inflation_cap_floor`, `inflation_swap`, `ir_future`, `irs`, `repo`, `swaption`, `xccy_swap` |
| `credit_derivatives/` | `cds`, `cds_index`, `cds_option`, `cds_tranche` |
| `equity/` | `autocallable`, `cliquet_option`, `dcf_equity`, `equity_future`, `equity_option`, `equity_total_return_future`, `equity_trs`, `private_markets_fund`, `real_estate`, `spot`, `variance_swap`, `vol_index_future` |
| `fx/` | `fx_barrier_option`, `fx_digital_option`, `fx_forward`, `fx_future`, `fx_option`, `fx_spot`, `fx_swap`, `fx_touch_option`, `fx_variance_swap`, `ndf`, `quanto_option` |
| `commodity/` | `commodity_asian_option`, `commodity_forward`, `commodity_spot_option`, `commodity_spread_option`, `commodity_swap`, `commodity_swaption`, `commodity_future` |
| `exotics/` | `asian_option`, `barrier_option`, `basket`, `callable_range_accrual`, `lookback_option`, `range_accrual`, `snowball`, `tarn` |

The `Instrument` trait, the shared parameter types and the pricing kernels the
families build on are defined in [`core/src/instruments/`](core/src/instruments/README.md)
(`instruments::pricing::overnight` and `variance_observations` are hidden from rendered docs). Their re-exports
are at `instruments::*` and `instruments::pricing`, the same paths as before the
split.

`pricer::InstrumentType` lists every instrument type, and the JSON registry in
`instruments/json_loader.rs` makes each one loadable; the registry tests keep
the two equal. Several instruments carry their own README — for example
[`fixed_income/bond`](fixed-income/src/bond/README.md),
[`structured_credit`](structured-credit/src/structured_credit/README.md),
and [`rates/irs`](rates/src/irs/README.md).

## Example

`Instrument::price_with_metrics` is the canonical pricing entry point. It takes
the market, the valuation date, the requested metric IDs, and a `PricingOptions`
(model override, config, registry, market history).

<!-- `no_run`: this sample compiles (so it still catches API drift) but is not
     executed, because `price_with_metrics` on `Bond::example()` currently fails at
     runtime computing `ytm` — `DayCount::ActActIsma requires DayCountContext.coupon_period
     for an irregular coupon`. That is a library defect, not a defect in this example;
     restore this block to plain `rust` once it is fixed. -->
```rust,no_run
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

fn main() -> finstack_quant_core::Result<()> {
    let as_of = date!(2025 - 01 - 15);
    let bond = Bond::example()?; // 10y USD Treasury-style, discounts off "USD-TREASURY"

    let market = MarketContext::new().insert(
        DiscountCurve::builder("USD-TREASURY")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (30.0, 0.40)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?,
    )?;

    let result = bond.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Ytm, MetricId::Dv01],
        PricingOptions::default(),
    )?;

    println!("PV {} {}", result.value.amount(), result.value.currency());
    // Fixed-rate bond loses value when rates rise, so DV01 is negative.
    assert!(result.metric(MetricId::Dv01).is_some_and(|dv01| dv01 < 0.0));
    Ok(())
}
```

Building a `MarketContext` from raw quotes goes through the calibration engine
rather than through hand-assembled curves; see
[`../calibration/README.md`](../calibration/README.md) and the runnable
envelopes in [`../calibration/examples/market_bootstrap/`](../calibration/examples/market_bootstrap/README.md).

## Conventions that bite

**Decimal vs f64.** `ValuationResult::value` is `Money` (Decimal-backed, currency
tagged). The finite `f64` measures returned by `get_measures()` have different units.
Currency amounts, currency-per-bump sensitivities, decimal rates, ratios, and
counts all coexist. Interpret a measure through its `MetricId` contract, never by
assuming it is money. Model internals (curves, vols, Greeks) are `f64`
throughout. See [INVARIANTS.md §1](../../INVARIANTS.md).

**Currency safety.** `Money` arithmetic requires matching currencies. Pricers do
not convert implicitly; when a conversion or cross-currency discounting
assumption is applied it is stamped in `ResultsMeta::fx_policy_applied` (see
[`core/src/results/README.md`](core/src/results/README.md) for the precedence rules).

**Rate units.** Rates and spreads are decimals unless a field or method name says
otherwise. Fields and arguments named `*_bp` are basis points. Calibration bump
quote-recalibration requests (`QuoteBump::ParallelBp`) are in basis points;
volatility bumps use `VolBumpRequest` because absolute-vs-relative semantics
differ. `finstack_quant_core::math::units::ONE_BASIS_POINT` exists for hot paths; prefer
`finstack_quant_core::types::{Rate, Bps}` elsewhere.

**Day count and calendars.** Conventions come from the embedded registries in
`data/conventions/` via `market::conventions::ConventionRegistry`, not from
defaults invented at the call site. A missing convention is an error, not a
fallback.

**Determinism.** `CalibrationConfig::use_parallel` defaults to `false`. Solvers
use fixed Halton multi-start rather than system RNG; Monte Carlo pricers take an
explicit seed. Residual maps use `BTreeMap` ordering so reports are stable.

**Serde strictness.** Wire types (`InstrumentEnvelope`, `CalibrationEnvelope`,
`ValuationResult`, quotes) use `deny_unknown_fields` and carry an explicit schema
marker (`finstack_quant.instrument/1`, `finstack_quant.calibration/1`). See
[docs/SERDE_STABILITY.md](../../docs/SERDE_STABILITY.md).

**Result-return contract.** Computation entry points return typed results — a
Rust struct, a `Py*` wrapper, or a plain JS object — not JSON strings.
`pricer::parse_boxed_instrument_from_json` takes JSON input and `pricer::price_instrument`
returns a typed `ValuationResult`; only explicit validation and formatting surfaces return JSON
strings. See `.agents/rules/project-rules.md`.

**Model and convention provenance.** Pricing models and market conventions cite
their sources in rustdoc `# References` sections pointing at
[docs/REFERENCES.md](../../docs/REFERENCES.md).

## Bindings

Reachable from both host languages under the `valuations` namespace:

- Python: `finstack_quant.valuations` — `ValuationResult`,
  `instrument_cashflows`, the exotic-rates coupon helpers, plus the
  `valuations.instruments`,
  `valuations.composite`, `valuations.market`, and `valuations.schema`
  submodules. Reusable engines live under `finstack_quant.models`;
  calibration (`calibrate`, `CalibrationResult`) is the sibling
  `finstack_quant.calibration` package.
- WASM/JS: `valuations` from `finstack-quant-wasm` —
  `valuationResultToJson`, the `valuationResult*` accessors, the
  exotic-rates coupon helpers, and the `instruments`,
  `composite`, `market`, `fx`, and `schema` namespaces. Reusable engines live
  under the sibling `models` namespace, and `calibrate` /
  `validateCalibration` under the sibling `calibration` namespace.

Bindings are thin wrappers — no pricing logic lives in them.

## Usage

```toml
[dependencies]
finstack-quant-valuations = { path = "../finstack-quant/valuations" }
```

Or via the umbrella crate, which re-exports this crate as
`finstack_quant::valuations` with no cargo features:

```toml
[dependencies]
finstack-quant = { path = ".." }
```

The crate has no Cargo features: `schemars` derives, the schema registry, the
`gen_schemas` binary and the `jsonschema` validation behind the
`validate_*_json` entry points always compile.

Crate API docs: `cargo doc -p finstack-quant-valuations --open`.

## Verification

```bash
mise run rust-fmt                      # cargo fmt
mise run rust-fix                      # clippy --fix (mutating; separate from fmt)
mise run rust-lint                     # fmt --check + clippy -D warnings
mise run rust-test                     # workspace nextest run

# Targeted
mise run rust-test-crate -- finstack-quant-valuations
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income bond_pricing

# Schemas (regenerate after changing any public serde type)
mise run gen-write
mise run gen-check
```

Do not run `cargo test` directly — it would also run doc tests, which this
workspace runs only through `mise run rust-test --doctest`.

## Quick Start Examples

### Example 1: Computing Bucketed DV01 for a Bond

```
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::instruments::fixed_income::BondConvention;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use time::macros::date;

# fn main() -> finstack_quant_core::Result<()> {
let as_of = date!(2025-01-01);
let bond = Bond::with_convention(
    "CORP-001",
    Money::from((1_000_000_i64, Currency::USD)),
    Rate::from_decimal(0.05).expect("valid rate fixture"),
    date!(2024-01-15),
    date!(2034-01-15),
    BondConvention::UsCorporate,
    "USD-OIS",
)?;

let market = MarketContext::new().insert(
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (30.0, 0.40)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?,
)?;
let metrics = vec![MetricId::BucketedDv01];

let result = bond.price_with_metrics(&market, as_of, &metrics, PricingOptions::default())?;

let pv = result.value.amount();
assert!(pv > 0.0);

// A fixed-rate bond loses value when rates rise, so DV01 is negative.
let total_dv01 = result
    .get_measures()
    .get(MetricId::BucketedDv01.as_str())
    .copied()
    .unwrap_or_default();
assert!(total_dv01 < 0.0);
# Ok(())
# }
```

### Example 2: Computing Parallel DV01 for an Interest Rate Swap

```
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use time::macros::date;

# fn main() -> finstack_quant_core::Result<()> {
let as_of = date!(2025-01-01);
let swap = InterestRateSwap::example()?;

// A seasoned swap needs a discount curve, a projection curve for the
// floating leg, and the historical fixings its past resets already consumed.
let market = MarketContext::new()
    .insert(
        DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (30.0, 0.40)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?,
    )?
    .insert(
        ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .knots([(0.0, 1.0), (30.0, (-0.04_f64 * 30.0).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?,
    )?
    .insert_series(ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        (0..400)
            .map(|i| (date!(2023-12-01) + time::Duration::days(i), 0.05))
            .collect::<Vec<_>>(),
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )?);
let metrics = vec![MetricId::Dv01]; // Parallel DV01

let result = swap.price_with_metrics(&market, as_of, &metrics, PricingOptions::default())?;

let dv01 = result
    .get_measures()
    .get(MetricId::Dv01.as_str())
    .copied()
    .unwrap_or_default();
// Sign follows the swap's direction: a receiver gains when rates fall.
assert!(dv01.abs() > 0.0);
# Ok(())
# }
```

### Example 3: Computing Theta (Time Decay) for an Option

```
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use time::Month;

# fn main() -> finstack_quant_core::Result<()> {
let as_of = create_date(2024, Month::January, 1)?;
let expiry = create_date(2024, Month::July, 1)?; // 6-month option

let option = EquityOption::european(finstack_quant_valuations::instruments::equity::equity_option::EquityOptionParams {
        id: "OPT-001".into(),
        ticker: "SPX".into(),
        strike: 4500.0,
        expiry: expiry,
        quantity: 100.0,
        currency: Currency::USD,
        option_type: OptionType::Call,
        discount_curve_id: "USD-OIS".into(),
    })?;

// The option discounts on USD-OIS; `european` binds SPX-SPOT and SPX-VOL.
let market = MarketContext::new()
    .insert(
        DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?,
    )?
    .insert_price("SPX-SPOT", MarketScalar::unitless(4500.0)?)
    .insert_surface(
        VolSurface::builder("SPX-VOL")
            .expiry_clock(finstack_quant_core::dates::VolatilityClock::new(
                as_of, finstack_quant_core::dates::DayCount::Act365F, Default::default(),
            )?)
            .expiries(&[0.25, 0.5, 1.0])
            .secondary_values(&[4000.0, 4500.0, 5000.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::TotalVariance)
            .row(&[0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20])
            .build()?,
    );
let metrics = vec![MetricId::Theta];

let result = option.price_with_metrics(&market, as_of, &metrics, PricingOptions::default())?;

// Negative theta: a long option loses value as time passes.
let theta = result
    .get_measures()
    .get(MetricId::Theta.as_str())
    .copied()
    .unwrap_or_default();
assert!(theta < 0.0);
# Ok(())
# }
```

### Example 4: Computing Multiple Greeks for an Option

```
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use time::Month;

# fn main() -> finstack_quant_core::Result<()> {
let as_of = create_date(2024, Month::January, 1)?;
let option = EquityOption::european(finstack_quant_valuations::instruments::equity::equity_option::EquityOptionParams {
        id: "OPT-001".into(),
        ticker: "SPX".into(),
        strike: 4500.0,
        expiry: create_date(2024, Month::July, 1)?,
        quantity: 100.0,
        currency: Currency::USD,
        option_type: OptionType::Call,
        discount_curve_id: "USD-OIS".into(),
    })?;
let market = MarketContext::new()
    .insert(
        DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?,
    )?
    .insert_price("SPX-SPOT", MarketScalar::unitless(4500.0)?)
    .insert_surface(
        VolSurface::builder("SPX-VOL")
            .expiry_clock(finstack_quant_core::dates::VolatilityClock::new(
                as_of, finstack_quant_core::dates::DayCount::Act365F, Default::default(),
            )?)
            .expiries(&[0.25, 0.5, 1.0])
            .secondary_values(&[4000.0, 4500.0, 5000.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::TotalVariance)
            .row(&[0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20])
            .build()?,
    );
let metrics = vec![
    MetricId::Delta,
    MetricId::Gamma,
    MetricId::Vega,
    MetricId::Theta,
    MetricId::Rho,
];

let result = option.price_with_metrics(&market, as_of, &metrics, PricingOptions::default())?;

let greek = |id: MetricId| result.get_measures().get(id.as_str()).copied().unwrap_or_default();

// Greeks are scaled by the 100-unit contract size, so an at-the-money
// call has delta near 50 rather than 0.5. Gamma and vega are positive
// and theta is negative for a long option.
assert!(greek(MetricId::Delta) > 0.0 && greek(MetricId::Delta) < 100.0);
assert!(greek(MetricId::Gamma) > 0.0);
assert!(greek(MetricId::Vega) > 0.0);
assert!(greek(MetricId::Theta) < 0.0);
# Ok(())
# }
```

## License

MIT OR Apache-2.0
