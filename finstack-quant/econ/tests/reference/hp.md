# Historical HP decomposition · 29 December 2026

Quant 0.11.0 development, stage 9.1. Partial evidence for D036 and the
HP portions of E097, E098 and E100. The [production filter](../../src/series/hp.rs)
returns trend and cycle vectors with both endpoints and the input period
labels. It uses the entire history, so an earlier estimate can change as
new rows arrive. For an as-of study supply just the available history.

## Estimator

For equally spaced levels y and the second-difference operator D,
[Hodrick–Prescott smoothing](https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation)
minimizes the residual sum of squares plus λ times the sum of squared
second differences of the trend. The penalty applies at the supplied
sampling interval. The caller selects λ explicitly. Zero returns y as
trend. With the [level smoother](https://www.statsmodels.org/stable/generated/statsmodels.tsa.filters.hp_filter.hpfilter.html)
S = (I + λDᵀD)⁻¹, [fixed-count boosting](https://arxiv.org/abs/1905.00175)
leaves cycle (I − S)ᵐy after m passes, counting the first fit.

Production computes the cycle from Dᵀz, solving the positive definite
system (I + λDDᵀ)z = λDy on each current residual y. This uses one
pentadiagonal Cholesky factor, O(n) storage and O(mn) work. Scaling the
system by the larger of one and λ avoids overflowing the diagonal for
large penalties. Irregular dates, duplicate or nonconsecutive periods,
missing observations, fewer than three levels, invalid penalties and
invalid iteration counts fail validation.

## Independent controls

The [offline worksheet](hp.R) runs in base R 4.6.1 using a dense level
solve and explicit residual matrix powers. Reproduce it with
`Rscript --vanilla finstack-quant/econ/tests/reference/hp.R`. The
[Rust cases](../series/hp.rs) use fixed numerical targets.

- A central impulse on an affine baseline separates one pass from two.
  The checking tolerance is 2e−13 in level units at λ = 1. This allows
  for both solves and the repeated application of the residual matrix.
- An asymmetric eight-row history at λ = 1600 checks both endpoint
  responses. The dense level matrix has condition number bounded by
  1 + 16λ. A 2e−11 absolute allowance accounts for the less accurate
  dense solve at this scale.
- On three rows with y = (0, 7, 0) and λ = 1 the only second difference
  is −14. The sole curvature equation has coefficient seven, giving
  cycle (−2, 4, −2). Affine data have zero curvature at every pass.
  Zero penalty and the integer affine case are checked exactly.

The comparison target is [MacroEconometricModels.jl v2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The [filter controls](filters.md#boosted-hp-selection) extend these
cases to BIC and ADF stopping. The [Julia comparison](../../../../goldens/data/econ/julia/series.md)
covers one and two fixed passes at penalty one.

| File | SHA-256 |
| --- | --- |
| hp.R | `33f07298e268903ebea51dcdb077f9b192b8fd047bb20c19b1f6233b809387ba` |
| series/hp.rs (tests) | `732dc2a5e3212abd057fc6608ab9b5736621cc3ef115f393d7b316dba063fdb7` |
