# finstack-quant-cashflows benchmarks

Three Criterion targets are declared in [Cargo.toml](../Cargo.toml), with
`autobenches = false` and `harness = false`:

| Target | Cases | Scope |
| --- | ---: | --- |
| `cashflow_hot_paths` | 56 | Fixed-size complete calls, structured programs, lifecycle/period APIs, history/piece axes, and named workflows |
| `cashflow_scaling` | 99 | Coupon, row, and query count scaling sweeps plus fixed-size adjustment axes |
| `cashflow_workflows` | 50 | Debt sculpting, fixing rolls, overnight/term replay, registered index conventions, and 360-month credit calculators |

Every selected case runs an untimed output preflight before measurement. Market,
schedule, and output preparation lives inside Criterion's selected-case closure,
so filtering one case does not build unrelated fixtures. Temporary preflight
outputs are dropped before the timing loop where they are not measured inputs.
Timed valid-case failures are fatal; successful outputs are consumed in full.
These checks establish benchmark validity, not an independent certification of
every financial convention.

## Fixed-size cases

| Group | Case suffixes and measured operation |
| --- | --- |
| `cashflow_build_fixed` | `5y_q`: complete fluent fixed-bullet build, 20 coupons |
| `cashflow_build_floating` | `term_5y_q`, `overnight_arrears_5y_q`, `overnight_lookback5_5y_q`: complete projected floating builds, 20 coupons |
| `cashflow_build_structured` | `amortizing_linear_5y_q`, `fixed_plus_periodic_fee_5y_q`, `step_up_10y_q`, `fixed_to_float_10y`, `float_margin_steps_10y_q`, `pik_split_program_10y_q`, `ddtl_draws_and_prepayments_5y_q`, `amortizing_weighted_schedule_10y_q`, `amortizing_linear_between_10y_q`, `amortizing_custom_principal_10y_q`: structured coupon, PIK/split, DDTL/TWA undrawn fee, and amortization programs |
| `cashflow_json_bridge` | `build_5y_q`, `validate_5y_q`, `dated_flows_5y_q`: JSON spec parse/build/serialize, single-pass deserialize-and-validate/serialize, and `dated_flows` to `DatedFlowJson` mapping plus JSON serialize (22 rows) |
| `cashflow_calendar_year_ladder` | `10y_q_42rows`: canonical `CFKind` label parsing and calendar-year aggregation over prepared arrays |
| `cashflow_accrued_variants` | `ex_coupon_rule_outside_window_usny_5y`, `ex_coupon_active_negative_usny_5y`: index build plus one AI query (20 coupons) |
| `cashflow_aggregate_by_period` | `120inputs_20periods_20included` (sparse USD control), `1000inputs_40periods_4ccy_presorted`, `1000inputs_40periods_4ccy_unsorted`: nominal period bucketing across sparse and dense multi-currency inputs |
| `cashflow_aggregate_precise` | `120`: exact currency-checked sum of 120 rows |
| `cashflow_extract_and_npv` | `5y_semiannual_12rows`: validated dated-cash extraction, then core `Money` NPV |
| `cashflow_clone_and_merge_schedules` | `20schedules_240rows`: deep input clone, `Notional` construction, consuming merge, and canonical sort |
| `cashflow_merge_schedules_heterogeneous` | `20`, `100`: `iter_batched` clone-free merge across 4 currencies (USD/EUR/GBP/JPY), 4 calendars (`usny`/`target2`/`gblo`/`jpto`), staggered horizons, and untracked multi-currency legs |
| `cashflow_outstanding_by_date` | `40`: economic balance replay over 40 equal amortization rows |
| `cashflow_repayment_life` | `40` (equal installments) and `fractional/{40,120,360}` (varying fractional decimal scales (4, 6, 8) with mantissas coprime to 10): exact rational weighted-average life |
| `cashflow_schedule_lifecycle` | `validate_30y_m_721rows`, `dated_flows_10y_m_pik_158rows`, `outstanding_at_dates_30y_m_360q`, `balances_by_flow_30y_m_721rows`, `normalize_public_seasoned_30y_m` (`iter_batched` via `CashflowProvider::cashflow_schedule`), `schedule_from_classified_flows_721rows` (`iter_batched`), `from_flows_721rows` (`iter_batched`) |
| `cashflow_build_periods` | `imm_short_front_5y`, `imm_long_front_30y`, `eom_short_back_5y`, `eom_long_back_30y`: standalone `build_periods` across IMM and EOM/Act/Act ISMA stubs on USNY |
| `ccm_build_term_history`, `ccm_build_overnight_history` | `mixed_p{P}_extra{H}`: complete mixed historical/projected builds, 64 coupons each; cells `(P,H)=(16,0),(16,250),(16,2500),(16,10000),(1,2500),(64,2500)` |

