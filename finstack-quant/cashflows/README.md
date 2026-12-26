# finstack-quant-cashflows

Cashflow schedule construction, accrual, and currency-preserving aggregation
for bonds, loans, swaps, and structured products. The crate turns contract
terms — notional, amortization, coupon legs, fees — into a
`CashFlowSchedule` of dated, currency-tagged `Money` flows. Pricing lives in
`finstack-quant-valuations`; this crate stops at the schedule. PSA/SDA
prepayment and default curves, and recovery specs, are calculators for
structured-credit valuations; `CashFlowBuilder.build()` does not consume them.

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
| [`accrual`](src/accrual/mod.rs) | `accrued_interest_amount`, `AccrualIndex`, `AccrualConfig`, `ExCouponRule` |
| [`sculpting`](src/sculpting/mod.rs) | `sculpt_debt`, replayable amortization terms and period coverage |
| [`aggregation`](src/aggregation.rs) | Period bucketing, currency-checked totals, credit-adjusted PV, calendar-year ladders, the Act/365F WAL kernel |
| [`fixings`](src/fixings.rs) | `ProjectedFixing` raw index observations retained for realized-forward scenario rolls |
| [`schema`](src/schema.rs) | The JSON Schema registry (`ARTIFACTS`) of published cashflow schemas |

The flow types themselves (`CashFlow`, `CFKind`, `CashFlowAccrual`) live in
`finstack_quant_core::cashflow`.

Crate-root exports also include `CashflowScheduleSource`, `CashflowProvider`,
`ScheduleBuildOpts`, the `schedule_from_*` adapters, and the serde build-spec
surface (`CashflowScheduleBuildSpec`). Dated amounts use
`(Date, Money)` tuples, collected as `Vec<(Date, Money)>` for schedules.

## Building a schedule

`CashFlowSchedule::builder()` returns a `CashFlowBuilder` whose setters take
`&mut self`; `build(curves)` compiles and projects the plan. Passing
`Some(&MarketContext)` supplies the curves floating legs need.

```rust
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, RollRule, ScheduleParams,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;
use time::Month;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let issue = Date::from_calendar_date(2025, Month::January, 15)?;
    let maturity = Date::from_calendar_date(2026, Month::January, 15)?;

    let schedule = CashFlowSchedule::builder()
        .principal(Money::new(1_000_000.0, Currency::USD)?, issue, maturity)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: ScheduleParams {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "weekends_only".into(),
                stub: StubKind::ShortFront,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: RollRule::None,
            },
        })
        .build(None, None)?;

    assert!(!schedule.get_flows().is_empty());
    Ok(())
}
```

Builder surface, grouped:

| Group | Methods |
|-------|---------|
| Principal | `principal`, `principal_exchange`, `amortization`, `add_principal_event(spec)` |
| Coupons | `fixed_cf`, `floating_cf`, `step_up_cf`, `fixed_to_float`, `add_fixed_window`, `add_floating_window`, `float_margin_steps` |
| Fees | `fee` |
| Payment split | `add_payment_window`, `payment_split_program` |
| Build and projection | `build(market, as_of)`, `compile_plan()` |

Setters record deferred configuration errors rather than panicking; `build`
returns the first one. `principal()` still defaults to issue funding plus
maturity redemption (`PrincipalExchange::InitialAndFinal`). Vanilla IRS and
basis swaps opt out with `PrincipalExchange::None` so coupon math keeps the
notional outstanding without exchanging it.

### Principal events

Use `PrincipalEventSpec` for draws and repayments. Its economic date changes
the interest base, while its payment date determines when cash settles.
This example requests a repayment of 20,000 USD, capped at the balance
outstanding on July 1. The payment settles on July 3.

