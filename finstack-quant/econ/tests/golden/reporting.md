# Model report controls

The fixtures in `tests/shared/reporting.rs` use the normal fitting and
post-estimation entry points. The constants below were prepared separately
with R 4.6.1 (base and stats), NumPy and scalar conjugate identities.
Absolute tolerance is 1e-9 for these small double-precision examples. It
allows for QR, distribution inversion, and logit solver rounding. Strings,
keys, column order, missing values and lossless serialization use exact checks.

## Linear regression

For x = (−2, −1, 0, 1, 2) and y = (0, 0, 2, 3, 5), R `lm(y ~ x)`
gives intercept 2, slope 1.3 and residuals (0.6, −0.7, 0, −0.3, 0.4).
The intercept-only comparison uses the same rows. R `logLik`, `AIC`, `BIC`
and `summary` give −3.309373334448933, 12.618746668897867,
11.447060406200166 and R² 0.938888888888889. The full Gaussian likelihood
counts a variance parameter. With precision weights (1, 2, 1, 3, 2),
R's weighted fit gives log likelihood −3.227684029882674, intercept-only
log likelihood −10.49298431704343, AIC 12.455368059765348 and R² 0.9453125.

The offline sandwich uses D = (X′X)⁻¹X′ from the R model matrix and
V = D diag(residual²) D′. Its diagonal is (0.044, 0.0266) with
off-diagonal −0.016. For three residual degrees of freedom, the stored
95% Student reference is 3.182446305283708. At 90% the critical value
2.353363434801825 yields slope interval [0.916178039272665, 1.683821960727336]
and intercept interval [1.506354321323949, 2.493645678676051].
At x = 3 the fitted mean is 5.9 and its confidence interval from
(1, 3) V (1, 3)′ is [4.881235519806690, 6.918764480193310].
Bonferroni over both coefficients at 95% gives `qt(.9875, 3)` =
4.176534846104503. Each prediction family is adjusted separately.
The exact line y = 1 + 2x has no usable residual scale, leaving tests
and bounds missing and rejecting an interval prediction.

## Binary logit

With outcomes (0, 1, 1, 1) the intercept-only MLE is log(3) and its
standard error is √(4/3). The probability is 0.75. R `glm` with a binomial
family gives log likelihood −2.249340578475233. The 90% micro default uses
`qnorm(.95)` = 1.644853626951472 and gives [−0.800701079927819,
2.997925657264038]. Probability predictions carry no interval because the
fit does not retain the joint coefficient covariance.

## Classical VAR

The two time-ordered series in the test run from (4, 1) through (6, 2).
For dates 3 to 12, R `lm` regresses each series on a constant, then both
variables lagged once, then both lagged twice. Independent NumPy normal
equations confirm these approximate R coefficients and standard errors.

| Term | Output | SE | Prices | SE |
| --- | ---: | ---: | ---: | ---: |
| intercept | 12.215888739646 | 3.726466352940 | 5.689178979181 | 1.955918397036 |
| L1.output | −0.640108014327 | 0.399896168593 | −0.391088817999 | 0.209894360763 |
| L1.prices | −0.757880941721 | 0.578190724117 | −0.208155641370 | 0.303476206998 |
| L2.output | 0.007278374748 | 0.380191523957 | 0.199534083277 | 0.199551941618 |
| L2.prices | −0.969498544885 | 0.724950896548 | −1.016370047011 | 0.380506533861 |

Coefficient errors use five residual degrees of freedom. Summing the
Gaussian log densities of Cholesky-whitened residuals with MLE covariance
E′E/10 and the determinant correction gives −29.700305735489522 and
−38.170786730607354 for the intercept-only comparison. Ten regression
coefficients and three distinct covariance parameters give AIC
85.40061147097904 and BIC 89.33421767990164. The 68% macro default uses
`qnorm(.84)` = 0.994457883209753. The first forecast at (1, 6, 2, 5, 0)
is (6.89587064398179, 3.92400520483546), with upper price bound
4.694640042551599 from future innovations conditional on fixed parameters.
The alternative design row (1, 0, 1, 0, 1) gives (10.488509253040815,
4.464653290799193).

## Conjugate VAR

For the scalar series (1, −1, 1, 0, 1, −1), one lag and no intercept,
X′X = Y′Y = 4 and X′Y = −3. The zero prior mean, unit precision, unit
inverse-Wishart scale and three prior degrees of freedom yield posterior
mean −0.6, precision 5, scale 3.2 and eight degrees of freedom.
The coefficient standard deviation is √(3.2/6/5) = 0.32659863237109044.
The marginal t scale is √(3.2/8/5). Using R `qt(.9, 8)` = 1.396815309743865
gives the 80% credible interval [−0.995079031034030, −0.204920968965970].
At 90% the upper endpoint becomes −0.07404038908790644. Changing stored
10th and 90th predictive percentiles requires retained draws. The seed-7
case checks availability with 32 draws and makes no Monte Carlo precision claim.

## Reporting behavior

The tests exercise concurrent immutable option scopes, restoration after
invalid requests, reordering design columns with coefficients and lossless
JSON. The independent CSV reader recovers embedded commas, quotes, a
newline and Unicode across presentation settings of 0 and 15 digits.
HTML, plain text and LaTeX have separate escaping checks. Unsupported
absorbed and instrumented designs require their own sample information.
These controls cover binary64 at the fitted models' own solver tolerances.

The report performs no additional optimization. It compares estimator
inputs against stored values to 1e-9 relative to the operands' scale
to accommodate published twelve-significant-digit examples. Linear and
VAR fits use the estimator's design decomposition. The linear report
retains the recorded numerical rank cutoff. Fisher scoring for logit
allows 100 updates, a predictor change at most 1e-10 times (1 + |η|),
a penalty change criterion of 1e-20 times (1 + penalty), and a minimum
step scale 2⁻⁴⁰. No arbitrary-precision or reduced-precision modes were
tested. The oversized VAR horizon checks that resource exhaustion gives
a contextual validation error before allocating forecast storage.
