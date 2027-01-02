# SCENARIOS-007: Native hazard intensity shocks and exact CDS quote replay

- Decision status: **Accepted 2026-11-15 — complete native intensity, exact CDS replay and explicit replay-election package.**
- Implementation status: **Open.** Scenario delivery is implemented in the worktree. Single-name accrual on default requires [resolution](#open-single-name-accrual-on-default-discrepancy).
- Validation status: **Independent native bucket and one-period hazard-versus-spread calculations verified.** The existing single-name controls reproduce a different accrual assumption from CREDIT-12. Rust quote, replay, restoration and repeated-target tests passed under the current pricing convention. The unchanged WASM Recovery01 case passed after the live fit correction. The single-name accrual decision remains with the valuation PR.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for native hazard shocks and exact CDS scenario replay

1. **Elect native intensity or CDS par-spread replay explicitly.** Retire
   the scenario-wide `HazardBumpMode`, `FirstOrderShift` and the
   spread-to-intensity conversion through loss given default. Preserve
   the exact hazard source and elected basis through direct and hierarchy
   dispatch. Bind at the action's execution point.
   [Accepted hazard risk](../core-market/hazard-quotes-and-risk.md#accepted-decision-explicit-cds-observations-hazard-risk-and-recovery) ·
   [Accepted hierarchy selection](03-hierarchy-resolution.md#accepted-decision-for-typed-scenario-hierarchy-expansion-and-overlap).

2. **Apply native moves to original intensity parameters.** Convert signed
   intensity bp to annual decimal intensity on the original source clock.
   A parallel move applies to every parameter. An individual target names
   an exact positive segment end. Sample accepted triangular weights at
   the original ends and retain the segment boundaries and constant tail.
   Keep recovery unchanged. Validate the whole request, including zero,
   and require finite nonnegative resulting intensities. Native shocks
   require neither discounting nor a recipe. An actual change preserves
   construction history and invalidates prior replay qualification.
   [Accepted intensity representation](../core-market/hazard-survival.md#accepted-decision-explicit-intensity-sources-and-local-probability-evaluation) ·
   [Accepted replay provenance](../core-market/calibration-provenance.md#accepted-decision-lossless-construction-records-and-request-time-replay-qualification).

3. **Qualify the original fit and bind the target market independently.**
   Reproduce original observations on their immutable source market with
   the original bound CDS terms, conventions, recovery and typed
   dependencies. Fit the elected action on the actual staged target
   market after preceding rate actions. Require an explicit typed
   discount binding. Retire currency-prefix and sole-curve guessing and
   target-market substitution for the original source.
   [Accepted hazard replay](../calibration-framework/21-hazard-quote-replay.md#accepted-decision-for-qualified-hazard-quote-replay-and-publication).

4. **Apply exact par-risk moves together in one refit.** Retain observed
   par quotes, fixed coupons, signed upfront observations and their
   settlement basis. Derive applicable par-risk inputs on the declared
   clean or dirty basis using the checked CDS pricer. Admit parallel
   moves or exact quote IDs, verified recipe indices or uniquely
   resolving literal contractual maturities. Reject missing, duplicate
   or ambiguous targets, invalid resulting quotes and nonzero moves
   rounded away. Retire approximate tenor matching and off-pillar
   splitting.
   [Accepted CDS quote settlement](../calibration-framework/07-cds-materialization.md#accepted-decision-for-single-name-cds-calibration-and-quote-settlement) ·
   [ISDA converter specification](https://cdsmodel.com/assets/cds-model/docs/ISDA%20Standard%20CDS%20Contract%20Converter%20Specification%20-%20Sept%204%2C%202009.pdf).

5. **Preserve the elected replay action, including at zero.** A zero-bp
   par-risk center fits the par-risk inputs. A dependency-only replay
   fits original forms and values and can change the curve on a changed
   discount state. Frozen-intensity recovery and original-quote recovery
   replay are separate elections. Require an explicit horizon requote
   with the accepted dated survival checks. Neither a later spread
   action nor an attached recipe elects it.
   [Accepted deal and horizon replay](../calibration-framework/22-hazard-deal-and-horizon.md#accepted-decision-for-deal-overrides-and-horizon-hazard-replay).

6. **Publish the admitted curve and evidence together.** Require
   complete quote repricing and applicable curve checks after replay.
   Advance replay lineage only with an admitted matching construction
   record and fit report. Preserve exact targets, requested and represented
   moves, monetary or rate basis as applicable, and typed failures.
   Use request-local caches on registered immutable market states.
   Publish through the accepted scenario transaction and retain report
   evidence under record 017.
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Accepted replay cache](../calibration-framework/23-recalibration-cache.md#accepted-decision-for-exact-request-local-recalibration-caching) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- With native ends at years 1 and 3 and intensities `.02,.05`, a
  `+100` intensity-bp triangle centered at 2 with ends 0 and 4 has
  weight `.5` at both ends. The intensities become `.025,.055`
  and the tail stays at `.055` beyond year 3. The exact individual
  parameter target at year 2 is absent.
- In a stylized one-year CDS with unit discount, surviving premium,
  year-end protection settlement, no accrual on default, opening
  survival `.98` and recovery `.40`, the par spread is
  `.6(1−q)/q` for survival `q`. A `+25` intensity-bp move gives
  about `+15.325271` par bp. Delivering `+25` par bp requires about
  `+40.750192` intensity bp.

## Observed choice and rationale at the audit revision

Observed choice: ParCDS shocks default to quote-space recalibration with a lossless recipe. `FirstOrderShift` is an explicit alternative using the credit-triangle approximation. A curve's displayed par-spread samples do not substitute for the underlying calibration recipe. Reusing a provider allows replay caching without silently changing the economic shock definition.

## Ordered calculation and inputs at the audit revision

Both modes require an existing hazard curve and a validated finite `QuoteBump` (parallel bp or tenor/bp pairs).

For **FirstOrderShift**, a zero bump clones the base curve without needing recovery below one. Otherwise require `LGD=1-R>0`, convert each requested spread bp to hazard bp by division by LGD, and call direct hazard-rate bump methods. The resulting change in decimal intensity is `Δλ=bp*1e-4/(1-R)`. Core validates nonnegative/capped finite hazards; tenor shocks apply to their resolved hazard segment and repeated targets add. Direct reconstruction removes stored calibration/par-quote provenance that would be stale. A `HazardSpreadFirstOrder` warning accompanies nonzero shifts. No discount curve is selected in this branch, even if a supplied ID would be missing.

For **SolveToPar**, the discount curve is the operation's `discount_curve_id`, which must exist in the market. Validation rejects a ParCDS operation (direct, node or hierarchy) without it, naming the field; no curve is inferred from a currency prefix of the hazard ID or from the set of discount curves in the market (amended 2026-12-21, owner decision: every discount curve is explicit). The `DiscountCurveHeuristic` warning is removed.

Create `HazardRecalibrationRequest` from the current hazard, retained source-market snapshot, current target-market snapshot, selected discount ID and `SpreadBump`. `doc_clause`, CDS convention and deal quote overrides are unset, so the provider/recipe supplies them. The engine refreshes the retained source after rebuilding that hazard. Calibration algorithm, quote conversion, solver tolerances and cache identity belong to the provider, not this adapter.

Node shocks first use [tenor resolution](06-node-delivery-solve.md). Under `Interpolate` every positive hazard pillar takes the value of the [linear shock curve](06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve) at its time, sent as an exact quote-pillar target; an exact native pillar remains the pillar-only route, subject to recipe quote mapping.

## Limits and alternatives at the audit revision

Rate-before-credit order affects the target discount market while retaining the appropriate original hazard calibration source. Direct hazard shifts do not certify a corresponding CDS price change, and the approximation grows sensitive as recovery approaches one. A later switch to solve-to-par may fail because a first-order shift removed its recipe. The whole composed scenario must choose one hazard mode.

The audit identified target-market substitution, approximate tenor
splitting and inferred horizon requoting from a later credit action
or an attached recipe. Discount inference was removed on 2026-12-21.

## Evidence at the audit revision

Owning source: [adapters/curves.rs](../../../../finstack-quant/scenarios/src/adapters/curves.rs), [engine/runner.rs](../../../../finstack-quant/scenarios/src/engine/runner.rs). [Hazard quote/risk record](../core-market/hazard-quotes-and-risk.md) documents core distinctions. Inspected [par_cds_bump.rs](../../../../finstack-quant/scenarios/tests/scenarios/par_cds_bump.rs) asserts `old_hazard+0.0025/(1-R)` for +25bp in first-order mode and a direction-of-change check for default replay. Inline tests reject display par spreads without a lossless recipe. Roll/replay and multiple independent curve tests are located in that integration file; direction and round-trip tests do not independently calibrate accuracy.

## Implementation evidence for the scenario reconciliation

- [Operation types](../../../../finstack-quant/scenarios/src/spec/operations.rs)
  distinguish `hazard_intensity`, `par_cds` and the `hazard_replay`
  actions `refit_original`, `recovery_replay` and `frozen_recovery`.
  A frozen change preserves intensities. An original-quote recovery
  refit holds discounting fixed. A preceding dependency refit establishes
  the new discount state when both inputs must change in sequence.
- The [curve adapter](../../../../finstack-quant/scenarios/src/adapters/curves.rs)
  samples native intensities at segment ends. A conditioned curve
  uses the surviving ends in remaining years on its original clock,
  as amended in [CORE-MARKET-05](../core-market/hazard-quotes-and-risk.md#accepted-decision-explicit-cds-observations-hazard-risk-and-recovery).
  A flat-tail reporting coordinate cannot supply a missing segment
  end. Exact par selectors
  include `quote:<ID>`, `index:<zero-based recipe index>` and literal
  contractual dates. The [linear shock curve](06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve)
  maps node labels to the full verified quote grid before one refit.
  Identical interpolated tenor aliases express one point. Duplicate exact
  quote targets and nonzero spread moves lost in addition fail.
- The [runner](../../../../finstack-quant/scenarios/src/engine/runner.rs)
  retains the opening source independently of intervening discount
  shocks. Only an admitted refit advances that curve's source.
  [Calibration replay](../../../../finstack-quant/calibration/src/recalibration/hazard.rs)
  qualifies the original fit, verifies par-risk inputs under the
  [recorded settlement rule](../../../../finstack-quant/calibration/src/targets/hazard.rs) and uses the
  par center even for zero bp on an upfront-quoted source.
  [Action evidence](../../../../finstack-quant/scenarios/src/report/curves.rs)
  retains the opening and closing curve records and the represented
  quote changes.
- A positive [roll](../../../../finstack-quant/scenarios/src/adapters/time_roll.rs)
  without an election conditions the hazard. Requoting explicitly
  binds the hazard, discount, window end, absolute integrated-hazard
  tolerance and civil-date budget. The dated gate checks the conditioned
  source against the refit at every date in the inclusive window.
  Standalone reports reprice each surviving contractual maturity from
  that conditioned source and the native horizon discount evaluator in
  the fit record. Both delivered quote vectors must agree with these
  independently reconstructed par observations. The application checks
  the retained dependency against the actual staged market.
  Coverage must extend through the last contractual maturity and
  [pricing and settlement dates](../../../../finstack-quant/calibration/src/build/cds.rs).
- [Scenario regressions](../../../../finstack-quant/scenarios/tests/scenarios/par_cds_bump.rs)
  include the two-segment control above, independent dated intensity and
  bond PV references, target identity, recovery refits, conditioning
  without requoting and rollback. [Calibration regressions](../../../../finstack-quant/calibration/src/recalibration/tests/hazard.rs)
  distinguish upfront and par centers, exercise a fixed-discount recovery
  refit and cover the inclusive date budget. A separate two-pillar
  stress adds 7.31 intensity bp for 377 days and subtracts 3.77 bp
  for the next 731 days on ACT/360. Its terminal integrated change
  is zero, but its interior change peaks at 0.0007655194444444444
  on 2027-06-20.
- [Rust, Python and WASM fixture](../../../../finstack-quant/scenarios/tests/data/hazard_replay.json)
  uses the one-month horizon with +25 bp discount and +25 bp credit
  from the existing independent controls. The [Python test](../../../../finstack-quant-py/tests/test_scenarios_hazard.py)
  and [WASM test](../../../../finstack-quant-wasm/tests/facade/scenarios_hazard.test.mjs)
  check every surviving quote ID, contractual maturity, represented
  move, final par spread and dated survival after a dependency refit.

### Open single-name accrual on default discrepancy

[CREDIT-12 §4](../models-and-valuations-credit/12-cds-legs.md#accepted-decision-for-checked-cds-legs-and-quote-basis)
uses linear interpolation between prior-day and current-day accrued
fractions without a half-day shift. [ADR 0030](../models-and-valuations-credit/0030-cds-survival-and-integration.md#accepted-selection)
assigns single-name integration to that decision. The later
[CDX market exception](../models-and-valuations-credit/15-cds-option-quadrature.md#cdx-market-conventions)
requires a half-day shift in the non-knockout index convention.
The [single-name spot path](../../../../finstack-quant/valuations/credit/src/cds/isda_schedule.rs)
currently adds 0.5/360 on ACT/360 as well. Both the original calibration
and horizon requote use this path for the standard clean single-name case.

On 2027-01-01 the owner assigned resolution to the valuation ADR
pull request. The local valuation branch at `8509e92edd` still uses
the same single-name path as the Scenarios baseline. No new valuation
convention or replacement reference is approved here. Qualification of
the affected single-name controls requires the reconciled pricing source
and a fresh check of the resulting calibration and horizon outputs.

An independent three-point Gauss–Legendre integration within each civil
day, holding quotes, calendars and cash timing fixed, gave these results.
The bond uses ten semiannual US corporate coupons and 40% fractional
recovery of par paid at default through the adjusted final payment.

| Output | Existing half-day controls | CREDIT-12 without the shift |
|---|---:|---:|
| Issuer A, 2026-06-08 to 2036-06-20 survival | 0.760379426 | 0.7603872993463 |
| Issuer A, 2028-05-08 to 2036-06-20 survival | 0.785874984 | 0.7858824950145 |
| Issuer A, 2028-05-08 par to 2029-06-20, bp | 128.51064032 | 128.5108345708464 |
| Shared 1M +25/+25 bp scenario, final survival | 0.728093800 | 0.7281039473164 |
| Credit bond opening PV, USD | 1,020,887.4456 | 1,020,888.987009 |
| Credit bond +25 bp PV, USD | 1,009,412.9814 | 1,009,415.190604 |

These differences exceed protected budgets. The existing reference
values, inputs and tolerances remain in force pending owner approval.
Resolution must cover the shared CDS pricing and calibration paths
and independently qualify the affected references. This item remains
open even if the scenario tests pass.

### Independent reproduction of the existing half-day controls

An offline calculation using QuantLib's US Settlement calendar and
NumPy reproduced the existing independent conditional survivals in
the standalone roll regression. It used only the raw
[market quotes](../../../../finstack-quant/calibration/examples/market_bootstrap/03_single_name_hazard.json).
The USD spot date was 2026-05-12. Simple ACT/360 deposits and annual
ACT/360 OIS fixed versus compounded floating coupons with two business
days' payment lag determined log-linear discount factors by bisection.
At days 35, 96, 371, 739, 1832 and 3659 from 2026-05-08 these were
0.9949202818483, 0.9863111710604, 0.9500216755151, 0.9065617222828,
0.8001097670391 and 0.6682105541209. The last log slope extends.

For each USD CDS quote the independent calculation equated 60% of
discounted daily default mass to the running premium on the clean
risky annuity. Quarterly coupons used following dates, survival to
the previous close and an inclusive final maturity. Daily defaults
used midpoint discounts and accrued premium including the ACT/360
half-day adjustment. The accrued rebate settled at T+3. Solving one
constant intensity per segment on ACT/360 produced 0.0132445152434,
0.0212993183803, 0.0276907065642, 0.0321839613567 and 0.0313083082130.
Exponentiating negative integrated intensity from 2026-06-08 and
2028-05-08 to each surviving maturity reproduced all nine frozen
probabilities within 7e-10. The regression checks each rolled
survival independently at 1e-8 in addition to the transport invariant.

Rebuilding the contracts on 2026-06-08 with the conditioned discount
curve and surviving intensities gave 79.98072428995, 110.91684486397,
130.98444949907, 145.97628373354 and 155.86615855144 bp. Adding 25 bp
to these par observations and refitting with continuous discount
zeros shifted by 25 bp on ACT/365F gave survivals of 0.9819650839162,
0.9324810600643, 0.8740203402173, 0.8115515233442 and 0.7280937997217.
These reproduce every shared host control to within 1e-8 bp and 1e-9
survival probability.

The same independent procedure with the anniversary case's explicit
discount factors and dates reproduces the 60/90/120 and 60/100/120 bp
controls within 1e-10 in intensity. Each of `3Y` and `36M` alone targets
the 2028-01-01 quote. The former regression also accepted both together
in Exact mode. The owner approved replacing that expectation with
duplicate rejection under SCENARIOS-006 and 007, retaining both single
selector controls and checking the unchanged 60/90/120 bp fit on failure.
In Interpolate mode the two equal nodes coalesce. The single +10 bp
point applies flat on both sides. For 70/100/130 bp the resulting
intensities are 0.0115900123796, 0.0193032898521 and 0.0303594168171.

The two-issuer regression uses the same 2025-01-01 opening date and
literal 2026-01-01 and 2030-01-01 maturities. An independent reviewer
integrated default and accrued premium using 16 midpoint slices per
civil day with following quarterly payments, the 2025-01-06 rebate and
the historical half-day adjustment under CREDIT-12 review. Log-linear
ACT/365F discount factors equal 1, 0.95, 0.80 and 0.60 at years 0, 1,
5 and 10. The 60% LGD investment-grade curve at 70/130 bp has fitted
intensities 0.011590012360365165 and 0.024473769194315764. The 70% LGD
high-yield curve at 350/490 bp gives 0.04967437013717557 and
0.0762074756253952. At 375/515 bp it gives 0.053222827855535115
and 0.07981677372509921. The absolute 1e-6 intensity budget and
the 1e-12 comparisons of combined and separate applications are unchanged.

The [archive regression](../../../../finstack-quant/scenarios/src/report/envelope/transitions.rs)
checks two successive dated fits without a horizon roll. Independent
three-point Gauss–Legendre integration on each day gives 2036-06-20
survival 0.7269690877282 for a +25 bp continuous ACT/365F zero shift
and 105/135/155/170/180 bp CDS quotes. Reversing both shifts gives
0.7595127078780. Both controls use the half-day convention under review
and an absolute 1e-8 budget. Each opening record must also pass the
producer and residual policy. A captured replay binds its discount to
the source of that fit, even when subsequent actions changed discounting.
The regression alters the producer, a quote residual or the dependency
in both copies of the opening hazard and recomputes both identities to
test this requirement separately from digest validation.

The standalone report must establish the requested fit even when it
has no market snapshot. For the two anniversary pillars the same daily
quadrature gives intensities 0.0115900123603 and 0.0244737691941 at
70/130 bp, or 0.0099342711970 and 0.0249616012855 at 60/130 bp.
The [standalone tests](../../../../finstack-quant/scenarios/tests/scenarios/par_cds_bump.rs)
check both +10 bp deliveries and then edit the request and reported
magnitude together to +20 bp. Those edits contradict the retained quote
vector. The full application additionally checks discount evaluators
against the market at the corresponding stage of the scenario.

The following issuer controls retain the historical single-name half-day
convention pending the valuation PR. For the 1Y deal-center cache case
the original observation is 80 bp. Two independent deal inputs are
75 bp and 85 bp. Civil-day four-point quadrature on the separately
fitted OIS curve at 40% recovery gives survival on 20 June 2027 of
0.9860262708833739, 0.9851016446627827 and 0.9841778833160564 in ascending
spread order. The cache assertions separately check ordering and reuse.
The original higher-spread quote checks remain exactly 85 bp.

For a fixed-coupon control the issuer's 3Y observation is instead
100 bp running plus a 0.003 clean upfront fraction. Including the
T+3 discounted upfront in the premium side of the solve, then
dividing the protection PV by the clean risky annuity, gives
110.5303593159 bp at 40% recovery and 110.4922760210 bp at 30%.
Omitting the half-day would give 110.5306229093 and 110.4925017714 bp.
These exceed the 0.0001 bp absolute budget for the current observations.
Requalify both with the original evidence when the owner changes the convention.
Admission checks the equivalent par observations against each fit
separately, including the original and delivered discount evaluators.

The [calibration target](../../../../finstack-quant/calibration/src/targets/hazard.rs)
rebuilds each original contract, verifies the fitted evaluator's
metadata and pillar grid and reprices the signed PV per unit of
notional. In scenario reports each result must agree with the actual
observation's retained residual and satisfy the effective tolerance.
For the 2027-06-20 CDS
the same daily quadrature on the original OIS curve gives survival
0.9851016446628 at 80 bp and 0.9804914705426 at 105 bp.
The accrual starts on 2026-03-20 and the rebate settles on 2026-05-13.
Adjusted intermediate dates are 2026-06-22, 2026-09-21, 2026-12-21
and 2027-03-22. The final payment date is 2027-06-21. Three-point
Gauss–Legendre integration on each of 408 days and bisection on the
first intensity give 0.01324451522028 and 0.01738352865284 respectively.
Substituting 0.9 for the first intensity gives a 105 bp CDS residual
of 0.3674432195447 per unit. The archive regression alters both
evaluator copies and recomputes both digests. It also exercises a
changed residual of 5e-9, inside the 1e-8 acceptance tolerance.
Residual evidence is checked exactly on the producing build and target.
A different execution environment can produce different rounding and
fail admission even if its repricing satisfies the fit tolerance. The
[replay guarantee](17-reports-and-replay.md) is scoped to the same build
and target.

On 2027-01-01 the owner confirmed numerical qualification for live
recalibration and exact residual evidence for scenario reports.
[Live source qualification](../../../../finstack-quant/calibration/src/recalibration/hazard.rs)
requires each historical residual and each current repricing of the
retained curve to satisfy the recorded policy independently. A fresh
zero-shock calibration must still qualify the fit and reproduce the
source under its existing bounds. This follows
[CORE-MARKET calibration provenance §§4 and 7](../core-market/calibration-provenance.md).
For the 2024-01-15 HY-CREDIT input in the
[WASM recovery01 test](../../../../finstack-quant-wasm/tests/facade/valuations_parity.test.mjs),
the native and WASM calibrations give first intensities
0.013243372350766934 and 0.013243372350766938. Their signed 1Y residuals
are −8.049116928532385e−16 and −8.040443311152501e−16 per unit respectively.
WASM pricing of the 80 bp CDS on the unchanged native market gives
−8.057790545912e−16 USD for one USD of notional, with accrual from
2023-12-20 and maturity on 2024-12-20. All satisfy the same 1e−8 fit
policy. These figures describe the observed rounding difference only.
They set no new tolerance. Fresh reports still require exact equality
with their stored quote residuals.

The WASM recovery archive keeps all five original par observations and
discount factors fixed, with 30% recovery. Independent daily integration
gives survival 0.9872163481589 on 2027-06-20 and 0.7904636994741 on
2036-06-20. `applyScenarioJson` retains Rust JSON for c2 restoration and
replay. A JS number can represent integral policy values exactly even
though JSON serialization changes their token form. Calibration compares
these fields by their exact admitted values. The archive digest preserves
the token distinction under [CORE-NUMERICS-24](../core-numerics/numeric-wire-and-canonical.md).

### Zero spread on an equivalent par curve, 2027-01-01

The owner approved an explicit bootstrap seed for the paired par center
on the unchanged source market. The [replay owner](../../../../finstack-quant/calibration/src/recalibration/hazard.rs)
first reconstructs the original inputs independently and verifies the
original evaluator, dependencies, settlement, policy and derived quotes.
The [bootstrap](../../../../finstack-quant/calibration/src/targets/hazard.rs)
can then sample the verified source intensity at each identical maturity.
Each sample remains subject to the solver and the knot, residual and curve
checks. A newly installed par curve is eligible on the same terms when its
independent reconstruction ends on a different numerical approximation.
No intensity is a committed initial knot. No implicit market lookup supplies
the seed. The target fit supplies its own par quote record and signed PV
evidence. Changed dependencies and shocked fits keep their own solves.

The [IG46 input](../../../../finstack-quant/valuations/tests/fixtures/cdx_ig_46_inputs.json)
has one conventional 53.6264 bp quote and a 100 bp coupon. With one
maturity the constant-intensity term calibration and the flat quote
conversion solve for the same contractual upfront. They imply the same
running spread within the original solve precision. Independently, if
protection is P and the premium annuity is A, the zero-upfront coupon
is P/A. The repriced clean residual is therefore zero. The legs are
below 0.03 per unit. The [two-pass regression](../../../../finstack-quant/calibration/src/recalibration/tests/hazard.rs)
allows 1e-16 per unit for the bp conversion and products, and 1e-8 bp
against the original quote for the two numerical solves.

The former independent spread-over-LGD initialization returned a second
approximation 2.33e-14 per year away from the first fit. The option mark
changed from USD 118688.98289352033 to USD 118688.98289017771. The original
USD 1e-6 identity control remains unchanged. Applying the seed to the first
conversion alone left a signed residual of −6.474192007872285e-14 on the
second zero replay. Both passes now meet the zero residual control.
This identity check does not establish agreement with the vendor price.

## Follow-up tracking

Implementation reconciliation and validation work are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#scenarios).
