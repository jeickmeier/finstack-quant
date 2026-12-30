# Stage 9.8 · Panel and quantile VARs · 2026-12-29

Quant 0.11.0 development. D076, D077, E047, E069 and E082 cover
`panel_var`, `panel_causality` and `quantile_var`. The catalogue target is
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The [integration checks](../panel_var.rs) use fixed independent values.

## Reference and tolerances

Run `Rscript --vanilla finstack-quant/econ/tests/reference/panel_var.R` with
R 4.6.1, Matrix 1.7-5 and jsonlite 2.0.0. The [reference](panel_var.R)
has SHA-256 `df60d424cc044b8409398053d99abab826a747b535a558996b6a4bd5e69ebcf7`.
The [original input](../data/panel_var.json) has SHA-256
`8f8f7aa84601e81b42c77999b52b16fe17b293660b728c81c2cd2a94c7561677`.
Eight entities have ten consecutive periods and two series each. The
host controls retain 64 transformed dates and select candidate 0, the
only model supplied. Causality returns IDs 1–8. The quantile example uses
the first entity, leaving nine fitted dates.

Counts, instrument values and calendar indices are exact. Use absolute
tolerance 2e-9 across dense normal equations and whitened solves, 2e-7
for the finite-difference Windmeijer derivative and dependent statistics,
and 2e-6 for quantile coefficients, paths and shocks. The last allowance
covers optimization and propagation error relative to exhaustive vertex
enumeration on integer data. No reference calculation runs in a Rust test.

## Panel dynamics

The [panelvar manual](https://rdrr.io/cran/panelvar/man/pvargmm.html)
and [Sigmund and Ferstl](https://doi.org/10.1016/j.qref.2019.01.001)
describe the target transformations and diagnostics.

- At dates 3–10, both series use their own and each other's lag. Instruments
  are levels at lags 2–3, with zero padding before lag 3 becomes available.
  The first two collapsed rows are (−5, 0, 0, 0) and (−1, 5, −5, 0).
  The four-period control instead uses separate columns per date and lag,
  six columns for two dates. Gaps restart every lag and deviation.
- The initial weight uses DD′ for differences. A normalized Helmert row
  contrasts t−1 against the mean from t through the run end, giving identity
  noise covariance. Both transforms use identical calendar keys. The
  optional level block uses lagged changes, identity initial covariance and
  no common intercept. Mean stationarity and valid initial conditions are
  additional assumptions. Each equation's two-step weight uses the joint
  issuer scores across all retained dates and blocks.
- R uses explicit dense difference and Helmert matrices. A centered
  derivative at step 1e-5 checks the analytic correction. The first system
  equation yields slopes −0.13447470751 and 0.14847248086, corrected errors
  0.19464998475 and 0.30416896584, Hansen J 6.71388729883 on four degrees
  of freedom, and first-difference serial statistics −1.78377405 and
  −0.60699204. Forward deviations still use differenced errors for these
  diagnostics. Conditional Granger tests exclude all lags of the predictor
  under the fitted equation's issuer covariance.
- Andrews–Lu scores sum the individual efficient criteria and subtract
  penalties per overidentifying restriction. AIC uses 2, BIC uses log N
  and HQ uses 2.01 log log N, where N counts issuers. The lag 1 versus 2
  comparison shares 56 dates. The respective BIC scores are −5.23642529
  and −4.00501998. Correlated equations preclude treating the sum as a
  joint Hansen test. Each equation reports its own test.
- Serially independent innovations imply covariance equal to half the
  second moment of differenced residuals. Cholesky innovations use input
  order. Generalized responses use covariance columns divided by marginal
  standard deviations. FEVD accumulates squared orthogonal responses through
  step h−1. Each bootstrap row is an explicit full-issuer resample. For
  (1, 1, 3, 4, 5, 6, 7, 8) the first response to the first orthogonal shock
  at step one is −0.56269897002. Draws condition on selected lag and moment
  windows. Singular draws fail the request.
- The separate [Dumitrescu–Hurlin test](https://rdrr.io/cran/plm/man/pgrangertest.html)
  uses classical bivariate regressions with constants. Each Wald statistic
  has reference moments from p times F(p, T−3p−1). For a predicting b,
  W-bar is 3.28634403445 and the finite-time standardized statistic is
  1.50637755561. Unequal series lengths suppress the large-time statistic.
  Cross-sectional independence is required.

## Recursive quantiles and remaining evidence

Each equation conditions on a constant, all lagged series and preceding
current series. The offline reference enumerates every full-rank regression
vertex and minimizes check loss. Three fitted crossings remain for
probabilities 0.25, 0.5, 0.75. Inverting the unit triangular contemporaneous
matrix yields a median impact of 0.80540540541 on b from a one-unit
structural shock to a. Reversing the recursive order gives an impact of
1.08823529412 on a from a unit shock to b. Iterating a fixed conditional
quantile gives a scenario rather than a marginal multistep quantile.

Appending `--panelvar` to the R command requests a one-step collapsed
first-difference package comparison. The [verified panelvar source](../../../../goldens/data/econ/stage9_packages.md)
matched all four coefficients. The [pinned Julia checks](../../../../goldens/data/econ/julia/series.md)
reproduced the one-lag heterogeneous causality statistics. The installed
package comparison remains open. The GMM
fits use equation-specific weights and provide no cross-equation joint
Wald inference.
