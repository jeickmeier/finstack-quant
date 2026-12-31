# finstack-quant-cashflows benchmarks

Three Criterion targets and one heap target, `memory`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

| Target | Measures |
| --- | --- |
| `cashflow_hot_paths` | Complete calls: schedule builds, structured programs, aggregation, merges, the JSON bridge and the steps in a schedule's life |
| `cashflow_scaling` | Growth with the number of coupons, rows and queries |
| `cashflow_workflows` | Debt sculpting, fixing rolls, overnight and term replay, registered indices and the credit calculators |
| `memory` | [Peak heap and allocations](#memory) of the large cases |

```sh
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_hot_paths
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_workflows --filter '^sculpting/'
```

Every input is built in the bench. Before timing, a case checks only that the
input or output has the expected shape. The results are checked in the crate's
tests and in [`goldens/`](../../../goldens/README.md).

An id names the horizon and frequency, as in `10y_q` or `30y_m`. `curve25` marks
a case that projects from the 25-knot curve below.

## `cashflow_hot_paths`

| Group | Measures | Sizes |
| --- | --- | --- |
| `cashflow_build_fixed` | A fixed bullet | 5, 10 and 30 years, quarterly |
| `cashflow_build_floating` | An overnight coupon with a five-day lookback | 5, 10 and 30 years, quarterly |
| `cashflow_build_structured` | Amortization in four forms, a periodic fee, step-ups, fixed to floating, margin steps, a PIK split and a delayed draw loan | 5, 10 and 30 years. Margin steps 5, 7 and 10, PIK 5, 10 and 15, delayed draw 3, 5 and 7 |
| `cashflow_build_periods` | `build_periods` with IMM and month-end stubs | 5, 10 and 30 years |
| `cashflow_json_bridge` | Build, validate and settlements, each from and to JSON | 5, 10 and 30 years, quarterly |
| `cashflow_schedule_lifecycle` | Validation, balances, settlements, completing a seasoned loan and rebuilding a schedule from flows | 5, 10 and 30 years, monthly. PIK settlements 5, 10 and 15 |
| `cashflow_extract_and_npv` | Dated cash and its present value | 5, 10 and 30 years, semiannual |
| `cashflow_aggregate_by_period` | Totals by period and currency, on sorted and shuffled flows | 500, 1,000 and 3,000 flows in four currencies, and one sparse case |
| `cashflow_clone_and_merge_schedules` | Cloning the inputs and merging them | 5, 20 and 100 schedules |
| `cashflow_merge_schedules_heterogeneous` | Merging schedules in four currencies and calendars, without the clone | 20, 100 and 500 schedules |
| `cashflow_repayment_life` | Weighted-average life in exact arithmetic | 40, 120 and 360 repayments |
| `cashflow_accrued_variants` | One accrued-interest query, in and out of an ex-coupon window | 5 years |
| `ccm_build_term_history`, `ccm_build_overnight_history` | Builds with past fixings, `mixed_p{windows}_hist{fixings}` | 64 coupons; 1, 4 and 16 margin windows; 250, 1,250 and 2,500 weekday fixings |

`cashflow_extract_and_npv` includes the validation inside `get_settlements()`. The
JSON cases include decoding and encoding, and none runs the JSON Schema
validator.

## `cashflow_scaling`

| Group | Sizes |
| --- | --- |
| `scaling_build_monthly`, `scaling_build_amortizing_monthly` | 60, 120, 240 and 480 coupons |
| `scaling_build_level_payment_monthly` | 60, 120, 240 and 360 coupons: fixed, floating with a new payment at each reset, and floating with a fixed payment |
| `scaling_build_day_counts` | 60, 120, 240 and 360 coupons under four day counts |
| `scaling_build_adjustment_axes` | 20, 40 and 120 coupons: payment only, adjusted accrual, and a two-day payment lag |
| `scaling_build_floating_term`, `scaling_build_overnight_quarterly` | 20, 40 and 120 coupons |
| `scaling_accrued_single_query` | One mid-life query on 60, 120, 240 and 480 coupons |
| `scaling_accrued_per_exercise_date` | As many queries as coupons, 60 to 480: a rebuild for each query, or one index for all |
| `scaling_accrual_index_build`, `scaling_accrual_cached_query` | The two halves of the indexed case, 60 to 480 coupons |
| `ccm_accrued_contractual_band` | One index and as many queries as coupons, all in an early, a middle or a late part of the schedule |
| `scaling_outstanding_by_date` | 40, 80 and 120 repayments |
| `scaling_cash_total` | 120, 1,000 and 10,000 flows |
| `scaling_calendar_year_ladder`, `scaling_to_table_and_from_rows` | 42, 360 and 720 flows |

Read the time per element across sizes. Flat is linear, and rising means a
super-linear term. The unit is coupons, flows or queries, by group.

## `cashflow_workflows`

| Group | Measures | Sizes |
| --- | --- | --- |
| `sculpting` | `sculpt_debt` with fixed, floating and stepped terms, a monthly forecast summed to quarters, and two searches under a debt cap or a cover limit | 10, 20 and 30 years. The two plain fixed cases and exact alignment run one size |
| `fixings` | Rolling a mixed term and overnight portfolio one quarter | 20, 100 and 500 schedules with 250, 1,250 and 2,500 extra fixings |
| `fixings/roll_fixings` | Rolling one overnight schedule. In the `stale` cases the history already holds a crossed date, so the roll is refused | 5, 10 and 30 years |
| `replay/overnight_*` | Compiling an observation schedule, replaying it, and replaying it with checkpoints | Quarterly, semiannual and annual periods; 10, 20 and 40 checkpoints |
| `replay/compiled_floating_coupon` | One coupon through its life, term and overnight | One size |
| `replay/registered_index_*` | SOFR and Euribor schedules on their registered conventions, and the lookups alone | 5, 10 and 30 years |
| `credit_calculators` | Prepayment, default, recovery, rate conversion and fee tiers, one evaluation a month | 360 months; the vector and cumulative cases also 60 and 120 |

## Memory

`memory` reports the peak heap bytes and the number of allocations of six large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `cashflow_build_floating/overnight_lookback5_30y_q_curve25` | Building 30 years of quarterly overnight coupons |
| `cashflow_json_bridge/validate_30y_q` | Decoding, validating and encoding a 30-year quarterly schedule |
| `cashflow_merge_schedules_heterogeneous/500` | Merging 500 schedules, which the call consumes |
| `scaling_to_table_and_from_rows/to_table_with_outstanding/720` | `to_table`, 720 flows with their balances |
| `sculpting/floating_30y_q_fee_grace_balloon_curve25` | `sculpt_debt`, 120 quarters at a floating rate |
| `fixings/materialize_500_schedules/extra_2500` | `roll_fixings`, 500 schedules and 2,500 past fixings of each index |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-cashflows > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-cashflows > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Fixtures

| File | Contents |
| --- | --- |
| [`support/common.rs`](support/common.rs) | Dates, schedule terms and the projection curve |
| [`support/loans.rs`](support/loans.rs) | Builders of fixed, floating and amortizing loans |
| [`support/schedules.rs`](support/schedules.rs) | The loans and an installment schedule, for the hot-path and scaling targets |
| [`support/merge_legs.rs`](support/merge_legs.rs) | Schedules in four currencies to merge |
| [`support/usd_market.rs`](support/usd_market.rs) | The discount curve |
| [`support/fixings.rs`](support/fixings.rs) | Weekday fixings |
| [`support/floating_rates.rs`](support/floating_rates.rs) | Overnight and term coupon rates |
| [`support/fixing_portfolio.rs`](support/fixing_portfolio.rs) | The portfolio and the market of a fixing roll |
| [`support/sculpting.rs`](support/sculpting.rs) | Debt sizing requests |
| [`support/accrual_workloads.rs`](support/accrual_workloads.rs) | `ccm_accrued_contractual_band` |

Schedules start on January 15, 2025 with USD 1,000,000 and a 6% ACT/365F coupon
unless a case says otherwise. Curves have 25 knots with zero rates that rise from
3% to 4.5%. The projection curves start 45 days before issue, so an ordinary
floating case needs no fixings.

`tests/performance/accrual_work.rs` names the ids of the accrual groups and
hashes the text of `cashflow_scaling.rs` and `accrual_workloads.rs`. Update it
with a renamed id.

## Adding a case

- Put a complete call in `cashflow_hot_paths`, and a sweep over one dimension in
  `cashflow_scaling`.
- Build the inputs outside `b.iter`, and in the closure of the case so that
  `--filter` does not build the others.
- Give a case whose work depends on size at least three sizes, each one a desk
  would meet.

Benches are measurements, not gates. No gate stage compiles them, so lint them
after a change:

```sh
mise run rust-lint-crate -- finstack-quant-cashflows --benches
```
