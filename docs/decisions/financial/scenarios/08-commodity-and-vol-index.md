# SCENARIOS-008: Commodity percentage curves and volatility-index point shocks

- Decision status: **Accepted 2026-11-15 — complete commodity relative-percent and volatility-index point shock package.**
- Implementation status: **Partial.** Typed relative-price and absolute-point delivery implemented. Positive live futures marks are deferred to the valuation PR. See [implementation evidence](#implementation-evidence).
- Validation status: **Independent signed commodity, zero index level and interpolated delivery calculations verified.** The zero strip and the live futures mark require distinct checks. The baseline product accepts zero.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for typed commodity and volatility-index scenario shocks

1. **Use dedicated operations and exact source bindings.** Commodity
   shocks use relative percent. Volatility-index shocks use absolute
   index points. Retire commodity `bp` and additive-percent dispatch.
   Bind the exact kind, ID, asset or index series, quotation basis,
   units and delivery convention. Use the same checked Rust operation
   for direct and hierarchy routes. Validate active targets even
   for zero requests.
   [Accepted level sources](../core-market/price-curves.md#accepted-decision-explicit-level-pillars-and-parameter-shocks) ·
   [Accepted scenario hierarchy](03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

2. **Scale commodity prices algebraically.** Apply `P'=P(1+p/100)`
   at a selected direct pillar. Admit zero and signed or sign-reversing
   results where the retained interpolation and source domain support
   them. Literal `−100%` produces zero under that same admission.
   Log-linear interpolation requires strictly positive pillars.
   Use checked arithmetic and refuse a required nonzero result lost
   to zero.
   [EIA evidence of negative WTI futures prices](https://www.eia.gov/TodayinEnergy/detail.php?id=43495).

3. **Add volatility-index points and admit eligible zero levels.** Apply
   the signed point increment to the selected level. Reject negative
   and nonfinite levels. A zero level is eligible on a source whose
   interpolation admits it. A log-linear source rejects a zero pillar.
   The futures product retains its positive live-mark requirement
   and exact official settlement authority.
   [Accepted futures marks and settlement](../valuations-equity-and-composition/05-vol-index-and-listed-options.md#accepted-decision-for-checked-volatility-index-futures-and-listed-futures-options) ·
   [Cboe VX specifications](https://www.cboe.com/tradable_products/vix/vix_futures/specifications).

4. **Elect direct parameter changes or evaluated delivery.** Parallel
   acts on all original pillars. Exact-node targets select their
   original pillars. Evaluated delivery uses the requested move of
   the pre-action interpolated level and the selected adjustable
   pillars, local rank and native residual check of record 006.
   Preserve the original grid, clock, interpolation, tails and source
   identity. A supplied time-zero pillar is an ordinary parameter.
   Retire near-zero spot synchronization. Observed spot, fixings and
   settlement retain their respective authorities.
   [Accepted scenario node delivery](06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery).

5. **Apply source admission and report actual delivery.** Retire the
   hardcoded commodity warning outside `[−80%,+200%]`. Report requested
   units, exact targets, actual before-and-after levels, valid no-effects
   and applicable inverse residuals. Publish through the checked
   scenario transaction. Retain applicable construction history and
   require fresh qualification before replaying a changed source.
   Record 017 owns the report representation.
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- A commodity level of `−10` under a `+10%` shock becomes `−11`.
  Under `−150%` it becomes `5`. A `−100%` shock on `17`
  produces exact zero where the source admits it.
- Linear volatility-index pillars `15,20` become `0,5` under a
  `−15` point shock. A log-linear rebuild rejects that zero pillar.
- Log-linear volatility-index pillars `1,4` have midpoint `2`.
  A parallel one-point pillar move gives midpoint `sqrt(10)`.
  An evaluated midpoint move of one point gives target `3`; with the
  left pillar fixed, the admitted solution sets the right pillar to `9`.

## Relationship to accepted level-source boundaries

[CORE-MARKET-08](../core-market/price-curves.md#accepted-decision-explicit-level-pillars-and-parameter-shocks)
was accepted on 2026-11-08: no automatic spot anchor, explicit native/relative
source-parameter shocks with original-coordinate weights, scalar domain checks
and frozen dated reuse. This scenario record carries the selected commodity
and volatility-index units through that source boundary. Evaluated node
delivery follows [record 006](06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery).

## Implementation evidence

[Curve dispatch](../../../../finstack-quant/scenarios/src/adapters/curves.rs)
uses the same typed operations after hierarchy selection. It preserves the
source grid, clock, calendar, interpolation and tails. A supplied origin is
an ordinary pillar. There is no synthesized spot. Commodity percentage
delivery uses [checked scaling](../../../../finstack-quant/core/src/math/units.rs).
Index changes use native points. The original
[level owner](../../../../finstack-quant/core/src/market_data/term_structures/price_curve.rs)
admits signed prices and nonnegative index levels subject to interpolation.
[Action evidence](../../../../finstack-quant/scenarios/src/report/curves.rs)
includes the full before and after states, including unchanged parameters.

Per [CORE-MARKET-08](../core-market/price-curves.md#scope-and-accepted-authority),
asset, quotation basis, currency or physical units and the delivery rule
belong to the contract and convention resolution. A standalone curve action
selects only the exact typed source ID. It never infers product terms from
the name. The [commodity forward](../../../../finstack-quant/valuations/exotics/src/commodity/commodity_forward/types.rs)
consumes its named projected delivery curve at maturity unless a contract
quote or delivery observation takes precedence. The
[index future](../../../../finstack-quant/valuations/equity/src/vol_index_future/types.rs)
consumes the designated strip and requires official final settlement at
cutoff. A 15-point reduction from 15 gives a valid zero strip level.
The current product also returns zero as a live mark. Enforcement of the
strictly positive live mark and the related valuation-only regression
are deferred to the valuation PR by owner direction on 2027-01-01.
Source-level checks retain the exact zero control.
A curve scenario cannot certify that externally supplied terms correspond
to an exchange's actual quotation or delivery conventions.

[Rust controls](../../../../finstack-quant/scenarios/tests/shocks/curve_invariants_test.rs)
exercise the WTI and VIX contract boundaries, a future-only BUS/252 strip
with 20 NYSE business days from 2025-01-02 to 2025-02-03, sign reversal
and the zero boundary under linear and log-linear interpolation.
[Python](../../../../finstack-quant-py/tests/test_scenario_curve_coordinates.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/scenarios.test.mjs)
exercise the signed, literal zero and flat single-request examples above.
Evaluated requests follow the amended [record 006](06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve).

## Observed choice and rationale at the audit revision

Observed choice: commodity stress scales forward prices relatively, while volatility-index stress adds index points. The same price-curve storage supports both, but typed getters and distinct operation variants prevent their units from being conflated.

## Domain and ordered calculation

Commodity `CurveParallelBp` treats its `bp` field as a percentage, so `10` means `P'(t)=1.10*P(t)`, not ten basis points. It verifies a commodity price curve, emits an additive/Percent `BumpSpec`, and warns outside [-80%,+200%]. The range is hardcoded and checks authored percentages alone. Node requests use each pair's numeric value as percent, [resolve](06-node-delivery-solve.md) them and, under `Interpolate`, evaluate the [linear shock curve](06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve) at every pillar, multiply pillar levels and rebuild with preserved metadata. If the first pillar is within `1e-12` of zero, its new level also becomes spot; otherwise existing spot is retained. The final builder validates the resulting curve. There is no separate commodity percentage floor in scenario validation.

Volatility-index parallel shocks require a `PriceCurveKind::VolIndex` curve and finite points. Preflight the minimum among spot and pillars: a finite minimum plus shock must be strictly positive. Add the same absolute points to every knot and spot, rebuilding under the original ID.

Volatility-index node shocks resolve tenor coordinates, evaluate the shock curve at every pillar under `Interpolate` (one pillar per node under `Exact`), add those point changes, and reject each nonpositive resulting level. `rebuild_price_levels` synchronizes spot only when the first knot is effectively zero. A requested tenor outside the knot range warns; pillars beyond it take its size flat.

## Failure, alternatives and evidence

No volatility-futures convexity, commodity carry re-estimation, dynamic convenience yield, or stressed storage cost is computed. Rate and commodity shocks therefore need separate specification if a joint macro story requires both. Interpolator reconstruction moves off-pillar levels with the pillars; a shock curve is not a no-arbitrage proof. Price positivity/negative-price support is inherited from the curve kind's own builder.

Owning source: [adapters/curves.rs](../../../../finstack-quant/scenarios/src/adapters/curves.rs); shared price-curve economics in [price curves](../core-market/price-curves.md). Inspected inline tests assert commodity +10% at all knots and spot, isolated exact-node movement, a single interpolated +10% node moving every level, preserved vol-index metadata and rejection of zero index levels. The two-node shock-curve fixture in [pillar regressions](../../../../finstack-quant/scenarios/tests/scenarios/market_shock_targets.rs) covers linear/log-linear/cubic-Hermite index interpolation. These are formula/contract evidence, not independent market calibration.

Absolute commodity price changes, relative volatility-index changes, or shifts of a calibrated commodity process are alternate shock definitions. No runtime choice changes here.

## Follow-up tracking

Implementation reconciliation and validation work are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#scenarios).
