# Range Accrual

Range accrual notes: a coupon that accrues only for observations where the
underlying stays inside `[lower_bound, upper_bound]`. Priced by static
replication with digital call spreads (the default) or by GBM Monte Carlo.

```text
coupon = coupon_rate × accrual_year_fraction × (observations in range / total observations)
```

## Public surface

Import path: `finstack_quant_valuations::instruments::exotics::range_accrual`
(`RangeAccrual` is also re-exported at `finstack_quant_valuations::instruments`).

| Item | Purpose |
|------|---------|
| `RangeAccrual` | The instrument: `id`, `terms`, the three pricing-override containers and `attributes`. `RangeAccrual::builder()`, `example()` (relative bounds). |
| `RangeAccrualTerms` | The contract terms (underlying, observation dates, bounds, coupon, notional, market ids, past fixings). `RangeAccrual.terms` holds them and serializes them flat into the `RangeAccrual` payload; `CallableRangeAccrual.range_accrual` holds the same type nested under the `range_accrual` key. Built with `RangeAccrualTerms::builder()`. |
| `BoundsType` | `Absolute` (default) or `RelativeToInitialSpot`. |
| `monte_carlo::RangeAccrualPayoff` | The MC payoff, for direct use with the Monte Carlo engine. |

Useful methods: `RangeAccrual::validate()` (delegates to
`RangeAccrualTerms::validate()`), and on the terms
`accrual_year_fraction()`, `effective_lower_bound(initial_spot)` and
`effective_upper_bound(initial_spot)` (call them as `note.terms.<method>`).

The `pricer` submodule is `pub(crate)`: `compute_pv`,
`RangeAccrualStaticReplicationPricer` and `RangeAccrualMcPricer` are named below
to explain the pricing paths, but they cannot be called from outside the crate.
Price through `Instrument::value` / `price_with_metrics`, or through the
registry with an explicit `ModelKey`.

## Module layout

```
range_accrual/
├── mod.rs          # re-exports and module overview
├── types.rs        # RangeAccrual, RangeAccrualTerms, BoundsType, builders, examples, validate
├── pricer.rs       # RangeAccrualStaticReplicationPricer, RangeAccrualMcPricer, compute_pv
├── monte_carlo.rs  # RangeAccrualPayoff for the shared MC path-dependent pricer
└── metrics.rs      # generic FD greeks and curve risk registration
```

## Pricing

Registered in [`../family.rs`](../family.rs) (`EXOTICS`):

| `ModelKey` | Pricer |
|-----------|--------|
| `StaticReplication` | `RangeAccrualStaticReplicationPricer` — **the instrument's `default_model()`** |
| `MonteCarloGBM` | `RangeAccrualMcPricer` |

### Static replication (default)

Replicates the payoff as a portfolio of digitals (finite-width binary call
spreads) at each future observation date, so volatility skew, smile and term
structure come straight off the surface. No simulation variance, and generally
more accurate than GBM Monte Carlo for anything with meaningful smile exposure.

The forward is written as `S / DF_asset(as_of → t_obs) · exp(−(q + quanto_drift)·t_obs)`,
which keeps the carry exact on the model/volatility clock instead of
annualizing a curve-native zero rate when the curve and instrument day counts
differ.

### Monte Carlo

Selected **only** when the caller explicitly asks for `ModelKey::MonteCarloGBM`.
GBM paths with discrete observations; the accrual fraction is the proportion of
simulated fixings inside the effective bounds.

The `instrument_pricing_overrides.model_config.mc_seed_scenario` label controls the
deterministic random stream *after* Monte Carlo has been selected — it never
selects the model. Absent, the seed derives from the instrument id and the
scenario label `"base"`.

Both paths discount the payment-date cashflow back to `as_of`, apply
`RangeAccrualTerms::effective_bounds()`, and fold in historical fixings for
mid-life valuations. When every observation is in the past, both fall through to
the known-value computation.

**Rate-linked notes are not priced here.** If `index_id` is set, both the
static-replication and the GBM Monte Carlo pricer return a validation error
rather than treating a rate as an equity spot.

