# R 4.6.1 independent dense Gaussian conditioning and stats::prcomp controls.
options(digits = 16)
a <- c(-1, 2, 0, 1, 2, -1)
b <- c(1, 3, 2, 4, 2, 0)
X <- cbind(a, b)
print(svd(cbind(-1:1, 2 * (-1:1)))$d)
pc <- prcomp(X)
B <- pc$rotation[, 1]
F <- pc$x[, 1]
d <- lm(F[-1] ~ head(F, -1))
phi <- coef(d)[2]
u <- coef(d)[1]
sigma <- sqrt(deviance(d) / 5)
e <- scale(X, scale = FALSE) - tcrossprod(F, B)
path <- c(u + phi * F[6], u + phi * (u + phi * F[6]))
point <- sweep(tcrossprod(path, B), 2, colMeans(X), "+")
error <- sqrt(outer(c(1, 1 + phi^2) * sigma^2, B^2) + matrix(colMeans(e^2), nrow = 2, ncol = 2, byrow = TRUE))
print(B)
print(point)
print(point - qnorm(.95) * error)
print(point + qnorm(.95) * error)
print(tcrossprod(c(1, phi, phi^2) * sigma, B))
# NumPy 2.5.5 PCG64 state=43, increment=1, advance(1), then 32 raw words modulo 5.
pick <- matrix(1 + c(0, 1, 3, 1, 2, 1, 2, 4, 2, 3, 2, 4, 1, 2, 0, 3, 0, 0, 0, 4, 0, 3, 1, 3, 0, 0, 1, 0, 1, 1, 4, 2), nrow = 2)
pool <- scale(cbind(resid(d), e[-1, ]), scale = FALSE)
draws <- apply(pick, 2, function(ix) {
  s <- pool[ix, ]
  H <- c(s[1, 1], s[2, 1] + phi * s[1, 1])
  as.vector(point + tcrossprod(H, B) + s[, 2:3])
})
print(apply(draws, 1, quantile, probs = c(.05, .95)))
# Diagonal control. Eigenvalues of the sample covariance of paired positive
# and negative impulse rows. Two candidate factors, seven positive eigenvalues.
lambda <- 2 * c(20, 5, 4.9, 4.8, 4.7, 4.6, 4.5)^2 / 13
T <- 14
N <- 7
V <- rev(cumsum(rev(lambda)))
ic <- c(log(T * N / (T + N)), log(N), T * log(N) / (T + N)) * (1 / N + 1 / T)
print(sapply(ic, function(g) which.min(log(V[1:3]) + g * 0:2) - 1))
print(which.max(lambda[1:2] / lambda[2:3]))
G <- -diff(log(V))
print(which.max(G[1:2] / G[2:3]))
for (k in 2:1) {
  beta <- coef(lm(lambda[k + 1:5] ~ I((k + 0:4)^(2 / 3))))[2]
  print(c(edge = 2 * abs(beta), gaps = -diff(lambda[1:3])))
}
# Condition on a full stacked observation covariance. Avoid filtering and
# smoothing recursions. Future months are extra prior coordinates.
post <- function(Y, obs, T, Q, H, P0) {
  N <- nrow(Y)
  p <- ncol(Y)
  k <- ncol(T)
  D <- diag(N * k)
  D[-(1:k), 1:((N - 1) * k)] <- D[-(1:k), 1:((N - 1) * k)] - kronecker(diag(N - 1), T)
  Q0 <- kronecker(diag(N), Q)
  Q0[1:k, 1:k] <- P0
  G <- solve(D)
  cov <- G %*% Q0 %*% t(G)
  Z <- kronecker(diag(N), obs)
  y <- as.vector(t(Y))
  r <- which(!is.na(y))
  covY <- Z %*% cov %*% t(Z) + kronecker(diag(N), H)
  M <- solve(covY[r, r])
  w <- M %*% y[r]
  U <- cov %*% t(Z[r, ])
  S <- cov - U %*% M %*% t(U)
  mean <- U %*% w
  ll <- -.5 * (crossprod(w, y[r]) + determinant(covY[r, r], log = TRUE)$modulus + length(r) * log(2 * pi))
  list(
    ll = drop(ll), mean = matrix(mean, nrow = N, byrow = TRUE), S = S, obs = matrix(Z %*% mean, nrow = N, byrow = TRUE),
    variance = matrix(diag(Z %*% S %*% t(Z) + kronecker(diag(N), H)), nrow = N, byrow = TRUE)
  )
}
Y <- scale(X)
F <- Y %*% c(1, 1)
rho <- coef(lm(F[-1] ~ 0 + head(F, -1)))[1]
F <- F / sqrt(mean((F[-1] - rho * head(F, -1))^2))
B <- t(coef(lm(Y ~ 0 + F)))
H <- diag(colMeans((Y - F %*% t(B))^2))
P <- diag(1)
sc <- attr(Y, "scaled:scale")
mu <- colMeans(X)
logscale <- sum(log(sc)) * 6
show <- function(Y, B, rho, H) {
  stats <- post(rbind(Y, matrix(NA, 3, 2)), B, matrix(rho), P, H, P)
  print(c(ll = stats$ll - logscale, rho = rho, b = B * sc, noise = diag(H) * sc^2))
  print(stats$mean)
  print(sweep(sweep(stats$obs, 2, sc, "*"), 2, mu, "+"))
  print(sweep(stats$variance, 2, sc^2, "*"))
}
show(Y, B, rho, H)
for (iter in 1:150) {
  old <- post(Y, B, matrix(rho), P, H, P)
  E <- old$S + tcrossprod(old$mean)
  rho <- sum(diag(E[-1, -6])) / sum(diag(E)[-6])
  B <- crossprod(Y, old$mean) / sum(diag(E))
  H <- diag((colSums(Y^2) - B^2 * sum(diag(E)))[, 1] / 6)
  new <- post(Y, B, matrix(rho), P, H, P)
  if (abs(new$ll - old$ll) / (1 + abs(old$ll)) < 1e-4) break
}
print(iter)
show(Y, B, rho, H)
# Mixed panel with two disjoint monthly blocks, an AR error on column
# one and a quarterly sum on the first factor. Month 11 missing in A.
Z <- cbind(
  c(a, 0, 2, 1, 3, -2, NA), c(b, 1, 0, 2, 4, 3, 1),
  c(1, 5, -1, 3, 0, 5, 2, 0, 2, 4, 1, 3), c(1, 2, -2, 5, 1, 4, 3, -1, 0, 3, 2, 2),
  c(NA, NA, 2, NA, NA, 5, NA, NA, 0, NA, NA, 3)
)
mu <- colMeans(Z, na.rm = TRUE)
W <- scale(Z)
sc <- attr(W, "scaled:scale")
pilot <- W
pilot[is.na(pilot)] <- 0
score <- function(x) {
  m <- prcomp(x)
  m$x[, 1] * sign(m$rotation[1, 1])
}
F <- cbind(score(pilot[, 1:2]), score(pilot[, 3:4]))
rho <- colSums(F[-1, ] * F[-12, ]) / colSums(F[-12, ]^2)
F <- sweep(F, 2, sqrt(colMeans((F[-1, ] - sweep(F[-12, ], 2, rho, "*"))^2)), "/")
V <- cbind(F[, 1], F[, 1], F[, 2], F[, 2], rep(colSums(matrix(F[, 1], 3)), each = 3))
B <- colSums(V * W, na.rm = TRUE) / colSums(V^2 * (!is.na(W)))
U <- W - sweep(V, 2, B, "*")
ar <- sum(U[2:11, 1] * U[1:10, 1]) / sum(U[1:10, 1]^2)
noise <- colMeans(U^2, na.rm = TRUE)
noise[1] <- noise[1] / 2
A <- matrix(0, 5, 9)
A[cbind(1:4, c(1, 1, 2, 2))] <- B[1:4]
A[1, 3] <- 1
A[5, c(1, 4, 7)] <- B[5]
T <- diag(c(rho, ar, rep(0, 6)))
T[4:9, 1:6] <- diag(6)
P0 <- diag(rep(c(1, 1, noise[1]), 3))
Q <- diag(c(1, 1, noise[1] * (1 - ar^2), rep(0, 6)))
H <- diag(noise)
m <- post(rbind(W, matrix(NA, 3, 5)), A, T, Q, H, P0)
print(c(ll = m$ll - sum(colSums(!is.na(W)) * log(sc)), rho, ar = ar, q = Q[3, 3] * sc[1]^2))
print(B * sc)
print(m$mean[12, 1:2])
print(sweep(sweep(m$obs[12:15, ], 2, sc, "*"), 2, mu, "+"))
print(sweep(m$variance[12:15, ], 2, sc^2, "*"))
impact <- matrix(0, 9, 2)
impact[1:2, ] <- rbind(c(0, 1), c(-1, 0))
for (i in 0:3) {
  print(sweep(A %*% impact, 1, sc, "*"))
  impact <- T %*% impact
}
# A full constrained EM update in the ragged case, using the dense
# conditional covariance above. The prior stays fixed across updates.
old <- post(W, A, T, Q, H, P0)
V <- old$S + tcrossprod(as.vector(t(old$mean)))
lag <- 1:11 * 9
for (j in 1:3) {
  i <- lag + j
  ph <- sum(V[cbind(i, i - 9)]) / sum(diag(V)[i - 9])
  T[j, j] <- max(-.999, min(.999, ph))
  if (j == 3) {
    M <- diag(108)[i, ] - T[j, j] * diag(108)[i - 9, ]
    Q[j, j] <- mean(diag(M %*% V %*% t(M)))
  }
}
for (j in 1:5) {
  dates <- which(!is.na(W[, j]))
  y <- W[dates, j]
  R <- diag(108)
  P <- R[9 * (dates - 1) + c(1, 1, 2, 2, 1)[j], ]
  if (j == 5) P <- P + R[9 * (dates - 1) + 4, ] + R[9 * (dates - 1) + 7, ]
  E <- if (j == 1) R[9 * (dates - 1) + 3, ] else 0 * P
  U <- as.vector(t(old$mean))
  loading <- (sum(y * (P %*% U)) - sum(diag(P %*% V %*% t(E)))) / sum(diag(P %*% V %*% t(P)))
  C <- loading * P + E
  H[j, j] <- mean(y^2 - 2 * y * (C %*% U) + diag(C %*% V %*% t(C)))
  A[j, c(1, 1, 2, 2, 1)[j]] <- loading
  if (j == 5) A[j, c(4, 7)] <- loading
}
new <- post(W, A, T, Q, H, P0)
print(c(ll = new$ll - sum(colSums(!is.na(W)) * log(sc)), change = (new$ll - old$ll) / (1 + abs(old$ll))))
print(diag(T)[1:3])
print(c(q = Q[3, 3] * sc[1]^2, noise = H[1, 1] * sc[1]^2, loading = A[5, 1] * sc[5]))
print(new$mean[12, 1:3])

