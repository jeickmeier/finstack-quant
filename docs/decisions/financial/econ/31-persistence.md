# ECON-031 · Unit roots, increment scaling and half-life

**Decision status** — Draft, acceptance pending.

**Implementation** — [Dickey–Fuller](../../../../finstack-quant/econ/src/series/adf.rs)
and [scaling and decay](../../../../finstack-quant/econ/src/series/reversion.rs).

## Unit-root null

For N complete, equally spaced levels and p lagged differences, use the
last N − p − 1 observations to regress Δy(t) on y(t−1), the p preceding
changes and the declared deterministic terms. The statistic is the
lagged-level coefficient divided by its classical OLS standard error.
Use zero lags for ordinary Dickey–Fuller. Select enough lags to account
for autocorrelation in the residuals.

| Regression | Deterministic terms | Stationary alternative |
| --- | --- | --- |
| `none` | None | Zero mean |
| `constant` | Intercept | Unknown fixed mean |
| `trend` | Intercept and linear time | Deviations about a linear trend |

Use [MacKinnon's univariate tau distributions](../../../REFERENCES.md#econ-adf).
The approximate p-value uses the left tail of the asymptotic distribution,
with probabilities zero or one beyond the fitted monotone range.
The 1%, 5% and 10% cutoffs use the 2010 response surfaces in inverse
powers of the regression sample size. Reject when the statistic is below
the critical value. Near a threshold prefer the sample-adjusted cutoffs.
Fewer than 20 usable rows extrapolate below the simulation grid.

The regression needs positive residual degrees of freedom, full column
rank and resolved residual variation. A failure to reject a unit root is
inconclusive. Residuals from a fitted cointegrating regression need a
different reference distribution.

## Scaling and speed

The [variance method](../../../REFERENCES.md#econ-hurst) calculates the
population standard deviation of all N − h overlapping differences at
each integer lag h from 1 to the supplied maximum. The slope of log
standard deviation on log h with a free intercept estimates H. Each lag
gets equal weight and must have at least two differences and positive
dispersion. Under fractional Brownian scaling, H below one half suggests
antipersistent increments. A short lag range, trends and measurement
noise can distort the estimate. Retain the unclipped slope and each lag's
standard deviation for inspection.

Fit y(t) = a + φy(t−1) + u(t) separately by ordinary least squares.
The [AR(1) shock magnitude](../../../REFERENCES.md#econ-mean-reversion)
after h periods is proportional to |φ|^h. For 0 < |φ| < 1, report
equilibrium a/(1 − φ) and interpolated half-life −log(2)/log(|φ|).
Both φ = 0.5 and φ = −0.5 halve the magnitude in one period. Negative
persistence alternates the sign. At zero persistence the half-life is
zero. At |φ| ≥ 1 both equilibrium and half-life are absent. A constant
lagged predictor prevents identification. A fitted stable coefficient
alone cannot establish stationarity, especially close to a unit root.

## Evidence

The [ADF comparisons](../../../../finstack-quant/econ/tests/series/adf.rs)
exercise all three regressions against statsmodels 0.15.0 with fixed
orders and 1e−12 absolute tolerance. The [persistence checks](../../../../finstack-quant/econ/tests/series/reversion.rs)
compare with NumPy dispersion slopes, rational OLS coefficients, stable
and explosive paths, and exact unit roots at 1e−13 scaled tolerance.
