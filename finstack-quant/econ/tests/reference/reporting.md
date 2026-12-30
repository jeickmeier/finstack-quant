# Model report controls

The [family index](reporting_contract.md) links all 19 model tags and
the checks for shared numerical, table and host behavior.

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

Reports built from stored linear fits check the supplied sample with the
original least-squares solver. They compare estimates against stored values to 1e-9 relative to the operands' scale
to accommodate published twelve-significant-digit examples. Linear and
VAR fits use the estimator's design decomposition. The linear report
retains the recorded numerical rank cutoff. Fisher scoring for logit
allows 100 updates, a predictor change at most 1e-10 times (1 + |η|),
a penalty change criterion of 1e-20 times (1 + penalty), and a minimum
step scale 2⁻⁴⁰. No arbitrary-precision or reduced-precision modes were
tested. The oversized VAR horizon checks that resource exhaustion gives
a contextual validation error before allocating forecast storage.

## Additional model reports

The seven model families below share the coefficient and prediction
tables, presentation controls and call-local diagnostics above. A
`response` string labels each request. For `count`, `choice` and
`censored`, supply the complete estimation `spec`. These reports call
the original estimators to preserve exposures, category conventions and
observation limits. For the other four variants, supply the stored `fit`.
All flat sample matrices and prediction rows use observation first,
equation second. The coefficient table groups terms by equation.

| Model | Inference | Observation and forecast semantics |
| --- | --- | --- |
| `count` | Normal, 90% default. `robust=true` chooses independent-row HC0. | Poisson or NB2 mean at each input offset and exposure. NB2 counts the dispersion in AIC and BIC. |
| `censored` | Normal, 90% default, observed information. | Coefficients govern latent location. Expected observed outcomes reflect censoring or truncation. Criteria include the fitted scale. |
| `choice` | Normal, 90% default. Ordered thresholds and alternative labels retain estimator order. | Binary fitted values are code-one probabilities. For three or more categories the probability matrix and generalized residuals remain in the choice result. No scalar fitted value is defined. |
| `robust` | Stored pointwise percentiles when available. | Huber fitted values and residuals use response units. Iterative weights are separate from analytic weights. Optional `predict` rows produce point estimates. |
| `quantile` | Stored pointwise percentiles for each quantile and term. | One equation per conditional quantile, with optional flat `predict` rows and adjacent crossing warnings. |
| `arima` | 68% predictive level by default, Gaussian innovations and fixed coefficients. | Innovations start after differences and conditioning lags. Forecasts use original levels. Zero-mean white noise reports its variance alone. |
| `garch` | Normal, 68% default, only with stored information errors. | Fitted and forecast variances use squared observation units. Supply `forecast` settings for the production volatility forecast, including simulation where required. No interval for the variance path is inferred. |

A bootstrap summary stores marginal endpoints for one level. Neither a
change to that level nor simultaneous coverage can be reconstructed from
them. Both requests fail explicitly. The `percentile` band permits
asymmetric endpoints which need not bracket the original estimate.
Suppressed bootstrap inference leaves standard errors and bounds absent.
Without a bootstrap summary the default level is 90% and estimates have
no intervals. Count and censored intercept-only likelihoods are omitted
because the fitted models do not store reference fits. Categorical
null likelihood uses the empirical shares of every category.

### Independent checks for the additional models

- Count. With four equal exposures of two and counts 0, 1, 2 and 5, the
  estimated rate is one. Poisson information is eight and the squared
  score sum is fourteen. The model and HC0 standard errors are
  0.3535533905932738 and 0.46770717334674267. Summing R `dpois` log
  masses at mean two gives −7.935461478862429.
- Censored. The first two-sided Gaussian example in the [limited
  regression reference](../../../../goldens/data/econ/limited.md) gives a latent slope of
  1.0170206600087794, first observed mean −0.598679175878297 and log
  likelihood −24.36393547299503. Three parameters imply AIC
  54.72787094599006. Its absolute tolerance is twice the source's
  2e−5 likelihood tolerance because the criterion doubles the deviance
  contribution of each unit of log likelihood.
- Choice. Three successes in four trials yield the probit intercept
  `qnorm(.75)` = 0.6744897501960817. For three equal categories the
  ordered logit cutpoints are ±log(2) and the two base-category logit
  contrasts vanish. All six observations contribute log(1/3) each.
- Huber. At predictors −2 through 2 the responses −3, −2, 2, 4, 9
  leave residuals 1, −1, 0, −1, 1 around 2 + 3x. They have zero sum
  and zero predictor cross-product, and all lie inside the Huber cutoff
  with MAD scaling. The predicted response at 3 is 11.
- Quantiles. The [five-cluster reference](2026-12-30-shared.md#quantile-bootstrap-table-reference)
  uses NumPy order statistics and a separate stream replay. At predictor
  0 the two quantiles are 1 and 3. At 1 they are 4 and 15.
- ARIMA. On 1, 1, 0, 0, 1 the no-intercept AR(1) has lag sum of squares
  two, cross-product one and four scored innovations. Their mean square
  is 0.375. The conditional Gaussian log likelihood is −3.7140956267952383.
  The next two means are 0.5 and 0.25. With second-period error variance
  0.46875 the R normal quantiles at 0.84 and 0.92 give upper endpoints
  0.9308587689035247 and 1.2119867356132077 for pointwise and joint
  two-step coverage at 68%.
- GJR-GARCH. The sign-constrained [SciPy control](../../../../goldens/data/econ/volatility.py)
  gives a boundary likelihood of 89.5011802648649 and next variance
  5.069066681934672e−5. The same 1e−10 absolute variance bound used by
  the forecast control applies. Coefficient inference is absent.

## Fixed effects and structural IV

The singleton is excluded from both panel controls. For the other two
entities, R `lm(y ~ factor(entity) + x)` on x = (−1, 0, 1, −1, 0, 1) and
y = (1, 4, 7, 2, 2, 4) gives a common slope of 2 and intercepts 4 and
8/3. Its 95% slope interval starts at 0.015396045637296796. The full
and intercept-only log likelihoods from `logLik` are −7.759687914385316
and −12.588001651687618. The overall R² is 0.8. With three regression
parameters and the variance, `AIC` and `BIC` give 23.519375828770634 and
22.686413705682853. Using x itself as the excluded instrument gives an
exact first stage. The two within-cluster score sums are 2 and −2, with
within sum of squares 4, so CR0 variance is 1/2 and cluster reference
degrees of freedom are one.

The cross-sectional IV control uses the orthogonal contrasts from
`tests/causal/iv.rs`. The structural coefficients are (6, −1, 3) and the
first residual is 2 at observed treatment 6. The classical treatment
variance is 0.4 on five residual degrees of freedom. The simultaneous
95% interval from R `3 + c(-1, 1) * qt(1 - .05/6, 5) * sqrt(.4)` is
[0.7648321343988549, 5.235167865601145].

## Weak signal and extreme analytic weights

For x = (−1, 0, 1) and y = (1, −2, 1.000000001), the independent
centered contrast gives R² 8.33333471 × 10⁻²⁰. The 10⁻²⁵ absolute
tolerance is the core least-squares weak-signal control, small enough
to detect the loss of all explained variation by subtraction. With
y = (1, −2, 1) the slope is zero. Equal precision weights cancel from
the Gaussian log likelihood, even when each weight is 10³⁰⁸. R
`logLik(lm(y ~ x))` and `logLik(lm(y ~ 1))` both give −5.296536370453936
at unit weights.