## Bounds

| `BoundsType` | Interpretation | Example |
|--------------|----------------|---------|
| `Absolute` (default) | Absolute price or rate levels | `lower = 0.04`, `upper = 0.06` for a SOFR range |
| `RelativeToInitialSpot` | Multipliers of `initial_level` | `lower = 0.95`, `upper = 1.05` for a ±5% equity range |

`initial_level` is the underlying level fixed at trade inception. Relative
bounds require it, and absolute bounds reject it. It never defaults to the
current spot: the band is contractual and stays put as spot moves.

## Construction

```rust
use finstack_quant_valuations::instruments::exotics::range_accrual::{BoundsType, RangeAccrual};

// Equity-linked, 95%–105% of initial spot, monthly observations.
let equity_range = RangeAccrual::example().expect("example");
```

Building one explicitly — the entry points are `RangeAccrual::builder()` for the
instrument and `RangeAccrualTerms::builder()` for its contract terms. The
instrument builder takes only `id`, `terms`, the optional pricing-override
containers and `attributes`; every term setter lives on the terms builder. The
derived builder types are not re-exported from the module, so they cannot be
named (or constructed with `::new()`) from outside the crate:

```rust
use finstack_quant_valuations::instruments::exotics::range_accrual::{
    BoundsType, RangeAccrual, RangeAccrualTerms,
};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use time::macros::date;

let terms = RangeAccrualTerms::builder()
    .underlying_ticker("SPX".to_string())
    .observation_dates(vec![
        date!(2024 - 01 - 31),
        date!(2024 - 02 - 29),
        date!(2024 - 03 - 31),
    ])
    .start_date(date!(2023 - 12 - 31))
    .lower_bound(0.95)
    .upper_bound(1.05)
    .bounds_type(BoundsType::RelativeToInitialSpot)
    .initial_level_opt(Some(4_769.83))
    .coupon_rate(0.08)
    .notional(Money::new(100_000.0, Currency::USD)?)
    .day_count(DayCount::Act365F)
    .discount_curve_id(CurveId::new("USD-OIS"))
    .spot_id("SPX-SPOT".into())
    .vol_surface_id(CurveId::new("SPX-VOL"))
    .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
    // Mid-life: 3 of 6 past observations were in range.
    .past_observations_in_range_opt(Some(3))
    .total_past_observations_opt(Some(6))
    .build()?;

let note = RangeAccrual::builder()
    .id(InstrumentId::new("RANGE-SPX-1Y"))
    .terms(terms)
    .attributes(Attributes::new())
    .build()?;
```

`RangeAccrualTerms::builder().build()` runs `RangeAccrualTerms::validate()`, so
invalid terms fail before the instrument is assembled. In JSON the term fields
stay flat at the `RangeAccrual` level (there is no `terms` key); under
`CallableRangeAccrual` they sit inside the `range_accrual` object.

## Quanto

Quanto configuration is a single nested `RangeAccrualTerms::quanto: Option<QuantoSpec>`
field (set with `RangeAccrualTerms::builder().quanto(..)`), not
loose `quanto_correlation` / `fx_vol_surface_id` fields. `QuantoSpec` is defined
at `instruments::QuantoSpec`:

| Field | Meaning |
|-------|---------|
| `asset_currency` | Currency of the asset price and financing |
| `asset_discount_curve_id` | Asset-currency financing curve |
| `correlation` | Asset correlation to payoff-currency units per asset-currency unit, in `[-1, 1]` |
| `fx_vol_surface_id` | FX volatility surface on that same quote orientation |
| `fx_spot_id` | Required positive FX spot scalar, in payoff currency per asset currency |

The asset forward is `S / DF_asset · exp(-(q + ρ σ_asset σ_FX) t)`.
Coupon cashflows use `DF_payoff`. The FX volatility is sampled at the forward
FX rate `FX_spot · DF_asset / DF_payoff`. Both financing curves and the FX
spot/surface must resolve. Monetary asset and FX scalars must carry the asset
and payoff currencies, respectively. GBM retains its documented flat-volatility
approximation; static replication resolves these inputs for each observation.
The active asset-volatility override drives both the asset distribution and
the covariance adjustment. Without an override, the asset surface supplies
that volatility. Asset and FX sources must be compatible with unshifted Black
pricing; normal or displaced surface quotes produce a validation error.

