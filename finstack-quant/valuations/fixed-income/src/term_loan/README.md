# Term Loan

Institutional term loans, including delayed-draw term loans (DDTL), PIK and
split coupons, covenant-driven events, original issue discount (OID) and
borrower call schedules.

`TermLoan` is the leveraged-loan sibling of [`Bond`](../bond/): a bond has a
single funded notional and a coupon; a term loan has a *commitment limit*, a
draw path, and fees on both drawn and undrawn balances.

Term loans own the optional `reset_frequency` of a floating term rate. Each
earning period uses one benchmark observation. A loan paying every six months
and resetting every three months has two distinct coupons on the same payment
date. Both use the six-month quotation clock. With no separate reset cadence,
one observation covers the payment period. Overnight and fixed coupons reject
a separate term reset cadence.

## Public surface

Import path:
`finstack_quant_valuations::instruments::fixed_income::term_loan`
(`TermLoan` is also re-exported at `finstack_quant_valuations::instruments`).

| Item | Purpose |
|------|---------|
| `TermLoan` | The runtime instrument. Build with `TermLoan::builder()`; examples: `example`, `example_floating_with_ddtl`, `example_callable`. |
| `RateSpec` | The cashflows `finstack_quant_cashflows::builder::RateSpec`: `Fixed { rate }` (decimal) or `Floating(FloatingRateSpec)` (floors, caps, gearing, reset lag). |
| `AmortizationSpec` | The shared cashflows `AmortizationSpec`: all variants are supported (`None`, `LinearTo`, `StepRemaining`, `LinearBetween`, `PercentOfRemainingPerPeriod`, `PercentOfOriginalPerPeriod`, `CustomPrincipal`, `LevelPayment`, `WeightedSchedule`). |
| `DdtlSpec`, `DrawEvent`, `CommitmentStep`, `CommitmentFeeBase` | Delayed-draw commitment, draw calendar, step-downs (the `loan_terms::CommitmentStep` shared with the revolver; no reduction fee), commitment/usage fee bases. |
| `TermLoanCovenantEvents`, `MarginStep`, `PikToggle`, `CashSweepEvent` | Covenant-driven margin steps (`margin_steps`), PIK toggles, cash sweeps, draw-stop dates. |
| `OidPolicy`, `OidEirSpec` | OID withheld from proceeds vs tracked separately, plus EIR amortization settings. |
| `LoanCallSchedule`, `LoanCall`, `LoanCallType` | Borrower prepayment options: `Hard`, `Soft`, `MakeWhole(MakeWholeSpec)` (the bond `MakeWholeSpec`). |
| `TermLoanDiscountingPricer`, `TermLoanTreePricer` | The two registered pricers. |

Field-level documentation is in the rustdoc; this file covers the layout,
conventions and the parts that are easy to get wrong.

## Module layout

```
term_loan/
├── mod.rs         # re-exports + module-level overview
├── types.rs       # TermLoan, RateSpec, builder, examples, Instrument impl
├── spec.rs        # serde-stable term-sheet component types (DDTL, covenants, amortization, calls)
├── cashflows.rs   # full internal cashflow schedule (draws, interest, amort, PIK, fees)
├── pricing/
│   ├── discounting.rs  # TermLoanDiscountingPricer (ModelKey::Discounting)
│   └── tree_engine.rs  # TermLoanTreePricer (ModelKey::Tree, callable structures)
└── metrics/       # YTM, YTC, YTW, YT2Y/3Y/4Y, DM, all-in rate, OID EIR, OAS, CS01
```

## Construction

Build with `TermLoan::builder()`; `build()` validates the complete contract.
`TermLoan` is itself the serde-stable shape (the `finstack_quant.instrument/1`
envelope carries it directly).

```rust
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use time::macros::date;

// Fixed-rate 5Y loan with 2.5%-per-period amortization.
let loan = TermLoan::builder()
    .id(InstrumentId::new("TL-USD-5Y"))
    .currency(Currency::USD)
    .notional_limit(Money::new(10_000_000.0, Currency::USD)?)
    .issue_date(date!(2024 - 01 - 01))
    .maturity(date!(2029 - 01 - 01))
    .rate(RateSpec::Fixed { rate: 0.06 })            // 6.00%
    .frequency(Tenor::quarterly())
    .day_count(DayCount::Act360)
    .business_day_convention(BusinessDayConvention::ModifiedFollowing)
    .stub(StubKind::None)
    .discount_curve_id(CurveId::new("USD-OIS"))
    .amortization(AmortizationSpec::percent_of_remaining_per_period(rust_decimal::Decimal::new(25, 3))?)
    .coupon_type(CouponType::Cash)
    .instrument_pricing_overrides(InstrumentPricingOverrides::default())
    .attributes(Attributes::new())
    .build()?;
```

