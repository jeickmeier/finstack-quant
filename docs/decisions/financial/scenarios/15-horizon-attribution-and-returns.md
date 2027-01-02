# SCENARIOS-015: Horizon attribution bridge and return normalization

> **Amended 2026-12-21 (owner: "fix the work arounds").** `horizon_breakeven`
> solves, by Brent to 1e-6 bp, for the size of one `curve_parallel_bp` move
> appended to a market-only horizon scenario at which the horizon P&L of this
> record is zero, searching between 0 bp and the move's `bp`. It solves the
> P&L rather than the return, so a negative mark has a breakeven too; a range
> without a sign change is an error. On a `par_cds` curve the move bumps the
> CDS quotes and recalibrates, so the breakeven is a quote-basis spread
> widening.

- Decision status: **Accepted 2026-11-15 — complete single-instrument horizon, checked attribution and return normalization package.**
- Implementation status: **Partial.** Explicit requests, native instrument marks, period cash, residual controls and report admission are implemented. The owner deferred valuation changes. Holder-basis adjustments, settlement qualification and prepared execution identity remain open.
- Validation status: **Partial.** Post-deferral Rust and host checks cover explicit elections, return boundaries and restored reports. Independent review verified the Waterfall credit misclassification control. Product entitlements and prepared endpoint evidence remain open.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked scenario horizon attribution and returns

