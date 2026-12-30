# Stage 9 specialist R comparisons

Run [stage9_packages.R](stage9_packages.R) from the workspace root in R
with `jsonlite` and the selected packages installed. Without arguments it
runs all six studies. Missing libraries and failed comparisons cause a
nonzero exit after all requested studies report their status.

```sh
Rscript --vanilla finstack-quant/econ/tests/golden/stage9_packages.R
Rscript --vanilla finstack-quant/econ/tests/golden/stage9_packages.R urca vars panelvar
```

The runner compares package outputs against fixed independent controls.
The corresponding Rust integration tests exercise Quant separately. The
runner never writes the fixtures. It checks array shapes and finite values
before applying the specified absolute tolerances.

| Package and source reviewed | Study and independent reference |
| --- | --- |
| [exuber 2.0.0](https://github.com/cran/exuber/blob/2.0.0/R/radf_.R) | [Bubble scans](bubbles.md) for both 13-date paths, lags zero and one, and both weekly DAX suprema. The full-precision controls in [bubbles.json](bubbles.json) use 2e−10. |
| [urca 1.3-4](https://github.com/cran/urca/blob/1.3-4/R/ca-jo.R) | [Johansen](equilibrium.md) rank-zero trace and maximum eigenvalue tests on twelve dates, two level lags, transitory specification. The three deterministic cases are restricted constant, unrestricted constant and restricted trend. The tolerance is 2e−10. |
| [ARDL 0.2.5](https://github.com/cran/ARDL/blob/0.2.5/R/bounds_test.R) | [Distributed lags](distributed.md) with order (1,1). Compare five F tests and the three applicable signed t tests within 1e−10. No simulated critical values enter the comparisons. |
| [vars 1.6-1](https://github.com/cran/vars/blob/1.6-1/R/VAR.R) | Both [VAR controls](var.json) from [multivariate QR and companion powers](var.R). Compare coefficients, fitted levels, innovations, spectral radius, forecasts and variance shares to 2e−12 times the greater of one and the absolute reference. Compare AIC, HQ and BIC orders exactly. The constant is last in vars. The packages use different covariance divisors, which cancel in shares. |
| [panelvar 0.5.6](https://github.com/cran/panelvar/blob/0.5.6/R/pvar.R) | All four [one-step difference GMM](panel_var.md) coefficients on [the balanced panel](panel_var.json), collapsed instruments at lags two and three. The reference in [panel_var.R](panel_var.R) prints equations in columns. The package returns equations in rows. The tolerance is 2e−9. |
| [svars 1.3.12](https://github.com/cran/svars/blob/1.3.12/R/id.cv.R) | Recursive impact and two-regime relative variances, with the conventions below. |

## Structural controls

For the sixteen rows in [the Gaussian VAR control](shocks.md), the
[package Cholesky routine](https://github.com/cran/svars/blob/1.3.12/R/id.chol.R)
uses twelve residual degrees of freedom. The independent control comes
from the lower Cholesky factor of the base R multivariate QR residual
cross-product divided by twelve. Compare to 1e−11. Quant uses the ML
divisor of fifteen, so this check verifies the package convention only.

The [known variance regimes](separation.md) cross both signs of (1, 2)
and (2, 1). Interposing zero rows keeps the lag products zero and halves
both regime second moments. The relative variances remain four and one
quarter. The second regime starts at row ten including the conditioning
row. The two diagonal orderings are observationally equivalent. Compare
the full matrix within 1e−6 to allow for iterative likelihood estimation
with convergence criterion 1e−10.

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
