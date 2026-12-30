# Stage 8 Julia controls

Run `mise run econ-julia-test --stage 8` from the workspace root.
[empirical_check.jl](empirical_check.jl) calls the public API of
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
It tests the independent targets used by Quant's Rust integration suites.
The Julia 1.13.5 replay ran on 29 December 2026. The R 4.6.1 worksheets for
spatial covariance, instruments and panels were rerun on 29 December 2026.

All numerical checks use absolute tolerance with zero relative tolerance.
The limits below follow the corresponding Rust controls. The tolerances
for small linear systems cover roundoff across factorizations. The larger
Poisson limit covers iterative convergence. Counts, labels, convergence
flags and exception types must match exactly.

| Cases | Fixed reference and checks | Absolute tolerance |
| --- | --- | ---: |
| 8.1 covariance | [Base R score products](../../../../finstack-quant/econ/tests/reference/sandwich.R) and [Rust](../../../../finstack-quant/econ/tests/sandwich.rs). One-way CR1 matches the repeated grouping case. Euclidean Bartlett radii 0.5 and 2 use distance alone. Radius 3 includes a lag-one Bartlett time kernel. All three covariance matrices must be free of eigenvalue clipping. | 2e-12 |
| 8.2 instruments | [R QR and eigenvalue controls](../../../../finstack-quant/econ/tests/reference/instruments.R) and [Rust](../../../../finstack-quant/econ/tests/instruments.rs). Check the two-treatment 2SLS coefficients, classical variances, Cragg–Donald F and Sargan statistic and tail. Compare weights, coefficients and HC1 variances for LIML, Fuller with alpha one and fixed k of 0.5. | 2e-10 |
| 8.2 SUR and 3SLS | [R Kronecker and nlme controls](../../../../finstack-quant/econ/tests/reference/systems.R), [Rust](../../../../finstack-quant/econ/tests/systems.rs) and [differences](../../../../finstack-quant/econ/tests/reference/systems.md#direct-checks-in-julia). Check both coefficient vectors, full covariance and the error covariance used for estimation across six designs. Check structural supply residuals in both 3SLS fits, invalid restrictions, row mismatches, inadequate instruments and rank loss. | 2e-10 |
| 8.4 panel | [R dummy regressions](../../../../finstack-quant/econ/tests/reference/static_panel.R) and [Rust](../../../../finstack-quant/econ/tests/static_panel.rs). Compare the between and within slopes, five entity means, 22 original rows and 16 adjacent pairs. See below for the slope difference. | 2e-10 |
| 8.5 dynamic panels | [R GMM worksheet](../../../../finstack-quant/econ/tests/reference/system_gmm.R) and [Rust](../../../../finstack-quant/econ/tests/system_gmm.rs). Twelve groups, 36 differences and lags two to four. Check the two-step slope, six or three instruments and the corrected standard error. The derivative in the reference uses central differences. | 1e-10 slope, 1e-8 error |
| 8.5 panel ARDL | [R profile and dummy fits](../panel_ardl.R) and [Rust](../../../../finstack-quant/econ/tests/panel_ardl.rs). Check three units of nine usable rows, mean group and dynamic fixed effects long-run slopes and variances, plus the mean group likelihood. | 1e-10 |
| 8.6 panel choice and attention | [Analytical controls](../../../../finstack-quant/econ/tests/reference/panel_choice.md) and [Rust](../../../../finstack-quant/econ/tests/panel_choice.rs). Conditional logit retains four switching groups and eight rows. Compare the standard error and log likelihood. For symmetric matching, compare both active alternatives, policy probabilities, information in nats and price, under both price and capacity constraints. | 1e-5 error, 1e-8 likelihood, 1e-9 policy |
| 8.6 count | [Analytical Poisson example](../../../../finstack-quant/econ/tests/limited.rs) and [iteration limits](../limited.md). Eight events over four observations give a rate of two. Doubling each exposure reduces the rate to one, preserving fitted counts. Compare the inverse-information variance and HC0 variance and reject zero exposure. | 2e-5 |
| 8.1 search and 8.7 regularization | [R and Statsmodels targets](../../../../finstack-quant/econ/tests/reference/model_search.md) and [Rust](../../../../finstack-quant/econ/tests/model_search.rs). Four BIC searches retain the intercept and x. Compare the unpenalized intercept and both slopes at lambda 0.25 for ridge, equal elastic-net mixing and lasso. | 1e-10 |
| 8.8 discontinuity | [Fixed rdrobust 2.1.2 controls](../smooth.json), [conventions](../smooth.md) and [Rust](../../../../finstack-quant/econ/tests/smooth.rs). At radii 3.5 and 4.5 compare conventional sharp and fuzzy jumps, sharp HC0 errors and the bias-corrected sharp jump for uniform and Epanechnikov kernels. | 2e-11 |

## Differences in conventions

- The [Julia k-class implementation](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/linear/iv.jl)
  uses a different classical variance formula for the k-class branch.
  The HC1 controls compare the common score convention. Classical
  covariance agreement is tested only for the ordinary 2SLS entry point.
- Julia applies affine restrictions after unrestricted iteration and
  retains the pilot covariance for single-update diagnostics. The
  [system comparisons](../../../../finstack-quant/econ/tests/reference/systems.md#direct-checks-in-julia) report both
  sets of estimates and the effect of stopping after one update.
- The [Julia first-difference regression](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/panel/estimation.jl)
  includes an intercept, producing a different estimand from Quant's
  regression through the origin. The R reference for Quant is
  1.14344262295082. The separate R reference for Julia is
  1.1550998948475288. To reproduce the latter outside the test, run
  `Rscript --vanilla -e 'source("finstack-quant/econ/tests/reference/static_panel.R"); print(coef(lm(fdy ~ fdx)))'`.
- For difference GMM, [Julia's Hansen test](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/teststat/panel/pvar_hansen_j.jl)
  rebuilds the weight from final residuals, giving J of 5.53673950247
  and 0.03331580730 before and after collapse. [Quant](../../../../finstack-quant/econ/tests/reference/system_gmm.md)
  keeps the second-step weight based on first-step residuals, giving
  5.55222086822 and 0.03332155624. Both system designs stack 72 rows.
  [Julia](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/multivariate/pvar/instruments.jl)
  adds one pooled lagged difference and a constant to the level block,
  giving eight and five instruments and slopes 0.98480022 and 1.00618978.
  The latter triggers a stability warning. Quant adds three dated
  differences or one pooled difference, giving nine and four instruments
  and slopes 0.27653679 and 0.12677761. These are different moment sets.
- [Julia's ARDL](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/timeseries/ardl/pmg.jl)
  uses the residual degrees of freedom for the variance in its dynamic
  fixed effects log likelihood (−52.569968). Quant uses the observation
  count (−49.177223). The mean group likelihood agrees at −33.628668.
  For pooled mean group, Julia starts at the mean group estimate and
  reports nonconvergence after 200 iterations at tolerance 1e−8, with
  slope 1.21199081 and log likelihood −42.31176850. Running
  `optimize(profile, c(1, 1.4), maximum=TRUE, tol=1e-12)` in the R
  worksheet independently locates a local peak at 1.21199011 with that
  likelihood. [Quant's starting point search](../panel_ardl.md) leads to
  the higher R peak at 1.93981430 and −40.04371910. The Julia iterate
  does not support inference.
- The [conditional logit solver](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/panel/logit.jl)
  floors its score stopping criterion at 1e−5. Its slope 1.09861099881
  misses the analytical 1.09861228867 by 1.29e−6. The runner prints
  `matches_reference=false` at the original 1e−6 slope limit. The
  retained counts, standard error and log likelihood agree independently.
- Search checks concern the winning columns and refit. BIC levels depend
  on likelihood constants. The cutoff comparisons leave the previously
  documented [fuzzy correction and robust error differences](README.md#regression-discontinuity)
  open. The adaptive penalty and automatic bandwidth controls remain separate.
