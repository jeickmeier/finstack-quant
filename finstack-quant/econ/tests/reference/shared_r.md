# Shared numerical controls in R · Stage 13

On 30 December 2026 the [R study](../../../../goldens/data/econ/stage13_packages.R) passed **90 numerical
comparisons** in six groups, plus checks on rank, pivot order, sample size,
calendar gaps, solver convergence and rejection of a singular solve. Each
call to the [comparison routine](../../../../goldens/data/econ/package_checks.R) counts once, regardless
of vector or matrix size. It checks shape, finite values and absolute error.

The local runs used R 4.6.1, stats 4.6.1 and MASS 7.3.65. Both commands
passed from the workspace root.

```sh
mise run econ-r-test --stage 13 --install
mise run econ-r-test --stage 13
```

The [runner](../../../../goldens/data/econ/run_r.sh) uses the local project library and system packages.
The first form provisions missing packages. The second runs offline.
R reports an expected rank-deficiency warning when pivoted Cholesky is
applied to the deliberately singular matrix. The study also checks the
returned triangular factor, rank one and pivot vector (2, 1).

| Executed file | SHA-256 |
| --- | --- |
| `stage13_packages.R` with inline fixtures | `79027ba66920a7044b66c27b90d496d6ad4bed8d60714869e7d6ff45e8d72701` |
| `package_checks.R` | `5dcaf158ca4752fb40d4163bd12f2283cb3fc2ed50ec6cdb5b1364a85b8a9620` |

| Group | Comparisons | Reference routines |
| --- | ---: | --- |
| Preparation | 22 | `approx`, `match`, `diff`, `diffinv`, `log`, `exp`, `cumprod`, `mean` |
| Reports | 25 | `lm`, `glm`, `predict`, influence diagnostics, likelihoods, information criteria, Student and normal quantiles |
| Matrices | 17 | LAPACK via `svd`, `kappa`, `solve`, `chol` and `MASS::ginv` |
| Optimization and moments | 17 | PORT via `nls`, L-BFGS-B via `optim`, logistic and Gaussian functions, adaptive integration |
| Generators | 6 | `arima.sim`, logistic probabilities and density, fixed linear systems |
| Critical values | 3 | `approx` with constant end extrapolation, published response-surface coefficients with a fixed basis |

R and the [Rust integration tests](../shared) exercise their own production
routines against fixed controls. The R run establishes the independent
reference values. Rust, installed Python and browser test outcomes are
recorded separately.

## 13.1 · Panel preparation and restoration

The [preparation controls](../shared/preparation.rs) use two series with
three historical levels and a fourth, held-out observation. Logarithms are
natural. The third-period inputs below are followed by independently
specified fourth-period changes in the inverse checks.

| Code | Quantity | A at 3 | A at 4 | B at 3 | B at 4 |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | Level | 121 | 133.1 | 16 | 32 |
| 2 | First difference | 11 | 12.1 | 8 | 16 |
| 3 | Second difference | 1 | 1.1 | 4 | 8 |
| 4 | Log level | 4.795790545596741 | 4.891100725401066 | 2.772588722239781 | 3.4657359027997265 |
| 5 | First log difference | 0.095310179804325 | 0.095310179804325 | 0.693147180559945 | 0.693147180559945 |
| 6 | Second log difference | 0 | 0 | 0 | 0 |
| 7 | Change in fractional growth | 0 | 0 | 0 | 0 |

The original levels A = (100, 110, 121) and B = (4, 8, 16) are the
code 1 controls and the targets for each restoration. First differences
use a single anchor and second differences use two. The R inverse calls
take fixed inputs, so a forward error cannot cancel during inversion.
For code 7 the study checks gross growth factors, their differences,
their reconstruction from an initial factor, and accumulated levels
separately. Differencing removes the constant one in a gross factor.
The nonconstant control has factors 1.1, 1.2 and 1.3, with terminal
level 171.6 from an initial 100. Quant performs the complete dated
transformation and recursive inversion in a single request per operation.

The shuffled observations at periods (5, 1, 3, 2) have values
(20, 10, 14, missing). Interpolating within A gives 12 at period two
and a repaired mean of 14. Deleting the missing cell instead gives
14.666666666666666. Period four has no row, so the calendar lookup
gives no lag at five. A separate B series stays at 102 in period two.

## 13.2 · Model reports

For the [linear report](../shared/reporting.rs), the intercept and
slope are 2 and 1.3. The predicted mean at x = 3 is 5.9. Both weighted
and unweighted fits include the Gaussian scale in the parameter count
for AIC and BIC. Weighting by (1, 2, 1, 3, 2) gives 1.875 and 1.375.
The intercept-only binary model has three successes in four observations,
giving log odds log(3) and standard error 1.1547005383792515.