The five-year quarterly fixed bullet has 20 coupons and two principal rows (22
rows total); the ten-year version has 42 rows. The ladder uses each row's
canonical kind string, including `fixed` and `notional`, and supplied synthetic
PVs of amount × 0.85. It measures aggregation of those supplied PVs, not
pricing. The active ex-coupon case settles one calendar day before the April
15, 2026 coupon and requires negative AI; the outside-window control retains
the previous query date.

NPV deliberately includes `dated_flows()` validation and allocation on every
iteration, and `cashflow_clone_and_merge_schedules` deliberately includes
cloning all 20 input schedules on every iteration; both remain complete named
workflows. The separate `cashflow_merge_schedules_heterogeneous`,
`normalize_public_seasoned_30y_m`, `schedule_from_classified_flows_721rows`,
and `from_flows_721rows` cases use Criterion `iter_batched` so input cloning
stays outside timing.

In `cashflow_json_bridge`, `build_5y_q` measures JSON spec deserialization,
schedule construction, and schedule JSON serialization; `validate_5y_q`
measures `CashFlowSchedule` deserialization (which delegates to `from_flows`,
canonically sorting and validating once without a redundant second `validate`
call) plus JSON serialization; and `dated_flows_5y_q` measures `dated_flows()`
extraction, `DatedFlowJson` conversion, and JSON serialization. None of the
bridge cases invoke the JSON Schema validator.

## Scaling cases

| Group | Sizes / suffixes | Throughput unit and boundary |
| --- | --- | --- |
| `scaling_build_monthly` | `60`, `120`, `240`, `480`, `960` | Coupons; complete fluent fixed build on an unadjusted grid |
| `scaling_build_amortizing_monthly` | `60`, `120`, `240`, `480`, `960` | Coupons; preconfigured builder compile/project/build, with `2N+1` output rows |
| `scaling_build_level_payment_monthly` | `{fixed,floating_reamortize,floating_neg_amort}/{60,120,240,360}` | Coupons; fixed, sloped floating re-amortized, and fixed-payment negative-amortizing `LevelPayment` builds |
| `scaling_build_day_counts` | `{act_365f,30_360,act_act_isma,bus_252}/{60,120,240,360}` | Coupons; monthly USNY fixed builds across four day-count conventions |
| `scaling_build_adjustment_axes_20y_q` | `payment_only`, `accrual_adjusted`, `accrual_adjusted_lag2` | Fixed 80-coupon USNY comparison, not a length sweep |
| `scaling_build_overnight_quarterly` | `20`, `40`, `80` | Coupons; complete projected in-arrears build, not observations per second |
| `scaling_build_floating_term` | `20`, `40`, `80`, `160` | Coupons; complete projected term build |
| `scaling_accrued_single_query` | `60`, `120`, `240`, `480` | Schedule coupons; one single-date `accrued_interest_amount` query |
| `scaling_accrued_per_exercise_date` | `{per_call_rebuild,prebuilt_index}/{60,120,240,480}` | Queries; N direct calls versus one index build inside timing plus N lookups |
| `scaling_accrual_index_build` | `60`, `120`, `240`, `480` | Coupons indexed; isolated `AccrualIndex::build` without queries |
| `scaling_accrual_cached_query` | `60`, `120`, `240`, `480` | Queries; pure `AccrualIndex::accrued_at` sweep with index built outside timing |
| `ccm_accrued_contractual_band` | `{early,middle,late}/{60,120,240,480}` | Queries; one index build plus N queries in a fixed contractual band |
| `scaling_outstanding_by_date` | `40`, `80`, `160`, `320` | Synthetic amortization rows; complete balance replay |
| `scaling_aggregate_cashflows_checked` | `120`, `1000`, `10000` | Input rows; exact single-currency checked decimal summation |
| `scaling_calendar_year_ladder` | `{slice,schedule}/{42,360,1000}` | Flow rows; slice API versus typed `CashFlowSchedule::calendar_year_ladder` |
| `scaling_to_table_and_from_rows` | `{to_table_no_outstanding,to_table_with_outstanding,from_rows}/{42,360}` | Flow rows; columnar `TableEnvelope` export and reversed-row `CashFlowSchedule::from_rows` reconstruction |

