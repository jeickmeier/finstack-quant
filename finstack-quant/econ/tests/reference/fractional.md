# Stage 10.2 · Fractional integration

D086 and the fractional part of E085 in the
[frozen inventory](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv).
The [Rust tests](../fractional.rs) for Quant 0.11.0 development use fixed
targets from the [offline worksheet](fractional.R). Run
`Rscript --vanilla finstack-quant/econ/tests/reference/fractional.R` with
base R 4.6.1. The worksheet uses synthetic data and no production outputs.
The main sample contains the twelve consecutive levels
(2, −1, 4, 3, 1, −2, 3, 1, 0, 2, −3, −1).

## Conditional and stationary predictions

The [fractional difference](https://doi.org/10.1093/biomet/68.1.165)
acts on levels after removal of their unconditional mean. Both methods
use φ(B) = 1 − ΣφⱼBʲ, θ(B) = 1 + ΣθⱼBʲ and −0.5 < d < 0.5.
Forecast variances condition on the fitted parameters. The mixed example
uses d = 0.25, φ₁ = 0.35, θ₁ = −0.2, mean 0.75, shock variance 2,
truncation lag five and a three-period horizon.

- **Conditional.** Centered observations before the first date equal
  zero. Use binomial weights through lag five. Scoring starts at zero-based
  row p with all earlier shocks set to zero. The control builds the three
  lag operators as dense triangular matrices. Solving systems for future
  levels and taking the diagonal of the forecast covariance checks the
  inverse difference operation. A unit impulse gives exact binary fractions
  for the first six filter weights at d = 0.25.
- **Durbin–Levinson.** Use the stationary fractional noise covariance
  and convolve it with the short-memory impulse response. The latter
  stops at the requested lag when AR terms are present. The fractional
  covariance has infinite support. This is an approximation for nonzero
  AR coefficients, so inspect sensitivity to the cutoff for persistent
  series. The control evaluates gamma ratios directly, applies a dense
  matrix of R `ARMAtoMA` coefficients, obtains one-step variances from a
  Cholesky factor, and conditions the future block by a Schur complement.
  This independently checks initialization, the likelihood determinant
  and cross-horizon propagation of unknown shocks.
- **Estimation.** Gaussian likelihood profiles the shock variance using
  the scored observation count. The shared BFGS solver checks the final
  transformed gradient. A separate centered difference checks the score
  per observation in the original d coordinate against 1e−5. A fitted
  order within one probe step (cube root of machine epsilon) of a boundary
  cannot be verified. Fixed d = 0 calls the ordinary ARMA estimator directly.
  The zero-order test compares its AR(1) fit against dense stationary
  likelihood maximization and the stage 10.2 two-step forecast example.
  The mixed zero-order case uses R `ARMAacf` and the analytic stationary
  ARMA(1,1) variance. The anti-persistent case uses d = −0.3.

Absolute tolerance is 2e−12 for fixed forecasts, innovations and likelihoods.
This allows for the two matrix factorizations and gamma evaluations.
For fitted models compare parameters and forecasts to 2e−7, and maximized
log likelihoods to 2e−10. The scalar R search and finite-difference BFGS
use different stopping criteria. Near a stationary point likelihood error
is second order in parameter error.

## Low-frequency inference

The [GPH estimator](https://doi.org/10.1111/j.1467-9892.1983.tb00371.x)
uses a constant and −2 log(2 sin(ω/2)) as predictors of log power.
The [local Whittle estimator](https://doi.org/10.1214/aos/1176324317)
uses ω in radians per observation and profiles the spectral scale. The
reference computes an FFT and uses R regression and root finding. Select
positive bins 1 through 5, then repeat after dropping bin 1. Check
coefficients, standard errors and two-sided normal probabilities to 2e−12
for FFT and direct Fourier summation differences. The boundary example
has an unrestricted Whittle root near 0.667. At the constrained optimum
0.5 the normal test is unavailable. These small samples check arithmetic.
Asymptotic inference needs a growing bandwidth, vanishing bandwidth share
and, for the reported Whittle standard error, negligible trimming.

## External comparisons and limits

The [Python capture](fractional_check.py) calls the installed Quant API.
The [R check](fractional_check.R) compares both Quant and fracdiff with
fixed values prepared separately by the base R worksheet. The same 2e−12
absolute tolerance applies to all three comparisons. From the workspace
root, with the Python extension built and R packages jsonlite and fracdiff
already installed, run

```sh
set -o pipefail
worksheets=finstack-quant/econ/tests/reference
uv run --no-sync python "$worksheets/fractional_check.py" |
  Rscript --vanilla "$worksheets/fractional_check.R"
```

| Comparison | Matched choices | Quant vs base R, max absolute error | fracdiff vs base R, max absolute error |
| --- | --- | ---: | ---: |
| GPH order and asymptotic standard error | 12 levels, bins 1–5, no trimming | ≤ 1.12e−16 | ≤ 1.12e−16 |
| Conditional innovations, d = 0.25 | Mean 0.75, no AR or MA terms, all 11 available lags | ≤ 2.23e−16 | ≤ 8.89e−16 |
| Conditional innovations, d = −0.3 | Same levels, mean and lag range | ≤ 4.45e−16 | ≤ 8.89e−16 |

All six comparisons passed on 29 December 2026 with Quant 0.11.0,
Python 3.14.9, R 4.6.1, jsonlite 2.0.0 and
[fracdiff 1.5-4](https://github.com/cran/fracdiff/tree/1.5-4).
The temporary R library used the CRAN mirror's tagged sources. The
package metadata, code and help files matched the published MD5 manifest.
The [Julia memory checks](../../../../goldens/data/econ/julia/latent_extended_check.jl) also passed all
12 assertions under Julia 1.13.5 and MacroEconometricModels.jl 2.1.0,
including trimmed and untrimmed GPH and untrimmed local Whittle.

For [fdGPH](https://search.r-project.org/CRAN/refmans/fracdiff/html/fdGPH.html)
the bandwidth exponent 0.67 selects five bins. The supplementary regression
standard error uses two fitted coefficients in Quant, while the
[package source](https://rdrr.io/cran/fracdiff/src/R/fdGPH.R) uses the
bandwidth minus one as divisor. Compare only the slope and asymptotic error.
For [diffseries](https://search.r-project.org/CRAN/refmans/fracdiff/html/diffseries.html)
the [package centers the series](https://rdrr.io/cran/fracdiff/src/R/diffseries.R).
The fixed mean 0.75 is the sample mean of the twelve levels above.
With no short-memory terms, the conditional innovations are those
fractional differences. The [package likelihood estimator](https://search.r-project.org/CRAN/refmans/fracdiff/html/fracdiff.html)
uses a different likelihood approximation and the opposite MA sign.
The comparison makes no claim about its fitted coefficients.

The integration suite rejects invalid dates, unsupported bins, unresolved
spectral power, unstable roots, incomplete fixed points and oversized
forecast requests. See [filter controls](filters.md) for the ordinary
growth-model integration used by Beveridge–Nelson.
