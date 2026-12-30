# Structural wealth distribution and capital law checks

[Integration cases](../structural/distribution.rs) for Stage 12.7, D139.
The [pinned distribution guide](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/structural/parametric_density_dynamics.md)
defines the reference conventions. All numerical controls here use
independent calibrations. The household studies use one liquid asset,
one population, a fixed grid and an exogenous income Markov chain.

## Continuous density

The [Winberry](https://doi.org/10.3982/QE740) density matches the mean
and up to five further centered moments. Powers are standardized by the
target standard deviation. The log partition is computed for centered
features, so changing to raw powers changes the reported normalizer.

R 4.6.1 adaptive integration of the standard normal kernel over [−2, 2]
gave integral 2.3925760266452163 and normalized second moment
0.7737413035499233. Symmetry fixes both odd moments at zero.
The quadratic multiplier is −0.38687065177496166. For variance v,
the centered exponent is −v/2 × (x²/v − 1), or −x²/2 **plus** v/2.
The initial worksheet subtracted v/2 in error. Direct integration of the
centered kernel gives 3.5227476682719989 with estimated absolute error
below 3.9e−14. Its log is 1.2592412726872442, also obtained using the
normal CDF. Both independent evaluations are reproducible in R.

```r
v <- 0.7737413035499233
log(integrate(function(x) exp(-v/2 * ((x/sqrt(v))^2 - 1)),
              -2, 2, rel.tol = 1e-13)$value)
log(sqrt(2*pi) * (pnorm(2) - pnorm(-2))) + v/2
```

The integration test allows
1e−10 in moments, multipliers and log integral. A variance exceeding the
bounded support's feasible maximum is rejected before Newton iteration.

## Distribution responses

[Reiter projection](https://doi.org/10.1016/j.jedc.2008.08.010) removes
the total-mass direction before taking left singular vectors of the Young
transition. The policy equations use next-period consumption and the
current and future aggregate capital implied by projected masses. The
structural policy solver determines the response to a surprise transfer.
Responses are signed first-order changes from the stationary histogram.

For discount factor 0.1 and unit income in both states, the households
on the two-point grid [0, 1] always choose zero savings. The stationary
income shares are 0.1 and 0.9. After centering, the only nonzero rows of
the propagation matrix are [0.4, 0.4, −0.4, −0.4] and its negative.
The unique singular value is 1.131370849898476. The asset response is
zero. Asking for two modes fails.

A second study uses all nine independent modes of a ten-cell histogram.
An independent NumPy 2.5.5 calculation solved each Euler equation by
44 bisections on feasible asset choices, assembled the full transition
matrix, and solved for the normalized invariant vector by dense linear
algebra. Differencing the transition at transfer ±1e−5 and applying a
0.01 impulse gave asset changes 0.007391196623338472 on impact and
0.004704051600736484 two dates later. The tolerance is 1e−8 to cover
central differencing and stationary iteration errors.

The two conditional wealth means were 0.7009991058695206 and
1.0251203873177717. An independent 160-node Legendre rule on the full
interval gave impact changes in the two pairs of conditional density
multipliers of (0.02900744695316, −0.0028663615684) and
(0.0375696124635, −0.0095652235377). The test uses 1e−7 for these
changes because the inverse feature covariance amplifies moment errors.
The coefficients use the stationary standardized basis throughout. The
density responses compress the lifted histogram. They do not impose
an independent density-based equilibrium closure.

## Capital forecast

The [Krusell–Smith](https://doi.org/10.1086/250034) regression uses an
intercept, log capital and the current log productivity deviation.
Households interpolate continuation consumption in aggregate capital,
then integrate gross returns times marginal utility over the aggregate
regime distribution. Regime paths are explicit. There is no simulation
noise in cross-sectional transitions. A forecast leaving the grid fails.

The independent NumPy calculation used the same dense Euler bisection
and invariant-vector solve, solved the stationary capital residual by
bisection, then fitted each perceived-law update by least squares. Starting
capital was 0.7103907797214234. The first four training dates are excluded.
The 13th half-damped iteration reached coefficient residual 8.68e−6
against the requested 1e−5. The coefficients were −0.10168147307193606,
0.7002674929900685 and 0.717667687706657. On the six held-out dates the
final simulated and forecast capital levels were 0.70624481 and 0.70625973.
The maximum absolute log discrepancy times 100 was 0.00242855.
Tolerances of 2e−6 on coefficients, 2e−7 on levels and 2e−5 on the
percentage discrepancy allow for the separate policy and capital solves.

The [Den Haan](https://doi.org/10.1016/j.jedc.2008.12.009) audit also
has a standalone drift check. Initial capital is two and the perceived
law preserves it. Actual levels four and two imply absolute log errors
in percent of 69.31471805599453 and zero. An audit that resets the
forecast to the first realized level fails the second date.
