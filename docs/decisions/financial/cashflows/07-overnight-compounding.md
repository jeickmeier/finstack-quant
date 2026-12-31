# CASHFLOWS-007 — Overnight observation grids, compounding and balance allocation

- Decision status: **Accepted — complete overnight observation/growth/allocation package, 2026-11-09; the observation-shift rule in clause 5 superseded by the owner decision of 2026-12-22 ([amendment](#amendment-2026-12-22-isda-observation-shift))**.
- Implementation status: **Implemented in cashflows**. The builder, fixing table and compiled replay use the same dated blocks, rate controls and native growth.
- Validation status: **Production examples exercised**. The two shifted paydowns passed on the Rust cashflow builder. The evidence below distinguishes the scoped examples from wider host, numerical and product qualification.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc` ([slice audit](README.md)).

## Choice and scope

The cashflow builder and reusable bond replay compile contractual periods into overnight observations. The [swap-style valuations engine](../valuations-framework/overnight-projection.md) has its own endpoint, payoff and sensitivity rules. The same benchmark observations can support different products.

## Amendment 2026-12-22: ISDA observation shift

Owner decision, 2026-12-22: harmonize the observation shift to the ISDA rules.
This supersedes clause 5, and with it clause 5's parts of clauses 10 and 15
(fractional shifted weights, and positive total weight for every positive
parent). Lookback, cutoff, simple averaging and every other clause stand.

1. **Window.** For a parent [S,E) and a shift of k business days, observe from
   S-k to E-k, each end counted back on its own under the observation calendar.
2. **Weights.** Every business day in the window carries its whole calendar-day
   weight. There are no fractional weights.
3. **Annualization.** The annual index is growth x D / d, where d is the calendar
   days in the window. It then pays on the parent's own day-count fraction.
4. **Zero shift** is the unshifted compounding rule, including its leading carry
   for a closed start. ISDA's text covers positive shifts; this case is ours.
5. **Prefixes.** Growth to a date t is the growth of a coupon ending at t. All
   dates after business day b, up to and including the next one, count back to
   the same day. So a fixing is earned whole on the first accrual day of its
   block, and nothing more is added until the next block starts.
6. **Empty windows.** When both ends of a complete coupon count back to one date,
   as from Saturday to Monday, there is no rate and the coupon is an error. An
   empty prefix is not: before the first observation counts, growth is zero. A
   Monday valuation or paydown in a coupon that starts on Saturday is valid.

| Input | Amended outcome |
| --- | --- |
| July 2 to 5, 2019, shift 5, 2.41% then 2.43% | Two-day window, 2.4200813375%; pays 0.000201673 per unit on 3/360 |
| April 14 to 21, 2025, shift 2, SOFR calendar | Six-day window from April 10 to 16; pays on 7/360 |
| Saturday January 11 to Tuesday January 14, 2025, shift 2, weekends only | One day, the fixing of Thursday January 9 |
| The same coupon, replayed to Saturday, Sunday and Monday | No weight and no growth |
| Friday January 10 to Saturday, Sunday or Monday, shift 2 | One day in each case, the fixing of Wednesday January 8 |
| Saturday February 15 to May 15, 2025, shift 5, SOFR calendar | 87-day window from February 10 |

### Paydowns inside shifted coupons, confirmed 2026-12-30

Retain clause 11’s whole-coupon rule. Compute kappa once from the complete parent, including when a paydown falls on an accrual date whose shifted window has a different length. This is the selected cashflows allocation convention. ISDA does not prescribe this treatment of a mid-coupon balance change.

The production builder tests use flat 4.30% SOFR, a two-business-day shift, ACT/360, USD 1 million opening principal and a USD 100,000 paydown. Both parents have 91 accrual and observation days. The first contribution is per unit of principal. Annualized figures explain the result and are never assigned as synthetic row rates.

| Original parent | Paydown | First window days / accrual days | First contribution | Annualized | Whole cash coupon (USD) |
| --- | --- | --- | --- | --- | --- |
| May 2 to August 1, 2024 | May 7 | 3 / 5 | 0.0003583761359633702 | 2.580308% | 9,870.534403149876 |
| January 21 to April 22, 2025 | January 24 | 6 / 3 | 0.0007167950762608882 | 8.601541% | 9,906.363328987484 |

Sources: [ISDA Supplement 70 to the 2006 Definitions](https://www.newyorkfed.org/medialibrary/Microsites/fmlg/files/2020/isda-ibor-fallbacks-supplement.pdf)
annualizes on the days of the observation period and applies the result to the
calculation period. [ARRC's SOFR floating-rate note matrix](https://www.newyorkfed.org/medialibrary/Microsites/arrc/files/2019/ARRC_SOFR_FRN_Matrix_Appendix.pdf)
gives the July 2019 example. One source reads differently: footnotes 8 and 10 of the
[New York Fed's SOFR Index statement](https://www.newyorkfed.org/medialibrary/Microsites/arrc/files/2020/Statement_on_SOFR_Index.pdf).
ISDA's own text for overnight index swaps (Supplement 75 and the 2021
Definitions) was not available for this review.

## Accepted decision: resolved overnight blocks, cumulative growth and parent allocation

Accepted on **2026-11-09** after complete whole-record review of the package proposed on 2026-11-08.
Inherit accepted [market02's actual index factor queries](../core-market/forward-projection.md#accepted-decision-explicit-index-projection-factors-and-contractual-rates),
[market12's exact observed identity](../core-market/scalar-series-and-fixings.md#accepted-decision-validated-values-literal-sampling-and-qualified-exact-fixings),
[006's qualified observation selection and exact rate controls](06-floating-rate-projection.md#accepted-decision-resolved-term-observations-exact-rate-controls-and-strict-failures),
[005's parent context/amount/allocation authority](05-coupon-cash-and-pik.md#accepted-decision-parent-coupon-accrual-exact-splits-and-capitalization)
and 001–004’s contractual periods, covered stock and event dates. The amended whole-block shift and full-parent allocation govern this builder. The [006 calendar amendment](06-floating-rate-projection.md#amendment-2026-12-22-default-fixing-calendar) determines the fixing calendar.

1. **Require explicit overnight inputs and a positive parent interval.** Keep
   the existing SimpleAverage, CompoundedInArrears with lookback, ObservationShift
   and RateCutoff variants as separately selected methods; Simple is the term
   path and errors here. Do not imply arbitrary combinations of those variants.
   Require actual parent S<E, explicit observation-business calendar for block/
   offset geometry, explicit
   Act360 or Act365F index basis D=360/365, and explicit Daily/Period index-bound
   placement. Remove arbitrary positive numeric basis, coupon-day-count fallback,
   method/placement defaults and market-named preset helpers. The parent coupon's
   own day count remains005's distinct A(t). ONE explicit observation calendar
   governs original blocks and lookback/shift stepping. Check its association
   and the basis against the selected index contract; actual index value-period,
   publication and payment-calendar roles remain separately resolved.006 exact Decimal controls, explicit
   positive gearing and spread-placement choice remain authoritative. Reject
   irrelevant controls instead of ignoring them; empty elapsed PREFIXES are
   valid states, not zero-length contractual coupon schedules.

2. **Resolve each actual index observation independently of its weight.** Keep
   IndexId/currency, fixing/value date, actual effective/maturity Sx,Ex, positive
   index alpha and source/eligibility provenance with the existing observation
   data. Apply006/market12 publication-qualified exact fixing or permitted
   projection selection per distinct observation. A genuine Friday overnight
   interval may be Friday→Monday with ax=3/D; project that actual interval through
   market02, never Friday→Saturday merely because it is one calendar day or
   through a clipped coupon/checkpoint endpoint. Lookback/shift/cutoff can reuse
   that annual quote with different selected weights but cannot redefine its
   underlying value interval. No discount-curve substitute, CurveId fixing key,
   curve-base eligibility inference or generic rate fallback.

3. **Build full business-day interest blocks and preserve leading accrual.**
   Use consecutive full calendar blocks [b,nextBusiness(b)) under the explicit
   index calendar, intersected with actual [S,E). If S is closed, the containing
   block begins at the preceding business date; retain only its actual overlap
   for interest weight while using its genuine preceding fixing. Do not snap
   endpoints or discard weekend-only/holiday-only parents. Full block geometry
   remains available even when the coupon clips its beginning/end. Query the
   preceding/next business dates and source coverage actually needed, including
   beyond the coupon for a genuine quote maturity; do not probe an unused prior
   business date for a business-day start with zero offsets. Missing required
   outside-parent calendar/date/source data errors rather than shortening a quote.

4. **Define lookback without moving interest weights.** In-arrears lookback k
   shifts each original block's observation date back k fixing business days,
   retaining the original block's actual calendar-day overlap with [S,t). Zero
   is identity. A looked-back fixing retains its own full resolved Sx/Ex/ax,
   even when those dates span a different number of days from the current
   interest block. Do not shift the coupon's economic stock or silently add an
   observation-weight shift. SimpleAverage uses the unshifted block weights;
   this package does not add a combined average/lookback variant.

5. **Shift both endpoints and earn whole blocks.** Apply the [2026-12-22 amendment](#amendment-2026-12-22-isda-observation-shift) to the parent and each prefix. A closed start with a positive shift may leave an empty prefix, whose growth is zero and whose annualized rate is absent.

6. **Keep cutoff as repeated quotes over separate factor blocks.** Count k
   from the final compiled parent block slices, including a retained leading
   partial block. k=0 is identity; require k<slice_count so one preceding uncut
   fixing remains. Replace only each final block's observation with that preceding
   uncut quote. Preserve every block/weight and factor boundary: two locked
   one-day factors still compound separately, unlike one two-day simple factor.
   Cutoff is fixed for the ORIGINAL parent; a partial replay does not move it
   earlier. Do not infer calendar-day cutoff counts, freeze the entire short
   coupon from an invented pre-parent quote, merge equal fixing dates or add
   lookback/shift combinations unsupported by the chosen variant.

7. **Expose source-neutral native growth before final rate controls.** Let w_i
   be the accumulated observation-day weight in each full block and tau(t)=
   sum(w_i(t))/D. SimpleAverage's native growth is H(t)=sum(r_i*w_i(t)/D);
   compounded methods use H(t)=product(1+r_i*w_i(t)/D)-1, with one simple factor
   per original block, including a clipped carry. Maintain raw growth and the
   actually used base growth separately. Daily index bounds replace each r_i
   before aggregation; Period leaves the base raw and bounds its final annualized
   index once. All-in bounds/spread/gearing apply after aggregation. Do not apply
   Daily index bounds a second time. Actual observation quote domains follow006;
   compounded raw/used factors must additionally remain positive. SimpleAverage
   is additive and does not acquire a compounded positive-gross constraint on its
   full aggregate merely because the same result type is reused.

8. **Declare a checked binary64 MODEL replay with stable numerical limits.**
   Admit raw quotes once under006/core012 and retain exact Decimal Daily controls;
   the private exact clamp feeds one explicit finite correctly rounded binary64
   model view for aggregation. This model view may round a smaller contractual
   increment away; it is not an exact monetary calculation or financial rounding.
   Evaluate rate/weight products and positive factors scale-safely, checking the
   actual pre/post-model factor domain. Use compensated ordered sums for simple
   growth and log1p/expm1 or a qualified stable product-increment formulation for
   compounding, with completed-prefix state separated from the active carry.
   Do not divide out rounded factors. Mixed-sign log cancellation, a false zero
   from rounded logsum, or a known nonzero prefix update lost to an unchanged
   value must be resolved by the checked numerical kernel or fail Computation.
   A rounded zero alone does not prove exact cancellation. Require finite
   requested growth/rate results, no nonzero-to-zero or forbidden zero-gross
   boundary loss, and truthful failure in unresolved regimes. A later cap cannot
   rescue invalid/unrepresentable required raw model results. No universal
   relative-error guarantee or huge exact per-path product fallback is asserted.

9. **Freeze each quote and make checkpoints independent of factor partition.**
   Cache one qualified raw quote per distinct resolved identity/date/source
   version within this accumulator/path, including cutoff duplicates. The callback
   receives immutable actual observation data, not a clipped weight slice that
   could change its projection interval. Retain completed factors/sums plus one
   active ORIGINAL block; extend that block's simple factor using the same quote
   and its full partial weight. Commit it once when complete. Do not multiply
   checkpoint pieces, refetch a changed quote, divide out a rounded prior factor
   or merge distinct cutoff blocks. Given the same admitted/frozen inputs,
   endpoint results follow the same canonical completed-block order regardless
   of intermediate checkpoints; validate numerical resolution rather than
   claiming arbitrary callbacks or independently rounded computations agree.

10. **Keep empty-prefix growth separate from unavailable annualization.** At S,
    validated state has weight0, growth0 and compounded gross1, with no quote
    callback. Annualized raw/base rates are unavailable, not fabricated zeros;
    use Option for those views. For positive weight, annualization is H/tau
    under the checked model profile. Rename projected_rate to source-neutral
    raw/base growth/rate terms, because callbacks may supply observed, projected
    or simulated data. Advance monotonically in [S,E], allowing same-endpoint
    identity after validation; another schedule's accumulator errors. Clones
    retain the same immutable schedule and frozen quote state. A full valid
    parent has positive total observation weight; legitimate005 coupon-alpha0
    does not imply an empty observation window or authorize index zero.

11. **Use one fixed full-parent bridge for amount allocation.** Let A(t) be
    accepted005's original-parent cumulative coupon measure, A_E=A(E), and let
    tau_E be the full observation weight/D. Choose kappa=A_E/tau_E ONCE, not
    A(t)/tau(t) at each checkpoint. Let H(t) be the admitted USED base growth
    (Daily-bounded or raw for Period). Determine final contractual Decimal R
    from the full annualized base using006's exact complete control/restoration
    authority, with Daily index bounds cleared after their earlier application.
    Reuse that algebraic kernel, not its single-term observation selector or a
    fabricated published whole-period fixing. Aggregate-growth domains remain7's
    explicit simple-versus-compounded domains.
    Set q=R-g*H(E)/tau_E using the SAME admitted H authority as the contribution
    differences. For each actual principal interval [s,e), the per-unit amount
    contribution is d=g*kappa*(H(e)-H(s))+q*(A(e)-A(s)). Keep kappa/q/differences
    as exact transient expressions, not independently rounded Decimal rates.
    q includes spread placement, final bounds and all selected admission/rate
    restoration adjustments.005 restores sum(B_i*d_i) to Money once, then splits
    the original parent once. For constant B this is algebraically B*R*A_E at
    the admitted authority. No division by segment alpha or gearing, synthetic
    segment annual rate, zero-weight rate fabrication or restarted compounding.

12. **Select compound-RATE allocation, not an unpaid-interest balance model.**
    The changing-principal law in11 assigns cumulative rate-growth increments
    to003's live principal. It does not add accrued unpaid interest to that stock,
    automatically settle interest on principal repayment, or implement compound-
    balance/trading allocation conventions. With per-block growth0.1/0.2 and
    B100→200, prefix-rate allocation gives54 while a separate unpaid-interest
    balance recurrence gives52. This difference is intentional and requires
    actual product adoption. A contract needing compound-balance accrual or
    proportional accrued-interest paydown must use its real owner model; do
    not claim every syndicated loan or noncumulative-rate method is equivalent.
    No additional selectable interest-balance framework is introduced here.

13. **State exactly what period bounds constrain and when they are known.**
    Period index/all-in bounds constrain the full REFERENCE annual rate R used
    in11, with the residual adjustment distributed over the parent's A(t).
    Under changing B they do not universally cap each contribution, effective
    weighted cash rate or total coupon. For growth0.1/0.2, equal coupon weights
    0.5/0.5, B100→200 and final reference cap0, contributions -0.06/+0.06 can
    still produce positive cash6. Do not repair that outcome or claim an actual
    weighted-cash cap; such a contract needs its owner-specific payoff. R/q are
    completed-parent quantities. A partial replay returns native growth/state,
    not a future final bound adjustment or a cap applied to every prefix.
    Missing future observations cannot be consumed to price earlier exercise or
    reporting as if already known.008/013 and actual pricing owners must select
    their partial/termination payoff rules separately; unavailable required
    completed-parent information errors rather than a look-ahead shortcut.

14. **Make monetary handoff admissions explicit.** Cache each required native
    model growth prefix through core012's shortest-text Decimal admission once,
    preserving the same endpoint values for all exact differences and final q.
    This selected boundary can error for a nonzero1e-31 growth even when a large
    notional could make its Money product representable; no large-B rescue or
    alternate precision path. Native MODEL replay can still expose that finite
    nonzero growth; a monetary query cannot bypass its admitted-input domain.
    Final model annualization/raw-index admission and bounded Decimal R remain
    distinct006 stages;005 owns final whole-parent Money and cash/PIK allocation.
    Preserve no implicit currency/minor-unit/financial rounding. A_E=0 gives
    kappa0 and known zero coupon after full active validation, not an excuse for
    missing rates. Store actual parent/observation geometry and admitted values
    so later required queries do not infer this law from flat cash rows.

15. **Validate exact geometry and bound work without arbitrary31-day rules.**
    Lookback/shift/cutoff controls admit integers0..=i32::MAX, then actual calendar,
    date, cutoff and resource viability; remove the schema-only maximum31.
    Check auxiliary lead/reach arithmetic in sufficiently wide integers rather
    than saturating+1, unwrap-to-MAX or imposing an accidental MAX-1 boundary.
    Require no more than100,000 compiled observation blocks per parent, inclusive,
    and checked aggregate work/capacity under002; unique quote cache is bounded
    by those blocks. Store full ordered blocks and integer-derived rational
    weights, with qualified model views where requested. Do not allocate a
    cutoff entry for every calendar day merely to map partial queries; locate
    their original block. Reject missing coverage, invalid intervals/weights,
    contradictory bounds and unsupported controls before identity/zero shortcuts.
    No sorting/repair of invalid canonical state or nearest-business approximation.

16. **Keep one Rust-owned schedule/state boundary and honest product scope.**
    Use validated immutable compiled schedules and schedule-bound accumulator
    construction; all public active inputs satisfy this same contract. Use
    canonical get_* observation/result accessors without old aliases. Retain
    source-neutral callback/cloneable replay APIs as Rust-only, documenting the
    existing host exclusion; update actual Python/WASM method/spec operations,
    schemas/stubs/declarations/examples/parity without new host state classes.
    Reconcile the separate valuations overnight engine's actual source/identity/
    publication boundaries in the same coherent implementation work. Its
    [separately accepted overnight package](../valuations-framework/overnight-projection.md#accepted-decision-for-checked-overnight-projection-and-quote-risk)
    owns valuation sensitivities and product/model admission. Its observed
    endpoint snapping, full-coupon lockout and discount fallback are not targets.
    Actual product boundary construction may differ explicitly; no hidden
    caller-dependent compounding or claim that the two engines are interchangeable.

17. **Preserve provenance and atomic complete work.** Stage quote/cache/state
    updates and005 amount handoffs before commit; failed advance/build leaves
    prior local state unchanged and returns its actual source/domain/numerical/
    range/resource cause. Callback/RNG/provider/cache effects outside this state
    are not rolled back; reproducibility needs the actual owner-frozen inputs.
    Preserve observed/projected/simulated roles, full actual index intervals,
    raw/used growth and method/bound/clock choices with the parent. Do not label
    simulations published or fabricate one reset/index rate for a composite
    coupon. A reference R that does not describe each changing-balance
    contribution stays in owner provenance, not a misleading generic row-rate
    field. Original coupon identity, enabled zero rows, signed internal terms
    and nonnegative generated-parent PIK follow005; native observation cuts do
    not create principal capitalization dates.016 retains fixing materialization
    and scenario knowledge;008/012/013 retain state/lifecycle/entitlement/reporting.

18. **Qualify the whole selected operator independently.** Cover ordinary and
    leading carry, holidays, whole shifted blocks and empty prefixes, lookback/cutoff limits,
    actual value-period projection and publication phases, repeated quote/cache
    identities and every valid checkpoint ordering. Compare raw/used simple and
    compounded growth, near-zero/factor/cancellation failures, stage admissions,
    full-parent bridge/cash conservation, changing-B compound-rate versus balance
    differences, reference-bound limitations and no-look-ahead behavior. Require
    state/error atomicity, resource failures and actual host/product/consumer
    agreement against independent rate/calendar/contract fixtures. Bounded
    examples below support accepted definitions, not production conformance,
    all-input numerical accuracy or universal loan/swap equivalence.

## Implementation

The compiler walks accrual and fixing calendars together and limits each parent to 100,000 blocks. A zero-length parent fails. The accumulator keeps a completed prefix and at most one active carry. Each distinct quote is frozen, including a repeated cutoff quote. Simple averaging uses compensated summation. Compounded growth uses the shared checked product-increment and log-growth kernel. Unresolved loss of a nonzero update fails explicitly.

The fixing table reports both the actual benchmark maturity and the interest weight. A published fixing, a stored model fixing and a new curve projection have distinct provenance. The builder retains the observations for the original coupon and reuses them across changing balances. Exact rational differences of admitted growth and accrual prefixes feed one parent settlement under 005. The immutable schedule, callbacks and checkpoints remain Rust-only. Python and WASM expose the validated spec and its fixing table.

## Independent reference examples

Calendar, rational and decimal calculations on 2026-11-08 established these
reference values independently of production code.

- With `P(Fri) = 1`, `P(Sat) = 0.9999` and `P(Mon) = 0.9994` on ACT/360,
  the Friday-to-Monday rate is `360/4997`. A Friday-to-Saturday deposit
  would quote `360/9999`. A partial coupon uses the full deposit quote.
- A Friday rate of 0.36 on ACT/360 gives Saturday, Sunday and Monday prefix
  factors of 1.001, 1.002 and 1.003. Multiplying the pieces would give
  1.003003001. Two locked one-day factors with increments of 0.1 remain
  distinct and produce 1.21.
- With a shift of one business day, Friday January 10 to Monday January 13,
  2025 uses Thursday January 9’s one-day weight. Saturday, Sunday and Monday
  prefixes all carry the full day. Saturday to Sunday alone has an empty
  shifted window.
- Two increments of 0.1 and 0.2 give growth prefixes of 0.1 and 0.32. With
  `A_E = tau_E = 1`, principal increasing from 100 to 200, unit gearing
  and no controls or restoration differences, the contributions of 0.1 and
  0.22 produce 54. A compound-balance recurrence would produce 52. Capping
  the reference at zero subtracts 0.16 from each equal-weight slice. The
  resulting contributions of −0.06 and +0.06 produce cash of 6.
- For constant principal, the exact contributions telescope to `R * A_E`
  per unit even with different clocks, daily or period bounds and final
  rate admission adjustments. A known zero accrual fraction gives zero.
- Model replay retains growth of `1e-28/360` even though direct addition to
  one loses that increment. Admission to decimal monetary calculation may
  fail. Unresolved cancellation or loss of a nonzero update must surface
  as an error. Empty prefixes have zero growth and no annualized rate.

The [ARRC syndicated-loan technical appendices](https://www.newyorkfed.org/medialibrary/Microsites/arrc/files/2020/ARRC-Syndicated-Loan-Conventions-Technical-Appendices.pdf),
Appendices 2–3, distinguish observation-weight conventions and compound-rate versus
compound-balance treatment of changing principal. The
[New York Fed reference-rate methodology](https://www.newyorkfed.org/markets/reference-rates/additional-information-about-reference-rates)
and [Bank of England SONIA methodology](https://www.bankofengland.co.uk/markets/sonia-benchmark/sonia-key-features-and-policies)
describe business-day overnight value periods and calendar-day carry. They do
not prescribe this project's fixed clock
bridge, reference-bound allocation, numerical profile or all product payoffs.

## Evidence

- [Overnight implementation and production paydown cases](../../../../finstack-quant/cashflows/src/builder/overnight.rs) and [parent emission](../../../../finstack-quant/cashflows/src/builder/emission/coupons.rs). The two paydowns use offline 60-digit decimal references for the first contribution and the final parent cash.
- [Replay tests](../../../../finstack-quant/cashflows/tests/cashflows/builder/overnight_replay.rs) cover leading carry, shifts, cached cutoff quotes, missing prefix annualization, tiny native growth, monetary admission and rollback. [Boundary tests](../../../../finstack-quant/cashflows/tests/e2e_invariants/tier2_boundaries/overnight_conventions.rs) cover daily and period controls across a balance change.
- [Cross-engine holiday fixture](../../../../finstack-quant/valuations/core/src/instruments/pricing/overnight/tests.rs) gives each production engine the same independent SOFR references on both sides of Good Friday, including lookback, shift and cutoff. Coverage is limited to matching contractual inputs.
- [Python](../../../../finstack-quant-py/tests/test_cashflows_typed.py) and [WASM](../../../../finstack-quant-wasm/tests/facade/host_behaviour_parity.test.mjs) check the same raw quotes, calendar weights and cumulative growth. These examples do not establish universal numerical accuracy, external publication-history completeness or interchangeability of product payoffs.
