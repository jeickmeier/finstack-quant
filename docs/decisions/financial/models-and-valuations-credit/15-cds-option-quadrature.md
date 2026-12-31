# MODELS-AND-VALUATIONS-CREDIT-15: CDS option forward calibration and spread quadrature

- Decision status: **Accepted — complete checked CDS option valuation package, 2026-11-13**.
- Amended 2026-12-16 to select the spread convention by underlying and knockout terms.
- Implementation status: See the [2026-12-30 implementation update](#implementation-update-2026-12-30).
- Validation status: The Rust cases cover the specific inputs and rejection paths described below. External comparisons apply only to their stated terms.
- Audit date: 2026-11-05.
- Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision for checked CDS option valuation

When `spread_model` is omitted, non-knockout indices use
[`cdx_market`](#cdx-market-conventions). Single names and knockout
contracts use `dated`. An explicit `dated` selection applies the full
dated state valuation below to a non-knockout index as well.

1. **Require explicit exercise, underlying and default terms.** Select
   a European payer or receiver on a single-name CDS or an untranched
   single-curve index. Require positive original option notional in one
   currency, the exact reference entity or index family and series,
   legal expiry, cash or physical exercise, an explicit exercise
   settlement date on or after expiry, the fixed underlying coupon
   and the resolved
   [CREDIT-12](12-cds-legs.md#accepted-decision-for-checked-cds-legs-and-quote-basis)
   schedule, coverage, documentation clause, recovery and default
   settlement. Index valuation consumes an authoritative
   [CREDIT-14](14-index-valuation.md#accepted-decision-for-checked-cds-index-valuation-and-cashflows)
   exposure snapshot with exact strike/current version bindings and
   a qualified transition on the same original notional basis.
   Admit finite nonnegative coupon bp and recovery in `[0,1)`
   for this model. Select single-name knockout, single-name front-end
   protection with the terms in decision 5, or non-knockout index.
   A single index hazard does not supply the joint event law for
   index knockout. Constituent and stochastic expiry-factor models
   are outside this approximation. Use expiry at valuation close
   on the civil date axis. Keep the exercise settlement date and
   the delivered CDS default-payment lag distinct. Remove Spot/
   Forward and roll-date fallbacks, the vendor valuation default,
   and the coupon inferred from strike.

2. **Use the dated CDS legs to anchor the forward clean value.**
   Value the residual delivered trade conditional on survival at expiry
   close `e`. Require delivered protection and post-expiry premium
   accrual from the next civil day through unadjusted maturity inclusive.
   The first residual period can straddle expiry. Keep its authored
   accrual origin and include the full unearned scheduled coupon and
   covered accrual on default (AoD). Remove completed coupon entitlements
   and separately booked underlying cash from the delivered trade.
   Use local hazard, accrual-end survival and actual payment dates.
   In settlement-date units the clean mark per surviving notional is
   `F=(P_e−c A_dirty,e)/D(e,z)+cα`, where `z` is the exercise
   settlement date and `α` is contractual accrued premium per unit
   coupon through expiry close. This prices the same clean rebate at
   `z` on the underlying and exercise sides. Use the checked
   relative factor directly, and take `D(e,e)=1`. Do not divide
   unconditional survival probabilities or extend maturity by a day.
   If a contract starts accrual at delivery, the corresponding
   pre-delivery rebate is zero. Future delivered PV expressed back
   at valuation is `D(v,z) Q(v,e) F` per live notional. Apply this
   identity consistently when settlement differs from expiry.
   Deferred coverage after the next civil day and unsupported
   coupon gaps require a separate state model.
   [White, sections 3.2–3.4 and 4.2](https://quant.opengamma.io/CDS-Options-OpenGamma.pdf).

3. **Value the dated delivered CDS at each spread in dated mode.** For each
   nonnegative decimal spread `s` in the mean and exercise integrals,
   use the schedule, discount curve, recovery, default settlement and
   accrued rebate of decision 2. Let `P(λ)` and `A(λ)` be protection
   and clean annuity in exercise settlement units under flat ACT/365F
   intensity `λ` from expiry. Solve `P(λ_s)=s A(λ_s)` for a nonnegative
   intensity with a positive clean annuity. With decimal running
   coupon `c` and loss given default `g=1−R`, the clean mark is
   `W(s)=P(λ_s)−c A(λ_s)=(s−c) A(λ_s)`. At zero spread use the
   discounted no-default coupon stream less the rebate, giving
   `W(0)=−c A(0)`.

   For `s>0`, use `s/g` as an initial annual intensity and solve
   `P(λ)/s−A(λ)=0`. A delayed default payment can leave a small
   or negative trial annuity after the rebate. This residual avoids
   dividing by it. Check the fitted protection and premium legs
   against one another before using `P(λ_s)/s` as the clean annuity.
   Reject unresolved par conversions. The market
   hazard curve still sets the forward target independently of the
   flat intensity fitted at each spread. This applies to both strike
   conventions under `CdsSpreadQuadrature`.
   [White, sections 6.7.1 and 7](../../../REFERENCES.md#white-cds-options).

4. **Resolve the native strike to clean exercise cash in the model.**
   Spread strike is a positive finite decimal spread `K`. For a new
   valuation, calculate the clean strike annuity `A_K=A(λ_K)` by
   applying decision 3 at `s=K`. The contract supplies the spread and
   coupon. The buyer pays `(K−c) A_K` per unit of strike notional.
   At `K=c` the payment is zero
   without a solve. Freeze the resolved payment for the entire risk
   calculation and re-discount it under rate shocks. The live credit
   curve determines the forward separately. For single names the strike
   notional factor is one. For index spread strikes require the
   contract's fixed strike factor
   `f_0`. Dynamic expiry-factor strike terms are outside this
   model. Clean-price strike is supported for non-knockout index
   only. Admit positive finite clean price in percent of par
   (including above 100) and convert exactly once. The clean
   payment per original notional is `G=f_0(1−K_pct/100)`. For index
   spread strikes it is `G=f_0(K−c) A_K`. In physical exercise the
   common accrued rebate is included in the actual settlement
   cash under the resolved contract. Do not charge it twice in the
   clean option payoff. The option pricer has no universal 10%
   strike cap. An exercise amount or cash basis outside the
   supported domain fails explicitly.
   [White, section 4.2](https://quant.opengamma.io/CDS-Options-OpenGamma.pdf).

5. **Distinguish single-name and index front-end protection.**
   For valuation close `v` and expiry close `e`, compute survival
   `Q=exp(−J(v,e))` from local integrated hazard. For a granted
   front-end window, require its explicit first covered day and
   end it at expiry close. The first remaining day is the later
   of the authored first day and `v+1`. If it is later than
   expiry, its mass is zero. Otherwise, with `l` the close of
   the preceding day, use
   `p_FE=exp(−J(v,l))[-expm1(−J(l,e))]`. For full remaining
   coverage this is the stable conditional PD through expiry.
   A single-name survival branch calibrates to `E[W]=F`, then
   pays `N D(v,z) Q E[(ξ(W−G))^+]`, with `ξ=+1` payer and
   `−1` receiver. Knockout has no pre-expiry event cash. In the
   selected single-name front-end style, a covered pre-expiry
   default grants the payer `N D(v,z) g p_FE` separately with
   no strike charge, while the receiver has no claim on that
   branch. A default branch with a separate strike charge would
   be a different contract.

   For a non-knockout index with current surviving factor `f>0`,
   calibrate the per-current-notional mark to
   `E[W]=Q F+g p_FE`. Absorb expected future front-end loss once
   into that target. Keep confirmed, exercise-entitled realized
   loss `L` in original-notional units as a separate term inside
   exercise. Pay
   `N D(v,z) E[(ξ(f W−G+L))^+]`, with no extra outer survival.
   Require `0<=f<=f_0<=1`, `f_0>0`, and
   `0<=L<=f_0−f` on one coherent exact factor/loss basis.
   Validate these relations before rounding any division or
   transformation. Loss already paid separately under the option
   entitlement is excluded. An auction settlement on the underlying
   can still establish a loss the option owes. The factor never
   stands in for the confirmed loss. Fully depleted `f=0` skips
   the live model and uses deterministic `N D(v,z)[ξ(L−G)]^+`
   with complete entitlement state. No factor division, floor,
   joint-default or future stochastic factor claim.
   [White, sections 4.3 and 6.3–6.8](https://quant.opengamma.io/CDS-Options-OpenGamma.pdf).
   [S&P DJI, price-strike example](https://www.spglobal.com/spdji/en/documents/campaigns/cds-indices-primer.pdf#page=26).

6. **Use a volatility input bound to this model.** The live clock is
   ACT/365F from valuation close to legal expiry. Select an explicit
   annual decimal volatility or a checked, identity-bound
   Black-lognormal Strike surface quoted for this spread law.
   Require underlying/tenor and strike-unit compatibility and the
   source reference date at valuation. Query the surface at its
   own checked expiry coordinate and native strike in decimal spread
   or clean-price percent. Both strike conventions quote volatility
   of the model spread. Preserve total variance when
   bridging a supported source clock to the model clock. Extrapolation
   and unsupported clocks fail. Admit zero volatility. Retain annual
   model volatility at most 5 as an explicit operational domain,
   with no positive floor. A deterministic outcome with no live
   state does not query volatility. Old model or vendor vol quotes
   require explicit qualification or reinversion under the new law.
   [Volatility sources](../core-market/volatility-grids-and-shocks.md).

7. **Calibrate the spread location and check the returned fit.**
   For positive volatility use
   `log S=log m−a²/2+a Z`, `a=σsqrt(T)`, and `Z∼N(0,1)`.
   Set the lower mark to `W(0)`. Bound protection above by
   `U=g max_d D(e,d)/D(e,z)`, where `d` runs over default payment
   dates or the endpoints of each default interval for immediate
   payment. The upper bound follows from default mass of at most one
   and nonnegative premiums. It can exceed the attainable mark.
   For positive variance require `W(0)<=F_*<U` for the target in decision 5.
   The lower endpoint corresponds to deterministic zero spread. For an
   interior target, bracket the root of `E[W(S)]−F_*` locally in `log m`,
   starting from `m=(F_*−W(0))/A(0)`. Use the
   [Brent solver](../core-numerics/brent-root.md) with `1e−12`
   coordinate tolerance and at most 100 iterations. Normalize cash
   by `M=max(abs(W(0)),U)`. Recompute the selected fit and require
   normalized absolute residual plus the interior budget and
   omitted-tail bound at most `1e−10`. Reject unattainable targets,
   unbracketed cases, nonfinite states and exhausted work.
   For exact zero live variance use the finite cash target directly
   in the payoff. A deterministic front-end loss can exceed the
   discounted maximum protection on the residual contract.
   The forward value, forward par display,
   strike cash and calibrated mean spread have distinct meanings.

8. **Use one bounded integration method for the mean and payoff.**
   Integrate the standard normal density times the checked mark
   or payoff on `[−8,8]`. Scale by the maximum magnitude over the
   mark or payoff bounds in decision 7. A zero bound is an exact zero.
   The normalized omitted mass is at most `2 Φ(−8)<1.25e−15`. Use checked
   [adaptive 16-point Gauss–Legendre quadrature](../core-numerics/quadrature.md)
   with the same dated mark for the mean and payoff. Split the payoff
   integral at sign changes detected on a half standard deviation
   grid. With negative rates, earlier default can reduce protection
   PV and the mark can turn downward. Integrate the positive part
   on every interval, including those with matching endpoint signs. Use the dated cash bounds for exact zero or linear
   payoff cases. Allocate an absolute normalized estimator budget
   of `1e−12` per expectation in proportion to interval length, with
   depth 32 and at most 100,000 evaluations per integration interval.
   The interior estimator is operational,
   while the normal tail allowance bounds omitted mass under the
   stated model. A positive payoff beyond the retained grid
   remains a tail approximation. Identify this outcome and its
   allowance, including when the retained estimate is zero.
   Do not label it an exact zero or claim relative tail accuracy.
   Evaluate final notional, factor, survival and discount products
   with scaling to preserve representable monetary results.
   Propagate errors and reject unresolved required arithmetic,
   invalid crossing geometry or failed budgets. Check payer/receiver
   parity on matched inputs. For the index the difference is
   `N D(v,z)(f F_*−G+L)`. For single-name knockout it is
   `N D(v,z) Q(F−G)`, with the admitted front-end claim added
   for the payer where applicable. Compare numerical parity residual
   with the combined integration allowances and accepted forward
   fit residual, in common units. Use a scaled calculation for any
   linear payoff over the entire support.

9. **Separate live option value from confirmed exercise and settlement.**
   Live diffusion pricing applies strictly before legal expiry to
   an eligible underlying. A confirmed earlier single-name default
   routes to resolved knockout or confirmed option event cash under
   the selected terms. At and after expiry require authoritative
   exercise status and actual signed dated cash when entitled.
   Cash settlement needs a confirmed amount or explicit expired
   without exercise status. Physical settlement uses the resolved
   delivered CDS and eligible exercise cash through the existing
   product owners. The option stops representing those rights once
   transferred. The live physical value uses the modeled clean
   economic equivalent only for admitted delivery terms. Do not
   guess an expiry fixing, repeat confirmed cash, infer default
   from rounded survival, or automatically price an expired
   contract at zero. Same-day cash entitlement is explicit under
   [CORE-CONVENTIONS-016](../core-conventions/016-discounting.md).
   Already settled cash is history. An overdue unresolved claim
   belongs to explicit settlement state.

10. **Share checked Rust admission, raw premium and provenance.**
    One validated immutable contract and state path serves
    direct, registry, Python and WASM routes and strict restore.
    Expose one checked raw option value, with Money finalization at
    the reporting boundary. Record selected exercise/default and
    strike basis, dates, active sources, forward target, model vol
    basis and numerical qualification outcomes. Align dependencies
    with actual branches. Reconcile host declarations, parity,
    generated schemas, documentation, fixtures and teaching
    examples. Greek conventions, bump policies and implied-vol
    inversion and branch handling belong to
    [CREDIT-16](16-cds-option-risk-and-inversion.md), which must
    consume the selected pricing basis and lifecycle. Independent
    model, market and host qualification remain implementation work.

## CDX market conventions

The default for a non-knockout index is
`CdsOptionSpreadModel::CdxMarket` (`spread_model = "cdx_market"`).
Reject that selection for any other product. Keep the
`cds_spread_quadrature` pricing key. These conventions are research
inferences from market quotes and matched option pairs. Bloomberg's
exact methodology remains unverified. Use external premiums and risk
results for comparison only.

1. **Convert conventional spread quotes before curve calibration.**
   For each `cds_quoted_spread` quote, fit a single flat intensity to
   the dated par equation at that maturity. At this intensity value
   the same trade at its fixed running `coupon_bp` to obtain clean
   upfront cash. Fit the term structure to those upfront amounts.
   A clean price `P` quoted per 100 gives upfront fraction
   `(100 − P)/100` directly. Set `plan.settings.hazard_curve.index_settlement`
   to true for a strip of these `cds_upfront` quotes. A conventional
   spread already selects index settlement during calibration.
   Preserve `cds_par_spread` for par quotes. The option consumes the
   fitted curve. For the USD benchmark replay, the separate
   `USD-ISDA-OIS` rate convention uses annual ACT/360 swaps, T+2
   effective dates and zero payment lag.
   [White, section 2.2](https://quant.opengamma.io/CDS-Options-OpenGamma.pdf#page=8)
   explains the difference between a quoted spread and a term-curve par
   spread.

2. **Keep the forward and exercise payment dated.** Write `D(t)` for
   the discount factor from valuation to date `t`, with expiry `e`,
   exercise settlement `z` and maturity `M`. Use the conditional dated
   clean forward `F` from decision 2 and the dated flat-intensity strike
   conversion in decision 4. Pay protection at default. Use the
   [ISDA half-day adjustment](https://codebrowser.dev/quantlib/quantlib/ql/pricingengines/credit/isdacdsengine.cpp.html#230)
   on ACT/360 premium accrued at default in both calibration and
   exercise. Keep scheduled coupons and rebates unchanged. Let `B` be the
   present value of expected protection through expiry per live
   notional, integrating discounted default mass times `g`. The target
   satisfies `D(z) E[W] = D(z) Q F + B`. For a spread strike, convert
   the fitted buyer payment to expiry cash `G_e = G D(z)/D(e)` once on
   the base curve. For a clean price strike use `G_e = f₀ (1−P/100)`
   directly. Freeze `G_e` under shocks. Include confirmed unpaid loss
   `L` once in original notional units at expiry. The resulting payer
   minus receiver PV is `N {f [D(z) Q F + B] + D(e)(L−G_e)}`. See
   [Bloomberg CDSO (2018), equation 2.8 and appendices C–D](../../../REFERENCES.md#bloomberg-cdso).

3. **Use a discounted continuous premium for the spread states.**
   Define `H=days(e,M)/360`, `x=log(D(e)/D(M))+sH/g` and
   `φ(x)=(1−exp(−x))/x` with `φ(0)=1`. The clean state value in
   exercise settlement units is `W(s)=(s−c) H D(e)/D(z) φ(x)`.
   Fit the lognormal mean to the target in step 2 using ACT/360
   variance time from valuation to expiry. Use this mark for both
   the fit and the exercise integral. Its annuity can differ from the
   dated annuity at the quoted strike, so locate the exercise
   threshold from the cash payoff. All annuities remain model outputs.
   [White, sections 6.7.1 and 7](../../../REFERENCES.md#white-cds-options)
   gives the distributional framework and discusses annuity
   approximations.

The [CDX risk conventions](16-cds-option-risk-and-inversion.md#cdx-market-conventions)
define the displayed forward and sensitivities.

## Implementation update, 2026-12-16

The [spread quadrature model](../../../../finstack-quant/valuations/credit/src/cds_option/README.md)
uses the same dated CDS conversion for exercise cash and every simulated
spread in `dated` mode. The CDX market convention uses discounted
continuous premiums for the simulated spreads. Both conventions supersede
the November zero-discount approximation.
The remaining lifecycle and market qualification requirements still apply.

The [CDX comparison](../../../../goldens/data/pricing/bloomberg/cds_option/RECONCILIATION.md)
records the instrument results and the outstanding Bloomberg inputs.

## Implementation update, 2026-12-30

The [option pricer](../../../../finstack-quant/valuations/credit/src/cds_option/pricer.rs)
accepts a depleted non-knockout index. Exercise compares confirmed loss
with fixed strike cash, without dividing by the remaining factor or
requesting volatility. The [depletion case](../../../../finstack-quant/valuations/credit/src/cds_option/spread_quadrature/tests.rs)
checks both spread models and both sides of exercise at zero rates with
a price strike. The last-name jump uses the same state.

A [confirmed outcome](../../../../finstack-quant/valuations/credit/src/cds_option/outcome.rs)
is mandatory at and after expiry. It can also record an earlier knockout
or default cash entitlement. Signed cash is discounted through its due
date, physical delivery delegates to the delivered product, and transfer
or settled status leaves no value in the option. The same outcome is
available in the typed Rust, Python and WASM instruments. The exercise
owner supplies the fixing and actual cash. Partial exercise is outside
this contract.

The [theta survey](../../../../goldens/rust/tests/pricing/theta.rs)
checks the opening, expiry and settlement dates of 20 Bloomberg CDS
option tickets and the QuantLib front-end protection case. Each has
an opening quote with no exercise outcome. The one-day and one-month
rolls precede expiry. The six-month roll requires the diagnostic for
missing exercise and settlement state, with the opening price still
required.

## Observed behavior

The following observations describe the November audit revision above.

### Choice and rationale

BloombergCdso dispatch uses a lognormal spread distribution with an endogenous flat-hazard annuity and mean calibrated to the curve-implied forward CDS value. The Bloomberg label identifies the intended convention; independent vendor parity is not established by the label.

### Scope and input domain

European payer/receiver options on single-name or index CDS. Spread strikes must be positive decimal spreads; clean-price percent strikes require a non-knockout index, explicit coupon and original strike factor. Current index factor is positive and at most one; price-strike realized losses cannot exceed removed original notional. Physical delivery is valued only before expiry.

### Algorithm

1. Build a synthetic protection-buyer CDS using BloombergCdswClean, explicit underlying start or Spot/Forward convention, and current index-factor notional. Obtain scheduled premium accruals after expiry, relative DFs, conditional survival and the previous-coupon-to-expiry accrual stub. The forward clean annuity is the scheduled-coupon PV less the expiry stub, divided by discounted surviving notional (or no survival divisor for non-knockout index options). Forward protection extends the synthetic maturity by one day.
2. At spread state s use credit-triangle hazard s/LGD and `L(s)=Σ accrual_i exp(−s t_i/LGD) forwardDF_i − accruedStub`. Forward swap value is `V(s)=(s−coupon)L(s)`.
3. Front-end protection is LGD times conditional default probability from as-of to expiry. Index forward spread includes this once through FEP/bootstrapped-annuity. Solve `E[V(S)]=(forwardSpread−coupon)×bootstrappedAnnuity`, with `S=m exp(−σ²T/2+σ√T Z)`. Normal trapezoid quadrature calibrates m; log-m bracketing doubles around the forward spread, at most 30 expansions within [1e−8,100], and Brent solves to 1e−12. Forward spread above .10 is rejected.
4. Integrate `max(sign×V(S)+strikeAdjustment+realizedLossAdjustment,0)`. Spread adjustment is sign×(coupon−strike)×L(strike); price adjustment is sign×(price/100−1)×originalFactor/currentFactor. Realized index loss contributes sign×loss/currentFactor separately.
5. Payoff expectation uses adaptive Simpson with approximately half-unit normal panels, total tolerance 1e−12 and depth 32. Multiply by current factor and survival-to-expiry for knockout or single-name options. Non-knockout single-name payer FEP is added outside the exercise payoff. Discount all option settlement amounts to exercise settlement date (expiry if absent).

### Selection and controls

Only BloombergCdso is family-registered. Volatility is explicit implied-vol override or BlackLognormal Strike-axis surface at native strike; expiry uses ACT/365F. Volatility ceiling is 5. Normal integration tails are max(6,4σ√T); mean calibration uses fixed step .05 from [Bloomberg CDSO constants](../../../../finstack-quant/valuations/core/src/constants.rs). Default protection convention is Spot, settlement Cash, knockout false, index factor one; single-name coupon defaults to spread strike. Explicit exercise-settlement/underlying-start dates override defaults.

### Conventions

Spread strike is decimal, coupon bp, clean price percent of par, realized loss fraction of original notional, and volatility annualized decimal. Call means payer and Put receiver. Forward annuity time uses days/365; cash settlement delay changes discounting without changing legal expiry or volatility time.

### Limitations, failure and fallback

Nonpositive forward annuity, tiny LGD, failed calibration bracket and distressed forward fail. Survival ratios are clamped, warning if materially nonmonotone. Flat-annuity states can become negative when a positive stub is subtracted at high spreads; the numerical and financial accuracy of these states is not established by the calibration domain limits. Post-expiry pricing errors; physical settlement at expiry errors because delivery state is absent. No automatic standard-CDS Black-76 fallback exists.

### Alternatives and tradeoffs

Constant-annuity Black-76, normal spread or default-state models are possible alternatives, not selected pricers. The implemented annuity-aware payoff accounts for spread-annuity dependence at the cost of nested calibration and a restricted distressed domain.

## Evidence

The [quadrature kernel](../../../../finstack-quant/valuations/credit/src/cds_option/spread_quadrature/engine.rs),
[pricer](../../../../finstack-quant/valuations/credit/src/cds_option/pricer.rs),
[contract](../../../../finstack-quant/valuations/credit/src/cds_option/types.rs),
[dated legs, state and strike conversion](../../../../finstack-quant/valuations/credit/src/cds_option/spread_quadrature/forward.rs)
and [strike](../../../../finstack-quant/valuations/credit/src/cds_option/strike.rs)
implement the current pricing model.
[Python](../../../../finstack-quant-py/src/bindings/valuations/instruments/credit/cds_option.rs),
[WASM](../../../../finstack-quant-wasm/src/api/valuations/typed/credit/cds_option.rs)
and the [index credit notebook](../../../../finstack-quant-py/examples/notebooks/02_pricing/credit/credit_index_and_options.ipynb)
expose the current product and model. The inline tests and
[parameter tests](../../../../finstack-quant/valuations/credit/tests/cds_option/test_parameters.rs)
locate regression evidence. The
[Bloomberg reference](../../../REFERENCES.md#bloomberg-cdso)
identifies the intended source for the historical implementation.
The November audit did not run production tests or vendor comparisons.

### Independent review evidence

- The observed scheduled-only toy mark `(s−.01)exp(−5s/.6)`
  has two spreads at mark .025, about .04697993 and .28984186.
  With one future coupon of accrual .25, time one, LGD .60
  and detached accrued stub .125, annuity at spread .60 is
  about −.03303.
- For the November continuous-premium approximation, now superseded,
  with `H=5,g=.60,c=.01`, total
  volatility .40 and target .04, independent composite
  Simpson integration and bisection give mean .01888442580743.
  With fixed clean strike cash .04605548253282 per unit,
  payer and receiver expectations are .01070033002798 and
  .01675581256080. Their difference matches target less strike
  cash. The two-sided normal tail mass beyond six standard
  deviations is about 1.973e−9. Beyond eight it is about 1.244e−15.
- With expiry discount .98, settlement discount .95, survival .90
  and valuation-date clean PV .031 per unit, settlement forward
  .03625730994152 recovers .031 under settlement discount and
  survival. Expiry normalization followed by settlement
  discounting instead gives .03005102040816.
- A deterministic single-name payer with 10 million notional,
  hazard integral .02, LGD .60, settlement discount .98,
  surviving mark .025 and strike cash .01 has survival-branch
  value about 144,089.20. If the terms grant the separate full
  remaining front-end claim, that branch adds 116,431.80.
- With index `f=.80,f_0=1,L=.06`, a clean price strike of 95%
  and deterministic loss-adjusted mark .04, payer exercise cash
  is .042 per original notional. At .95 settlement discount
  and 10 million original notional, premium is 399,000.
  With strike 107%, current factor .99 and eligible realized
  loss .009075, the
  [published strike inputs](https://www.spglobal.com/spdji/en/documents/campaigns/cds-indices-primer.pdf#page=26)
  imply an equivalent live clean strike of 107.9873737%.
  The original cash equation remains usable at very small or zero factor.
- These calculations check model choices, signs and numerical
  boundaries independently. Production work includes model-premium
  and strike data, tail behavior, dated settlement and host parity.
