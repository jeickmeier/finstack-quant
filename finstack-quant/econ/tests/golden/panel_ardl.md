# Panel ARDL · 2026-12-29

Quant 0.11.0 development, S8.5 D014 and E119. The
[pinned Julia chapter](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/regression/pooled_mean_group.md)
and [public API](https://api.friedman.jp/MacroEconometricModels.jl/stable/api/timeseries/#MacroEconometricModels.estimate_pmg)
set the comparison scope. The public API can move independently of the pin.
The [Rust tests](../panel_ardl.rs) use original synthetic data.
The public Rust and Python operation is `panel_ardl`, exposed as
`econ.panelArdl` in JavaScript.

## Equations and reporting

[Pesaran and Smith](https://doi.org/10.1016/0304-4076%2894%2901644-F)
motivate averaging heterogeneous long-run effects. The pooled estimator
follows [Pesaran, Shin and Smith](https://doi.org/10.1080/01621459.1999.10474156).
Each entity contributes a first-difference equation on complete calendar
windows of length 1 + max(p,q). Period jumps restart the available history.
Outcomes and drivers arrive in levels. For q positive, the adjustment
multiplies lagged y less lagged x times the long-run vector. With q zero
the relation uses current x. Short-run columns are p−1 lagged changes of y,
then q changes of each driver starting at lag zero in lag-major order.
The optional linear trend counts periods since the entity's first date.
Each unit must support an unrestricted fit with positive residual degrees
of freedom and nondegenerate innovations.

| Method | Pooling | Long-run sampling covariance |
| --- | --- | --- |
| MG | Equal-weight mean of unrestricted unit ratios | Sample covariance of ratios divided by unit count |
| PMG | Common long-run vector with unit adjustment, short-run slopes, constants and variances | Inverse Gaussian information after projecting out unit-specific nuisance slopes |
| DFE | Common slopes and variance with optional unit constants | Delta method with entity CR1, counting the full absorbed rank |

MG and DFE divide the negative level coefficients by the adjustment.
Absolute adjustment at or below √ε prevents a ratio, with no unit deleted.
PMG profiles the conditional Gaussian likelihood over unit equations.
The starting point has the best likelihood among the mean group vector
(or zero when unavailable) and up to eight unit vectors. Scoring uses
the projected level derivatives divided by the unit residual RMS.
Backtracking preserves nondecreasing likelihood. The relative step
criterion scales a slope near zero by the reciprocal maximum absolute
standardized derivative for that column. Convergence is local. A stalled
search or exhausted iteration budget retains the last iterate and omits
its inference. Unit companion
roots on or outside the stability boundary generate warnings.
No unit-root or cointegration test follows from a fit.

The [Hausman comparison](https://doi.org/10.2307/1913827) uses the
unrestricted MG covariance less the restricted covariance on identical
windows. The chi-square upper tail uses the number of drivers under the
efficiency null. Quant requires a positive definite difference and
suppresses the test with a warning otherwise. The Julia manual describes
a generalized inverse. Quant reports the comparison as part of the
restricted fit, accepts one labelled row specification and asks explicitly
for the order, trend and estimator. The PMG defaults are 200 steps and
relative tolerance 1e−8. These choices and the projected-information
covariance require alignment before direct Julia comparisons.

## Independent checks

Run `Rscript --vanilla finstack-quant/econ/tests/golden/panel_ardl.R`
from the workspace root. The [offline script](panel_ardl.R) uses R 4.6.1
and jsonlite 2.0.0. No reference program runs during Rust tests.

| Three entities, ten dates, ARDL(1,1), unit intercepts | Long-run slope | Variance of slope | Conditional log likelihood |
| --- | ---: | ---: | ---: |
| MG, also the host example | 1.2798997775502625 | 0.1429704917438444 | −33.62866779757363 |
| PMG | 1.939814299567224 | 0.0146554917987765 | −40.04371910185414 |
| DFE | 1.3422395727361316 | 0.2186229249674656 | −49.1772232099841 |

R fits the unit models by QR and the DFE model with explicit indicators,
using the entity score sandwich times (3/2)(26/21). Brent maximization
on [−1,4] yields PMG versus MG χ²(1) 3.39389141219116 with p-value
0.06543833781625023. Unit three has positive adjustment 0.08139624.
The DFE comparison is undefined due to a negative covariance difference.
A rescaling of x by 10¹⁰ divides the slope and its absolute tolerance
by 10¹⁰ and leaves the likelihood unchanged. Additional R controls remove
period five from one entity and fit an ARDL(2,0) directly in levels.

Hand check for weak adjustment with p=1, q=0 and no constant uses y
(0,2,4,3,3,3) and x (1,1,1,4,2,3). The five responses (2,2,−1,0,0) are
orthogonal to both lagged y and current x, so the adjustment vanishes.
The test checks missing ratios and the warning. Other cases exercise
duplicate keys, unsupported and oversized lags, nonfinite data,
invalid dimensions, rank loss and a single PMG step.

The [second fixture](panel_ardl.json) has six entities and forty dates
each with two drivers, p=2 and q=2. R uses seed 817 to construct the
fixed input, independent BFGS optimization and a 44-column Jacobian
including all nuisance parameters. The leading block of its inverse
cross-product checks the full long-run covariance, including both
off-diagonal entries.

Direct fit comparisons use absolute tolerance 1e−10 for QR versus SVD
roundoff. The iterative fits allow 2e−7 for differences in optimization
and 2e−6 for the propagated Hausman statistic. Log likelihood is stationary
at the optimum, allowing tighter absolute tolerances of 1e−10 on 27 rows
and 1e−9 on 228. Row masks, labels and validation outcomes are exact.

| SHA-256 | File |
| --- | --- |
| `226d43c43abd466b6f3330e6aff6a35ecf4866b73fcc99abe232fe937facc94c` | panel_ardl.R |
| `38cb1c0caf1b131bc5c16f13fd2730a9aac00fac7e3e4b3dfd0c90fd46c458c7` | panel_ardl.json |

## Verification and remaining comparisons

R regeneration on macOS arm64 reproduced both hashes. All nine Rust
panel ARDL tests passed, including the scaled-driver convergence check. The
[Python](../../../../finstack-quant-py/tests/test_econ_empirical.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs)
controls use the three-entity MG example and a rejected p=0. Additional
development checks through CPython 3.14.9 and the Node 24.14.0 facade
passed the three methods' slopes and covariance, the PMG Hausman statistic,
the two-driver PMG slope vector, covariance and likelihood, and p=0
validation. On both hosts the two-driver fit took 18 steps and returned
log likelihood −413.5495680767409. Rescaling the single driver retained
eight PMG iterations and gave slope 1.9398143087600846e−10.

The pinned Julia observation remains open because the local depot lacks the runtime
and package sources. Compare the same observations through both the
vector and labelled panel forms of `estimate_pmg`. Request p=q=1 and
`:constant` with each of `:mg`, `:pmg` and `:dfe`. Compare
`test_hausman` with MG as the second argument. For the two-driver case,
align p=q=2 and retain the x, z column order. Quant's `linear` option
corresponds to Julia's `:trend` when fitting the ARDL(2,0) example.
Browser and installed-release qualification remain separate.