Notes that bite:

- Every `Option<T>` field has two setters: `.ddtl(spec)` for the inner value,
  `.ddtl_opt(Some(spec))` for the `Option` — the builder rejects a build that
  leaves a required field unset.
- The fixed rate uses a decimal rate (`rate: 0.06` for 6%). Contractual margin
  and fee inputs (`MarginStep.delta_bp`, the DDTL `usage_fee_bp` and
  `commitment_fee_bp`, and `OidPolicy::*Bp`) are `Decimal` basis points
  encoded as JSON strings. The make-whole `spread_bp` is an `f64` model input.
- `notional_limit` is the *commitment*, not the funded balance. Without a
  `DdtlSpec` the loan funds the full commitment at issue.
- Both per-period amortization variants require an exact `Decimal` fraction
  in `[0, 1]`. The wire field `"fraction": "0.025"` repays 2.5% at each
  coupon boundary. `PercentOfRemainingPerPeriod` uses the declining balance.
  `PercentOfOriginalPerPeriod` uses original principal.
- The loan calendar drives the payment schedule. The named fixing calendar
  drives the term reset lag or overnight observations. An omitted fixing
  calendar selects the registered benchmark calendar or weekdays for a custom index.
- A simple term coupon has one observation over its original accrual period.
  The benchmark determines its own projection tenor. Overnight methods require
  an explicit choice of daily or period index bounds and zero reset lag.
- `settlement_days` defaults to **2** as the quote anchor, not the LSTA
  par-trade convention (T+7, with delayed compensation beyond T+7). Set
  `settlement_days: 7` when marking to the LSTA par target:

  ```json
  { "settlement_days": 7 }
  ```

## Pricing

Both pricers are registered in [`../family.rs`](../family.rs) (`FIXED_INCOME`):

| Pricer | `ModelKey` | Use |
|--------|-----------|-----|
| `TermLoanDiscountingPricer` | `Discounting` | Deterministic cashflow projection and discounting (default). |
| `TermLoanTreePricer` | `Tree` | Callable structures — values the borrower's prepayment option and backs `Oas` / `EmbeddedOptionValue`. |

The discounting path generates the full internal schedule (DDTL draws,
interest, amortization, PIK capitalization, fees), filters to cash flows, and
values them on the settlement date on the loan's discount curve before carrying
to `as_of`: `DF(as_of, settlement) × settlement value` plus the flows paid
between `as_of` and settlement. The callable tree starts directly at the
valuation origin `as_of` on an explicit exact integer date grid
(`model_config.substeps_per_day` or aligned `model_config.tree_steps`, with no
implicit default step count or off-grid cash snapping). Quote-space measures
(discount margin, yields, OAS, the quoted CS01 target) stay anchored to the
settlement date where a quoted price applies, with tree OAS fitting
`J(s) - DF(as_of, settlement) × Q_target = 0` at `as_of`.

**Call settlement**: hard/soft calls redeem dirty — clean strike times
pre-exercise outstanding plus cash accrued at the exercise step. Coupon-date
accrued is zero, so the coupon booked in the schedule is not double-counted.
Make-whole calls use the reference-curve PV of remaining cashflows plus the
configured continuously compounded spread, subject to the clean call-price
floor. Accrued cash interest is included exactly once. The tree and YTC/YTW
use the same redemption rule. The tree supports these calls with zero rate
volatility; positive rate volatility is rejected because an exercise-date
reference-curve process is not modeled. Make-whole provisions are not removed
from the call schedule.

**Borrower call rule**: `instrument_pricing_overrides.model_config` selects how
the borrower uses the call schedule. The lender receives the contractual call
price under each rule.

| Input set | Rule |
|---|---|
| neither | Optimal call as soon as the loan is worth more than its call price |
| `call_friction_cents` | Call once the loan is worth that much more than its call price |
| `call_rate` | A yearly call rate that moves smoothly with the loan's value, the discount to its call price and the time to maturity |

Setting both is an error. The four `call_rate` inputs describe the market rather
than one borrower and have no defaults.

