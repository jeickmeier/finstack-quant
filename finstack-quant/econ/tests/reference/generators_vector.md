# Vector-system generator controls

The tests in `shared/generators_vector.rs` call `generate_sample` with fixed
Gaussian coordinates. All dynamic paths start from zero. Dates in truth
include burn-in and observed values exclude it. A false entry in the
availability mask hides only the corresponding observation.

## Offline reference

The following base R 4.6.1 calculations produced the stored constants.
The covariance uses the moving-average sum through lag 512. Both roots
have modulus at most 0.5, so the omitted tail is below double precision.
History uses a direct convolution against dated impulses. The error
correction example evolves differences. The structural marginals use
the quantile functions in R's stats package. The comparison tolerance
is absolute 1e−10 for matrix and path controls and 2e−8 for marginal
quantiles to allow differences between tail inversion algorithms.

```r
options(digits = 16)
A <- rbind(c(0.5, 0.25), c(0, 0.25))
B <- rbind(c(1, 0), c(0.5, 1))
Z <- rbind(c(1, -1), c(0, 2), c(-1, 0.5))
C <- c(0.1, 0.2)
flat <- function(m) as.vector(t(m))
print(solve(diag(2) - A, C))
powers <- Reduce(function(a, b) a %*% A, 1:512, init = diag(2), accumulate = TRUE)
irf <- lapply(powers, function(a) a %*% B)
print(Reduce("+", lapply(irf, tcrossprod)))
print(unlist(lapply(irf[1:3], flat)))
v <- Reduce("+", lapply(irf[1:3], function(a) a^2), accumulate = TRUE)
print(unlist(lapply(v, function(a) flat(a / rowSums(a)))))
for (i in 1:3) {
  dates <- 1:i
  shocks <- Reduce("+", lapply(dates, function(j) irf[[i - j + 1]] %*% diag(Z[j, ])))
  path <- Reduce("+", lapply(dates, function(j) powers[[j]] %*% C))
  print(list(shocks = shocks, deterministic = path, level = path + rowSums(shocks)))
}
a <- c(-0.25, 0.25)
b <- c(1, -1)
y <- dy <- c(0, 0)
for (i in 1:3) {
  dy <- a * sum(b * y) + 0.25 * dy + Z[i, ]
  y <- y + dy
  print(c(y, sum(b * y)))
}
print(c(
  qt(pnorm(0.5), 5) * sqrt(3 / 5),
  -qexp(2 * pnorm(0.75) - 1, rate = sqrt(2)),
  (qchisq(pnorm(0.4), 3) - 3) / sqrt(6),
  (-0.3 + 2 * 0.75) / sqrt(1 + 0.25 * 0.75 * 4),
  (2 * 0.9 + 0.5 - 2 * sqrt(2 / pi)) / sqrt(5 - 8 / pi),
  qgamma(2 * pnorm(1) - 1, shape = 1 / 1.5)^(1 / 1.5) * sqrt(gamma(1 / 1.5) / gamma(3 / 1.5))
))
```

## Population and path conventions

The baseline VAR has mean (1/3, 4/15), variance entries 5/3 and 4/3
and covariance 2/3. The shock contributions plus the deterministic component
give levels (1.1, −0.3), (0.575, 2.125), (−0.08125, 0.73125). The VECM
with spread x1 − x2 gives equilibrium errors 2, −0.5 and −2.375.
A stationary covariance is unavailable for the integrated levels.

Each response array includes horizon zero. Within each horizon or date the
response index precedes the structural shock index. Cumulative variance shares
include the shock on impact. The mixture uses a unit variance within each
component, then centers and rescales the whole distribution to unit variance.
An auxiliary normal of −1 selects its upper mode at probability 0.25.
The skew normal uses a folded primary variate and a signed auxiliary.

- For the scalar VARMA with AR 0.5 and MA −2, the MA companion has radius 2.
  The impulse sequence is 1, −1.5, −0.75, … and its squared sum is 4.
  Shocks (1, 0, −1) contribute (1, −1.5, −1.75).
- Variance paths enter before the structural loading. The external break
  doubles standard deviation on the second date. The Markov example
  selects high then low. At states 0 and log(3), logistic weights 0.5
  and 0.75 interpolate variances 1 and 5 to 3 and 4. In GARCH the intercept
  is 0.25 and scaled shocks drive the next variance, giving 1, 1.75, 1.5625.
  Population targets under unit shock variances have the `reference_` prefix.
- In the regression, increments (1, 2), (0.5, −1) and slopes (2, −1)
  yield trends 0 and 2. The disturbances are 0.4 and 2.2. An independent
  random walk instead produces −0.5 and 0.5, giving gaps −0.5 and −1.5.
- Wide panel columns are unit-major. The first auxiliary block gives
  permanent offsets (1, −2) and the centered laws yield (1, 0), (0.5, 2).
  The `within_` truth describes the processes net of those offsets.
- The instrumented design has s = relevance z + v. Outcome and control
  follow AR coefficients 0.5 and 0.3 with shock effects 1.5 and 0.4.
  The outcome also loads on v by 0.6. Its structural response therefore
  runs 1.5, 0.75, 0.375 even with a confounded observed shock.
- Frozen recession and expansion AR coefficients 0.2 and 0.8 give squared
  responses 0.04 and 0.64 by horizon two. The second-date weight of 0.75
  gives a realized transition of 0.65.
