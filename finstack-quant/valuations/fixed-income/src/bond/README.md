# Bond

Fixed, floating, step-up, amortizing, callable/putable and PIK bonds, with
discounting, hazard, rates-only tree, joint rates-credit and Merton
structural-credit pricing paths.

`Bond` is the reference instrument of `finstack-quant-valuations`: several other
instruments (asset-swap legs, convertibles, bond futures) reuse its cashflow
spec, quote conversions and yield solver.

## Public surface

Import path: `finstack_quant_valuations::instruments::fixed_income::bond`
(the main types are also re-exported at `finstack_quant_valuations::instruments`).

| Item | Purpose |
|------|---------|
| `Bond` | The instrument. `Bond::builder()` plus factories `fixed`, `floating`, `zero_coupon`, `with_convention`, `example`. |
| `CashflowSpec` | `Fixed` / `Floating` / `StepUp` / `Amortizing { base, schedule }`. |
| `AmortizationSpec` | Amortization schedule for `CashflowSpec::Amortizing`. |
| `CallPut`, `CallPutSchedule` | Embedded call/put windows and redemption prices. |
| `MakeWholeSpec` | Make-whole call: `max(price_pct_of_par, PV @ reference curve + spread)`. |
| `ReturnFloorSpec`, `ReturnFloorKind`, `IssuePrice`, `ProtectionWindow` | Guaranteed minimum MOIC/XIRR call protection. |
| `BondSettlementConvention` | Settlement days and ex-coupon days. |
| `Bond::from_cashflows` | Build a `Bond` from an explicit cashflow list. |
| `pricing::{discount, hazard, tree, merton_mc}` | Pricing engines and their registry adapters. |
| `pricing::quote_conversions`, `pricing::ytm_solver` | Price ↔ yield ↔ spread conversions and the YTM root finder. |

Details are in the rustdoc; this file covers layout, conventions and the parts
that are easy to get wrong.

## Module layout

```
bond/
├── mod.rs                   # re-exports; module-level pricing conventions
├── types/                   # Bond struct and construction
│   ├── definitions.rs       # Bond, CallPut, CallPutSchedule, MakeWholeSpec, BondSettlementConvention
│   ├── construction.rs      # builder + factories (fixed/floating/zero_coupon/with_convention/example)
│   ├── return_floor.rs      # ReturnFloorSpec, ReturnFloorKind, IssuePrice, ProtectionWindow
│   ├── pricing.rs           # Instrument::base_value and quote-override precedence
│   └── traits.rs            # Instrument / CashflowProvider / CashflowScheduleSource impls
├── cashflow_spec.rs         # CashflowSpec
├── pricing/
│   ├── mod.rs               # the model-preserving BondPricer adapter
│   ├── discount.rs          # Discounting kernel: PV = Σ CF_i × DF_i
│   ├── hazard.rs            # Hazard-rate kernel: non-callable survival-weighted PV + FRP
│   ├── tree/                # Internal tree pricer: rates-only and joint rates-credit optionality + OAS
│   ├── merton_mc/           # MertonMcEngine: structural credit and PIK
│   ├── quote_conversions/   # yield↔price, spread↔price, annuity helpers
│   ├── ytm_solver.rs        # Newton/Brent yield-to-maturity solver
│   ├── return_floor.rs      # lowers ReturnFloorSpec into a CallPutSchedule at pricing time
│   ├── settlement.rs        # quote date, accrued interest, ex-coupon windows
│   └── time_basis.rs        # metric time axis helpers
└── metrics/                 # bond-specific MetricCalculator impls
    ├── price_yield_spread/  # clean/dirty price, YTM, YTW, Z, OAS, I-spread, G-spread, DM, ASW, embedded-option vega
    ├── return_metrics/      # MOIC and XIRR (spot and to-worst)
    ├── accrued.rs  convexity.rs  cs01.rs  default_risk.rs  dv01.rs  yield_dv01.rs
    ├── duration_macaulay.rs  duration_modified.rs  effective.rs  spread_duration.rs  wal.rs
    └── risk_view.rs         # quote-reproducing basis shared by the bump metrics
```

### Engines vs pricers

The shared `BondPricer` registry adapter downcasts the instrument, preserves
the caller-selected model, calls the corresponding engine, and wraps the
result in a `ValuationResult`. Registration happens once in
[`../family.rs`](../family.rs) (`FIXED_INCOME`):

