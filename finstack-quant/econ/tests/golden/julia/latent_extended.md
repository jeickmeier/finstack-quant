# Stage 10 Julia comparisons

Run `mise run econ-julia-test --stage 10`. The
[extended study](latent_extended_check.jl) uses the [pinned public API](README.md#reproduction).
Its Julia execution is pending. Independent base R worksheets and analytical
controls supply fixed targets. The study compares unmodified outputs, with
absolute tolerances in the units of each field. Discrete choices and seed
replay comparisons are exact.

| Case | Reference and limits |
| --- | --- |
| 10.1 · Filtering | [Riccati roots](../linear_states.md) from [base R](../linear_states.R). Compare prediction and filtering variances, the contemporaneous gain and the closed-loop root in [both scalar cases](../../linear_states.rs). Allow 2e−11 for matrix factorization. The prediction gain differs from the contemporaneous gain when the shocks correlate. |
| 10.2 · Fractional memory | [Frequency-domain controls](../fractional.R) and [shared sample](../../fractional.rs). Julia GPH counts retained frequencies. Quant's upper bin stays at five with or without trimming. Bins 1–5 and 2–5 have different slopes and standard errors. Allow 2e−12 for FFT and regression roundoff. The untrimmed Whittle fit allows 1e−7 for bounded scalar minimization and 4e−7 for the normal tail, accounting for the inverse standard error. The Julia Whittle call has no trim argument. |
| 10.3 · Quarterly X-11 | Use the 24 levels in [seasonal.R](../seasonal.R) and the seasonal random walk in [seasonal.rs](../../seasonal.rs). The offline R control is `mean(diff(x, lag=4)^2)` on levels and logs. Allow 2e−12 for summation and log roundoff. Check the order, actual method, scale, outlier count and complete finite components. Julia estimates variance, while the fixed Quant example supplies it. Printed trend and adjustment paths still need endpoint reconciliation and an external Census comparison. |
| 10.4 · Threshold | [Tied-driver example](../../regimes.rs). Both four-row groups contain two observations each at the group mean plus or minus 0.5. Check cutoff, counts, intercepts and residual sum of squares. Use the Rust tolerances of 1e−12 for means and 1e−11 for the residual sum. Bootstrap inference is outside this case. |
| 10.5 · Variance diagnostics | The [Engle–Ng regression](../diagnostics.md) uses the [same twelve standardized shocks](../../diagnostics.rs). Check three restrictions and the joint statistic over eleven aligned observations to 2e−12 for least-squares roundoff. |
| 10.6 · Stochastic volatility | Julia rejects the five-row [Quant replay case](../../posterior.rs). The [400 returns](../conditional_variance_returns.txt) exercise Gaussian, leverage and Student-t sampling. Require identical paths and parameter draws across two runs of each specification with seed 19. |
| 10.7 · Bayesian VAR | Use the [twelve bivariate observations](../../bayesian_var.rs). Julia uses its diffuse prior. Require exact coefficient and covariance replay with seed 314 for direct and thinned Gibbs draws. The Quant Gibbs example has an explicit normal inverse-Wishart prior. These two simulation studies establish repeatability within Julia only. Their small draws do not establish posterior accuracy or common random streams. |
| 10.8 · Static factors | [Bai–Ng reference](../factor_models.R) for the [paired impulse panel](../../factor_models.rs). The dominant axis is the first coordinate. Check all three selected ranks, the unscaled projection, orthogonal residuals and per-column R². The 2e−12 allowance covers eigensolver roundoff. Julia considers ranks one and two here. Quant also considers rank zero. |

## 10.9 · The unpublished target

Use the [18-month archive](../../../schemas/econ/1/vintage_bridge_spec.schema.json)
at days 500 and 520. The latter includes the month-12 orders revision and
both month-17 releases. Both matrices leave the last quarterly outcome
missing. The [Julia bridge](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/multivariate/nowcast/bridge.jl)
fills the target column too. At each cutoff the filled outcome is 12.
It therefore enters the last fitted row. The [Quant bridge](../vintage_bridge.R)
fits on five published outcomes, uses lagged readings and leaves its
intercept unpenalized. The two results answer different questions.

The Julia-specific targets were prepared separately with base R 4.6.1.
Use quarterly average regressors with zero lags. For the early sample the
quarterly sums of orders are (7, 5, 0, 9, 1, 1) and of survey readings
(5, 0, −11, 6, −7, −5). Late sums are (7, 5, 0, 9, 1.5, 3) and
(5, 0, −11, 6, −7, −4). Divide each series by three. Use
`lm.fit` with an intercept, each indicator separately and both together.
Append 0.001 times the identity to each design and zeros to the responses
(15, 9, 13, 13, 12, 12) to include the 1e−6 penalty on every coefficient.
Take the median of the three fitted values in each quarter. Independent QR
and normal-equation solutions allow 2e−11 in growth percentage points.
The Julia script checks all six medians at each cutoff and preserves the
original missing entry separately from the filled value. The published
[forecast scores](../2026-12-29-stage10.md#quarter-end-forecast-archive)
continue to use Quant's own information set.
