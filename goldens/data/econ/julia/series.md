# Stage 9 Julia reference cases

[series_check.jl](series_check.jl) uses the [pinned Julia project](README.md#reproduction).
Run `mise run --tool julia@1.13.5 econ-julia-test --stage 9` from the
workspace root. All 100 assertions in this script passed with Julia 1.13.5
and MacroEconometricModels 2.1.0. The panel case uses Rscript and jsonlite
to read the same input as Rust. Each case calls public Julia methods and
uses an independent reference. The Julia checks compare the returned
fields directly, with exact choices and shapes and an absolute bound per
numeric entry.

The filter cases also require `ArgumentError` for a negative HP penalty,
zero fixed passes and a one-period lower Baxter–King bound.

| Case | Quant and reference | What is compared |
| --- | --- | --- |
| 9.1 · D036 | [HP tests](../../../../finstack-quant/econ/tests/series/hp.rs) and [dense R solve](../../../../finstack-quant/econ/tests/reference/hp.R) | Five levels including both endpoints, penalty one. Compare trends and cycles after one and two passes to 2e−13 for solver roundoff. |
| 9.1 · D033, D035 | [Filter tests](../../../../finstack-quant/econ/tests/filters.rs) and [R projection and quadrature](../../../../finstack-quant/econ/tests/reference/filters.R) | Hamilton coefficients and five residuals to 2e−12 for regression roundoff. The four interior Baxter–King cycle estimates allow 2e−13 for convolution and quadrature. Julia ranges are one-based row positions. |
| 9.1 · D037, E078 | [Calendar checks](../../../../finstack-quant/econ/tests/series/correlogram.rs) and [dense R weights](../../../../finstack-quant/econ/tests/reference/hac_windows.R) | Both centered two-column long-run covariances on seven consecutive observations. Compare all four entries per kernel to 1e−13 with bandwidth three and no prewhitening. |
| 9.1 · D038–D039 | [Spectral tests](../../../../finstack-quant/econ/tests/series/spectrum.rs) and [quadrature pair](../../../../finstack-quant/econ/tests/reference/spectrum.md) | Compare frequencies, density, phase in both directions, coherence and gain to 2e−12. Require Julia's warning about a single segment. |
| 9.2 · D040 | [Root tests](../../../../finstack-quant/econ/tests/roots.rs) and [arch 9.0.0 controls](../../../../finstack-quant/econ/tests/reference/roots.md#deterministic-numerical-controls) | ADF with intercept and one lagged difference and trend KPSS with Bartlett bandwidth two. Allow 2e−12 for the small least-squares solves. Probability laws are outside this comparison. |
| 9.3 · D047 | [Cointegration tests](../../../../finstack-quant/econ/tests/coint.rs) and [R regressions](../../../../finstack-quant/econ/tests/reference/coint.R) | Engle–Granger with level intercept and no residual augmentation. Use the [2e−8 regression tolerance](../../../../finstack-quant/econ/tests/reference/coint.md#independent-controls). |
| 9.4–9.5 · D054, D057 | [Dated tests](../../../../finstack-quant/econ/tests/dated.rs) and [R quarterly study](../../../../finstack-quant/econ/tests/reference/dated_systems.R) | Check both BIC selections and all 2025Q1 and Q2 output and orders forecasts. The cyclical levels use a VAR with intercept. The linked levels use rank one and Johansen case III. Allow 1e−9 for factorization and eigenvector roundoff. |
| 9.6 · D059–D060 | [Shock tests](../../../../finstack-quant/econ/tests/shocks.rs) and [R Gaussian study](../../../../finstack-quant/econ/tests/reference/shocks.R) | Compare Cholesky impact and both matrices of variance shares on the 16-row estimation sample. Allow 1e−11 for least-squares and covariance factorization. The uncertainty bands require a separate comparison. |
| 9.7 · D069, E091 | [SVARMA tests](../../../../finstack-quant/econ/tests/svarma.rs) and [R controls](../../../../finstack-quant/econ/tests/reference/svarma.R) | Check scalar and conjugate root flips, reciprocal covariance, both trimmed shock paths, mixed roots, all twelve mixed shock entries and exclusion of near-unit roots. Compare the two sufficient-information F tests and tails to 1e−9, the same bound as the shock and root controls. |
| 9.8 · D073 | [Projection inputs](../projections.R) and [Quant projections](../../../../finstack-quant/econ/src/projections/study.rs) | Compare horizon sample sizes exactly, slopes and White HC0 variances to 2e−9 for the regression solves. |
| 9.8 · D076 | [Panel tests](../../../../finstack-quant/econ/tests/panel_var.rs) and [R controls](../../../../finstack-quant/econ/tests/reference/panel_var.R) | Eight entities, ten dates and one lag. Compare the first Wald statistic, mean Wald, standardized and finite-time adjusted statistics to 2e−9. Require no skipped units. |
| 9.9 · D078 | [Accuracy tests](../../../../finstack-quant/econ/tests/accuracy.rs) and [R scores](../../../../finstack-quant/econ/tests/reference/accuracy.R) | Compare MAE, RMSE, MAPE, sMAPE, MASE, Theil U1 and the three MSE proportions to 2e−12 for reductions. The training scale uses only the two levels available at the first cutoff. |

## Conventions and reproduction

The Tukey–Hanning and quadratic spectral weights use the same scale of
four periods. Julia receives consecutive rows. Quant also checks a gap
without renumbering periods. For the four-point sine, the two nonzero
Fourier coefficients have modulus two. Julia's rectangular periodogram
reports density 1/(2π) at π/2 radians and zero at DC and Nyquist.
Quant reports one-sided power 0.5 at 0.25 cycles per period. The first
Julia argument is the input, corresponding to Quant's `other`. Phase
is −π/2 for sine relative to cosine and +π/2 in reverse. Julia returns
zero gain and coherence at zero power where Quant withholds both.

The reciprocal filter uses impact 0.5 and innovation variance 0.25.
Compare positions 2 through 7 of the eight-row scalar series. The mixed
case uses all six rows. Julia tests a system jointly, so each call uses
one shock and the same single factor series. Its centering and rescaling
preserve the intercept regression's F statistic for the two lag terms.

With Quant installed, replay the [complete projection](series_check.py) using
`uv run --no-sync python goldens/data/econ/julia/series_check.py`.
For the complete projection, use the first `x` and `y` vectors in
[projections.R](../projections.R) in their original order with dates
1 through 20. The existing `linear0` case skips date eight and has
different horizon samples. The installed Quant wheel's `econ.projections`
matched all three slopes, diagonal covariances and row counts with
`method="linear"`, `inference="white"`, one lag, horizons 0–2,
`cumulative=False` and level 0.95. Each row contains the date as
`period`, x as `shock` and y as `outcome`. To reproduce the fixed targets
offline, run the following R worksheet after defining x and y.

```r
options(digits = 17)
for (h in 0:2) {
    i <- 2:(length(x) - h)
    A <- cbind(1, x[i], y[i - 1], x[i - 1])
    fit <- lm.fit(A, y[i + h])
    s <- qr.solve(A, diag(length(i)))[2, ] * resid(fit)
    print(c(fit$coefficients[2], crossprod(s)))
}
```

The six matched forecasts use the small model. Mean error has opposite
sign conventions, and Quant's U2 uses named releases at each issue date.
Neither is included in the common metrics. Julia receives an already
matched archive. Release selection stays with Quant. These comparisons
do not establish equivalence for every estimator, default or interval.
