# finstack-quant-cashflows

Cashflow schedule construction, accrual, and currency-preserving aggregation
for bonds, loans, swaps, and structured products. The crate turns contract
terms — notional, amortization, coupon legs, fees — into a
`CashFlowSchedule` of dated, currency-tagged `Money` flows. Pricing lives in
`finstack-quant-valuations`; this crate stops at the schedule. PSA/SDA
prepayment and default curves, and recovery specs, are calculators for
structured-credit valuations. These run separately from `CashFlowBuilder::build`.

## Position in the stack

Depends only on `finstack-quant-core`. Consumed by `finstack-quant-valuations`
(instrument cashflows), `finstack-quant-statements` (corkscrew and debt
schedules), `finstack-quant-attribution` (carry and accrual inputs),
`finstack-quant-portfolio`, and both binding crates. Re-exported by the
umbrella crate as `finstack_quant::cashflows`.

## Modules

| Module | Contents |
|--------|----------|
| [`builder`](src/builder/mod.rs) | `CashFlowSchedule`, `CashFlowBuilder`, and every spec type (`ScheduleParams`, coupon/fee/amortization/credit specs) |
| [`accrual`](src/accrual/mod.rs) | `accrued_interest`, `AccrualIndex` |
| [`sculpting`](src/sculpting/mod.rs) | `sculpt_debt`, replayable amortization terms and period coverage |
| [`aggregation`](src/aggregation/mod.rs) | Period bucketing, currency-checked totals, calendar-year ladders, the Act/365F WAL kernel |
| [`fixings`](src/fixings.rs) | `ProjectedFixing` raw rate and FX observations retained for realized-forward scenario rolls |
| [`schema`](src/schema.rs) | The JSON Schema registry (`ARTIFACTS`) of published cashflow schemas |

The flow types themselves (`CashFlow`, `CFKind`, `CashFlowAccrual`) live in
`finstack_quant_core::cashflow`.

At the crate root, `CashflowScheduleSource` and `CashflowProvider` describe
schedule and cash providers. `schedule_from_dated_flows` adapts settlement
amounts supplied as `(Date, Money)` pairs. Use `CashFlowSchedule::from_flows`
with an explicit `Opening` to retain principal coverage, economic changes
and settlement dates. Use `CashflowScheduleBuildSpec` for JSON instructions.

## Building a schedule

`CashFlowSchedule::builder()` returns a `CashFlowBuilder` whose setters return `Result<&mut Self>`.
A rejected instruction leaves the previous configuration intact. `build(market, as_of)`
checks the final horizon and projects the plan. An active floating leg requires
an explicit observation date and the relevant market inputs.

```rust
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, CouponType, FixedCouponSpec, PrincipalExchange,
    ScheduleParams, ScheduleParamsInput,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, GridMode, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;
use time::Month;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let issue = Date::from_calendar_date(2025, Month::January, 15)?;
    let maturity = Date::from_calendar_date(2026, Month::January, 15)?;

    let schedule = CashFlowSchedule::builder()
        .principal(Money::new(1_000_000.0, Currency::USD)?, issue, issue, maturity)?
        .principal_exchange(PrincipalExchange::InitialAndFinal)?
        .amortization(AmortizationSpec::None)?
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: ScheduleParams::new(ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })?,
        })?
        .build(None, None)?;

    assert!(!schedule.get_flows().is_empty());
    Ok(())
}
```

The main builder methods are grouped below.

| Group | Methods |
|-------|---------|
| Principal | `principal`, `principal_exchange`, `amortization`, `add_principal_event(spec)`, `add_prepayment_sweep` |
| Coupons | `fixed_cf`, `floating_cf`, `step_up_cf`, `fixed_to_float`, `add_fixed_window`, `add_floating_window`, `float_margin_steps` |
| Fees | `fee` |
| Payment split | `add_payment_window`, `payment_splits_until` |
| Build and projection | `build(market, as_of)`, `compile_plan()` |