1. **Keep the horizon to one instrument and market actions.** Use
   the same authored deal at both endpoints with product-qualified
   lifecycle and settlement state. Admit market-only same-day shocks
   or one optional roll. Reject active instrument mutations and
   statement operations during preflight, including zero-valued
   mutations. Share date and fixing preparation with record 013.
   Distinguish an omitted roll from an admitted zero-day roll. Either
   can produce market-shock P&L. Annualization requires a positive span.
   [Accepted time roll](13-market-time-roll.md#accepted-decision-for-checked-scenario-time-rolls-and-horizon-replay).

2. **Use one checked pair of marks and a complete settlement ledger.**
   Price the opening and fully shocked closing states through the
   shared executor with the elected model, options, configuration and
   provider. Pass those exact marks and their provenance to attribution.
   Form the headline from comparable holder marks and phase-eligible
   settlement cash on the same scenario path. Require explicit,
   qualified FX where the holder basis uses conversion. Complete required
   horizon cash is distinct from the optional inventory carry outcome.
   [Shared executor](../../architecture/0046-portfolio-execution-operational-contract.md#decision-and-scope) ·
   [Holder basis](../valuations-framework/carry-theta-breakeven.md#accepted-decision-for-checked-horizon-theta-carry-and-breakeven).

3. **Elect the method and require checked attribution.** Select
   Parallel, Waterfall, MetricsBased or Taylor with its applicable
   controls. Elect scheduling independently. Require valid endpoint
   stamps, complete required cash and factor calculations, consistent
   currency and checked Money closure. Retain genuine advisories.
   Qualify the residual separately against the larger of an explicit
   nonnegative native-currency amount and an explicit nonnegative
   fraction of absolute headline P&L. Reject a failed residual check.
   The attribution records own the factor algorithms.
   [Attribution methodology](../attribution/README.md) ·
   [Residual qualification](../attribution/13-target-currency-and-scaling.md).

4. **Publish the complete non-overlapping contribution summary.**
   Include cross-factor P&L, residual and the separately identified
   reporting FX translation bucket. Mark translation inactive on the
   native reporting basis and distinguish it from pricing FX exposure.
   Divide applicable buckets by the same opening mark.
   [Canonical attribution buckets](../../../../finstack-quant/attribution/src/result/mod.rs).

5. **Normalize cash-aware P&L by the positive opening mark.** Use
   the checked Money ratio on the same-currency opening holder mark.
   With a zero or negative opening mark, keep the monetary P&L
   and report returns and normalized contributions as unavailable.
   Eligible arithmetic holding returns may be below `−100%`.
   [Money ratio](../core-conventions/012-money-decimal-precision.md).

6. **Annualize on ACT/365F and classify wipeout in Money.** Require
   positive elapsed civil days. For positive growth calculate the
   stable annual equivalent using log and exponential-increment
   arithmetic. Determine exact wipeout and excess loss in Money
   before any binary64 ratio. Exact wipeout gives `−100%`.
   Loss beyond opening capital leaves annualization unavailable.
   Near wipeout, derive growth from the positive monetary remainder.
   An unrepresentable annualization is a typed calculation error.
   [Dated growth](../analytics/02-wealth-and-annualization.md#accepted-decision-wealth-means-cagr-relative-wealth-and-cash-series).

7. **Use one checked Rust result across hosts.** Keep exact Money,
   endpoint provenance, method controls and residual qualification.
   Derive summaries from the validated underlying result on restore.
   Unavailable derived scalars use None/null. Invalid inputs and
   calculation failures use typed errors. Record 017 owns wire
   representation.
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- An opening mark of `100`, closing mark of `98` and
  eligible cash of `7` yield P&L `5` and return `5%`.
  Contributions `2, 1, −1, 2, 1` include cross-factor P&L
  `2` and residual `1`. Together they reconcile to `5%`.
- A `10%` gain over `366` civil days gives about
  `9.971359%` on ACT/365F. Opening `1` and P&L
  `−0.9999999999999999999999999999` have positive growth
  `1e−28`. Over 36,500 days the annual equivalent is about
  `−47.519254%` even though the displayed holding ratio rounds
  to `−1`. An exact excess loss can also round to `−1` and
  remains ineligible for annualization.

## Breakeven controls and restoration

The [breakeven controls](../../../../finstack-quant/scenarios/tests/integration/horizon.rs)
preserve the USD residual and the original search bracket. An additional
independent control checks the size in basis points. The two fixed payments
of 5 and 105 discounted at 0.98 and 0.95 give an opening value of 104.65.
Modified Following moves the end of the one-month hold to 17 February,
33 days after 15 January. Write u = 33/365, f₁ = −ln(0.98) and
f₂ = ln(0.98/0.95). The first Hagan–West interval has discount factor
D₃₃ = exp(−f₁u + (f₂−f₁)(u−u³)/4) = 0.9984187895809258876.
The unchanged payments then break even at the root of

    4.90 exp(−332b/3650000) + 99.75 exp(−697b/3650000) = 104.65 D₃₃.

Independent 70-digit bisection and 80-digit Newton calculations agree
at 8.49531131132377537789385 bp. The control applies the accepted
1e−6 bp search tolerance directly to this fixed reference.

The immutable breakeven result checks that its reported size matches
the final direct parallel curve instruction, including a zero root.
An earlier parallel move on that same curve, a terminal hierarchy
expansion or a template block spanning the claimed solved move cannot
describe a solver trial. Restoration verifies the action against its
native before and after states. Reproducing the search itself requires
the original instrument, market and bracket.

## Approved gross carry for simulated horizons, 2027-01-01

The Scenarios horizon operation elects unfunded, unpartitioned gross carry
for Parallel, Waterfall, MetricsBased and Taylor. Funding is zero. Pull to
par and roll-down are unavailable. The claim and settlement ledger determines
cash. An accrued-interest change is a quote diagnostic. This election does
not change the separate direct attribution contract.

For the gilt held from 20 to 27 January 2025, both zero-rate holder marks
are GBP 104 million. The GBP 2 million coupon detaches on 23 January but
remains unpaid. The ACT/ACT ISMA accrual changes from 174/184 to −3/184
of that coupon, or −GBP 1,923,913.043478261. Booking this as income would
require a fictitious offset. Gross carry and settled income are both zero.
Under the independent +50 bp closing control the detached claim is GBP
1,999,890.413961289 and the instrument is GBP 101,741,834.115489903.
The resulting P&L is −GBP 258,275.47054880844.

The [shared deposit example](../../../../finstack-quant-py/tests/data/scenarios_wasm_parity.json)
historically displayed `Coupon Income: USD 0.00` and `Roll-Down: USD 3419.93`.
Those two lines assumed an unelected allocation. The gross line remains
`Carry: USD 3419.93 (143.1%)`. In the first Hagan–West interval, put
`t=n/365`, `u=2t`, `f₁=−2 ln(.98)`, `f₂=2 ln(.98/.96)`.
Using `D(n)=exp(−f₁t+(f₂−f₁)(u−u³)/8)` at 181 and 31 days gives
an opening mark of USD 999,876.594695521638 on USD 1 million paying
4% simple ACT/360. Dividing by D(31) gives a held mark of
USD 1,003,296.521495209851. Applying the 25 bp shift to the remaining
150 days gives USD 1,002,266.266728868792. The independently computed
gross carry is USD 3,419.926799688213, the rate change contributes
−USD 1,030.254766341059 and total P&L is USD 2,389.672033347154.

## Implementation evidence in the reconciliation worktree

[Horizon requests and results](../../../../finstack-quant/scenarios/src/horizon.rs)
share one analysis path for a direct horizon and each breakeven trial.
`HorizonControls` records the elected attribution method, execution policy,
cross-factor setting, native absolute and fractional residual limits,
optional registered pricing model and any adjustment calendar. Absent
a model override the executor uses the instrument's model. Market-only
preflight excludes statement and instrument actions before pricing.
The report distinguishes an omitted roll
from an admitted identity. The named adjustment calendar and the elected
roll information policy apply to each trial.

The owner confirmed explicit elections on 2027-01-01. The
[Rust](../../../../finstack-quant/scenarios/tests/integration/horizon.rs),
[Python](../../../../finstack-quant-py/tests/test_scenarios_engine_parity.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/scenarios.test.mjs)
controls preserve the original +25 bp deposit observation. For the
181-day ACT/365F discount interval the factor change is
`exp(−0.0025 × 181 / 365) − 1 = −0.001238957884547443`
at the reported precision, independently evaluated with 70-digit
Decimal arithmetic. Serial and parallel scheduling are independent of
the financial method. A missing or null controls object or required
field is rejected. Only the model override and calendar selection
may be omitted. The original successful controls now pass the prior
method-specific budgets explicitly.

| Method | Native amount | Fraction of absolute P&L |
| --- | ---: | ---: |
| Parallel | 1 | 0.001 |
| Waterfall, original order | 0.01 | 0.00001 |
| MetricsBased | 10 | 0.01 |
| Taylor | 10 | 0.05 |

The
[scenario engine](../../../../finstack-quant/scenarios/src/engine/runner.rs)
retains the admitted pre-shock market for attribution, including its
fixing cutoff, volatility clocks and qualified hazard history.
The [portfolio scenario reducer](../../../../finstack-quant/portfolio/src/scenarios.rs)
passes that same pre-shock market through ordinary positions and
[composite primitives](../../../../finstack-quant/portfolio/src/attribution/engine.rs).
Each position keeps the prepared valuation stamps of the parent contract.
All four methods use the admitted pre-shock market for unfunded,
unpartitioned gross carry. The default scenario risk profile omits
generic Theta because its held-quote clock and expiry cap need not
match the scenario.

[Simulated attribution](../../../../finstack-quant/attribution/src/api.rs)
invokes the registered product pricing path with the requested model,
configuration and risk menu. It checks the instrument ID and effective
date and retains the available [registry provenance](../../../../finstack-quant/valuations/core/src/results/provenance.rs)
for both marks, including model, requested dates, declared dependencies,
scenario price override and metric bump policy. It adds the product's
[period cash](../../../../finstack-quant/valuations/core/src/metrics/period_cash.rs)
once. An inconsistent stamp, pricing error or failed cash or factor
reconciliation invalidates the request.

### Deferred valuation dependencies

On 2027-01-01 the owner deferred valuation work. The accepted requirements
in clause 2 and the gross-carry election above remain in force.
`settlement_cash` currently records the existing product's period cash.
That amount can use entitlement rather than payment dates and does not
prove the timing of each receipt, phase, or payment-date FX observation.
The separate value of detached unpaid claims is unavailable. In particular
the gilt above cannot be qualified from these inputs.

Product quotes can also differ from holder marks. A zero-hazard CDS
with a single USD 4,444.444444 premium payable on May 26, 2026 has
USD −3.473862265001 of holder carry between May 8 and May 15, by
discounting for 18 and 11 days at an annual discount factor of 0.96.
The existing valuation stamp does not distinguish a clean quote from
a holder mark. This is a reference for future qualification.

The existing prepared-valuation interface relies on its caller for the
identity of the issued deal, market, information cut and pricing services.
Two shares at USD 100 and one share at USD 200 both mark at USD 200.
A matching deal ID and date cannot rule out either substitution for a
single share worth USD 100. Full execution identity and state-bound
prepared reuse remain unverified. The supported lifecycle path is
limited to the observations exposed by each existing instrument.

### Residual and report admission

[Residual qualification](../../../../finstack-quant/attribution/src/result/analysis.rs)
compares native Decimal amounts and widened percentage products
inclusively, including the absolute-only rule at a zero headline.

The [Python binding](../../../../finstack-quant-py/src/bindings/scenarios/horizon.rs)
and [WASM facade](../../../../finstack-quant-wasm/src/api/scenarios/engine.rs)
share Rust's wire controls and checked result. Rust recomputes display
projections after validating action evidence, dates, amounts, factor
closure and the elected residual limits. The summary retains the nine
ordinary factors, cross-factor and residual contributions, and the
separate inactive reporting FX translation flag. Amounts in
`settlement_cash` and the endpoint marks are exact Money.

The [restoration checks](../../../../finstack-quant/scenarios/src/horizon.rs)
require one admissible price override across opening and closing stamps.
The decimal override must be finite and at least −1 at both endpoints.
The carry detail must match gross carry and omit all sublines. On a Waterfall
the price-only steps start at the opening mark, follow the selected order
without gaps and end at the closing mark. Each step must match its own
factor, with signed period cash added only to Carry. The
[net native changes](../../../../finstack-quant/scenarios/src/report/invalidation.rs)
after conditioning and the endpoint dependencies determine which active
factors cannot be omitted. The EUR 256 forward at unit spot and strike
remains worth zero under matched 10 bp shifts to both discount curves.
The required rates stage still runs. On the zero-rate USD bullet, receipt
of the first coupon or of both payments gives a price step of −5 or
−110 and an all-in Carry of zero in each case.

The [sensitivity checks](../../../../finstack-quant/attribution/src/result/sensitivity.rs)
use the producer's scalar, key-rate or repriced working. They check
first-order products and compensated sums, second-order row shape,
the market move shared by scalar delta and gamma, and the resulting
native factor totals. Key-rate curvature uses the producer's
[compensated shift aggregation](../../../../finstack-quant/attribution/src/metrics_based/shifts.rs).
Taylor combines terms per source before converting
to Money. Metric key rates sum products across curves before conversion.
Native `gamma_model_value` preserves the second-order amount before
Decimal rounding. The checks reject duplicate rows and inconsistent
amounts without a new reconciliation tolerance. These structural checks
cannot verify the original sensitivities or market data independently
of their pricing inputs. Source-backed replay remains a separate operation.

The [identity-roll control](../../../../finstack-quant/scenarios/tests/integration/horizon.rs)
uses a two-payment USD bond. Independent 84-digit Decimal arithmetic
gives opening `5 × 0.98 + 105 × 0.95 = 104.65`. After a 50 bp continuous
zero-rate shock, `5 × 0.98 × exp(−0.005) + 105 × 0.95 × exp(−0.01)`
gives `103.6330320645236566794`. The holding return is
`−0.009717801581235961`. The zero-day roll has no annual equivalent.
Both payments fall on Taylor key-rate nodes. Independent 84-digit
discounting at ±1 bp gives USD 104.62956201936619 and 104.67044201963382.
With the 50 bp delivery, the first central difference scaled by 25
gives −1.0220000066908334. The second difference scaled by 1,250 gives
0.005048750016676042. A separate call control uses spot 101, strike
100, two years, 25% volatility and zero rates and dividends. The
independent Black–Scholes premium on 100 shares is USD 1,460.7305044345444.
Delta and gamma both apply the USD 1 per-share movement.

The [non-flat volatility control](../../../../finstack-quant/scenarios/tests/scenarios/horizon_theta_parity.rs)
uses a European call on 100 shares with spot and strike USD 100 and zero
rates and dividends. The independent Black–Scholes expression
`10,000 × erf(σ × sqrt(T/8))` gives USD 1,403.162048013338 at two years
and 25%, then USD 796.5567455405795 at one year and 20%. The elected
constant-tenor roll produces no additional volatility shock. Applying
the old two-year quote at the new expiry would instead give
USD 994.7644966022577. Direct pricing on an unqualified stale clock
must fail under the [clock election](13-market-time-roll.md#accepted-amendment-on-volatility-clocks-2027-01-01).

The same call also tests an immediate 10% spot and 25% relative volatility
increase with all pairs enabled. Independent Black–Scholes values using
`erfc` give USD 2,025.9312807045433 with only the spot change,
USD 1,748.8488460304993 with only the volatility change, and
USD 2,378.1023073848437 with both. Subtracting the opening and joint
marks from the two one-shock marks gives the additive interaction
USD −6.48422866314. Both the elected pair policy and the sum of pair
amounts are checked on restoration. The producer's ordered pairs distinguish
default `Spot×Vol` from full-cross `Vol×Spot`. Relabeling the default
interaction as `Discount×Forward`, or the full-cross interaction as
`Spot×Spot`, fails even with the signed amount and sum untouched.
Market-only horizons hold instrument model parameters fixed, so a
nonzero model-parameter bucket or an interaction such as
`Vol×ModelParameters` also fails admission. Parallel and Waterfall check
individual buckets against the producer's opening factor declarations.
An internally balanced Waterfall cannot reassign the bond's 50 bp rates
effect to an undeclared credit factor. Parallel also checks interaction
labels. This call has no credit curve or index. Reassigning its spot
amount to credit or relabelling the interaction `Credit×Vol` fails even
though that pair appears on both menus. A zero first-order amount does
not exclude an interaction. A valuation stamp alone cannot distinguish
price from rate forwards or exclude undeclared FX and correlation exposures.

MetricsBased checks the declared inputs required for each nonzero move.
The registered FX cross-gamma calculators specifically require FX pair
declarations. For the same equity call, a 1% spot gain and a 4% relative
volatility increase move spot by one percentage point and volatility from
25% to 26%. Independent Black–Scholes marks at spots 101 and 99 and
volatilities 26% and 24% give USD 0.277833753565 per mixed unit by the
central four-corner difference. The corresponding `Spot×Vol` amount cannot
be reassigned to any of the five credit or FX pairs or to the unelected
`Rates×Vol` metric. Under [ATTRIBUTION-010 §5](../attribution/10-metric-other-factors.md),
both observed directions must match the experiment. A flat 25% surface
moves by one volatility point everywhere. On the original 20% and 25%
rows the same relative shock moves the first by only 0.8 points. The
unmatched interaction stays in residual with an explicit note. Both
surfaces give the two-year terminal value USD 1516.4952202088919.
The owner approved this pair of controls with the USD 1e−8 bounds.

The [portfolio reducer](../../../../finstack-quant/portfolio/src/attribution/engine.rs)
requires strict validation on simulated direct positions and composite
legs. A [Taylor control](../../../../finstack-quant/portfolio/src/attribution/tests.rs)
uses USD 100 and USD 110 share marks. The market lacks the declared
USD-OIS curve. One share and two half shares each have a USD 10 move.
Recorded attribution retains that move and flags the failed rate factor.
Simulated attribution rejects the missing factor.

The [Python chart](../../../../finstack-quant-py/finstack_quant/reporting/plots/_scenarios.py)
uses the engine's signed decimal contributions from the checked Arrow row.
It excludes inactive reporting translation. Its
[priced controls](../../../../finstack-quant-py/tests/test_plots_scenarios.py)
use the preceding European call, first with spot and volatility and then
with a third move of +10 bp in the continuous discount rate. Independent
Black–Scholes evaluation using the complementary error function gives
the following cash marks for 100 shares. The spot and volatility shifts
are relative increases of 10% and 25% respectively.

| Changes | At zero rates (USD) | At 10 bp (USD) |
| --- | ---: | ---: |
| Neither | 1403.1620480133383 | 1411.7724902971859 |
| Spot | 2025.9312807045433 | 2036.6823702106337 |
| Volatility | 1748.8488460304993 | 1757.1093525235078 |
| Both | 2378.1023073848437 | 2388.0680303392423 |

Each single-factor move equals the final mark less the mark reverting
that factor. For each pair, add both single-reversion marks and subtract
the final and joint-reversion marks. At the three-shock close these
interactions are USD −6.048797902287, −1.705216461391 and +0.785366551692.
The remaining third-order effect is USD −0.435430760852. On opening
capital, the signed combined interaction is −0.004966388466572469 and
the residual is −0.0003103210790718128, against total return
0.7019189150108353. The same USD 1e−8 and fraction 1e−11 absolute
allowances cover the CDF evaluations and signed differences.

The original presentation controls on USD 100 now take each exact cash
amount through the public normalizer. The historical sum of plotted
heights is replaced by fixed independent references for each bar and
the reconciled total of −0.042, retaining the absolute 1e−15 allowance.
The presentation checks retain both a one-cent rate move and the
suppressed USD 1e−14 credit movement. A mixed-currency bucket, invalid
attribution flag or substituted residual on an otherwise priced report
must fail before drawing. Standalone attribution charts still report
reconciliation flags.

The original [Python](../../../../finstack-quant-py/tests/test_risk_horizon.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/risk_horizon.test.mjs)
holding examples pass exact Money and the original civil dates to
`normalize_horizon_return`. A cent remaining on USD 1e16 is positive
growth of 1e−18. The holding ratio rounds to −1. Over 365 days a reported
annual equivalent of −1 would erase that positive balance, so the
owner approved a typed calculation error. Over 7,300 days the
annual equivalent is `10^(−18/20) − 1 = −0.8741074588205833`.
The existing 1e−12 absolute allowance is unchanged.

The [residual boundary control](../../../../finstack-quant/attribution/tests/attribution/types_pnl.rs)
separates USD 10 quadrillion from that amount plus one cent, which
binary64 alone cannot do. Independent checks of positive ending
capital of USD 0.01 on USD 10 quadrillion give an exact annual
return of `−0.999999999999999999` after 365 days, unrepresentable
without a false wipeout, and `−0.8741074588205833` after 7,300 days.

The [shared return calculation](../../../../finstack-quant/scenarios/src/horizon.rs)
accepts the opening Money mark, signed cash-aware P&L and opening and
closing civil dates. It compares the P&L with the negated opening mark
before dividing, even when the holding ratio will round to `−1`. The
same calculation guards execution, serialization and restoration.
The [independent boundary controls](../../../../finstack-quant/scenarios/tests/integration/horizon.rs)
use 80-digit Decimal powers. Growth of `1.1` over 366 days annualizes
to `0.09971358593414124`. From 2025-01-15 to 2124-12-22, 36,500 days,
a positive remainder of `1e−28` on an opening mark of one annualizes to
`−0.4751925397502274`. The same magnitude of excess loss leaves the
annualized return unavailable. A one-day tenfold gain exceeds the
binary64 annual range and a one-day 10% loss would round to a false
wipeout. Both are computation errors.

The one-day variance control illustrates the same representation limit
on a live position. Its opening and closing marks are USD 27,715.105937881825
and 14,008.034149081604, with no settlement. At 90-digit Decimal precision
the ratio to the power 365 is `6.857042242302506e−109`. Subtracting one
rounds to a false total loss in binary64. The owner approved the typed
calculation error in clause 6. The [variance controls](../../../../finstack-quant/scenarios/tests/scenarios/horizon_theta_parity.rs)
retain the independent one-day pricing, theta, settlement and gross
attribution checks for equity and FX variance, including USD
−13,707.07178880022 of P&L and zero cash, on the same rolled market.
All four-, five- and six-day horizon checks retain their original
monetary values and absolute allowances.

The owner also confirmed that unavailable returns are nullable and
invalid restored states fail admission. The Rust result exposes
read-only accessors and computes its summary once on construction.
Restoration checks the authoritative evidence and recomputes the
summary. Unavailable contributions and returns remain null in Arrow,
Python, WASM and JSON. Currency changes to P&L, carry, interaction
and residual fields are rejected before a result can be displayed.

The [production forward controls](../../../../finstack-quant/scenarios/tests/integration/horizon.rs)
replace hand-assembled reports while retaining exact marks and dates.
At zero rates and EURUSD parity, EUR 256 against USD 156, 256 or 356
opens at USD 100, 0 or −100. EUR gains of 1.953125% and 3.90625%
give USD 5 and 10. Losses of 39.0625%, 46.875% and 85.9375%
give USD −100, −120 and −220. This covers exact wipeout and both
excess losses, including the original holding return of −2.2. Literal
presentation inputs still exercise every original label of the
USD −44,208 explanation through the attribution formatter. The full
repriced option report also checks the displayed pair and total.

The observations below describe the original audit revision.

## Observed choice and rationale at the audit revision

Observed choice: construct a future shocked market through the scenario engine and delegate attribution to the shared attribution crate, then calculate returns from the resulting total P&L. The same instrument instance is used at both endpoints, so instrument-mutating scenario operations are rejected explicitly rather than silently omitted from attribution.

## Ordered calculation and selection

Resolve an optional named calendar strictly and validate the scenario up front; unknown IDs or invalid specs error before running. Clone the t0 market and invoke `ScenarioEngine::apply_with_fixing_instrument` with no statement model, no instrument inventory, and the target instrument as `extra_fixing_instrument` so crossed fixings are projected through the exact same time-roll pipeline without running carry valuations. Statement operations therefore remain unsupported through the missing-model path.

Build `AttributionRequest` from the original t0 market/date and completed t1 market/date. Use engine configuration and recalibration provider through `PricingOptions`, `ExecutionPolicy::Parallel`, and `DEFAULT_STRICT_VALIDATION` (`true`). `AttributionMethod` is caller-selected and defaults to `Parallel`; Waterfall, MetricsBased and Taylor variants are delegated. Execution parallelism and the economic Parallel attribution method are separate choices. The returned attribution must stamp `pv_t0` and `pv_t1`; these become initial/terminal values without duplicate endpoint valuations. The attribution kernels, residual allocation and approximation controls belong to [attribution methodologies](../attribution/README.md).

## Return formulas and units

`total_return = attribution.total_pnl.amount / initial_value.amount` is a decimal return. It is NaN if currencies differ or the initial mark is zero/negative. Factor contribution uses the same positive-initial-value/currency gate and divides the requested factor's P&L by that initial mark; liability returns are deliberately undefined here rather than sign-inverted.

A positive actual calendar-day horizon yields `annualized_return=(1+R)^(365/days)-1`. Missing/nonpositive horizon, nonfinite return, `R<-1`, or nonfinite exponentiation yields `None`. Exactly `R=-1` yields `Some(-1)`. No business-day annualization, explicit fee/funding adjustment or external-flow time weighting is added. Total return uses attribution's cashflow-aware total P&L, not a freshly inferred `PV1/PV0-1` identity.

`summary()` converts nonfinite ratios to `None` for JSON/null and returns factor contributions for the nine factors in `default_waterfall_order`. Cross-factor P&L and residual are present in the underlying attribution result but are not separate entries in that summary map. Consequently the summary factor map alone need not sum to total return. Currency is the initial-value currency. `HorizonBreakeven::to_table` prepends `shift_bp` before the columns of `HorizonResult::to_table`.

## Evidence, limitations and alternatives

Owning source: [horizon.rs](../../../../finstack-quant/scenarios/src/horizon.rs); shared method declarations [attribution result](../../../../finstack-quant/attribution/src/result/mod.rs), [factor order](../../../../finstack-quant/attribution/src/waterfall.rs). Inspected horizon unit tests assert no-op P&L, factor-plus-residual reconciliation, formula ratio, invalid/negative/zero-denominator handling, total-loss annualization, named-calendar shifts, one endpoint pricing each, and `HorizonBreakeven::to_table` column ordering. A floating horizon test compares terminal value across all four attribution methods to the same engine-generated market: cross-method plumbing evidence, not independent pricing accuracy.

Approximation methods can leave material residual on large shocks. A full factor-plus-residual summary, liability/exposure-normalized returns, or money/time-weighted portfolio returns are distinct alternatives. No alternate return convention is adopted.

## Follow-up tracking

Implementation reconciliation and production qualification are tracked
in the [scope follow-ups](../FOLLOW_UPS.md#scenarios).
