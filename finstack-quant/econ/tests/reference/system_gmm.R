# Offline independent dense normal equations for the five-period fixture.
# Run Rscript --vanilla finstack-quant/econ/tests/reference/system_gmm.R
# Append --pgmm in a reference environment with plm 2.6-7 installed.
options(digits = 16)
Y <- matrix(c(2, 3, 7, 5, 8, 4, 7, 9, 6, 1, 9, 4, 1, 8, 5, 3, 3, 0, 1, 4, 1, 5, 2, 3, 2, 7, 1, 4, 9, 8, 2, 5, 2, 3, 8, 1, 9, 7, 8, 2, 5, 7, 3, 8, 0, 3, 4, 2, 6, 8, 0, 2, 3, 5, 1, 9, 3, 5, 0, 7), nrow = 5)
reference <- function(system, collapse, pcs = NULL) {
  H <- tcrossprod(diff(diag(5))[2:4, ])
  if (system) H <- rbind(cbind(H, matrix(0, 3, 3)), cbind(matrix(0, 3, 3), diag(3)))
  X <- apply(Y, 2, function(y) c(diff(y)[1:3], if (system) y[2:4]))
  A <- apply(Y, 2, function(y) c(diff(y)[2:4], if (system) y[3:5]))
  Z <- lapply(seq_len(ncol(Y)), function(i) {
    y <- Y[, i]
    z <- if (collapse) rbind(c(y[1], 0, 0), c(y[2:1], 0), y[3:1]) else rbind(c(y[1], rep(0, 5)), c(0, y[2:1], rep(0, 3)), c(rep(0, 3), y[3:1]))
    if (system) {
      L <- if (collapse) matrix(diff(y)[1:3]) else diag(diff(y)[1:3])
      z <- rbind(cbind(z, matrix(0, 3, ncol(L))), cbind(matrix(0, 3, ncol(z)), L))
    }
    z
  })
  if (!is.null(pcs)) {
    z <- do.call(rbind, Z)
    N <- diag(1 / sqrt(colSums(z^2)))
    loadings <- N %*% svd(z %*% N)$v[, seq_len(pcs), drop = FALSE]
    print(loadings)
    Z <- lapply(Z, function(z) z %*% loadings)
  }
  S <- Reduce("+", lapply(Z, function(z) crossprod(z, H %*% z)))
  scores <- function(R) sapply(seq_along(Z), function(i) c(crossprod(Z[[i]], R[, i])))
  M <- matrix(rowSums(scores(X)))
  V <- matrix(rowSums(scores(A)))
  B <- function(s) solve(t(M) %*% solve(s, M), t(M) %*% solve(s))
  b1 <- drop(B(S) %*% V)
  omega <- function(b) tcrossprod(scores(A - X * b))
  S2 <- omega(b1)
  b2 <- function(b) drop(B(omega(b)) %*% V)
  b <- b2(b1)
  J <- drop(crossprod(V - M * b, solve(S2, V - M * b)))
  v1 <- drop(B(S) %*% S2 %*% t(B(S)))
  v2 <- drop(B(S2) %*% S2 %*% t(B(S2)))
  h <- 1e-5
  D <- (b2(b1 + h) - b2(b1 - h)) / (2 * h)
  vc <- v2 + 2 * D * v2 + D^2 * v1
  ar <- function(k) {
    e <- A - X * b
    r <- (1 + k):3
    g <- colSums(e[r, , drop = FALSE] * e[r - k, , drop = FALSE])
    deriv <- sum(e[r - k, , drop = FALSE] * X[r, , drop = FALSE])
    V <- sum(g^2) - 2 * deriv * drop(B(S2) %*% scores(e) %*% g) + deriv^2 * vc
    sum(g) / sqrt(V)
  }
  print(c(system = system, collapse = collapse, pcs = pcs, b1 = b1, se1 = sqrt(v1), b2 = b, se2 = sqrt(v2), corrected = sqrt(vc), J = J, ar1 = ar(1), ar2 = ar(2)))
}
for (system in c(FALSE, TRUE)) for (collapse in c(FALSE, TRUE)) reference(system, collapse)
reference(TRUE, TRUE, 2)

if ("--pgmm" %in% commandArgs(TRUE)) {
  library(plm)
  print(packageVersion("plm"))
  d <- expand.grid(period = 1:5, issuer = 1:12)
  d$y <- c(Y)
  for (method in c("d", "ld")) {
    initial <- if (method == "d") "G" else "GI"
    for (pooled in c(FALSE, TRUE)) {
      for (step in c("onestep", "twosteps")) {
        fit <- pgmm(y ~ lag(y, 1) | lag(y, 2:4),
          data = d,
          index = c("issuer", "period"), effect = "individual", model = step,
          collapse = pooled, transformation = method, fsm = initial
        )
        print(list(
          transformation = method, collapse = pooled, step = step,
          instruments = ncol(fit$W[[1]]), slope = coef(fit),
          robust = sqrt(diag(vcovHC(fit)))
        ))
      }
    }
  }
}

# Control in levels and differences, with a separate instrument in each block.
# Use a single public five-period path as the control for every issuer.
control <- c(0, 2, 1, 2, 3)
D <- diff(diag(5))[2:4, ]
H <- as.matrix(Matrix::bdiag(tcrossprod(D), diag(3)))
blocks <- lapply(seq_len(ncol(Y)), function(i) {
  y <- Y[, i]
  z <- rbind(c(y[1], 0, 0), c(y[2:1], 0), y[3:1])
  lag <- diff(y)[1:3]
  list(
    x = cbind(c(lag, y[2:4]), c(D %*% control, control[3:5])),
    y = c(D %*% y, y[3:5]),
    z = cbind(as.matrix(Matrix::bdiag(z, matrix(lag))),
      as.matrix(Matrix::bdiag(D %*% control, matrix(control[3:5]))))
  )
})
M <- Reduce("+", lapply(blocks, function(i) crossprod(i$z, i$x)))
V <- Reduce("+", lapply(blocks, function(i) crossprod(i$z, i$y)))
S <- Reduce("+", lapply(blocks, function(i) crossprod(i$z, H %*% i$z)))
B <- t(M) %*% solve(S)
b <- solve(B %*% M, B %*% V)
print(b)
