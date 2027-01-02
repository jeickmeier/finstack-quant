# SCENARIOS-004: FX percentage shocks, cross-rate diagnostics and price scalars

- Decision status: **Accepted 2026-11-15 — complete frozen FX pair shock, cross-rate advisory and checked equity scalar package.**
- Implementation status: **Implemented in the scenario adapters, core quote state and host entry points.** See the reconciliation evidence below.
- Validation status: **Scoped controls and independent review completed.** Directional and cross FX controls, exact equity target admission, currency checks and signed boundary cases passed. A 20% reduction on 100 shares priced at USD 100 gives USD 8,000, checked through both hosts.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for frozen FX and checked equity scenario shocks

1. **Apply one frozen shock to an ordered FX pair.** Require distinct
   currencies, finite percentage `p > −100` and an explicit point-date FX
   policy at the scenario's effective date. Convert `p/100` once to the
   core fractional bump. Reject a nonzero input lost to zero on conversion.
   Validate a literal zero through the same lookup and frozen admission.
   Apply the pair shock across retained dates and policies, multiplying
   the requested direction and dividing an independently supplied reverse
   from its own baseline. Hold unrelated supplied quotes fixed. Use the
   same admitted frozen result for diagnostics and publication.
   [Accepted FX shock rules](../core-conventions/013-fx-resolution-and-shocks.md#accepted-decision-fx-resolution-state-and-relative-shocks).

2. **Compare affected direct crosses in the reference scope.** With
   a configured pivot, check each affected directed non-pivot pair once,
   in deterministic order. Its own pair or one of its two pivot legs must
   be the shocked pair in either orientation. Compare the winning
   explicitly supplied directed rate at the reference date and policy
   with the two-leg product on the same candidate. Include eligible
   matrix and frozen provider quotes and their scoped pins. Exclude
   shadowed and synthetic fallback quotes. Use same-scope core authority
   for the pivot legs and require a finite positive product.

3. **Warn on a dimensionless discrepancy.** For direct rate `D` and
   implied cross `I`, warn when `|D−I|/max(D,I)>1e−8`. A missing or
   unrepresentable comparison has an unavailable outcome. No configured
   pivot or eligible comparison makes the check inapplicable. Preserve
   the reported post-shock observation and leave quotes untouched.
   A failed required FX lookup, freeze or application aborts the scenario.
   [Relative-difference formula](https://www.itl.nist.gov/div898/software/dataplot/refman2/auxillar/reldif.htm) ·
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

4. **Require exact price-qualified equity targets.** Use one typed path
   for direct and hierarchy actions. Admit Money prices and explicitly
   price-qualified numeric scalars on the required security, share and
   currency basis. Require nonnegative spot. Reject missing or wrong-kind
   targets and protected fixing keys even for zero shocks or wipeouts.
   Reject duplicates within a target list. Separate authored operations
   compound in order.
   [Accepted equity spot rules](../valuations-equity-and-composition/02-spot-and-carry.md#accepted-decision-for-checked-cash-equity-valuation-and-dividend-carry) ·
   [Accepted hierarchy binding](03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

5. **Apply a checked equity factor and report the actual effect.** Require
   finite `p ≥ −100`. Literal `−100` gives zero in the original type and
   currency. Near the lower boundary form the positive factor as
   `(100+p)/100`. Use the accepted checked Decimal multiplication for Money
   and checked finite arithmetic for numeric scalars. Carry the requested
   percent, exact target and typed before-and-after values. Distinguish
   a valid unchanged quote from a failed action. Record 017 owns the
   report representation.
   [Accepted scalar arithmetic](../core-market/scalar-series-and-fixings.md#accepted-decision-validated-values-literal-sampling-and-qualified-exact-fixings) ·
   [Accepted Money precision](../core-conventions/012-money-decimal-precision.md#accepted-decision-monetary-precision-rounding-and-currency-identity) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- Starting from EUR/USD `1.20` and USD/JPY `150`, a `+10%` EUR/USD
  shock gives an implied EUR/JPY `198`. A supplied direct `180` stays
  fixed and gives a relative discrepancy of `1/11`. A `−5%` shock gives
  `171` and discrepancy `1/20`.
- Starting from independent A/B `2` and B/A `.6`, a `+10%` A/B
  shock gives `2.2` and `6/11` respectively.
- Two `−60%` equity shocks produce `100 → 40 → 16`. Decimal
  `123.4567 × 1.10` is `135.80237`. The represented percentage
  immediately above `−100` gives a positive factor near `1.4211e−16`
  through the near-boundary formula.

## Observed choice and rationale at the audit revision

Observed choice: explicit FX pair and price-scalar operations scale the selected quote by `1+pct/100`. They do not translate a currency-wide macro shock into a globally consistent FX system or generate factor covariance. Consecutive percentages compound, for example two -60% price changes retain 16% of the original level.

## Historical domain and ordered algorithm at the audit revision

FX pairs require distinct currencies and finite `pct>-100`. When the context carries an `FxMatrix`, the adapter builds the bumped matrix once, runs `post_shock_triangulation_warnings(&FxMatrix)` on it (iterating explicit quotes touching either shocked currency, excluding identity and pivot-leg pairs, comparing direct vs `rate(from,pivot)*rate(pivot,to)` with relative tolerance `1e-8*max(1,|direct|,|implied|)`), and emits `ScenarioEffect::UpdateFx` so the bump is not computed twice; when `fx()` is `None`, it falls back to `MarketBump::FxPct` so core emits the missing-data error.

The diagnostic does not alter other direct quotes, choose an arbitrage-free spanning tree, or certify every cross. With triangulation disabled, no consistency diagnostic runs.

Price-scalar operations first look up each exact ID in the price collection, then emit `PriceBump`; the effect path uses `MarketContext::apply_price_multiplier_in_place` with the near-boundary factor `(100.0 + pct) / 100.0` (and bit-exact `-100.0` wipeout to zero), rejecting non-finite or collapsed positive multipliers. Missing IDs produce `UnresolvedTarget` warnings (target kind `equity`) and are not counted; an ID with leading or trailing whitespace or a duplicate ID in one operation is rejected at validation. `MarketScalar::Price` retains currency and `Unitless` retains scalar representation. Exactly -100% is valid for prices and yields zero; the FX lower boundary is strictly positive.

## Controls, alternatives and evidence

FX snapshot/quote resolution, reciprocal handling and checked scaling are shared core behavior documented in [FX resolution and shocks](../core-conventions/013-fx-resolution-and-shocks.md). The engine's typed price path prevents an identically named curve from receiving the equity shock.

Owning source: [adapters/fx.rs](../../../../finstack-quant/scenarios/src/adapters/fx.rs), [adapters/equity.rs](../../../../finstack-quant/scenarios/src/adapters/equity.rs), [effects.rs](../../../../finstack-quant/scenarios/src/engine/effects.rs). Inspected FX tests construct EUR/USD, USD/JPY and EUR/JPY and assert warnings at implied 198 after +10% and 171 after -5%; these are arithmetic/diagnostic fixtures. [Namespace regressions](../../../../finstack-quant/scenarios/tests/scenarios/market_shock_targets.rs) locate colliding-ID protection. No independent market scenario calibration is established.

The December 2026 implementation previewed its FX diagnostic on a separate capture
from the applied shock. The 2026-12-22 review reported progress on clauses 2 and 3. It read
matrix and provider quotes and their in-scope pins from the shocked matrix,
skips shadowed quotes, checks only crosses the shock can affect and uses the
relative tolerance. It reports a cross once when both directions are off. The
live equity wipeout passes the same fixing-key check as the ordinary price
bump, and validation rejects a repeated equity ID.

## Relationship to the accepted generic scalar boundary

[CORE-MARKET-12](../core-market/scalar-series-and-fixings.md#accepted-decision-validated-values-literal-sampling-and-qualified-exact-fixings)
owns checked generic transforms. The scenario adapter converts its relative
price intent to a literal factor and retains the price source's financial
domain and accepted Money Decimal arithmetic.

## Implementation reconciliation

The [FX adapter](../../../../finstack-quant/scenarios/src/adapters/fx.rs)
passes the authored point-date policy and effective date into
[`FxMatrix::with_observed_bump`](../../../../finstack-quant/core/src/money/fx/matrix.rs).
The reference rate and replacement share one frozen input. The engine publishes
that replacement. Matrix and provider scopes preserve both independent rates.
Generated opposite directions carry provenance through capture and restore.
An explicit shock can pin a previously implied pair in the requested direction.
An unshocked fallback and the generated opposite are excluded from direct
diagnostics. At a given date and policy, a higher-priority quote in either
orientation excludes lower scopes. The winning scope contributes each
independently supplied direction. A failed leg or invalid product produces an
unavailable outcome.

The [equity adapter](../../../../finstack-quant/scenarios/src/adapters/equity.rs)
uses the exact listing and share-class key for both direct and hierarchy
actions. Monetary prices carry their own currency. A binary64 per-share price
must be associated with its currency by
[`insert_equity_quote`](../../../../finstack-quant/core/src/market_data/context/insert.rs)
or the corresponding typed scalar. Both representations use a
`PriceScalar` target. The numeric price has its own accessor and cannot
supply a dimensionless dividend yield, volatility or model parameter.
Generic numeric observations lack the required price association. A missing selected identifier aborts the scenario. The
[typed deliveries](../../../../finstack-quant/scenarios/src/report/changes.rs)
retain both price states, or the two frozen FX states, the policy, date,
rates and directed comparisons. [Report admission](../../../../finstack-quant/scenarios/src/report/prices.rs)
checks the transitions, warning sequence, authored percentages and target order.

[Production-path controls](../../../../finstack-quant/scenarios/tests/scenarios/market_shock_targets.rs)
exercise the independent reverse at 6/11, separate policies, unchanged unrelated
quotes, missing and overflowing pivot legs, exact zero and a lost subnormal
request. Scaling the 180 and 198 rates by `1e-12` preserves the discrepancy
`1/11`. Its reverse independently quoted at `5e9` differs from the pivot
product `1/(1.98e-10)` by `1/100` in relative terms. The smallest represented
percentage above −100 leaves `2^-46` on an initial spot of 100. Further
controls cover Decimal precision, wipeout, protected fixings, invalid price
bindings, rollback and restoration of altered quotes.
[Core FX tests](../../../../finstack-quant/core/tests/money/money_fx.rs)
exercise quote provenance after restoration and replacement. Replacing a
source in one store and scope retires the dependent generated reverse under
the same write lock. For USD/EUR at 2 shocked up 10%, replacing 2.2 with
4 produces an inverse of 0.25. An independently supplied reverse is retained.
[Python](../../../../finstack-quant-py/tests/test_scenarios_engine_parity.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/scenario_admission.test.mjs)
use an explicit period-end pin and the 198 cross, 1/11 discrepancy, 100 → 40 → 16
and exact CAD 135.80237 controls.

The new equity quote also needs explicit dispatch in the existing
[scalar reader](../../../../finstack-quant/valuations/core/src/instruments/pricing/market_inputs.rs),
[basket reader](../../../../finstack-quant/valuations/src/instruments/basket/pricer.rs)
and [cash equity](../../../../finstack-quant/valuations/equity/src/spot/types.rs).
The [consumer check](../../../../finstack-quant/scenarios/tests/scenarios/market_shock_targets.rs)
uses one EUR 100 share after a 20% loss. Its EUR 80 price requires an FX
source for USD reporting. At USD 1.25 per EUR it is USD 100. Valuation
methodologies and product qualification remain with the valuation PR.

## Follow-up tracking

Closed on 2027-01-01 after [scoped verification](README.md#verification-results)
and independent review against the reconciliation baseline. The
[register](../FOLLOW_UPS.md#scenarios) retains product dependencies.
