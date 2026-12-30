# Rscript --vanilla finstack-quant/econ/tests/reference/tvp_var.R
# Standalone deterministic controls. No sampling and no calls into Quant.
options(digits = 16)
training <- function(y) {
  X <- y[-nrow(y), , drop = FALSE]
  Y <- y[-1, , drop = FALSE]
  fit <- lm.fit(X, Y)
  S <- crossprod(fit$residuals) / nrow(X)
  list(beta = t(matrix(fit$coefficients, nrow = ncol(X))), covariance = S, L = t(chol(S)))
}
one <- training(matrix(c(1, 0, 2, 1)))
print(one)
print(c(2 * one$beta, 2 * one$beta^2, one$L * one$beta))
# Dense conditional Gaussian at dates 4,5,6. A single prior shock at the
# first date, then independent increments. Observation loadings equal the lags.
X <- diag(c(1, 3, 1))
y <- c(3, 1, 2)
C <- matrix(0.30^2, 3, 3) + outer(0:2, 0:2, pmin) * 0.15^2
V <- solve(solve(C) + crossprod(X) / 1.4)
b <- V %*% (solve(C, rep(0.4, 3)) + crossprod(X, y) / 1.4)
print(b)
print(V)
print(c(2 * b[3], 2 * (b[3]^2 + V[3, 3])))
print(c(b[1] * sqrt(1.4), b[3] * sqrt(1.4)))
# Independent log variances at persistence zero, conditional on training slopes.
for (u in y - X %*% rep(0.4, 3)) {
  moment <- function(f) {
    integrate(function(h) {
      f(h) * dnorm(h, log(1.4), 0.2) * dnorm(u, 0, exp(h / 2))
    }, -10, 10, rel.tol = 1e-12)$value
  }
  print(c(mean_log = moment(identity), mean_variance = moment(exp)) / moment(function(x) 1))
}
# Two ordered series. Last training row and first post-training row are zero.
pair <- training(matrix(c(1, 2, 3, 1, 1, -1, 2, 0, 0, 2, 0, -1, 3, 1, 0, 0), ncol = 2, byrow = TRUE))
print(pair)
print(pair$beta %*% pair$L)
P1 <- pair$L^2 + (pair$beta %*% pair$L)^2
print(P1 / rowSums(P1))
print(c(loading = pair$L[2, 1] / pair$L[1, 1]))
# At this observation the Gaussian likelihood contributes just exp(-sum(h)/2).
# It tilts each normal independently without changing the slopes or loadings.
print(2 * log(diag(pair$L)) - 0.2^2 / (1 - 0.6^2) / 2)
print(pair$covariance[2, 2] + 0.25^2 * pair$covariance[1, 1])
# Explosive constant case for stability selection.
print(training(matrix(c(1, 2, 4, 9))))
eligible <- pnorm(1, b[3], sqrt(V[3, 3])) - pnorm(-1, b[3], sqrt(V[3, 3]))
print(eligible)
print(qbinom(c(1e-7, 1 - 1e-7), 1024, eligible))
# One post-training pair yields no observed random walk increments. The
# process covariance posteriors therefore preserve their prior means.
print(c(Q = 0.20^2, S = 0.10^2))
# Integrate out the inverse-chi-square prior by midpoint quadrature on its CDF.
# With fixed coefficients and zero persistence the likelihood at sigma^2 is
# the product of three marginal Gaussian/lognormal densities.
df <- 64
grid <- qchisq(((1:20000) - 0.5) / 20000, df)
z <- qnorm(((1:400) - 0.5) / 400)
v <- (df - 2) * 0.2^2 / grid
u <- as.vector(y - X %*% rep(0.4, 3))
weight <- vapply(v, function(w) {
  stdev <- exp((log(1.4) + sqrt(w) * z) / 2)
  prod(vapply(u, function(residual) mean(dnorm(residual, 0, stdev)), numeric(1)))
}, numeric(1))
print(c(variance = weighted.mean(v, weight)))
# Fixed measurement covariance and uncertain coefficient innovation variance.
# Marginalizing the random walk gives a dense Gaussian likelihood for the data.
Q <- (df - 2) * 0.15^2 / grid
weight <- vapply(Q, function(w) {
  C <- matrix(0.30^2, 3, 3) + outer(0:2, 0:2, pmin) * w
  S <- diag(1.4, 3) + X %*% C %*% X
  exp(-0.5 * drop(crossprod(u, solve(S, u)))) / sqrt(det(S))
}, numeric(1))
print(c(variance = weighted.mean(Q, weight)))
# Dense two-equation control. There is no intercept. The first post-training
# predictor is zero. At the second date the predictor is (2, 1.5).
design <- kronecker(diag(2), matrix(c(2, 1.5), nrow = 1))
prior <- as.vector(t(pair$beta))
noise <- pair$covariance
C <- kronecker(matrix(c(0.09, 0.09, 0.09, 0.1125), 2, 2), diag(4))
Z <- cbind(matrix(0, 2, 4), design)
V <- solve(solve(C) + crossprod(Z, solve(noise, Z)))
print(V %*% (solve(C, rep(prior, 2)) + crossprod(Z, solve(noise, c(-1, 4)))))
# With one observation (2, 1.5) after training, integrate out the random
# loading first. At a given log variance its posterior is Gaussian.
m <- pair$L[2, 1] / pair$L[1, 1]
mu <- 2 * log(pair$L[2, 2])
weighted <- function(f) {
  integrate(function(h) {
    variance <- exp(h) + 2^2 * 0.25^2
    f(h, variance) * dnorm(h, mu, 0.25) * dnorm(1.5, 2 * m, sqrt(variance))
  }, -10, 10, rel.tol = 1e-12)$value
}
print(c(loading = weighted(function(h, v) m + (1.5 - 2 * m) * 2 * 0.25^2 / v),
        log_variance = weighted(function(h, v) h)) / weighted(function(h, v) 1))
