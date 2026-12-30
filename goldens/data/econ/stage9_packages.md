# Stage 9 specialist R comparisons

Run [stage9_packages.R](stage9_packages.R) from the workspace root in R
with `jsonlite` and the selected packages installed. Without arguments it
runs all six studies. Missing libraries and failed comparisons cause a
nonzero exit after all requested studies report their status.

```sh
export R_LIBS="$PWD/target/econ-r${R_LIBS:+:$R_LIBS}"
Rscript --vanilla goldens/data/econ/stage9_packages.R
Rscript --vanilla goldens/data/econ/stage9_packages.R urca vars panelvar
```

The runner compares package outputs against fixed independent controls.
The corresponding Rust integration tests exercise Quant separately. The
runner never writes the fixtures. It checks array shapes and finite values
before applying the specified absolute tolerances.

| Package and source reviewed | Study and independent reference |
| --- | --- |
| [exuber 2.0.0](https://github.com/cran/exuber/blob/2.0.0/R/radf_.R) | [Bubble scans](bubbles.md) for both 13-date paths, lags zero and one, and both weekly DAX suprema. The full-precision controls in [bubbles.json](bubbles.json) use 2e−10. |
| [urca 1.3-4](https://github.com/cran/urca/blob/1.3-4/R/ca-jo.R) | [Johansen](../../../finstack-quant/econ/tests/reference/equilibrium.md) rank-zero trace and maximum eigenvalue tests on twelve dates, two level lags, transitory specification. The three deterministic cases are restricted constant, unrestricted constant and restricted trend. The tolerance is 2e−10. |
| [ARDL 0.2.5](https://github.com/cran/ARDL/blob/0.2.5/R/bounds_test.R) | [Distributed lags](../../../finstack-quant/econ/tests/reference/distributed.md) with order (1,1). Compare five F tests and the three applicable signed t tests within 1e−10. No simulated critical values enter the comparisons. |
| [vars 1.6-1](https://github.com/cran/vars/blob/1.6-1/R/VAR.R) | Both [VAR controls](var.json) from [multivariate QR and companion powers](var.R). Compare coefficients, fitted levels, innovations, spectral radius, forecasts and variance shares to 2e−12 times the greater of one and the absolute reference. Compare AIC, HQ and BIC orders exactly. The constant is last in vars. The packages use different covariance divisors, which cancel in shares. |
| [panelvar 0.5.6](https://github.com/cran/panelvar/blob/0.5.6/R/pvar.R) | All four [one-step difference GMM](../../../finstack-quant/econ/tests/reference/panel_var.md) coefficients on [the balanced panel](../../../finstack-quant/econ/tests/data/panel_var.json), collapsed instruments at lags two and three. The reference in [panel_var.R](../../../finstack-quant/econ/tests/reference/panel_var.R) prints equations in columns. The package returns equations in rows. The tolerance is 2e−9. |
| [svars 1.3.12](https://github.com/cran/svars/blob/1.3.12/R/id.cv.R) | Recursive impact and two-regime relative variances, with the conventions below. |

## Structural controls

For the sixteen rows in [the Gaussian VAR control](../../../finstack-quant/econ/tests/reference/shocks.md), the
[package Cholesky routine](https://github.com/cran/svars/blob/1.3.12/R/id.chol.R)
uses twelve residual degrees of freedom. The independent control comes
from the lower Cholesky factor of the base R multivariate QR residual
cross-product divided by twelve. Compare to 1e−11. Quant uses the ML
divisor of fifteen, so this check verifies the package convention only.

The [known variance regimes](../../../finstack-quant/econ/tests/reference/separation.md) cross both signs of (1, 2)
and (2, 1). Interposing zero rows keeps the lag products zero and halves
both regime second moments. The relative variances remain four and one
quarter. The second regime starts at row ten including the conditioning
row. The two diagonal orderings are observationally equivalent. Compare
the full matrix within 1e−6. The requested outer GLS threshold is 1e−10.
The package applies separate inner optimization controls as detailed below.

## Evidence from 2026-12-29

R 4.6.1 passed the Johansen, VAR and panel VAR studies using the upstream
R source units directly. The files matched the release manifests for
[urca](https://github.com/cran/urca/blob/1.3-4/MD5),
[vars](https://github.com/cran/vars/blob/1.6-1/MD5) and
[panelvar](https://github.com/cran/panelvar/blob/0.5.6/MD5).
This verified the numerical routines only. The vars internal file issued
a warning about unavailable `strucchange`, which these calls did not use.

The installed-package run remained open. R could not resolve the CRAN
mirror in the sandbox and macOS blocked loading the browser-downloaded
urca shared library. The exuber, ARDL and svars comparisons still need
execution with their dependencies.

## Installed packages on 30 December 2026

`mise run econ-r-test --stage 9` ran all six studies on R 4.6.1 with
the releases listed above. R reported that exuber was built under 4.6.2.
urca, vars, ARDL and panelvar passed. Two numerical comparisons failed,
so the runner returned a nonzero status.

- **exuber** passed every lag-zero check, lag-one BADF and SADF, the first
  five lag-one BSADF endpoints and both weekly DAX suprema. The sixth
  lag-one BSADF endpoint and the resulting GSADF were 17.351565713277246.
  The difference from 17.351565713038227 was 2.3902e−10, above 2e−10.
  The maximizing window starts at observation six. Running `radf` on
  just `c(5, 3, 7, 11, 19, 32, 53, 89)` with `minw = 6L` and `lag = 1L`
  reproduced the same package statistic. A separate `lm(y ~ level + growth)`
  QR fit returned the fixed t statistic exactly for `level` with
  `y = c(4, 4, 8, 13, 21, 36)`, `level = c(3, 7, 11, 19, 32, 53)` and
  `growth = c(-2, 4, 4, 8, 13, 21)`. This isolates the difference to the
  single-window statistic.
- **svars** passed the Cholesky check. As a separate check on the break
  date, `cov` on the VAR residuals at rows 1–8 and 9–16 gave sample
  variances (0.5714285714285714, 2.2857142857142856) and the reverse,
  with absolute cross-covariances below 1e−16. The lag and intercept
  coefficients were below 1e−16 in absolute value.
  Repetitions of `id.cv` with
  the prescribed GLS criterion of 1e−10 each stopped after two iterations
  with diagonal entries 4.0000083062183727 and 0.24999959378775638.
  The smaller maximum absolute error over the two admissible orderings
  was 8.3062e−6, above the 1e−6 limit on the variance matrix.

These are comparisons of the installed R routines with independent
controls. The targets and tolerances remain unchanged.

### Isolating the two discrepancies

For the eight observations above, the single usable window has six rows
and three regressors. The [lagged kernel](https://github.com/cran/exuber/blob/2.0.0/src/vendor/exubercore/src/radf.cpp#L56-L109)
inverts the normal matrix on the first window. It obtains residual sum
of squares by subtraction. The response sum of squares is 2,002 and
the QR residual sum of squares is 0.47143598368281719. The condition
numbers in the Euclidean norm are 50.0041 for the design and 2,500.41
for the normal matrix. This combination makes the subtraction sensitive
to rounding. The error is present before the first recursive update,
with no choice among window starts. The public `radf` interface takes
only data, minimum window and lag.

For [svars](https://github.com/cran/svars/blob/1.3.12/R/id.cv.R#L280),
the [compiled interface](https://github.com/cran/svars/blob/1.3.12/src/RcppExports.cpp#L91-L112)
converts `crit` to an integer. The requested 1e−10 becomes zero for the
[outer likelihood improvement check](https://github.com/cran/svars/blob/1.3.12/src/ChangesInVolatility.cpp#L196-L216).
The [inner likelihood fit](https://github.com/cran/svars/blob/1.3.12/src/ChangesInVolatility.cpp#L61-L79)
uses [stats::nlm](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/nlm.html)
with 150 iterations allowed and the default 1e−6 scaled gradient and
step tolerances. Neither controls absolute error in a variance ratio.

The following separate diagnostic supplies the exact regime second
moments to that release's inner routine. There are 16 residual rows,
with the second regime starting at residual row 9. The prescribed
initial impact matrix is the Cholesky factor of the pooled covariance
1.25 I, and both initial variance ratios are one. The six parameters
follow the package's column order. This diagnostic depends on a private
package interface and is outside the pass criteria.

```r
options(digits = 17)
fit <- svars:::nlmCV(
    c(1.118033988749895, 0, 0, 1.118033988749895, 1, 1),
    16, 9, diag(c(0.5, 2)), 2, diag(c(2, 0.5)), matrix(NA_real_, 2, 2), 0
)
print(fit[c("estimate", "minimum", "code", "iterations")])
```

The optimizer returned code 1 after 19 iterations with objective
16.000000000021288 and variance ratios 4.0000082989660033 and
0.24999959361642018. The first entry already exceeds the absolute
error limit with no fitted VAR or outer GLS loop involved.

### Source build on 30 December 2026

Rebuilding the two CRAN releases under R 4.6.1 in an isolated library
reproduced both failures to all displayed digits, including the inner
optimizer diagnostic. Thus the warning about the R 4.6.2 binary does
not explain the discrepancy on this host. We used Apple clang 21.0.0
on macOS arm64, Rcpp 1.1.2 and RcppArmadillo 15.8.1-1. A build-local
`Makevars` selected the R framework's `libgfortran.5.dylib` and
`libquadmath.0.dylib` because the configured Fortran link directory was
absent. R supplied its default BLAS and LAPACK 3.12.1. No package source,
project installation, expected value or comparison threshold changed.

| Released CRAN source | Archive SHA-256 |
| --- | --- |
| [exuber 2.0.0](https://cran.r-project.org/package=exuber) | `a44ac2144c53ebb3289a2940a324c40ab3a9d564329dc353e71aebeb10cf1a76` |
| [svars 1.3.12](https://cran.r-project.org/package=svars) | `4ff656214130e4fcbab03b3cc99c72139fa09b10e7b00f6592ec73a9ffaf9c3d` |