The Student reference uses three residual degrees of freedom. Its
probabilities cover 90%, 95% and a two-term 95% Bonferroni interval.
The normal references cover central 68%, 90% and 95% intervals.
The regression likelihoods, coefficients, leverage, Cook distances,
prediction and critical values are checked directly. The core runner
uses base regression controls. The [supplemental package
checks](#supplemental-packages-on-30-december-2026) cover HC0.

For the [two-equation VAR](../../src/schema/series.rs), `embed` produces
ten rows from twelve consecutive observations with two lags. The design
order is intercept, output and prices at lag one, then output and prices
at lag two. R fits the two responses jointly. The ten coefficient and
standard error targets came from a separate NumPy normal-equation solve
on the original rows. Each equation has five residual degrees of freedom.

## 13.3 · Numerical policies

The [matrix tests](../shared/numerics.rs) include diagonal, coupled,
rank-deficient and rectangular examples. The coupled matrix has rows
(4, 2) and (2, 2), eigenvalues 3 ± √5 and solution (2, 1) for right
hand side (10, 6). The singular matrix has rows (1, 2) and (2, 4). Its
Moore–Penrose inverse has rows (0.04, 0.08) and (0.08, 0.16). A separate
input with diagonal (2, 5) checks the requested unit shift. R returns
upper Cholesky factors and one-based pivots. Quant returns lower factors
and zero-based pivots. Each comparison uses its native orientation.

The bounded regression repeats two indicator rows. Unrestricted means
are 3 and 0, so the upper bound at 1 binds on the first coefficient.
PORT reports residual sum of squares 12, corresponding to Quant's
half-squared-error objective 6. A separate Gaussian log-density with
center −2 maximizes at the lower bound zero. Logistic quantiles and
densities check the finite-interval coordinate and its Jacobian. A
logistic density with scale 0.5 at half the coordinate gives the
derivative for the interval [−1, 1]. The upper-tail probability
5.000000000143778e−7 is the binary64 distance from 0.999999 to one
divided by the interval width. Using the upper tail avoids cancellation.
One-sided controls check the positive distances 0.3 and 0.5 and their
logarithms. The sign for an upper bound is checked in Rust.

Adaptive integration independently checks the [expectation controls](../shared/expectations.rs).
The uniform sixth moment is 1/7, the centered Gaussian fourth moment
at standard deviation two is 48, and the mean of an exponential of a
standard normal is 1.6487212707001282. The R integrals are univariate.
They do not verify the multivariate node ordering or refinement rule.

## 13.4–13.5 · Fixed innovations and reference tables

The [cross section](../shared/generators.rs) uses a constant, a supplied
predictor and an additive innovation. The two responses are 2 and 1.
Logit at zero has probability 0.5 and slope 0.25 for a unit coefficient.
For the [ARIMA(1,1,1) study](../shared/generators_time.rs), the AR and
MA coefficients are 0.5 and 0.25. Two explicit starting innovations
are zero. R returns the initial zero followed by 1, 1.75, 1.125 and
0.5625. Quant returns the four generated dates. For the
[vector model](../shared/generators_vector.rs), the two-by-two mean
system and three-by-three covariance system are entered directly in
output, cross and price order. Mean is (1/3, 4/15), with variances
5/3 and 4/3 and covariance 2/3. No random stream is shared with Quant.

For [KPSS](../../src/persistence/statistics.rs), the published right-tail
probabilities are 10%, 5%, 2.5% and 1%. The intercept threshold 0.405
interpolates to 0.075, and the trend threshold 0.161 to 0.0375.
Both end probabilities are censored. For the intercept-only ADF test,
[MacKinnon (2010), Table 2](https://qed.econ.queensu.ca/faculty/mackinnon/working-papers/qed_wp_1227.pdf#page=14)
supplies the three rows for one series. At 100 effective observations,
the fixed inverse-power basis gives −3.497501033, −2.89090644 and
−2.5824349 at left-tail probabilities 1%, 5% and 10%. These are checks
on the published table and interpolation conventions. The core runner
does not simulate rejection rates.

## Supplemental packages on 30 December 2026

After provisioning the stage 8 and 9 dependencies, a separate R 4.6.1
session checked two further controls. These measurements are separate
from the stage 13 runner counts.

- With `x = -2:2`, `y = c(0, 0, 2, 3, 5)` and `m = lm(y ~ x)`,
  sandwich 3.1-3 returned variances 0.044 and 0.0266 and covariance
  −0.016 from `v = sandwich::vcovHC(m, type = "HC0")`. lmtest 0.9-40
  returned 90% intervals [1.5063543213239483, 2.4936456786760512]
  for the intercept and [0.9161780392726648, 1.6838219607273355]
  for the slope from `lmtest::coefci(m, vcov. = v, level = .90)`.
  The lower slope and upper intercept match the fixed report controls
  within 1e−15.
- urca 1.3-4 returned the KPSS thresholds (0.347, 0.463, 0.574, 0.739)
  and (0.119, 0.146, 0.176, 0.216) for the intercept and trend models.
  These are the `@cval` rows of `urca::ur.kpss` for
  `c(1, 3, 2, 2, 5, 7, 6, 8, 6, 5, 7, 9)`, `lags = "short"` and
  `type = "mu"` or `"tau"`. Both rows match the interpolation inputs.

## Tolerances

Exact integer operations require equality. Absolute tolerances of 1e−14
to 1e−12 cover ordinary rounding in logarithms, accumulated forecasts,
matrix operations and regression diagnostics. The upper-tail logistic
checks use 1e−19 and the eight-sigma Gaussian survival check uses 1e−28
to retain sensitivity to the small probabilities. Iterative fits and
adaptive integrals allow up to 1e−10, with fixed targets declared in
the study. These tolerances apply only to the independent R calculations.
