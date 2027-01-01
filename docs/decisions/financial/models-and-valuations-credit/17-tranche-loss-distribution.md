# MODELS-AND-VALUATIONS-CREDIT-17: Finite-pool tranche losses and base correlation integration

- Decision status: **Accepted — complete checked finite-pool tranche loss package, 2026-11-13**.
- Implementation status: The [finite-pool pricer](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing) uses explicit copula elections, local dated PDs, literal correlations and checked interim losses and recovery writedowns. The daily projection selects explicit tolerances and work limits.
- Validation status: Native daily losses, work limits, payment and calibration controls passed in the cases below. Independent fitted-source replay, extreme arithmetic and independent qualification of the complete heterogeneous grid remain open.
- Audit date: 2026-11-05.
- Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision for checked finite-pool tranche losses

1. **Bind the contract, composition, dependence law and source.**
   Require positive tranche notional and literal percent strikes
   `0<=A<D<=100`, including valid strikes and widths below 1%.
   Validate ordering on the supplied percent values, form the
   original width from `(D−A)/100`, and preserve the represented
   interval with checked geometry. No magnitude inference or
   minimum-width floor. Select Homogeneous or Named under
   [CORE-MARKET-19](../core-market/credit-index-composition.md)
   and explicitly select Gaussian, Student-t, random factor loading
   (RFL) or shared TwoFactorGaussian under
   [CREDIT-09](09-copula-kernels.md#accepted-decision-for-checked-copula-laws-and-latent-factors).
   The same selection serves standalone, registered and prepared
   routes; an absent copula is not Gaussian. Bind the base-correlation
   source to the exact pool/version, recovery and hazard basis,
   selected copula and parameters, market origin and contractual
   maturity under [CORE-MARKET-18](../core-market/base-correlation.md).
   A fit carries its actual provenance; a generic model key or copied
   correlation does not establish it. Preserve the selected literal
   correlation and PD endpoints. No source smoothing, clipping or
   cross-model substitution.

2. **Resolve seasoning from authoritative original-pool amounts.**
   At valuation close require recognized historical loss `L0`,
   recovered principal `G0` and the corresponding live pool
   share `F`, with coherent original-basis mass `L0+G0+F=1`
   under the composition representation budget. For a named pool
   reconcile exact original roster, live and exited identities,
   dates and recognized loss/recovery against original member
   weights. Keep each supplied live weight; shared hazard curves
   do not merge names. Preserve zero-weight identity. For a
   homogeneous pool require original count `N` and remaining
   count `n`, so a live name is still `1/N` of original
   pool and exited gross share is `(N−n)/N`. Form `F` from
   live exposures or the count ratio, not from a residual that
   can erase a small live balance. Do not redistribute rounding,
   infer past defaults from loss divided by today's LGD, or replace
   historical recoveries in a future recovery scenario. If recognized
   event amounts or pool state are unresolved, refuse the affected
   request. Cash entitlement, unpaid amounts and settlement timing
   belong to [CREDIT-18](18-tranche-projection.md).

3. **Use local dated marginal PDs and a named interim convention.**
   For each live member, use `p_i(t)=−expm1(−J_i(v,t))` on the
   admitted hazard source clock from valuation close `v` through
   the requested date `t`, under
   [CORE-MARKET-04](../core-market/hazard-survival.md). The curve
   may have an earlier base if both endpoints are supported.
   The loss engine takes strictly ordered requested live dates
   through maturity, with the valuation close as its zero-future
   baseline. It does not restart conditioning at coupon dates,
   run live PD backwards, or infer an expired state from rounded
   survival. This is a re-anchored live-pool law on those marginals;
   it does not infer a latent-factor posterior from past defaults.
   For each required cap use the contractual-maturity base
   correlation at its **original** percent strike on every
   projection date. This fixed-maturity reuse is the selected
   interim approximation. No time interpolation, maturity
   substitution or lookup at effective strikes. If coverage
   excludes pre-start defaults, refuse to use the valuation-close
   live pool as a future-start pool; a separately qualified
   forward-pool model is outside this package. No discount
   lookup is required for loss itself.

4. **Separate bottom-up loss from top-down principal erosion.**
   Write `a=A/100`, `d=D/100`, and `w=(D−A)/100`. The live
   interval sits between historical bottom loss and top recovery.
   For either original fractional strike `k` let `b(k)` and
   `u(k)` be the lengths of the live interval below and above it:
   mathematically `b(k)=clamp(k−L0,0,F)` and
   `u(k)=clamp((1−k)−G0,0,F)`. These are contractual intersections,
   with checked geometry and exact boundary identities. Prior
   tranche loss is `min(L0,d)−min(L0,a)`; prior recovery erosion
   is `min(G0,1−a)−min(G0,1−d)`. Both use original pool units.
   For future defaults use the same indicators `I_i` in loss
   `X=Σ w_i(1−R_i) I_i` and recovered principal
   `Y=Σ w_i R_i I_i`, where each `w_i` is a live original
   weight. With `C_X(k;ρ)=E_ρ[min(X,k)]` and likewise for
   `C_Y`, compute future tranche loss
   `C_X(b(d);ρ_D)−C_X(b(a);ρ_A)` and recovery erosion
   `C_Y(u(a);ρ_A)−C_Y(u(d);ρ_D)`. Subtract on the same pool
   basis before dividing by the original width. Only loss
   creates protection, while both reduce outstanding. Preserve
   historical amounts when the live layer is exhausted: future
   erosion is exactly zero there. Use zero-cap, uncapped marginal
   mean, deterministic and full-pool identities where established.
   With identical endpoint laws, evaluate the direct band payoff
   where needed to resolve narrow-width subtraction.

5. **Keep finite conditional default laws.** Conditional on
   the selected factors, use independent per-name Bernoulli
   events. For a homogeneous live pool use the checked finite
   [binomial PMF](../core-numerics/binomial-mass.md). For a named
   pool with exactly equal positive increments in the evaluated
   loss or recovery channel, a Poisson-binomial count recursion
   preserves each name's own conditional PD and the actual common
   increment. Select it when its state and work preflight passes.
   Otherwise select exact conditional subsets when their count is
   at most 200,000 and their state-visit preflight passes, or bounded
   grid convolution when the exact paths do not fit per-node limits.
   Added 2026-12-17: after the equal-increment and exact-subset
   paths and before the 0.001 grid, a pool whose names fall into at
   most 17 distinct exact increments takes the exact product of one
   Poisson-binomial count law per increment group. It applies when
   the joint count states number at most 200,000 and their visits
   stay within the grid's own per-node work limit.
   Select the path before quadrature from the admitted geometry.
   Strip only established deterministic events or exact zero
   contributions from the calculation, preserving the roster and
   probability basis. No tolerance-based homogeneity, positive
   weight pruning, large-pool approximation, Monte Carlo or
   alternate method chosen after failure.
   [Laurent and Gregory](https://www.maths.univ-evry.fr/pages_perso/crepey/Credit/cdo_laurent_gregory.pdf).

6. **Bound the approximate grid separately from integration.**
   When the grid is required, use an explicit finite positive
   step `h` in original-pool fractions. An increment
   `h(k+α)` uses adjacent offsets `k,k+1` on default with
   weights `1−α,α`; keep the no-default probability separately.
   Collapse grid points at or above the cap into an absorbing
   cap-payoff state. This must preserve the capped payoff of the
   unconstrained rounded recursion, including upper splits at
   the last bin. Check integer indices, shifts, contribution
   geometry and finite nonnegative mass. For each capped loss
   or recovery leg report a one-sided grid allowance:
   `0 <= exact−grid <= (h/2) sqrt(Σ p_i α_i(1−α_i))`
   in exact arithmetic, with unconditional marginal `p_i`.
   The adjacent split is mean preserving given the defaults;
   concavity of the cap and the expected absolute rounding
   error give this bound. Carry both caps' allowances through a
   band or base subtraction. This bound does not include factor
   integration or arithmetic. Limit each grid or subset to
   200,000 states and each conditional law calculation to
   5,000,000 state visits. Require explicit positive aggregate factor
   evaluation and conditional work limits across dates and
   legs. Reject unavailable resolution, excess work or a grid
   that cannot meet the declared allowance. Do not silently
   rescale PMF mass or discard a required split.
   [Andersen, Sidenius and Basu](https://www.risk.net/derivatives/credit-derivatives/1530334/all-your-hedges-one-basket)
   describes conditional recursion on a discretized loss distribution.

7. **Integrate the selected law with its actual factors and limits.**
   At exact `ρ=1` each supported law uses a common uniform
   default threshold; sweep the sorted marginal PD breakpoints
   and integrate the resulting step payoff exactly in law.
   Gaussian independence at `ρ=0` uses the unconditioned
   finite-pool law. Shared TwoFactorGaussian reduces to the
   same one normal for this one-pool expectation because both
   common coordinates and their shares are common to every
   name. This is not a sector-specific model. For interior
   Gaussian and conditional normal axes use checked open-node
   adaptive Gauss–Legendre order 8 under
   [CORE-NUMERICS-04](../core-numerics/quadrature.md) on
   `[−10,10]`, with initial panels of width at most one.
   For conditional score `(c_i−b z)/s`, where `c_i` is
   the appropriate threshold (multiplied by the square root
   of scale for Student-t), split at the interior points
   `(c_i+j s)/b` for `j=−8,0,8` when `b,s>0`.
   Reject required unresolved geometry. Use literal PD
   endpoints and separate analytic
   omitted normal mass `2Φ(−10)<1.524e−23` per truncated
   axis, scaled by the applicable payoff bound.
   For RFL, use CREDIT-09's checked shared loading, evaluate
   its zero and unit atoms at their full normal masses using
   independence and the common-uniform sweep, and integrate the
   continuous loading region within the normal bounds, splitting
   at its clipping breakpoints. Constant RFL reduces to Gaussian.
   For Student-t, integrate the inner normal conditionally on
   the shared Gamma scale under CREDIT-09; the normal is unused
   at `ρ=0` but the scale remains common. Compare normalized
   Laguerre orders 32 and 64 for that scale and use order 64
   only if the difference and inner estimator allowances pass
   the declared gate. No separate per-name scale, normal
   substitution or claim that order agreement controls true
   mixing error. [Demarta and McNeil](https://onlinelibrary.wiley.com/doi/10.1111/j.1751-5823.2005.tb00254.x).

8. **Budget actual work and economic resolution.**
   Require an explicit finite positive tolerance for each
   normalized loss and recovery result, expressed as a fraction
   of original tranche notional, and explicit adaptive depth and
   aggregate work limits. Convert the tolerance to original-pool
   units with the original width. Allocate per-component
   quadrature budgets before evaluations, with deterministic
   proportional panel shares and separate half budgets for
   inner and outer estimator terms on nested axes; propagate
   the actual conditional estimates and outer comparison without
   assuming cancellation. Charge the representation discrepancy in
   the live pool mass to arithmetic qualification where it affects
   the payoff; it does not authorize changing weights or prior
   amounts. Count actual callbacks and conditional
   state visits, including both Student-t orders, across the
   whole request. Use the core binomial mass gate on its own
   path. For the other positive recurrences and enumeration
   require compensated total mass within `32(n+1) EPSILON`
   of one for `n` contributing names. This is a sanity gate,
   not a price error bound. Use ordered compensated
   accumulation and stable scaled products. Carry grid, omitted
   mass, operational estimator and arithmetic allowances
   separately through subtraction, date differences and width
   normalization. Check the combined allowance against the
   requested tolerance; refuse unresolved arithmetic and
   exhausted work. State the selected paths, settings, actual
   work and allowances. A quadrature difference is an operational
   estimate; narrow-band or rare-tail accuracy still requires
   independent qualification.

9. **Reject inconsistent tranchelets at every requested date.**
   On the common original-pool basis, both future erosion
   components must be nonnegative, their sum must fit within
   the surviving tranche width, and both must be nondecreasing
   from the valuation baseline across ordered dates. Carry the
   appropriate one-sided and symmetric allowances into these
   comparisons. Preserve a feasible computed result and disclose
   its uncertainty near a boundary. An infeasible result beyond
   the applicable operational allowance is a model-consistency
   failure under the selected profile; an infeasible result
   overlapping the bound is numerically unresolved. Do not
   publish either as qualified loss, or floor a component,
   replace it with a cumulative maximum, or cap it to make
   outstanding positive. Do not drop checks at interim dates
   or on the recovery side. These checks apply to the requested
   dates and tranche; passing does not establish a globally
   arbitrage-free loss surface or joint dynamics.
   [Brigo, Pallavicini and Torresetti, sections 3–5](https://arxiv.org/html/0912.5427v3#S3).

10. **Reuse one checked result across product and host routes.**
    The immutable Rust owner returns dated future loss and
    recovery erosion, historical-inclusive cumulative fractions,
    and outstanding on the original tranche basis. Preserve
    that state at zero live width. The expected-loss metric is
    unsigned future loss Money from the same maturity node,
    valuation close and admitted model, without a separate
    Gaussian or maturity-only shortcut. CREDIT-18 owns payment
    dates, cash entitlement, accrual and protection timing and
    must consume the checked loss increments without repairing
    them. [CREDIT-19](19-tranche-risk.md) owns risk experiments
    on the same selected engine; calibration owns fit objectives
    and must use the identical valuation and allowance basis.
    Reuse preparation only for matching pool/state, date,
    source, full law and numerical controls. Reconcile direct,
    registry, prepared calibration, projection, metrics, Python
    and WASM routes, strict restore, declarations, schemas,
    parity, docs and fixtures. No new host model or numerical
    implementation. Stochastic recovery, bespoke mapping and
    full dynamic loss or cash-waterfall modeling are separate.

## Implementation update

The [credit index](../../../../finstack-quant/core/src/market_data/term_structures/credit_index.rs)
binds its original pool and hazard roles to specific curve IDs and
contractual terms. Selecting a numeric source requires a market origin
and an authorized fingerprint for each copula. Different numeric laws at
one maturity can share a source only by explicit election of the same
curve and origin. A fit retains ordered quote IDs, market origin and
contract identity. The [fitted curve](../../../../finstack-quant/core/src/market_data/term_structures/base_correlation.rs)
retains a fingerprint of the index, original exposure and hazard roles,
contract, ordered quotes and detachment grid. This survives removal of
the index binding and market serialization. A 125-name fit cannot be
reattached to a 100-name pool after an intermediate unbound state.
Level shocks preserve this identity. A [Student-t fit](../../../../finstack-quant/core/src/market_data/context/student_t.rs)
also records the original pool and hazard roles. Restoring a fit requires
that pool to be present and match. A rebuilt pool with different
exposures must explicitly select its numeric sources again.
Trial knots must use the prepared curve ID. An
unbound index remains usable as the pool for a new calibration target.
[Calibration tests](../../../../finstack-quant/calibration/tests/calibration/base_correlation.rs)
exercise explicit preparation with the selected target and law, protection
of unrelated sources, and restoration of the published market record.
The native run passed the seven [credit-index tests](../../../../finstack-quant/core/tests/market_data/credit_index.rs)
and all nine base-correlation calibration cases. These included rejection
of a fitted curve assigned to another pool, conflicting numeric elections
and the original invalid five-year skew. Three- and five-year contracts
selected their own curves after restoration.
Recovery and hazard shocks preserve the fitted pool's obligors,
original weights and source roles. These checks establish source
selection. Independent calibration replay still needs the full original
quote inputs and market snapshot.

The [daily settlement worksheet](../../../../goldens/data/valuations/tranche_quote_risk.md)
records the independent bootstrap and daily loss calculations for the
3–7% tranche. Both calibration benchmarks passed on 2026-12-30 with the
original tolerances for PV, CS01, correlation delta, jump to default and
par spread. The [golden test](../../../../goldens/rust/tests/valuations/tranche_quote_risk.rs)
now makes the same comparisons, and the benchmarks only measure time.

The [conditional count calculation](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/heterogeneous.rs)
keeps the full grid and work preflights. After those checks the count
recurrence can collect all states with the same terminal payoff in one
absorbing state. This applies at the upper end for defaults and at the
lower end when counting survivors. The 50-name dispersion case used
6,062,368,032 visits for 1,825 daily closes.

The [senior 40–80% case](../../../../finstack-quant/valuations/credit/tests/performance/tranches.rs)
with 125 distinct issuer probabilities exceeds the standard 20 billion
state visits. The default case checks rejection. A separate 200 billion
visit run used 91,114,164,288 visits and matched the independent
USD 2,149,562.2534571253 value within the original USD 0.38064709 bound.
Both runs retain the same numerical accuracy, dates and credit inputs.

For the 125-name 3–7% case, the Gaussian attachment and detachment
correlations are identical and recovery is uncapped. Both loss caps can
use the same conditional count distribution. Each cap retains its own
error estimate. This case used 16,139,149,144 visits under the standard
limit.

For the [four-name Student-t control](../../../../finstack-quant/valuations/credit/benches/cds_tranche_pricing.rs),
one default erases the 3–7% tranche. The offline calculation therefore
integrates the product of the four conditional survival probabilities.
It uses 48 degrees of freedom and 25% correlation. Independent scale and
factor rules (Laguerre 80 with Hermite 96 and Laguerre 112 with Legendre
192 over [−11,11]) agree within USD 0.000001. The previous close sets
the day's premium balance under [CREDIT-18 §4](18-tranche-projection.md).
Enumerating possible first-default dates with premium earned through the
default day confirms USD 1,975,252.567649 premium against
USD 2,352,729.759879 protection. The USD −377,477.192230 reference
has a USD 0.13 allowance including the premium effect of the 1e−8 loss
tolerance. The control checks rejection at 100 million factor evaluations
before pricing with a separate 300 million evaluation limit.

The [archived financial references](../../../../finstack-quant/valuations/credit/tests/fixtures/valuation_b4_tranche_reference.json)
retain their original targets and bounds. The [current exact-bit checks](../../../../finstack-quant/valuations/credit/tests/fixtures/tranche_replay_c2.json)
use the current canonical hash format and conditional default probabilities.
The new calculation avoids subtracting nearly equal survival probabilities.
Independent SciPy evaluation of the 330,939 conditional probabilities gave
a maximum absolute difference of 4.44 × 10⁻¹⁶. The reproducibility checks
cover the same 4,158 Gaussian probes and 6,804 cap values on Apple Silicon.
Numerical comparisons run on every supported target.

The live projection uses the surviving count divided by original count
for a homogeneous pool and a compensated sum of surviving original
weights for a named pool. The historical amounts and surviving exposures
must sum to one within the core representation budget. Their discrepancy
enters the arithmetic allowance in fractions of original tranche face.

The [factor integrator](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/integration.rs)
uses open order-eight adaptive Gauss–Legendre panels across the retained
normal interval. It splits at conditional transitions, rotates the shared
two-factor direction, and treats clipped random-loading atoms separately.
The continuous final loading interval uses a square substitution for its
vanishing idiosyncratic scale. The product law retains the two shared-scale
Student-t checks. At unit correlation a common event or sorted PD sweep
replaces factor quadrature. When the same dependence law applies at both
strikes and one channel is completely uncapped, its marginal mean is
known. Both remaining cap expectations share a finite conditional PMF
and retain separate adaptive estimates. A common-law homogeneous tail
too small to resolve by cap differencing uses its direct band payoff.

The [named distribution](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/heterogeneous.rs)
checks compensated PMF mass without renormalization. Absorbing count and
grid states retain probability beyond each cap. Capped tails accumulate
positive payoffs directly. The grid allowance uses adjacent offset variance
and unconditional marginal PDs. [Work controls](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/work.rs)
apply across projected dates and loss channels. Native homogeneous dates
can run concurrently when their worst-case work fits the aggregate
budget. Dates are checked in chronological order. The last successful
homogeneous vector can be reused for a raw price after validating the
source identifiers, valuation date, exact daily PDs, law, recognition
history, effective geometry and limits. Payment amounts and discount
factors are recomputed. Full projection reports measure their own work.

Expected loss now requires every preceding daily close to qualify.
For the 125-name sample on 2 January 2025, independent conditional
binomial quadrature gives a signed 10–15% pool loss of −1.344553876e−10.
The combined per-cap tolerance for this layer is 1.25e−10. The price
and expected-loss metric reject the first close even though the isolated
maturity loss is positive. The maturity controls remain separate checks
of the finite-pool solver on a single requested date.

The 30 April 2026 [CDX regression case](../../../../finstack-quant/valuations/tests/data/pins/cds_tranche/cdx_ig_5y_3_7_mezz.json)
has a similar inconsistency at 3–7%. With the original 25% and 35%
correlations, independent quadrature gives −4.344962733e-10 on 1 May.
The [rejection check](../../../../finstack-quant/valuations/tests/pins/mod.rs)
retains that skew. A separate 25% and 30% case uses the same five clean
CDS quotes, strikes, dated coupons and tolerances to test positive
pricing and risk. Its minimum daily increment is 2.228819776e-9
in pool units. Both controls use 192, 256 and 384 Legendre nodes.
Rust and Python rejected the original first close and passed all five
controls for the admissible curve. The one-day, one-month and six-month
theta checks returned finite values.

For a two-name median-PD pool at 30% correlation with zero recovery and
a one-name cap, the bivariate normal quadrant formula gives
0.3507533289948304 for either Gaussian representation. Integrating that
formula independently over clipped loadings with volatility 0.2 gives
0.34960798150796557. Location 0.510926352096454 was solved by bisection
of the second moment. Composite Simpson at 4096 intervals in the transformed
loading coordinate was checked at 2048 intervals with exact normal atom
masses. The product test uses these fixed references.

## Observed behavior

The observations below describe the audited source revision above. The implementation update records subsequent changes.

### Choice and rationale

Base-correlation equity-loss differences use finite binomial pools or conditional heterogeneous convolution, rather than an automatic large homogeneous pool approximation. Exact small-pool state enumeration retains individual losses around tranche payoff kinks. Alternative copulas are explicitly constructible; adoption remains pending.

### Scope and input domain

CDS tranches with percent attachment/detachment, positive tranche notional, complete issuer curves when heterogeneous, issuer weights summing to one within 1e−9, and credit curves based on valuation date for live pricing. Detachment at or below 1 percent is rejected as fraction-like input, which also rejects legitimate sub-1-percent tranches.

### Algorithm

1. Infer historical defaulted pool fraction from realized loss divided by floored LGD. Erode the original pool bottom by losses and top by recoveries, divide surviving attachment/detachment by surviving pool factor.
2. Read base correlations at original attachment/detachment. Exponential boundary smoothing operates around .01/.99 with width .005; probabilities are clipped at 1e−12 before copula thresholds.
3. Conditional homogeneous defaults follow a finite binomial PMF. Sum capped loss `min(k/N × LGD,K)` and separately capped recovered amounts. Heterogeneous pools with equal PD/recovery/weights within 1e−9 take the homogeneous path; otherwise enumerate all 2^N states when within 200,000 states, else convolve a .001 portfolio-fraction loss grid with linear split of each name’s exact loss between adjacent bins. Reject grids at the size limit or above 5,000,000 issuer-grid visits.
4. Gaussian factors use adaptive Simpson over [−10,10], segmented at unit widths, absolute portfolio-fraction tolerance 1e−10 and depth 20. RFL and multi-factor use nested adaptive normal integration with that budget. Where an RFL loading is clipped at one, default is a step in the market factor, so the inner integral splits at each default threshold as it does at Gaussian correlation one. Student-t delegates to its product Gauss rule; the adaptive tolerance is not its error guarantee. These tranche-specific choices override generic Gaussian/RFL/multi-factor quadrature in [copula kernels](09-copula-kernels.md).
5. Subtract capped equity expectations at detachment and attachment, scale by surviving pool and original width. At maturity negative loss differences beyond the integration error budget produce a base-correlation arbitrage error; smaller numerical residuals clamp to zero. Interim negative loss differences are floored. Recovery-side negative differences are floored without the strict maturity loss-side contract. Successive expected losses and recovery writedowns are made nondecreasing, then writedown is capped by remaining loss capacity.

### Selection and controls

Default/new pricer is Gaussian; `with_copula` explicitly builds an alternative. Presence of issuer curves selects heterogeneous calculation. Grid and integration controls are constants, not public overrides. The .001 convolution grid has discretization error separate from the factor-quadrature budget.

### Conventions

Attachment and detachment are percent (3 means 3%); recovery, default probability and correlation are decimal fractions. Realized loss is a fraction of original pool, not tranche notional. Hazards use each curve's own clock subject to the live base-date restriction; discounting uses relative factors on the discount curve's own axis. EL fractions used for cashflows include prior loss; the separate expected-loss metric reports modeled future loss amount.

### Public finite-pool loss

`PoolLossParams`, `expected_pool_loss` and `pool_loss_distribution` ([pool_loss.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/pool_loss.rs)) expose the homogeneous pool without a tranche contract or a market. The copula is required. The correlation is the effective one and is not smoothed, unlike a tranche price near .01 or .99. The capped expectation is the calculation the tranche pricer uses. The distribution takes differences of `P(K ≤ k)`, each averaged over the factors with the same integrator: that integrand is monotone in the factor, whereas the mass of one count is a spike that narrows with pool size and correlation and that the adaptive rule can step over. Each cumulative probability has the 1e−10 absolute budget, so one count can be off by 2e−10.

### Limitations, failure and fallback

Grid convolution is discretized even though some diagnostics call it exact. Clamping and monotonicity repairs can hide interim base-correlation inconsistency; only maturity loss receives the strict tranchelet arbitrage test. Recovered-principal top-down erosion assumes index-level recovery for realized state. Smoothing also prevents direct pricing of exact independent/perfect-correlation limits.

Invalid copula parameters, incomplete issuer coverage, resource limits, nonfinite integrands and failed adaptive convergence return errors. No large-pool or Monte Carlo fallback is selected. Loss/recovery repairs and clipping do not prove general base-correlation arbitrage freedom.

### Alternatives and tradeoffs

Large-pool asymptotic approximation, FFT convolution and Monte Carlo are possible but unselected here. Explicit finite pools preserve granularity; the bounded grid controls work at a measurable discretization cost.

## Evidence

Owners: [expected_loss.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/expected_loss.rs), [heterogeneous.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/heterogeneous.rs), [integration.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/integration.rs), [sensitivities.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/sensitivities.rs), [engine.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/engine.rs), [pricer.rs](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/pricer.rs). [Pricing tests](../../../../finstack-quant/valuations/credit/src/cds_tranche/pricing/tests.rs) and [tranche integration tests](../../../../finstack-quant/valuations/credit/tests/cds_tranche) are invariant/regression evidence, not a complete external accuracy grid. See [family selection](0031-tranche-loss-model-selection.md).

- [Instrument dispatch](../../../../finstack-quant/valuations/credit/src/cds_tranche/types.rs) and [family registration](../../../../finstack-quant/valuations/credit/src/family.rs) establish default-pricer reachability. Pricing tests include homogeneous/heterogeneous agreement, maturity arbitrage errors, survival-weighted timing, recovery writedown, curve rebasing and explicit state-enumeration/factor-grid comparison for heterogeneous tail loss.
- The [loss reference fixture](../../../../goldens/data/valuations/production_tranche_loss_reference.json) identifies SciPy binomial CDF, QUADPACK and composite Gauss–Legendre values. The [distribution fixture](../../../../goldens/data/valuations/pool_loss_distribution.json) adds SciPy default-count probabilities for the same pools. This evidence does not qualify provenance or the full copula/grid domain under [ADR 0014](../../project/0014-financial-reference-evidence.md).
- Technical sources: [Laurent–Gregory](../../../REFERENCES.md#laurent-gregory-2005-factor-copulas), [Gaussian copula](../../../REFERENCES.md#li-2000-gaussian-copula), [Student-t](../../../REFERENCES.md#demarta-mcneil-2005-t-copula), [random factor loadings](../../../REFERENCES.md#andersen-sidenius-2005-rfl) and [finite-pool/multi-factor loss methods](../../../REFERENCES.md#andersen-sidenius-basu-2003).

### Independent review evidence

- Exact rational checks verified the seasoned payoff partitions
  and pathwise capacity under a common law on 55,055 scenarios.
  With historical loss `.12`, recovered principal `.08`,
  live weights `(.30,.50)`, recoveries `(.25,.60)` and
  independent PDs `(.20,.50)`, the `[10%,85%]` tranche has
  historical loss `.02`, future loss `.145` and future
  recovery erosion `.123`, all in original pool units. The
  expected remaining balance is `.616` of tranche notional.
- Two independent names with PD `.5`, increments `.0006`
  and `.0014`, and cap `.0007` give exact capped expectation
  `.000500` and `.000455` on a `.001` split grid. The
  absorbing-cap recurrence agrees with full rounded enumeration
  and preserves mass. Exact count probabilities at conditional
  PDs `(.2,.4,.7)` are `(.144,.468,.332,.056)`; common
  increment `.005` and cap `.008` give expectation `.005444`.
- Two names with PD `.10` and loss `.30` per name give
  expected loss capped at `.30` of `.057` at Gaussian
  independence, about `.0300297043` at `ρ=.999999` by
  independent split quadrature, and `.030` at perfect
  correlation. Separately, Student-t with `ν=4`, `ρ=0`
  and marginal PD `.025` gives joint default probability
  about `.002714`, versus `.000625` under independence.
- For two equal-weight names with recovery `.4` and
  `[3%,5%]`, use Gaussian `ρ_A=0`, `ρ_D=1`. Equal PDs
  of `.10` and then `.50` give exact tranchelet loss
  `−.0007` and then `+.0025` of original pool. In a
  different `[20%,32%]` example with the same correlations,
  raising the two PDs from `(.30,.05)` to `(.31,.15)`
  raises both capped expectations, yet tranche loss falls
  from `.024` to `.0133`. Two equal PDs of `.8`, strikes
  `[1%,2%]` and the reverse correlations give positive loss
  `.0112`, greater than the available `.01`. Mirroring
  the first example with `[95%,97%]` and reversed
  correlations produces recovery erosion `−.0007` at
  the interim date. These exercise distinct failure gates.
- Open evidence includes primary dated market cases and fit
  replay, near-one correlation and narrow layers, large named
  pools and work limits, RFL atoms and Student-t mixing tails,
  projection cash and native/host route equivalence.

## Relationship to the accepted base-correlation boundary

[CORE-MARKET-18's complete accepted package](../core-market/base-correlation.md#accepted-decision-exact-base-correlation-sources-and-unclipped-native-shocks)
requires checked detachment-percent queries without magnitude-based fraction
inference, actual maturity/pool/model/recovery association, and exact admitted
source parameters. Implement supported endpoint limits or refuse them rather
than smoothing into an interior band. Common pool-basis capped equity losses
must be subtracted before tranche-width normalization; increasing rho alone
does not establish consistent losses. Interim-date reuse and original-versus-
effective strikes remain explicit model choices. Record 18 was accepted on **2026-11-08**, with reconciliation/qualification
pending. Its acceptance does not adopt this record's complete loss/recovery floors, quadrature,
convolution, realized-state mapping or arbitrage acceptance methodology.

## Relationship to the accepted credit-pool boundary

[CORE-MARKET-19's complete accepted package](../core-market/credit-index-composition.md#accepted-decision-explicit-credit-pool-composition-and-exact-issuer-contracts)
requires explicit pool mode and authoritative member probability/cash-recovery/
weight inputs, strict lookup and the stated compensated mass gate. Preserve
zero-weight roster identity and distinct default events even when hazards are
shared. An approximate-homogeneity shortcut is not exact source equivalence;
qualify an approximation explicitly or preserve the actual law. Reconcile named
PDs with accepted hazard date/context/conditional-probability semantics rather
than clipped 1-sp with default context. Record 19 was accepted on **2026-11-08**, with reconciliation/qualification
pending. Its acceptance does not adopt this record's full copula/convolution/quadrature/loss-recovery model.
