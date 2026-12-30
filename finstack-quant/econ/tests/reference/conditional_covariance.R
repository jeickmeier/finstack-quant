# Offline R controls. Run at the workspace root. The script prints controls,
# and writes the innovation and driver inputs only if requested explicitly.
source("finstack-quant/econ/tests/reference/correlation.R")
corrected <- function(p, report = FALSE) {
  if (min(p) < 0 || sum(p) >= 1) {
    return(1e10)
  }
  u <- z
  for (j in 1:2) {
    q <- 1
    for (i in 1:n) {
      u[i, j] <- z[i, j] * sqrt(q)
      q <- (1 - sum(p)) + p[1] * u[i, j]^2 + p[2] * q
    }
  }
  s <- cov2cor(crossprod(u))
  q <- s
  ll <- 0
  for (i in 1:n) {
    r <- cov2cor(q)
    ll <- ll - (log(det(r)) + sum(z[i, ] * solve(r, z[i, ])) - sum(z[i, ]^2)) / 2
    q <- (1 - sum(p)) * s + p[1] * tcrossprod(u[i, ]) + p[2] * q
  }
  h <- diag(sqrt(sapply(margins, function(m) m$nextvar)))
  if (report) list(p = p, ll = ll, target = s, covariance = h %*% cov2cor(q) %*% h) else -ll
}
res <- optim(c(.3, .45), corrected, method = "Nelder-Mead", control = list(reltol = 1e-14))
stopifnot(res$convergence == 0)
print(corrected(res$par, TRUE))
host <- cbind(
  c(2, 1, -2, 4, 3, 5, 2, 1, -3, -4, 1, 3, -2, 2, 1, -1, 5, -2, 2, 1, -2),
  c(1, 2, -3, 2, 2, 3, 2, 1, 2, 5, -1, -1, 3, -1, -1, 1, -4, -1, 3, 1, -2)
) / 100
print(colMeans(host^2))
loss <- function(x, h) {
  sum(dnorm(backsolve(chol(h), x, transpose = TRUE), log = TRUE)) - log(det(h)) / 2
}
bekk <- function(p, x, initial = crossprod(x) / nrow(x), report = FALSE) {
  d <- (length(p) - 3) / 2
  a <- diag(rep_len(p[3 + seq_len(d)], 2))
  b <- diag(rep_len(p[3 + d + seq_len(d)], 2))
  if (min(p[c(1, 3)]) <= 0 || max(diag(a)^2 + diag(b)^2) >= 1) {
    return(1e7)
  }
  base <- tcrossprod(matrix(c(p[1:2], 0, p[3]), 2))
  h <- initial
  ll <- 0
  for (i in seq_len(nrow(x))) {
    ll <- ll + loss(x[i, ], h)
    h <- base + tcrossprod(a %*% x[i, ]) + b %*% h %*% b
  }
  if (report) list(p = p, ll = ll, h = h, second = base + a %*% h %*% a + b %*% h %*% b) else -ll
}
for (p in list(c(.5, 0, 1, .5, .5), c(.5, 0, 1, .5, -.25, .5, .75))) {
  print(bekk(p, rbind(c(2, -1), c(-1, 2)), diag(c(1, 2)), TRUE))
}
set.seed(241)
base <- matrix(c(.1, .05, .05, .2), 2)
a <- diag(c(.6, .45))
b <- diag(c(.7, .75))
h <- diag(2)
panel <- matrix(0, n, 2)
for (i in 1:n) {
  panel[i, ] <- rnorm(2) %*% chol(h)
  h <- base + tcrossprod(a %*% panel[i, ]) + b %*% h %*% b
}
for (d in 1:2) {
  fit <- optim(c(.3, .15, .4, rep(c(.5, .7), each = d)), bekk, x = panel, method = "BFGS", control = list(ndeps = rep(1e-5, 3 + 2 * d), reltol = 1e-14))
  stopifnot(fit$convergence == 0)
  print(bekk(fit$par, panel, report = TRUE))
}
driver <- round(rnorm(n + 3), 6)
past <- embed(driver, 3)
long <- exp(-9 + .8 * past %*% c(9, 4, 1) / 14)
r <- numeric(n)
g <- 1
for (i in 1:n) {
  r[i] <- sqrt(g * long[i]) * rnorm(1)
  g <- .15 + .25 * r[i]^2 / long[i] + .6 * g
}
midas <- function(p, report = FALSE) {
  if (p[3] < 1 || min(p[4:5]) < 0 || sum(p[4:5]) >= 1) {
    return(1e8)
  }
  w <- (1 - (1:3) / 4)^(p[3] - 1)
  tau <- as.vector(exp(p[1] + p[2] * past %*% w / sum(w)))
  short <- 1
  for (i in 1:n) short[i + 1] <- 1 - sum(p[4:5]) + p[4] * r[i]^2 / tau[i] + p[5] * short[i]
  v <- tau * short
  ll <- sum(dnorm(r, sd = sqrt(v[1:n]), log = TRUE))
  if (report) list(p = p, ll = ll, nextvar = tail(v, 1)) else -ll
}
fit <- nlminb(c(-9, .7, 2.5, .2, .6), midas, control = list(rel.tol = 1e-11))
stopifnot(fit$convergence == 0)
print(midas(fit$par, TRUE))
if ("--inputs" %in% commandArgs(trailingOnly = TRUE)) {
  jsonlite::write_json(list(correlation = X, innovations = panel, returns = r, driver = driver),
    "finstack-quant/econ/tests/data/conditional_covariance.json",
    digits = 17
  )
}
print(sum(dnorm(c(.01, 0, -.02), sd = sqrt(1.e-4 * c(1.5, 1.25, .925)), log = TRUE)))
for (fixed in c(FALSE, TRUE)) {
  allr <- c(1, -1, 2, 0, -2, 3)
  rv <- if (fixed) {
    tapply(diff(log(c(100, 200, 100, 100, 100, 200, 200)))^2, c(3, 3, 4, 4, 5, 5), sum)
  } else {
    rowSums(embed(allr^2, 2))
  }
  by_release <- as.vector(exp(.1 * embed(as.vector(rv), 2) %*% c(2, 1) / 3))
  if (fixed) {
    # A separate one-return control. Scoring only the final return drops
    # the first eligible day in the last block and resets the multiplier.
    one <- dnorm(3, sd = sqrt(by_release[1] * 1.5), log = TRUE)
    nextvar <- by_release[2] * (.3 + .2 * 9 / by_release[1] + .5 * 1.5)
    stopifnot(abs(one - (-4.04311818589302)) < 1e-12, abs(nextvar - 2.88417612320085) < 1e-12)
  }
  # Expand each slow exposure over every eligible trading day, including
  # the forecast. The last block has two innovations at a common exposure.
  publication <- if (fixed) c(2, 4, 6) else 2:6
  trading_days <- 1:7
  available <- findInterval(trading_days - 1, publication)
  dates <- trading_days[available >= 2]
  tau <- by_release[available[dates] - 1]
  current <- allr[head(dates, -1)]
  short <- 1.5
  for (i in seq_along(current)) short[i + 1] <- .3 + .2 * current[i]^2 / tau[i] + .5 * short[i]
  print(list(rv = rv, tau = tau, g = short, v = tau * short, ll = sum(dnorm(current, sd = sqrt(head(tau * short, -1)), log = TRUE))))
}

# Host example. Use the same limiting marginal basin as the existing
# CCC controls and profile the corrected correlation at beta = 0.
n <- nrow(host)
margins <- lapply(1:2, function(j) {
  v <- host[, j]
  objective <- function(beta) {
    -sum(dnorm(v, sd = sqrt(mean(v^2) * beta^(0:20)), log = TRUE))
  }
  b <- optimize(objective, c(.89, 1), tol = 1e-13)$minimum
  list(nextvar = mean(v^2) * b^21, z = v / sqrt(mean(v^2) * b^(0:20)))
})
z <- sapply(margins, function(m) m$z)
a <- optimize(function(a) corrected(c(a, 0)), c(.5, .999), tol = 1e-12)$minimum
stopifnot(corrected(c(a, 1e-6)) >= corrected(c(a, 0)))
print(corrected(c(a, 0), TRUE))
