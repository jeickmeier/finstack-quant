# Offline reference for separation.rs, base R 4.6.1. Run outside tests.
options(digits = 16)
a <- c(-2, -1, -1, -1, 0, 0, 1, 4)
data <- as.matrix(expand.grid(a, -a))
cat("Observation-major sample\n", paste(sprintf("%.0f.", as.vector(t(data))), collapse = ","), "\n")
sd_ml <- sqrt(mean(a^2))
cat("Gaussian variance ratio diagnostic", 2 * log(4)^2, pchisq(2 * log(4)^2, 1, lower.tail = FALSE), "\n")
cat("Independent product ML scale", sd_ml, "\n")
# All mixed moments factor exactly, including third- and fourth-order
# cumulants. The covariance estimator for the coefficients is the
# sandwich of analytic moment derivatives with multinomial covariance.
z <- data / sd_ml
u <- z[, 1]
v <- z[, 2]
m <- cbind(1 - u^2, -u * v, 1 - v^2, -u^3 * v, -v^3 * u)
d <- rbind(
  c(-2, 0, 0, 0), c(0, -1, -1, 0), c(0, 0, 0, -2),
  c(0, -3, -mean(u^4), 0), c(0, -mean(v^4), -3, 0)
)
print(solve(t(d) %*% solve(crossprod(m), d)) / nrow(z)^2)
# Independence factors make the diagonal scale parameters separately
# estimable at a stationary point. Optimize in raw impact units. Check
# curvature of the full four-parameter likelihood at this solution.
for (model in c("student", "skew", "mixture", "pseudo")) {
  logd <- function(x, j) {
    if (model == "student") {
      s <- sqrt(3 / 5)
      return(dt(x / s, df = 5, log = TRUE) - log(s))
    }
    if (model == "skew") {
      shape <- c(2, -2)[j]
      mu <- sqrt(2 / pi) * shape / sqrt(1 + shape^2)
      sd <- sqrt(1 - mu^2)
      return(log(2 * sd) + dnorm(x * sd + mu, log = TRUE) + pnorm(shape * (x * sd + mu), log.p = TRUE))
    }
    if (model == "mixture") {
      sd <- 1 / sqrt(.8 + .2 * 9)
      return(log(.8 * dnorm(x, sd = sd) + .2 * dnorm(x, sd = 3 * sd)))
    }
    dlogis(x, scale = sqrt(3) / pi, log = TRUE)
  }
  loss <- function(b) -sum(logd(a / b, 1) - log(b))
  b <- optimize(loss, c(.2, 10), tol = 1e-12)$minimum
  nll <- function(p) {
    q <- matrix(p, 2, 2)
    shocks <- z %*% q
    -sum(logd(shocks[, 1], 1) + logd(shocks[, 2], 2) + log(abs(det(q)))) + 2 * nrow(z) * log(sd_ml)
  }
  p <- c(sd_ml / b, 0, 0, sd_ml / b)
  h <- optimHess(p, nll, control = list(ndeps = rep(1e-4, 4)))
  print(model)
  print(c(impact = b, objective = nll(p), minimal_curvature = min(eigen(h)$values), variance = solve(h)[1, 1]))
}
# Conditional pseudo-likelihood robust and OPG errors using the analytic
# per-component logistic score on the raw transformed shocks.
s <- sqrt(3) / pi
p <- uniroot(function(t) mean(1 / t - u * tanh(t * u / (2 * s)) / s), c(.1, 10), tol = 1e-12)$root
s1 <- tanh(p * u / (2 * s)) / s
s2 <- tanh(p * v / (2 * s)) / s
scores <- cbind(1 / p - u * s1, -v * s1, -u * s2, 1 / p - v * s2)
H <- optimHess(c(p, 0, 0, p), nll, control = list(ndeps = rep(1e-4, 4)))
print(c(
  opg = solve(crossprod(scores))[1, 1],
  sandwich = (solve(H) %*% crossprod(scores) %*% solve(H))[1, 1]
))
# Profile Student degrees of freedom in raw scale against a scale optimum.
student <- function(df) optimize(function(b) -sum(dt(a / b, df, log = TRUE) - log(b)), c(.2, 8), tol = 1e-12)
deg <- optimize(function(d) student(d)$objective, c(2.01, 200), tol = 1e-12)
print(c(df = deg$minimum, objective = 16 * deg$objective, impact = student(deg$minimum)$minimum * sqrt(deg$minimum / (deg$minimum - 2))))
# AR(1) latent log volatility via direct Gaussian conditioning, independent
# of the Kalman filter and smoother in the engine.
proxy <- c(-1, 1, -1, 1, -2, 2, -2, 2)
C <- .4 / (1 - .7^2) * .7^abs(outer(1:8, 1:8, "-"))
smoother <- C %*% solve(C + diag(pi^2 / 2, 8), log(proxy^2) - digamma(.5) - log(2))
print(smoother)
print(mean((c(rep(.4, 4), rep(1.6, 4)) - 1) * smoother))

# Gaussian GARCH on a separate proxy. The ML initial variance is fixed.
g <- c(.5, -.8, -.2, .6, 1., -2., 3., -1.4, .2, -.3, .6, .2, 1.2, -2.2, 3.2, -1.)
path <- function(b) {
  h <- c(mean(g^2), rep(NA, 15))
  for (i in 2:16) h[i] <- b[1] + b[2] * g[i - 1]^2 + b[3] * h[i - 1]
  h
}
gfit <- constrOptim(c(.1, .2, .3), function(b) -sum(dnorm(g, sd = sqrt(path(b)), log = TRUE)),
  grad = NULL, ui = rbind(diag(3), c(0, -1, -1)), ci = c(0, 0, 0, -1),
  control = list(maxit = 2000, reltol = 1e-14)
)
print(gfit$par)
print(log(path(gfit$par)))
# Interior example used for the regression test, separate from the
# boundary example above. Original simulated observations frozen here.
g <- c(-1.04, -1.161, -1.093, .31, .167, .747, .338, .218, .162, .058, .464, .337, .919, -.12, -.976, -.239)
gfit <- constrOptim(c(.1, .2, .3), function(b) -sum(dnorm(g, sd = sqrt(path(b)), log = TRUE)),
  grad = NULL, ui = rbind(diag(3), c(0, -1, -1)), ci = c(0, 0, 0, -1),
  control = list(maxit = 2000, reltol = 1e-14)
)
print(gfit$par)
print(log(path(gfit$par)))
# First diagonal entry of a weighted covariance differs from its
# eigenvalue when posterior weights vary across the four sign pairs.
raw <- rbind(c(-1, -2), c(-1, 2), c(1, -2), c(1, 2), c(-2, -1), c(-2, 1), c(2, -1), c(2, 1))
mom <- crossprod(raw, raw * drop(smoother - mean(smoother))) / 20
print(mom)
print(eigen(mom, symmetric = TRUE))
