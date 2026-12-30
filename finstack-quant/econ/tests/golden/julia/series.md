# Stage 9 Julia reference cases

[series_check.jl](series_check.jl) uses the [pinned Julia project](README.md#reproduction).
The Julia run is pending. Each case calls public MacroEconometricModels
methods on the observations used by a Quant integration test. Both suites
use a common independent reference. The Julia checks compare the returned
fields directly, with exact choices and shapes and an absolute bound per
numeric entry.

The filter cases also require `ArgumentError` for a negative HP penalty,
zero fixed passes and a one-period lower Baxter–King bound.

| Case | Quant and reference | What is compared |
| --- | --- | --- |
| 9.1 · D036 | [HP tests](../../series/hp.rs) and [dense R solve](../hp.R) | Five levels including both endpoints, penalty one. Compare trends and cycles after one and two passes to 2e−13 for solver roundoff. |
| 9.1 · D033, D035 | [Filter tests](../../filters.rs) and [R projection and quadrature](../filters.R) | Hamilton coefficients and five residuals to 2e−12 for regression roundoff. The four interior Baxter–King cycle estimates allow 2e−13 for convolution and quadrature. Julia ranges are one-based row positions. |
| 9.2 · D040 | [Root tests](../../roots.rs) and [arch 9.0.0 controls](../roots.md#deterministic-numerical-controls) | ADF with intercept and one lagged difference and trend KPSS with Bartlett bandwidth two. Allow 2e−12 for the small least-squares solves. Probability laws are outside this comparison. |
| 9.3 · D047 | [Cointegration tests](../../coint.rs) and [R regressions](../coint.R) | Engle–Granger with level intercept and no residual augmentation. Use the [2e−8 regression tolerance](../coint.md#independent-controls). |
| 9.4–9.5 · D054, D057 | [Dated tests](../../dated.rs) and [R quarterly study](../dated_systems.R) | Check both BIC selections and all 2025Q1 and Q2 output and orders forecasts. The cyclical levels use a VAR with intercept. The linked levels use rank one and Johansen case III. Allow 1e−9 for factorization and eigenvector roundoff. |
| 9.6 · D059–D060 | [Shock tests](../../shocks.rs) and [R Gaussian study](../shocks.R) | Compare Cholesky impact and both matrices of variance shares on the 16-row estimation sample. Allow 1e−11 for least-squares and covariance factorization. The uncertainty bands require a separate comparison. |
| 9.9 · D078 | [Accuracy tests](../../accuracy.rs) and [R scores](../accuracy.R) | Compare MAE, RMSE, MAPE, sMAPE, MASE, Theil U1 and the three MSE proportions to 2e−12 for reductions. The training scale uses only the two levels available at the first cutoff. |

The six matched forecasts use the small model. Mean error has opposite
sign conventions, and Quant's U2 uses named releases at each issue date.
Neither is included in the common metrics. Julia receives an already
matched archive. Release selection stays with Quant. The new cases do
not cover 9.7 separation or 9.8 projection methods.
