options(digits = 16)
y <- rbind(
  c(1, 3, 2, 4, 7, 8, 6, 5, 9, 7, 8, 12),
  c(5, 6, 2, 4, 3, 1, 8, 7, 5, 9, 10, 7),
  c(9, 8, 6, 2, 1, 3, 5, 7, 6, 4, 6, 1),
  c(2, 3, 1, 4, 7, 9, 6, 8, 4, 3, 7, 8)
)
a <- apply(y, 1, function(z) coef(summary(lm(diff(z) ~ head(z, -1))))[2, 3])
print(a)
print(mean(a))
d <- t(apply(y, 1, diff))
l <- y[, -ncol(y)]
n <- nrow(y)
m <- ncol(d)
center <- function(panel) panel - rowMeans(panel)
A <- center(d)
B <- center(l)
s <- sqrt(rowSums((A - rowSums(A * B) / rowSums(B^2) * B)^2) / m)
f <- lm(c(A / s) ~ c(B / s) - 1)
print(coef(f) / sqrt(sum(resid(f)^2) / (n * m) / sum((B / s)^2)))
L <- l - l[, 1]
si <- rowSums(d^2) / (m - 1)
print(sum(L * d / si) / sqrt(sum(L^2 / si)))
hadri <- apply(y, 1, function(z) {
  v <- z - mean(z)
  sum(cumsum(v)^2) / length(z) / sum(v^2)
})
print(hadri)
print(mean(hadri))
Lbar <- colMeans(l)
Dbar <- colMeans(d)
cadf <- sapply(1:n, function(i) coef(summary(lm(d[i, ] ~ l[i, ] + Lbar + Dbar)))[2, 3])
print(cadf)
print(mean(cadf))
Y <- t(center(y[, -1]))
X <- t(center(l))
r0 <- sum(X * Y) / sum(X^2)
U <- Y - r0 * X
p <- svd(U)$v[, 1]
P <- diag(n) - tcrossprod(p)
D <- sum((X %*% P)^2)
E <- U %*% P
sig <- colMeans(E^2)
omega <- sig
rho <- (sum((X %*% P) * Y) + m * n * mean(sig) / 2) / D
ta <- sqrt(n) * m * (rho - 1) * mean(omega) / sqrt(3 * mean(omega^2))
tb <- (rho - 1) * sqrt(D * 2 * mean(omega) / mean(omega^2))
print(c(rho, ta, tb))
v <- svd(t(d))$v[, 1]
Z <- t(d) %*% (diag(n) - tcrossprod(v))
R <- apply(Z, 2, cumsum)
print(apply(R, 2, function(z) coef(summary(lm(diff(z) ~ head(z, -1) - 1)))[1, 3]))
F <- cumsum(t(d) %*% v)
print(coef(summary(lm(diff(F) ~ head(F, -1))))[2, 3])
# CADF with linear trends and one lag of both own and average changes.
trend <- 2:m
cadf1 <- sapply(1:n, function(i) coef(summary(lm(d[i, -1] ~ l[i, -1] + Lbar[-1] + Dbar[-1] + Dbar[-m] + d[i, -m] + trend)))[2, 3])
print(mean(cadf1))
# Breitung with one lag, intercept and trend, explicit Helmert matrix.
h <- m - 1
H <- matrix(0, h - 1, h)
for (i in 1:(h - 1)) {
  H[i, i] <- sqrt((h - i) / (h - i + 1))
  H[i, (i + 1):h] <- -H[i, i] / (h - i)
}
D1 <- t(apply(d, 1, function(x) resid(lm(x[-1] ~ x[-m]))))
X1 <- t(apply(D1, 1, function(x) c(0, cumsum(x))))[, 1:(h - 1)]
s1 <- apply(D1, 1, var)
print(sum(X1 * (D1 %*% t(H)) / s1) / sqrt(sum(X1^2 / s1)))
# Moon-Perron with first lag Bartlett smoothing.
omega1 <- sig + colSums(E[-1, ] * E[-m, ]) / m
print((rho - 1) * sqrt(D * 2 * mean(omega1) / mean(omega1^2)))
# Exact acceptance range chosen before Rust null replay.
print(qbinom(c(0.0005, 0.9995), 256, 0.05))
set.seed(20261230)
null_inputs <- t(replicate(256, {
  w <- matrix(rnorm(21), 7, 3)
  c(rbind(0, apply(w, 2, cumsum)), rnorm(24))
}))
write.table(null_inputs, "finstack-quant/econ/tests/golden/panel_roots.csv", row.names = FALSE, col.names = FALSE, sep = ",", quote = FALSE)
