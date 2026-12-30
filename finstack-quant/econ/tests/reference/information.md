# Structural information · stage 12.9

The [public Rust experiment](../../src/structural/information/solve.rs) covers
the [pinned attention workflows](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/structural)
D144–D148 and draws on E018, E023 and E038. The
[controls](../structural/information.rs) use independent analytical or
offline R values. The Julia index establishes scope. It supplies no targets.

## Gaussian tracking

The convention follows the [rational inattention literature](https://pubs.aeaweb.org/doi/10.1257/jel.20211524).
A decision minimizes the expected quadratic error plus the price times
mutual information in **nats**. A capacity is in **bits**. A price per bit
equals the price per nat times ln 2. For a prior P and effective loss W,
factor P = LL′ and diagonalize L′WL. If the mode has value d, its
posterior fraction is min(1, price/(2d)). Zero-value modes receive no
scarce information. The log-domain water level equates half the sum of
the negative base-two log fractions to capacity. An exact observation
reports no finite bit count for a nondegenerate state. Zero capacity
reports the right-hand entry price. An unattainable positive allocation or
a posterior outside numerical resolution raises an error.

For columns z of the rotated L and fractions s, posterior covariance is
the sum of s zz′. A learned mode contributes (1−s) zz′W/d to the consensus
gain G, and s(1−s) zz′ to the private part of the revision covariance.
The marginal cost of prior uncertainty is W minus the sum of
(1−s) Wzz′W/d. With a transition A and innovation covariance Q, the next
prior is Q + A posterior A′. Discounting the next marginal value by β and
pulling it back by A gives the continuation component of W. A dynamic
request takes the supplied date-one prior, sweeps forward over dated
innovation covariances and backward over marginal values and anchors the
terminal condition in the final regime. A fixed point must meet a scaled
maximum error below 1e−11 within 2,000 sweeps and the common work budget.

* Variance four and one bit give variance one, gain 0.75, private revision
  variance 0.75, total revision variance three and price two per nat.
  Conditional on an individual estimate of one, the true state's conditional
  mean and variance are both one. The test passes the returned system directly
  to the production Kalman filter.
* A symmetric two-state prior with diagonal 2.5 and off-diagonal 1.5 has
  eigenvalues four and one. At two bits the retained fractions are one
  eighth and one half. Both posterior eigenvalues equal one half.
* With transition 0.5, discount 0.8, capacities (1,0,1) and innovation
  variances (4,1,4), the stationary terminal marginal value solves
  z = (1 + 0.2z)/4. Back-substitution gives initial value
  0.3026315789473684. The second and third posterior variances are 1.25
  and 1.078125. The missing middle update affects the first date.

## Strategic and household responses

Each strategic block tracks one scalar target, a direct state exposure plus
a linear combination of consensus actions. Its weighted target variance
determines its single useful channel. Separate experiments share one price
or total information budget. Two equally weighted blocks facing a common
unit-variance fundamental, direct exposure one and cross-loading 0.5 each
receive one of two bits. Each equilibrium response solves
r = 0.75(1 + 0.5r), hence 1.2. Unit self-feedback under full information
has no finite solution in the positive-intercept control.

Households take dated full-information Jacobians in the units of their
decision and announcement variables. The Gaussian benefit is curvature
times prior variance times squared marginal exposure. At each refresh
date the change in cumulative news weight multiplies the remaining
response by date. Realizations are fully known on their target date.
At unit persistence an initial response of two to tomorrow's news falls
to 1.5 at gain 0.75. Finite choices use the [existing discrete solver](../../src/panel_choice/attention.rs)
with its own constraint in nats. Equal priors, a matching bonus ln 3 and
price one imply conditional choice probability 0.75. This is a local
sequence response conditional on the supplied household derivatives.

The [household control](household.md) supplies an independent transfer
experiment. The date-one transfer produces a date-zero response of
0.219253762867577 under full news and 0.16444032215068274 at one bit.
At date one the early-informed share contributes its full-information
response of 0.238214481707022 with weight 0.75. The remaining weight
falls on the surprise response of 0.296488137241369, giving
0.25278289559060874 in total. Both controls inherit the household
finite-difference tolerance of 2e−8.

## Forecast revisions

For consensus prior error covariance S, the closed-loop transition is
A(I−G), driven by Q. The regression of the target's error on its revision
uses the projected covariance (I−G) S G′ and variance G S G′. Zero
revision variance gives no slope. A scalar gain of three quarters gives
slope one third at any nonzero target loading.

An independent simulation in R 4.6.1 gives 0.33126022669257904, with
standard error 0.003108207824790681. The 0.015 absolute simulation check
allows approximately five standard errors. The separate population check
uses the same 1e−9 absolute tolerance as the other deterministic controls.
Reproduce the simulation offline with the default Mersenne Twister.

```r
set.seed(12092026)
x <- as.numeric(filter(rnorm(500000, sd=2), .6, method="recursive"))
a <- as.numeric(filter(.75*x, .15, method="recursive"))
t <- 200:499999
summary(lm(I(x[t+1] - .6*a[t]) ~ I(.6*a[t] - .36*a[t-1])))
```

The sample method delegates to the production intercept regression with
Bartlett HAC and no finite-sample rescaling. The eight-row control has
intercept 0.375, slope 0.8125 and slope variance 0.045257568359375.
The following independent worksheet uses a direct dense sandwich.

```r
x <- c(2,1,-2,0,1,-1,1,-2)
y <- c(3,1,0,-2,1,-1,2,-1)
fit <- lm(y ~ x)
scores <- qr.solve(model.matrix(fit), diag(8)) * rep(resid(fit), each=2)
weights <- pmax(1 - abs(outer(1:8, 1:8, "-"))/2, 0)
scores %*% matrix(weights, 8, 8) %*% t(scores)
```

## Sticky and dispersed signals

In the sticky equation current output equals a lagged outcome, an
expected lead, cohort nowcasts and a contemporaneous innovation, each
with its specified matrix coefficient. A cohort with refresh probability
p knows a lag-k shock with weight 1−(1−p)^(k+1). The Meyer-Gohde recursion
solves a stable limiting lag map, eliminates expected leads backward and
propagates impacts forward. The check below solves all 100 equations
jointly with a zero terminal response. Its first six values provide
controls for a 40-coefficient recursion with a stable terminal map.
Both the tail's forward lag map and its backward lead-propagation map
must be stable. This rejects indeterminate cases even if their starting
iterate happens to be a fixed point.

```r
H <- 100
k <- 1:H
op <- diag(1 - .25*(1 - .5^k))
op[cbind(k[-H], k[-1])] <- -.2
op[cbind(k[-1], k[-H])] <- -.25
solve(op, diag(H))[1:6, 1]
```

The dispersed experiment observes an autoregressive Gaussian state plus
white common and private errors over the requested signal history. Stack
signals newest first. The best response projects the fundamental term
and the prevailing consensus on that history. The denominator includes
private noise. The cross-covariance with consensus excludes private noise.
Only the fundamental and common noise appear in the aggregate moving
average. For a white state of variance four and consensus weight one half,
an error-free observation gives response one. Common noise of variance
four gives response one half and consensus variance two. The same amount
of purely private noise gives response one third and consensus variance
four ninths. This is a finite-history projection with a separate
fixed-point residual. After factoring the individual signal covariance
as LL′, the greatest eigenvalue of L⁻¹ Cov(shared history) L⁻ᵀ scales
the feedback matrix in a stability check for the consensus map.

With persistence 0.5, process variance three and common variance four,
the two dated public observations have variances eight and covariance
two. The projection on these signals solves
`solve(matrix(c(8,2,2,8),2,2),c(4,2))` in R. The coefficients are
7/15 and 2/15. At lag one the state response is 11/30 and the
common-noise response is 2/15. The next omitted state response is 11/60.

Each returned state system represents the reported finite coefficients,
including their impact. The truncation diagnostic reports a boundary
response relative to path scale and, where relevant, unresolved cohort
mass or a propagated last signal weight. A value over 1e−8 sets
`truncated`. This warning is a boundary diagnostic. It does not bound all omitted terms. Increase the requested horizon for a sensitivity
check. No implicit truncation or order reduction takes place.

The Whittle likelihood demeans each observed series, removes DC and
sums over both frequency signs with a single Nyquist term for even
sample sizes. The innovation transfer covariance uses no 2π divisor.
For white variance four and data (−2,0,2,0), the three retained
ordinates give −0.5 times [3 ln(8π) + 2], or −5.836257141293855.
Singular spectra fail.

## Estimation and limits

The `estimate` method selects among supplied state systems by the same
[Gaussian state likelihood](../../src/linear_states/inference.rs) used in
structural estimation. Request candidates in comparable measurement
units, same observable order and zero forecast horizon. Missing cells
are masked. Ties select the earliest candidate. For four observed
values (−2,0,2,0) and one completely absent date, R's
`sum(dnorm(c(-2,0,2,0), sd=sqrt(v), log=TRUE))` gives −7.675754132818692
and −7.448342855058472 for variances one and four. This is a finite-grid
comparison with fixed initial moments and no regularization.

Gaussian eigensystems, expanded state matrices, joint history projections,
frequency transforms and candidate grids use the common workspace and
element-step limits. The moving-average representation stores dense
shift-register matrices and dispersed projection factors a dense history
covariance. The 1e−9 deterministic bound allows for matrix factorizations,
stationary solves, the declared fixed-point criterion and different
terminal treatments in the independent sticky control. An oversized
horizon, indefinite covariance or unresolved equilibrium must fail.

## Independent Julia check

The following eight assertions passed under Julia 1.13.5 with the
[pinned project](../../../../goldens/data/econ/julia/README.md#reproduction) and MacroEconometricModels
2.1.0. The independent scalar solutions above fix the targets for both
implementations. The one-period case has zero transition, so the positive
discount required by this reference has no effect. The gain on a normalized
Julia signal may have different units from the response to a state error.

```julia
using Test
import MacroEconometricModels as M
@assert VERSION == v"1.13.5" && pkgversion(M)==v"2.1.0"
@testset "Information" begin
    scalar = M.RationalInattentionProblem([0.0;;],[2.0;;],[1.0;;]; beta=0.9,capacity=1.0, units=:bits)
    fit=M.solve_ri_kalman(scalar)
    @test fit.converged
    @test only(fit.Sigma_post) ≈ 1. atol=1e-9 rtol=0
    @test fit.omega ≈ 2. atol=1e-9 rtol=0
    @test fit.signal_rank == 1
    stationary=M.RationalInattentionProblem([0.5;;],[2.0;;],[1.0;;]; beta=0.8,capacity=1.0, units=:bits)
    terminal=M.solve_ri_kalman(stationary)
    @test terminal.converged
    @test only(terminal.Sigma_post) ≈ 1.0666666666666667 atol=1e-9 rtol=0
    tracking = M.RationalInattentionProblem([0.6;;],[2.0;;],[1.0;;]; beta=0.9,capacity=1.0, units=:bits)
    sol=M.solve_ri_kalman(tracking)
    @test M.implied_cg_slope(sol; horizon=1) ≈ 0.3333333333333333 atol=1e-9 rtol=0
    J = M.rational_inattention_jacobian([1.0 2; 0 1],0.75; mode=:gain, rho_news=1.0)
    @test J[1,2] ≈ 1.5 atol=1e-9 rtol=0
end
```