```rust
use finstack_quant_cashflows::builder::{CashFlowSchedule, PrincipalEventSpec};
use finstack_quant_core::{cashflow::CFKind, currency::Currency, money::Money};
use time::macros::date;

let usd = |amount: i64| Money::from((amount, Currency::USD));
let mut repayment = PrincipalEventSpec::new(
    date!(2026-07-01), date!(2026-07-03), usd(-20_000), CFKind::PrePayment,
);
repayment.cap_to_outstanding = true;
let schedule = CashFlowSchedule::builder()
    .principal(usd(15_000), date!(2026-01-01), date!(2027-01-01))
    .add_principal_event(repayment)
    .build(None, None)?;
assert_eq!(schedule.outstanding_at_dates(&[date!(2026-07-01)])?, [usd(0)]);
assert!(schedule.dated_flows()?.contains(&(date!(2026-07-03), usd(15_000))));
# Ok::<(), finstack_quant_core::Error>(())
```

Python's `add_principal_event(spec)` and WASM's `addPrincipalEvent(spec)`
take the same object as an entry in the schedule's `principal_events` array.
The required fields are `date`, `payment_date`, `delta` and `kind`.
Use `settlement_cash` for signed settlement overrides. A receipt is positive
and an outflow negative, so a discounted draw of 100 paying out 98 has
`delta = 100` and `settlement_cash = -98`. Omitted cash defaults to `-delta`
for cash settlements and zero for PIK and write-downs. Uncapped changes
on each economic date precede repayments with `cap_to_outstanding`, which
use the remaining balance in input order. Use `application_order` to direct
how a prepayment reduces later installments.

### Schedule conventions

`ScheduleParams` owns frequency, day count, calendar id, business-day
convention, stub kind, end-of-month rolling, payment lag, accrual-date
adjustment, and the roll rule (standard or CDS IMM grids).

Accrual boundaries are left unadjusted by default (bond/ICMA convention). Set
`adjust_accrual_dates = true` for a swap leg, so both accrual boundaries roll
with the business-day convention (ISDA 2006 §4.10). Only payment dates roll in
the bond case. Every coupon- or payment-window boundary (a fixed-to-float
switch, margin step or PIK toggle) cuts the horizon, and each piece gets its
own schedule: with the default front stub, coupon dates before an off-cycle
boundary roll back from it rather than from issue. Snap such dates onto the
accrual grid when the coupon dates must not move. The actual accrual end and
start of adjoining windows must coincide after each window's adjustments.
For US Treasury schedules, specify semiannual ACT/ACT ICMA and set
`end_of_month` from the offering terms. Month-end notes roll to the last
calendar day, while mid-month issues retain their stated day.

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

`accrued_interest_amount(&schedule, as_of, &AccrualConfig)` returns `Money` for
one date in the schedule's coupon currency (defaulting to
`schedule.notional.initial.currency()` when no selected coupon flows exist).
For many dates on the same schedule, build an `AccrualIndex` once and call
`accrued_at` repeatedly. The index stores the original cash coupon and its
contractual day-count period, including the coupon frequency for ICMA.
Both paths sum each coupon's signed cash components exactly in the original
currency before applying the elapsed fraction. An unrepresentable net amount
returns an error. The optional configuration controls ex-coupon entitlement.

`ExCouponRule::ex_date` gives the first ex-dividend settlement date. From that
date until payment the buyer forfeits the coupon, so quoted accrued interest
deducts the whole cash coupon. A gilt's record date is its last cum-dividend
settlement date. Loan exercise claims use the loan's own observation and balance
history, including any earned PIK.

## Aggregation

All bucketing uses half-open intervals `[period.start, period.end)` — a flow
dated exactly on `period.end` belongs to the next period. Periods must be
sorted and non-overlapping; the public entry points validate this and return
`Error::Validation` otherwise.

| Function | Returns |
|----------|---------|
| `aggregate_by_period(flows, periods)` | `IndexMap<PeriodId, IndexMap<Currency, Money>>`; unsorted input is sorted first |
| `cash_total(flows, currency)` | Single `Money`; every flow must already be in `currency`, otherwise `Error::CurrencyMismatch` |
| `calendar_year_ladder(flows)` | `Vec<CalendarYearCash>`: principal and other cash by payment year and currency |
| `repayment_life(principal, as_of, currency, include_as_of)` | ACT/365F average time to product-qualified, nonnegative principal repayments, or `None` for no eligible weight |