The amortizing and level-payment builder configurations remain outside timing
but inside the selected-case closure; `build()` still recompiles and projects
each call. In `scaling_accrued_per_exercise_date`, `prebuilt_index` deliberately
creates one index **inside each timed operation** before executing all N
queries; `scaling_accrual_index_build` and `scaling_accrual_cached_query`
isolate build cost from pure cached query cost.

The contractual bands use actual monthly anchors: each has N queries spread
over N/4 distinct mid-coupon dates. Early, middle, and late bands start at
coupon 0, N/2, and 3N/4. Repeated dates remain repeated queries in their
original order; the bands are not option exercise decisions.

Throughput units differ by group. Compare matched cases and interpret rising
cost per element against the operation's actual dimensions; an adjustment-axis
comparison at one size does not establish asymptotic scaling.

## Workflow cases

| Group | Case suffixes | Throughput unit and boundary |
| --- | --- | --- |
| `sculpting` | `fixed_10y_q`, `fixed_20y_m`, `floating_10y_q_fee_grace_balloon`, `stepped_dscr_10y_q`, `alignment_exact_20y_q`, `alignment_aggregate_240m_to_80q`, `constrained_max_debt_brent_10y_q`, `constrained_min_llcr_brent_10y_q`, `to_table_20y_m` | Debt-service periods or CFADS entries; `sculpt_debt` sizing (including positive-balloon Brent solves and `AggregateByPeriod` alignment) and `SculptedDebtResult::to_table` |
| `fixings` | `materialize_20_schedules/extra_{250,2500,10000}`, `materialize_100_schedules/extra_{250,2500,10000}`, `project_fixings/10y_q_overnight_extra2500`, `project_fixing_observations/10y_q_overnight_overwrite_extra2500` | Schedules, coupons, or crossed SOFR fixings; 1-quarter fixing roll over mixed `USD-SOFR` overnight and `USD-SOFR-3M` term portfolios with deep weekday history |
| `replay` | `overnight_compile/{q_arrears_lb0,q_shift2,q_cutoff2,q_simple_avg,sa_arrears_lb0,sa_shift2}`, `overnight_replay/{q_arrears_lb0,q_shift2,q_cutoff2,q_simple_avg}`, `overnight_advance_10cp/{q_arrears_lb0,q_shift2}`, `registered_index_schedule/{usd_sofr_5y_q_usny,eur_euribor_3m_5y_q_target2}`, `registered_index_lookups/euribor_40_resets_and_sofr_250_pubs`, `compiled_floating_coupon/{term_lifecycle,overnight_10cp_lifecycle}` | Observations, checkpoints, coupons, or convention lookups; `OvernightObservationSchedule`, registered `USD-SOFR` / `EUR-EURIBOR-3M` schedules and lookups, and `CompiledFloatingCoupon` path replay |
| `credit_calculators` | `prepayment_smm_360m/{constant,psa_150,cmbs_lockout_60,abs,vector_360}`, `default_mdr_360m/{constant,sda_150,vector_360,cumulative_loss_360,timing_30y}`, `default_mdr_with_survival_360m/{cumulative_loss_360,timing_30y}`, `recovery_rate_360m/{flat,severity_vector_360}`, `rate_conversions_360m/annual_to_monthly`, `fee_tiers_360m/evaluate_fee_tiers` | 360 monthly evaluations per sweep across prepayment SMM, default MDR (including 30-year exact rational `Timing`), recovery rate, annual-to-monthly conversion, and utilization fee tiers |

## Fixtures and preflight expectations