## Validation

`RangeAccrual::validate()` delegates to `RangeAccrualTerms::validate()`, which checks:

- at least one observation date, sorted strictly ascending;
- `lower_bound`, `upper_bound`, `coupon_rate` and `notional` are finite, with
  `notional > 0`, `lower_bound < upper_bound`, `coupon_rate >= 0`;
- `initial_level` is finite and positive with relative bounds and unset with
  absolute ones, and the resolved band is finite and strictly increasing;
- `past_observations_in_range` and `total_past_observations` are both set or both
  unset, with `in_range <= total`;
- `payment_date` (when set) is on or after the final observation date;
- the accrual factor from `start_date` to the final observation is
  finite and positive;
- `index_id`, `forward_curve_id` and `index_tenor` are supplied
  together (all three or none).

## Metrics

Registered for `InstrumentType::RangeAccrual` in `metrics.rs`, all
finite-difference:

| `MetricId` | Calculator |
|-----------|-----------|
| `Delta`, `Gamma` | `GenericFdDelta` / `GenericFdGamma` |
| `Vega`, `Vanna`, `Volga` | `GenericFdVega` / `GenericFdVanna` / `GenericFdVolga` |
| `Rho` | `UnifiedDv01Calculator` with `parallel_discount_only()` (central bump, selected model) |
| `Dv01`, `BucketedDv01` | Parallel and triangular key-rate curve risk |

Every Greek reprices against the contractual band, which does not move with
spot. Vanna measures PV change per spot unit and one
volatility point (0.01 in decimal volatility). Volga measures PV curvature per
volatility point squared. Both require a positive active volatility for central
differences. A quanto keeps the FX volatility surface fixed when bumping the
asset's volatility.

The last observation ends spot and volatility exposure. A later payment
remains subject to discounting until settlement.

`Theta` is registered universally by `pricer::STANDARD.metrics()`.

## Market dependencies

Declared by `Instrument::market_dependencies`: the discount curve, the
projection curve when `forward_curve_id` is set, the `spot_id` scalar, the
volatility surface at both effective bounds, and the
dividend-yield scalar when `div_yield_id` is set.

## Bindings

Reachable from Python and WASM through the JSON envelope
(`InstrumentJson::RangeAccrual` inside `finstack_quant.instrument/1`):

- **Python**: `finstack_quant.valuations.instruments.price_instrument(...)`.
- **WASM**: `valuations.instruments.priceInstrument`.

## Limitations

- GBM dynamics only: no stochastic volatility, no jumps.
- Discrete observation only; no continuous-monitoring adjustment.
- Rate-linked range accruals (`index_id` set) are rejected by both
  registered pricers.
- Quanto handling uses correlation and vol inputs; there is no full
  multi-currency simulation.

## Verification

Range accrual has no dedicated `tests/instruments/` directory; coverage lives in
the in-module `#[cfg(test)]` suites in `pricer.rs` and `monte_carlo.rs`, plus
the shared JSON-example and serde-contract suites
(`tests/instruments/json_examples/range_accrual.json` and
`callable_range_accrual.json`).

```bash
# In-module unit tests
cargo nextest run -p finstack-quant-valuations --lib range_accrual

# Serde and JSON-example contracts
cargo nextest run -p finstack-quant-valuations --test valuations range_accrual

# Whole workspace (never `cargo test` — it runs doctests)
mise run rust-test

# Lints
mise run rust-lint
```

## See also

- [`../../README.md`](../../README.md) — instrument module map and how to add one
- [`../tarn/`](../tarn/) and [`../snowball/`](../snowball/) — sibling exotic coupon structures
- [`INVARIANTS.md`](../../../../../../INVARIANTS.md) — Decimal/f64, determinism and serde invariants
