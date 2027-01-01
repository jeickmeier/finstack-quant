# Historical index fits

[Eight cases](real_cohorts.json) use the last 41 observations of
[R's EuStockMarkets](https://stat.ethz.ch/R-manual/R-devel/library/datasets/html/EuStockMarkets.html)
from Erste Bank AG, Vienna. These are four separate series of 1998 index
closes, in index points. Session 1 is row 1820, session 41 is row 1860.
The first window ends at session 37. Raw weights of 1 for sessions 1–15,
2 for 16–29 and 3 for 30–41 are illustrative recency weights. Each row
still counts once toward knot support. The data supply no discount curve,
day count or valuation date. The publication date 2027-01-01 is a label.
No random sampling is involved.

Reproduce from the root with
`Rscript goldens/data/curve_fit/generate_real_cohorts.R`. The [generator](generate_real_cohorts.R)
ran on arm64 macOS with R 4.6.1, mgcv 1.9-4, MASS 7.3-65 and R's LAPACK
3.12.1. The three hosts read the frozen file. After building the bindings,
`mise run goldens --filter curve_fit` includes the
[Rust](../../rust/tests/curve_fit/real_cohorts.rs),
[Python](../../python/test_curve_fit_real.py) and
[WASM](../../wasm/curve_fit_real.test.mjs) checks.

## Independent calculations

- **Support.** Assign each business session by nearest absolute distance,
  considering higher candidates first to break ties. This classifies
  observations without constructing midpoint intervals. In ascending
  candidate order 1, 9, 17, 25, 33, 41, 49, the counts are 4, 8, 8, 8, 8,
  1, 0 and then 4, 8, 8, 8, 8, 5, 0. At five required rows the first site
  fails and 41 joins in the second window. A lower tie policy would admit
  site 1 and exclude 41. For example, session 37 belongs to 41.
- **Fit and pivot.** Repeat each row by its integer weight for the regression.
  `mgcv::smoothCon` provides the natural cubic design and integral penalty,
  with neither absorption nor rescaling. `mgcv::gam` fits the explicit
  matrix with a fixed parametric penalty, using QR. On the associated
  normal matrix, `cov2cor` puts the diagonal at one. R's
  [pivoted Cholesky](https://stat.ethz.ch/R-manual/R-devel/library/base/html/chol.html)
  gives the pivot as a squared diagonal of its triangular factor.
  `eigen` measures the smallest eigenvalue independently. The tests
  compare the single squared-loss pivot. The Huber diagnostic takes a
  minimum over multiple solves and is outside this comparison.
- **Robust loss.** At freezes 0, 5 and 20, the odd total frequency 79 makes
  [R's ordinary MAD](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/mad.html)
  on repeated rows the lower weighted MAD, with factor 1.4826. For the
  adapting solves, MASS's Huber weights with cutoff 1.345 enter each QR
  fit. Response residuals keep the observations in index points. Deviance
  residuals would incorrectly include robustness weights. This reproduces
  the accepted burn-in schedule with external components. At the frozen
  threshold, R's BFGS minimizes the convex penalized Huber objective
  directly. A Newton step solves the identified quadratic piece and the
  generator checks every score component against zero within `1e-8`.
  The threshold floor of 0.01 never binds. These settings exercise the
  procedure and do not choose a production policy.
- **Serving.** The generator uses `mgcv::PredictMat` at the explicit nodes,
  then `stats::splinefun(method = "natural")` at the 18 clamped queries.
  In the distant case, the outer knots −200 and 241 lie over four
  window widths beyond the data. The merge radius is 0.000441 sessions.
  Session 1 falls inside it at a gap of 0.0002 and session 41 falls
  outside at a gap of 0.001. The references check both the unclamped
  node values and the clamped curve between and beyond the observations.

## Absolute comparison limits

- Knot positions, node positions, cohort labels, outcomes and refusal
  reasons are exact. A pivot gets `1e-13` in dimensionless units for the
  summation and factorization of a unit-diagonal matrix built from up to
  79 repeated rows. This is less than one percent of either stressed pivot.
- Ordinary quadratic fits get `1e-6` index points for the QR versus normal
  equations comparison and interpolation, including the conditioning of
  the distant pair. The closest retained nodes are only 0.001 sessions
  apart on a 441-session span. The tolerance is at most 0.01% of the
  finest quoted increment of 0.01 point.
- With penalty `1e13` the scaled matrix has smallest eigenvalue about
  `1.1e-10`. At prices around 8,000 a rounding unit divided by that
  eigenvalue already corresponds to roughly 0.016 points. The dedicated
  stress case checks the fitted and served values to 0.1 point and the
  same strict pivot tolerance. It does not certify cent accuracy. At
  `1e14` the independent pivot is below the declared minimum. The
  required outcome is `unidentified` at the pivot check with no curve.
- Robust scales get `1e-7` points for the accumulated QR and MAD differences.
  Robust nodes and values get `1e-5` points for finite iteration versus
  direct minimization. The coefficient stop is relative `1e-12`, about
  `8e-9` points per step for the largest index, with further movement to
  the minimum depending on contraction. The comparison limits are
  case-specific test budgets, not estimates of statistical precision.
