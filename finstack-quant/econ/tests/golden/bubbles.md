# S9.2 · D042 and D043 · Explosive episodes and variance scaling

29 December 2026. Quant 0.11.0 development. The coverage targets are the
[explosive tests](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/teststat/explosive_bubbles.md)
and [variance ratios](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/teststat/variance_ratio.md)
in MacroEconometricModels.jl 2.1.0. The independent references come from
R 4.6.1 and the published exuber example. From the repository root, run
`Rscript --vanilla finstack-quant/econ/tests/golden/bubbles.R` with
jsonlite installed to regenerate [the controls](bubbles.json).
Tests use those fixed values directly.

## D042 · Recursive ADF

For every admissible start, regress the change on an intercept, the specified
number of lagged changes and the lagged level. Use the ordinary regression
standard error with residual degrees of freedom. The first response follows
the first included level by lag order plus one period. A window of size m
has m usable regression rows. Fix the lag order before the scan. Use one
rank-checked ADF regression at each initial window and update the triangular
factor by Givens rotations for each new row.

The unit-root null is rejected in the right tail. SADF maximizes over all
endpoints starting at the first level. GSADF also maximizes over starts.
The backward sequence at each endpoint reports its earliest maximizing
start on exact ties. Both sequences get separate pointwise critical values.
Each uninterrupted run of rejections lasting at least the requested duration
is dated from its first rejection through its last. These are historical
dates. They use the full calibration sample, with no global pretest,
false-discovery adjustment or claim of real-time availability.

- The original 13 levels in `host_y` give 28 windows with six usable rows
  minimum and zero lags. The R control refits each with `lm.fit` and obtains
  SADF 11.99184425361454 and GSADF 26.90552294084268. The one-lag comparison
  checks the shorter admissible sequence, every maximum and every maximizing
  start as well.
- The [exuber introductory vignette](https://stat.ethz.ch/CRAN/web/packages/exuber/vignettes/exuber.html)
  reports rounded DAX SADF 4.95 and GSADF 5.18. The corresponding input is
  the weekly mean of R's `datasets::EuStockMarkets`, DAX column, 372 rows,
  minimum window 38, one lag, 333 endpoints. The independent R refits give
  4.951284909391738 and 5.183132401862263. Compare to the published values
  within their half-unit rounding error of 0.005 and the unrounded R control
  within 2e−10. The comparison uses the published example, without requiring
  an installed exuber package or its remote critical-value store.
- Simulate either a Gaussian random walk or a
  [Harvey-style wild null](https://kvasilopoulos.github.io/exuber/reference/radf_wb_cv.html).
  Each observed increment is multiplied in place in time by an independent
  standard normal or equiprobable sign and accumulated from zero. This
  preserves the volatility profile in expectation and assumes uncorrelated
  increments. It does not model serial dependence in the null innovations.
  For the eight increments in `wild_y`, all 256 sign schedules give the
  reference distributions for the global and endpoint tests. Dates 96–98
  form one qualifying episode at level 0.85 and duration three. Requiring
  four periods excludes that run.

## D043 · Variance ratios

Use one-period changes of consecutive input levels and estimate a constant
drift. With n changes and fixed horizon q, divide the sum of squares of
overlapping demeaned q-period changes by q(n−q+1)(1−q/n) and the one-period
sample variance. Return individual two-sided
[Lo–MacKinlay](https://www.nber.org/papers/w2168) tests under homoskedastic
and heteroskedastic assumptions. The latter uses the existing robust
variance-ratio estimator. The two Chow–Denning statistics maximize absolute
values over the supplied horizons. Their Šidák probabilities and thresholds
use the infinite-degrees-of-freedom studentized maximum modulus bound.
The two horizons of the host example give absolute maxima 2.219403205490038
and 2.196201300311212. The optional [Kim bootstrap](https://doi.org/10.1016/j.econlet.2006.01.007)
multiplies centered increments by independent standard normals or signs and
refits each robust test on the same path before taking the maximum.

For the [Wright tests](https://doi.org/10.1080/07350015.2000.10524842),
divide overlapping score-sum squares by q times the score sum of squares.
Standardize the departure from unity with the homoskedastic asymptotic
standard error, then simulate the finite absolute-statistic distribution.

| Score | Transformation | Reference law |
| --- | --- | --- |
| R1 | Centered midrank | Permutation under exchangeability |
| R2 | Normal quantile at midrank divided by n + 1, centered for asymmetric ties | Same permutations |
| S1 | Positive increment gives +1 and nonpositive gives −1 | Independent equiprobable signs about zero |
| S2 | Increment above the estimated mean gives +1 and otherwise −1 | Permutation conditional on the observed sign count under exchangeability |

The tied eight-increment reference uses full enumeration of 40,320 orderings
or 256 signs. A matrix of window membership indicators supplies each score
sum independently of the production rolling accumulator. The same 256 signs
applied to centered changes supply the Kim marginal and joint references.

## Numerical and simulation checks

- The original scan, DAX and variance-ratio controls use absolute tolerance
  2e−10 for independent factorizations, normal transforms and accumulated
  rounding. Dates, run duration and horizon order must agree exactly.
- Use PCG64 stream zero for bubble paths, one for score permutations, two
  for independent signs and three for Kim multipliers. Use the order statistic
  at ceil(level × (B + 1)) and inclusive add-one probabilities. Count equality
  within 64 machine epsilons at the larger of one and the observed statistic's
  magnitude. Reject inadmissible levels instead of extrapolating past the
  simulated grid. The smallest attainable probability is 1 / (B + 1).
- Before production execution, set equal-tail 99.999% binomial count bounds
  around each exhaustive probability, mapped to add-one probabilities.
  For critical values, map the corresponding beta order-statistic bounds
  through the discrete inverse CDF. Use 1,999 replications for wild ADF
  and 4,999 for Wright and Kim. These bounds allow for Monte Carlo error.
- Separately, generate 100 independent Gaussian walks of 12 levels in R
  with seed 39281. The two maximum tests use 19 fresh Gaussian walks per
  sample with distinct PCG seeds 70001–70100. At level 0.90, the predeclared
  99.9% binomial acceptance interval for each rejection count is [2, 21].
  This size check applies to the Gaussian null only.
- Reject missing or non-finite levels, singular windows, constant changes,
  duplicate or inadmissible horizons, impossible duration, unsafe date or seed,
  excessive work and an oversized workspace. Simulated paths are processed
  sequentially. Storage retains scalar statistics for quantiles. An undefined
  simulated path fails the request.
