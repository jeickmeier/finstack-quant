# Independent offline controls, run with base R 4.6.1.
# Rscript --vanilla finstack-quant/econ/tests/reference/identification.R
# No Rust or host test invokes this file.
options(digits = 16)
A <- matrix(c(.4, 0, .2, .5), 2)
S <- matrix(c(4, 2, 2, 2), 2)
C <- t(chol(S))
print(C)
print(solve(C))
print(A %*% C)
T <- solve(diag(2) - A)
print(T)
B <- solve(T, t(chol(T %*% S %*% t(T))))
print(B)
print(solve(C, B))
print(T %*% B)

# Two-step forecast horizon. Choose the positive first impact orientation.
R <- rbind(C[1, ], (A %*% C)[1, ])
M <- crossprod(R) / sum(R^2)
print(M)
print(eigen(M))
q <- eigen(M)$vectors[, 1]
print(sign(q[1]) * C %*% q)
print(M[2, 2])

# Integrate each real cross product adaptively before trace normalization.
spectral <- function(x, y) {
    fn <- function(f) {
        z <- solve(diag(2) - A * exp(-1i * f), C)[1, ]
        Re(z[x] * Conj(z[y]))
    }
    integrate(Vectorize(fn), 0, pi / 2, rel.tol = 1e-12)$value
}
Omega <- outer(1:2, 1:2, Vectorize(spectral))
Omega <- Omega / sum(diag(Omega))
print(Omega)
print(eigen(Omega))
q <- eigen(Omega)$vectors[, 1]
print(sign(q[1]) * C %*% q)

# Fixed-lag Fieller endpoints by polynomial roots in R.
u <- matrix(c(-2, 0, -2, -2, 2, 2, 2, 0, -2, -2, 2, 0, 2, 2, -2, 0),
            ncol = 2, byrow = TRUE)
proxy <- function(z) {
    scores <- (z - mean(z)) * scale(u, center = TRUE, scale = FALSE)
    g <- colMeans(scores)
    cv <- crossprod(scale(scores, center = TRUE, scale = FALSE)) / length(z)^2
    wald <- g[1]^2 / cv[1, 1]
    print(g)
    print(cv)
    print(c(wald, pchisq(wald, 1, lower.tail = FALSE)))
    print(sign(g[1]) * g / sqrt(t(g) %*% solve(S, g))[1, 1])
    D <- tcrossprod(g) - qchisq(.95, 1) * cv
    print(polyroot(c(D[2, 2], -2 * D[1, 2], D[1, 1])))
}
proxy(c(-1, -2, 2, 1, -2, 1, 2, -1))
proxy(c(-1, -2, 2, 1, 2, -2, -2, 1))
proxy(c(1, -2, 2, -2, 2, -2, -2, 2))
