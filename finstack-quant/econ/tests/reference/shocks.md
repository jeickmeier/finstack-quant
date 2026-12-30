# Stage 9.6 responses and shock accounting · 2026-12-29

Quant 0.11.0 development. D059–D061, E012 and E061–E062 in the
6df1a43128650bef96b84d5391a6262bd93b30b9 reference index. Identification,
admissible rotations, proxy support and restriction tests use the separate
`identify` contract. The joint method covers complete, square structural
impact matrices in an explicitly ordered VAR.

## Predeclared controls

Use absolute 1e−11 for small hand or R-recursion cases and 1e−7 for
Gaussian delta bounds compared with central differences. These tolerances
cover double precision R input/output and cancellation in the numerical
derivatives respectively. Bootstrap controls use known invariants and
quantiles strictly inside jumps of exactly enumerated distributions.

The supplied VAR(1) has lag rows (0.4, 0.2) and (0, 0.5), impact rows
(2, 0) and (1, 1). Its first response row at lag one is (1, 0.2).
The first equation at horizon two has variance 5.04 and shares 5/5.04
and 0.04/5.04. The second equation has equal shares at both horizons.
With initial levels (1,2) and structural innovations (1,0) then (0,1),
observed levels are (2.8,2) then (1.52,2). Check the complete sample.
The first response to the second shock is zero at impact, so it cannot
serve as a normalization target.

## Response and historical controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/shocks.R` from the
workspace root. The offline reference used base R 4.6.1 and script SHA256
`c33f4201f9bd8280f2ebfe3e7dcf265ca93edc98f7ed9b817dcb8a6f42d90a54`.
The Rust tests store literals from this independent calculation. The
tests run independently of the R interpreter.

* The second fixture uses noncommuting VAR(2) lag blocks, a nonsymmetric
  rotated impact, a nonzero intercept, external deterministic increments,
  four observation dates and a two-row conditioning window. R raises the
  four-dimensional companion to powers zero through four and propagates
  the state with each input separately. The known structural innovations
  in time order are (1,−1), (0,2), (−2,1), (1,0).
* The simple VAR(1) also isolates each dated contribution in reverse
  request order. A narrative at period 10 selects the first innovation.
  Calendar matching rejects period 0. Estimated data receive consecutive
  labels beginning with the first input row unless supplied explicitly.
  The first p rows condition the history and have no recovered shock.
* For [Pesaran–Shin generalized responses](https://www.sciencedirect.com/science/article/abs/pii/S0165176597002140),
  each covariance column is divided by its innovation standard deviation.
  Raw squared energies use total orthogonal forecast error variance as
  denominator. The normalized variant divides each raw row by its own sum.
* The frequency convention follows the spectral energy interpretation of
  [Baruník and Křehlík](https://arxiv.org/abs/1507.01729), using a finite H-term
  transfer polynomial for the specified forecast horizon. R integrates
  the complex magnitude squared over [0, π/2] by adaptive quadrature,
  with relative tolerance 1e−13. Rust integrates pairwise cosine terms
  analytically. Full-spectrum [0, π] gives the H-step decomposition.
  Results distinguish variance relative to the full horizon, normalized
  generalized contributions relative to all frequencies, and shares
  rescaled separately within each band. Overlapping bands are allowed.
* Impact targets multiply structural response columns only. Negative
  targets change direction. Historical shocks, shares and spectra retain
  the original structural scale. Cumulative responses include impact.

## Uncertainty controls and limits

The Gaussian control fits a two-series VAR(1) with intercept on 16 rows.
R uses `lm.fit`, a conditional ML divisor of 15, the Kronecker slope
covariance and the three unique Gaussian covariance moments. A central
difference of 1e−5 gives the cumulative response and FEVD Jacobian.
A second control takes a 1e−6 difference after forcing the second
response to shock one to −0.25. This verifies uncertainty in the
normalizing coefficient. Rust propagates analytic derivatives. Central
95% bounds are pointwise, with unconstrained Gaussian FEVD endpoints.
This option requires a stable Cholesky fit.

The scalar no-intercept AR(1) has fitted slope zero, conditioning level
one and eight balanced unit residuals. Normalizing impact to one gives
cumulative responses 1, 1+φ and 1+φ+φ². The offline script enumerates
all 256 sign histories for iid and wild resampling, and all 2,401 choices
of four length-two moving blocks from seven complete windows. Two sign
histories and 17 block histories produce zero residual variance. The
conditional 7.5% and 92.5% quantiles among nonsingular draws are
(1,0.5,0.75) and (1,1.5,1.75) for both laws. Tests use seed 75312,
PCG stream 1 and 4,096 iid, 4,096 wild and 16,384 block attempts.
For iid and wild resampling the closest empirical CDF boundary is
28/254, with a gap of 0.03524 from 0.075 and approximate Monte Carlo
standard error 0.00491 at 4,064 expected nonsingular refits. For blocks
the closest boundary is 2,184/2,384, with a gap of 0.00889 from 0.925
and standard error 0.00217 at 16,268 expected nonsingular refits.
These use the binomial standard error at each boundary. The fixed
seed checks discrete population quantiles and explicit rejection
accounting. No coverage probability is inferred from this test.

A second test supplies the first equation's independently fitted R
residuals as the instrument. With an intercept, paired resampling and
refitting preserve the first covariance direction because fitted
regressors are orthogonal to every new residual. The first equation's
one-step target share is one under iid, wild and block resampling.

The [Kilian bootstrap correction](https://ocw.mit.edu/courses/14-384-time-series-analysis-fall-2013/1af8ce2bbbb793e313ddb06f3bed048f_MIT14_384F13_rec5.pdf)
uses the shared reduced-form pilot, with a common bias estimate and
stationarity shrinkage on stable fits. The integration control uses
32 pilots, 16 second-stage attempts and three accepted rotations per
identified refit. The sign and impact-zero restrictions imply exact
impact and share bounds. This controls nesting and repeatability.
The numerical coefficient correction is covered with the reduced-form
tests. Structural percentile bands pool complete reidentified paths,
applying scaling and cumulation before empirical quantiles. The original
point estimate remains unadjusted. Supplied factors cannot be reidentified
after resampling. Weak-proxy conditional ratio sets are reported separately
from the percentile intervals. The [pinned Julia study](../../../../goldens/data/econ/julia/series.md)
checks recursive impact and variance shares only.