| Explicit model | Rates | Credit | Embedded rights |
|----------------|-------|--------|-----------------|
| `Discounting` | Deterministic discount curve | Ignored | Rejected |
| `HazardRate` | Deterministic discount curve | Required hazard curve with FRP | Rejected |
| `Tree` | Rates-only tree (or deterministic zero-vol rollback) | Ignored | Call, put, and return floor |
| `RatesCredit` | Joint rates-credit tree or Monte Carlo | Required hazard curve with FRP | Call, put, and return floor |

`MertonMc` remains a separate structural-credit model for PIK bonds. The
instrument-native default selects `RatesCredit` for a credit-risky bond with
embedded rights or stochastic rate/credit inputs, `HazardRate` for any other
bond with `credit_curve_id`, `Tree` for a rates-only bond with rights, and
`Discounting` otherwise. Passing an explicit model always constrains the
kernel; it never triggers this inference.

## Construction

```rust
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use time::macros::date;

// Factory: US corporate, semi-annual, 30/360, T+1 settlement.
// StubKind is explicit: use None for a regular schedule.
let corp = Bond::fixed(
    "CORP-001",
    Money::new(1_000_000.0, Currency::USD)?,
    Rate::from_percent(5.0)?,
    date!(2025 - 01 - 01),
    date!(2030 - 01 - 01),
    StubKind::None,
    "USD-OIS",
)?;

// Builder: full control over the coupon spec.
let bond = Bond::builder()
    .id("BOND-001".into())
    .notional(Money::new(1_000_000.0, Currency::USD)?)
    .issue_date(date!(2025 - 01 - 01))
    .maturity(date!(2030 - 01 - 01))
    .cashflow_spec(CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Thirty360)?)
    .discount_curve_id("USD-OIS".into())
    .instrument_pricing_overrides(InstrumentPricingOverrides::default())
    .attributes(Attributes::new())
    .build()?;
```

Notes that bite:

- Builder setters use the **field names**: `issue_date` (not `issue`),
  `maturity`, `cashflow_spec`, `discount_curve_id`.
- Every `Option<T>` field gets two setters: `.call_put(schedule)` takes the
  inner value, `.call_put_opt(Some(schedule))` takes the `Option`.
- `CashflowSpec::fixed` and `CashflowSpec::floating` return `Result` (the
  coupon or margin must be a finite `Decimal`); `floating`'s `reset_lag_days`
  is `None` for the rate-index registry default.
- `Bond::fixed` / `with_convention` / `zero_coupon` / `floating` all return
  `Result<Bond>` and run `validate()` before returning.

### Corporate pricing basis

`discount_curve_id = "USD-OIS"` without a spread or credit curve is a
risk-free benchmark PV, not a corporate market value. Choose one credit basis:

- **Straight bond:** calibrate `ZSpread` from a clean market quote with
  `pricing::quote_conversions::compute_quotes`, or set `quoted_z_spread` as the
  price driver. The Z-spread shifts the risk-free discount curve.
- **Whole quote set:** `pricing::quote_conversions::compute_quotes` solves every
  price, yield and spread from any one of them. Each equals the metric of the
  same name at that clean price, and a quote kind that does not apply to the bond
  is an error.
- **Worst workout:** `pricing::quote_conversions::bond_workout_ladder` returns
  the yield and I-spread to every call, put and maturity exit, with the row the
  `ytw` metric selects marked.
- **Rates-only callable/putable bond:** use `ModelKey::Tree`; calibrate or
  supply `quoted_oas` for the option-adjusted spread over the risk-free curve.
- **Hazard basis:** set `credit_curve_id` to a calibrated survival/hazard curve
  in the market context. Use `ModelKey::HazardRate` for a non-callable FRP
  valuation and `ModelKey::RatesCredit` when rates and credit must be valued
  jointly or the credit-risky bond has call, put, or return-floor rights.
  Nonzero rate or hazard volatility on `RatesCredit` uses Monte Carlo and
  returns reproducibility and standard-error diagnostics.

`oas` and `quoted_oas` are the bond's whole spread over the risk-free curve after
its options, under every model. The spread already pays for default risk, so
`HazardRate` and `RatesCredit` price a quoted OAS on promised cash, without
default or recovery. On `RatesCredit` with `hazard_sigma` the spread also moves
around the OAS, with volatility `(1 - recovery) * hazard_sigma`. The OAS has the
bond's `quote_compounding`, as the Z-spread does; set
`model_config.oas_quote_compounding` to quote the OAS alone on another basis.

