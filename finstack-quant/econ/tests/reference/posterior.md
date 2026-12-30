# Conditional state paths and stochastic volatility

Stage 10.6 covers D097 and E093. The volatility posterior also supplies
a dated log variance instrument for D067 through `variance_shifts`. The
Bayesian VAR uses the same chain diagnostics and the time-varying VAR uses
both conditional samplers.

## Conditional paths

The [Durbin–Koopman simulator](https://academic.oup.com/biomet/article-abstract/89/3/603/251989)
draws a zero-mean auxiliary state and synthetic observation path. A joint
factor of process and measurement disturbances preserves the correlation
between measurement error today and the innovation in tomorrow's state.
A second pass through the stage 10.1 smoother conditions on the difference
between actual and synthetic observations with the original measurement
mask. Adding its smoothed mean to the auxiliary state produces a conditional
path. As in [Jarociński](https://www.sciencedirect.com/science/article/pii/S0167947315001176),
the initial mean and both offsets enter once, in the difference-model pass.
The joint Gaussian noise factor uses Core pivoted Cholesky with permutation
restored, allowing exact measurements and deterministic state coordinates.

Explicit, stationary and large-variance starts use their resolved initial
moments. For exact diffuse starts the auxiliary process draws only the
finite part of the initial covariance. The difference-model smoother
integrates the diffuse coordinates with flat priors for every draw.
The same observation mask and the full-sample rank test in `linear_states`
ensure a proper conditional law. Missing measurements can delay identification.
If an initial direction remains unidentified, simulation fails before drawing.
This is the exact diffuse construction of Durbin and Koopman, Appendix 2,
with the centered initial state convention used in
[KFAS](https://www.jstatsoft.org/index.php/jss/article/view/v078i10/v78i10.pdf#page=4).

To see why this works, let B and D map a diffuse effect vector into the
state and observed paths. Write K for the linear part of the diffuse
smoother. Identification implies K D = B. Consequently the centered
simulation error x⁺ − K y⁺ is independent of the chosen starting values for
the unknown effects. Adding this error to the fitted mean restores both
uncertainty about the initial effects and conditional process uncertainty.
No finite variance multiplier is needed for the flat coordinates.

Paths describe the entire sample, including missing dates. The conditional
moments are analytic. Simulated means, variances and lag-one covariance
blocks are separate outputs. A block at date t has row i for the current
state and column j for the preceding state.

## Volatility target

With level μ, persistence φ, innovation scale σ, leverage ρ, independent
standard normals z and e and precision λ, the centered model is

    h[1] ~ Normal(μ, σ² / (1 − φ²))
    y[t] = exp(h[t]/2) z[t] / sqrt(λ[t])
    h[t+1] = μ + φ (h[t] − μ) + σ (ρ z[t] + sqrt(1 − ρ²) e[t])

Gaussian observations use λ = 1. For standardized Student shocks with ν
degrees of freedom, λ is chi-square with ν degrees of freedom divided by
ν − 2. Thus the conditional return variance is exp(h) for both laws. Leverage
is defined on the Gaussian driver before Student scaling. The predictive
recursion conditions its first transition on the final realized driver,
then draws future shocks and scales.

Independent normal priors are specified on μ, Fisher-transformed φ,
log σ, Fisher-transformed ρ and optionally log(ν − 2). The prior centers
are given in model units. Zero prior widths hold individual parameters
fixed. Every chain starts at the prior centers with constant log variance
μ and unit observation precisions.

1. Given h, the Student precision proposal is chi-square with ν + 1 degrees
   of freedom divided by ν − 2 + y² exp(−h). The conditional next-state
   likelihood supplies a Metropolis ratio when leverage is active.
2. For a whole-path proposal use the seven-component mixture in Table 4 of
   [Kim, Shephard and Chib](https://shephard.scholars.harvard.edu/sites/g/files/omnuum7741/files/shephard/files/restud98.pdf#page=11).
   The log-square proxy uses y² λ plus an offset of 0.001 exp(μ) in matching
   variance units. Draw conditional labels, divide observations and loadings
   by the selected component standard deviations and call the same conditional
   path simulator. This two-block proposal is reversible under the approximate
   latent marginal. A Metropolis correction uses the original observation
   density divided by the mixture density and the leveraged transition density
   divided by its unleveraged counterpart. Neither the offset nor the mixture
   approximation changes the posterior target.
3. A second, unconditional sweep proposes individual sites with symmetric
   Gaussian increments of standard deviation σ sqrt(1 − ρ²). The update
   includes both neighboring transition terms. It keeps long paths mobile
   when whole-path acceptance is low.
4. Free parameters use separate symmetric normal random walks on the prior
   coordinates. The proposal scales depend only on sample size and prior
   settings. The target includes the stationary initial density and the
   Student precision law when ν is free.

The residual series averages y exp(−h/2) over draws. The stage 9
correlogram gives demeaned lag-one autocorrelations for these residuals
and their squares. Single-date and constant series have absent diagnostics.
The model assumes complete, equally spaced, externally centered inputs.

## Sampling conventions

Chain IDs start at zero. PCG64 receives the caller's seed and the Core
`path_stream` mix of twice the chain ID. Forecasts receive the mix of twice
the zero-based pooled retained row plus one. This assignment preserves
in-sample inference across storage modes and forecast horizons. The
transition count is burn-in plus draws times thinning per chain. Rejection
counts cover all transitions. A rejected update keeps its prior value and
still counts toward the schedule.

Means and sample variances use online centered updates with divisor N − 1
for variance. Classical unsplit R-hat uses pooled within-chain variance and
the variance of equal-length chain means. Batch length is the integer square
root of each chain length. Complete nonoverlapping batches are pooled across
chains. Incomplete final batches still contribute to posterior moments.
The estimated long-run variance is the sample variance of batch means times
batch length, floored at the pooled coordinate variance. ESS is the sample
count multiplied by the ratio of pooled to long-run variance. The squared
MCSE is the estimated long-run variance divided by the sample count. Constant coordinates and insufficient batches give absent values.
These are diagnostics. They do not certify convergence. The summary mode
needs no historical draws. Retention allocates additional rows after
preflight of total work, scratch, outputs and host copies.

## Independent references and tolerances

`Rscript --vanilla finstack-quant/econ/tests/reference/posterior.R` replays
the independent calculations in base R 4.6.1. The production tests consume
fixed numerical targets only. No individual realizations from different
random generators are compared.

* The scalar unit Gaussian prior with observation 2 and unit noise gives
  mean 1 and variance 0.5. The 6144 independent conditional draws give
  standard errors near 0.009 for both estimates. Absolute tolerances 0.065
  and 0.07 allow roughly seven standard errors. ESS between 3000 and 6144,
  MCSE between 0.007 and 0.016 and R-hat between 0.999 and 1.01 allow for
  variability in estimates from 135 complete batches and three chains.
* The two-date case uses a dense joint normal projection of (x1, w1, v1, v2).
  The disturbance covariance is 0.18 and the measurement variance includes
  0.1 regularization. The exact conditional means are 1.621102998511377 and
  1.262635570993124, with variances 0.3349826327355214 and 0.2198057701850145
  and cross-date covariance 0.081661586446445. The exact comparisons allow
  1e−11 for dense versus recursive floating-point evaluation. Simulated
  tolerances 0.03 to 0.065 allow at least six Gaussian sampling standard
  errors at 4096 draws, using the normal fourth moments for covariances.
* A diffuse scalar level observed at 2 with unit noise has conditional mean
  2 and variance 1. Across 6144 draws the tolerances of 0.09 and 0.13
  allow seven Gaussian sampling standard errors. With an exact reading
  the conditional variance vanishes and every retained path is 2.
* A flat intercept and a finite slope with mean 0.25 and variance 0.5
  give a static regression with three observed rows out of four. Direct
  base-R normal equations with zero prior precision on the intercept
  give means 1.690243902439025 and 1.365853658536585. The covariance
  has diagonal 0.3365853658536586 and 0.07317073170731708 and off-diagonal
  −0.12195121951219515. A constant loading on the first coordinate alone
  leaves a second flat coordinate unidentified, despite three readings.
* For a four-date local linear trend with both initial coordinates flat,
  the base-R reference stacks transition and available observation
  equations directly in the eight state coordinates. It uses the joint
  disturbance covariance including the entries 0.02 and −0.01.
  Inverting the resulting precision gives the complete conditional
  covariance. The first lag block has distinct off-diagonal entries
  −0.05193288590604037 and −0.1678120805369129. This checks orientation
  across the missing second reading. Both two-state tests use 4096
  independent paths and tolerances set from Gaussian second and fourth
  moments, allowing at least six standard errors. Analytic moments use
  1e−11 for the regression and 1e−10 for the larger coupled system.
* A single zero observation with Gaussian shocks and φ = 0 tilts the normal
  prior by exp(−h/2). The posterior level mean and variance are −0.06125
  and 0.1225, the state mean and variance −0.30625 and 0.6125. The expected
  conditional variance is 1 and the next return variance is 1.2776213132048866.
  Tolerances of 0.045 to 0.14 on latent and parameter moments and 0.25
  on the predictive variance allow for serial dependence and lognormal
  fourth moments in three 1800-draw chains.
* At y = 0.7, μ = −0.3, φ = 0.45, σ = 0.45, ρ = −0.5 and ν = 8, adaptive
  quadrature of the marginal Student density against the stationary normal
  state gives posterior log variance −0.3037944981532987, variance
  0.8282324778071612 and standardized residual 0.8384673452549356.
  A second integral over the conditional chi-square law gives next return
  variance 0.6691290218877965. Tolerances 0.06 to 0.09 cover Monte Carlo
  error in means. The predictive variance tolerance 0.17 allows for the
  larger fourth moment of Student shocks in 4800 retained draws.
* The D067 instrument uses four zero readings and four readings of absolute
  size two with independent log variances. Their posterior means are −0.245
  and 0.464413433213104 by normal tilting and direct quadrature. Balanced
  signs within each group and pooled variance 2.5 give opposite profile
  entries of magnitude 0.2128240299639312. Two chains of 1200 draws allow
  tolerances 0.18 and 0.16 for individual state means and 0.055 for the
  profiles averaged over groups.

Failure controls include improper conditional laws, malformed masks, invalid cross
covariance, nonstationary parameters, boundary leverage, invalid degrees of
freedom, incompatible priors, empty draws and overflowing work requests.