All schedules start January 15, 2025, in USD with opening notional 1,000,000
unless a case specifies EUR (`eur_euribor_3m_5y_q_target2`), multi-currency
legs (`cashflow_merge_schedules_heterogeneous`, dense
`cashflow_aggregate_by_period`), EOM period grids starting January 31, 2025,
staggered odd-leg fixing-roll portfolios (`fixings`), CFADS-sized opening
principal (`sculpting`), or an explicit facility commitment (DDTL).
Ordinary fixed coupons are 6% Act/365F. Ordinary quarterly fixtures use
weekends-only ModifiedFollowing payments and unadjusted accrual dates; monthly
length sweeps use Unadjusted. Adjustment-axis, `build_periods`, and day-count
scaling cases independently check USNY calendar dates, lags, and year
fractions.

The six-knot `USD-OIS` fixture uses Act/365F LogLinear discount factors from
1.0 at zero to 0.375 at 30 years with `Extend` extrapolation. Standard floating
fixtures use a flat 4.5% continuous Act/360 projection-factor curve plus 200bp,
with curve origin 45 days before issue and no historical fixing series; custom
1M level-payment fixtures use unregistered `USD-FLOAT-1M` curves (sloped 3% to
7% for re-amortization and 2% Y1 to 7.5% Y2+ for negative amortization).
Fixing-roll benchmarks step backward on plain weekdays to populate deep
pre-roll history without querying `sofr` prior to its 2018-04-02 coverage start.

The history/piece workloads hold 64 quarterly coupons through January 15, 2041
fixed while changing the number of program windows and extra older fixing rows.
Their explicit as-of is July 16, 2025. H counts **extra** rows before the
earliest required observation; H=0 still includes required historical fixings.
The term leg has two-business-day resets; the overnight leg has weekday carry,
zero lookback, and Act/360. Both use 200bp spread and a linear forward curve
from 3% at zero to 5% at 40 years, based December 1, 2024. Separate independent
references check complete outputs before timing; those reference and history
copies are dropped before the loop.

[checks.rs](support/checks.rs) checks counts, USD amounts, contractual dates,
principal signs, fixed coupon formulas, term reset dates, registered term
deposit intervals, and overnight weighted products. AI uses a separate linear
days-ratio oracle. Synthetic balance paths use the closed-form
equal-installment results. JSON, merge, sculpting, fixing, replay, and credit
preflights check complete row correspondence, coverage/conservation identities,
and metadata invariants. Output comparisons use explicit absolute tolerances in
currency units or the stated dimensionless units; none are performance
acceptance thresholds.

The untimed panels in `tests/performance` capture all scalar bits, Decimal
representations, ordered metadata, input hashes, and error signatures for C0
comparison. Independent history bounds are 1e-7 USD for term coupons, 1e-5 USD
for overnight coupons, 1e-11/1e-10 for their annualized rates, and 1e-11 for raw
fixings. The monthly AI matrix uses 1e-7 USD per scalar and 1e-6 USD per ordered
sum. These fixed bounds do not authorize candidate drift: ownership/query
changes must also match the separate C0 records exactly on the same build.

## Run

```sh
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_hot_paths --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_scaling --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_workflows --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_scaling --filter '^scaling_accrued_per_exercise_date/'
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_hot_paths --filter '^ccm_build_.*_history/' --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_scaling --filter '^ccm_accrued_contractual_band/' --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_workflows --filter '^sculpting/' --test
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_hot_paths --save-baseline before
mise run rust-bench-crate -- finstack-quant-cashflows cashflow_hot_paths --baseline before
```

`--test` is Criterion smoke mode, not a timing baseline. The scoped task
accepts `--filter`, `--test`, `--save-baseline`, and `--baseline`. Sampling is
controlled by `FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`,
`FQ_BENCH_MEASUREMENT_TIME`, and `FQ_BENCH_NRESAMPLES`. Archive raw repetitions
before Criterion overwrites its working directories; a named baseline alone is
not an immutable evidence record.

Ordinary `rust-test`, `rust-lint`, `all`, and CI gates do not execute these
Criterion targets. Benchmark compilation and checked smoke must be requested
explicitly. Performance acceptance applies only to a declared matched workload
and protocol, not to every microbenchmark automatically.

## Related benchmarks

- [Core benchmarks](../../core/benches/README.md): date grids, day counts, and
  core-only dated `Money` NPV.
- [Valuation benchmarks](../../valuations/benches/README.md): instrument-level
  cashflow generation and complete pricing consumers.