Other price-driving quotes pin settlement value. Risk metrics on a credit model
keep its default losses and hold one constant spread that reproduces the quote;
that spread is not the OAS. Explicit `Discounting` and `Tree` selections ignore an
attached hazard curve.

### Floating-rate notes

```rust
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, FloatingBondParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use time::macros::date;

let frn = Bond::floating(FloatingBondParams {
    id: InstrumentId::new("FRN-001"),
    notional: Money::new(1_000_000.0, Currency::USD)?,
    forward_curve_id: CurveId::new("USD-SOFR-3M"),
    spread_bp: 200.into(),
    issue_date: date!(2025 - 01 - 01),
    maturity: date!(2030 - 01 - 01),
    frequency: Tenor::quarterly(),
    day_count: DayCount::Act360,
    discount_curve_id: CurveId::new("USD-OIS"),
})?;
```

Reset lag and fixing calendar default from the index id when it is a known
rate index; construct `FloatingCouponSpec` directly for floors, caps or gearing.

### Callable and putable bonds

```rust
use finstack_quant_valuations::instruments::fixed_income::bond::{
    Bond, CallPut, CallPutSchedule, CashflowSpec,
};
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::money::Money;
use time::macros::date;

// A one-day (discrete) call date uses the same value for start and end.
let schedule = CallPutSchedule {
    calls: vec![
        CallPut {
            start: date!(2027 - 01 - 01),
            end: date!(2027 - 01 - 01),
            price_pct_of_par: 102.0,
            make_whole: None,
        },
        CallPut {
            start: date!(2028 - 01 - 01),
            end: date!(2028 - 01 - 01),
            price_pct_of_par: 101.0,
            make_whole: None,
        },
    ],
    puts: vec![],
};

let callable = Bond::builder()
    .id("CALLABLE-001".into())
    .notional(Money::new(1_000_000.0, Currency::USD)?)
    .issue_date(date!(2025 - 01 - 01))
    .maturity(date!(2030 - 01 - 01))
    .cashflow_spec(CashflowSpec::fixed(0.06, Tenor::semi_annual(), DayCount::Thirty360)?)
    .discount_curve_id("USD-OIS".into())
    .call_put(schedule)
    .instrument_pricing_overrides(InstrumentPricingOverrides::default())
    .attributes(Attributes::new())
    .build()?;
```

`price_pct_of_par` is applied to the **outstanding** principal at the exercise
date after same-date balance events, so amortization and PIK are respected.
Each step first forms risky discounted continuation plus within-step recovery,
then applies the holder put and issuer call barriers, and finally adds the
current cash payment once. Exercise terminates all later cash and recovery
exposure. Exercise windows are inclusive calendar-date ranges, including an
active right on `as_of` and rights on the terminal date.

### PIK bonds

PIK coupons accrete to notional instead of paying cash. Set
`CouponType::Pik` (or `Split { cash_fraction, pik_fraction }`) on `FixedCouponSpec` /
`FloatingCouponSpec`. Hazard-rate pricing replays the accreted balance, and
the stochastic rates-credit path evaluates floating PIK coupons pathwise.
`ModelKey::MertonMc` remains available for structural-credit pricing.

The Merton MC engine (`pricing::merton_mc`) prices PIK bonds in a
structural credit framework:

- **Merton model** — asset value follows GBM with terminal or first-passage default.
- **Endogenous hazard** — the hazard rate rises with leverage.
- **Dynamic recovery** — recovery declines as PIK accrual grows the notional.
- **PIK schedule** — `PikSchedule` / `PikMode` give per-coupon Cash / PIK /
  Split / Toggle modes, including time-stepped windows.
- **Toggle exercise** — threshold, stochastic (sigmoid), or optimal (nested MC)
  PIK-versus-cash decisions.
- **Cash-equivalent metrics** — Z-spread and YTM are computed on an equivalent
  cash-pay structure so PIK and cash-pay bonds are comparable.
- **Calibration** — `merton_mc::calibration` fits the barrier or asset volatility
  to an elected market quote.

