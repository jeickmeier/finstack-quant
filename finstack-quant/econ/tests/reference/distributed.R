options(digits = 16)
x <- c(1, 4, 2, 3, 7, 6, 5, 10, 9, 8)
y <- c(1, 2, 5, 2, 3, 6, 7, 7, 11, 10)
fit <- lm(diff(y) ~ y[-10] + x[-10] + diff(x))
print(coef(fit))
print(coef(summary(fit)))
print(anova(lm(diff(y) ~ diff(x)), fit))
xx <- c(1, 3, 2, 4, 3, 8, 4, 5, 2, 7, 6, 3, 8, 4)
yy <- c(3, 2, 7, 5, 6, 1)
m <- lm(yy ~ xx[seq(2, 12, 2)] + xx[seq(1, 11, 2)])
print(coef(m))
print(sum(coef(m) * c(1, 4, 8)))
print(anova(lm(diff(y) ~ diff(x)), fit)$F[2])
print(fitted(fit) + y[-10])
print(coef(summary(fit)))
for (case in 1:5) {
  D <- data.frame(Y = diff(y), yl = y[-10], xl = x[-10], dx = diff(x), t = 1:9)
  m <- lm(as.formula(c("Y~0+yl+xl+dx", "Y~yl+xl+dx", "Y~yl+xl+dx", "Y~yl+xl+dx+t", "Y~yl+xl+dx+t")[case]), D)
  r <- lm(as.formula(c("Y~0+dx", "Y~0+dx", "Y~dx", "Y~dx", "Y~dx+t")[case]), D)
  print(c(case, anova(r, m)$F[2], coef(summary(m))["yl", 3]))
}
p <- c(0, cumsum(pmax(diff(x), 0)))
n <- c(0, cumsum(pmin(diff(x), 0)))
N <- lm(diff(y) ~ y[-10] + p[-10] + n[-10] + diff(p) + diff(n))
print(coef(N))
print(-coef(N)[3:4] / coef(N)[2])
print(anova(lm(diff(y) ~ y[-10] + x[-10] + diff(p) + diff(n)), N)$F[2])
print(anova(lm(diff(y) ~ y[-10] + p[-10] + n[-10] + diff(x)), N)$F[2])
print(anova(fit, N)$F[2])
# ARDL(1,1) hand control with residuals orthogonal to ylag, x and xlag.
# Draw a vector orthogonal to the three predetermined columns (1, x, lagged x).
# Its overall scale is determined by the last normal equation for lagged y.
x0 <- c(1, 4, 2, 3, 7, 6, 5, 10, 9, 8, 6, 1, 3, 8, 0)
u <- resid(lm(c(1, 3, 5, 2, 9, 7, 6, 8, 0, 1, 1, 2, 6, 3) ~ x0[-1] + x0[-15]))
y0 <- function(scale) c(3, filter(0.3 * x0[-1] + 0.1 * x0[-15] + scale * u, 0.5, method = "recursive", init = 3))
a <- sum(y0(0)[-15] * u)
b <- sum(y0(1)[-15] * u)
Y0 <- as.numeric(y0(a / (a - b)))
dput(Y0, control = "digits17")
print(coef(lm(Y0[-1] ~ Y0[-15] + x0[-1] + x0[-15])))
print(c(0.3, 0.55, 0.675, 0.7375))
# Direct ARDL(2,1) level comparisons on the longest common sample.
print(BIC(lm(y[3:10] ~ y[2:9] + x[3:10] + x[2:9])))
print(BIC(lm(y[3:10] ~ y[2:9] + y[1:8] + x[3:10] + x[2:9])))
# Synthetic MIDAS archive and low-frequency outcomes. Targets are prepared
# outside test execution. R optim minimizes full SSE by profiling QR solves.
set.seed(913)
z <- sample(-9:9, 68, replace = TRUE)
X <- t(vapply(seq(6, 68, 2), function(j) z[j - 0:5], integer(6)))
u <- (1:6) / 7
base <- dbeta(u, 2, 3)
w <- (base / sum(base) + 0.05) / 1.3
Y <- round(as.numeric(filter(2 + X[1:30, ] %*% w * 1.3 + rnorm(30, sd = .12),
  0.42,
  method = "recursive"
)), 4)
dput(z)
dput(Y)
report <- function(B) {
  W <- X %*% B
  fit <- lm(Y[-1] ~ Y[-30] + W[2:30, , drop = FALSE])
  beta <- coef(fit)
  f1 <- sum(c(1, Y[30], W[31, ]) * beta)
  f2 <- sum(c(1, f1, W[32, ]) * beta)
  print(list(lags = c(B %*% beta[-(1:2)]), rss = deviance(fit), forecasts = c(f1, f2)))
}
report(cbind(1, 0:5, (0:5)^2))
for (method in c("exp", "beta", "beta3")) {
  weights <- function(p) {
    raw <- if (method == "exp") exp(p[1] * 0:5 + p[2] * (0:5)^2) else dbeta(u, exp(p[1]), exp(p[2]))
    v <- raw / sum(raw)
    if (method == "beta3") v <- (v + p[3]) / (1 + 6 * p[3])
    v
  }
  rss <- function(p) {
    w <- X %*% weights(p)
    if (!all(is.finite(w))) {
      return(Inf)
    }
    deviance(lm(Y[-1] ~ Y[-30] + w[2:30]))
  }
  p <- switch(method,
    exp = c(0, 0),
    beta = c(0, 0),
    beta3 = c(0, log(2), 0)
  )
  opt <- optim(p, rss, method = "BFGS", control = list(fnscale = 100, ndeps = rep(1e-6, length(p)), reltol = 1e-14))
  stopifnot(opt$convergence == 0)
  print(opt$par)
  report(matrix(weights(opt$par), ncol = 1))
}
# Disjoint intermediate region. Independently prepared fixed sample.
y <- c(2, 6, 7, 4, 6, 0, 5, 5, 6, 0)
m <- lm(diff(y) ~ y[-10] + x[-10] + diff(x))
print(c(anova(lm(diff(y) ~ diff(x)), m)$F[2], coef(summary(m))[2, 3]))
# Paired stationary/integrated Monte Carlo control with a different generator.
set.seed(38190)
one <- function(dy, x) {
  full <- lm.fit(cbind(1, c(0, cumsum(dy)[1:39]), x[1:40], diff(x)), dy)
  reduced <- lm.fit(cbind(1, diff(x)), dy)
  s2 <- sum(full$residuals^2) / 36
  se <- sqrt(s2 * chol2inv(qr.R(full$qr))[2, 2])
  c((sum(reduced$residuals^2) - sum(full$residuals^2)) / (2 * s2), full$coefficients[2] / se)
}
nulls <- replicate(30000, {
  e <- rnorm(41)
  dy <- rnorm(40)
  c(one(dy, e), one(dy, cumsum(e)))
})
print(apply(nulls[c(1, 3), ], 1, quantile, 0.95))
print(apply(nulls[c(2, 4), ], 1, quantile, 0.05))
# Conditional Gaussian prediction intervals with known anchors.
# Direct two-period target lags and recursively propagated one-period lags.
P <- X %*% cbind(1, 0:5, (0:5)^2)
for (lead in 1:2) {
  t <- (1 + lead):30
  observed <- Y[t]
  Z <- cbind(1, Y[t - lead], P[t, ])
  fit <- lm(observed ~ 0 + Z)
  b <- coef(fit)
  v <- vcov(fit)
  var <- sigma(fit)^2
  grad1 <- c(1, Y[31 - lead], P[31, ])
  f1 <- sum(grad1 * b)
  last <- if (lead == 1) f1 else Y[30]
  d2 <- c(1, last, P[32, ])
  f2 <- sum(d2 * b)
  delta <- if (lead == 1) b[2] else 0
  grad2 <- d2 + delta * grad1
  se <- sqrt(c(grad1 %*% v %*% grad1 + var, grad2 %*% v %*% grad2 + var * (1 + delta^2)))
  zcrit <- qnorm(if (lead == 1) 0.975 else 0.95)
  print(cbind(fitted = c(f1, f2), se, lower = c(f1, f2) - zcrit * se, upper = c(f1, f2) + zcrit * se))
}
