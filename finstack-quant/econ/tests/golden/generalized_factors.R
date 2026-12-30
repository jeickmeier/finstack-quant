# Standalone R/LAPACK controls, outside all test runners.
options(digits = 16)
z <- cbind(
  c(1, 3, 2, 4, 7, 8, 6, 5, 9, 7, 8, 12),
  c(5, 6, 2, 4, 3, 1, 8, 7, 5, 9, 10, 7),
  c(9, 8, 6, 2, 1, 3, 5, 7, 6, 4, 6, 1),
  c(2, 3, 1, 4, 7, 9, 6, 8, 4, 3, 7, 8)
)
recover <- function(z) {
  n <- nrow(z)
  mu <- colMeans(z, na.rm = TRUE)
  x <- scale(z, center = mu, scale = FALSE)
  sd <- sqrt(colMeans(x^2, na.rm = TRUE))
  x <- scale(x, center = FALSE, scale = sd)
  # Five bins and all signed lags, oriented as response time minus regressor time.
  products <- lapply(0:2, function(h) {
    y <- x[seq_len(n - h) + h, ]
    u <- x[seq_len(n - h), ]
    a <- crossprod(!is.na(y), !is.na(u))
    y[is.na(y)] <- 0
    u[is.na(u)] <- 0
    crossprod(y, u) / a * (n - h) / n * (1 - h / 3)
  })
  g <- c(products, lapply(rev(products[-1]), t))
  bins <- lapply(0:4, function(k) {
    S <- Reduce("+", Map("*", g, exp(-2i * pi * k * (0:4) / 5)))
    e <- eigen(S, symmetric = TRUE)
    v <- e$vectors
    d <- pmax(e$values, 0)
    p <- v[, 1:2] %*% Conj(t(v[, 1:2]))
    a <- v %*% diag(d) %*% Conj(t(v))
    list(total = a, signal = p %*% a, project = p, eigen = d, clip = sum(abs(pmin(e$values, 0))))
  })
  invert <- function(field, h, idx = 0:4) {
    Re(Reduce("+", lapply(idx, function(k) bins[[k + 1]][[field]] * exp(2i * pi * k * h / 5))) / 5)
  }
  # Wiener-Kolmogorov projection on the last two rows with no rank truncation.
  wk <- function(h = 0, idx = 0:4) {
    last <- c(x[n, ], x[n - 1, ])
    mask <- !is.na(last)
    zero <- invert("total", 0)
    lag <- invert("total", 1)
    V <- rbind(cbind(zero, lag), cbind(t(lag), zero))
    cross <- cbind(invert("signal", h, idx), invert("signal", h + 1, idx))
    drop(cross[, mask] %*% solve(V[mask, mask], last[mask])) * sd
  }
  v <- invert("total", 0)
  c0 <- invert("signal", 0)
  predict <- function(i, h = 0) {
    ok <- !is.na(x[i, ])
    # Cholesky whitening instead of diagonal whitening.
    w <- solve(chol(v[ok, ok]))
    r <- w %*% eigen(t(w) %*% c0[ok, ok] %*% w, symmetric = TRUE)$vectors[, 1:2]
    drop(invert("signal", h)[, ok] %*% tcrossprod(r) %*% x[i, ok])
  }
  now <- t(vapply(seq_len(n), predict, numeric(4)))
  # Fill a separate array only for the two-sided convolution. Both
  # forecast functions must read the original vintage and its original mask.
  convolution <- x
  convolution[is.na(x)] <- now[is.na(x)]
  filter <- function(idx) {
    t(vapply(seq_len(n), function(i) {
      step <- function(j) invert("project", i - j, idx) %*% convolution[j, ]
      drop(Reduce("+", lapply(max(1, i - 2):min(n, i + 2), step)))
    }, numeric(4)))
  }
  restore <- function(a) t(t(a) * sd + mu)
  e <- bins[[2]]$eigen
  list(
    wk_now = wk() + mu, wk_future = wk(1) + mu, wk_band = wk(0, c(1, 4)), mean = mu, sd = sd, common = restore(filter(0:4)), now = restore(now), cycles = t(t(filter(c(1, 4))) * sd),
    forecasts = restore(rbind(predict(n, 1), predict(n, 2))), index = rowMeans(now), share = sum(diag(c0)) / sum(diag(v)),
    ratios = diff(e)[1:2] / diff(e)[2:3], load = bins[[2]]$project[1, 3], power = e, clip = sapply(bins, "[[", "clip"),
    covariance = c0[3, 2], gammas = list(c0, invert("signal", 1), invert("signal", 2))
  )
}
a <- recover(z)
print(a)
ragged <- z
ragged[3:5, 2] <- NA
ragged[11:12, 1] <- NA
ragged[12, 4] <- NA
b <- recover(ragged)
print(b[c("clip", "share", "now", "forecasts", "common", "index")])
integrated <- recover(diff(z))
print(t(apply(integrated$now, 2, cumsum)) + z[1, ])
print(t(apply(integrated$common, 2, cumsum)) + z[1, ])
print(vapply(7:12, function(i) recover(z[(i - 6):i, ])$now[7, 2], numeric(1)))
# Externally calibrated illustrative cutoff, not an exact finite-panel level.
set.seed(20261230)
spacing <- replicate(2000, {
  v <- diag(rnorm(40))
  v[row(v) == col(v) + 1] <- sqrt(rchisq(39, 2 * (39:1)) / 2)
  gaps <- diff(eigen(v, symmetric = TRUE, only.values = TRUE)$values[1:4])
  max(gaps[1:2] / gaps[2:3])
})
print(quantile(spacing, 0.95))
sparse <- z
sparse[c(1, 5, 8, 9, 12), 3] <- NA
print(recover(sparse)[c("share", "clip")])