The no-default benchmark discounts the contractual cash and accreted
principal on the same basis as the simulated payments. For toggle dates,
set `benchmark_pik_schedule` to deterministic cash or PIK elections.
Without these elections or a positive reference PV, the typed result
returns null for the benchmark diagnostics and the pricer omits them.
`expected_loss` divides the mean PV shortfall by the reference PV.
`expected_shortfall_95` divides each signed shortfall by initial face and
averages the largest 5% of path mass, including a fractional boundary leg.
`path_pv_dispersion_fraction` is the physical-leg sample standard deviation
divided by initial face. Only estimator uncertainty groups antithetic pairs.

Public types: `MertonMcConfig`, `MertonMcResult`, `MertonMcCalibrationSpec`,
`CalibrationParameter`, `PikSchedule`, `PikMode`, `PathStatistics`,
`BarrierCrossing`.

## Pricing conventions

- **PV anchor**: `Instrument::value` is the dirty NPV at `as_of`, not the
  quoted dirty price at settlement. Settlement affects how *quotes* are
  interpreted.
- **Quote date**: market-derived metrics (YTM, YTW, Z-spread, DM, OAS,
  duration, convexity) are computed from `quote_date = as_of + settlement_days`,
  with accrued measured at that date, because market quotes are settlement
  quotes.
- **Cashflow sign**: holder view. Coupons, amortization and redemption are
  positive; purchase price and funding legs live outside the schedule. PIK
  coupons carry zero cash and grow the redemption amount.
- **Rate units**: `f64` model inputs are decimals (`0.05` = 5%). Fields and
  arguments suffixed `_bp` are basis points; `Bps` and `Rate` are the typed
  forms.
- **Accrual** allocates the original cash coupon across its contractual accrual
  period. Settlement inside the ex-coupon window rebates the unearned portion.
  The UK gilt convention retains the coupon on the record date and goes ex on
  the following eligible settlement day.
- **Quote overrides**: `InstrumentPricingOverrides::market_quotes` accepts at
  most one price driver (clean price, dirty price, YTM, YTW, Z-spread, OAS,
  discount margin, I-spread, ASW). `validate()` rejects two. A scenario spread
  shock composes additively with a quoted Z-spread but errors against a
  price-pinning quote rather than silently no-op'ing.

### Regional conventions

`Bond::with_convention(id, notional, coupon, issue, maturity, convention, curve_id)`
applies `BondConvention` and defaults to a backward-generated short-front
stub. Override irregular terms explicitly with `.with_stub(StubKind::...)`:

| Convention | Day count | Frequency | Settlement | Ex-coupon |
|------------|-----------|-----------|------------|-----------|
| `UsTreasury` | ACT/ACT ICMA | Semi-annual | T+1 | — |
| `UsAgency` | 30/360 | Semi-annual | T+1 | — |
| `UsCorporate` | 30/360 | Semi-annual | T+1 | — |
| `EurCorporate` | ACT/ACT ICMA | Annual | T+2 | — |
| `UkGilt` | ACT/ACT ICMA | Semi-annual | T+1 | 7 days |
| `GermanBund` | ACT/ACT ICMA | Annual | T+2 | — |
| `FrenchOat` | ACT/ACT ICMA | Annual | T+2 | — |
| `Jgb` | ACT/365F | Semi-annual | T+2 (cross-border) | — |

## Metrics

Registered for `InstrumentType::Bond` in `metrics/mod.rs`:

| Group | `MetricId` |
|-------|-----------|
| Price | `Accrued`, `CleanPrice`, `DirtyPrice` in native cash and `CleanPricePct`, `DirtyPricePct` per 100 of positive quote face |
| Yield | `Ytm`, `Ytw`, `YieldDv01` |
| Duration / convexity | `DurationMac`, `DurationMod`, `Convexity`, `SpreadDuration`, `WAL` |
| Spreads | `ZSpread`, `ISpread`, `Oas`, `DiscountMargin`, `ASWPar`, `ASWMarket` |
| Optionality | `EmbeddedOptionValue` in signed holder currency, `EmbeddedOptionVega` in that currency per +0.01 of the selected model sigma |
| Rates risk | `Dv01`, `BucketedDv01` |
| Credit risk | `Cs01`, `BucketedCs01`, `CrossGammaRatesCredit` |
| Return | `Moic`, `MoicToWorst` (from issue), `Xirr`, `XirrToWorst` (from settlement) |

`Theta` is registered universally by `pricer::STANDARD.metrics()`.
Duration and convexity switch to the effective (option-aware) computation in
`metrics/effective.rs` when the bond carries a call/put schedule or return-floor
rights. Deterministic return floors use the pricing-effective daily call
schedule; stochastic rates-credit floors retain their path-dependent state.

