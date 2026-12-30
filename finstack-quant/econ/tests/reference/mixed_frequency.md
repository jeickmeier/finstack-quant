# Mixed-frequency monthly systems and Bayesian nowcasts

Stage 10.7 D100, E013 and E057 and Stage 10.9 D107 and E015. Shared
catalogue and forecast rows D181, E010 and E067. Development version
0.11.0, 2026-12-29. Scope follows the
[MacroEconometricModels.jl 2.1.0 catalogue](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).

## Controls set before Rust comparison

Use [Schorfheide and Song (2015)](https://doi.org/10.1080/07350015.2014.954707)
for a monthly VAR with quarterly measurements. Draw paths with the
[Durbin and Koopman (2002) smoother](https://doi.org/10.1093/biomet/89.3.603),
setting the simulated process initial mean and drift to zero in the
auxiliary calculation as in the
[implementation note](https://doi.org/10.1016/j.csda.2015.05.001).
The observed series retain their original initial means and intercepts.
The model conditions on an explicit fixed history. No measurement noise
is added. Dates and release versions use the common factor vintage selector.

Run `Rscript --vanilla tests/reference/mixed_frequency.R` from the econ crate.
Base R 4.6.1 produced dense Gaussian conditioning, scalar quadrature and
the explicit aggregation controls. SHA-256 of the offline script is
`48576fa4bc69bf5b906f65c0af0aa5034d6ff2a4808dbaa307df90b8b6bf373b`.
Use 2e-10 absolute tolerance for small fixed-parameter examples, including
the mapped releases in every retained draw. For predictive percentiles of
the fixed bivariate Gaussian use 4096 paths and absolute tolerance 0.17
(roughly five sampling standard errors at the two outer percentiles).
For scalar Gibbs posterior means use 16384 iterations following 512
discarded updates. Allow 0.04 in the slope, 0.09 for the variance, 0.05
for the latent monthly mean and 0.06 for the forecast. These are Monte
Carlo controls allowing for chain dependence and inverse-Wishart tails.
For 8192 direct parameter draws from a complete history, allow 0.04 for
the one-step mean and 0.12 for the predictive variance including parameter
uncertainty. The exact controls are zero and 1.4583333333 respectively.
The scalar reference integrates out the innovation variance analytically
and the slope by adaptive quadrature with relative tolerance 1e-11.

## Dated examples and outcomes

Each monthly ordinal satisfies m = 3q + j, with offsets zero through two.
Closing stock loads on the final month, a flow sums three and an average
uses equal thirds. Growth uses decimal monthly log changes with weights
(1, 2, 3, 2, 1) / 3. No rate conversion or annualization is performed.
Incomplete initial windows have no mapped estimate and cannot support a
measurement or a target. Structural responses begin with the Cholesky
impact in the first future month. Each mapped response uses zero shocks
before impact, including when a forecast straddles a quarter boundary.

- Monthly 3, 6, 9 give stock 9, sum 18 and average 6. For an AR coefficient
  of 0.5 and innovation standard deviation 2 the first three monthly
  responses are 2, 1 and 0.5. The corresponding closing responses are
  0.5, 3.5 and 1.1666666667. The next quarterly sum has mean 7.875 and
  variance 25.25 including all cross-month covariances.
  The stage 9.4 scalar forecast control with
  coefficient 0.5 and innovation variance 3/8 also gives 0.5 and 0.25
  from the terminal value one. The noncommuting order-two example from
  [reduced.R](../../../../goldens/data/econ/reduced.R) uses the last two history rows, fitted equations
  and corrected residual covariance. One missing month inside the grid and
  two forecast months recover all three independent VAR forecast rows.
- In the two-series example the initial month is (3, 4). The next two
  innovations each have unit variances and correlation 0.5 with no
  persistence. The next x is observed as zero. Quarterly y of 18 leaves
  14 for the two unknown y values. The independent block covariance
  projection gives conditional monthly means (0, 6) and (4, 8).
  The final x has conditional variance 6/7. A revision to 25 on day
  23 changes these means to (0, 9) and (6, 12). Before day 23 the
  entire output is invariant to appending the revision.
- Two overlapping growth observations at months five and eight, 0.05
  and −0.01, constrain an AR(1) with drift 0.01, slope 0.4 and monthly
  innovation SD 0.03. Direct eight-date Gaussian conditioning predicts
  0.0111605056081 for month nine. The first two quarter-end responses
  to a month-nine shock are 0.0396 and 0.0097344.

## Posterior controls and limits

The monthly scalar history 0, 1, −1, 1 is followed by two unknown months.
The sum of months three through five equals 3. Conditional on slope b the
last two months sum to a Gaussian with mean b + b² and variance multiplier
1 + (1 + b)². The prior slope mean is 0.5 and innovation scale one. The
slope SD is 0.5 times the innovation SD under conjugacy and 0.5 under
independence. The independent result does not depend on the cross multiplier
in this scalar example. A two-series test also exercises a multiplier of
0.5 while conditioning on real measurement restrictions in every update.

| Posterior mean | Conjugate | Independent |
| --- | ---: | ---: |
| Slope | 0.1304147176 | 0.1710333676 |
| Innovation variance | 1.3355932490 | 1.3250595276 |
| Month four | 0.8708028297 | 0.9387290188 |
| Month six forecast | −0.0258324614 | 0.0951912696 |

The first p complete rows condition the VAR. Additional fixed rows enter
its likelihood. This history must already be available at the cutoff.
The model uses the supplied scales and shrinkage hyperparameters, and a
single systematic Gibbs chain initialized at the prior slope means and
diagonal innovation scales. The preceding controls use seed 17. Separate
PCG streams drive parameters, latent paths and future shocks. Empirical
quantiles include future shocks. Path and response means average conditional
expectations over coefficient and covariance draws. Long-horizon sample
averages are finite simulation summaries and do not establish existence
of population moments. No stability truncation, inferred opening history,
measurement error or convergence certification is assumed. The numerical
controls use independent base R calculations. They do not establish
package-by-package Julia equivalence.

## Multi-horizon vintage comparison

The extended controls hold a 40-month history fixed through month 39.
Months 40 and 41 are latent. The quarterly sum ending in month 41 is
unavailable on day 90, published as 2.1 on day 100 and revised to −0.2
on day 120. All three fits receive both dated releases. Both priors
use a monthly AR(1) with no intercept, own-lag mean 0.45, innovation
scale 0.5, tightness 0.15, decay one and no dummy observations. The
independent prior uses a cross multiplier of 0.4. As in the scalar
control above, the prior families differ in their covariance coupling.

The independent R calculation conditions directly on the observed sum.
For a fixed slope b, its surprise from the last known monthly value x
is the released total less x times (1 + b + b²). Its conditional variance
in innovation-variance units is 1 + (1 + b)². With the release absent,
the last monthly prior has mean b²x and variance multiplier 1 + b².
The calculation integrates out the innovation variance and uses adaptive
quadrature over b on the whole real line with relative tolerance 1e−10.
Quarterly uncertainty includes the latent closing value, future innovation
covariances and dispersion of conditional means. Each predictive percentile
inverts the integrated Student distribution with root tolerance 1e−10.

The table reports independently calculated quarterly means and variances
in parentheses. Each run checks the monthly means for months 42–53 and the
mapped mean, variance and 5th, 50th and 95th percentiles at quarter ends
44, 47, 50 and 53. Every comparison uses a fixed reference generated
outside the test suite.

| Prior | Cutoff day | Quarter 1 | Quarter 2 | Quarter 3 | Quarter 4 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Conjugate | 90 | 0.2219 (1.2626) | 0.0516 (1.2933) | 0.0140 (1.2953) | 0.0043 (1.2956) |
| Conjugate | 100 | 0.8219 (1.1564) | 0.1882 (1.3904) | 0.0501 (1.3992) | 0.0152 (1.3995) |
| Conjugate | 120 | −0.5489 (1.1171) | −0.1080 (1.3092) | −0.0253 (1.3172) | −0.0069 (1.3179) |
| Independent | 90 | 0.2817 (1.3642) | 0.0811 (1.4165) | 0.0272 (1.4219) | 0.0105 (1.4231) |
| Independent | 100 | 0.9247 (1.2101) | 0.2614 (1.5227) | 0.0864 (1.5425) | 0.0327 (1.5440) |
| Independent | 120 | −0.6011 (1.1644) | −0.1398 (1.4028) | −0.0392 (1.4169) | −0.0129 (1.4186) |

For these cases use seed 74, 128 discarded iterations and 2,048 retained
draws in summary mode. The reference script also integrates the dispersion
of each conditional mean and the predictive density at each percentile.
The largest independent-draw standard errors are 0.00194 for a monthly
mean, 0.00539 for a quarterly mean and 0.0612, 0.0329 and 0.0650 for the
percentiles. The prespecified absolute simulation tolerances are 0.018,
0.04 and 0.33, 0.18 and 0.33 respectively, allowing for dependence and
multiple comparisons. The variance tolerance is 0.14 squared units,
roughly a tenth of a typical quarterly variance. It is a numerical
acceptance threshold, with no assumption of finite fourth moments at
long horizons. Release IDs and month labels must match exactly.

## Recorded checks

On 2026-12-29 the initial eleven `mixed_frequency` cases in the scoped Rust econ
suite passed these numerical and rejection controls. The integration
test replays both storage modes for two coefficient priors and confirms
identical means, target summaries and structural responses.

The additional vintage replay covers 24 combinations of prior, cutoff
and target date. All 24 passed the independent monthly forecast, source
ID, quarterly mean, variance and percentile comparisons through the
installed Python 3.14.9 wheel and the Node 24.14.0 WASM facade. Single
local runs took 2.85 and 3.96 seconds respectively including startup.
These observations are for the hosted calls. They exclude builds and
reference generation. Browser-worker checks are tracked separately.
