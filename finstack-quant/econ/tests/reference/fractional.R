# Independent offline reference for fractional.rs. Base R 4.6.1.
# Dense linear solves, direct gamma ratios and QR regression.
options(digits = 17)
x <- c(2, -1, 4, 3, 1, -2, 3, 1, 0, 2, -3, -1)
n <- length(x)
for (trim in c(0, 1)) {
  j <- (trim + 1):5
  f <- 2 * pi * j / n
  intensity <- Mod(fft(x)[1 + j])^2 / (2 * pi * n)
  z <- -2 * log(2 * sin(f / 2))
  fit <- lm(log(intensity) ~ z)
  root <- uniroot(function(d) weighted.mean(log(f), f^(2 * d) * intensity) - mean(log(f)),
    c(-2, 2),
    tol = 1e-15
  )$root
  beta <- coef(fit)[2]
  se <- pi / sqrt(6 * sum((z - mean(z))^2))
  print(c(
    d = beta, se = se, p = 2 * pnorm(-abs(beta / se)), local = root,
    local_p = 2 * pnorm(-abs(2 * sqrt(length(j)) * root)), reg = summary(fit)$coefficients[2, 2]
  ))
}


print((-1)^(0:5) * choose(.25, 0:5))
# Conditional regression by dense triangular matrices for the lag operators.
# Initial observations up to p condition the scored sample; shocks start at p+1.
conditional <- function(x, d, mu = 0, ar = numeric(), ma = numeric(), k = 5, v = NULL, h = 3) {
  n <- length(x)
  m <- n + h
  p <- length(ar)
  op <- function(a) {
    A <- toeplitz(c(1, a, numeric(m - 1 - length(a))))
    A[upper.tri(A)] <- 0
    A
  }
  W <- op(-ar) %*% op((-1)^(1:k) * choose(d, 1:k))
  S <- (1 + p):m
  L <- solve(op(ma)[S, S], W[S, ])
  b <- (n + 1):m
  i <- seq_len(n - p)
  j <- (n - p + 1):(m - p)
  shocks <- drop(L[i, 1:n] %*% (x - mu))
  if (is.null(v)) v <- mean(shocks^2)
  future <- solve(L[j, b])
  list(
    ll = sum(dnorm(shocks, sd = sqrt(v), log = TRUE)), v = v, shocks = shocks,
    forecasts = drop(mu - future %*% L[j, 1:n] %*% (x - mu)), fv = v * diag(tcrossprod(future))
  )
}
# Gaussian conditioning on the entire Toeplitz matrix. No innovation recursion.
stationary <- function(x, d, mu = 0, ar = numeric(), ma = numeric(), k = 5, v = NULL, h = 3) {
  n <- length(x)
  m <- n + h
  response <- if (length(ar) + length(ma)) c(1, ARMAtoMA(ar = ar, ma = ma, lag.max = k)) else 1
  A <- matrix(0, m, m + k)
  for (i in seq_len(m)) A[i, i - 1 + seq_along(response)] <- response
  lag <- 0:(m + k - 1)
  g <- (-1)^lag * gamma(1 - 2 * d) / (gamma(1 - d + lag) * gamma(1 - d - lag))
  G <- A %*% toeplitz(g) %*% t(A)
  a <- 1:n
  b <- (n + 1):m
  S <- G[a, a]
  z <- x - mu
  X <- solve(S, z)
  if (is.null(v)) v <- drop(crossprod(z, X)) / n
  scale <- diag(chol(S))
  list(
    ll = -0.5 * (n * log(2 * pi * v) + log(det(S)) + drop(crossprod(z, X)) / v), v = v,
    shocks = drop(solve(t(chol(S)), z)) * scale, innovation_variance = v * scale^2,
    forecasts = drop(mu + G[b, a] %*% X),
    fv = v * diag(G[b, b] - G[b, a] %*% solve(S, G[a, b]))
  )
}
for (method in list(conditional, stationary)) {
  print(method(x, .25, mu = .75, ar = .35, ma = -.2, k = 5, v = 2))
  fit <- optimize(function(d) -method(x, d)$ll, c(-.48, .48), tol = 1e-12)
  print(fit)
  print(method(x, fit$minimum))
}
# Ordinary AR(1), fixed zero fractional order and no mean.
print(arima(x, order = c(1, 0, 0), fixed = 0.5, include.mean = FALSE, method = "ML"))
print(arima(x, order = c(1, 0, 0), include.mean = FALSE, method = "ML"))
# Exact AR(1) mean-zero profile. Optimize the stationary Toeplitz likelihood.
ar_profile <- function(r) {
  K <- toeplitz(r^(0:(n - 1))) / (1 - r^2)
  scale <- drop(crossprod(x, solve(K, x))) / n
  c(ll = -0.5 * (n * (log(2 * pi * scale) + 1) + log(det(K))), scale = scale)
}
r <- optimize(function(r) -ar_profile(r)[1], c(-0.95, 0.95), tol = 1e-12)$minimum
print(c(r = r, ar_profile(r)))
# AR slope and mean, conditional on d = 1/4.
bfit <- optim(c(0, 0), function(b) -conditional(x, .25, mu = b[2], ar = b[1])$ll,
  method = "BFGS", control = list(reltol = 1e-14, ndeps = c(1e-6, 1e-6))
)
print(bfit)
print(conditional(x, .25, mu = bfit$par[2], ar = bfit$par[1]))

# The unconstrained solution here lies above the local Whittle bound.
boundary <- c(-2, 0, 2, 1, -1, -2, 1, 0, 2, 1, -1, 0)
f <- 2 * pi * (2:5) / length(boundary)
power <- Mod(fft(boundary)[3:6])^2
print(uniroot(function(d) weighted.mean(log(f), power * f^(2 * d)) - mean(log(f)), c(-2, 2), tol = 1e-15)$root)

# Supplied d = 0 with nontrivial AR and MA orders, same fixed parameters.
# ARMA autocorrelations from stats, scaled using the analytic lag-zero
# variance of ARMA(1,1) with positive MA sign.
print(conditional(x, 0, mu = .75, ar = .35, ma = -.2, k = 5, v = 2))
rho <- ARMAacf(ar = .35, ma = -.2, lag.max = n + 2)
G <- toeplitz(rho) * 2 * (1 + 2 * .35 * (-.2) + .2^2) / (1 - .35^2)
a <- 1:n
b <- (n + 1):(n + 3)
S <- G[a, a]
z <- x - .75
print(drop(.75 + G[b, a] %*% solve(S, z)))
print(diag(G[b, b] - G[b, a] %*% solve(S, G[a, b])))
print(-.5 * (n * log(2 * pi) + log(det(S)) + drop(crossprod(z, solve(S, z)))))

# Anti-persistent fractional noise, no AR or MA.
print(stationary(x, -.3, v = 1))

# Matched diffseries cases. The 12 values have sample mean 0.75.
# Retain every available lag for conditional filtering of this sample.
for (d in c(.25, -.3)) {
  print(conditional(x, d, mu = .75, k = 11, v = 1)$shocks)
}
