# Stage 8 Julia controls

Run `mise run econ-julia-test --stage 8` from the workspace root.
[empirical_check.jl](empirical_check.jl) calls the public API of
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
It tests the independent targets used by Quant's Rust integration suites.
The new Julia comparisons await execution. The R 4.6.1 worksheets for
spatial covariance, instruments and panels were rerun on 29 December 2026.

All numerical checks use absolute tolerance with zero relative tolerance.
The limits below follow the corresponding Rust controls. The tolerances
for small linear systems cover roundoff across factorizations. The larger
Poisson limit covers iterative convergence. Counts, labels, convergence
flags and exception types must match exactly.

| Cases | Fixed reference and checks | Absolute tolerance |
| --- | --- | ---: |
| 8.1 covariance | [Base R score products](../sandwich.R) and [Rust](../../sandwich.rs). One-way CR1 matches the repeated grouping case. Euclidean Bartlett radii 0.5 and 2 use distance alone. Radius 3 includes a lag-one Bartlett time kernel. All three covariance matrices must be free of eigenvalue clipping. | 2e-12 |
| 8.2 instruments | [R QR and eigenvalue controls](../instruments.R) and [Rust](../../instruments.rs). Check the two-treatment 2SLS coefficients, classical variances, Cragg–Donald F and Sargan statistic and tail. Compare weights, coefficients and HC1 variances for LIML, Fuller with alpha one and fixed k of 0.5. | 2e-10 |
| 8.4 panel | [R dummy regressions](../static_panel.R) and [Rust](../../static_panel.rs). Compare the between and within slopes, five entity means, 22 original rows and 16 adjacent pairs. See below for the slope difference. | 2e-10 |
| 8.6 count | [Analytical Poisson example](../../limited.rs) and [iteration limits](../limited.md). Eight events over four observations give a rate of two. Doubling each exposure reduces the rate to one, preserving fitted counts. Compare the inverse-information variance and HC0 variance and reject zero exposure. | 2e-5 |
| 8.1 search and 8.7 regularization | [R and Statsmodels targets](../model_search.md) and [Rust](../../model_search.rs). Four BIC searches retain the intercept and x. Compare the unpenalized intercept and both slopes at lambda 0.25 for ridge, equal elastic-net mixing and lasso. | 1e-10 |
| 8.8 discontinuity | [Fixed rdrobust 2.1.2 controls](../smooth.json), [conventions](../smooth.md) and [Rust](../../smooth.rs). At radii 3.5 and 4.5 compare conventional sharp and fuzzy jumps, sharp HC0 errors and the bias-corrected sharp jump for uniform and Epanechnikov kernels. | 2e-11 |

## Differences in conventions

- The [Julia k-class implementation](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/linear/iv.jl)
  uses a different classical variance formula for the k-class branch.
  The HC1 controls compare the common score convention. Classical
  covariance agreement is tested only for the ordinary 2SLS entry point.
- The [Julia first-difference regression](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/panel/estimation.jl)
  includes an intercept, producing a different estimand from Quant's
  regression through the origin. The R reference for Quant is
  1.14344262295082. The separate R reference for Julia is
  1.1550998948475288. To reproduce the latter outside the test, run
  `Rscript --vanilla -e 'source("finstack-quant/econ/tests/golden/static_panel.R"); print(coef(lm(fdy ~ fdx)))'`.
- Search checks concern the winning columns and refit. BIC levels depend
  on likelihood constants. The cutoff comparisons leave the previously
  documented [fuzzy correction and robust error differences](README.md#regression-discontinuity)
  open. The adaptive penalty and automatic bandwidth controls remain separate.
