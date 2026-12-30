# Independent controls in base R 4.6.1, run offline only. Direct joint
# measurement covariance, no recursive state filter.
options(digits = 16)
joint <- function(y, prior, basis, start) {
  observed <- which(!is.na(y))
  forecast <- (length(y) + 1):nrow(prior)
  y <- y[observed]
  n <- length(y)
  covariance <- function(p) {
    prior + Reduce("+", Map("*", exp(p), basis))
  }
  objective <- function(p) {
    v <- covariance(p)[observed, observed]
    0.5 * (n * log(2 * pi) + as.numeric(determinant(v)$modulus) + sum(y * solve(v, y)))
  }
  derivative <- function(p) {
    precision <- solve(covariance(p)[observed, observed])
    w <- precision %*% y
    0.5 * exp(p) * vapply(basis, function(b) {
      b <- b[observed, observed]
      sum(precision * b) - sum(w * (b %*% w))
    }, 0.0)
  }
  out <- optim(log(start), objective, derivative, method = "BFGS", control = list(reltol = 1e-14))
  stopifnot(out$convergence == 0)
  v <- covariance(out$par)
  weights <- v[forecast, observed] %*% solve(v[observed, observed])
  print(list(
    variance = exp(out$par), ll = -out$value, score = derivative(out$par),
    forecast = drop(weights %*% y), forecast_variance = diag(v[forecast, forecast] - weights %*% v[observed, forecast])
  ))
}
ys <- c(0.1, 1.4, -0.2, 2.8, 1.9, 3.2, 4.3, 2.6, 4.1, 4.4, 6.3, 4.2, 5.9, 6.7)
dates <- 0:15
joint(ys, matrix(1, 16, 16), list(diag(16), outer(dates, dates, pmin)), c(1, 0.5))
dates <- 0:41
walk <- outer(dates, dates, pmin)
slope <- outer(dates, dates, function(t, j) pmax(t - j - 1, 0))
trend <- 1 + outer(dates, dates)
set.seed(844)
yt <- round(drop(t(chol(trend + 0.5 * diag(42) + 0.3 * walk + 0.1 * tcrossprod(slope))) %*% rnorm(42)), 2)[1:40]
yt[c(7, 18)] <- NA
print(yt)
joint(yt, trend, list(diag(42), walk, tcrossprod(slope)), c(0.5, 0.3, 0.1))
x <- rep(c(1, -1, 0, -2, 2, 1), 7)
sensitivity <- outer(x, x)
regression <- 1 + sensitivity
yd <- round(drop(t(chol(regression + 0.5 * diag(42) + 0.3 * walk + 0.1 * walk * sensitivity)) %*% rnorm(42)), 2)[1:40]
print(yd)
joint(yd, regression, list(diag(42), walk, walk * sensitivity), c(0.5, 0.3, 0.1))
# Stationary AR(1) with correlated shocks. Unit-scale covariance of y
# has variance 1.5 and lag-h covariance 0.5^h + 0.25*0.5^(h-1).
v <- 1.5 * 0.5^abs(outer(0:13, 0:13, "-"))
n <- length(ys)
mu <- sum(solve(v, ys)) / sum(solve(v))
u <- sum((ys - mu) * solve(v, ys - mu)) / n
print(c(mu = mu, scale = u, ll = -0.5 * (n * (log(2 * pi * u) + 1) + as.numeric(determinant(v)$modulus))))
# Bivariate observations independent across dates
z <- c(1, 2, -1, -1, 0, 3, 0, -2)
v <- kronecker(diag(4), matrix(c(1, .25, .25, 1), 2, 2))
print(sum(z * solve(v, z)) / length(z))
# Local level with diffuse initial value and explicit fixed Q = 0.
# Eliminate the flat mean with a unit-Jacobian contrast.
h <- var(ys)
print(c(h = h, ll = -0.5 * ((n - 1) * (log(2 * pi * h) + 1) + log(n))))
# Constrained measurement noise with Q=0, P0=1 and y orthogonal to 1.
yb <- rep(c(0.25, -0.25), 3)
v <- matrix(1, 6, 6) + 0.5 * diag(6)
print(0.5 * (sum(solve(v, yb)^2) - sum(diag(solve(v)))) / 6)
# Deterministic unit state with a common affine observation loading.
design <- data.frame(y = c(1.2, 3, 4.1, 5.8), x = c(0.5, 1, 1.5, 2))
line <- lm(I(y - 1) ~ 0 + x, data = design)
print(coef(line))
print(1 + predict(line, data.frame(x = c(2.5, 3))))
print(-0.5 * (4 * log(2 * pi) + deviance(line)))
# Same state with upper instead of lower bound and larger measurement spread.
yu <- rep(c(2, -2), 3)
print(0.5 * (sum(solve(v, yu)^2) - sum(diag(solve(v)))) / 6)
