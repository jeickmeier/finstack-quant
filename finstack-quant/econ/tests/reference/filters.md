# Historical trend and cycle filters · 29 December 2026

Quant 0.11.0 development, stage 9.1. This record covers D033–D036
and the corresponding parts of E097, E098 and E100 in the
[frozen index](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv).
The [Rust estimators](../../src/filters.rs) require finite chronological
levels with consecutive integer labels. Omitted dates start at zero.
A period is one observation interval. No annualization, gap filling,
endpoint padding or prior detrending is implicit.

The [offline base R 4.6.1 worksheet](filters.R) generates independent
controls for the [integration tests](../filters.rs). Run
`Rscript --vanilla finstack-quant/econ/tests/reference/filters.R` from
the workspace root. The short example uses the synthetic levels
(1, 2, 3, 5, 8, 4, 2, 7). Tests check discrete dates, endpoint losses,
pass counts and stopping decisions exactly. Absolute tolerances below
are in each result's units. All component vectors are in level units.

## Projection and frequency windows

- **D035, Hamilton.** At target t regress the level on a constant and
  levels ending h periods earlier, newest first, as in
  [Hamilton's regression filter](https://public.econ.duke.edu/~boller/Econ.883/Hamilton_wp_17.pdf).
  With h = 2 and two predictors, the first three dates supply history
  only. Check slopes, intercept and residuals against R `lm` to 2e−12,
  allowing for the different scaling and regression factorization.
  Coefficients use all retained targets. Do not treat these fitted values
  as predictions available at the original forecast dates.
- **D033, Baxter–King.** The [symmetric window](https://www.statsmodels.org/stable/generated/statsmodels.tsa.filters.bk_filter.bkfilter.html)
  uses the short and long cycle lengths in periods. Check the analytic
  coefficients by integrating cos(jω)/π over the passband in R and
  removing the mean weight. At lengths 3 to 8 and half-width two,
  retain only dates 2 through 5. Compare five weights to 2e−14 and the
  four convolutions to 2e−13, allowing for trigonometric quadrature and
  the input scale. Symmetry and zero sum annul an affine series. The
  residual trend includes high-frequency variation outside the band.

## Permanent and transitory components

The [Beveridge–Nelson and unobserved-component comparison](https://www.uh.edu/~cmurray/courses/econ_7395/Morley%20Nelson%20and%20Zivot.pdf)
motivates two distinct conditioning exercises for D034.

- **Beveridge–Nelson.** Fit ARIMA(p,1,q) by conditional least squares
  on first differences. Presample shocks are zero and the constant is
  an equation intercept. The drift is that intercept divided by
  1 − Σφ. For each scored observation the trend adds the sum of future
  expected increments above drift to the level. Summing the ARMA
  recursion gives a finite expression. Each AR lag j contributes the
  last j centered increments times φⱼ, and each MA lag j contributes
  the last j innovations times θⱼ. Divide the sum by 1 − Σφ.
  Production uses this expression and the coefficients from the full
  sample. On the AR(1) case the independent reference iterates 100
  forecasts. The fitted absolute slope is below 0.17 so truncation
  is negligible relative to the 2e−12 tolerance. For a random walk the
  cycle vanishes. The MA(1) case compares a scalar search over (−1,1)
  with the production nonlinear least-squares fit. The coefficient
  tolerance of 1e−6 reflects the ARIMA score criterion. The 5e−6
  cycle allowance accounts for shock recursion and the level scale.
- **Correlated components.** Supply the first-date prior and fixed
  parameters of a random walk with drift and a stable AR(2) cycle.
  Observations are exact sums of the two components. Contemporaneous
  trend and cycle shocks can be correlated. Report both one-sided
  filtered means and full-history smoothed means, plus the joint
  log likelihood. R forms the entire observation covariance and
  conditions the state separately on each prefix and on the full
  sample. Check a negative correlation with a one-lag cycle and a
  positive correlation with unequal scales, nonzero drift and a random
  prior lag. A 2e−11 tolerance allows for the dense solve and determinant
  versus sequential square-root solves. Structural parameters are
  supplied, with no likelihood optimization or diffuse initialization.

## Boosted HP selection

D036 extends [the fixed-pass controls](hp.md). Write H = I − S for the
one-pass high-pass operator. The production algorithm reuses its banded
factor across residual passes and trace calculations. With m passes the
cycle is Hᵐy and the fitted trend has effective degrees of freedom
dₘ = tr(I − Hᵐ).

- **BIC.** Minimize ‖Hᵐy‖² / ‖Hy‖² + log(n) dₘ / tr(H), using
  [Phillips and Shi, equation 15](https://arxiv.org/pdf/1905.00175#page=15).
  Check every pass through the supplied limit and take the earliest
  minimum. Each diagonal contribution comes from a deterministic unit
  vector. Exact traces take O(mn²) work and O(n + m) storage. R instead
  multiplies dense matrices. At λ = 100 the 32-level example selects
  pass three of five. Compare the entire score and trace paths to
  2e−11, accounting for the conditioning of the dense smoother.
  An affine series has no reference cycle for the ratio.
- **ADF.** Check each cycle with the supplied deterministic terms and
  fixed number of lagged changes. Stop on the first MacKinnon
  asymptotic p-value below alpha. Return an explicit non-rejection
  if the cap binds. This is a tuning diagnostic with repeated tests.
  In the same 32-level case at λ = 1600, R `lm` with an intercept
  and zero lagged differences gives statistics −2.80489 and −2.95034
  at passes four and five. These bracket the
  [asymptotic 5% threshold](https://www.econ.queensu.ca/sites/econ.queensu.ca/files/wpaper/qed_wp_1227.pdf)
  near −2.86. Check all five statistics to 2e−10 for the larger
  penalty and repeated dense products. A four-pass cap must leave
  rejection false.

## Limits and reproduction

These controls cover the indicated variants only. The public
[Julia v2.1.0 reference](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
passed the [fixed HP, Hamilton and Baxter–King cases](../../../../goldens/data/econ/julia/series.md).
Matching automatic HP stopping, ARIMA conditioning and prior
initialization requires separate comparisons. Browser qualification
and separate stage 10 parameter-estimation comparisons remain open.

| File | SHA-256 |
| --- | --- |
| filters.R | `a4a0184bf0fbdcf9c06ef524397094d2e78e5317240b6e697b5da91989362083` |
| filters.rs (tests) | `c4d9bbec541a75ae30f0d57ff42a0cc7e32d72f70be1b843d145268074923be1` |

## Stage 10.2 ARIMA integration

Beveridge–Nelson uses the shared seasonal ARIMA fitter at ordinary
order (p,1,q) without regressors. The conditional references above still
apply. For exact likelihood the stationary growth state is filtered through
each date, including uncertainty about earlier shocks. The final worksheet
case uses a fixed MA(1) with coefficient +0.5 and unit shock variance.
Its next growth has covariance 0.5 with the last growth and zero with
all earlier rows. The entire future after that step has zero conditional
mean. Compare the cycle against independent dense Gaussian conditioning
to 2e−12, and the loading of 1.5 to 2e−14.
