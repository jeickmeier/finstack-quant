# CASHFLOWS-005 — Parent-coupon amounts and cash/PIK allocation

- Decision status: **Accepted — complete parent-coupon cash/PIK package, 2026-11-08; the PIK residual rule in clauses 7 and 14 superseded by the owner decision of 2026-12-22 ([amendment](#amendment-2026-12-22-bounded-capitalized-interest))**.
- **Implemented** in the parent coupon evaluator, emission, replay and coupon specifications, including the 12-place capitalization amendment.
- **Validation** covers the Rust production regressions listed under [Evidence](#evidence). This record makes no claim of full host parity or suitability for every contractual coupon.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc` ([slice audit](README.md)).

## Choice and scope

Fixed, term and overnight coupons settle once per contractual period. Changes in economic principal determine contributions to that parent amount. Cash settles on the payment date and nonzero PIK increases principal at the accrual end. Fixed-rate step selection belongs to [CASHFLOWS-002](02-program-compilation.md), floating rates to [CASHFLOWS-006](06-floating-rate-projection.md), and overnight increments to [CASHFLOWS-007](07-overnight-compounding.md).

## Amendment 2026-12-22: bounded capitalized interest

Owner decision, 2026-12-22: round capitalized interest once to 12 decimal places,
so that loans which capitalize interest do not fail because the balance fills all
28-29 Decimal digits. Interest posted at full precision
left no spare digit, so a later draw, or a merge of two such loans, needed more
digits than Decimal holds and errored. This applies the scale of
[004's 2026-12-21 amendment](04-amortization.md#amendment-2026-12-21-bounded-installment-scale)
to capitalized interest. It supersedes clause 7's "Cash receives bounded
computational rounding and PIK its exact residual" and its requirement that every
positive PIK share be nonzero, and clause 14's "exact PIK residual" and ban on an
added rounding stage, for capitalized amounts only. Every other clause stands.
The decision set the scale. Items 3 to 6 record how the implementation treats the
cases that follow from it.

1. **What is rounded.** Every principal increase this builder computes from
   interest: PIK coupons, the PIK share of a split coupon, the shortfall that
   LevelPayment with FixedPaymentNegativeAmort adds to the balance, and the
   interest DSCR sculpting defers. Supplied principal events and supplied dated
   amounts stay exact.
2. **Scale and mode.** Round it once, half-even, to 12 decimal places of the
   major currency unit, when it is posted. This is a storage bound, not
   contractual rounding: the ban on implicit cents and tolerances still holds.
   The unit is a parent coupon. Internal balance changes do not produce
   separate rounded PIK postings.
3. **Cash takes the remainder.** For a split coupon C, PIK is the rounded share
   and cash is exactly C - PIK, so cash + PIK = C still holds exactly. When a
   fixed payment or a sculpted schedule defers part of a coupon, the cash left is
   likewise the exact coupon less the amount capitalized.
4. **Nothing absorbs it when no cash is paid.** For a PIK-only coupon, or a coupon
   deferred in full, the capitalized amount is the rounded coupon. The difference
   is at most 5e-13 of the major unit per row. A supplied sculpted deferral equal
   to the rounded coupon therefore defers all of it and leaves no cash.
5. **Below the scale.** A capitalized amount that rounds to zero posts no row and
   is not an error. A split then pays the whole coupon in cash. A cash share that
   the rounding would remove or turn negative still errors.
6. **A sculpted target can be missed by the rounding.** When the last periods pay
   no cash, no 12-place opening may compound to exactly the target balloon. The
   solver then accepts a miss of two units of the last place per such period,
   compounded to maturity, plus binary64 precision for floating coupons.
7. **Replay stays exact.** The balance grows by exactly the posted amount. The
   range in 004's amendment item 5 applies to these balances too. Above it, the
   posted amount is limited by the digits the balance has left, as before.

| Input | Amended outcome |
| --- | --- |
| 1,000,000 at 8.25%, 30/360 quarters, all PIK | The fourth coupon is 21,927.673877105712890625; 21,927.673877105713 is capitalized. |
| The same, half cash and half PIK | The third coupon is 21,052.58404541015625: PIK 10,526.292022705078, cash 10,526.29202270507825. |
| 0.00000000001 at 8%, one 30/360 quarter | The coupon is 2e-13. All PIK posts no row; a half split pays 2e-13 in cash. |
| Two annual 7% coupons deferred in full into a balloon of 100 | 87.343872827322, then 93.457943925235, then 100.000000000001. |

## Accepted decision: parent-coupon accrual, exact splits and capitalization

Accepted on **2026-11-08** after complete whole-record review.
Inherit accepted [001's original periods/context and composite metadata rules](01-schedule-periods.md#accepted-decision-contractual-periods-calendars-and-day-count-context),
[002's explicit windows and settlement selection](02-program-compilation.md#accepted-decision-coupon-and-payment-program-compilation),
[003's dated history and economic phases](03-principal-and-emission-order.md#accepted-decision-dated-opening-principal-signed-cash-and-atomic-event-phases),
[004's amortization and monetary boundaries](04-amortization.md#accepted-decision-explicit-amortization-laws-live-balance-installments-and-monetary-boundaries),
[core012's exact monetary admission and bounded transforms](../core-conventions/012-money-decimal-precision.md#accepted-decision-monetary-precision-rounding-and-currency-identity)
and [core015's cash/principal/metadata meanings](../core-conventions/015-cashflow-semantics.md#accepted-decision-cash-settlement-principal-effects-and-accrual-metadata).
The parent-prefix weighting, final amount-rounding stage, cash-first allocation
and nonnegative generated PIK profile below are explicit builder choices, not
universal loan/bond/swap conventions. This review changes no runtime.

The term-rate handoff was clarified on **2026-11-08** with
[accepted006](06-floating-rate-projection.md#accepted-decision-resolved-term-observations-exact-rate-controls-and-strict-failures):
use its already admitted contractual Decimal R directly.006 owns raw-index
admission and bounded contractual-rate restoration;005 separately owns the
whole-parent Money restoration, without an R-to-f64-to-Decimal round trip.

The overnight handoff was clarified on **2026-11-09** with
[accepted007](07-overnight-compounding.md#accepted-decision-resolved-overnight-blocks-cumulative-growth-and-parent-allocation):
use its fixed full-parent clock bridge and exact residual-adjusted contributions,
with its explicit model-growth admission and reference-cap limitations.005 still
restores the complete parent amount and allocates cash/PIK once.

1. **Make the original contractual coupon the amount/allocation unit.** Retain
   each001/002 compiled parent period's identity, raw/actual endpoints, original
   nominal context, stub status, selected rate/observation definition and cash/
   PIK selection. Balance changes, ICMA nominal pieces and observation/rate
   contributions are internal calculations, not separate coupons. Compute one
   total C and allocate it once per parent, emitting at most one enabled cash
   row and one enabled PIK row for that parent, including legitimate zeros.
   Do not combine distinct parents merely because payment, reset or economic
   dates match. Preserve signed internal contributions in the owner model;
   they are not independently admitted Money/PIK events later silently netted.
   Separately supplied003 events retain their individual identities/effects.

2. **Use covered economic stock over the parent's actual half-open interval.**
   Require003 history covering [S,E). Starting stock includes start-date phases;
   end-date changes affect the next coupon. Split at actual stock changes, not
   at settlement dates, zero-net principal batches or redundant equal-stock
   history entries. Keep001-required nominal/context contributions internally
   without creating extra settlement rows, rate resets, capitalization dates or
   financial rounding. Missing earlier history, malformed stock or incomplete
   period context errors; remove the live-balance fallback. Nonnegative stock
   and currency follow003; purchase price/cash sign is never the accrual base.

3. **Select original-parent cumulative accrual increments for coupon weights.**
   For fixed/term coupon allocation define A(t) by001's accepted direct
   period_accrual(parent,S,t), always anchored at ORIGINAL actual start S with
   frozen full parent context; A(S)=0 after complete validation. Admit each finite
   nonnegative prefix value once through core012's declared model-to-Decimal
   boundary, cache it for that endpoint, then use exact Decimal differences
   w(s,e)=A(e)-A(s). Require monotone prefixes and nonnegative representable
   weights; errors are not clipped, epsilon-repaired or recalculated against a
   different origin. The admitted weights telescope exactly to admitted A(E).
   This does NOT redefine core day-count formulas or001's direct [s,e] query.
   Re-anchoring direct day counts at every balance change is removed because
   accepted 30/360 variants and OneOne are not generally partition-additive.

4. **Keep the weighting consequences and zero domain explicit.** Prefixes keep
   original ICMA nominal references, the full ACT365L denominator context and
   the actual terminal fact only when the queried endpoint is that original
   terminal endpoint. Never infer context from a scalar factor or cash date.
   OneOne deliberately gives its whole unit to the first nonempty balance
   interval and zero to later intervals: it is not proportional daily accrual.
   Other legitimate zero weights/full fractions remain valid. Zero does not
   manufacture index/rate zero or excuse invalid active inputs. Projection or
   annualization that separately needs a positive denominator remains006/007's
   supported-domain decision and must fail when unavailable. Do not insert the
   overnight (0,0) rates simply because a segment's weight is zero.

5. **Restore Money once from the complete parent calculation.** Fixed annual
   decimal rate r stays exact; for fixed/term contributions calculate the exact
   sum of admitted B_i*r_i*w_i before a single final bounded Decimal restoration
   C=Q(sum). For a term coupon r_i is the owner's eligible all-in annual rate;
   use006's already admitted contractual Decimal R directly, without another
   model conversion;006 owns raw-index admission and its bounded rate stage.
   Never convert existing principal to f64. Accepted007 supplies the actual signed
   overnight contributions through its fixed full-parent bridge/model-admission
   rules and original observation provenance. Apply that formula through the same
   parent amount authority, not fabricated segment annual rates, direct synthetic
   projection clocks or re-anchored partial coupons.007 owns its selected
   compounding/bound allocation; actual replay/entitlement/reporting state still
   retains008/012/013 ownership. Use the
   core012 nearest-even greatest-representable-scale profile for the COMPLETE
   exact admitted sum; internal products/contributions need not individually fit
   Money if the final sum does. Exact zero cancellation is valid; final overflow
   or nonzero-to-zero underflow errors. No per-piece monetary restoration or
   binary64 amount sum. The evaluator uses bounded exact rational intermediates and
   restores the final monetary result through the same rounding profile.

6. **Keep one independent exact split fraction.** Retain explicit Cash, Pik and
   Split, but Split stores only exact Decimal cash_fraction c in [0,1]; derive
   the PIK share as exact1-c. Cash is the endpoint c=1 and Pik is c=0. Remove the
   redundant pik_fraction input/storage, both1e-9/1e-12 sum gates, f64 split
   state, automatic normalization and old two-field aliases. This represents
   every exact valid split without two competing authorities. Reuse accepted
   exact Decimal host/wire admission and one canonical validated operation.
   Explicit settlement selection and removal of Cash defaults are inherited002,
   including unused/shadowed payload validation before allowed omission.

7. **Allocate the stored total once under the
   [2026-12-22 amendment](#amendment-2026-12-22-bounded-capitalized-interest).**
   For stored amount C and selected cash fraction c, round the exact product
   C × (1 − c) once at the posting scale. When cash is enabled, its amount
   is the exact difference between C and the posted PIK. Require the residual
   to fit and preserve the positive cash share for positive C. Cash-only
   coupons retain C. PIK-only coupons retain C on the parent and post the
   rounded amount. A PIK amount rounded to zero creates no posting.

8. **Require nonnegative generated PIK per original parent coupon.** Use the
   SAME rule for fixed, step-selected, term and overnight coupons: after complete
   parent amount/allocation, PIK must be nonnegative. Negative cash-only coupons
   remain valid. Preserve signed internal rate/balance contributions, including
   negative pieces and exact cancellation, without rejecting a piece before
   evaluating its parent. A negative parent PIK errors even if another coupon
   closing that day could offset it; no cross-parent/net-date eligibility gate.
   Generated net de-capitalizing coupons are outside this selected profile.
   Core015/003's explicit signed PIK corrections remain supported separately;
   they do not silently authorize a different generated-coupon policy.

9. **Emit one row per enabled cash settlement and nonzero PIK posting.** Cash
   is dated at actual payment. Positive cash is received and negative cash
   paid under 0044. Keep enabled zero cash rows. Each posted PIK row has
   exactly zero cash and an explicit principal delta. A zero-total or subscale
   PIK coupon retains its original identity and contributions on the parent.
   Fixed cash uses Fixed or the original parent's Stub classification.
   Floating cash uses the core Floating kind. Internal subdivisions never
   create stub labels or cash principal fields.

10. **Keep capitalization at the actual whole-parent end.** PIK date and
    principal_date both equal parent actual accrual end, independently of its
    cash settlement date. All coupons ending there use pre-end history before
    their admitted PIK effects enter003's exact stock-changing phase, ahead of
    explicit principal/amortization/redemption. Hand the exact admitted
    principal effect to that phase, including zero.
    No capitalization at internal nominal/balance cuts and no intra-parent
    interest-on-new-PIK. Payment-date capitalization, election-dependent rates
    and different contractual timing need their actual owner workflow; neither
    Split nor Pik infers such economics. This preserves003's chosen timing.

11. **Retain the actual parent calculation authority, not a false slice.** Keep
    the immutable parent context, original anchor, covered balance intervals,
    admitted prefix values/weights, actual rate/growth provenance, ordered signed
    contributions, total and split with the existing owner coupon model. Carry
    the information through complete schedule/state handoffs where needed for
    amount/replay/accrual queries; a deliberately projected cash view need not
    claim complete provenance. Reuse001's existing composite policy: attach
    optional core015 CashFlowAccrual only when one genuine complete calculation
    slice/context truthfully represents the row. In particular a prefix weight
    A(e)-A(s) must NOT be labeled direct day_count(s,e), and a composite coupon
    must not carry one invented ICMA reference pair. Omit false optional details;
    queries needing them use the owner authority or error. No new generic
    accrual-mode enum, snapshot registry or alternative persistence framework.

12. **Keep scalar rate, factor and observation metadata honest.** A row may
    report its truthful full parent accrual measure, including known zero, and
    its full annual coupon quote when one such quote actually applies. Do not
    scale that quote by the cash share, infer a weighted rate from composite
    cash/PIK amounts, or copy a full fraction onto every internal contribution.
    Preserve original parent stub identity and distinguish raw projected index
    from all-in rate. Reuse a genuine single term reset/index only where the
    owner's observation contract satisfies core015; do not manufacture one
    representative reset/projected index for an overnight/composite coupon.
    Metadata availability is explicit, not established by a cash date or a
    nonzero factor; allocation/partial-accrual formulas need owner provenance.

13. **Keep rate selection and financial controls with their owners.** Fixed
    rates are signed exact annual Decimal quotes; step selection remains002's
    raw-period-start rule and its window/cadence effects. Floating fixing/curve
    lookup, explicit cutoff, forward/index tenor, transformations, gearing,
    bounds, fallback and overnight growth allocation remain006/007/008. Preserve
    real source/validation/calculation errors. Balance/nominal pieces do not
    reset an observation or borrow missing market history. Selecting a cash/PIK
    share does not add a PIK rate premium, interest floor, election condition or
    interest-on-interest model. A product requiring them must provide its actual
    selected rates/owner contract, not rely on the names Cash/Pik/Split.

14. **Select no implicit financial rounding of coupon payments or principal**
    (precision of capitalized interest superseded by the
    [2026-12-22 amendment](#amendment-2026-12-22-bounded-capitalized-interest)).
    Inherit core012/004 precision authority. Preserve sub-minor-unit amounts,
    the stated once-per-parent restoration and once-per-posting computational
    rounding stages, and the exact cash residual. Do not apply currency/display scale, generic monetary
    tolerance, automatic financial mode, fractional normalization or an epsilon
    floor to coupon/PIK eligibility. Contracts needing settlement-unit rounding
    and corresponding principal allocation need an owner-qualified explicit
    schedule/economic event path. This package adds no hidden rounding stage or
    second generic rounding policy and makes no universal pricing-error claim.

15. **Use one guarded canonical coupon/split ingress and nested wire shape.**
    Validate fixed/floating/step specs and payment selections through shared
    Rust authority for local exact fields, then full period/owner admission.
    Remove unchecked From/restoration paths and decimal integer/float coercions
    that bypass accepted exact admission. Nest schedule explicitly in the
    Fixed/Floating/StepUp wire specs to match their existing composition, replacing
    flattened Raw* duplicates/partial decimal adapters. Keep one strict nested
    schema with unknown-field rejection and exact rates/step tuples/fraction;
    no flat legacy parser, old pik_fraction input or omission-as-Cash fallback.
    Constructor validation/derived complement are real operations, not parity
    literal exclusions; provide actual counterparts over the existing plain-value
    WASM shape without adding a new class or independent host calculations.

16. **Bound work and publish complete atomic results.** Validate the full parent
    definition, history/context, selected rates/observations, split, monotone
    prefix weights, complete monetary expression and PIK eligibility before
    appending its rows/effects. Check interval/count/capacity and transient exact
    arithmetic work. Follow accepted deterministic input-validation/sorted-parent
    execution order; arbitrary traversal, callback completion or output sorting
    cannot hide failures or change valid amounts. Stage all same-date coupon
    results before003's PIK phase; no one
    coupon's new PIK feeds another closing coupon. Return a complete plan/schedule
    or its actual domain/currency/range/underflow/source/resource error. Inherit
    local builder/build failure atomicity; do not claim rollback of external
    market/cache observations or reproducibility of changing provider inputs.

17. **Reconcile the actual monetary, host and downstream paths together.** Share
    this one whole-parent amount/allocation authority between fixed/floating
    emission, compiled settlement and replay; remove float notional/amount/split
    state and duplicate tolerance/formula paths at monetary boundaries. Apply
    canonical specs/JSON, Python/WASM, stubs/declarations, schemas/examples and
    parity changes in the same implementation slice. Reconcile term-loan, bond
    hazard/LSMC and Merton split adapters without silently broadening their
    owner-specific model domains. Statements/structured-credit/accrued/credit
    consumers must read actual PIK principal effects/economic dates instead of
    cash amount/sign/date. Preserve known zero and original parent/provenance;
    lifecycle, partial accrued interest, ex-coupon entitlement and reporting
    formulas stay008/012/013/014/015-owned. A flattened row cannot re-create
    missing parent-origin calculation authority; required queries must error.

18. **Require independent complete-parent qualification.** Cover original versus
    directly re-anchored synthetic counts, OneOne, AFB/leap/ICMA/365L context,
    partial-prefix monotonicity, changing principal and admitted zero fractions,
    signed/internal cancelling growth, complete-expression overflow/underflow,
    one-field split endpoints/exact conservation/both-share underflow, negative
    cash and per-parent PIK failure, enabled zero components and coincident
    independent parents. Qualify whole-output cash/delta/date/context agreement,
    state/host/consumer handoffs and unsupported-query errors against independent
    references, with contractual rate/rounding/election/timing fixtures where
    relevant. Bounded examples below support accepted definitions, not executed
    production, all-market applicability or a universal accuracy certificate.

## Alternatives and ownership limits

The accepted package selects parent-prefix weights instead of the observed direct
day-count-per-balance-slice operator, one parent amount/allocation instead of
independently rounded piece cash/PIK rows, and one independent split fraction.
Cash-date stock, time-prorated replacement weights, negative generated net PIK,
financial penny allocation and dual input/algorithm modes are not added.
OneOne's opening-interval weighting and the retained nonnegative generated PIK
profile are explicit supported-domain limitations; actual contracts must adopt
their applicable operator rather than infer conformity from this record.

## Independent reference examples

The original 2026-11-08 review used independent rational and date-policy
examples. These outcomes incorporate the 2026-12-22 amendment.

- For US 30/360 from 29 January to 28 February 2025 with a cut on 31 January,
  two independently started periods count 2 and 28 days. The parent counts
  29 days, so cumulative prefixes assign 2/360 and 27/360. At an annual rate
  of 0.36 with principal rising from 100 to 101, the exact mathematical amount
  before model admission is 2.927. Constant principal of 100 gives 2.9.
  OneOne assigns weights of 1 and 0 to the same intervals.
- Signed contributions of [3, 3, 3, 3, −10] × 1e-28 total 2e-28. For a half
  split the amended posting rule pays 2e-28 in cash and suppresses PIK.
- With a half split of 5e-12, the PIK tie rounds to 2e-12, leaving 3e-12 in cash.
  With a 1% cash share of 1e-12, the rounded PIK amount would remove the
  entire cash share, so the allocation fails.
- A product twice the maximum Decimal amount scaled by a half year fits
  exactly. A final result above the range or a nonzero 5e-29 tie that would
  round to zero fails.
- Signed cash-only coupons remain valid. A negative parent with any PIK
  share fails even if a different parent has enough positive interest to
  offset it. An enabled zero cash share amount retains its cash row.
  PIK that rounds to zero has no posting.

These are small exact/admitted-number and date-policy checks. They do not execute
production schedules or establish exact real day-count/model inputs, every
projection domain, all-data monotonicity, host conformance or contract suitability.
The [2006 ISDA Definitions](https://www.sc.com/en/uploads/sites/66/content/docs/2006-ISDA-Definitions.pdf),
§4.16, describe named day-count conventions; they do not select this project's
prefix/allocation/rounding operators. The
[HeartFlow/Hayfin agreement dated14June2024](https://www.sec.gov/Archives/edgar/data/1464521/000162828025004179/filename7.htm),
§3.10(a)–(b), specifies a PIK margin increment and payment-date capitalization.
It demonstrates why this generic split cannot infer contractual rate premiums
or universal capitalization timing. The chosen003 accrual-end operator retains
its expressly stated product-qualification boundary.

## Evidence

- [Coupon emission](../../../../finstack-quant/cashflows/src/builder/emission/coupons.rs) uses [economic balance intervals](../../../../finstack-quant/cashflows/src/builder/emission/balances.rs), [one complete amount and allocation](../../../../finstack-quant/cashflows/src/builder/coupon_amount.rs) and [retained parent calculations](../../../../finstack-quant/cashflows/src/builder/coupon_calculation.rs). [Compiled replay](../../../../finstack-quant/cashflows/src/builder/floating_replay.rs) uses the same monetary boundary.
- [Coupon specifications](../../../../finstack-quant/cashflows/src/builder/specs/coupon.rs) store one exact cash share. [Python](../../../../finstack-quant-py/src/bindings/cashflows/builder/specs/coupon.rs) and [WASM](../../../../finstack-quant-wasm/src/api/cashflows/specs.rs) call the Rust constructor and getters.
- The scoped cashflows test run passed `thirty_360_parent_prefixes_and_one_split_posting` and `bounded_split_pik_capitalizes_net_coupon_on_one_contractual_boundary` in [compiler regressions](../../../../finstack-quant/cashflows/tests/cashflows/builder/compiler_regressions.rs). These check parent-prefix allocation, payment versus capitalization dates and signed overnight contributions.
- [Amount tests](../../../../finstack-quant/cashflows/src/builder/coupon_amount.rs) passed for complete-product overflow and underflow, half-even ties, suppressed subscale PIK, signed cash and rejection of a disappearing positive cash share. The cash-leg reversal regression also passed with unchanged quote and opposite signed parent total and settlement.
- [Audit regressions](../../../../finstack-quant/cashflows/tests/cashflows/audit_regressions.rs) passed for a midperiod draw, OneOne and the full ACT/365L denominator. These examples test the stated conventions on specific contracts.
- Consumers include [schedule accrued interest](../../../../finstack-quant/cashflows/src/accrual/engine.rs), [term-loan split selection](../../../../finstack-quant/valuations/fixed-income/src/term_loan/types.rs), [structured-credit PIK](../../../../finstack-quant/valuations/structured-credit/src/structured_credit/pricing/simulation_engine/instrument_flows/schedule.rs) and [statement period flows](../../../../finstack-quant/statements/src/capital_structure/period_flows.rs).
