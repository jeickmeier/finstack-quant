# Dated policy projections

The [implementation](../../src/structural/counterfactual/mod.rs) and
[controls](../structural/counterfactual.rs) use the following conventions.
The small examples are independent algebraic calculations. All comparisons
use absolute tolerances. The projection tests allow 2e−9 for linear solves
and binding inequalities. The household derivatives use the independent
[household controls](household.md) and their 2e−8 differentiation tolerance.

## Calendar and response menu

A decision at period d uses information available by d. The first forecast
period d + 1 is impact. The date labels may be permuted, with matching row
blocks in every input. Each dated block stores the outcomes in declared
order. A column moves a named instrument by one stated unit. Implementation
dates identify distinct news tenors. The caller supplies the vintage of
the fitted inputs, including any forecast and posterior draws.

The public adapters cover four sources.

- A solved policy graph supplies transition P, shock impact B and the
  anticipation operator C. A shock announced now for date s enters the
  forcing term at date t ≤ s as C raised to s − t times its impact column.
  Propagate these forcings forward with P. The graph must be unique.
- Household Jacobians use the original announcement and consumption or
  asset dates. The transfer example uses the middle column of the
  three-period [independent household calculation](household.md).
- Identified responses retain the fitted shock scaling, with no response
  before the impulse. In the [structural VAR study](../shocks.rs), the
  first output response is 2 on impact and 1 one period later.
- Local projections require an identification statement, a matching state
  and supported horizon labels. In the binary assignment example the two
  group means are 2 and 0. A shift of −1.5 closes a gap of 3.

For a single sequence of same-unit dated interventions the anticipation
operator removes the previous diagonal element of each Jacobian entry,
discounts the resulting new information by cognition raised to the
announcement tenor and accumulates again along the diagonal. Sticky
expectations mix the informed response with the preceding diagonal
response of households that did not update. The impact column stays
unchanged. The two-date forward model has anticipation 0.5. Cognitive
discount 0.5 and non-update probability 0.5 reduce that entry to 0.125.
With dates and columns both reversed, closing both gaps needs shifts
(−2, −0.75) in the reported order.

## Rule changes, optimal perturbations and revisions

The [McKay–Wolf projection](https://www.nber.org/papers/w30358) uses
y = b + R u. A rule A y + D u = c gives the system
(A R + D) u = c − A b. Without a rule the objective is expected
quadratic distance from the supplied target. The loss matrix acts on
deviations multiplied by the square root of each date's discount factor.
The default loss is the sum of squared levels. Each posterior realization
contributes its own forecast and response to the same projection. Omitting
a paired forecast uses the fixed forecast.

SVD gives numerical rank and the minimum-norm solution for an unconstrained
choice. Fixed columns are eliminated and Clarabel solves remaining binding
boxes. A zero floor and cap can disable an instrument. Exact policies
reject unsupported equations at any posterior support point. The residual
threshold is 1e−9 times one plus the maximum absolute right-hand side.
Projection errors and active bound indices are returned even for an
approximation. A revision fixes all implemented choices and realized
outcome rows, then reports changes to the previous plan. The consistency
test uses 1e−8 times one plus the maximum previous absolute shift.

The [optimal perturbation](https://pubs.aeaweb.org/doi/10.1257/aer.20220581)
example has b = (1, 2) and R = (1, 1)′. Its objective is
2(u + 1.5)² + 0.5. The minimum is 0.5 at −1.5 and the floor −1
gives loss 1. A negative shift reverses lower and upper response
endpoints. The box [(0.5, 0.75), (1.5, 2)] therefore gives conditional
lower path (−1.25, −1) and upper path (0.25, 0.875). The unit basis
direction (1, 0) lies 0.5 outside the least-squares span in maximum norm.

In the structural control, x(t) = 0.5 E[x(t + 1)] + e(t) + u(t).
Announced shocks (0, 2) give baseline (1, 2). Imposing u = −x yields
the alternative equation 2x(t) = 0.5 E[x(t + 1)] + e(t). Backward
substitution gives the path (0.25, 1). Both the original-rule projection
and a fresh solve of the alternative structural equation must attain it.

For two equally likely forecasts (1, 2) and (3, 4), the common shift
is −2.5 and expected loss 2.5. The separate optima −1.5 and −3.5
each incur loss 0.5. The difference 2 measures the cost of choosing
before the forecast is revealed. When projecting a prescribed rule the
reported loss difference may have either sign because the criterion is
then equation error.

## Restricted loading estimates and model uncertainty

The [model-bank study](https://www.nber.org/papers/w32988) uses a finite
parameter prior per economy. Supply a stacked target covariance or
paired target draws for its ordinary sample covariance. The triangular
Christiano–Trabandt–Walentin taper multiplies each entry by the positive
part of one minus horizon distance divided by bandwidth. A declared ridge
then adds to each diagonal. Both the matrix and ridge are returned.
An indefinite raw covariance or singular regularized matrix is rejected.

The three empirical targets (0, 2), (1, 3), (2, 4) have unit sample
variance and covariance. Bandwidth two and ridge 0.25 give diagonal
1.25 and off-diagonal 0.5. Restricted GLS against the column (1, 1)′
fits loading 2. The solver whitens by the Cholesky factor and estimates
only the selected columns, holding excluded loadings at zero.

Parameter scores retain the full Gaussian normalizing constant.
Log-sum-exp integrates these likelihoods over normalized discrete prior
masses. Optional log evidence from a separate structural estimation
sample enters once per economy. Supply one available estimate such as
`EstimationFit.posterior.bridge`, `EstimationFit.posterior.geweke` or
`EstimationFit.laplace` as `BankModel.log_evidence`. Retain a consistent
estimator across the menu. Reusing the target sample here would
count the same information twice. A PCG stream samples the joint
quasi-posterior for replay. All reported moments use exact finite sums,
so changing the sampling seed leaves the policy unchanged.

The two economies with responses (1, 1)′ and (1, 2)′ agree at impact.
The impact target 2 with unit variance gives loading 2 and log evidence
−0.9189385332046727 for each. Equal priors therefore give probabilities
one half. The common shift is −8/7, loss 3/7 and between-model variance
of the second outcome 16/49. Within-model variance vanishes in this
example. Parameter and model variances refer to outcomes at the common
decision. Every support point also reports its own preferred shifts.

## Wold moments and history

Each posterior draw supplies a Wold impulse matrix and innovation
covariance. Project each innovation using the homogeneous policy
equations, then sum the transformed covariance contributions over
the supplied horizon without extrapolating beyond it. Pair innovation
and response uncertainty before averaging. This linear calculation
excludes binding inequalities. Signal sufficiency projects the required
policy movements onto the available signals after scaling by the
innovation covariance square root. The reported diagnostic is the
largest absolute residual across draws.

For impulse (1, 0.5)′ the responses (1, 1)′ and (1, 0)′ give alternative
impulses (0.25, −0.25)′ and (0, 0.5)′ respectively. Pairing their
innovation variances 4 and 2 gives equally weighted baseline variance
3.75 and alternative variance 0.5. A zero signal leaves maximum
unexplained movement 1.5. Convolution of the mean alternative impulse
with innovations (2, 1, 0) gives (0.25, 0.375, 0.125). A user may append
explicit conditional innovations to the history. Shocks before the
first supplied period are zero.
