# Bayesian VAR · Stage 10.7 · 2026-12-29

Development version 0.11.0. The inventory covers D098, E013, E057 and E059.
Identification and forecasting share D181, E010, E060 and E067 with stage 9.
The [pinned Julia catalogue](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/multivariate/bvar.md)
defines the comparison scope. The numerical references use R. The [matched Julia study](../../../../goldens/data/econ/julia/latent_extended.md)
compares both samplers and documents the Gibbs covariance difference.

## Model and conventions

[`bayesian_var`](../../src/bayesian_var/fit.rs) conditions on the initial
lag window. Complete levels are chronological. For k variables, p lags
and m regressors, each equation stores the optional constant, then k
coefficients per lag starting with the most recent observation.
The [shared QR update](../../src/bayesian.rs) follows the
[Bank of England framework](https://bank-of-england.github.io/bvar/methods/bvar_framework/).
The matrix-normal conditional coefficient covariance in equation order is
Σ ⊗ V. An inverse-Wishart with scale S and ν degrees of freedom has mean
S/(ν−k−1). The diffuse density proportional to |Σ|^(-(k+1)/2) gives the
OLS center and ν = n−m. Require a full-rank joint system and ν ≥ k+2
for the covariance mean. The diffuse density has no normalized evidence.

Minnesota priors center each first own lag at its specified mean.
Other coefficients have zero mean. Given innovation covariance Σ, a
coefficient on series j at lag l has covariance factor
(tightness / (scale[j] × l^decay))² across equations. The intercept
factor is 10,000. The base innovation prior uses diagonal squared scales
with k+2 degrees of freedom. In the independent variant, replace each
equation's innovation SD in the coefficient prior by its fixed scale,
make coefficients independent, and multiply cross-lag SDs by `cross`.

For sum-of-coefficients dummies, create one row per series, inserting
its initial p-period mean in the response and all lags of that series.
For co-persistence use one row containing all initial means in the
response and every lag, plus one in an included intercept. Divide each
block by its specified tightness. For conjugate evidence normalize the
prior after conditioning on the dummies, counting them once in the
degrees of freedom. This prevents scoring pseudo observations as actual
training data.

The [hierarchical calibration approach](https://www.nber.org/papers/w18467)
motivates estimating shrinkage hyperparameters jointly. The mode here
fits tightness and enabled dummy divisors in natural units with independent
lognormal hyperpriors centered in log space at the supplied settings.
Use the specified common log SD. Hold training scales, own-lag centers and
lag decay fixed. BFGS runs on log coordinates and checks neighboring
points at termination. Grid fitting instead chooses the first maximizer
of conditional training evidence. Simulation conditions on these choices.

Direct simulation samples the marginal inverse-Wishart followed by
conditional coefficients. Conjugate Gibbs starts with the posterior
mean covariance. After the coefficient step it adds the coefficient
displacement cross-product in V-inverse units to the posterior scale
and m to the posterior degrees of freedom. Independent Gibbs starts with
diagonal squared scales, solves whitened Gaussian equations by QR and
samples the covariance conditional on regression residuals. Both use
the shared inverse Bartlett factor. The same update supplies completed
paths in mixed-frequency models and factor VARs.

Each PCG64 chain uses path stream 2c, starting at chain zero. Candidate
i's future shocks use stream 2i+1 across chains. Burn-in and thinning
precede diagnostic collection. The common stage 10.6 batch summary uses
all candidates. Stability selection excludes companion radii at or
above 1−64ε from empirical summaries without altering the transitions.
Analytic moments always refer to the unrestricted posterior. Sample
averages and SDs describe realized simulations only. At long horizons
the predictive distribution can lack finite moments. Use the empirical
quantiles for heavy-tailed paths.

Structural identification is optional. The [stage 9 machinery](../../src/shocks/paths.rs)
uses the covariance and regression residuals of each selected draw.
Historical dates begin at zero on the first response row. A rotation
search selects one impact per reduced-form draw, incrementing its seed
by the candidate index. Failed identification terminates the fit.
For long-run or spectral identification select stable systems. Exact
posterior percentiles require bounded sample storage. Per-draw parameters,
forecasts and shock reports are returned only on explicit request.

## Independent controls

The [offline R script](bayesian_var.R) uses R 4.6.1, base packages,
fixed observations and the default random generator with seed 809 for
the independent prior. Run from the repository root.

```sh
Rscript --vanilla finstack-quant/econ/tests/reference/bayesian_var.R
```

| Artifact | SHA-256 |
| --- | --- |
| R source | `4256fac34553e863adf2ebca59cb1fc97badb915578d93ec3672067af184d13a` |
| Console reference | `40a97d1a910f129c9910ba44ef4b85cf4c1a12309aa23b51cd279cb6c89cf249` |

The [Rust controls](../bayesian_var.rs) use fixed absolute tolerances.

- The scalar history 1, 1, 0, 0, 1 with no constant gives lag
  cross-product 1 and sum of lag squares 2. The residual sum of
  squares is 1.5. With three degrees of freedom the covariance mean
  is 1.5. The zero-shock forecasts 0.5 and 0.25 match the
  [stage 9 scalar control](../../../../goldens/data/econ/reduced.md). Use 2e-12 for these values
  and 2e-10 for reconstructed histories.
  For unit Minnesota scales and a zero own-lag prior, the base
  posterior precision is three and its scaled numerator is one.
  Each unit dummy adds one to both values and one to the response
  sum of squares, giving coefficient means 1/3, 1/2 and 3/5 as
  the dummy count increases from zero to two.
- Sequential bivariate Student prediction and rank-one updates give
  analytic moments, marginal likelihood and one-step predictive SDs.
  Allow 2e-11 for different factorizations and 2e-9 with dummy
  observations and the diffuse intercept variance of 10,000.
  Independent Nelder–Mead calibration uses relative tolerance 1e-14.
  Compare natural-scale coordinates to 5e-5 for optimizer and finite
  difference uncertainty.
- For both conjugate samplers use seed 5941, two chains with 100
  warm-up steps, spacing two and 4,096 candidates each. Coefficient
  standard deviations are below 0.5, covariance diagonal SDs below
  0.8 and predictive SDs about 1.5. Allow 0.04 on coefficient means,
  0.07 on covariance means and 0.11 on one-step predictive means and
  SDs, covering Monte Carlo error and dependence between Gibbs draws.
- Independent coefficients use R Kronecker cross-products and Wishart
  inversion over 60,000 iterations, discarding 1,000. The Rust fit
  uses seed 793, 256 warm-up steps and 8,192 draws. Allow 0.055 for
  coefficients and 0.16 for covariance means. The largest R sample
  SDs are 0.604 and 1.516, respectively. These tolerances allow
  for autocorrelation and uncertainty in both independent estimates.
- Seed replay checks the complete report under horizon-share
  identification. Compare multivariate reconstruction with the actual
  training inputs at 2e-9. Reject empty schedules, resource overflow,
  invalid prior matrices, impossible calibrations, singular diffuse
  systems and empty stability selections.

[Python](../../../../finstack-quant-py/tests/econ_latent_cases.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/econ_latent.mjs)
exercise the scalar case and invalid draw count. The mixed-frequency
and factor suites separately exercise the shared parameter step.

## Development verification

On 2026-12-29 all nine Bayesian VAR integration tests and all ten
existing Bayesian VAR unit tests passed, as did the mixed-frequency
comparison of both Litterman priors with integrated reference posteriors.
The scalar contract example reproduced coefficient 0.5, covariance 1.5
and forecasts 0.5 and 0.25. The independent reference script completed
with the hashes above.

The rebuilt development Python wheel and Node web facade both matched
the same six numerical controls. They covered the two 8,192-candidate
conjugate simulations, independent Minnesota Gibbs sampling, tightness
grid, joint mode and diffuse scalar decomposition. Each comparison used
the fixed reference values and tolerances above.