Each builder requires an explicit opening balance date, principal exchange and
amortization rule. `payment_splits_until` applies each split to the interval ending
at its exclusive boundary. The coupon’s own split applies after the last boundary.
Every payment or coupon window cuts the schedule, even when the values match.

### Principal events

Use `PrincipalEventSpec` for draws and repayments. Its economic date changes
the interest base, while its payment date determines when cash settles.
Here a repayment on July 1 settles at a premium on July 3.

```rust
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowSchedule, PrincipalEventSpec, PrincipalExchange,
};
use finstack_quant_core::{cashflow::CFKind, currency::Currency, money::Money};
use time::macros::date;

let usd = |amount: i64| Money::from((amount, Currency::USD));
let issue = date!(2026-01-01);
let repayment = PrincipalEventSpec::new(
    date!(2026-07-01), date!(2026-07-03), usd(-15_000), usd(15_300), CFKind::PrePayment,
)?;
let schedule = CashFlowSchedule::builder()
    .principal(usd(15_000), issue, issue, date!(2027-01-01))?
    .principal_exchange(PrincipalExchange::InitialAndFinal)?
    .amortization(AmortizationSpec::None)?
    .add_principal_event(repayment)?
    .build(None, None)?;
assert_eq!(schedule.outstanding_at_dates(&[date!(2026-07-01)])?, [usd(0)]);
assert!(schedule.get_settlements(issue, true)?.contains(&(date!(2026-07-03), usd(15_300))));
# Ok::<(), finstack_quant_core::Error>(())
```

Python's `add_principal_event(spec)` and WASM's `addPrincipalEvent(spec)`
accept the same object as each entry in the schedule's `principal_events`
array. Provide `date`, `payment_date`, `delta`, `cash` and `kind`. Cash is positive
for receipts and negative for outflows. A discounted draw of 100 paying out
98 has `delta = 100` and `cash = -98`. PIK and write-downs require zero cash
and matching dates. Use `application_order` to specify how a reducing
prepayment affects later installments.

Opening stock is measured immediately before events on `opening_date`.
It must cover issue and every accrual start. On each economic date the
builder calculates ending coupons, posts PIK, combines explicit deltas
exactly, applies scheduled principal, computes fees and redeems any remaining
principal when automatic exchanges are active. A negative closing balance in
any phase fails the build. Contractual loan sweeps use `add_prepayment_sweep`
in Rust to size the amount available after explicit events and before
scheduled installments.

`PrincipalExchange::InitialAndFinal` pays the opening amount at issue with
zero principal change. Redemption settles on the final coupon's payment
date and changes principal on its accrual end. A couponless schedule uses
raw maturity for both. `PrincipalExchange::None` omits both exchanges and
permits a residual balance.

### Schedule conventions

Construct `ScheduleParams` from a `ScheduleParamsInput`. Choose
`GridMode::Natural`, `EndOfMonth` or `QuarterlyImm` and specify the tenor,
day count, stub, business-day convention, accrual adjustment and payment
lag in business days. Provide a registered calendar for adjusted dates,
positive lags and Bus/252.

With `adjust_accrual_dates = false`, accrual uses contractual dates and
the payment date follows the settlement convention. Set the flag to
`true` to adjust both accrual boundaries. Adjoining windows must share
the same actual accrual boundary. Each program window generates its own
grid, so an off-cycle cut can shift earlier coupons with a front stub.

`outstanding_at_dates` accepts sorted dates within the schedule's inclusive
coverage. It returns closing economic balances, including each requested
date's effects. `get_settlements(cutoff, include_cutoff)` selects cash by
payment date. Use `get_flows` to retain full event metadata and noncash rows.

## Debt sculpting

`sculpt_debt` sizes a loan from cash available for debt service and a target
coverage ratio. Interest belongs to the enclosing coupon period. Recurring
fees settle on their own contractual dates and contribute to coverage as
they accrue. Two coupons paid on one day still have separate coverage ratios.

The default `non_negative_principal = true` limits the loan size so scheduled
repayments stay nonnegative. Set it to `false` to allow unpaid coupon interest
to increase outstanding principal. Fees must still be paid in cash, and
interest-only grace periods cannot capitalize a shortfall.