# Full factor VAR(2) on the same ragged block data. Normalize the scores
# with the sample innovation standard deviations before estimating loadings.
F <- cbind(score(pilot[, 1:2]), score(pilot[, 3:4]))
varfit <- function(x) lm.fit(cbind(x[2:11, ], x[1:10, ]), x[3:12, ])
F <- sweep(F, 2, sqrt(colMeans(varfit(F)$residuals^2)), "/")
fit <- varfit(F)
V <- cbind(F[, 1], F[, 1], F[, 2], F[, 2], rep(colSums(matrix(F[, 1], 3)), each = 3))
B <- colSums(V * W, na.rm = TRUE) / colSums(V^2 * (!is.na(W)))
U <- W - sweep(V, 2, B, "*")
ar <- sum(U[2:11, 1] * U[1:10, 1]) / sum(U[1:10, 1]^2)
noise <- colMeans(U^2, na.rm = TRUE)
noise[1] <- noise[1] / 2
A <- matrix(0, 5, 9)
A[cbind(1:4, c(1, 1, 2, 2))] <- B[1:4]
A[1, 3] <- 1
A[5, c(1, 4, 7)] <- B[5]
T <- diag(c(0, 0, ar, rep(0, 6)))
T[1:2, c(1, 2, 4, 5)] <- t(fit$coefficients)
T[4:9, 1:6] <- diag(6)
P0 <- diag(rep(c(1, 1, noise[1]), 3))
Q <- diag(c(1, 1, noise[1] * (1 - ar^2), rep(0, 6)))
Q[1:2, 1:2] <- crossprod(fit$residuals) / 10
H <- diag(noise)
full_panel <- function(A, T, Q, H) {
  m <- post(rbind(W, matrix(NA, 3, 5)), A, T, Q, H, P0)
  print(c(ll = m$ll - sum(colSums(!is.na(W)) * log(sc))))
  print(T[1:2, c(1, 2, 4, 5)])
  print(Q[1:2, 1:2])
  print(max(Mod(eigen(T[c(1, 2, 4, 5), c(1, 2, 4, 5)])$values)))
  print(m$mean[13:15, 1:2])
  print(m$S[127:128, 127:128])
  print(sweep(sweep(m$obs[13:15, ], 2, sc, "*"), 2, mu, "+"))
  impact <- matrix(0, 9, 2)
  impact[1:2, ] <- t(chol(Q[1:2, 1:2])) %*% rbind(c(0, 1), c(-1, 0))
  for (i in 0:3) {
    print(impact[1:2, ])
    print(sweep(A %*% impact, 1, sc, "*")[5, ])
    impact <- T %*% impact
  }
}
cat("Full VAR two-step\n")
full_panel(A, T, Q, H)
# EM sufficient statistics use the *previous date* directly, including
# the first presample coordinate. The first transition starts in month 1.
step <- function(A, T, Q, H) {
  old <- post(W, A, T, Q, H, P0)
  V <- old$S + tcrossprod(as.vector(t(old$mean)))
  joint <- Reduce("+", lapply(0:10, function(i) {
    indices <- i * 9 + c(10, 11, 1, 2, 4, 5)
    V[indices, indices]
  }))
  beta <- joint[1:2, 3:6] %*% solve(joint[3:6, 3:6])
  T[1:2, c(1, 2, 4, 5)] <- beta
  R <- cbind(diag(2), -beta)
  Q[1:2, 1:2] <- R %*% joint %*% t(R) / 11
  i <- 9 * (1:11) + 3
  ph <- sum(V[cbind(i, i - 9)]) / sum(diag(V)[i - 9])
  T[3, 3] <- max(-.999, min(.999, ph))
  M <- diag(108)[i, ] - T[3, 3] * diag(108)[i - 9, ]
  Q[3, 3] <- mean(diag(M %*% V %*% t(M)))
  for (j in 1:5) {
    dates <- which(!is.na(W[, j]))
    y <- W[dates, j]
    R <- diag(108)
    P <- R[9 * (dates - 1) + c(1, 1, 2, 2, 1)[j], ]
    if (j == 5) P <- P + R[9 * (dates - 1) + 4, ] + R[9 * (dates - 1) + 7, ]
    E <- if (j == 1) R[9 * (dates - 1) + 3, ] else 0 * P
    U <- as.vector(t(old$mean))
    loading <- (sum(y * (P %*% U)) - sum(diag(P %*% V %*% t(E)))) / sum(diag(P %*% V %*% t(P)))
    C <- loading * P + E
    H[j, j] <- max(1e-8, mean(y^2 - 2 * y * (C %*% U) + diag(C %*% V %*% t(C))))
    A[j, c(1, 1, 2, 2, 1)[j]] <- loading
    if (j == 5) A[j, c(4, 7)] <- loading
  }
  new <- post(W, A, T, Q, H, P0)
  list(A = A, T = T, Q = Q, H = H, change = (new$ll - old$ll) / (1 + abs(old$ll)))
}
v <- list(A = A, T = T, Q = Q, H = H)
for (iter in 1:150) {
  v <- step(v$A, v$T, v$Q, v$H)
  if (v$change <= 0.001) break
}
cat("Full VAR EM\n")
print(c(iter, v$change))
full_panel(v$A, v$T, v$Q, v$H)

# Finite horizon projection of a deliberately unstable first-order process.
explosive <- cbind(c(1, 2, 3, 5, 8, 13, 21, 34), c(0, 1, 3, 4, 9, 11, 23, 33))
z <- scale(explosive)
f <- rowSums(z)
d <- lm(f[-1] ~ 0 + head(f, -1))
rho <- coef(d)[1]
f <- f / sqrt(deviance(d) / 7)
b <- t(coef(lm(z ~ 0 + f)))
noise <- diag(colMeans((z - f %*% t(b))^2))
m <- post(rbind(z, matrix(NA, 2, 2)), b, matrix(rho), diag(1), noise, diag(1))
print(c(rho = rho, nextfactor = m$mean[9, 1], variance = m$S[10, 10]))
