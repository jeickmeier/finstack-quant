# CASHFLOWS-008 — Compiled floating coupon replay and settlement

- Decision status: **Accepted — complete parent-bound floating replay package, 2026-11-09**.
- Implementation status: **Implemented for Rust constant-principal replay and its bond consumer, 2026-12-30**.
- Validation status: **Scoped replay and integration tests passed**. The evidence below describes the covered calculation boundary. Stochastic calibration and exercise-policy qualification belong to the bond owner.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc` ([slice audit](README.md)).

## Choice and supported use

A term observation can lock before principal is known. A compiled coupon
takes one exact balance at the logical accrual start and requires that balance
to remain constant throughout the evaluated parent. The schedule builder handles
changing principal with the same original-parent calculation conventions.
Bond simulation rejects changes inside an active parent.

## Accepted decision: parent-bound replay, exact full settlement and explicit timing ownership

Accepted on **2026-11-09** after complete whole-record review. This decision incorporates
[001's immutable periods and complete day-count context](01-schedule-periods.md#accepted-decision-contractual-periods-calendars-and-day-count-context),
[003's covered economic history and event phases](03-principal-and-emission-order.md#accepted-decision-dated-opening-principal-signed-cash-and-atomic-event-phases),
[005's original-parent amount/allocation authority](05-coupon-cash-and-pik.md#accepted-decision-parent-coupon-accrual-exact-splits-and-capitalization),
[006's qualified term observations and exact controls](06-floating-rate-projection.md#accepted-decision-resolved-term-observations-exact-rate-controls-and-strict-failures)
and [007's overnight growth and parent contributions](07-overnight-compounding.md#accepted-decision-resolved-overnight-blocks-cumulative-growth-and-parent-allocation).
Those accepted choices are not reopened. This record selects a replay calculation
boundary; it does not select a stochastic rate model, exercise entitlement,
unpaid-claim lifecycle or schedule-based accrued-interest convention. The implementation scope is recorded below.

1. **Compile the original owned parent once.** Keep CompiledFloatingCoupon as
   an immutable calculation owner using001/005's actual S<E, payment P, nominal
   references, complete day-count segments, source provenance and guarded prefix
   A(t). Known full accrual A_E=0 is valid when its required context is complete.
   Remove redundant public FloatingCouponPeriod/FloatingCouponEconomics input
   authorities and caller-authoritative accrual_factor; derive/cache computed
   data privately from the owned parent. Remove1e-12 context/split matching,
   inferred365/366 denominators and ACT365L proportional substitutes. Never
   reconstruct a composite parent from a single optional cash-row context.

2. **Reuse one observation/control and allocation authority.** Reuse005's
   exact cash_fraction/CouponType,006's exact Decimal controls and qualified
   resolved Term observation, or007's compiled overnight observation schedule.
   Do not accept independently duplicated economic/observation bounds requiring
   approximate matching or public mutation to clear one copy. A private kernel
   view can select Daily/Period application once without duplicating authority.
   Validate the actual index/currency, mode, controls and parent association at
   guarded construction; remove unsupported/irrelevant fields rather than ignore
   them. This package adds no alternative cash/PIK or rate formula.

3. **Bind every state to its immutable compiled parent.** Create state with
   CompiledFloatingCoupon::new_state(); remove unbound public Default. A private
   shared immutable owner reference/identity suffices: no global ID service,
   content hash, registry or nonce is required. Compiled clones share that owner;
   state clones retain the binding with independent mutable progress. Separately
   compiled parents, even structurally equal ones, cannot exchange states.
   Every coupon transition/query checks this binding before zero, empty or
   identity shortcuts, for both Term and Overnight. Reject wrong-owner states
   without changing either state.

4. **Capture exact principal independently of fixing.** capture_notional
   locks one exact nonnegative Money N in the parent currency, including zero.
   N denotes stock at logical actual S after003's same-date phases, asserted
   constant over this evaluated whole parent [S,E). Locking a fixing does not
   freeze principal. Preserve the exact Money value; no Money→f64→Money route.
   Reject a second capture, including an identical value, without replacing the
   first. A zero capture still requires valid currency, owner and capture inputs;
   observation readiness is not a capture prerequisite.

5. **Keep observation progress independent of capture.** new_state initializes
   the empty007 overnight accumulator. It can advance with qualified observations
   before N is captured; Term fixing can likewise lock before capture. Neither
   transition implicitly captures principal. Full monetary evaluation requires
   both captured N and the required completed observation state. Readiness is
   explicit data availability, not proof of publication, payment or lifecycle
   status. Remove ambiguous is_live in favor of explicit get_* observation,
   notional and progress accessors.

6. **Lock qualified Term observations, not a bare rate.** observe_term takes
   the006 resolved observation/value/provenance or an actual model-owner-qualified
   equivalent. Retain IndexId/currency, fixing date, actual index Sx/Ex/alpha,
   observed/projected role and actual source/information phase. Apply006's raw
   quote/model admission and pre/post simple-gross checks; no reset-date scalar
   seed or coupon-clock rescaling. A duplicate lock errors atomically even when
   equal. The source/model owner qualifies whether a value is available; state
   presence, method-call order, a date comparison or a future path array does
   not establish lawful information availability. No generic eligibility engine
   is introduced here.

7. **Make the constant-principal profile explicit.** Capture is an assertion
   about the evaluated whole-parent continuation history, not proof that future
   stock stays unchanged. Scheduled or realized intra-parent stock changes must
   use003's covered balance history through the SAME005/007 original-parent
   authority, or return an unsupported-profile error. Do not compile substitute
   segments, restart overnight growth, re-anchor nonadditive day counts or keep
   the first N while ignoring movements. An instrument may have a separate
   terminating branch whose actual owner applies its adopted termination payoff;
   that does not authorize008 full settlement on a changing-principal history.

8. **Use one read-only full-amount query.** Rename settle to get_settlement.
   Require captured N plus a qualified Term lock, or007 native calculation
   coverage exactly through E with all required final rate/adjustment dependencies
   available. Delegate to005's whole-parent monetary restoration, split and PIK
   admission, using006/007's actual staged rate/growth authority. Constant-N
   identities do not permit skipping required model/growth admission or making
   an unavailable source available. A_E=0 or N=0 does not bypass active-input
   validation. Return one complete checked result or a real error.

9. **Remove arbitrary segment settlement.** Delete public settle_index_rate
   and its supplied constrained/raw f64 pair, f64 notional and unrestricted
   segment-alpha path. It is not a compatibility wrapper. The builder evaluates
   its full covered003 history once through005's parent authority;008's constant
   case supplies one constant interval to that same authority. No per-segment
   financial rounding, independent partial splits or duplicate amount formulas.

10. **Return truthful exact components.** Keep a plain FloatingCouponSettlement
    value with exact Money total/cash and explicit noncash pik_delta (renaming
    pik_amount), retaining parent dates/provenance. Require cash+pik_delta=total
    exactly for cash-bearing coupons, nonnegative generated PIK per005,
    and enabled zero components. The later [005 capitalization amendment](05-coupon-cash-and-pik.md#amendment-2026-12-22-bounded-capitalized-interest)
    governs PIK-only coupons. Total is the calculated interest and the posted
    principal increase is rounded once to 12 places, with no residual cash.
    Negative total is supported only where005's actual split/PIK gate permits
    it, including cash-only negative coupons. An eventual PIK CashFlow has
    amount0 and the explicit economic principal delta at E. Expose an admitted
    Decimal final contractual rate only where truthful; Term raw quote metadata
    retains observed/projected identity, and Overnight has no fabricated single
    reset/index-rate metadata.

11. **A getter does not post an event.** get_settlement is repeatable and
    nonconsuming. It does not reset or mark state Settled, advance actual time,
    pay cash, capitalize PIK, change captured N or declare an unpaid claim.
    Actual003/012/product owners apply each selected cash/PIK event once at its
    own P/E phase. Remove payment-date or max(P,E) retirement shortcuts from
    this calculation boundary. State availability is distinct from event
    application and entitlement.

12. **Separate early-payment knowledge from qualified forecasts.** Do not
    add a blanket P>=S or P>=E rule. An owner can calculate an early-payment
    contractual amount as already known only when the actual captured balance and every required observation,
    final R and007 q dependency are lawfully known in its information phase.
    get_settlement never automatically advances a copy into the future. The
    owner may explicitly evaluate future WEIGHTS through E on a copy when all
    required inputs are already known, including genuinely available lookback/
    cutoff observations; this neither advances economic time nor posts PIK.
    A known logical-S balance may be supplied as a calculation input before
    calendar S without asserting S's event phases have already occurred. At P=S
    the actual owner needs a valid post-capture information/payment phase or a
    clear unsupported error; no nearest-grid-step snap. Unknown dependencies
    remain unavailable even when a simulation stores the complete future path.
    A006-authorized projection or model-owner-authorized scenario can support a
    correctly labelled forecast/scenario calculation, including future weight
    coverage; it does not certify actual contractual cash/PIK as known. Preserve
    that result's projected/scenario role. Actual early posting or termination
    claims require the owner's separate information test, including unresolved
    prior-PIK/start-balance dependencies. The repeatable getter is never that
    posting authorization.

13. **Remove the generic partial monetary method.** Delete accrued_amount,
    its payment-window zero rules, factor-prorating and current-prefix-rate
    amount formula for both modes. Expose007 source-neutral native prefix/
    progress/availability instead.013 and actual exercise/termination owners
    must select partial payoff/entitlement using preserved parent authority.
    A known prefix does not determine final q; even absent explicit caps,007's
    final contractual-rate admission adjustment can depend on H_E. Do not borrow
    unknown future q, cap only the current prefix, compile a shorter parent or
    split an independently rounded partial amount. This removal selects no
    replacement ex-coupon, cash/PIK inclusion or termination payoff policy.

14. **Keep failures locally atomic.** Wrong owner/mode, duplicate capture/
    fixing, missing state, invalid source, numerical admission or failed advance
    leaves prior replay data unchanged. Getter errors do not poison or mutate
    it. Inherit007's monotone transactional advance and frozen observations;
    identical-endpoint queries cannot evade binding/input checks. External
    provider, RNG, callback and cache side effects are not rolled back. Preserve
    the actual failure rather than returning zero or an alternate fixing.

15. **Keep guarded state small and Rust-only.** Use private validated parent/
    state fields, shared immutable data and explicit get_* accessors. Preserve
    bound in-memory clones/checkpoints without adding public state serialization,
    checkpoint schemas, host state classes or a new lifecycle framework. Update
    the existing Rust exports and the documented host parity exclusions as the
    actual public types change. Existing exposed specs retain their005/006/007
    strict ingress/error contracts; no compatibility aliases or fallback path.

16. **Reconcile actual builder and bond consumers together.** Replace builder
    segment settlement and LSMC Default slots, is_live, duplicate descriptors,
    grouped-metadata parent reconstruction, float capture/partial splitting and
    early-payment advancement guards with the authorities above. Use actual
    event dates and source information phases rather than approximate model
    steps. Preserve known-reset lookup errors. Reconcile principal event identity
    instead of principal_delta.is_none(), cash-inferred deltas or PIK cash amounts,
    inheriting003/core015 explicit effects. This does not approve broader LSMC
    rate/discount/hazard models, exercise payoff or termination/ex-coupon policy.

17. **Qualify the complete boundary separately from these examples.** Before
    runtime qualification, independently cover Term/Overnight wrong-owner and
    cloned-state behavior, observation-before-capture, duplicate/failed atomic
    transitions, exact currency/zero/signed amounts and PIK gates, full composite
    ICMA/ACT365L context and legitimate zero A_E. Include P<S/P=S/P<E/P>E actual
    information phases, known versus unknown final q, repeated nonposting queries,
    model/Decimal underflow/overflow and exact agreement of the constant profile
    with the builder's whole-parent amount. The existing tests and independent
    bounded references below do not establish these production guarantees.

## Independent bounded reference checks

On2026-11-09 an inline independent Python Fraction calculation, without importing
or running production code, checked:

- A Term quote4% locked before S does not capture the then-balance100. If a
  preceding coupon adds PIK8 at S, capturing108 with A_E=0.25 gives total1.08;
  cash_fraction0.4 gives cash0.432 and PIKdelta0.648 exactly. Repeated calculation
  does not itself increase N; the actual once-only event would produce108.648.
- A known native prefix H1=0.1 at A1=0.5, with A_E=tau_E=1 and reference cap0,
  has first contribution -0.005 when H_E=0.21 and -0.115 when H_E=0.43. Identical
  prefix knowledge therefore cannot determine the final parent's allocated amount.
- In ideal exact two-day compounded arithmetic with D360, first quote3.6%,
  reference cap5%, N100 and A=tau, second quote7.2% produces H_E=0.00030002 and
  first-day allocated amount0.008887888888…; second quote0 produces H_E=0.0001
  and first-day amount0.01. Actual admitted007 endpoints can change the last
  digits; the future-dependency discriminator remains. This is not a current
  partial-payoff recommendation or a claim about model execution.
- Signed split conservation holds for total-2/cash-only; total-2 with half PIK
  fails nonnegative generated-PIK admission; exact-zero enabled splits conserve0.

Read-only independent reviews checked the state/ownership, information, amount
and consumer boundaries. These checks support the accepted package’s distinctions only;
they are not a production state-machine test, vendor price comparison, model
calibration or contractual adoption evidence.

## Implementation and evidence

- [Compiled coupon and checkpoints](../../../../finstack-quant/cashflows/src/builder/floating_replay.rs) bind each state to one immutable parent. Only clones of that owner can restore the checkpoint. The product supplies any post-lag term fixing convention explicitly. Compilation resolves the original fixing and index interval once for all scenario quotes. Observation, principal capture and overnight progress are independent. The full settlement query reports monetary components and observation provenance without posting events.
- [Coupon arithmetic](../../../../finstack-quant/cashflows/src/builder/coupon_amount.rs) restores the contractual amount and allocates the split. [Builder emission](../../../../finstack-quant/cashflows/src/builder/emission/coupons.rs) retains the original calculation across balance changes and composite periods. Both execution routes use the same term observation and overnight rate controls.
- [Bond replay](../../../../finstack-quant/valuations/fixed-income/src/bond/pricing/tree/lsmc/replay/floating.rs) matches generated events to original parent calculations, checks exact calendar nodes and retains observation provenance. [The cursor](../../../../finstack-quant/valuations/fixed-income/src/bond/pricing/tree/lsmc/replay/cursor.rs) carries principal as Money and applies payment and capitalization at their separate phases. This route rejects cash due before its post-capture phase, an early payment requiring a later release, and changing principal within an active parent.
- [Bond exercise](../../../../finstack-quant/valuations/fixed-income/src/bond/pricing/tree/lsmc/replay/evaluation.rs) uses original-period prefixes for locked term coupons and rejects an unresolved overnight termination amount. Generic replay exposes native observation progress only. [Accrued quotation](13-accrued-interest.md) and [exercise entitlements](../valuations-bonds/06-joint-coupon-replay.md) have distinct owners.
- [The host parity ledger](../../../../finstack-quant-py/parity_contract.toml) records the Rust-only callback and checkpoint boundary. No serialized state or host replay classes are introduced.

[Replay tests](../../../../finstack-quant/cashflows/src/builder/tests/floating_replay.rs) exercise owner identity, independent clones, atomic rollback, qualified observations, exact split amounts, signed cash, rejected negative capitalization, daily and period bounds, long ICMA stubs and ACT/365L. The cashflows run passed the initial ten focused tests, including a zero business-day accrual, Decimal admission failures and a published split reconciled to actual builder cash and principal rows. The tier-one lifecycle and tier-two boundary tests also passed. [Bond replay tests](../../../../finstack-quant/valuations/fixed-income/src/bond/pricing/tree/lsmc/tests.rs) passed for known early carry, unavailable information, delayed cash, pending capitalization and unsupported profiles. The [callable floating cases](../../../../finstack-quant/valuations/tests/instruments/common/test_callable_floating_resets.rs) also exercise the separate publication clock when a zero-lag reset falls on a holiday.

[ISDA 2006 Definitions, section 4.9(a)–(d)](https://www.sc.com/en/uploads/sites/66/content/docs/2006-ISDA-Definitions.pdf) distinguishes payment dates from calculation-period endpoints. [ARRC technical appendices](https://www.newyorkfed.org/medialibrary/Microsites/arrc/files/2020/ARRC-Syndicated-Loan-Conventions-Technical-Appendices.pdf) illustrate specific observation and payment conventions. The state machine and information checks above are implementation decisions.
