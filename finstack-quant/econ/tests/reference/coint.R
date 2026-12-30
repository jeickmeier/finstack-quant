# Independent offline controls. R 4.6.1 stats, dense Bartlett matrices,
# explicit block projections, ordinary normal equations and cancor.
options(digits = 16)
x <- c(2, 4, 3, 5, 6, 9, 8, 7, 10, 13, 11, 12, 15, 14, 16, 18)
y <- c(3, 8, 8, 10, 10, 19, 18, 12, 21, 28, 19, 22, 30, 30, 33, 35)
v <- c(6, 9, 4, 11, 12, 10, 12, 15, 16, 18, 15, 21, 19, 20, 24, 28)
u <- c(0, 1, 3, 2, 5, 4, 6, 9, 10, 11, 9, 14, 12, 13, 14, 19)
N <- length(x)
n <- N - 1
W <- function(size) {
  w <- as.matrix(dist(seq_len(size)))
  pmax(1 - w / 2, 0)
}
hac <- function(z) crossprod(z, W(NROW(z)) %*% z) / NROW(z)
schur <- function(s) 1 / solve(s)[1, 1]
ols <- lm(y ~ x)
e <- resid(ols)
tau <- function(e) coef(summary(lm(diff(e) ~ 0 + head(e, -1))))[1, 3]
print(c(ols = coef(ols), adf = tau(e)))
print(coef(lm(y[-1] ~ x[-1] + diff(x))))
print(coef(lm(y[3:15] ~ x[3:15] + diff(x)[1:13] + diff(x)[2:14] + diff(x)[3:15])))
modified <- function(y, x, trend = FALSE) {
  z <- if (trend) cbind(1, 1:N, (1:N)^2, x) else cbind(1, x)
  pilot <- lm.fit(z, y)
  eta <- cbind(pilot$residuals[-1], scale(diff(x), scale = FALSE))
  O <- hac(eta)
  S <- crossprod(eta) / n
  weights <- W(n)
  weights[upper.tri(weights)] <- 0
  L <- crossprod(eta, weights %*% eta) / n
  adjustment <- O[1, 2] / O[2, 2]
  bias <- c(rep(0, ncol(z) - 1), L[1, 2] - adjustment * L[2, 2])
  a <- z[-1, ]
  b <- y[-1] - adjustment * eta[, 2]
  Q <- solve(crossprod(a))
  fm <- Q %*% (crossprod(a, b) - n * bias)
  p <- ncol(a)
  shift <- eta %*% solve(S, L[, 2])
  ccr <- coef(lm.fit(cbind(a[, -p], x[-1] - shift), b - shift * pilot$coefficients[p]))
  scores <- sweep(a * as.numeric(b - a %*% fm), 2, bias)
  cum <- apply(scores, 2, cumsum)
  lc <- sum(diag(crossprod(cum) %*% Q)) / n / schur(O)
  test <- if (trend) as.numeric(crossprod(fm[2:3], solve(Q[2:3, 2:3] * schur(O), fm[2:3])))
  list(fm = as.vector(fm), ccr = ccr, variance = schur(O), bias = bias, cov = Q * schur(O), lc = lc, park = test)
}
print(modified(y, x))
print(modified(y, x, TRUE)$park)
ztests <- function(e) {
  df <- lm(diff(e) ~ 0 + head(e, -1))
  V <- as.numeric(hac(resid(df)))
  D <- sum(head(e, -1)^2)
  A <- unname(coef(df)) - (n * V - deviance(df)) / 2 / D
  c(za = N * A, zt = A * sqrt(D / V), v = V, d = D, m = A * D)
}
print(ztests(e))
Z <- cbind(y, x)
R <- resid(lm(Z[-1, ] ~ Z[-N, ]))
Omega <- hac(R) * n / N
print(c(pu = N^2 * schur(Omega) / sum(e^2), pz = N * sum(diag(Omega %*% solve(cov(Z) * n / N)))))
for (model in 1:4) {
  grid <- sapply(4:12, function(row) {
    time <- 1:N
    after <- time > row
    fit <- switch(model,
      lm(y ~ x + after),
      lm(y ~ x + time + after),
      lm(y ~ x * after),
      lm(y ~ (x + time) * after)
    )
    e <- resid(fit)
    c(tau(e), ztests(e)[1:2])
  })
  print(apply(grid, 1, min))
  print(apply(grid, 1, which.min) + 3L)
}
# Pooled fully modified slope via diagonal precision.
a <- modified(y, x)
b <- modified(v, u)
print(c(
  fm_a = a$fm[2], fm_b = b$fm[2], mean = (a$fm[2] + b$fm[2]) / 2,
  pooled = weighted.mean(c(a$fm[2], b$fm[2]), 1 / c(a$cov[2, 2], b$cov[2, 2]))
))
# Panel residual tests at zero augmentation.
ped <- function(z) {
  e <- resid(lm(z[, 1] ~ z[, 2]))
  pp <- ztests(e)
  lr <- schur(hac(scale(diff(z), scale = FALSE)))
  df <- lm(diff(e) ~ 0 + head(e, -1))
  c(pp, lr = lr, ss = deviance(df) / n, cross = sum(head(e, -1) * diff(e)))
}
units <- list(Z, cbind(v, u))
panel <- sapply(units, ped)
L <- panel["lr", ]
D <- sum(panel["d", ] / L)
A <- sum(panel["m", ] / L)
B <- sum(panel["cross", ] / L)
print(c(
  panel_v = N^2 * 2^1.5 / D, panel_rho = N * sqrt(2) * A / D,
  panel_pp = A / sqrt(mean(panel["v", ] / L) * D),
  panel_adf = B / sqrt(mean(panel["ss", ] / L) * D),
  group_rho = sum(panel["za", ]) / sqrt(2), group_pp = sum(panel["zt", ]) / sqrt(2),
  group_adf = sum(panel["cross", ] / sqrt(panel["d", ] * panel["ss", ])) / sqrt(2)
))
kao <- function(units) {
  w <- do.call(rbind, lapply(units, scale, scale = FALSE))
  e <- matrix(resid(lm(w[, 1] ~ 0 + w[, 2])), ncol = 2)
  df <- lm(as.vector(diff(e)) ~ 0 + as.vector(e[-N, ]))
  raw <- coef(summary(df))[1, 3]
  S <- Reduce("+", lapply(units, function(z) crossprod(diff(z)) / n))
  O <- Reduce("+", lapply(units, function(z) hac(diff(z))))
  r <- schur(S) / schur(O)
  c(
    modified = sqrt(2) * (N * coef(df)[1] + 3 * r) / sqrt(3 + 7.2 * r^2),
    df = (raw + sqrt(3 * r)) / sqrt(0.5 / r + 0.3 * r), unadjusted = (raw + sqrt(3)) / sqrt(.8)
  )
}
print(kao(units))
west <- function(z) {
  dy <- diff(z[, 1])
  dx <- diff(z[, 2])
  fy <- head(z[, 1], -1)
  fx <- head(z[, 2], -1)
  fit <- lm(dy ~ fy + fx + dx)
  e <- resid(fit)
  net <- dy - dx * coef(fit)[4]
  a <- sqrt(hac(e) / hac(net))
  r <- resid(lm(fy ~ fx + dx))
  c(
    t = coef(summary(fit))[2, 3], scaled = n * coef(fit)[2] / as.numeric(a),
    den = sum(r^2), num = sum(r * dy) / as.numeric(a), variance = as.numeric(hac(net))
  )
}
parts <- sapply(units, west)
alpha <- sum(parts["num", ]) / sum(parts["den", ])
print(c(gt = mean(parts[1, ]), ga = mean(parts[2, ]), pt = alpha * sqrt(sum(parts["den", ]) / mean(parts[5, ])), pa = n * alpha))
# NumPy PCG64 initial state 43 and increment 1, advance(1), next 190 words modulo 15.
starts <- matrix(c(
  5, 1, 3, 1, 12, 1, 2, 14, 2, 8, 12, 14, 6, 2, 10, 8, 0, 5, 10,
  14, 10, 8, 1, 13, 5, 0, 6, 5, 6, 1, 9, 12, 7, 14, 8, 8, 1, 3,
  11, 10, 13, 11, 13, 0, 11, 13, 9, 6, 6, 3, 6, 3, 4, 0, 1, 2, 10,
  3, 7, 5, 8, 14, 11, 4, 0, 10, 11, 12, 0, 5, 12, 10, 8, 7, 6, 11,
  14, 0, 5, 4, 6, 7, 13, 14, 11, 13, 12, 10, 4, 2, 2, 4, 10, 14, 3,
  5, 3, 11, 5, 13, 6, 4, 3, 0, 3, 11, 4, 10, 7, 4, 5, 12, 1, 2,
  6, 12, 5, 3, 0, 6, 5, 13, 14, 11, 8, 1, 9, 7, 10, 14, 4, 13, 3,
  0, 8, 13, 7, 6, 0, 2, 7, 5, 9, 8, 10, 6, 5, 3, 12, 11, 8, 8,
  2, 2, 8, 6, 14, 12, 12, 11, 12, 7, 9, 3, 8, 5, 0, 9, 14, 4, 0,
  10, 7, 1, 4, 8, 5, 4, 11, 7, 1, 2, 14, 3, 9, 14, 10, 13, 6, 3
), ncol = 5, byrow = TRUE)
rank0 <- function(z) {
  roots <- cancor(diff(z), head(z, -1))$cor^2
  scores <- -n * log(1 - roots)
  c(sum(scores), max(scores))
}
simulate <- function(z, idx) {
  picks <- c(t(outer(idx, 0:2, "+"))) %% n + 1
  rbind(z[1, ], sweep(apply(diff(z)[picks, ], 2, cumsum), 2, z[1, ], "+"))
}
p <- sapply(1:2, function(i) {
  z <- units[[i]]
  obs <- rank0(z)
  print(obs)
  reps <- apply(starts[(1:19) + 19 * (i - 1), ], 1, function(idx) rank0(simulate(z, idx)))
  (1 + rowSums(reps >= obs)) / 20
})
print(p)
print(-2 * rowSums(log(p)))
print((1 + sum(apply(starts[1:19, ], 1, function(idx) {
  z <- simulate(Z, idx)
  tau(resid(lm(z[, 1] ~ z[, 2]))) <= tau(e)
}))) / 20)
print((1 + rowSums(apply(starts[1:19, ], 1, function(idx) {
  kao(lapply(units, simulate, idx = idx)) <= kao(units)
}))) / 20)
# Multivariate case checks orientation with two distinct innovation series.
X <- cbind(x, u)
A <- cbind(1, X[-1, ])
pilot <- lm(y ~ X)
print(c(coef(pilot), tau(resid(pilot))))
eta <- cbind(resid(pilot)[-1], scale(diff(X), scale = FALSE))
S <- crossprod(eta) / n
O <- hac(eta)
K <- W(n)
K[upper.tri(K)] <- 0
L <- crossprod(eta, K %*% eta) / n
q <- solve(O[2:3, 2:3], O[2:3, 1])
b <- y[-1] - eta[, 2:3] %*% q
correction <- L[1, 2:3] - crossprod(q, L[2:3, 2:3])
print(correction)
print(solve(crossprod(A), crossprod(A, b) - n * c(0, correction)))
shift <- eta %*% solve(S, L[, 2:3])
print(coef(lm.fit(cbind(1, A[, 2:3] - shift), b - shift %*% coef(pilot)[-1])))
print(L)
# Include a lag and lead. Current change at d[2:14], levels at 2:14.
west_lag <- function(z) {
  dy <- diff(z[, 1])
  dx <- diff(z[, 2])
  dates <- 2:14
  fit <- lm(dy[dates] ~ z[dates, 1] + z[dates, 2] + dy[1:13] + dx[1:13] + dx[dates] + dx[3:15])
  df <- model.matrix(fit)
  net <- dy[dates] - df[, 6:7] %*% coef(fit)[6:7] - df[, 5] * coef(fit)[5]
  r <- resid(lm(df[, 2] ~ 0 + df[, -2]))
  a <- as.numeric(sqrt(hac(resid(fit)) / hac(net)))
  c(
    t = coef(summary(fit))[2, 3], scaled = length(dates) * coef(fit)[2] / a,
    den = sum(r^2), num = sum(r * dy[dates]) / a, variance = as.numeric(hac(net))
  )
}
parts <- sapply(units, west_lag)
alpha <- sum(parts["num", ]) / sum(parts["den", ])
print(c(gt = mean(parts[1, ]), ga = mean(parts[2, ]), pt = alpha * sqrt(sum(parts["den", ]) / mean(parts[5, ])), pa = 13 * alpha))
# ADF with one lag and Kao's adjustment.
w <- do.call(rbind, lapply(units, scale, scale = FALSE))
e <- matrix(resid(lm(w[, 1] ~ 0 + w[, 2])), ncol = 2)
df <- lm(as.vector(diff(e)[2:15, ]) ~ 0 + as.vector(e[2:15, ]) + as.vector(diff(e)[1:14, ]))
raw <- coef(summary(df))[1, 3]
S <- Reduce("+", lapply(units, function(z) crossprod(diff(z)) / n))
O <- Reduce("+", lapply(units, function(z) hac(diff(z))))
r <- schur(S) / schur(O)
print((raw + sqrt(3 * r)) / sqrt(0.5 / r + 0.3 * r))
print(pchisq(c(9.785704516879743, 10.596634733096073), 4, lower.tail = FALSE))
