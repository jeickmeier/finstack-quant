# Stage 10.7 · Time-varying parameter VAR · 2026-12-29

Quant 0.11.0 development. `tvp_var` covers D099 and contributes to E057
and E067. The catalogue target is the [MacroEconometricModels.jl 2.1.0
TVP VAR chapter](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/multivariate/tvp_var.md).
[Production tests](../tvp_var.rs) use fixed numerical targets from a
[standalone base R calculation](tvp_var.R). The pinned Julia package was
unavailable locally. These are moment and special-case comparisons.

## Model and timing

Use equally spaced observations in recursive shock order. Fit the stage
9 VAR by OLS on the training prefix, with the maximum-likelihood covariance
divisor. Its last lag window conditions the first post-training observation.
Each disabled state block stays at its training estimate. In particular,
disabling both blocks gives the stage 9 forecast recursion initialized at
the final observed lags. Parameter uncertainty excludes the training fit.

The [Primiceri model](https://doi.org/10.1111/j.1467-937X.2005.00353.x)
supplies the triangular representation. If L is the training Cholesky
factor, start with A = diag(L) L⁻¹ and h = 2 log diag(L). The reported
recursive loadings are the strict lower entries of −A in row order.
At each date the impact matrix is A⁻¹ diag(exp(h/2)). Each posterior
covariance averages the corresponding draw-specific impact products.

- Each enabled Gaussian block has independent initial deviations with
  variance `initial_sd²`. The equation-major lag and intercept coefficients
  form one random walk. Each recursive loading row forms its own walk.
  Innovation covariance is either fixed at `innovation_sd² I` or drawn
  with prior IW((ν−d−1) `innovation_sd² I`, ν) in dimension d. Each
  conditional scale accumulates all post-training path increments.
- Each enabled structural log variance follows an independent stationary
  AR(1) centered at its training value. Persistence is fixed. The initial
  variance equals σ²/(1−ρ²). Optional innovation variance estimation uses
  (ν−2) `sigma²` divided by a chi-square variate with ν degrees. The first
  centered log variance contributes with weight 1−ρ². With random scales,
  an exactly zero structural residual can give unbounded marginal density
  at vanishing observation variance and is rejected. Fixed scales support
  exact zeros. The stationary law and explicit isotropic scales are Quant
  choices. Other persistence or training-scaled priors require matching
  before comparing posterior means.
- Gaussian paths use [Durbin–Koopman simulation smoothing](https://doi.org/10.1093/biomet/89.3.603)
  after date-by-date whitening. The [Del Negro and Primiceri correction](https://www.newyorkfed.org/research/staff_reports/sr619.html)
  motivates refreshing mixture labels after the Gaussian paths. The shared
  [Kim–Shephard–Chib](https://shephard.scholars.harvard.edu/sites/g/files/omnuum7741/files/shephard/files/restud98.pdf)
  proposal uses an exact Gaussian observation likelihood correction and a
  local Metropolis sweep. Innovation covariance updates follow these paths.
- One PCG64 chain uses stream zero. Separate streams keyed by thinned
  candidate index simulate future state transitions and observation shocks.
  Retention leaves both simulations unchanged. Stability screening after
  thinning uses the stage 9 companion-root cutoff at the terminal date or
  at every post-training date. Empty selections fail. Selecting draws
  conditions all reported frequencies, batch diagnostics and quantiles.
  Simulated future states remain unrestricted.
- Date-specific recursive responses freeze the smoothed model at a
  zero-based input row. The impact starts at horizon zero. Variance shares
  start at horizon one. Conditional forecasts freeze each draw's terminal
  parameters. Predictive quantiles include future state and observation
  variation. The smoothed paths use subsequent observations and need a new
  fit at each historical forecast origin for real-time evaluation.

## Independent numerical controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/tvp_var.R` with
base R 4.6.1. SHA-256 of the reference is
`9812b912893352eaa3ea2a94c1fc4f520faa5baa67f38ed137942d35641e7ecf`.
All stochastic controls use seed 321 and unit thinning unless stated.
Tolerances below are absolute. The reference does no posterior simulation.

- With lag one and no constant, the four training values 1, 0, 2, 1
  give coefficient 0.4 and covariance 1.4. Final observed level 2 gives
  forecasts 0.8 and 0.32. A separate two-series case checks the loading,
  impact, first response and second-step variance shares. Fixed values
  allow 1e−12 for floating-point factorization.
- The coefficient-only control uses standard deviations 0.30 initially
  and 0.15 thereafter. Dense Gaussian conditioning gives terminal mean
  0.5545497476, variance 0.0809486419 and second conditional forecast
  0.7769481289. With 2,048 independent draws, allowances of 0.04 for
  means and 0.016 for variance cover six Gaussian Monte Carlo standard
  errors. Responses and forecasts allow 0.05 to 0.11 for scaling and
  squaring. A separate eight-state control allows 0.05 for means with
  correlated observation errors. Terminal stability probability
  0.9412845796 gives the 1e−7 and 1−1e−7 binomial quantiles 921 and
  999 in 1,024 draws.
- With fixed coefficients, independent log variances of standard deviation
  0.2 give posterior log means 0.4080351164, 0.3170666251 and
  0.3531394968 by adaptive quadrature. After 64 discarded sweeps, 2,048
  draws allow 0.055 for logs and 0.09 for levels to include path dependence.
- For the pair with one zero observation and zero predictor, the likelihood
  tilts each normal log variance by minus half its variance. Slopes and
  loadings retain their independent normal priors. At persistence 0.6
  and shock scale 0.2 the second reduced variance averages 1.2047594142.
  Replacing the observation by (2, 1.5) gives loading mean 0.3284640663
  by integrating out its normal conditional law. With 32 discarded sweeps
  and 1,024 draws, tolerances are 0.012 for slopes, 0.055 for loadings,
  0.075 for logs and 0.14 for the nonlinear covariance.
- With no observed walk increments and 64 prior degrees, 512 draws after
  16 discarded sweeps target prior diagonal means 0.04 and 0.01 and zero
  cross-covariance. Bounds 0.003, 0.001 and 0.002 allow more than six
  standard errors. Scalar process variance controls marginalize the state
  paths and integrate over 20,000 midpoint chi-square probability nodes.
  The log-variance case also uses 400 normal probability nodes. With 32
  discarded sweeps and 1,024 draws, posterior targets 0.0224699161 and
  0.0400162008 allow 0.0015 and 0.003 for Monte Carlo and quadrature error.
