# Threshold and smooth-transition regression controls

D088, D089 and the threshold and transition portion of E095 use `threshold`,
`threshold_test` and `smooth_transition`. The switching likelihood has its
own controls. Run `Rscript --vanilla tests/reference/regimes.R` from the econ
crate to reproduce the offline numbers with base R 4.6.1. The integration
tests in `tests/regimes.rs` contain the frozen inputs and reference values.
They run without R and do no fitting outside the production APIs.

## D088 — trimmed least squares and threshold inference

Both threshold entry points use the same search. The common estimation
window starts after all candidate delays and outcome lags. At each distinct
trigger the low group contains observations at the trigger. The next distinct
trigger begins a new cell. Trimming requires at least the ceiling of the
specified share and one residual degree of freedom in each equation.
The search skips rank-deficient splits, retaining the first minimum in
increasing delay and then cutoff order.

For the linearity tests let A map outcomes to the difference of the two
coefficient vectors. Form the covariance of this contrast from the row scores
A times the diagonal residual matrix. The LM version uses restricted linear
residuals and the Wald version uses split residuals. Each version uses HC0.
One common sequence of Gaussian multipliers drives all cells and both tests,
preserving cross-cell dependence. The statistic is the largest squared
whitened contrast over all eligible delays and cutoffs. Multiply the whitened
score matrix by each Gaussian path to obtain the simulated maxima. The
inclusive plus-one probability counts numerical ties against rejection.
This is a fixed-regressor multiplier approximation for conditionally
uncorrelated innovations, following the nuisance-parameter approach in
[Hansen (1996)](https://users.ssc.wisc.edu/~behansen/papers/ecnmt_96.html).
It requires a nonsingular robust covariance on every admissible cell.

The confidence set inverts the scaled criterion
`n (RSS(c) − RSS_min) / RSS_min / variance_ratio` on the selected delay.
[Hansen (2000)](https://users.ssc.wisc.edu/~behansen/papers/ecnmt_00.pdf)
gives the shrinking-effect asymptotic critical value
`−2 log(1 − sqrt(level))`. The ratio defaults to one under homoskedasticity.
With a supplied bandwidth, average squared residuals locally at the fitted
cutoff using Gaussian kernel weights times the squared fitted equation
difference. Divide this average by the full-sample fitted innovation
variance. Interpretation requires an identified threshold and local driver
support. The asymptotic result does not account for delay selection. Tied
and discrete triggers test search mechanics only.

- For the eight-row tied sample the selected contrast is −7. The four
  coefficients on either side of the response map have magnitude 1/4.
  Restricted and split residual sums of squares of 100 and 2 therefore give
  squared standardized contrasts of 7.84 and 392. The middle cell [2, 3)
  alone survives the 95% inversion. A second sample yields [2, 4) and [5, 7)
  at 60%, checking that a rejected interior cell stays excluded.
- The static exogenous control fits a single interaction model in R. The
  first three observations share the same predictor value, making the
  split at row three rank-deficient. The other six candidates survive,
  with the lowest RSS at row six.
- For the two-delay SETAR, R fits one stacked equation with intercept,
  lag one and both low-group interactions using QR. Crossproducts give the
  sandwich map in this parameterization. The R reference uses 100,000
  Gaussian paths with seed 449 and a bandwidth of 0.45. The LM and Wald
  maxima occur at different delays. Rust uses 4,999 paths with seed 31.
  The 0.04 absolute LM tolerance exceeds six combined Monte Carlo standard
  errors around 0.72483. The rare Wald tail, observed once in R, must be in
  [0.0002, 0.002], from the add-one floor through nine exceedances.
- Absolute tolerances run from 1e−12 for closed-form controls through
  1e−8 for the largest sandwich statistic. The latter accounts for solving
  crossproducts in the R reference with a narrow upper group. Timing, state
  labels, candidate counts, cell endpoints and membership are exact.

## D089 — smooth transitions

For the sample-standardized trigger z and locations c, the three weights
are logistic of `g (z − c)`, logistic of `g (z − c1)(z − c2)`, and
`1 − exp(−g (z − c)²)`. Equations receive weights one minus G and G.
The initial rectangular grid uses bin midpoints in log speed and location
over the observed range. A transformed BFGS search refines the best grid
node, enforcing ordered locations and speeds between 0.01 and 100.
Each evaluation solves for the two complete sets of AR coefficients.
The gradient differentiates the transition weights and the parameter
transforms. Least-squares orthogonality cancels the derivatives of the
fitted linear coefficients. This avoids amplifying small platform
differences by numerically differencing nearly identical residual norms.
The independent R worksheet refits by QR at each of four perturbations
per coordinate for all three families. The five-point derivative at step
0.0001 agrees with the other two step sizes within 3e−10. The gradient
test uses a 1e−9 absolute allowance for differencing and solve error.

The search is local and makes no global optimality guarantee. Interior
standard errors use the full mean-function Jacobian and residual degrees
of freedom including nonlinear parameters. They assume homoskedasticity
and are unavailable at boundaries or with deficient derivative rank.

The auxiliary regression adds interactions of every lag with successive
powers of the trigger through degree three. The intercept remains common.
LM3 uses the fractional reduction in RSS times sample size and the
asymptotic chi-square reference. The joint and nested F tests follow the
Taylor specification approach in
[Teräsvirta (1994)](https://doi.org/10.1080/01621459.1994.10476462).
Automatic selection chooses ESTR if the conditional quadratic probability
is strictly smallest, otherwise LSTR1. LSTR2 is an explicit family choice.
The tests condition on the supplied lag order and trigger.

- Base R generates rounded level paths with seeds 184–186 and a common
  deterministic external trigger. `nls` jointly estimates six or seven
  parameters using an analytic Jacobian from `deriv` with relative offset
  tolerance 1e−7. The R fits start at the population parameters. Nested
  `lm` and `anova` calls use raw trigger powers. The tests compare coefficients,
  location order, speed, Gauss-Newton standard errors, selected family,
  auxiliary probabilities and RSS. Absolute tolerances are 2e−6 for
  nonlinear parameters and their errors, 1e−10 for RSS and LM, and 1e−11
  for probability tails. These separate optimization error from linear
  algebra roundoff.
- A second self-exciting logistic path (seed 1312) conditions on lag one
  and triggers on lag two. R predicts recursively with `predict.nls`.
  Its 32 centered residuals give exact one-step empirical quantiles at
  2.5% and 97.5% via their extrema. Each extreme has mass at least 1/32,
  over seven binomial standard errors above 2.5% at 49,999 draws. The
  2e−6 level tolerance covers propagation of the fitted-parameter error.
  The SETAR path uses the R stacked-equation coefficients with a 1e−10
  absolute tolerance.

## Forecasts conditional on external paths

Forecasts condition on fitted parameters and all supplied future inputs.
The zero-innovation path is reported separately from simulated means
and central quantile bands. Simulations center and resample residuals
within each selected state for a threshold model and from the combined
sample for STAR. Future outcomes, lags and self-exciting triggers evolve
separately on each simulated path.

For an external trigger, supply exactly one finite `future_driver` value
per horizon in original driver units. Omit this field for self-excitation.
Supply `future_x` in forecast-date order with each date's predictors in
the original threshold regression's column order. Omit it or supply an empty
array without external predictors. STAR uses only autoregressive terms
in its equations. Both types hold the supplied future inputs fixed across
all simulations. The intervals exclude future input uncertainty.

- For the tied sample, R's indicator regression predicts 1.5, 8.5 and 1.5
  at triggers 2, 3 and 1. The first trigger equals the cutoff. Each state's
  empirical innovation distribution has equal mass at −0.5 and +0.5, so the
  95% endpoints at each date are the two levels in that state. A second
  static case uses `predict.lm` with three future trigger and predictor pairs.
  Both checks retain the linear-fit absolute tolerance of 1e−11 or tighter.
- The lag-two trigger control uses two observed predictors and one outcome
  lag. Independent low and high `lm` fits consume the same five future
  predictor rows as production. The second predicted level exceeds the
  cutoff, moving the fourth forecast to the high equation. The absolute
  tolerance of 1e−10 covers the recursive QR and SVD differences.
- The R joint nonlinear fits evaluate their mean equations recursively
  at triggers 0.5, −2 and 1.5 with the original sample scale and the
  previous prediction as the next lag. The LSTR1, LSTR2 and ESTR controls
  use the 2e−6 nonlinear prediction tolerance.

Seeds must be exactly representable JavaScript integers. Work and workspace
bounds are checked before simulation, search and fitting. Tests reject
missing, short, long, nonfinite and unexpected future input paths.
