# Structural matching and DSGE-VAR controls

The [Rust tests](../structural/matching.rs) use hand calculations and base
R 4.6.1 controls prepared on 30 December 2026. The only inputs to the
empirical response case come from the standard Quant VAR fit. No expected
number depends on a Quant calculation. Absolute tolerances are 1e−11 for
direct matrix and probability controls, 1e−8 for scalar numerical estimates
and 1e−7 for nonlinear estimates and numerical sensitivities.

## Response and moment targets

For x(t) = ρ x(t−1) + σ e(t) with unit innovations, ρ = 0.8 and σ = 0.3,
the first three responses are 0.3, 0.24 and 0.192. The population variance
is 0.25 and lag-one covariance 0.2. Starting at ρ = 0.5, the first-lag
response identifies persistence with derivative 0.3. With a weight of one
the single singular value also equals 0.3 in the original units. Matching both impact
and lag-one covariance identifies both coefficients. Two additive shock
loadings are separately unidentified even with two different shock sizes.

In the recursive empirical example, the no-intercept regression of
[1, 0, 1] on [2, 1, 0] has slope 2/5 and residuals [0.2, −0.4, 1].
Dividing the residual sum of squares by three gives 0.4. Thus the first
two recursive responses are 0.6324555320336759 and 0.2529822128134704.
These are the two targets transferred from the actual VAR operation.

In the overidentified experiment, the first-lag responses to one and two
innovations have targets [0.24, 0.45]. With weight rows [2, 1] and [1, 3],
the scalar normal equation is 18 z = 4.11 for z = 0.3 ρ. The minimum
loss is 0.00025. Using only diagonal weights would change the optimizer.

For the simulated moments, every trial uses the same five innovations
[0, 1, −0.5, −1, 0.5]. At persistence 0.5 and scale 0.3, dropping the
first observation leaves [0.3, 0, −0.3, 0]. The mean square is 0.045.
The two pairs at lag two give covariance −0.0225 after centering each
side on the overlap. Its derivative with respect to scale is −0.15.

## Population prior and evidence

The implementation uses [Del Negro and Schorfheide (2004)](https://doi.org/10.1111/j.1468-2354.2004.00139.x).
The [Philadelphia Fed exposition, equations 63–64](https://www.philadelphiafed.org/-/media/FRBP/Assets/working-papers/2006/wp06-5.pdf)
describes the structural impact rotation. We condition on the initial
lags and interpret all observations as deviations from steady state.
A finite strength λ represents λT population observations for T usable
dates. Exact restrictions use Gaussian prediction with fixed population
coefficients and covariance. A discrete prior puts explicit mass on
each joint calibration and strength. We average conditional mean
coefficients and plug-in responses across points. The responses omit
within-point parameter uncertainty.

For an independent evidence calculation in R, evaluate the predictive
density before updating each observation. Start at population regression B,
predictor precision P = λT E[xxᵀ], innovation scale S = λT Σ and degrees
of freedom ν = λT − m for m predictors. For observation y with column x
and k outcomes, set u = y − Bᵀx, g = P⁻¹x, a = 1 + xᵀg and d = ν − k + 1.
Accumulate a multivariate Student log density with d degrees of freedom,
residual u and scale V = a S / d. The scalar check uses base R `dt`
after division by the predictive standard scale and subtracts the log
scale. The bivariate check uses `lgamma`, `det`, `solve` and `log1p`
for the multivariate t density. Update B by adding g uᵀ / a, P by adding
x xᵀ and S by adding u uᵀ / a. Advance ν by one. These updates avoid the
stacked QR and difference of log normalizers used by production.

With σ = 0.3 and observations [0, 0.3, 0.24, 0.192, 0.1536], use one
lag and no constant. The first two points alone give log marginal density
0.4480003332747201. Including all three gives 0.28800886153244465.

| ρ | λ | Prior mass | Conditional log density | Three-point probability |
| --- | --- | --- | --- | --- |
| 0.8 | 1 | 1 | 0.2099509579556802 | 0.23122771733636352 |
| 0.8 | exact | 1 | 0.6401370844850535 | 0.35552271417930403 |
| 0.5 | 1.125 | 2 | 0.09745245561079852 | 0.41324956848433236 |

For identical calibrations each point has the same likelihood, so prior
masses 1 and 3 must give posterior probabilities 0.25 and 0.75. The
large-innovation control verifies that likelihood centering preserves
those odds even when adding a log mass directly to the log likelihood
would lose the difference to floating-point rounding.

Adding an unobserved series equal to the unit innovation leaves the
marginal law of x unchanged. Its joint innovation covariance has rank
one. The subset control uses a loading of 0.30000000000000004 to exercise
rounding at this boundary. Output, evidence and covariance use the same
1e−11 absolute tolerance as the scalar case.

## Cross-series rotation

Take x(t) = 0.5 y(t−1) + 0.6 u(t) + 0.8 v(t) and
y(t) = −0.8 u(t) + 0.6 v(t). The innovation rows are orthonormal.
Contemporaneous covariance is diagonal with entries 1.25 and 1. The only
nonzero lag-one covariance is 0.5 from past y to current x. All later
blocks vanish. With two lags and an intercept, the restricted VAR recovers
this law. Five bivariate zero observations have log density −9.189385332046728.

The finite-strength example takes one lag, a constant, λ = 1, and rows
[0, 0], [1, 0], [0, −1], [0.5, 2], [−0.5, 1], [1, −0.5], [−1, −1].
The sequential R calculation starts with P = diag(6, 7.5, 6), S = 6 I
and ν = 3. It gives log density −20.616006786177316 and posterior mean
covariance with diagonal [1.645745813967346, 2.174079743177214] and
cross term 0.11944903765939695. Multiplying the lower Cholesky factor by
the declared orthogonal impact rows gives the responses checked at impact.
The posterior slope matrix propagates them one step. Repeating the same
impact row for both variables destroys identification and must fail.
