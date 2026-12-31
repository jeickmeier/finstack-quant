# finstack-quant-valuations-exotics

Exotic options, structured rate notes and commodity derivatives: two instrument
families in one crate, registered together as `exotics::EXOTICS`. It
implements the framework in [`finstack-quant-valuations-core`](../core/README.md)
and is re-exported by the umbrella crate
[`finstack-quant-valuations`](../README.md) as
`finstack_quant_valuations::instruments::exotics` and `::instruments::commodity`,
so every public path there is unchanged. Depends on `finstack-quant-core`,
`finstack-quant-cashflows`, `finstack-quant-models` and valuations-core only;
no other instrument family. The multi-asset `Basket` is not here: its legs are
`InstrumentJson` values of any family, so it stays in the umbrella at
`instruments::exotics::basket`.

## Exotics (`src/exotics/`)

| Directory | Prices | Model |
|-----------|--------|-------|
| `asian_option/` | Fixed-strike calls and puts on a discrete average | Exact geometric pricing, two-moment lognormal approximation for arithmetic averaging, GBM and Heston Monte Carlo |
| `barrier_option/` | Knock-in / knock-out options | Continuous first-passage pricing, PDE, GBM and Heston Monte Carlo. Discrete monitoring uses the contract dates. |
| `lookback_option/` | Fixed- and floating-strike lookbacks | Continuous analytic pricing with observed extrema, Monte Carlo |
| `range_accrual/`, `callable_range_accrual/` | Coupons accruing while an index stays in a range, optionally issuer-callable | Static replication, Hull-White 1F Monte Carlo (LSMC for the call) |
| `tarn/`, `snowball/` | Target-redemption and snowball / inverse-floater notes | Hull-White 1F Monte Carlo (`finstack_quant_models::rates::hw1f`); term fixings through `instruments::pricing::term_fixings` |

```rust
use finstack_quant_valuations_exotics::exotics::asian_option::AsianOption;
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;

let asian = AsianOption::example().unwrap();
assert_eq!(asian.averaging_method, AveragingMethod::Arithmetic);
```

For both `AsianOption` and `CommodityAsianOption`, supply strictly increasing
`fixing_dates` through expiry. Include a `past_fixings` entry for every
scheduled observation on or before the valuation date. Only arithmetic
commodity contracts allow zero or negative realized levels. The analytical
pricers use each pending date's forward and discount once at payment.

A fresh continuous barrier specifies `monitoring_start_date`. A seasoned
contract supplies `observed_barrier_breached`. A historical knock-out
earning nonzero immediate cash also requires `at_hit_payment` with the
hit date and either an unpaid due date or a discharge date. Rebates
are total amounts. A live no-hit state leaves today's observation open.

Fresh continuous lookbacks supply `monitoring_start`. Seasoned lookbacks
supply the relevant observed minimum or maximum. Discrete contracts
observe only eligible dates and retain completed observations.

## Commodity (`src/commodity/`)

Commodity derivatives for energy, metals and agriculture: forwards and futures,
fixed-for-floating swaps, and four option families (European/American vanillas,
Asians, spread options, swaptions). Six leaves, about 8.6k lines — the smaller of
the two families in this crate.

This file is an index — which leaf owns which product and which convention it
follows — plus the conventions shared across the family. No leaf here carries
its own README; per-instrument formulas and references are in the leaf `mod.rs`
rustdoc.

### Leaves

| Directory | Prices | Market convention / model |
|-----------|--------|---------------------------|
| `commodity_forward/` | Physically or cash-settled forwards and futures | Cost of carry `F(T) = S · exp((r − y + u)·T)` with convenience yield `y` and storage cost `u`; `SettlementType` = `Physical` / `Cash`; optional `CommodityConvention` preset supplies settlement lag and calendar |
| `commodity_swap/` | Fixed-for-floating price swaps | Floating leg is the business-day average of daily prices over each settlement period; NPV (payer of fixed) = floating PV − fixed PV |
| `commodity_spot_option/` | European and American options on a commodity | `ModelKey::Black76` for Europeans; a binomial tree on spot (or futures-implied spot) for Americans; `SchwartzSmith(SchwartzSmithParams)` two-factor Monte Carlo under `ModelKey::MonteCarloSchwartzSmith` |
| `commodity_asian_option/` | Average-price options on commodity forwards | `ModelKey::AsianTurnbullWakeman` uses the contract's averaging method and one forward per pending date. Geometric pricing is exact under the lognormal model. Arithmetic pricing matches two moments of the projected contribution and keeps realized levels fixed. |
| `commodity_spread_option/` | Options on the spread between two correlated commodity prices (crack, spark, location) | Kirk (1995) approximation; payoff `max(S1 − S2 − K, 0)` for calls |
| `commodity_swaption/` | Options to enter a commodity swap at a fixed price | Black-76 on the **annuity-weighted** forward swap rate: `call = DF · annuity · [F·N(d₁) − K·N(d₂)]` |
| `averaging.rs` | Not an instrument. `pub(crate)` business-day averaging shared by the swap floating leg and the swaption forward swap rate | Windows are half-open `[start, end)` so a payment date is never observed twice; the final period sets `include_end = true` so swap maturity is observed exactly once |