print(recover(ragged)[c("wk_now", "wk_future", "wk_band")])
# Common covariance Yule-Walker slopes from two overlapping q+1 blocks.
# Sample covariance PCA via R's LAPACK SVD on filtered observations.
block_var <- function(y, fit, order = 1) {
  A <- matrix(0, 4, 4 * order)
  M <- fit$gammas
  predictors <- if (order == 1) M[[1]] else rbind(cbind(M[[1]], M[[2]]), cbind(t(M[[2]]), M[[1]]))
  cross <- do.call(cbind, M[2:(1 + order)])
  for (group in list(c(1, 2, 3), c(4, 1, 2))) {
    chosen <- if (group[1] == 1) group else 4
    j <- if (order == 1) group else c(group, 4 + group)
    A[chosen, j] <- cross[chosen, j, drop = FALSE] %*% solve(predictors[j, j])
  }
  Z <- scale(y, center = fit$mean, scale = fit$sd)
  X <- embed(Z, 1 + order)
  residuals <- X[, 1:4] - X[, -(1:4)] %*% t(A)
  pcs <- prcomp(residuals)
  orient <- apply(pcs$rotation[, 1:2], 2, function(v) sign(v[which.max(abs(v))]))
  impact <- pcs$rotation[, 1:2] %*% diag(orient * pcs$sdev[1:2])
  innovations <- pcs$x[, 1:2] %*% diag(orient / pcs$sdev[1:2])
  first <- A[, 1:4] %*% impact
  second <- A[, 1:4] %*% first
  if (order == 2) second <- second + A[, 5:8] %*% impact
  companion <- if (order == 1) A else rbind(A, cbind(diag(4), matrix(0, 4, 4)))
  print(list(
    slopes = diag(fit$sd) %*% A %*% diag(rep(1 / fit$sd, order)),
    share = sum(pcs$sdev[1:2]^2) / sum(pcs$sdev^2),
    radius = max(Mod(eigen(companion)$values)),
    initial = innovations[1, ], final = innovations[nrow(innovations), ],
    responses = cbind(impact, first, second) * fit$sd
  ))
}
block_var(z, a)
block_var(z, a, 2)
block_var(diff(z), integrated)
# Johansen case III via canonical correlation after partialling the intercept.
Y <- t(t(apply(integrated$common, 2, cumsum)) + z[1, ])[, c(4, 2, 1)]
canon <- cancor(head(Y, -1), diff(Y))
print(canon$cor^2)
print(apply(canon$xcoef, 2, function(v) v / v[which.max(abs(v))]))
