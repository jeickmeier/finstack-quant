# ARDL, NARDL and MIDAS · 2026-12-29

S9.3 D051, D052, D053 and E118. Quant 0.11.0 development targets the
[Julia 2.1.0 inventory](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The [public API](https://api.friedman.jp/MacroEconometricModels.jl/stable/api/timeseries/)
informed scope only. Its live documentation can move independently of the pin.
All series below are original synthetic observations. Rust and Python use
`ardl_bounds` and `midas`. The WASM facade uses `ardlBounds` and `midas`.

## Conditional level relationships

[Pesaran, Shin and Smith](https://doi.org/10.1002/jae.616) distinguish five
deterministic cases. The full regression has dependent variable Δy, lagged
outcome level, driver levels, p−1 lags of Δy, and q changes of each driver
starting at lag zero. For q=0 the corresponding level is current and there
are no changes. Every ARDL candidate uses the same window after the maximum
requested lag, with an explicit per-driver grid. AIC, BIC and Hannan–Quinn
count one variance parameter. Ties retain request order. The constant
precedes slopes, the optional trend counts periods from zero. The shared
error-correction row is also used by panel ARDL. The separate forecasting
ARDL continues to require stable dynamics. Here unstable conditional fits
carry a warning since filtering them out would alter the null.

The F null includes y and all driver levels plus the case-specific term
below. Only cases I, III and V have a signed lagged-y t reference.
[ARDL F conventions](https://rdrr.io/cran/ARDL/man/bounds_f_test.html)
and [t conventions](https://rdrr.io/cran/ARDL/man/bounds_t_test.html)
use the same deterministic restrictions. The nine-row ARDL(1,1) example
gives these independent QR comparisons with nested RSS in R 4.6.1.

| Case | Deterministic terms | Extra null restriction | F | t |
| --- | --- | --- | ---: | ---: |
| I | None | None | 28.28631987 | −6.05275946 |
| II | Constant | Constant | 15.78990998 | — |
| III | Constant | None | 16.56451836 | −5.53828419 |
| IV | Constant and trend | Trend | 10.24944554 | — |
| V | Constant and trend | None | 15.33862799 | −1.55743867 |

Critical pairs are ordered I(0), I(1), with a right tail for F and left
tail for t. Equality or an intermediate statistic is inconclusive.
Known I(2) data are rejected. No integration order is inferred. Ordinary
regression p-values in the nested ECM use classical independent errors
and do not serve as bounds probabilities.

- `critical` accepts matched external reference pairs. For illustration
  the single-driver case III uses 5% PSS asymptotic points 4.94, 5.73
  and −2.86, −3.22. The ten levels give long-run slope 1.1209689517368582.
  A different y gives F 5.15715949 and t −3.00426877 in the intermediate region.
- `asymptotic` is a simulation approximation. The independent
  [table generator](distributed_critical.R) uses 50,000 draws of length
  1,000, seed 391027, normal innovations, one to ten drivers and 10%, 5%
  and 1% tails. Project a random walk change on its own lagged level,
  deterministic terms and independent stationary or random-walk drivers.
  The null has no nuisance lags. QR-equivalent Gram factorizations give
  all nested cases. The stationary t limit is invariant to the number
  of stationary drivers, so its quantiles are averaged over those counts.
  Case III at 5% and k=1 gives 4.980, 5.745 and −2.875, −3.228. The
  three-decimal table has sampling error and can change borderline decisions.
- `simulation` uses the actual selected lag specification and effective
  row count, or an explicit replacement size. Paired PCG64 innovations
  drive independent Gaussian outcome and driver paths. The outcome starts
  at zero. Stationary drivers are iid and integrated drivers accumulate
  the same draws. Test statistics use residual degrees of freedom.
  Quantiles use linear interpolation, tails use inclusive counts plus
  one divided by replications plus one. At least ten expected observations
  per tail are required. Crossed simulated bounds fail explicitly.
  A separate 30,000-draw R experiment at T=40 with seed 38190 and case III
  gave F points 5.2470 and 6.1437, t points −2.9148 and −3.2966.
  For the 4,999-draw Rust control the absolute tolerances 0.85 for F and
  0.25 for t allow Monte Carlo tail variability across generators.

Long-run slopes divide the negative level coefficients by adjustment.
Adjustment within √ε times one plus the sum of absolute AR coefficients
is unresolved. Delta errors and asymmetry tests condition on the chosen
order. Level and change predictions are evaluated separately on the
common rows. The independent hand example has AR coefficient 0.5 and
driver coefficients 0.3, 0.1. The first four step effects are 0.3,
0.55, 0.675 and 0.7375 and the steady response is 0.8.

[Shin, Yu and Greenwood-Nimmo](https://doi.org/10.1007/978-1-4899-8008-3_9)
motivate signed partial sums. Each requested driver splits at the first
row into cumulative positive and negative changes beginning at zero.
The two level slopes retain their signs. The reported negative-step path
uses a signed −1 change. In the R control the long-run slopes are
2.53181624 and 4.60989442. Replacing both level terms by x in the
restricted equation gives F 0.96738698. Replacing the two changes gives
F 1.09708910. Joint symmetry gives F 2.12959110. The common denominator
makes the level restriction linear. Partial sums are dependent, so the
expanded-driver null simulation requires caution.

## Release-aligned MIDAS

[Ghysels and colleagues, technical appendix](https://www.hec.ca/finance/seminaires/Ghysels.pdf#page=39)
describe mixed-frequency weight families. Each anchor explicitly locates
the newest high-frequency observation used for one low-frequency target.
Use the intended horizon when choosing anchors. Lags step backwards by
integer ordinals, selecting the last version published by the common
cutoff. Missing releases fail, and visible outcomes must form a prefix.
No revision published later can change that forecast. In the small
unrestricted example six rows yield coefficients 1.02040816 and
−0.18367347, newest first, and forecast 2.06122448979592.

The larger control has 68 high-frequency levels and 30 outcomes, one
autoregressive lag, six high-frequency lags and two forecast anchors.
Polynomial Almon includes power zero. Exponential Almon normalizes
exponentials of the nonconstant powers. Both use a lag grid from zero
to one. Beta kernels use the interior grid (lag+1)/(K+1). Beta3 adds
a common shift above −1/K to normalized weights and renormalizes the
result. This permits signed weights. Shape estimation profiles out the
linear coefficients by OLS and searches from three deterministic starts
by BFGS. The result is local. Classical lag errors use the full local
Jacobian, including the estimated shape and scale.

| Family | RSS | First forecast | Second forecast |
| --- | ---: | ---: | ---: |
| Polynomial Almon | 1.27386220 | 6.73430697 | 9.13062710 |
| Exponential Almon | 0.30343099 | 6.95775203 | 9.19477396 |
| Beta | 0.56810889 | 6.76762721 | 9.12122695 |
| Beta3 | 0.24597231 | 6.94447412 | 9.17568444 |

Direct lead h uses the first outcome lag at h, followed by older lags.
Unavailable lagged outcomes use prior forecasts. Intervals assume
independent homoskedastic innovations and fixed drivers. The prediction
variance includes propagated innovation responses and the local forecast
gradient against coefficient covariance. For polynomial Almon, lead one
gives second-step standard error 0.28746165. At lead two the first
forecast is 6.47273782 with a 90% interval [5.87555076, 7.06992489].
Overlapping direct errors can violate independence. The intervals make
no simultaneous or robust coverage claim.

## Reproduction and limits

From the workspace root run `Rscript --vanilla finstack-quant/econ/tests/reference/distributed.R`
for the [independent controls](distributed.R). The [Rust tests](../distributed.rs)
use fixed inputs and targets. QR versus SVD comparisons allow 1e−10 absolute
error. Distinct BFGS parametrizations allow 2e−6 for slopes and forecasts
and 1e−9 for the stationary objective. Regenerate the large-sample table
with `Rscript --vanilla finstack-quant/econ/tests/reference/distributed_critical.R`
then `rustfmt --edition 2024 finstack-quant/econ/src/distributed/critical.rs`.

| SHA-256 | File |
| --- | --- |
| `16a1c1beba795f10cb2e7113332af27b74e2b2efc4a78788b663bd1731a9e146` | distributed.R |
| `c329ae638953b90ce90984e61d099ccf8f6fc0829785fd90b2149450990d67aa` | distributed_critical.R |
| `8d6b5f9b797de4c369825ad47dca24c18b5bfa3a3a184fbdd711eb7fab6e3a97` | critical.rs |

The ten Rust distributed-lag tests and nine panel ARDL tests passed on
2026-12-29. An isolated rerun of the R table generator reproduced
`critical.rs` byte for byte after formatting. Both the Python wheel and
the Node WASM facade matched independent targets for all five deterministic F
statistics, case III simulated and table critical points, joint NARDL
symmetry, all five MIDAS families and the lead-two prediction limits.

The local R library lacks CRAN ARDL. The independent base-R comparison
covers the matched null regressions and simulation assumptions. Direct
CRAN ARDL and pinned Julia executions remain open. The selected models
provide point step paths without bootstrap bands. Published host examples
cover case III and unrestricted MIDAS.
