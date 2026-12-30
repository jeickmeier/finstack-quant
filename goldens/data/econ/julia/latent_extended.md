# Stage 10 Julia comparisons

Run `mise run econ-julia-test --stage 10`. The
[extended study](latent_extended_check.jl) uses the [pinned public API](README.md#reproduction).
Run the [Quant BVAR comparison](latent_extended_check.py) separately with
`uv run --no-sync python goldens/data/econ/julia/latent_extended_check.py`
after `mise run python-build`. Independent base R worksheets and analytical
controls supply fixed targets. The study compares unmodified outputs, with
absolute tolerances in the units of each field. Discrete choices and seed
replay comparisons are exact.

| Case | Reference and limits |
| --- | --- |
| 10.1 · Filtering | [Riccati roots](../../../../finstack-quant/econ/tests/reference/linear_states.md) from [base R](../../../../finstack-quant/econ/tests/reference/linear_states.R). Compare prediction and filtering variances, the contemporaneous gain and the closed-loop root in [both scalar cases](../../../../finstack-quant/econ/tests/linear_states.rs). Allow 2e−11 for matrix factorization. The prediction gain differs from the contemporaneous gain when the shocks correlate. |
| 10.2 · Fractional memory | [Frequency-domain controls](../../../../finstack-quant/econ/tests/reference/fractional.R) and [shared sample](../../../../finstack-quant/econ/tests/fractional.rs). Julia GPH counts retained frequencies. Quant's upper bin stays at five with or without trimming. Bins 1–5 and 2–5 have different slopes and standard errors. Allow 2e−12 for FFT and regression roundoff. The untrimmed Whittle fit allows 1e−7 for bounded scalar minimization and 4e−7 for the normal tail, accounting for the inverse standard error. The Julia Whittle call has no trim argument. |
| 10.3 · Quarterly X-11 | Use the 24 levels in [seasonal.R](../../../../finstack-quant/econ/tests/reference/seasonal.R) and the seasonal random walk in [seasonal.rs](../../../../finstack-quant/econ/tests/seasonal.rs). The offline R control is `mean(diff(x, lag=4)^2)` on levels and logs. Allow 2e−12 for summation and log roundoff. Check the order, actual method, scale, outlier count and complete finite components. Julia estimates variance, while the fixed Quant example supplies it. Check both endpoints and the revision after appending four quarters against separate R controls below. |
| 10.4 · Threshold | [Tied-driver example](../../../../finstack-quant/econ/tests/regimes.rs). Both four-row groups contain two observations each at the group mean plus or minus 0.5. Check cutoff, counts, intercepts and residual sum of squares. Use the Rust tolerances of 1e−12 for means and 1e−11 for the residual sum. Bootstrap inference is outside this case. |
| 10.5 · Variance diagnostics | The [Engle–Ng regression](../../../../finstack-quant/econ/tests/reference/diagnostics.md) uses the [same twelve standardized shocks](../../../../finstack-quant/econ/tests/diagnostics.rs). Check three restrictions and the joint statistic over eleven aligned observations to 2e−12 for least-squares roundoff. |
| 10.6 · Stochastic volatility | The scalar Gaussian smoother matches the conditional moments in [posterior.md](../../../../finstack-quant/econ/tests/reference/posterior.md) to 1e−12. Julia rejects the five-row [Quant replay case](../../../../finstack-quant/econ/tests/posterior.rs). The [400 returns](../../../../finstack-quant/econ/tests/data/conditional_variance_returns.txt) exercise Gaussian, leverage and Student-t sampling. Require identical paths and parameter draws across two runs of each specification with seed 19. |
| 10.7 · Bayesian VAR | Use the [twelve bivariate observations](../../../../finstack-quant/econ/tests/bayesian_var.rs). Julia uses its diffuse prior. Require exact coefficient and covariance replay with seed 314 for direct and thinned Gibbs draws. A second study with 32,768 draws checks posterior means and stable predictions against independent R controls below. |
| 10.8 · Static factors | [Bai–Ng reference](../../../../finstack-quant/econ/tests/reference/factor_models.R) for the [paired impulse panel](../../../../finstack-quant/econ/tests/factor_models.rs). The dominant axis is the first coordinate. Check all three selected ranks, the unscaled projection, orthogonal residuals and per-column R². The 2e−12 allowance covers eigensolver roundoff. Julia considers ranks one and two here. Quant also considers rank zero. |

## 10.3 · Quarterly endpoints

The [Julia X-11 filter](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/timeseries/x13/x11.jl)
uses multiplicative adjustment for this positive series. Reversing the log
transform before decomposition leaves the same endpoints for both calls.
Quant uses additive filters on the requested scale. Figures are in original
units, rounded here only.

| Run | First adjusted | Last adjusted | First trend | Last trend |
| --- | ---: | ---: | ---: | ---: |
| Julia, levels or logs | 14.215058 | 24.282709 | 14.423432 | 24.095024 |
| Quant, levels | 14.443583 | 24.214045 | 14.578006 | 24.051994 |
| Quant, logs | 14.115148 | 24.177293 | 13.730382 | 23.736682 |

The 2026-12-30 [Census replay](../../../../finstack-quant/econ/tests/reference/x13.md) identified the separate
log-additive trend correction. The earlier geometric trend endpoints
were 14.308036 and 23.927791. The corrected level trend changes the
irregular by the reciprocal factor and leaves both adjusted endpoints
unchanged. The [R calculation](../../../../finstack-quant/econ/tests/reference/seasonal.md#log-additive-trend-in-levels)
records both definitions.

For the Julia controls, the offline base R worksheet repeated one year at
each end and used a centered 2×4 moving average. Each quarter's average
ratio to trend was normalized by the overall ratio mean. Two subsequent
passes used five-term Henderson weights (−21, 84, 160, 84, −21)/286.
Both trend filters extended the nearest full estimate to missing endpoints.
Within each quarter, replace ratios over 2.5 sample standard deviations
from the median with that median, then average over the available centered
three-year window and normalize each year's factors to mean one.
The adjusted twentieth observation moved from 22.241566 to 22.430872
after a year was appended. [Quant's R worksheet](../../../../finstack-quant/econ/tests/reference/seasonal.R) uses
longer extensions and 3×3 then 3×5 seasonal filters.

## 10.6 · Simulation and smoothing

At the observation date the prior and measurement variances both equal
one. With a zero prior mean and observation two the exact posterior is
Gaussian with mean one and variance one half. Julia predicts before the
first measurement, so initial variance 0.9 and transition noise 0.1 give
Quant's observation-date prior. The [Julia state-space API](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/timeseries/statespace/estimation.jl)
provides these analytic moments. Quant also checks its simulation smoother
against them. Julia's separate volatility tests establish seed replay only.

## 10.7 · Matching the Bayesian VAR prior

Julia's diffuse prior here is proper. In Quant, specify a zero-mean
normal inverse-Wishart prior with term covariance 100I, four degrees of
freedom and diagonal scale (2.3510204081632655, 3.0864942528735626).
The scale comes from separate AR(1) fits with intercepts, using the
sample variance of eleven residuals per series. Quant's named diffuse
prior has a different definition.

The offline R 4.6.1 control used `lm.fit` on eleven rows of lagged
observations X with an intercept and responses Y, augmented by 0.1I
and three zero response rows. Call the coefficient matrix B and the
prior scale plus augmented residual cross-product S. The unrestricted
posterior has 15 degrees of freedom and mean covariance S/12. Quant's
analytic moments agree to 2e−12. Quant's unrestricted direct and Gibbs
sample averages and Julia's direct averages agree within 0.025 for
coefficients and 0.075 for covariance entries. Both hosts use seed 314.
Gibbs runs discard 200 initial iterations and thin by three. The two
sampling allowances cover roughly seven or more independent-draw
standard errors for the largest entries given the reference moments.

The [Julia Gibbs update](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/multivariate/bvar/estimation.jl#L247-L270)
uses only unaugmented residuals in its conditional covariance scale and
keeps 15 degrees of freedom. A conjugate conditional would include the
coefficient penalty and three extra degrees of freedom. With
V = (X′X + 0.01I)⁻¹, the resulting stationary covariance mean is the
prior scale plus the residual cross-product at B on the original rows,
all divided by 12 − tr(X′X V). The implied diagonal is (2.749, 3.087),
compared with (2.062, 2.316) for the conjugate posterior. The Julia
Gibbs check measures this distinct transition with the same tolerances.

Only stable draws enter the shared forecast check. Julia's direct
forecast filters unstable draws internally. Quant requests
`stable_only=true` for both direct and Gibbs runs. The independent R
simulation used seed 1213, 300,000 draws from `rWishart` with 15 degrees
of freedom and scale S⁻¹, inverted each draw, and generated conditional
matrix-normal coefficients with row covariance V. For reproducibility,
generate two 300,000-by-3 standard normal matrices column by column
and right-multiply each by the upper Cholesky factor of V. Mix each
pair of rows with the lower Cholesky factor of the innovation covariance
and add B. The two-dimensional
Schur criterion retained 285,790 draws. Two predictive steps from (2, 2)
each included a fresh Gaussian innovation. Generate one vector of 300,000
standard normals per variable at each step before subsetting to stable
draws. Use default R quantiles. Compare the four marginal
means to 0.08 and the 10th and 90th percentiles to 0.14. These sampling
allowances cover Monte Carlo noise across generators. The largest
reference predictive standard deviation was 1.953, giving a mean
standard error near 0.011 for 31,000 independent draws. No cross-host
draw identity or posterior convergence claim follows from this check.

## 10.9 · The unpublished target

Use the [18-month archive](../../../../finstack-quant/econ/schemas/econ/1/vintage_bridge_spec.schema.json)
at days 500 and 520. The latter includes the month-12 orders revision and
both month-17 releases. Both matrices leave the last quarterly outcome
missing. The [Julia bridge](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/multivariate/nowcast/bridge.jl)
fills the target column too. At each cutoff the filled outcome is 12.
It therefore enters the last fitted row. The [Quant bridge](../../../../finstack-quant/econ/tests/reference/vintage_bridge.R)
fits on five published outcomes, uses lagged readings and leaves its
intercept unpenalized. The resulting last-quarter values differ in growth percentage points.

| Cutoff | Julia fitted median | Quant nowcast |
| --- | ---: | ---: |
| 500 | 12.152297 | 11.885856 |
| 520 | 12.202790 | 12.611131 |

The Julia-specific targets were prepared separately with base R 4.6.1.
Use quarterly average regressors with zero lags. For the early sample the
quarterly sums of orders are (7, 5, 0, 9, 1, 1) and of survey readings
(5, 0, −11, 6, −7, −5). Late sums are (7, 5, 0, 9, 1.5, 3) and
(5, 0, −11, 6, −7, −4). Divide each series by three. Use
`lm.fit` with an intercept, each indicator separately and both together.
Append 0.001 times the identity to each design and zeros to the responses
(15, 9, 13, 13, 12, 12) to include the 1e−6 penalty on every coefficient.
Take the median of the three fitted values in each quarter. Independent QR
and normal-equation solutions allow 2e−11 in growth percentage points.
The Julia script checks all six medians at each cutoff and preserves the
original missing entry separately from the filled value. The published
[forecast scores](../../../../finstack-quant/econ/tests/reference/2026-12-29-stage10.md#quarter-end-forecast-archive)
continue to use Quant's own information set.
