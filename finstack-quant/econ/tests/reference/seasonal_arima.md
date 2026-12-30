# Seasonal ARIMA numerical controls · 2026-12-29

Stage 10.2 D084, D085 and the short-memory part of E085. The
[pinned Julia inventory](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
sets the scope. Independent references use [R stats arima](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/arima.html)
and [statsmodels SARIMAX](https://www.statsmodels.org/stable/generated/statsmodels.tsa.statespace.sarimax.SARIMAX.html).
The [production tests](../seasonal_arima.rs) contain the synthetic inputs and
fixed targets. No reference library runs inside those tests.

## Model and sample

`sarima` accepts an explicit list of multiplicative seasonal orders. The
ordinary equation is the special case without seasonal terms. Subtract
level regressors before differencing. Let w denote the result after d
ordinary and D seasonal differences. The fitted equation is

```text
(1 − φ(B)) (1 − Φ(B^s)) (w − μ) = (1 + θ(B)) (1 + Θ(B^s)) ε .
```

Here s counts observations per season. The additive equation intercept
is μ times the product of the two AR factors evaluated at one. With one
difference the drift convention reports μ per difference interval. The
constant-free convention sets μ to zero. Regression coefficients always
apply to levels. Supply all future regressors, holding them fixed for
prediction. Missing dates or values require resolution before the call.

- Conditional sum of squares (CSS) conditions on the largest expanded AR
  lag across all candidates. Earlier shocks are zero. Ordinary AR without
  regressors uses closed-form least squares. Nonlinear shapes use BFGS.
- Exact likelihood conditions only on the d + sD initial levels. The
  stationary companion covariance solves the discrete Lyapunov equation
  through the shared 10.1 solver. One scalar observation per period
  permits a covariance update by conditioning the first coordinate and
  shifting the remaining block. The same gains whiten the observations,
  regressors and mean column. Least squares profiles the linear terms and
  the innovation variance uses the maximum likelihood divisor.
- CSS followed by exact likelihood uses the conditional solution to start
  the stationary likelihood optimizer. Unconstrained coordinates map to
  partial autocorrelations by tanh. A Levinson recursion supplies stationary
  AR coefficients, with signs reversed for MA. Factors must pass separate
  inverse-root checks including conversion to per-observation units.
  The solver seeks local optima. MA fits try three deterministic starts
  except when an explicit CSS start is used for the exact phase.
- Grid search visits all orders. Stepwise search starts at the first
  successful candidate and examines unit changes to one degree at a time.
  It stops at a local minimum. All candidates share d and D. Ties prefer
  the earliest listed order. Each visited order retains its score or
  rejection reason. A failed search reports the first five failures.
  Gaussian criteria count every dynamic and linear coefficient plus scale.
  At a supplied fixed point they give the score at that parameter vector.
  At least two scored rows are required and AICc requires n greater than
  k + 1. The nonlinear budget permits at most 32 dynamic coefficients.
- Forecasts invert the combined differencing polynomial recursively. The
  level response to the uncertain first forecast state uses its filtered
  predictive covariance. Later independent shocks add squared level
  responses with the full AR, MA and differencing operators. Gaussian
  intervals omit parameter uncertainty. Regression slope covariance holds
  ARMA parameters fixed. For d=1 and D=0, summing expected future growth
  net of drift gives the Beveridge–Nelson adjustment to the regression
  residual. The state sum divided by the expanded AR factor at one
  evaluates the infinite series directly.

## Automatic differencing

If `differencing` is absent, d and D are fixed. If supplied, the orders
share a maximum d between zero and two and a maximum D of zero or one.
At least one maximum must be positive. Fixed parameter evaluation requires
fixed differences. The preliminary series is y or, with regressors, the
residual from a level regression on those columns and a constant. This
regression requires full column rank. The final SARIMA re-estimates all
slopes after selecting the operator.

1. With D allowed, call the [HEGY unit-root test](roots.md) for periods
   2 through 12 with an intercept, no seasonal dummies and no augmentation
   lags. Test the joint null of all nonzero-frequency roots using
   `f_seasonal`. A simulated p-value above 5% selects one seasonal difference.
   The supplied seed and Gaussian replication count control calibration.
   At least 19 draws are needed for a 5% rejection to be attainable.
2. On the resulting series, apply the constant-only
   [KPSS](https://doi.org/10.1016/0304-4076(92)90104-Y) test at the
   requested Bartlett bandwidth. A statistic above 0.463 selects an
   ordinary difference. Stop at the first non-rejection or at the d cap.
3. Apply the same selected differences to every ARMA candidate. The
   returned seasonal test and ordered KPSS results preserve the decision
   trail. A drift request still requires exactly one selected difference.

These decisions are pretests, with no multiplicity adjustment. The joint
HEGY null can miss isolated seasonal roots. No augmentation assumes
uncorrelated innovations under the calibration null. Non-rejection alone
does not establish the presence of a root. Use fixed orders when a known
process requires another deterministic or lag specification.

## Independent references

For AR(1) with coefficient 0.5, last value 4 and shock variance 2 the next
two means are 2 and 1. The first shock also enters the second step at half
weight, giving variances 2 and 2.5. The stationary initial variance is 8/3.
With two ordinary differences and no dynamic coefficients, the levels
1, 4, 9, 16 have final slope 7. Continuing at that slope gives 23, 30,
37. The first three shock weights are 1, 2, 3. At variance 2 the level
variances are 2, 10, 28. A separate intercept-only sample shifts 1, 2, 3,
4 by a trillion. This leaves the ML variance 1.25 and first error −1.5.

[Statsmodels control](seasonal_arima.py) used version 0.15.0 with the
convergence shortcut disabled. Twenty observed levels, a slope of 0.6 and
a quarterly (1,1,1) × (1,1,1) model use AR coefficients 0.45 and 0.4,
MA coefficients −0.3 and 0.25 and variance 1.8. Exact diffuse filtering
in levels gives five diffuse rows. The remaining log likelihood
−112.10849811836752 agrees with the directly differenced likelihood
−112.10849811836758. Compare the eight restored forecasts with the diffuse
level model. The first mean and variance are 0.3064758479942635 and
1.8001448027822244. The eighth are −22.949710977013527 and 82.27051548594599.
Allow 1e−10 absolute error for the independent matrix implementations.
For the short MA(1) series 3, 2, 1, 4 with coefficient 0.7 and shock
variance 2, the rank-one state disturbance has perfectly correlated
entries. Core's covariance conversion keeps the stored marginals and
off-diagonal within the Cauchy–Schwarz bound. Statsmodels gives next
mean 2.4287789766186307 and variance 2.0296500149331087. At the second
horizon the mean returns to zero and the variance to 2.98. The small
state comparison allows 1e−12 absolute error.

[R control](seasonal_arima.R) used R 4.6.1, seed 16039, 84 observations
rounded to three decimals and quarterly (1,0,1) × (1,0,1) dynamics with
a mean. R reports the unconditional mean under the label intercept. CSS
scores only the last 79 innovations. The script sums the Gaussian log
densities on those rows to align the sample with the Rust objective.

| Fit | Ordinary AR | Ordinary MA | Seasonal AR | Seasonal MA | Mean | Variance | Log likelihood |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| CSS | 0.61852611 | 0.34653757 | 0.49737855 | 0.39807185 | 1.37882196 | 1.20370820 | −119.41971911 |
| Exact | 0.63006603 | 0.33668929 | 0.41455571 | 0.48012612 | 1.83141012 | 1.14365250 | −127.09013630 |
| CSS then exact | 0.63006603 | 0.33668930 | 0.41455570 | 0.48012614 | 1.83141009 | 1.14365250 | −127.09013630 |

Allow 3e−6 absolute error in nonlinear estimates and predictions for
different parametrizations and optimizer stopping rules. The scalar
likelihood tolerance is 1e−8, and 1e−9 for the minimized CSS variance.
Ordinary AR orders zero through four use 16 common responses. R linear
models select order one with AIC 68.27374256, AICc 70.27374256, BIC
70.59150872 and HQ 68.39243120. Regression in differences gives drift
0.17027559, slope −0.23523622 and conditional slope variance 0.03179541.
These linear controls use absolute tolerances of 1e−10 or tighter.

The independent R differencing controls use sequential centered partial
sums and Bartlett lag-one products. The 20-level example gives KPSS
1.04702186 followed by 0.04629577, selecting d=1. Its cumulative levels
give 1.05714821 followed by 0.98709760, selecting d=2. Removing a linear
regressor in the original example gives 0.08341482 and keeps d=0.
Quarterly HEGY is independently evaluated by comparing a regression on
the four raw lags with a regression on their mean. For 64 observations,
4,999 independent Gaussian seasonal walks with R seed 8047 give a 95%
critical point of 2.67055851. The seasonal sample gives F=0.54000239 and
post-seasonal KPSS 0.24658687. The stationary control gives F=10.76189008
and KPSS 0.08863418. The Rust controls use 199 draws and PCG seed 17.
Compare the observed statistics and decisions across implementations,
allowing 1e−10 for the transformed HEGY regressions and 1e−12 for KPSS.

Regenerate with `Rscript --vanilla finstack-quant/econ/tests/reference/seasonal_arima.R`
and `uv run --no-project --python <reference-python> finstack-quant/econ/tests/reference/seasonal_arima.py`
using an environment containing statsmodels and NumPy.

| SHA-256 | Reference |
| --- | --- |
| `f8047fc722a8be2d4ad81806ee0072f0015164d5fcbe5d68401d1012efc11281` | seasonal_arima.R |
| `c643e07642bcc1dd487ad6eb0e12f6ec8aeeb1f3b67c5efe22cf88ca43271515` | seasonal_arima.py |

Direct execution of the pinned Julia workflow remains open. The Rust API
requires an explicit candidate list for the AR and MA degrees. Stepwise
selection requires connected neighbors to reach another part of that list.
