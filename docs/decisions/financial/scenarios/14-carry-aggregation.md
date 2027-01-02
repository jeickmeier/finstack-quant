# SCENARIOS-014: Realized-forward carry and per-currency failure-isolated aggregation

- Decision status: **Accepted 2026-11-15 — complete optional carry, comparable marks, settlement timing and native aggregation package.**
- Implementation status: **Partial.** Carry election, strict endpoint requests, signed slot sizing, deliverable FX legs, checked row admission and typed coverage are in place. General settlement and holder-basis qualification remain open.
- Validation status: **Independent settlement-phase, signed sizing and currency arithmetic checks completed.** Rust and host checks exercised native FX swap cash, strict endpoint failures and signed holdings after the valuation deferral. Product cash and holder coverage remain open.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked scenario roll carry and native aggregation

1. **Elect optional carry explicitly.** An advancing roll with carry
   elected requires supplied inventory. An explicitly empty inventory
   produces a complete empty measurement. An admitted equal-date roll
   produces identity evidence without pricing or cash collection.
   Measure after the admitted roll and any elected horizon requote,
   before subsequent scenario shocks.
   [Accepted time roll](13-market-time-roll.md#accepted-decision-for-checked-scenario-time-rolls-and-horizon-replay).

2. **Price comparable endpoints through the shared executor.** Use
   strict PV-only pricing with distinct opening and rolled states and
   the elected model, pricing options, configuration and provider.
   Both signed marks use the same currency and a comparable economic
   holder basis. Include detached unpaid claims in the closing mark
   or an explicit bridge. Admit terminal zero only when the product
   establishes that every cash, delivery and other claim is extinguished.
   [Shared executor](../../architecture/0046-portfolio-execution-operational-contract.md#decision-and-scope) ·
   [Holder valuation](../valuations-framework/carry-theta-breakeven.md#accepted-decision-for-checked-horizon-theta-carry-and-breakeven).

3. **Count signed settlement cash once.** Use the complete qualified
   ledger from the same scenario path as the closing claim. Include
   opening-date cash when opening PV includes it and closing-date
   cash when closing PV excludes it. Both ex-cash cuts use
   `(open,close]`; both cum-cash cuts use `[open,close)`.
   Resolve mixed cuts independently. Payment date and entitlement
   govern inclusion. Identify any excluded opening acquisition by
   event identity. PIK and write-downs remain balance events.
   [Cash settlement and principal effects](../core-conventions/015-cashflow-semantics.md#accepted-decision-cash-settlement-principal-effects-and-accrual-metadata).

4. **Measure native-currency carry at the actual inventory size.**
   Add `PV_close−PV_open` in the mark currency and nominal signed
   cash in its native currencies. FX conversion, funding,
   reinvestment and annualization belong to separate elected
   measures. Each inventory slot is one instrument at embedded
   size, identified by slot and instrument ID. Repeated IDs remain
   distinct. A portfolio carry result requires actual position
   IDs and owner-qualified signed sizing applied once to both
   marks and every cash item.
   [Position sizing owner](../portfolio-execution/01-position-sizing-and-validation.md).

5. **Commit all currency contributions for each row together.**
   Collect indexed outcomes from the shared executor and fold them
   serially in inventory order. Use canonical cash-event order
   and checked Money arithmetic. If admitting a row fails in
   any currency, discard its contributions in every currency.
   [Money arithmetic](../core-conventions/012-money-decimal-precision.md).

6. **Expose coverage and typed failures.** Distinguish skipped,
   identity, complete and incomplete outcomes, with requested,
   successful and failed counts. Retain row identity, endpoint
   marks, nominal cash by currency and typed failure stage. An
   optional carry-row error excludes the full row and leaves a
   subtotal of admitted rows. Required roll, fixing, replay and
   publication errors abort the scenario. Rust owns the financial
   result across Python and WASM. Record 017 owns the wire.
   [Atomic execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- Ex-cash marks of `100` and `95`, with settlement cash of
  `12` at opening, `3` between cuts and `4` at closing,
  give carry `95−100+7=2`. With cum-cash opening and
  closing marks, the calculation is `99−112+15=2`. The
  mixed cuts give `99−100+3=2` and `95−112+19=2`.
- Opening USD 100, closing USD 98 and period cash of USD 3
  and EUR 2 give carry of USD 1 and EUR 2. Separate lots
  of `+2` and `−0.5` yield combined carry of USD 1.50
  and EUR 3 after applying the signed scales.
- A row adding USD 2 and EUR 0.01 to prior totals of USD 100
  and EUR `10²⁸` loses a minor-unit digit in the EUR addition.
  The checked row fails and both prior currency totals survive.

## Implementation evidence and independent controls

[Carry measurement](../../../../finstack-quant/scenarios/src/adapters/carry.rs)
records opening and closing product marks, period cash, contribution
currencies and failure stage for each inventory slot. The
[roll adapter](../../../../finstack-quant/scenarios/src/adapters/time_roll.rs)
requires inventory when carry is elected on an advancing roll.
It runs carry before later shocks. The two endpoint requests use
[strict pricing](../../../../finstack-quant/attribution/src/api.rs)
with the same model and configuration and a separate provider for
each distinct market. The integration with master at `91fc5882d1`
uses the full requested horizon, including for contracts whose last
payment falls inside the roll. The earlier last-payment cap and its
separate conditioned markets were removed by the valuation change.

[Portfolio execution](../../../../finstack-quant/portfolio/src/scenarios.rs)
supplies a position ID and a signed Decimal scale for each occurrence.
Each staged row enters the totals only after every checked currency
addition succeeds. The EUR minor-unit failure above exercises that
boundary. The [coverage records](../../../../finstack-quant/scenarios/src/report/carry.rs)
distinguish identity, skipped, complete and incomplete measurements.
Complete means that every submitted slot returned an admitted result
under the current product APIs. Broader economic qualification remains
open as described below.

The owner approved strict endpoint rejection for the unregistered wrapper
in the [adapter tests](../../../../finstack-quant/scenarios/src/adapters/tests/time_roll.rs).
An unknown pricer excludes the slot with an opening-price failure and
incomplete coverage. The registered BOND1 control still requires USD
0.18053327502791205 for the slot and the total within 1e−10. This preserves
the Hagan–West discounted USD 5 and 105 payment check on the admitted path.

The owner approved replacing the native FX conversion-failure expectation
with separate native and converted controls on the original inputs. For the
[FX swap](../../../../finstack-quant/scenarios/src/adapters/tests/time_roll.rs),
the 2–9 January 2024 roll crosses the 5 January exchange of EUR +1,000,000
against USD −1,100,000. The 5 July reversal exchanges at 1.12 USD per EUR.
Spot is 1.14 at both marks. With ACT/365F and identical log-linear curves,
a 40-digit Decimal calculation using `D(n) = 0.96^(n/365)` gives
`V0 = 40000 D(3) − 20000 D(185) = 20396.14168499281342` USD and
`V1 = −20000 D(178) = −19605.78275335776898` USD. Native carry is
EUR +1,000,000 and USD −1,140,001.9244383506. The EUR amount is exact.
The USD budget of 1e−8 covers binary64 discounting and cancellation on
million-unit legs. A request for converted payment cash still fails without
the 5 January FX quote.

The [FX forward control](../../../../finstack-quant/scenarios/tests/integration/time_roll_carry_test.rs)
places settlement on the cum-cash closing date. Its USD 20,000 value
remains in the closing mark and cash is empty. A seven-day ACT/365F
roll under the same discount law gives USD 15.651623792585223 carry.

The [portfolio sizing case](../../../../finstack-quant/portfolio/src/tests/scenarios.rs)
applies +2 units and −50 percentage points to a forward deposit, including
the signed draw. The same deposit dates and rates anchor the
[host inventory](../../../../finstack-quant/scenarios/tests/data/roll_inventory.json)
with two repeated IDs and an unpriceable EUR deposit between them.
The 50-digit Decimal deposit calculation uses ACT/360 for 91 days,
giving USD 101,137.50 at maturity. Discounting gives
`V0 = 101137.50 D(93) − 100000 D(2) = 113.36415558389296` and
`V1 = 101137.50 D(86) = 100169.38912060981`. After the USD 100,000
draw, embedded carry is USD 56.024965025919419. The existing USD
56.02496502593567 control differs by about 1.63e−11, within its original
1e−6 budget. It remains unchanged. At signed size 1.5 the portfolio earns
USD 84.03744753887913. The host cases expect USD 112.04993005183884
for the two admitted embedded units. Each new control permits 1e−8 USD
for binary64 discounting and cancellation on six-figure operands.
[Position sizing](../../../../finstack-quant/portfolio/src/position.rs)
uses one exact Decimal multiplier for settlement cash, both marks and the
native portfolio revaluation, including the integer immediately above 2⁵³.

The owner approved replacing the historical binary64 position round trip
in the [exact Money control](../../../../finstack-quant/portfolio/tests/portfolio/numerical_stability.rs)
and [shared host fixture](../../../../finstack-quant/portfolio/tests/fixtures/host_parity.json).
The historical Scenarios qualification before integration used the
simple redemption factor. Both deposits run from 15 January to 15 July 2025, 181 days at 4%
ACT/360. The admitted binary64 simple redemption factor
`1 + 0.04 × 181/360` is `1.0201111111111112`. For the flat continuously
compounded ACT/365F curve, `exp(−r × 181/365)` gives the admitted discount
factors `0.9803598150999601`, `0.9798737845872578` and `0.9810893129269539`
at 4%, 4.1% and 3.85%. Independent 76-digit Decimal products of notional
and those two factors round half-even to 22 fractional digits for these
96-bit amounts. Each scenario subtracts the initial position marks before
adding the two changes. Wire strings omit trailing zeros.

| USD measure | USD 1 million deposit | USD 2 million deposit | Total |
|---|---:|---:|---:|
| Opening | 1000075.9402703038291542057867 | 2000151.8805406076583084115733 | 3000227.82081091148746261736 |
| +10 bp P&L | −495.8051263466462987582678 | −991.6102526932925975165356 | −1487.4153790399388962748034 |
| −15 bp P&L | 744.1688388477864870664735 | 1488.337677695572974132947 | 2232.5065165433594611994205 |
| Historical opening | 1000075.9402703039 | 2000151.8805406077 | 3000227.8208109116 |
| Historical +10 bp P&L | −495.8051263467 | −991.6102526933 | −1487.41537904 |
| Historical −15 bp P&L | 744.1688388477 | 1488.3376776956 | 2232.5065165433 |

For the [position reconciliation](../../../../finstack-quant/portfolio/src/scenario_reconciliation.rs),
the independent +10 bp marks are USD 999580.1351439571828554475189 and
USD 1999160.2702879143657108950377. The −15 bp marks are
USD 1000820.1091091516156412722602 and USD 2001640.2182183032312825445203.
Unit quantity and identical native and reporting currencies make each mark
the unit, native and reporting amount. Stressed totals are respectively
USD 2998740.4054318715485663425566 and USD 3002460.3273274548469238167805.
The two holding changes reconcile exactly to each headline change.

### Approved separate principal and interest controls

The deposit implementation on `91fc5882d1` discounts the two obligations
separately. The days, quotes, discounts and holdings above are unchanged.
The admitted interest fraction is `0.02011111111111111`. Two independent
Decimal calculations (92 and 110 digits) discounted the principal and
the interest separately, rounded interest PV to 24 decimal places and
combined them with half-even rounding to the 22 places available at this
magnitude. The owner approved the following exact Money controls for
Rust and both hosts. The pre-integration checks above retain the history.
Master's position conversion through binary64 previously gave totals of
USD 3000227.8208109112, −1487.4153790399 and 2232.5065165433.

| USD measure | USD 1 million deposit | USD 2 million deposit | Total |
|---|---:|---:|---:|
| Opening | 1000075.9402703037409218224277 | 2000151.8805406074818436448553 | 3000227.820810911222765467283 |
| +10 bp mark | 999580.135143957094666806906 | 1999160.270287914189333613812 | 2998740.405431871284000420718 |
| −15 bp mark | 1000820.1091091515273432340967 | 2001640.2182183030546864681935 | 3002460.3273274545820297022902 |
| +10 bp P&L | −495.8051263466462550155217 | −991.6102526932925100310433 | −1487.415379039938765046565 |
| −15 bp P&L | 744.168838847786421411669 | 1488.3376776955728428233382 | 2232.5065165433592642350072 |

The historical rows reproduce conversion of each mark through binary64
even at unit size. The [WASM matrix](../../../../finstack-quant-wasm/tests/facade/portfolio_parity.test.mjs)
uses fixed numerical controls for both positions and both shocks. Dividing
the exact +10 bp total by the exact opening total gives
`−0.00049576747763038719958…`. The existing matrix and return tolerances
are unchanged. The full wire comparison still requires exact Money strings.

The [Rust inventory case](../../../../finstack-quant/scenarios/tests/integration/time_roll_carry_test.rs),
[Python case](../../../../finstack-quant-py/tests/test_scenario_carry.py)
and [WASM case](../../../../finstack-quant-wasm/tests/facade/scenario_carry.test.mjs)
use the shared deposit inputs. They check the repeated identifiers,
rejected slot, successful subtotal and failure attribution on the wire.

The [portfolio scenario entry points](../../../../finstack-quant/portfolio/src/scenarios.rs)
restate dated records at the opening valuation cut before applying a
scenario. Native and JSON batches share one restated opening book and
one base valuation. On 8 January 2025, a 10 January discharge and
13 January publication stamp cannot remove the outstanding payment.
The [dated-record controls](../../../../finstack-quant/portfolio/src/tests/scenarios.rs)
use USD 1 million times `63 × [ln²(111/110)+ln²(112/111)] − 0.01`.
Independent 77-digit Decimal discounting over two ACT/365F days gives
USD 227.153751845615 at 4% and USD 227.141305405694 at 5%, a change
of USD −0.012446439922. The original USD −0.0124464399 reference
and 1e−6 absolute tolerance cover both batch paths.

### Outstanding valuation dependencies

The owner deferred changes to product valuations. The following
requirements of this decision therefore remain open. These examples
give independent qualification targets for the outstanding work.

- **Native settlement and payment boundaries.** Deliverable FX forwards
  and swaps expose their signed principal exchanges through
  [native settlements](../../../../finstack-quant/cashflows/src/traits.rs).
  Other products still use [period cash](../../../../finstack-quant/valuations/core/src/metrics/period_cash.rs)
  in mark currency. That route can convert foreign cash before the
  scenario sees it and can recognize a coupon at detachment. A complete
  signed payment ledger, acquisition identity, contingent exercise,
  delivered positions and path-dependent settlements remain unqualified.
  On 27 January 2025, four days before payment, the retained GBP 2 million
  gilt coupon is worth GBP 1,999,105.4714579776 under the discount law
  above. It belongs in the closing claim with no cash yet settled.
- **Comparable holder marks.** The existing product marks can retain a
  moving clean-quote rebate. At zero default, the 8–15 May 2026 buyer
  position on USD 10 million at 100 bp has 16 ACT/360 days due on
  26 May. Discounting the USD 4,444.444444444444 liability for 18 and
  11 days gives carry of USD −3.473862265001. The T+3 rebate change
  alone adds USD 1,943.357404570194. This issue extends to nested
  holdings, which also require exact signed sizing at every edge.
- **Terminal cash and the requested close.** The former last-payment cap could
  precede discharge. The 23 May 2026 Saturday CDS maturity above is
  three days before the actual coupon payment. At maturity the liability
  is worth USD 4,442.953480173316. A close after 26 May needs nominal
  cash and zero remaining liability. The historical capped theta parity
  case does not qualify this distinction. A mark adjustment must also
  leave contractual cash unaffected. One share exercised at USD 110
  against USD 100 pays USD 10 even after a 100% markdown.
- **Hypothetical exercise and held components.** The owner approved
  explicit hypothetical action and payment under
  [equity option record 06 §6](../valuations-equity-and-composition/06-option-lifecycle.md#accepted-decision-for-checked-equity-option-exercise-and-settlement).
  The 1–8 January 2025 hypothetical option control is USD −0.01639616681222833
  within 1e−6. Its approved explicit 4 January exercise at USD 110
  and same-day USD 1,000 payment require a deferred product API.
  Master rejects reliance on a future recorded exercise in this roll.
  Its listed futures tests likewise require official settlement prices.
  The historical synthetic equity futures controls (USD −9709.47578687128
  for July and −3990.4183671123974 for March) and VIX zero depended on
  generated settlement marks. They cannot qualify actual discharge.
  Nested components also need their own
  observation and volatility states, isolated from future actuals.

### Same-day FX forward settlement after integration

The owner approved paired 11–18 June 2025 checks with identical dates,
notionals, FX and discounting. The USD 20,000 claim discounts to
USD 19,984.3483762074 at opening. Explicit pending settlement leaves
the claim in closing PV, no period cash and USD 15.651623792585223
carry. The ordinary clean close leaves zero PV. It delivers EUR 1 million
and pays USD 1.12 million. Subtracting the opening mark gives native
carry of EUR 1 million and USD −1,139,984.3483762074. Both USD controls
retain the absolute 1e−6 tolerance.

## Observed choice and rationale at the audit revision

Observed choice: the time-roll report measures realized-forward mark change plus cash received/paid over the interval. It keeps currencies separate and excludes an instrument completely if either endpoint valuation or its cashflow collection fails. This prevents a partial cashflow-only row from contaminating the total.

## Ordered formula and aggregation

For each inventory instrument in input order, compute `PV0=instrument.value(original_market,t0)` and `PV1=instrument.value(rolled_market,t1)`. Subtract with checked `Money`; mismatched currencies or arithmetic failure reject the row. Collect `instrument.dated_cashflows(original_market,t0)` and include only payment dates satisfying `t0<date<=t1`. Sum flows by their own currencies, then add them to the PV-difference currency map:

`Carry_c = 1[c=PV_currency]*(PV1-PV0) + Σ CF_c(date), t0<date<=t1`.

No discounting, reinvestment or funding charge is added to cashflows in this report. No currency conversion is applied; a multi-currency instrument can contribute separate cashflow currencies alongside its PV currency. Notional/position size is whatever the instrument's value and cashflow methods already embed; the scenario inventory contains no separate position quantity multiplier.

Instrument rows are evaluated with the shared ordered parallel map and folded serially in the original order. For each row, aggregate into a clone of the running currency totals and commit only if every currency addition succeeds. On failure, discard the entire row and retain prior totals. Use checked `Money` additions throughout; there is no f64 compensated portfolio sum at this adapter layer.

## Failure semantics and report interpretation

Failures distinguish t0 valuation, t1 valuation, PV subtraction, cashflow collection and aggregation. Successful rows and totals omit failed instruments, while `failed_instruments` retains ID/reason and the engine creates `TimeRollInstrumentFailed` warnings. Empty/no inventory produces empty totals, not an estimated portfolio carry. Duplicate instrument IDs are not aggregated by ID: rows follow inventory entries, and totals include each entry.

**Execution boundary:** `RollMarkets` threads the engine's `PricingOptions` (active configuration and recalibration provider, via `ScenarioEngine::pricing_options()`) and caches capped markets in `capped_cache`. Both opening marks (`pv_old`) and rolled marks are priced through `instrument.price_with_metrics(..., markets.pricing_options.clone())` over inventory in an ordered fold.

The as-of/market roll still commits when only row calculations fail. Callers must inspect completeness before treating `total_carry` as whole-portfolio P&L. Date-boundary inclusion prevents counting the same coupon twice across adjacent intervals, but telescoping also depends on instrument state/fixing consistency across the successive market rolls.

## Evidence and alternatives

Owning source: [adapters/time_roll.rs](../../../../finstack-quant/scenarios/src/adapters/time_roll.rs). Inspected `cashflow_failure_excludes_instrument_from_carry` asserts empty successful rows/totals and the retained failure reason. The interval and ordered-fold rules above are implementation evidence; no boundary or cross-target determinism checks were executed; [time-roll integration](../../../../finstack-quant/scenarios/tests/integration/time_roll_test.rs) locates instrument-level carry comparisons. These are identity/lifecycle evidence; using the same instrument valuation kernel at both endpoints is not independent price validation.

Frozen-market theta, funded/reinvested total return, position-weighted portfolio carry, and base-currency aggregation are alternative measures. Their results should not be labeled as this raw report without explicit conversion. No quantity, FX or reinvestment policy is added here.

## Follow-up tracking

Implementation reconciliation and production qualification are tracked
in the [scope follow-ups](../FOLLOW_UPS.md#scenarios).