When capitalization occurs, the result carries `AmortizationSpec::Sculpted`.
Positive installments repay principal and negative installments capitalize
interest. Reuse the returned amortization rule with the same coupon terms
and market to rebuild the schedule. Each period reports cash `interest` and
`capitalized_interest` separately. Only cash interest, fees and scheduled
principal enter debt service. The closing balance includes capitalized interest
and precedes any final balloon redemption. When the final coupon is fully
deferred, the reported balance keeps the exact posted principal. A rounding
residual is accepted only if the balance and target balloon agree both at the
solver's floating-point precision and when rounded to the currency's minor
unit. This keeps cash service at zero for a fully deferred coupon.

## Accrual

`accrued_interest(&schedule, as_of, currency, &first_ex_dates)` returns a
cash-coupon quotation as `Money`. Every cash coupon must be in the stated
currency. An empty set returns zero in that currency. For multiple settlement
dates, use `AccrualIndex::build(&schedule, currency, &first_ex_dates)` and
call `get_accrued(as_of)` on the frozen schedule.

Supply one optional first-ex date per cash coupon in payment order. An empty
list keeps every coupon cum. The entitlement owner resolves the actual dates,
including record-date and settlement-calendar conventions. The quote deducts
the whole coupon from its first ex date through the day before payment. The
adjustment resets on payment, including when payment follows accrual end.
A coupon paid before accrual end requires a product-specific quotation.

The original coupon controls the full cash amount and day-count clock, including
nominal ICMA intervals and the full ACT/365L denominator. Composite payments
require their original calculations. The index sums signed rational contributions
and restores `Money` once. PIK, principal and fees stay outside the quotation.
Loan exercise and accounting owners use their own observation and balance history
to determine interest actually earned.

## Aggregation

A `PeriodPlan` defines ordered half-open intervals `[start, end)`. A flow on
the end date belongs to the next interval if the plan covers that date.
Flows outside the reporting periods are omitted.

| Function | Returns |
|----------|---------|
| `aggregate_by_period(flows, periods)` | `PeriodAggregation` retaining the reporting plan and totals by currency |
| `cash_total(flows, currency)` | One `Money` in the supplied currency. Mixed currencies raise `Error::CurrencyMismatch` |
| `calendar_year_ladder(flows)` | `CalendarYearLadder` of principal and other cash by payment year and currency. Requires cash rows |
| `repayment_life(principal, as_of, currency, include_as_of)` | ACT/365F average time to product-qualified, nonnegative principal repayments, or `None` for no eligible weight |

The period aggregator sums currency-tagged `Money` amounts. To report PV by
period, use the instrument pricer's `InstrumentCashflowEnvelope::native_pv_by_period`.
The pricer supplies native cash and default recovery with the instrument's
discount curves, entitlement convention and funded exposure.

## Conventions

- Amounts are `Money` with an explicit currency. No FX conversion is performed.
  See [the workspace invariants](../../INVARIANTS.md).
- Coupon rates use `rust_decimal::Decimal` in decimal units. For example,
  `dec!(0.05)` is 5%. Fields ending in `_bp` use basis points.
- `CFKind` is `#[non_exhaustive]`. Downstream matches need a catch-all arm.
  `CFKind::is_cash_settlement` excludes PIK and defaulted notional.
- `builder::annual_to_monthly` and `builder::monthly_to_annual` validate
  rate inputs and return a `Result`.
- Errors use `finstack_quant_core::Error`.

## JSON and schemas

`CashflowScheduleBuildSpec` requires `notional`, `issue_date`, `maturity` and
`principal_exchange`. Supply the opening date, initial balance and amortization
inside `notional`. Coupon and payment programs, fees and principal events
are optional. Dates use ISO `YYYY-MM-DD`. Unknown fields are rejected.