## Return floors (guaranteed minimum MOIC / XIRR)

A return floor is an **issuer-side, call-protection-only** term common in
private credit and leveraged loans: on any early issuer-called or prepaid
redemption inside the protection window, the redemption price is floored so the
investor's realized return from issue against invested capital `V0` meets a
stated minimum. It does **not** guarantee the held-to-maturity return — the
maturity path is always unfloored.

```rust
use finstack_quant_valuations::instruments::fixed_income::bond::{
    Bond, ProtectionWindow, ReturnFloorSpec,
};
use finstack_quant_core::types::Rate;
use time::macros::date;

// 1.25x MOIC floor, prepayable across the bond's full life.
let moic_floor = Bond::example()?.min_moic(1.25);

// 12% minimum XIRR floor.
let xirr_floor = Bond::example()?.min_xirr(Rate::from_percent(12.0)?);

// NC-2: the floor only binds on calls from 2027-01-01 onward.
let nc2 = Bond::example()?.with_return_floor(
    ReturnFloorSpec::moic(1.25).window(ProtectionWindow::From(date!(2027 - 01 - 01))),
);
```

`ReturnFloorSpec` builders: `moic(f64)` / `xirr(impl Into<Rate>)`, then
`.issue_price(IssuePrice::{Par, PctOfPar(p), Amount(m)})`,
`.window(ProtectionWindow::{Full, From(d), Between { start, end }})`,
`.day_count(DayCount)` (defaults to Act/365F, matching `core::cashflow::xirr`).

For deterministic pricing the spec is lowered into a `CallPutSchedule` at
pricing time (`pricing/return_floor.rs`), making every protected calendar date
a floor-protected call date. Stochastic rates-credit pricing keeps the return
floor as path state and evaluates it against simulated distributions and
outstanding balance.

**Return metrics and the floor**: `Moic` and `MoicToWorst` measure the original
investment from the issue date at the issue price. `Xirr` and `XirrToWorst`
measure a purchase that settles today: the invoice price (quoted, or the model
price without a quote) on the settlement date against the cashflows the buyer
receives, on the Bloomberg yield convention. The `*ToWorst` metrics take the
minimum over *all* exit paths, including the unfloored maturity path, so none
of them is bounded below by the floor target. The floor's actual guarantee
(every early-call path meets the target from issue) is verified by the unit
tests in `pricing/return_floor.rs` and by
[`tests/fixed-income/return_floor_example.rs`](../../tests/fixed-income/return_floor_example.rs).

### Convenience limitation

- `min_moic` / `min_xirr` imply `ProtectionWindow::Full`; use
  `.with_return_floor(...)` with an explicit window for a no-call period.

## Bindings

- **Python**: `finstack_quant.valuations.instruments.Bond` — a typed wrapper
  with `Bond.fixed(...)`, `Bond.floating(...)`, `to_json`/`from_json` and
  `price_merton_mc(...)`. Generic pricing goes through
  `finstack_quant.valuations.instruments.price_instrument(instrument_json, market, as_of, ...)`.
- **WASM**: `valuations.instruments.Bond`, plus the JSON-envelope entry points
  `valuations.instruments.priceInstrument`,
  `valuations.instruments.instrumentCashflows` and
  `valuations.instruments.Bond.fromCashflows`.

Both paths use the canonical `finstack_quant.instrument/1` envelope with
`InstrumentJson::Bond`; unknown fields are rejected on deserialize.

## Other limitations

- No tax/withholding, fail penalties, or settlement-date PV.
- Merton MC DV01/CS01 require re-running the simulation with bumped curves;
  only cash-equivalent Z-spread and YTM are computed inline.
- Inflation linkage and convertibility live in
  [`../inflation_linked_bond/`](../inflation_linked_bond/) and
  [`../convertible/`](../convertible/).

## Verification

```bash
mise run rust-test-filter -- finstack-quant-valuations bond
mise run rust-lint-crate -- finstack-quant-valuations
```

## See also

- [`../../README.md`](../../README.md) — instrument module map and how to add one
- [`../../../metrics/README.md`](../../../metrics/README.md) — metric ids and calculators
- [`INVARIANTS.md`](../../../../../../INVARIANTS.md) — Decimal/f64,
  determinism and serde invariants
- [`docs/REFERENCES.md`](../../../../../../docs/REFERENCES.md) —
  bibliography for day counts, conventions and models