`commodity_swap` and `commodity_swaption` must stay consistent through
`averaging.rs`: the swaption's forward swap rate is the average the swap would
actually pay. Changing the averaging window rule in one place without the other
breaks the swaption's at-the-money strike.

### Public surface

Import path: `finstack_quant_valuations::instruments::commodity::<leaf>`. All
six leaf directories are `pub mod`; `averaging` is `pub(crate) mod`. Every
headline type is also re-exported flat at
`finstack_quant_valuations::instruments`:

`CommodityForward`, `CommoditySwap`, `CommoditySpotOption`,
`CommodityAsianOption`, `CommoditySpreadOption`, `CommoditySwaption`.

Reachable only under the family path:
`commodity_spot_option::{CommodityMcParams,
CommoditySpotOptionMcPricer}` and
`commodity_asian_option::CommodityAsianOptionAnalyticalPricer`. The settlement
type is the shared `instruments::SettlementType`.

`CommodityUnderlyingParams` — `commodity_type`, `ticker`, `unit`, `currency` —
is the shared underlying type at `instruments::commodity::CommodityUnderlyingParams`, and
`AveragingMethod` comes from
`finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod`.

Inside a leaf, `metrics/`, `pricer.rs`, `traits.rs` and `types.rs` are
`pub(crate)` or private; supported items surface through each leaf's `pub use`.

### Family conventions

- **Price curves, not rate curves.** Floating exposure comes from a commodity
  forward/price curve named by `forward_curve_id`; `discount_curve_id` is a
  normal rates discount curve in the settlement currency. Both must appear in
  `market_dependencies()` — `forward_dependency_completeness` enforces it.
- **Quantity × multiplier.** Notional is expressed as physical quantity times a
  contract multiplier, not as a `Money` face. PV is `Money` in the contract
  currency; unit prices are `f64`.
- **Averaging is shared and fail-loud.** Use
  `averaging::business_day_average_price`. Missing fixings or curve gaps
  propagate as errors and are never silently substituted with a neighbouring
  price.
- **Black-76 is the family default.** `commodity_spot_option` (European),
  `commodity_swaption` and `commodity_spread_option` all register under
  `ModelKey::Black76`; `commodity_asian_option` defaults to
  `AsianTurnbullWakeman`. Anything else must be registered explicitly and
  selected through `PricingOptions::with_model`.
- **Geometric averaging needs positive prices.** `CommodityAsianOption`
  validates realized fixings before pricing and rejects non-positive values
  under `AveragingMethod::Geometric`.
- **Determinism.** The Schwartz–Smith Monte Carlo path takes an explicit seed
  (`CommodityMcParams::seed`) and must reproduce bit-identically; the registered
  default uses 100,000 paths × 252 steps.

### Registration

The general checklist is [`../ADDING_AN_INSTRUMENT.md`](../ADDING_AN_INSTRUMENT.md).
Unlike the other asset classes, this family's landing sites are all named after
it:

| Step | Where |
|------|-------|
| Pricer | `register_pricers` in `../exotics/family.rs` (`EXOTICS`, which owns the commodity leaves). Five of the six leaves register through `register_generic!` over `Instrument::base_value`; `commodity_asian_option` and the Schwartz–Smith path on `commodity_spot_option` register concrete pricers |
| Instrument key | `InstrumentType` variant in `src/pricer/keys.rs` |
| JSON tag | `with_instrument_json_registry!` in `../json_loader.rs`, category `"commodity"`. Current tags: `commodity_forward`, `commodity_swap`, `commodity_spot_option`, `commodity_asian_option`, `commodity_swaption`, `commodity_spread_option` |
| Metrics | `register_<name>_metrics` in the leaf's `metrics/`, called from `register_metrics` in `../exotics/family.rs` |
| Metric traits | Options that use the finite-difference greeks path implement `crate::metrics::HasExpiry` and `HasDayCount` — see `commodity_spot_option/traits.rs` |
| Schemas | `mise run gen-write`, verified by `mise run gen-check` |

## Tests and benches

Integration tests that need only this crate, valuations-core and the
test-support crate live in `tests/`, compiled into the single `exotics` target
(`mise run rust-test-crate -- finstack-quant-valuations-exotics`):
`barrier_option/`, `lookback_option/`, `exotic_harness/`, `commodity/`
(forwards and swaps), `commodity_spot_option/`, `commodity_asian_option/`,
`commodity_spread_option/` and `commodity_swaption/`. The Asian control-variate
and cross-pricer parity tests run under `exotic_harness/`.
Tests that round-trip `InstrumentJson`
(`commodity_spot_option/metrics.rs`), use the composite/basket instruments, or
reach another family (`production_barrier_ndf_audit.rs`) stay in the umbrella's
`../tests/`.

Criterion benches in `benches/`: `commodity_pricing`, `mc_exotics_pricing`, and
`rate_exotics_pricing`. Cross-family FD Greeks comparison (`fd_greeks`) stays
in the umbrella's `../benches/`.