Use JSON strings for exact amounts and Decimal quotes. A USD 1 million
principal uses `"amount": "1000000"` and a 5% fixed coupon uses
`"rate": "0.05"`. This preserves the supplied digits when a host parses
JSON numbers as binary floating point. See [exact quotes across hosts](../../docs/decisions/financial/cashflows/06-floating-rate-projection.md#exact-quotes-across-hosts).

```rust
use finstack_quant_cashflows::CashflowScheduleBuildSpec;

let spec_json = r#"{
  "notional": {
    "initial": { "amount": "1000000", "currency": "USD" },
    "opening_date": "2024-08-31",
    "amort": "none"
  },
  "principal_exchange": "initial_and_final",
  "issue_date": "2024-08-31",
  "maturity": "2025-08-31",
  "coupon_program": []
}"#;

let spec: CashflowScheduleBuildSpec = serde_json::from_str(spec_json).unwrap();
let schedule = spec.build(None, None).unwrap();
let flows = schedule.get_settlements(spec.get_input().issue_date, true).unwrap();
assert_eq!(flows.len(), 2);
```

[`schema::ARTIFACTS`](src/schema.rs) defines the published schemas and
examples indexed by [the schema registry](schemas/index.json). Regenerate
with `mise run gen-write` and verify with `mise run gen-check`. Rust
constructors check economic constraints beyond structural schema validation.

See [the wire stability rules](../../docs/SERDE_STABILITY.md).

## Bindings

Python exposes `finstack_quant.cashflows.build_cashflow_schedule`,
`sculpt_debt` and the typed `builder`, `accrual`, `aggregation`, `fixings` and
`schema` submodules. The row types live in `finstack_quant.core.cashflow`.

The [WASM cashflows namespace](../../finstack-quant-wasm/exports/cashflows.js)
exposes `CashFlowSchedule`, `CashFlowBuilder` and `AccrualIndex` handles.
Pass a wire object or JSON string to `buildCashflowSchedule`. Release
handles with `free()`.

The authoritative contract, including the deliberately Rust-only surface, is
[`parity_contract.toml`](../../finstack-quant-py/parity_contract.toml)
(`[crates.cashflows]`).

## Tests and benchmarks

| Path | Contents |
|------|----------|
| [`tests/cashflows/main.rs`](tests/cashflows/main.rs) | Single integration-test target; declares `tests/cashflows/` (builder cases, sculpting, worked examples, schema round-trips), `tests/e2e_invariants/` (end-to-end invariant and property suites), and `tests/performance/` (bit-exact history and accrual regression panels) |
| `tests/cashflows/main.rs` module `coupon_spec_strictness` | `deny_unknown_fields` and spec-validation behavior |
| [`benches/cashflow_hot_paths.rs`](benches/cashflow_hot_paths.rs) | Fixed-size complete calls, structured programs, lifecycle/period APIs, history/piece axes, and named workflows |
| [`benches/cashflow_scaling.rs`](benches/cashflow_scaling.rs) | Coupon, row, and query count scaling sweeps plus fixed-size adjustment axes |
| [`benches/cashflow_workflows.rs`](benches/cashflow_workflows.rs) | Debt sculpting, fixing rolls, overnight/term replay, registered index conventions, and 360-month credit calculators |
| [`benches/README.md`](benches/README.md) | Benchmark target inventory, fixture conventions, preflight checks, and `--test`/`--filter`/`--baseline` usage |

## References

Entries live in [`docs/REFERENCES.md`](../../docs/REFERENCES.md):

- Day-count and schedule conventions —
  [`#isda-2006-definitions`](../../docs/REFERENCES.md#isda-2006-definitions)
- Bond-market accrued-interest conventions —
  [`#icma-rule-book`](../../docs/REFERENCES.md#icma-rule-book)

## Verification

```bash
mise run rust-lint-crate -- finstack-quant-cashflows
mise run rust-test-crate -- finstack-quant-cashflows
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_hot_paths --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_scaling --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_workflows --test
```

Workspace gates (`mise run rust-lint`, `mise run rust-test`, `mise run rust-doc`
— the last one runs doctests) are what CI enforces; see
[`CONTRIBUTING.md`](../../CONTRIBUTING.md).
