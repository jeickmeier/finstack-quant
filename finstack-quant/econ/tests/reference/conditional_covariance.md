# Conditional covariance controls

The 10.5 controls cover D093 (GARCH-MIDAS), D095 (BEKK) and D096
(CCC, DCC and corrected DCC). The [R reference](conditional_covariance.R)
uses R 4.6.1 and jsonlite. Run it from the workspace root with
`Rscript --vanilla finstack-quant/econ/tests/reference/conditional_covariance.R`.
It prints estimates, log densities and forecasts. The optional `--inputs`
argument writes only the [input series](../data/conditional_covariance.json).
Rust tests consume these series and fixed numerical references. No test
invokes R, simulates observations or derives expected values from a fit.

## GARCH-MIDAS

Following [Engle, Ghysels and Sohn](https://doi.org/10.1162/REST_a_00300),
combine a slow variance and a unit-mean GARCH multiplier. The implemented
log-link specification uses weights proportional to
`(1 - j/(K + 1))^(shape - 1)` for lags 1 through K, newest first.
The slow variance is the exponential of an intercept plus the weighted
level times its loading. Update the multiplier by

```text
g[t+1] = 1 - alpha - beta + alpha * r[t]^2 / slow[t] + beta * g[t]
```

Use integer trading dates. A release dated today can first affect the next
trading date. Use the newest available revision for each slow period,
discard the initial prefix with insufficient history and reject gaps among
the K active lags. A window closes after its last return. A block closes
after its last labeled return, including the last input block at forecast.
Realized sums have no annualization. Optional positive prices including the
initial close select Core's log-return realized variance, with the interval
count as scaling factor. Otherwise use squared decimal returns directly.

The three-return macro example fixes the weighted driver at zero and slow
variance at 0.0001. Multipliers are 1.5, 1.25 and 0.925, then 1.5625 on
forecast. Revising the penultimate level to 3 after the final return moves
the forecast driver to 1. Independent R checks use overlapping two-return
sums and non-overlapping two-close blocks with different proxies.
The R control uses publication days 2, 4 and 6. Its original single-return
calculation, retained separately in R, scores only day 6 and resets the
multiplier there. The actual block contains both days 5 and 6. Expanding
the release dates over trading days gives a common slow variance of
1.032548688762713 and daily variances 1.548823033144070 and
1.884176123200849. A separate direct Gaussian density check in Python
using these two variances gives -6.052984922684576 for the two log
densities combined. The next conditional variance is 3.051852668229238.
For joint estimation, R uses `nlminb` directly on five original parameters
with relative tolerance 1e-11. The 200-return simulated input uses seed
241 after drawing the BEKK panel, three driver lags and initial multiplier
one. Rust uses BFGS on a scaled driver, fitting the flat weight, zero shock
and zero lag boundaries separately. The shape restriction is at least one.

## Scalar and diagonal BEKK

Use [Engle and Kroner's BEKK form](https://doi.org/10.1017/S0266466600009063)
with lower-triangular C and scalar or diagonal A and B.

```text
H[t+1] = C C' + A e[t] e[t]' A' + B H[t] B'
```

The initial state is supplied or the uncentered sample second moment.
For future unobserved shocks replace the outer product with its conditional
expectation H. The maximum of squared shock plus squared lag by asset
is the spectral radius of the second-moment update under the diagonal
restriction. A direct Cholesky check rejects singular or indefinite
covariances. Residuals solve the lower triangular system in name order.

The two-return example has initial variances 1 and 2. The scalar case
has common loadings 0.5 and 0.5. In the diagonal case the second shock
loading is -0.25 and lag loading is 0.75, testing a sign reversal in the
cross term. R independently uses full matrix products, `chol`, `backsolve`,
`det` and `dnorm`. R's `optim` estimates original parameters by BFGS with
1e-5 difference steps and relative tolerance 1e-14. The Rust optimizer
works in unconstrained coordinates with two starts, an exponential
diagonal for C and a disk transform for each loading pair. It chooses
the first loading in each feedback matrix nonnegative to resolve the
common sign ambiguity. Estimation excludes optima within 1e-7 of unit
persistence. Fixed filtering requires strictly subunit persistence.
Both variants support two to five assets.

## Fitted correlations

[Engle's DCC](https://doi.org/10.1198/073500102288618487) estimates
the marginal GARCH equations first. CCC sets both feedback coefficients
to zero. The [corrected DCC](https://doi.org/10.1080/07350015.2013.771027)
option multiplies every standardized shock by the current square root of
its corresponding Q diagonal before the outer product. With a unit
target diagonal these diagonal paths are autonomous. Recompute the
normalized transformed second moment and initialize Q at that target
for every likelihood trial. Apply the same shock convention to holdout
updates and simulated paths. History records the pre-update covariance.

R uses the [existing 200-date panel and marginal fits](correlation.R),
a separate first pass over each asset, then direct determinants and
linear solves. Nelder-Mead starts at (0.3, 0.45) with relative tolerance
1e-14. The target correlation is 0.35329719230696 and the one-step
cross covariance is 0.14763658015850. The orthogonal panel alternates
nonzero shocks of magnitudes 1 and 2 in separate series, so the initial
second moments are exactly 0.5 and 2 with zero cross moment. The host
example uses 21 monthly returns and excludes three later periods. R
confirms initial diagonal entries 0.0007 and 0.00052380952380952.
For these two short margins the established local profiles approach
zero shock and intercept. The reference optimizes each lag in [0.89, 1],
then profiles corrected DCC at zero correlation lag, checking the
one-sided derivative. It gives 0.29182806782554 for the initial target
correlation and 0.00036472068448305 for the forecast cross covariance.
Host comparisons allow absolute errors of 1e-5 and 1e-8 respectively,
accounting for numerical approach to the marginal boundary.

## Comparison limits

Tests compare exactly representable dyadic recursions directly and use
absolute tolerances of 1e-14 for short dimensionless filters and 1e-12
for summed densities or transformed paths. Decimal-scale variances use
1e-16 for the short deterministic example. For independent optimizers
the tolerances are 1e-5 on parameters and unit-scale covariance, 1e-6
on fitted log likelihoods, and 1e-10 on the small MIDAS forecast.
The two-stage corrected DCC comparison uses 1e-5 on log likelihood too,
because marginal optimization error affects the second stage.

These are conditional Gaussian quasi-likelihoods and local optima.
BEKK and GARCH-MIDAS use caller-provided zero-mean innovations and
provide conditional forecasts at fixed coefficients. The corrected
correlation extension uses the existing marginal models and the same
Gaussian simulation restriction for horizons beyond one period.
