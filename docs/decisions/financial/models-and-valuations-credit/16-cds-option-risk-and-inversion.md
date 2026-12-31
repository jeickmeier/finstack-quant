# MODELS-AND-VALUATIONS-CREDIT-16: CDS option risk and volatility inversion

> **Amended 2026-12-21 (owner: "add a JTD for all credit risky instruments").**
> `jump_to_default` is registered for `CdsOption`: value after an immediate
> default of one reference name less current value, in currency, from the
> holder's side. A single-name knockout option terminates and a receiver has
> nothing to exercise into: both jump by `−PV`. A non-knockout payer is paid
> the front-end protection its price already values on the default branch,
> `(1 − R) N` at exercise settlement (legal expiry when unset) discounted on
> the option's discount curve, so its jump is that amount less `PV`.
> An index option survives: one name of the original pool defaults now, the
> factor falls by `1/N` and confirmed loss rises by `(1 − R)/N`, with `R` the
> option's `recovery_rate` and `N` the new optional field `num_constituents`;
> the option is repriced in that state with the base exercise cash and
> volatility, as Recovery01 holds them. An index option without
> `num_constituents` is an error. This is the definition every family uses, the
> CDS, CDS index and CDS tranche included ([record 13](13-cds-and-index-risk.md#amendment-2026-12-21-jump-to-default-default-payout-and-default-exposure),
> [record 19](19-tranche-risk.md#amendment-2026-12-21-single-name-defaults-on-a-tranche)). Code:
> `finstack-quant/valuations/credit/src/cds_option/metrics/jump_to_default.rs`.
>
> **Amended 2026-12-11 (owner).** `recovery01` has one definition: hold the
> credit spread quotes constant, shock the recovery rate and recalibrate the
> hazard rates used for pricing. The frozen-intensity election in this record
> is withdrawn, and a hazard curve with no quotes to replay is an error. See
> [credit sensitivities](../valuations-framework/credit-sensitivities.md).

- Decision status: **Accepted — complete checked CDS option risk and implied volatility package, 2026-11-13**.
- Amended 2026-12-16 to apply the selected spread model in risk and volatility inversion.
- Implementation status: See the [2026-12-30 implementation update](#implementation-update-2026-12-30).
- Validation status: The Rust cases cover the specific inputs and rejection paths described below. External comparisons apply only to their stated terms.
- Audit date: 2026-11-05.
- Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision for checked CDS option risk and implied volatility

The [CDX market conventions](#cdx-market-conventions) apply by default
to non-knockout indices. Use the dated conventions below for single
names, knockout contracts and explicit `spread_model = "dated"`.

1. **Use one pricing contract and resolved scenario context.** All
   experiments consume the raw holder PV, branch and sources selected by
   [CREDIT-15](15-cds-option-quadrature.md#accepted-decision-for-checked-cds-option-valuation).
   Freeze notional, legal and payment dates, exercise and settlement
   terms, model-derived strike cash, factors and historical losses, and
   unrelated market inputs. On spread, rate and recovery shocks hold
   the resolved annual model volatility fixed, including when it was
   obtained from a surface. Rebuild affected dated legs, survival and
   front-end protection, then refit the state mean where required.
   Apply identical risk definitions to spread and clean-price strikes.
   No volatility requery or premium reinversion during a nonvolatility
   shock. Compute from raw scenario PV before rounding Money for display.

2. **Select central quote CS01 and spread gamma.** Use
   [CREDIT-13](13-cds-and-index-risk.md#accepted-decision-for-checked-cds-and-index-risk)
   par-risk replay for explicit bound quote IDs, a common finite
   positive bump `h` in bp, parallel or one-exact-quote shocks, and
   unchanged original recipe conventions, documentation clause and
   market dependencies. Use the qualified zero-shock par-risk center
   for any stencil that needs it. Report signed central
   `CS01=(V_+−V_-)/(2h)` in currency per bp. For parallel
   `spread_gamma` report `[(V_+−V_0)+(V_-−V_0)]/(h/10000)^2`
   in currency per squared decimal spread. Keep qualified curve and
   quote IDs, the nominal common step and the represented moves.
   Reject invalid or unresolved moves and missing or failed required
   replay. Remove the Black screen Delta, fixed-bump change-in-Delta
   Gamma and strike-dependent rebootstrap formulas. Bucket sums have
   no exact finite equality to the parallel experiment.

3. **Use a matched hedge diagnostic and a separate forward par display.**
   When explicitly requested for a live residual, the reference is
   the protection-buyer clean delivered forward before strike or
   historical cash, on the same discounted surviving notional basis
   as CREDIT-15: `B=N f D(v,z) Q(v,e) F`, with `f=1` for
   single-name and the current live factor for an index. It excludes
   front-end protection, strike, confirmed index loss and other
   cash outside the clean residual. Use the same quote endpoints as
   option CS01. Compute the reference sensitivity `(B_+−B_-)/(2h)`
   internally, without a public key (amended 2026-12-10), and report
   `hedge_delta=(V_+−V_-)/(B_+−B_-)`
   in reference units per option position as priced. The latter is
   dimensionless and the negative ratio gives the offsetting units
   for that stencil. Require a qualified, nonzero hedge span;
   an absent residual or a denominator indistinguishable from zero
   under the stated allowances makes the ratio unavailable. The
   reference is neither a spot CDS nor a published screen ratio.
   Separately, let `A_z=A_dirty,e/D(e,z)−α` and
   `P_z=P_e/D(e,z)` from the dated clean legs. Report
   `forward_par_spread=10000 P_z/A_z` in bp with a resolved positive
   `A_z`. It is the coupon that zeros the clean residual, excluding
   strike and front-end or confirmed loss. An absent residual or an
   invalid coefficient is unavailable. Do not replace it with the
   loss-adjusted displayed forward or the calibrated spread location.
   [White, sections 8.2–8.4](https://quant.opengamma.io/CDS-Options-OpenGamma.pdf#page=35)
   provides market context for the distinct risk and display bases.

4. **Specify annual model Vega and one-day diffusion Theta.**
   `model_vega_01` is holder currency per +.01 absolute annual
   model volatility, using an explicit finite positive decimal
   bump `h_σ` with central formula
   `.01(V(σ+h_σ)−V(σ−h_σ))/(2h_σ)`. If exactly one full side
   is outside `[0,5]`, use the other side and the same qualified
   center, orienting the slope positive-up and scaling by `.01/h_σ`.
   Check domain before pricing; neither side admissible or a
   represented move lost to rounding is an error. No clipping or
   fallback from failed pricing. Refit the mean at each new variance.
   `diffusion_theta_1d` is `V(T')−V(T)` in holder currency,
   with `T'=(days_to_expiry−1)/365` using the civil-day count for an
   eligible live branch. Keep all dated cash, the dated mean target,
   discount, survival and annual model volatility fixed and refit
   the location at `T'`. On the last live day the comparison uses
   the deterministic mean at zero variance, without inferring a
   fixing or moving any contract date. This is a fixed-market
   diffusion change; full date roll, funding carry and expected
   lifecycle transitions require their own policies.

5. **Keep rate and recovery basis explicit.** Parallel and bucketed
   DV01 each require the two independent CREDIT-13 selections:
   typed rate-quote rebuild or direct continuous-zero shock, and
   frozen active hazards or refit of affected hazards to unchanged
   original observations. Respect exact targets and rate geometry,
   source dependencies and conventions. Use the same checked central
   positive-up rate stencil in currency per bp. For Recovery01 hold
   the credit spread quotes fixed and recalibrate the market hazards.
   Use the scenario discount curve and recovery in both the delivered
   forward and the par conversion at every simulated spread. Refit
   the distribution to the scenario cash target. Keep the base
   exercise payment and realized events fixed, re-discounting the
   payment under rate shocks. Use the CREDIT-13 whole
   scenario recovery stencil, with explicit positive decimal step,
   central when both sides admit `[0,1)`, and positive-up one-sided
   only when exactly one whole direction is outside that domain.
   Report currency per +.01 absolute recovery. No automatic
   freeze, clipped shocks, or affine CDS-leg shortcut for an option.

6. **Follow lifecycle and actual dependencies for each measure.**
   Validate requests before giving structural zero. A fully
   depleted index, confirmed knockout or resolved exercise has no
   live diffusion risk. Fixed unpaid cash can carry rate risk; a
   same-day entitled amount has relative discount factor one.
   A physically delivered trade still represented by the option
   follows the delivered product's risk owners and includes any
   remaining eligible exercise cash, without duplication. Stop
   including those dependencies at transfer. A live zero-vol
   option can have nonzero Vega; an intrinsic or linear payoff
   at the base inputs need not be insensitive to changes in
   curves or recovery. Prove independence for the selected
   experiment before bypassing its pricing dependencies. A zero
   due to tails, rounding or unresolved arithmetic is not an
   exact zero. Do not substitute zero for unavailable IV, missing
   hedge or forward par display, or failed pricing.

7. **Invert only an identified total model premium.** Require
   finite nonnegative total premium and a positive repricing
   tolerance in the contract currency, with the same valuation
   close, long-option notional and raw settlement and front-end
   basis as CREDIT-15. Use currency-checked monetary inputs.
   Exclude portfolio weights and presentation adjustments. Require
   no pre-existing volatility or surface. Refit the spread mean at
   each trial volatility using the dated par conversion of CREDIT-15.
   For `T>0`, a strictly increasing mark, a mean strictly inside
   support, nonzero stochastic exposure and a hurdle strictly
   inside the attainable cash support, the exact model PV is strictly
   increasing in `σ` for payer and receiver alike.
   With the mean refit, the two lognormal quantile functions for
   different positive widths cross once. The increasing mark
   preserves the crossing; equal means then give strictly more
   expected positive-part payoff at every interior hurdle for the
   wider distribution. At zero variance the same comparison follows
   from the deterministic mean. Test the single-name hurdle `G`
   against `[W(0),U]` and the index hurdle `G−L` against
   `[f W(0),f U]`, using the dated cash bounds in CREDIT-15
   without dividing by the live factor. A hurdle inside these
   bounds still requires a resolved premium bracket because
   `U` can exceed the attainable mark.
   At or outside support, at the exact lower mean, or with no
   stochastic exposure, price is independent of volatility. A
   matching flat live premium gives a not-identifiable error,
   a definitely inconsistent one gives out-of-range, and an
   unresolved comparison reports numerical indeterminacy.
   Resolved lifecycle branches have no implied model volatility.

8. **Use the closed interval and independently check the answer.**
   Start at zero with exact deterministic pricing. Expand the bracket
   in increments of one total log-spread standard deviation up to
   annual decimal volatility `5`. An interior initial guess can shorten
   the first increment. Stop at a sign change. This avoids forcing
   unrelated extreme spreads when the first default payment has a
   higher discount factor than the rebate and no par solution exists
   at sufficiently high spreads. Reject a target definitely outside
   the available range. Accept a literal
   endpoint only when its residual overlaps zero under the
   numerical allowances and meets the repricing gate below;
   otherwise an unresolved endpoint comparison fails. If both
   endpoint comparisons overlap, the range is unresolved. For a
   resolved interior bracket, use shared checked
   [Brent](../core-numerics/brent-root.md) directly in `σ` with
   absolute coordinate tolerance `1e−10` and at most 100 updates.
   Use actual checked PV residuals. Use an interior sample to
   update the bracket only when its residual sign is resolved
   under its allowance. If its sign overlaps zero, it can stop
   the owner search as a candidate only if it meets the repricing
   gate; otherwise return numerical indeterminacy. This owner
   stop preserves the actual residual and does not supply a
   synthetic zero to Brent. No positive floor, seed or arbitrary
   root choice. Independently
   reprice the actual returned value, requiring
   `abs(PV−target)+allowance <= premium_tolerance` in common
   currency units. Propagate domain, arithmetic, mean-fit,
   integration, work and price resolution failures. The premium
   gate gives no guarantee of volatility accuracy near flat Vega.

9. **Carry numerical qualification through the reported experiments.**
   Use CREDIT-15's support-scaled interior estimator budget and
   omitted-tail allowance plus the observed forward mean-fit
   residual allowance in each repricing. For an increasing mark at
   fixed volatility, coupling two spread locations with the same normal shock orders
   their marks pointwise. The change in expected positive-part
   payoff is bounded by the mean change times the live factor
   (one in the single-name inner payoff); apply the same notional,
   survival when applicable, and discount scales as pricing.
   Include relevant checked rounding allowances. Carry scenario
   allowances through the absolute stencil weights and check
   hedge span resolution before dividing. Label estimates whose
   differences cannot resolve a sign under those allowances, and
   fail if a required comparison or arithmetic cannot be resolved.
   A materially negative live model Vega against the monotonicity
   rule is a pricing inconsistency; do not clip it. Operational
   integration allowances are not certified true-error bounds or
   claims of convergence to derivatives.

10. **Reconcile Rust, registry, hosts and risk consumers together.**
    Use one Rust owner and common replay context for direct and
    registered risk. Expose the standalone typed `implied_vol`
    operation through both hosts; remove the CDS-option generic
    premium-override metric route that prices a base PV first.
    Do not change unrelated products' overrides. Replace ambiguous
    CDS-option generic Delta/Gamma/Vega/Theta, underlying spread
    DV01 and par-spread entries with the selected names and units.
    Keep rate, credit and recovery quote risk basis-qualified.
    Record active branch and source identities, native strike and
    resolved volatility basis and coordinate, shock targets,
    quote recipes, represented moves, stencil, units and
    numerical qualification. A potential source declaration does
    not imply runtime dependence. Portfolio and attribution may use
    only compatible additive units and matched shock bases: hedge
    ratio is not a currency risk, diffusion Theta is not carry, and
    point-vol Vega is not exposure to an unrelated surface move.
    Reconcile existing bindings, strict errors and parity, schema
    and metric catalog, reporting, attribution, fixtures and
    examples. Hosts only convert values and propagate Rust results.

## CDX market conventions

These risk definitions combine [Bloomberg DOCS 2055833, section 2.5](../../../REFERENCES.md#bloomberg-cdso)
with observed CDX option pairs and quote changes. They share the
[CDX pricing assumptions](15-cds-option-quadrature.md#cdx-market-conventions).
Freeze the base exercise payment `G_e` in expiry cash under every shock. Refit the
spread mean to the appropriate cash target when repricing, including
each trial in implied volatility inversion.

- **Displayed forward.** Add the PV of expected protection through
  expiry and confirmed unpaid losses to the surviving protection PV.
  Divide by the discounted surviving premium annuity. In CREDIT-15
  notation the result in bp is
  `10000 {f [D(z) Q P_z + B] + D(e) L} / [f D(z) Q A_z]`.
  Here `P_z` and `A_z` are the conditional delivered protection and
  clean annuity per surviving notional in settlement units. This
  display leaves the pricing target and exercise losses unchanged.
- **Delta and gamma.** Estimate the derivative of option PV with
  respect to loss-adjusted forward PV by a central difference with
  step `1e−6` of surviving notional. For gamma, move the quoted
  spot index spread by +5 bp and −5 bp. Apply the resulting spot
  CDS PV changes to the forward PV and report the upper delta less
  the lower delta.
- **Credit and rate risk.** Parallel CS01 uses the signed PV change per
  bp for an upward shift in equivalent par spreads with hazard
  recalibration. The default shift is 1 bp.
  Parallel IR DV01 uses `[V(r + h) − V(r)] / h` in currency per bp
  with the configured positive rate step `h` in bp, default 1.
  Reprice both endpoints on the same equivalent par spread basis
  with strike cash and volatility fixed. The benchmark shift acts
  on rate quotes for a calibrated curve and directly on rates for
  a supplied curve without a recipe. Bucketed DV01 stays central.
  Bloomberg specifies an upward shift but leaves the benchmark rate
  representation and credit recalibration unspecified in this note.
- **Volatility and time.** Vega uses an upward move of one annual
  volatility point (`σ+0.01`) by default. Use a backward difference
  when that move would exceed the upper boundary. Daily theta shortens
  the ACT/360 diffusion time by `1/365.25` model years and unwinds
  the expiry discount for the same fraction of a year. Contract dates
  remain fixed.

## Implementation update, 2026-12-16

The [risk calculations](../../../../finstack-quant/valuations/credit/src/cds_option/README.md#metrics)
use matched clean forward hedge ratios in `dated` mode and forward
cash derivatives in `cdx_market` mode. Rate and recovery shocks
preserve the base exercise payment in both modes.
Daily theta refits the distribution after shortening the diffusion clock.
The reported volatility sensitivity is in currency per model volatility
point. The full lifecycle and reporting requirements remain separate.

The [CDX comparison](../../../../goldens/data/pricing/bloomberg/cds_option/RECONCILIATION.md)
records the instrument results and the outstanding Bloomberg inputs.

## Implementation update, 2026-12-30

The live, depleted and confirmed option branches provide one raw
holder value before currency finalization. The
[registry test](../../../../finstack-quant/valuations/credit/src/family.rs)
checks exact agreement of the raw default and registered dispatches
for a single-name swap and a spread option.

The standalone [implied volatility solver](../../../../finstack-quant/valuations/credit/src/cds_option/pricer.rs)
takes a currency premium, a positive same-currency cash tolerance and an
optional starting volatility. It uses the forward exercise state without
requiring a volatility surface, checks stochastic support and the price
range, brackets in total deviation and verifies the repriced premium with
the pricing allowance. A generic metric without those cash inputs cannot
request inversion. The typed Python and WASM methods take the same inputs.

Resolved cash has no live spread diffusion. An unpaid future amount
retains discount risk, and a physical delivery uses the underlying
product risk with the batch recalibration provider until transfer.

The [solver tests](../../../../finstack-quant/valuations/credit/src/cds_option/spread_quadrature/tests.rs)
cover independent premium inputs, wrong currency and flat or depleted
states.

The [parallel spread gamma](../../../../finstack-quant/valuations/credit/src/cds_option/metrics/delta.rs)
replays the equivalent par center and the two parallel quote shifts.
The `spread_gamma` key reports the resulting PV second difference
divided by the squared decimal spread step. The [credit attribution
consumer](../../../../finstack-quant/attribution/src/metrics_based/credit.rs)
uses this unit. Only the CDX market model offers `gamma`, the
dimensionless change in delta across the ±5 bp spot interval.

The [benchmark](../../../../finstack-quant/calibration/benches/credit_cs01_pricing.rs)
uses independently bootstrapped −1, 0 and +1 bp par strips, daily
default integration and a split 128-node option integral. The USD
10 million payer has curvature of 3,264,808,667.77 USD per squared
decimal spread. The dimensionless hedge ratio remains 0.97599179.

The [risk estimator](../../../../finstack-quant/valuations/credit/src/cds_option/estimate.rs)
propagates the observed normalized mean-fit residual, integration and
tail budgets, and floating-point allowances from each native option
repricing. The live parallel and bucketed spread and rate stencils,
recovery, default jump, hedge ratio, gamma, model Vega and daily
diffusion Theta use those allowances. The spread shocks retain the
opening exercise payment and volatility, including surface-derived
volatility. A clean hedge span whose interval touches zero fails before
division. Vega below the negative allowance is a pricing inconsistency.

Results retain their computed signs and amounts. The metric siblings
`cds_option_allowance::absolute::<metric>` and
`cds_option_allowance::unresolved::<metric>` give the propagated
amount and a sign diagnostic. The diagnostic is one for a nonzero
allowance spanning zero. The zero-intensity payer exercises that
case for Vega and daily Theta. These are operational estimates.
They do not bound upstream calibration error, full calendar rolls or
cash and delivered-trade risk transferred to another owner.

## Observed behavior

The following observations describe the November audit revision above.

### Choice and rationale

Public option risk mixes screen conventions and repriced sensitivities. Spread-strike Delta/Gamma are Black screen quantities, while clean-price strikes use quote-rebootstrap hedge ratios; these are not uniformly derivatives of the quadrature PV.

### Scope and input domain

Live CDS options under record 15. Price-strike Delta/Gamma and CS01 require replayable hazard quotes and a recalibration provider. Volatility inversion accepts finite nonnegative currency premium and positive model volatility within [1e−6,5].

### Algorithm

1. Spread Delta is Black N(d1) (payer) or N(d1)−1 (receiver), using the loss-adjusted displayed forward, strike, sigma and expiry time. Nonpositive inputs or near-zero σ√T return zero. Spread Gamma is Delta(forward+5bp)−Delta(max(forward−5bp,1e−12)), without dividing by the bump.
2. Clean-price Delta divides the option PV difference by the synthetic underlying CDS PV difference under symmetric ±1bp par-quote hazard rebootstrap. Both legs hold native strike and resolved sigma fixed. Gamma is the difference of these hedge ratios under outer ±5bp quote bumps. Missing provider or near-zero underlying difference fails.
3. No underlying spread-DV01 metric is published (removed 2026-12-10); the symmetric denominator used by Delta stays internal. Option CS01 uses shared quote-rebootstrap logic. DV01 shifts only discount rates and freezes the hazard curve, while Recovery01 changes contract recovery and replays available hazard calibration.
4. Vega is PV(σ+.01)−PV(σ), recalibrating the spread mean at each sigma; it errors if the bump exceeds 5. Theta reduces diffusion time by 1/365.25 year with calibrated m, schedules, curves and settlement DF held fixed; it is not a full date roll.
5. Implied volatility Brent-solves premium residual in log sigma, tolerance 1e−10, bounds [1e−6,5]; endpoints must bracket the target. Expiry at/before as-of returns zero before pricing, even though direct PV rejects post-expiry valuation.

### Selection and controls

Strike kind dispatches screen risk. Direct CdsOption.delta/gamma passes no provider, so clean-price strikes require the metric engine for these quantities. Standard sensitivity controls set rate/CS01 bumps; Delta/Gamma/Vega screen bumps are fixed constants. Bucketed DV01 delegates triangular key-rate framework logic.

### Conventions

Delta is a dimensionless hedge ratio; Gamma is the change across the full ±5bp screen interval, not currency per decimal-spread squared. Vega is currency change per +1 volatility point; Theta is currency per one fixed-model day. CS01/DV01 are currency per bp.

### Limitations, failure and fallback

Screen Delta returns zero in the zero-vol limit rather than deterministic exercise Delta. CS01/Delta/Gamma return zero at expiry whereas cash-settled PV can still carry payoff; IV also returns zero after expiry. Quote replay for price-strike Delta/Gamma and underlying SpreadDv01 leaves doc-clause/valuation-convention overrides absent, unlike generic option CS01. Fixed mean Theta and frozen hazard DV01 need explicit consumer interpretation.

### Alternatives and tradeoffs

Full PV bump Greeks, analytic differentiation through the mean calibration, and full market-date-roll Theta are alternatives requiring a separately named convention. Current supported screen and quote-risk measures should remain distinguished.

## Evidence

Owners: [option metric implementations](../../../../finstack-quant/valuations/credit/src/cds_option/metrics), [pricer.rs](../../../../finstack-quant/valuations/credit/src/cds_option/pricer.rs), [spread quadrature](../../../../finstack-quant/valuations/credit/src/cds_option/spread_quadrature/engine.rs). pricer.rs lifecycle tests and the metric implementation formulas provide behavioral evidence; [Bloomberg CDSO](../../../REFERENCES.md#bloomberg-cdso) and [Black 1976](../../../REFERENCES.md#black-1976) provide convention/background pointers, not proof of this implementation’s parity.

[Direct option methods](../../../../finstack-quant/valuations/credit/src/cds_option/types.rs),
[generic scalar pricing](../../../../finstack-quant/valuations/src/pricer/json/dispatch.rs)
and [metric registry](../../../../finstack-quant/valuations/core/src/pricer/registry/mod.rs)
locate the pricing and replay entry points.

### Independent review evidence

The November examples below use the former continuous-premium
approximation. The [CDX comparison](../../../../goldens/data/pricing/bloomberg/cds_option/RECONCILIATION.md)
uses the dated model.

- Refit and integrate the November unit model independently using split
  composite Simpson over `[-12,12]` and bisection, with `H=5`,
  `g=.6`, `c=.01`, `T=1`, mean `.04`, `G=.04605548253282`
  and unit `N D Q`. Payer premiums at `σ=0,.2,.4,.8,5` are
  approximately `0,.0042198219,.0107003300,.0230054964,.0651451130`.
  Bisection recovers `.4` to the shown precision. At `σ=.01`,
  the positive premium is about `1e−16`, below the retained
  model's tail allowance. With `G=.61` the payer premium is
  structurally zero across the whole interval.
- In a synthetic continuous flat forward example with `N=10m`,
  `D=1`, `H=5`, `g=.60`, `c=.01`, `T=1.2`, `σ=.40`
  and strike cash frozen at `(.02−c) A(.02)`, apply a ±1bp
  stencil around spread `.0225`, with `F=(s−c)A(s)` and
  `Q=exp(−sT/g)`. Refit the mean each time. Payer and receiver
  CS01 are approximately `+2741.96` and `−1375.82` currency/bp
  against reference `+4029.72` currency/bp. Hedge ratios are
  `.680435` and `−.341417`. This checks formula and units,
  without qualifying dated market replay.
- In a matched index example with `N=1m`, `D=.98`, `H=5`,
  `g=.6`, `c=.01`, `f=.85`, `L=.02`, `F_*=.03`,
  `G=.0455`, `σ=.40`, and `T=1`, independent split quadrature
  gives payer and receiver PV about `9810.80`. Central Vega with
  step `.01` is `+239.11` currency per vol point. Shortening
  the diffusion clock one day and refitting gives `−13.11`
  currency for both; holding the calibrated location fixed instead
  introduces about `2.10` currency of spurious parity difference.
  A separate confirmed `10000` cash claim at half a year and
  continuous rate `.04` gives direct ±1bp DV01 about `−.49010`
  currency/bp, with no diffusion dependency.
- In a separate continuous flat single-name illustration at zero
  volatility, let `N=1m`, `D=.98`, `H=5`, `c=G=.01`,
  `R=.4`, expiry one year, and intensity `λ=.03` at center.
  Use `Q=exp(−λ)`, `F=[(1−R)λ−c](1−exp(−λH))/λ`
  and a full remaining payer front-end window. The `.01`
  recovery stencil yields about `−1614.35` with frozen intensity,
  versus `−60.30` if flat par spread `.018` is held and
  `λ=.018/(1−R)` is refit. This isolates the basis choice.
- Production evidence remains open: check quote center and actual
  endpoints on qualified dated replay, both strike kinds, survival,
  default and settlement branches, both rate and recovery bases,
  bump-size convergence and error amplification, payer/receiver
  parity, IV endpoint/flat/near-flat cases and exact host parity.
