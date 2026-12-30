# Offline numerical controls. R stats exact Gaussian ML and conditional CSS.
options(digits = 17)
print(R.version.string)
set.seed(16039)
y <- round(arima.sim(
  list(
    ar = c(.58, 0, 0, .54, -.3132),
    ma = c(.45, 0, 0, .39, .1755)
  ),
  n = 84
) + 3, 3)
print(y)
for (method in c("CSS", "ML", "CSS-ML")) {
  fit <- arima(y,
    order = c(1, 0, 1),
    seasonal = list(order = c(1, 0, 1), period = 4), method = method,
    optim.control = list(reltol = 1e-14, ndeps = rep(1e-6, 5))
  )
  print(method)
  print(c(coef(fit), variance = fit$sigma2, ll = fit$loglik))
  if (method == "CSS") {
    print(sum(dnorm(tail(fit$residuals, 79), sd = sqrt(fit$sigma2), log = TRUE)))
  } else {
    print(predict(fit, n.ahead = 5))
  }
}

# Identical n=16 conditional response sample for all orders. The variance
# parameter is included by AIC and BIC on the fitted linear Gaussian model.
z <- c(1, 3, 2, 4, 6, 3, 4, 6, 7, 5, 3, 5, 9, 7, 8, 8, 9, 8, 6, 4)
rows <- embed(z, 5)
for (p in 0:4) {
  design <- rows[, 1 + seq_len(p), drop = FALSE]
  fit <- if (p == 0) lm(rows[, 1] ~ 1) else lm(rows[, 1] ~ design)
  k <- attr(logLik(fit), "df")
  print(c(coef(fit),
    AIC = AIC(fit), BIC = BIC(fit),
    HQ = AIC(fit, k = 2 * log(log(nobs(fit)))),
    AICc = AIC(fit, k = 2 * nobs(fit) / (nobs(fit) - k - 1))
  ))
}
growth <- diff(c(1, 2, 3, 5, 8, 4, 2, 7))
print(coef(lm(growth[-1] ~ growth[-length(growth)])))

# Regression in differences and conditional ML-divisor covariance.
x <- c(2, 4, 1, 0, 3, 8, 4, 1, 2, 3, 4, 2, 1, 2, 5, 2, 3, 1, 2, 3)
drift <- lm(diff(z) ~ diff(x))
print(coef(drift))
print(vcov(drift) * df.residual(drift) / nobs(drift))
print(arima(diff(z), order = c(0, 0, 0), xreg = diff(x))$sigma2)

# Sequential differencing controls independent of the Rust test path.
# Compute level KPSS using centered residuals and Bartlett lag products.
level_kpss <- function(y, b = 1) {
  e <- residuals(lm(y ~ 1))
  v <- sum(e^2)
  if (b > 0) {
    for (k in seq_len(b)) {
      v <- v + 2 * (1 - k / (b + 1)) * sum(head(e, -k) * tail(e, -k))
    }
  }
  sum(cumsum(e)^2) / (length(y) * v)
}

# For quarterly data the unrestricted Fourier basis spans all four lags.
# The zero-frequency restriction leaves only the mean lag in the equation.
quarterly_f <- function(y) {
  lagged <- embed(y, 5)[, -1]
  delta <- diff(y, lag = 4)
  average <- rowMeans(lagged)
  anova(lm(delta ~ average), lm(delta ~ lagged))$F[2]
}

levels <- c(1, 3, 4, 3, 6, 8, 7, 8, 11, 10, 11, 13, 15, 12, 14, 16, 13, 16, 20, 19)
for (series in list(levels, cumsum(levels))) {
  dput(series)
  print(c(level_kpss(series), level_kpss(diff(series))))
}
print(c(mean(diff(levels)^2), mean(diff(cumsum(levels), differences = 2)^2)))
dates <- seq_along(levels)
reg <- lm(levels ~ dates)
print(c(level_kpss(residuals(reg)), coef(reg), mean(residuals(reg)^2)))
set.seed(381)
season <- as.vector(filter(sample(-3:3, 64, replace = TRUE), c(0, 0, 0, 1), method = "recursive"))
stable <- sample(-5:5, 64, replace = TRUE)
for (series in list(season, stable)) {
  dput(series)
  print(c(quarterly_f(series), level_kpss(series), level_kpss(diff(series, 4))))
}
print(c(tail(season, 4), mean(diff(season, 4)^2)))
# Independent Gaussian seasonal random walk calibration at the same length.
set.seed(8047)
null <- replicate(4999, quarterly_f(filter(rnorm(64), c(0, 0, 0, 1), method = "recursive")))
print(quantile(null, .95))
