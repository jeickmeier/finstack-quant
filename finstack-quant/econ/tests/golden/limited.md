# Stage 8.6 limited outcomes · 2026-12-29

D019–D022 and E113, Quant 0.11.0 development. The independent references
in [limited.R](limited.R) run offline. Rust tests read the saved
[limited.json](limited.json) and never recompute the reference estimates.

## Predeclared comparisons

* Compare left-, right- and double-censoring under Gaussian, logistic and
  minimum type-I extreme-value errors to R survival::survreg with interval
  endpoints. Use R normal densities and probabilities in optim for a
  separately truncated sample. Check likelihood, location, scale, observed
  means and McDonald–Moffitt effects, using numerical integration and
  independent shifts of the regressor for the reference derivatives.
* Compare Poisson regression to stats::glm and NB2 to MASS::glm.nb on a
  common sample with unequal exposures and known log offsets. MASS uses
  reciprocal dispersion theta. Include a second Poisson fit doubling the
  exposures. Check dispersion using the zero-intercept quadratic
  Cameron–Trivedi auxiliary regression and the one-sided likelihood ratio
  against the boundary, respectively.
* Recreate the 500 observations of section 4.1 in the
  [sampleSelection vignette](https://cran.r-project.org/web/packages/sampleSelection/vignettes/selection.pdf#page=8)
  using R's symmetric eigen square root, seed 0 and adjacent normal draws.
  The joint likelihood targets are the printed package values on pp. 8–9.
  For the corrected two-step fit use base R probit and lm with equations
  8–10, including first-stage uncertainty and the selected-sample variance
  divisor. This provides independent values without a local sampleSelection
  installation.
* Use absolute tolerance 2e-5 for cross-optimizer differences and numerical
  derivative or covariance comparisons. Use 1e-4 for published sampleSelection
  values rounded to four decimals. Exact count and error assertions need no
  numerical tolerance.

The host examples use the zero location of a symmetric Gaussian sample with
symmetric limits, the unit Poisson rate from eight counts across eight
exposure units, and an outcome mean of two in both selected groups.
The two-step fit rejects correlations outside the open unit interval.
NB2 requires a finite interior dispersion estimate.

## Data, conventions and coverage

The target inventory is [MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The [Rust tests](../limited.rs) cover all nine pairs of error law and
censoring direction, a doubly truncated Gaussian sample, both count
models and both selection methods. Each design adds an intercept first.
Fitted observations retain row order. Regression coefficients and their
covariances are in input units. Effects exclude the intercept and average
over all supplied profiles. The extreme-value law follows the minimum
convention of survival::survreg. Logistic and extreme-value scales refer
to unit-scale distributions. In the Poisson hand example, mean two over
four observations gives information eight and HC0 variance 14/64.

No random draws occur during fitting. The 500-row reference uses a frozen
sample. The tests also cover invalid limits, selection degeneracy, separation,
fractional counts, exposure, dispersion boundaries and the 32-parameter
limit. A singular or unidentified model returns an error. A Poisson
auxiliary regression with no residual variance has no test statistic.

| File | SHA-256 |
| --- | --- |
| limited.R | `b30d76d270929cba6badb48458cbd4500401b0ce47bf6b3e52b8f5052eb75bea` |
| limited.json | `fe087e44c2b98f0cd2f2da94faa3ac7f52d6753af10fa3fe3bdda29185505765` |

Julia comparison remains open. The pinned project is present, but the local
Julia installation lacks its executable and package sources. The next check
is to run the same samples using its public APIs and compare limits, intercept
handling, extreme-value orientation and dispersion conventions. Host smoke
cases exercise the symmetric Gaussian, constant Poisson rate and corrected
two-step examples. The independent numerical references run in Rust.

## Development verification on 2026-12-29

All nine Rust tests passed. The Python development extension and Node facade each
returned all 15 reference fits within the declared tolerances in a
direct replay of the saved inputs. Comparisons covered the censored
coefficient covariance and both effect components, the NB2 parameter and
dispersion tests, the corrected two-step covariance, and the published
joint-selection estimates. Python raised ValueError for a fractional count.
Node rejected separated zero counts and the boundary NB2 example.

Durable host examples live in
[Python](../../../../finstack-quant-py/tests/test_econ_empirical.py) and
[the shared Node and browser cases](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs).
The [browser runner](../../../../finstack-quant-wasm/tests/browser/econ.html)
uses these examples. Full fixture replay in a browser and release-build
resource qualification remain open.