The period aggregator sums currency-tagged `Money` amounts. To report PV by
period, use the instrument pricer's `InstrumentCashflowEnvelope::native_pv_by_period`.
The pricer supplies native cash and default recovery with the instrument's
discount curves, entitlement convention and funded exposure.

## Conventions

- Amounts are `Money` with an explicit currency. Nothing in this crate performs
  FX; checked aggregation rejects mixed currencies rather than converting. See
  [`INVARIANTS.md`](../../INVARIANTS.md).
- Coupon rates are `rust_decimal::Decimal` decimals: `dec!(0.05)` is 5%. Fields
  named with a `_bp` suffix are basis points.
- `CFKind` is `#[non_exhaustive]`; downstream `match` needs a catch-all arm.
- `CFKind::is_cash_settlement` is the guard for "is this dated cash": `Pik` is a
  capitalization event and `DefaultedNotional` is a write-down, so both return
  `false` and are excluded from `CashFlowSchedule::dated_flows`.
- Prepayment/default rate conversions (`annual_to_monthly`, `monthly_to_annual`) live in the private `builder::credit_rates`
  module and are re-exported from `builder`. They validate their inputs and
  return `Result`.
- Errors are `finstack_quant_core::Error`; this crate defines no error type of
  its own.

## JSON and schemas

`CashflowScheduleBuildSpec` is the serde-first construction path used by the
bindings: `notional`, `issue_date`, `maturity`, plus optional `coupon_program`,
`payment_program`, `fees`, `principal_events`, and `principal_exchange`. It is
`#[serde(deny_unknown_fields)]`, and dates are ISO `YYYY-MM-DD` strings
(`time::Date` serde; schema type `finstack_quant_core::wire::DateWire`).

```rust
use finstack_quant_cashflows::CashflowScheduleBuildSpec;

let spec_json = r#"{
  "notional": {
    "initial": { "amount": "1000000", "currency": "USD" },
    "amort": "none"
  },
  "issue_date": "2024-08-31",
  "maturity": "2025-08-31",
  "coupon_program": []
}"#;

let spec: CashflowScheduleBuildSpec = serde_json::from_str(spec_json).unwrap();
let schedule = spec.build(None, None).unwrap();
let flows = schedule.dated_flows().unwrap();
assert!(!flows.is_empty());
```

For an in-memory or deserialized schedule, call `CashFlowSchedule::validate`.

Fourteen schemas, one per entry of `schema::ARTIFACTS`, are checked in under
[`schemas/cashflow/1/`](schemas/cashflow/1): the inputs `accrual_config`,
`cashflow_schedule_build_spec` and `schedule_build_opts`; the outputs
`cashflow_schedule` and `period_aggregation`; and the components
`amortization_spec`, `coupon_specs`, `default_model_spec`, `fee_specs`,
`floating_coupon_spec`, `prepayment_model_spec`, `recovery_model_spec`,
`schedule_params` and `step_up_coupon_spec`. They are indexed by
[`schemas/index.json`](schemas/index.json). Regenerate with
`mise run gen-write`; verify with `mise run gen-check`.
Validation renders the same registry, and the Rust serde types remain
authoritative for semantic validation.

See [`docs/SERDE_STABILITY.md`](../../docs/SERDE_STABILITY.md) for the wire
stability rules.

## Bindings

- **Python** — typed submodules under `finstack_quant.cashflows`:
  `builder`, `accrual`, `aggregation`, `fixings`, `schema`, plus
  `build_cashflow_schedule` on the package root; the rate conversions live on
  `builder`. The `CashFlow`, `CFKind` and `CashFlowAccrual` row types are
  `finstack_quant.core.cashflow`.
- **WASM** — the `cashflows` namespace in
  [`exports/cashflows.js`](../../finstack-quant-wasm/exports/cashflows.js):
  `CashFlowSchedule`, `CashFlowBuilder` and `AccrualIndex` handles; spec,
  aggregation, fixing and rate-conversion functions over plain wire objects;
  and the JSON bridge (`buildCashflowScheduleJson`,
  `validateCashflowScheduleJson`, `datedFlowsJson`). The `CFKind` and
  `CashFlow` helpers (`cfKindFromName`, `cashFlowValidate`, …) are in `core`.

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
