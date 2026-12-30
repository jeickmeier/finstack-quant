# Independent offline dense reduced-rank reference in R 4.6.1.
# For optional ca.jo comparisons append --urca.
options(digits = 16)
Y <- cbind(
  y = c(1, 3, 2, 2, 5, 7, 6, 8, 6, 5, 7, 9),
  x = c(3, 2, 4, 2, 3, 6, 7, 7, 6, 4, 5, 8)
)
changes <- diff(Y)
U <- changes[-1, ]
L <- Y[2:11, ]
Z <- changes[-11, ]
time <- 3:12
design <- list(
  list(Z, L),
  list(Z, cbind(L, 1)),
  list(cbind(Z, 1), L),
  list(cbind(Z, 1), cbind(L, time)),
  list(cbind(Z, 1, time), L)
)
for (case in design) {
  H <- case[[1]]
  W <- case[[2]]
  M <- diag(10) - H %*% solve(crossprod(H), t(H))
  d <- M %*% U
  l <- M %*% W
  pencil <- solve(crossprod(l), crossprod(l, d)) %*% solve(crossprod(d), crossprod(d, l))
  eig <- eigen(pencil)
  lambda <- eig$values[1:2]
  beta <- eig$vectors[, 1] / eig$vectors[1, 1]
  fit <- lm.fit(cbind(W %*% beta, H), U)
  alpha <- fit$coefficients[1, ]
  print(c(
    roots = lambda, trace = -10 * sum(log1p(-lambda)),
    max = -10 * log1p(-lambda[1])
  ))
  print(outer(alpha, beta))
}
H <- cbind(Z, 1)
d <- lm.fit(H, U)$residuals
l <- lm.fit(H, L)$residuals
e <- eigen(solve(crossprod(l), crossprod(l, d)) %*% solve(crossprod(d), crossprod(d, l)))
B <- e$vectors[, 1] / e$vectors[1, 1]
print(tcrossprod(B) / sum(B^2))
fit <- lm.fit(cbind(L %*% B, H), U)
A <- fit$coefficients[1, ]
G <- t(fit$coefficients[2:3, ])
Pi <- outer(A, B)
S <- crossprod(fit$residuals) / 10
print(fit$coefficients)
print(S)
cat("Forecasts by direct error correction and converted level VAR\n")
levels <- Y
for (j in 1:2) {
  last <- levels[nrow(levels), ]
  previous <- levels[nrow(levels) - 1, ]
  forecast <- last + as.vector(t(fit$coefficients) %*%
    c(sum(last * B), last - previous, 1))
  print(forecast)
  print(as.vector((diag(2) + Pi + G) %*% last - G %*% previous + fit$coefficients[4, ]))
  levels <- rbind(levels, forecast)
}
cat("Full rank and rank zero\n")
print(t(lm.fit(cbind(L, H), U)$coefficients[1:2, ]))
print(t(lm.fit(H, U)$coefficients))
cat("Stable and unstable full-rank level companion roots\n")
for (last in c(9, 19)) {
  alt <- Y
  alt[12, 1] <- last
  level_var <- t(lm.fit(cbind(L, Y[1:10, ], 1), alt[3:12, ])$coef)
  companion <- rbind(level_var[, 1:4], cbind(diag(2), matrix(0, 2, 2)))
  print(Mod(eigen(companion)$values))
}
cat("Weak exogeneity and beta restrictions by residual determinants\n")
lr <- function(e, df) {
  loss <- 10 * log(det(crossprod(e)) / det(crossprod(fit$residuals)))
  print(c(loss, pchisq(loss, df, lower.tail = FALSE)))
}
for (j in 1:2) {
  resid <- d
  partial <- lm.fit(cbind(l, d[, j]), d[, 3 - j])
  resid[, 3 - j] <- d[, 3 - j] - l %*% partial$coefficients[1:2]
  lr(resid, 1)
}
spread <- l[, 1] - l[, 2]
lr(lm.fit(cbind(spread), d)$residuals, 1)
# Restrict alpha_y = 0 and beta = (1,-1) jointly.
adj <- lm.fit(cbind(spread, d[, 1]), d[, 2])$coefficients[1]
print(adj)
lr(cbind(d[, 1], d[, 2] - spread * adj), 2)
cat("Predictive exclusions conditional on the fitted spread\n")
sp <- as.vector(L %*% B)
print(anova(lm(U[, 2] ~ Z[, 2] + sp), lm(U[, 2] ~ Z[, 2] + sp + Z[, 1])))
print(anova(lm(U[, 2] ~ Z[, 2]), lm(U[, 2] ~ Z[, 2] + sp + Z[, 1])))
for (z in list(lm(U[, 2] ~ Z[, 2] + sp), lm(U[, 2] ~ Z[, 2]))) {
  print(anova(z, lm(U[, 2] ~ Z[, 2] + sp + Z[, 1]))[2, 5])
}
cat("Gonzalo-Ng structural decomposition\n")
ap <- c(1, -A[1] / A[2])
bp <- c(1, -B[1] / B[2])
C <- outer(bp, ap) / as.numeric(t(ap) %*% (diag(2) - G) %*% bp)
transform <- rbind(ap, B)
impact <- solve(transform, t(chol(transform %*% S %*% t(transform))))
print(impact)
print(C %*% impact)
print((diag(2) + Pi + G) %*% impact)
print(solve(impact, fit$residuals[1, ]))
cat("First horizon variance fractions and first retained date attribution\n")
print(impact^2 / diag(S))
print((diag(2) + Pi + G) %*% Y[2, ] - G %*% Y[1, ])
print(fit$coefficients[4, ])
print(sweep(impact, 2, solve(impact, fit$residuals[1, ]), "*"))
cat("KPSW impact from long-run covariance\n")
permanent <- as.vector(S %*% C[1, ]) / sqrt(C[1, ] %*% S %*% C[1, ])[[1]]
transitory <- S - tcrossprod(permanent)
print(cbind(permanent, transitory[, 1] / sqrt(transitory[1, 1])))
if ("--urca" %in% commandArgs(trailingOnly = TRUE)) {
  library(urca)
  print(packageVersion("urca"))
  for (ecdet in c("const", "none", "trend")) {
    obj <- ca.jo(Y, type = "trace", ecdet = ecdet, K = 2, spec = "transitory")
    print(obj@teststat)
    V <- obj@V[, 1]
    print(tcrossprod(V) / sum(V^2))
    print(outer(obj@W[, 1], V))
  }
}
Y <- cbind(
  y = c(1, 3, 2, 2, 5, 7, 6, 8, 6, 5, 7, 9),
  x = c(3, 2, 4, 2, 3, 6, 7, 7, 6, 4, 5, 8),
  z = c(0, 1, -1, 2, 1, 0, -2, 3, -1, 1, 0, 3)
)
L <- Y[-12, ]
D <- diff(Y)
e <- eigen(solve(crossprod(L), crossprod(L, D)) %*% solve(crossprod(D), crossprod(D, L)))
B <- e$vectors[, 1]
fit <- lm.fit(L %*% B, D)
A <- fit$coefficients[1, ]
S <- crossprod(fit$resid) / 11
print(1 + sum(B * A))
C <- diag(3) - outer(A, B) / sum(A * B)
for (j in c(1, 3)) {
  # With stock j's long-run response to shock 2 zero, the first
  # permanent shock is the standardized long-run innovation in j.
  first <- as.vector(S %*% C[j, ]) / sqrt(C[j, ] %*% S %*% C[j, ])[[1]]
  first <- first * sign(first[1])
  trans <- A / sqrt(t(A) %*% solve(S, A))[[1]]
  trans <- trans * sign(trans[1])
  residual <- S - tcrossprod(first) - tcrossprod(trans)
  second <- residual[, 2] / sqrt(residual[2, 2])
  T <- cbind(first, second, trans)
  print(T)
  print(C %*% T)
}
permanent_cov <- S - tcrossprod(trans)
first <- permanent_cov[, 1] / sqrt(permanent_cov[1, 1])
residual <- permanent_cov - tcrossprod(first)
second <- residual[, 2] / sqrt(residual[2, 2])
print(cbind(first, second, trans))
cat("Two relations conditional on weak exogeneity of z\n")
spreads <- rbind(diag(2), c(-1, -1))
regression <- lm.fit(cbind(L %*% spreads, D[, 3]), D[, 1:2])
loading <- rbind(t(regression$coef[1:2, ]), 0)
print(loading %*% t(spreads))
print(spreads %*% solve(crossprod(spreads), t(spreads)))
print(Mod(eigen(diag(2) + t(spreads) %*% loading)$values))
restricted <- D - L %*% spreads %*% t(loading)
unrestricted <- lm.fit(L %*% e$vectors[, 1:2], D)$resid
print(11 * log(det(crossprod(restricted)) / det(crossprod(unrestricted))))
cat("Independent projection and product for the archived urca sample\n")
t <- 1:48
x <- 100 + cumsum((17 * t^2 + 53 * t) %% 101 - 47)
y <- 2 * x + 10 + (11 * t^2 + 7 * t) %% 41
D <- diff(cbind(y, x))
H <- cbind(D[-47, ], 1)
L <- lm.fit(H, cbind(y, x)[2:47, ])$resid
U <- lm.fit(H, D[-1, ])$resid
eig <- eigen(solve(crossprod(L), crossprod(L, U)) %*% solve(crossprod(U), crossprod(U, L)))
beta <- eig$vectors[, 1]
print(eig$values)
print(tcrossprod(beta))
print(outer(lm.fit(cbind(L %*% beta), U)$coef[1, ], beta))
# Archive from correction.R, rescaled to coefficient one on x.
archive_beta <- c(-0.5108394804033773, 1)
archive_alpha <- c(3.8189087306241483, 1.1243365854331018)
print(tcrossprod(archive_beta) / sum(archive_beta^2))
print(outer(archive_alpha, archive_beta))