**Floating + rates-only tree**: a positive `hw1f_sigma` without
`credit_curve_id` is rejected. An unset volatility uses a frozen projection;
supply a hazard curve so stochastic future resets can re-fix on the
rates-credit lattice.

**PIK treatment**: PIK interest capitalizes into outstanding principal and is
excluded from PV; it shows up in the final redemption amount. This matches
institutional practice — PIK grows the debt balance rather than producing a
cash flow.

**Sign convention**: lender view. Draws are outflows, interest / fees /
amortization / redemption are inflows.

## Metrics

Registered for `InstrumentType::TermLoan` in `metrics/mod.rs`:

| `MetricId` | Meaning |
|-----------|---------|
| `Ytm` | IRR to final maturity |
| `Ytc` | Yield to first call |
| `Ytw` | Minimum yield across call dates and maturity |
| `Yt2y`, `Yt3y`, `Yt4y` | Yield to a par repayment 2, 3 or 4 years after settlement; unavailable past maturity |
| `Dm3y`, `Dm4y` | Discount margin to a par repayment 3 or 4 years after settlement; unavailable past maturity |
| `CallProbability`, `DefaultProbability`, `MaturityProbability` | How the loan ends on the pricing tree; they add to 1 and are not forecasts. Need `credit_curve_id` |
| `ExpectedCallTime`, `ExpectedLife` | Years from the trade date to a call (given one), and to whichever end comes first |
| `DiscountMargin` | Additive spread for floating-rate loans that reproduces the price |
| `AllInRate` | Effective borrower cost including fees |
| `EffectiveInterestAdjustment` | Total effective interest adjustment (OID effective-interest-rate amortization); stores the dated amortization and carrying-value series |
| `OidEirRate` | Fee-inclusive effective interest rate, decimal; one solve shared with `effective_interest_adjustment` |
| `Oas`, `EmbeddedOptionValue` | Callable-tree metrics. `Oas`, quoted or solved, is the whole spread over the risk-free curve after the borrower's call, with or without a credit curve, on the loan's `quote_compounding`; `EmbeddedOptionValue` is holder `P_callable − P_straight` at that OAS. |
| `Dv01`, `BucketedDv01` | Parallel and key-rate risk on the selected model. A quoted loan holds one spread under curve bumps: its OAS, or with a credit curve the spread at which the default model reproduces the quote. |
| `Cs01`, `BucketedCs01` | Parallel and key-rate credit risk on the selected model. The credit tree re-bootstraps par spreads; discounting uses z-spread. |

`Theta` is registered universally by `pricer::STANDARD.metrics()`.

## Bindings

- **Python**: `finstack_quant.valuations.instruments.TermLoan` — a typed
  wrapper with `TermLoan.example()` and `to_json`/`from_json`. Generic pricing
  runs through `finstack_quant.valuations.instruments.price_instrument(...)`.
- **WASM**: `valuations.instruments.TermLoan`, plus
  `valuations.instruments.priceInstrument` and
  `valuations.instruments.instrumentCashflows`.

Both use `InstrumentJson::TermLoan` inside the `finstack_quant.instrument/1`
envelope; unknown fields are rejected on deserialize.

## Limitations

- Deterministic cashflow projection: no stochastic prepayment or default model.
  Credit risk enters through the discount/credit curve, not through simulated
  default events.
- Covenant evaluation consumes the supplied `TermLoanCovenantEvents` input;
  it does not read live financial statements.
  Statement-driven covenant testing lives in `finstack-quant-covenants` and
  `finstack-quant-statements-analytics`.
- Fees beyond upfront / commitment / usage require extending `DdtlSpec`.
- Single currency per loan; multi-currency facilities are not modeled.
- Revolving utilization belongs to
  [`../revolving_credit/`](../revolving_credit/), not here.

## Verification

```bash
# Term-loan unit + integration tests
cargo nextest run -p finstack-quant-valuations --test valuations instruments::term_loan::

# Whole workspace (never `cargo test` — it runs doctests)
mise run rust-test

# Lints
mise run rust-lint
```

## See also

- [`../../README.md`](../../README.md) — instrument module map and how to add one
- [`../bond/README.md`](../bond/README.md) — shared cashflow-spec and quote conventions
- [`../revolving_credit/README.md`](../revolving_credit/README.md) — the drawn/undrawn sibling
- [`INVARIANTS.md`](../../../../../../INVARIANTS.md) — Decimal/f64, determinism and serde invariants
