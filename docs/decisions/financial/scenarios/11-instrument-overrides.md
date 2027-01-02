# SCENARIOS-011: Instrument price/spread override routing and composite traversal

- Decision status: **Accepted 2026-11-15 — complete exact selectors, checked price and spread overrides, composite routing and atomic effects package.**
- Implementation status: **Partial.** The scenario layer checks the selector, default bond route, composition, staged traversal and effect records. Valuation work for §§2–5 is deferred by request.
- Validation status: **Partial.** Scenario controls and independent calculation references are listed below. Valuation-dependent checks remain open.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked scenario instrument overrides

1. **Use exact selectors.** Admit a nonempty duplicate-free set of exact
   typed instrument kinds and match any member. Alternatively admit a
   nonempty map of metadata predicates and require every pair to match
   the same instrument. Metadata keys and values use exact case-sensitive
   comparison. Keys must be nonblank. An empty value differs from a
   missing value. Reject duplicate raw JSON or host predicate keys before
   materialization as a map. Missing inventory, zero matches and an
   unsupported selected occurrence are distinct errors, including at zero.
   [Accepted scenario specification](01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

2. **Apply the relative price multiplier once to the signed mark.**
   Require finite percent `p ≥ −100`. Compose factors `1+p/100` in
   scenario order and retain the canonical decimal shock. Compute the
   near-wipeout factor stably and check accumulation and representation.
   Reject overflow, loss of required nonzero values and positive factors
   that would encode as a full wipeout. An explicit `−100%` gives zero
   after the selected base valuation succeeds. Apply the accumulated
   factor once through the shared valuation boundary. Standalone quote
   and accrual measures use their own bases.
   [Accepted valuation lifecycle](../valuations-framework/pricing-lifecycle.md#accepted-decision-for-checked-valuation-dispatch-and-lifecycle).

3. **Bind spreads to the qualified settlement Z-spread route.**
   Require the actual selected bond Discounting dispatch and an explicit
   qualified Z center. Add signed bp changes in action order and convert
   the total once to annual decimal before adding it to that center.
   Use the elected cash path, source clock, compounding and settlement
   carry. Reject an absent center, a conflicting price pin or an
   unsupported route. Zero preserves the qualified center. OAS, credit
   and contractual coupon changes have separate operations or owners.
   [Bond model contract](../valuations-bonds/03-pv-models.md) ·
   [Settlement spread law](../valuations-bonds/12-spread-quotes.md).

4. **Stop at the first match on each composite branch.** Traverse
   top-level inventory order followed by authored leg order. A matched
   composite receives one aggregate price multiplier. A matched spread
   target requires an admitted route at that node. Descend through
   unmatched composites and validate the full tree under the sizing
   owner's eight-level and 64-occurrence limits. Preserve frozen
   quantities, signs, sizing inputs and sizing authority. Equal repeated
   IDs within a tree must have equal effective definitions. Reuse the
   admitted replacement across selected occurrences. Fail if a branch
   stop would leave conflicting definitions within a tree.
   [Composite sizing and identity](../valuations-equity-and-composition/23-composite-sizing.md).

5. **Reconcile the adjusted headline and breakdown.** Use the same
   valuation tree, quantities, FX and applicable multipliers for the
   headline and its contributions. Price each selected aggregate with
   its own multiplier once. Measures of the adjusted mark use the same
   adjustment at every repricing endpoint. Contractual cash and frozen
   holdings use their contractual and sizing bases.
   [Composite valuation](../valuations-equity-and-composition/24-composite-valuation-history.md).

6. **Publish checked effects atomically.** Remove metadata fallback
   and silent child decode or re-encode skips. Stage and validate the
   full candidate before publication. Record operation, root and leg
   path, requested units and actual before-and-after override. Count
   represented changes, distinguish valid identities and deduplicate
   affected roots for repricing. Monetary P&L requires an actual
   reprice. Rust owns admission and errors across Python and WASM.
   Record 017 owns the report and replay representation.
   [Accepted execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- Two `−60%` price actions leave `0.4²=0.16` of the signed mark.
  A mark of `−100` becomes `−16`. Two price actions of
  `−99.99999999999999%` leave a positive factor whose binary64
  decimal-shock encoding rounds to `−1`. The latter must fail.
- With settlement at valuation, one payment of 105 after one year,
  a continuous 3% curve and a 100 bp Z center, two `+25 bp` actions
  move the center to 150 bp. The dirty value changes from
  `105 exp(−.04) = 100.882891` to `105 exp(−.045) = 100.379736`.
- If a parent's mark is `2 × 10 + 50 = 70`, a `+10%` multiplier
  on the first child composite makes its contribution `22` and
  the parent mark `72`.

## Execution evidence

The [selector and traversal adapter](../../../../finstack-quant/scenarios/src/adapters/instruments.rs)
matches exact typed keys or every metadata predicate, including literal
empty strings. A selected node stops descent. The engine validates the
complete opening and candidate definitions, including shared IDs across
stopped branches. A conflicting definition, unsupported target or empty
match aborts the staged operation. [Report restoration](../../../../finstack-quant/scenarios/src/report/envelope/snapshot.rs)
checks ordered occurrences and arithmetic, continuity between actions
and each final stored override. The [effect count](../../../../finstack-quant/scenarios/src/report/actions.rs)
counts changed occurrences. Repricing uses unique changed root indices.

The adapter admits bond spreads only for the default Discounting model,
with an explicit finite settlement Z quote and the [bond owner's support
check](../../../../finstack-quant/valuations/fixed-income/src/bond/types/traits.rs).
A literal zero center is valid. An omitted center fails even for zero bp.
The support check excludes exercise rights, assigned credit curves and
competing price drivers. Checking the kernel actually selected by a
valuation caller remains a valuation responsibility.

The adapter composes price actions using [exact decimal inputs](../../../../finstack-quant/core/src/decimal.rs)
before storing each new decimal shock. A +10% gain followed by a −10%
loss leaves a decimal shock of −0.01. For USD 10¹⁶ positions in either
an equity or a zero-interest deposit the expected mark is exactly
USD 9,900,000,000,000,000.

[Portfolio scenario valuation](../../../../finstack-quant/portfolio/tests/portfolio/integration_scenarios.rs)
sizes the published Money and [translates it once](../../../../finstack-quant/portfolio/src/fx.rs)
at the admitted FX rate. A short 50% position in USD 10¹⁶ + 1 par
has a native value of USD −5,000,000,000,000,000.50. The FX-only
control moves EUR per USD from 0.5 to 0.375. Its EUR value changes
from −2,500,000,000,000,000.25 to −1,875,000,000,000,000.1875,
a gain of 625,000,000,000,000.0625. The native amount stays fixed.

[Instrument regressions](../../../../finstack-quant/scenarios/tests/shocks/instrument_shocks_test.rs)
retain the five-year USD 1,042,071.3955709524 unquoted opening valuation
and USD 997,683.2594318239 after +100 bp from an explicit zero center,
each within USD 0.000001. An independent 60-digit calculation uses
five USD 50,000 coupons on days 364, 729, 1094, 1461 and 1825, plus
USD 1,000,000 on the last date. Let `t` be days divided by 365,
`a = −ln(.96)`, `b = ln(.96/.82)/4` and `g = 4(a−b)/5`.
Integrating the two Hagan–West forward segments gives
`−ln D(t) = at + gt(1−t²)/8` through year one. After year one set
`x = (t−1)/4` and use `−ln D(t) = a + 4[bx + gx(1−x)(1−x/2)]`.
Discounting each payment at `D(t)` and then at
`[D(t)^(−1/t) + .01]^(−t)` gives USD 1,042,071.39557095250
and USD 997,683.25943182385 respectively.

For the one-year example above, an additional
−5% price adjustment gives USD 95.36074881285172. Two such positions held under
a +10% parent give USD 209.79364738827377. These references use
offline high-precision exponential evaluation.
[Composite controls](../../../../finstack-quant/scenarios/tests/scenarios/composite_shocks.rs)
exercise the USD 72 case above and rollback on a partially selected repeated ID.
[Python](../../../../finstack-quant-py/tests/test_scenarios_engine_parity.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/scenarios.test.mjs)
cover ordered −60% transitions and their serialized evidence.

## Deferred valuation checks

The examples below preserve the approved financial requirements and
independent reference amounts. Valuation edits and the associated new
valuation-only tests were withdrawn from this batch at the user's
request. These examples do not establish implementation or validation.

Enforce the actual selected model for settlement Z shocks, including
raw repricing. Check the compounding and clock on the semiannual and
ACT/365F leap-day cases. On the one-year example, the +1 bp endpoint
difference is `0.95 × 105 × [exp(−0.0451) − exp(−0.045)]`, or
USD −0.009535598093434168. The two-bond parent should have CS01 of
USD −0.02097831580555517. Standalone quote measures must retain their
own basis even if the mark is wiped out.

Keep native and reporting values before the parent adjustment and
show each adjusted contribution separately. In the USD 72 example,
the two child legs must contribute +220 and −198, with the other
holding still at +50. Preserve quantities on each primitive path.

The approved clarification of §5 requires a replacement composite price
to agree with the selected held legs before parent scaling. The registry
must check instrument, date, currency and base amount, including a replacement's
raw amount when supplied. Raw repricing also requires that reconciliation.
A wipeout cannot make a mismatched base acceptable.
Preserve the original USD 80 headline against +100 and −90 as a rejection
case. A matching USD 10 replacement on those holdings gives USD 7.50 at
−25%, with adjusted contributions of +75 and −67.50. The USD 80 replacement
against +100 and −20 gives USD 60, with adjusted contributions of +75 and
−15. Both retain a short delta of −1 in underlying units. These amounts
follow directly from the signed unit quantities and a parent factor of 0.75.

Registered raw composite pricing must go through the same selected child
registry as Money valuation. An absent equity pricer two levels down must
fail on both paths. A nested control holds two lots of the +100 and −90
pair, marked up 50%, and one short lot of a +1 and +99 pair. The pre-parent
mark is USD −70, and a 25% parent loss leaves USD −52.50. Also verify that the selected equity pricer handled all four leaves.

The approved reporting boundary for §§4–5 applies one arithmetic rule to
[all composite holdings](../../../../finstack-quant/valuations/src/instruments/composite/instrument.rs).
Each leaf resolves its own price adjustment first. Money enters at its
exact stored amount and a raw model at its shortest round-trip decimal
spelling. Signed coefficients and scales must
retain the exact amount through frozen quantities, each ordered FX edge,
nested netting and the parent multiplier. Each parent checks that the
adjusted primitive contributions sum to the adjusted signed aggregate
before publication. A raw endpoint rounds the aggregate once to nearest-even
binary64. Money rounds half-even at its greatest fitting scale. A displayed
intermediate below that scale can be zero while its live holding remains
nonzero. Repeated primitives net before rounding. Two USD 10⁻²⁸ paths
scaled by 1.5 each display USD 2 × 10⁻²⁸. Their exact combined value is
USD 3 × 10⁻²⁸. The rounded displays are not the reconciliation inputs.
[Portfolio primitive reporting](../../../../finstack-quant/portfolio/src/primitive.rs)
must retain these exact contributions through signed holdings and FX. Ten
units show USD 1.5 × 10⁻²⁷ per path and USD 3 × 10⁻²⁷ in aggregate.
A short ten units reverses both paths and the net while gross stays
positive at USD 3 × 10⁻²⁷.

A [basket of embedded instruments](../../../../finstack-quant/valuations/src/instruments/basket/types.rs)
must validate each child's pricing route before using its mark. Two USD 20
shares give USD 40. Supplying even zero basis points of settlement spread
to the equity fails because it has no such pricing input. A basket holding
a par deposit for USD 10¹⁶ + 1 with a −25% parent change gives
USD 7,500,000,000,000,000.75. Its nearest binary64 endpoint is
7,500,000,000,000,001 after scaling.

The separate price-shock control also requires exact signed lot sizing.
A short 50% position in USD 10¹⁶ + 1 par at
0.8 EUR per USD opens at EUR −4,000,000,000,000,000.40. A −25% price
change leaves USD −3,750,000,000,000,000.375 native, or
EUR −3,000,000,000,000,000.30. The exact gain is EUR 1,000,000,000,000,000.10.

On a zero curve, two
zero-rate deposits starting on the valuation day have only redemptions
left in holder value. Long USD 10,000,000,000,000,001 less short
USD 10,000,000,000,000,000 leaves USD 1. A −25% parent adjustment
leaves USD 0.75, with contributions +7,500,000,000,000,000.75 and
−7,500,000,000,000,000. A USD 0 replacement fails the base check.
Two lots of this adjusted pair plus one million equity units of USD
10⁻³⁰, all scaled by 10⁶, give USD 1,500,000.000000000000000001.
A short USD 10¹⁶ deposit and a long USD 10¹⁶ equity remain exactly
offset at −90%, −0.6666666666666666 in decimal and a residual factor
of 10⁻¹⁶. The middle case gives USD 3,333,333,333,333,334 per side.
Rounding the factor before multiplication adds USD 0.50 to the equity.
For a +0.3333333333333333 decimal change, each adjusted magnitude is
USD 13,333,333,333,333,333. Rounding the equity to binary64 at this
edge would lose USD 1 and create a loss on an exactly balanced book.
A raw kernel must apply the exact factor to the unrounded binary64
mark, then round the product once. A long USD 10¹⁶ + 1
deposit and USD 2 of equity under −90% give USD 1,000,000,000,000,000.30.
A scalar result rounds this once to USD 1,000,000,000,000,000.25,
the nearest multiple of 0.125 at that magnitude.

The [valuation lifecycle](../../../../finstack-quant/valuations/core/src/instruments/lifecycle.rs)
must apply price changes in checked Decimal arithmetic to Money-based values.
The [Money owner](../../../../finstack-quant/core/src/money/rounding.rs)
must form one plus the canonical decimal change's shortest round-trip spelling
before scaling the signed amount. For −0.9 applied to USD 10¹⁶ the exact
result is USD 10¹⁵. Adding one in binary64 first would lose USD 0.20.
A model that supplies an unrounded mark must pass it through the registry to
the same lifecycle. A signed USD 10⁻³⁰ unit mark would otherwise round
to zero before the holding quantity or price change reaches it. A factor
of 10⁶ gives USD 10⁻²⁴. Two million-unit lots held under a +100% parent
give USD 4 × 10⁻²⁴. The same result is required when the action doubles
the underlying equities instead. Two single units under that same equity
shock give USD 4 × 10⁻³⁰ in raw pricing. Returning Money for this final
adjusted amount must fail because no nonzero Decimal can represent it.
The intermediate unit mark can round to zero for display because the
valuation tree must retain its unrounded value when calculating held lots.

Composite theta must separate signed contractual cash from the adjusted change in remaining
mark. For five USD 100,000 advances on January 3, 2024, the January 2
to January 9 cash is USD −500,000. Each deposit's mark changes by
`102250[D(174)−D(181)] + 100000 D(1)` where `D(n)=exp(−.04 n/365)`.
Offline high-precision evaluation gives USD 100,065.969011297303.
Four of the five holdings have a +50% child mark and the parent is
shocked −25%, so the effective mark quantity is 5.25. Theta is then
USD 25,346.337309310842. A parent wipeout leaves the cash alone.
A calibrated credit bond
requires zero PV, DV01, parallel CS01 and every quote bucket after
a wipeout. The prepared hazard path must apply the price multiplier.

## Observed choice and rationale at the audit revision

Observed choice: attach scenario shocks to instrument pricing overrides rather than mutating contractual cashflows or repricing instruments immediately. Type filters match `InstrumentType`; attribute filters require every supplied key/value pair to match metadata, case-insensitively. The engine requires an inventory before any mutation, but an empty inventory is permitted.

## Ordered algorithm and units at the audit revision

Convert input price percentage using `(100.0 + pct) / 100.0` (with bit-exact `-100.0` wipeout); spread stays in basis points. Existing optional price shock defaults to zero and accumulates fallibly, rejecting malformed pre-existing negative price factors (`scenario_price_shock_decimal < -1.0` or non-finite) and invalid shocks (`pct < -100.0` or non-finite), preserving exact wipeout (`-1.0` / `-100%`), and rejecting non-finite outputs, overflow, positive-factor collapse to zero, and any positive residual factor whose `1 + scenario_price_shock_decimal` reconstruction loses more than `1e-9` relative accuracy (including single near-wipeout shocks such as `(-100.0_f64).next_up()`). Spread shocks add `old+bp`. The direct price route requires mutable pricing overrides. The spread route additionally requires `scenario_spread_shock_supported()`; mere possession of an override object is insufficient.

Traverse each top-level instrument in order. If it matches, update that root and stop descending this branch. If it does not match and is a `CompositeInstrument`, clone the composite, materialize each embedded leg from its canonical representation, recursively apply matching child shocks, serialize changed children back into the cloned leg specification, and replace the root if any serialized child changed. This retains resolved leg quantities and other composite state; it does not rebalance positions to offset a stressed mark. The outcome counts changed top-level inventory entries, not the number of matched nested leaves.

An unsupported match (no pricing overrides for a price shock; `scenario_spread_shock_supported()` false for a spread shock) is left unchanged, is not counted as changed/applied, and emits `InstrumentShockNotApplied` naming the instrument. Nothing is written to instrument metadata. A type or attribute filter that matches no instrument emits `UnresolvedTarget`.

## Failure, report limits and alternatives at the audit revision

Composite child materialization errors and missing canonical reserialization support fail the operation and name the composite and leg. A matching root avoids descendant inspection entirely. Recursive mutations operate on a cloned composite, and the engine publishes the inventory only after every market operation succeeds. Shock accumulation rejects malformed pre-existing negative price factors (`< -1.0` or non-finite), invalid price shocks (`< -100%` or non-finite), non-finite results, overflow, positive-factor collapse at the `-100%` boundary, and residual factors that cannot be reconstructed within `1e-9` relative accuracy in `scenario_price_shock_decimal`.

Alternatives include requiring support and rejecting unsupported matches, applying a pure post-valuation price multiplier, or rebuilding contractual spread fields. They differ in pricing/Greek semantics and should not be silently interchangeable. Attribute filtering uses metadata only; tags or economic dependency discovery do not implicitly participate.

## Historical evidence

Owning source: [adapters/instruments.rs](../../../../finstack-quant/scenarios/src/adapters/instruments.rs), [instrument dispatch](../../../../finstack-quant/scenarios/src/engine/instrument_shocks.rs). Inspected unit tests assert two -60% price losses retain 16%, two +25bp spread shocks produce +50bp, descendant shocks preserve quantities, and a matching composite root leaves children unshocked. [Warmed-composite regressions](../../../../finstack-quant/scenarios/tests/scenarios/composite_shocks.rs) locate nested-cache refresh and retained-state checks. These are routing/composition invariants; actual support and spread repricing remain instrument-family responsibilities.

## Follow-up tracking

Implementation reconciliation and production qualification are tracked
in the [scope follow-ups](../FOLLOW_UPS.md#scenarios).
