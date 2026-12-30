# Quantile factors and factor-augmented VARs

Stage 10.8, Quant 0.11.0 development. Covers D104, D105, E070 and the
factor VAR portion of E068 against the MacroEconometricModels.jl v2.1.0
scope at revision 6df1a43128650bef96b84d5391a6262bd93b30b9.

## Methods and conventions

- [Chen, Dolado and Gonzalo (2021)](https://economia.uc3m.es/jgonzalo/QFM%20Chen%20Dolado%20Gonzalo.pdf)
  motivate alternating regressions on scores and loadings. Each sweep
  first updates the loading rows, then date scores, then optional shared
  panel slopes. Input observations retain their original units. Initialize
  from centered PCA. Normalize the fitted low-rank product by SVD so that
  the factor sample second moment is identity, the loading cross-product
  is diagonal, and the largest absolute loading per factor is positive.
- For each probability, the exact conditional updates use Stage 8's
  check-loss solver. The smooth options convolve check loss with Gaussian,
  logistic or Epanechnikov densities at a fixed bandwidth. Damped Newton
  directions and a decreasing-loss line search solve the conditional fits.
  A sweep stops when the absolute change in mean objective is at most the
  tolerance times one plus the absolute current objective.
- The [quantile factor reference](https://api.friedman.jp/MacroEconometricModels.jl/stable/multivariate/quantile_factors/)
  motivates comparisons against PCA, rank tests, loading constancy and
  predictive growth regressions. Here the rank path starts at zero. IC1,
  IC2 and IC3 add the corresponding Bai–Ng penalties to log mean check
  loss. The rank threshold equals the strongest loading eigenvalue divided
  by the cube root of the smaller panel dimension. Spanning R-squared uses
  centered scores. Principal angle cosines compare normalized subspaces.
- Conditional standard errors use a kernel density Jacobian and sandwich
  covariance. The loading calculation uses uncentered score products with
  Bartlett lag weights. The score uncertainty calculation assumes independent
  series at each date. A singular Jacobian yields an absent error vector.
  Neither conditional calculation propagates uncertainty in the other block.
  A paired circular block bootstrap refits both endpoint probabilities.
  It compares the squared Frobenius distance of their loading projectors
  to recentered bootstrap contrasts with the observed statistic included
  once in the upper-tail count.
- Growth forecasts regress the future target on an intercept and same-level
  scores using exact quantile regression at each probability. The forecast
  origin is the final observed date. Adjacent inversions count before optional
  sorting. Integrate the piecewise-linear quantile curve through alpha for
  expected shortfall, extending the lowest quantile flat to zero. Omit both
  tail estimates when the original forecasts cross and sorting is off.
- [Bernanke, Boivin and Eliasz](https://www.nber.org/papers/w10220) motivate
  the Gaussian factor-augmented VAR. Two-step extraction partials a constant
  and all contemporaneous observables out of the measurements before PCA.
  Gibbs sampling instead fixes the first rank measurement equations to unit
  loadings with no intercept, cross-loadings or observable effects. Independent
  initial scores have standard normal priors. Measurement variances have
  inverse gamma shape two and scale one. Free measurement coefficients have
  zero mean and prior covariance equal to the corresponding variance times
  identity. The transition uses the shared conjugate Minnesota sampler with
  zero lag means, unit innovation scales and unit lag decay. A Gaussian
  precision solve draws all latent scores jointly conditional on both sets
  of equations. Posterior summaries average derived projections over draws.
- [Korobilis and Schröder, appendix A.4](https://www.econstor.eu/bitstream/10419/298511/1/1853546712.pdf)
  motivate the two-step variational quantile FAVAR. Here the measurement
  equations contain a constant, observables and quantile-specific factors.
  Use exact alternating regressions or a mean-field Gaussian posterior over
  loading rows and score rows with independent standard normal priors.
  The normal-exponential representation of the asymmetric Laplace law gives
  expected precision equal to the reciprocal of twice the fixed scale times
  root expected squared residual. The mean-field updates retain both loading
  and score covariance in that expectation. The stopping statistic is the
  change in the fitted signal's Frobenius norm of differences divided by one
  plus the previous signal norm.
- Partial out deterministic and observable terms from the quantile signal
  before rotating it. All quantile factors enter a single unrestricted VAR
  ahead of the observed variables. Recursive responses use the Cholesky
  factor of ML innovation covariance. Panel responses multiply system
  responses by the measurement loadings, omitting the intercept. Direct
  projections of forecast levels include the intercept.

## Independent controls

Run `Rscript --vanilla goldens/data/econ/factor_var.R`
from the repository root. The [generator](factor_var.R) uses R 4.6.1,
stats, jsonlite 2.0.0 and prerecorded NumPy 2.5.5 uniform draws to
prepare [nine fixed cases](factor_var.json). No production engine result
enters this calculation. The [tests](../../../finstack-quant/econ/tests/factor_var.rs) permit 2e−6 absolute
error on the small numerical designs. The allowance covers alternative
solutions to finite precision gradient roots and propagated errors in the
closely correlated quantile-factor transition columns. Counts, axes,
crossing decisions and unavailable results use exact comparisons.

| Cases | Independent oracle |
| --- | --- |
| Three smoothed fits | R scalar bracketed root finding on analytic gradients. A dense Bartlett matrix checks conditional loading errors. |
| Exact fit | Enumerate nonsingular regression bases and retain the minimum check loss. At the last origin the two predictions cross, exercising both tail policies. |
| Interacting panel | R fits a common slope and resamples four pairs of endpoint panels with circular blocks. Check the slopes, projection distance, individual recentered statistics and probability. |
| Two-step VAR | R residual regression, prcomp, joint least squares and explicit matrix-power shock propagation. |
| Quantile VAR augmentation | Enumerate all conditional bases for both probabilities then solve the joint three-variable transition. |
| Mean-field augmentation | R scalar factor moments and direct covariance inverses check the signals, uncertainty and joint transition. |
| Gibbs augmentation | R normal equations, inverse chi-square and Bartlett draws, plus a single dense whitened measurement and transition design check two retained score paths, shocks' responses and forecasts after one discarded sweep. |

The separate rotation case observes two centered orthogonal score columns
through loadings (1, 0), (0, 1), (1, 1) and (2, 1). This matrix has rank
two. Median smoothing leaves a zero-residual fit unchanged. The reconstructed
panel therefore equals the supplied panel and both principal angle cosines
equal one. Only the two-factor fit attains zero check loss. R matrix
multiplication of the specified score and loading matrices gives last
column (−3, −3, 1, 5, −6, 6), with singular values 13.19902 and 2.405408.
Replacing its second and third entries with −1 and 3 gives a third singular
value 1.01543. A two-factor approximation then has strictly positive loss.
The validation tests also reject truncating an exactly tied PCA spectrum.

The Gibbs uniform list comes from NumPy PCG64 with raw state 42 and increment
one, advanced once before requesting 160 uniforms. This corresponds to seed
41 and stream zero under set-sequence initialization. For block starts use
the same seed with SplitMix64 selectors 16294208416658607535,
10451216379200822465, 10905525725756348110 and 2092789425003139053.
Set the increment to twice the selector plus one, initial state to seed plus
increment, and advance once. Reduce each of the first four raw words modulo
12 and add one for R's indexing. No sampled word fell in the rejection tail.

| Source | SHA-256 |
| --- | --- |
| factor_var.R | `7eb0261c0f829d7f90e5e3031156f2c52d06db4b32b63b62a6e2576fe06abc74` |
| factor_var.json | `7c1f88acd7281d5f7c44c77d2207ce40a736753117a218cfa8a4db624298c1dc` |

## Interpretation

The examples deliberately exercise early iterations and small draw counts.
They establish numerical operations only. Inspect convergence, posterior
mixing, rank and identification before interpreting estimates. The block
test requires convergence of every refit. Repeated singular axes are
identified only as subspaces. Missing observations require prior resolution.
The quantile VAR forecasts are conditional scenarios. Variational errors
measure uncertainty in the training signal. They omit future shocks and
transition estimation. Exact defaults and dispatch parity with the frozen
Julia implementation remain unverified. This implementation uses one PCA
start, fixed bandwidth and rank, explicit scale, a circular block procedure,
and a piecewise-linear predictive distribution.
