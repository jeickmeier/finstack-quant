# Standalone base R reference, outside tests and package builds.
# Rscript --vanilla finstack-quant/econ/tests/reference/panel_errors.R
# Append --plm in a reference environment with plm 2.6-7.
options(digits = 16)

# Projection and clustered sandwich through dense observation-space matrices.
iv <- function(X, y, Z, g) {
    X <- as.matrix(X)
    Z <- as.matrix(Z)
    P <- Z %*% solve(crossprod(Z)) %*% t(Z)
    B <- solve(t(X) %*% P %*% X, t(X) %*% P)
    beta <- B %*% y
    e <- as.vector(y - X %*% beta)
    G <- length(unique(g))
    N <- length(y)
    V <- B %*% (outer(e, e) * outer(g, g, "==")) %*% t(B) *
        (G / (G - 1)) * ((N - 1) / (N - ncol(X)))
    print(beta)
    print(V)
    invisible(e)
}

x <- c(1, 3, 4, 2, 3, 7, 4, 7, 8)
y <- c(1, 4, 3, 3, 6, 7, 8, 12, 14)
z <- c(1, 2, 3, 1, 3, 7, 2, 5, 9)
time <- rep(c(1, 2, 4), 3)
g <- rep(1:3, each = 3)
i <- c(2, 5, 8)
cat("First differences\n")
iv(x[i] - x[i - 1], y[i] - y[i - 1], z[i] - z[i - 1], g[i])

cat("Pooled and fixed effects Driscoll-Kraay\n")
kernel <- pmax(1 - abs(outer(time, time, "-")) / 2, 0)
for (X in list(cbind(1, x), model.matrix(~ factor(g) + x))) {
    B <- solve(crossprod(X), t(X))
    e <- as.vector(y - X %*% B %*% y)
    print(B %*% y)
    print(B %*% (outer(e, e) * kernel) %*% t(B))
}
balanced <- data.frame(g, time, x, y, z)
cat("Complete-panel PCSE\n")
X <- cbind(1, x)
B <- solve(crossprod(X), t(X))
e <- as.vector(y - X %*% B %*% y)
S <- tcrossprod(matrix(e, 3, byrow = TRUE)) / 3
print(B %*% (S[g, g] * outer(time, time, "==")) %*% t(B))

g <- rep(1:3, each = 4)
time <- c(1, 2, 3, 5, 1, 2, 3, 4, 1, 2, 4, 5)
x <- c(1, 3, 4, 3, 2, 3, 7, 5, 4, 7, 8, 6)
X <- cbind(1, x)
i <- which(diff(g) == 0 & diff(time) == 1) + 1
pcse <- function(y, rho) {
    print(rho)
    D <- diag(sqrt(1 - rho[g]^2))
    D[cbind(i, i)] <- 1
    D[cbind(i, i - 1)] <- -rho[g[i]]
    B <- solve(crossprod(D %*% X), t(D %*% X))
    beta <- B %*% D %*% y
    print(beta)
    M <- matrix(NA, 3, 5)
    M[cbind(g, time)] <- as.vector(D %*% (y - X %*% beta))
    for (A in list(M, M[, complete.cases(t(M))])) {
        S <- tcrossprod(replace(A, is.na(A), 0)) / tcrossprod(!is.na(A))
        print(B %*% (S[g, g] * outer(time, time, "==")) %*% t(B))
    }
}
cat("Uncorrected and common AR, pairwise then casewise\n")
y <- c(1, 4, 3, 6, 3, 6, 7, 11, 8, 12, 14, 8)
e <- resid(lm(y ~ x))
ragged <- data.frame(g, time, x, y)
pcse(y, c(0, 0, 0))
pcse(y, rep(coef(lm(e[i] ~ 0 + e[i - 1])), 3))
cat("Ragged Driscoll-Kraay, Bartlett 1 then Parzen 2\n")
B <- solve(crossprod(X), t(X))
distance <- abs(outer(time, time, "-"))
u <- distance / 3
parzen <- ifelse(u < 0.5, 1 - 6 * u^2 * (1 - u), 2 * pmax(0, 1 - u)^3)
for (kernel in list(pmax(1 - distance / 2, 0), parzen)) {
    print(B %*% (outer(e, e) * kernel) %*% t(B))
}
cat("Individual AR, pairwise then casewise\n")
y <- c(4, 4, 5, 5, 1, 6, 11, 8, 4, 12, 18, 10)
e <- resid(lm(y ~ x))
pcse(y, coef(lm(e[i] ~ 0 + factor(g[i]):e[i - 1])))

g <- rep(1:6, c(3, 3, 2, 3, 3, 3))
D <- model.matrix(~ factor(g) - 1)
P <- D %*% solve(crossprod(D)) %*% t(D)
Q <- diag(length(g)) - P
W <- function(r) Q + diag(1 / sqrt(1 + table(g)[g] * r)) %*% P
d <- c(1, 3, 4, 2, 3, 7, 4, 7, 8, 6, 7, 2, 5, 6, 1, 0, 3)
x <- c(0, 2, 5, 2, 1, 5, 4, 3, 8, 3, 1, 0, 1, 2, 3, 3, 4)
z <- c(2, 1, 4, 3, 2, 8, 5, 6, 6, 4, 5, 1, 3, 4, 2, 0, 4)
y <- c(1, 4, 3, 3, 6, 7, 8, 12, 14, 8, 12, 6, 9, 11, -1, 2, 5)
h <- c(0, 2, 3, 4, 1, 2)[g]
v <- c(1, 1, 0, 1, 0, 1)[g]
X <- cbind(1, d, x, h, v)
Z.ht <- cbind(1, v, Q %*% x, Q %*% d, P %*% x)
Z.ec <- cbind(1, h, v, Q %*% x, P %*% x, Q %*% z, P %*% z)
cat("Hausman-Taylor and error components at ratio 0.75\n")
for (Z in list(Z.ht, Z.ec)) {
    iv(W(0.75) %*% X, W(0.75) %*% y, W(0.75) %*% Z, g)
}
cat("Pilot and feasible error components\n")
y <- c(3, 6, 5, -2, 1, 2, 10, 14, 12, 6, 10, 10, 13, 15, 2, 5, 8)
e <- iv(X, y, Z.ec, g)
ve <- sum((Q %*% e)^2) / (length(g) - 6)
vu <- mean(solve(crossprod(D), crossprod(D, e))^2 - ve / as.vector(table(g)))
r <- max(0, vu) / ve
print(r)
iv(W(r) %*% X, W(r) %*% y, W(r) %*% Z.ec, g)

if ("--plm" %in% commandArgs(trailingOnly = TRUE)) {
    library(plm)
    print(packageVersion("plm"))
    complete <- plm(y ~ x, balanced, index = c("g", "time"), model = "pooling")
    uneven <- plm(y ~ x, ragged, index = c("g", "time"), model = "pooling")
    print(vcovBK(complete, type = "HC0", cluster = "time"))
    print(vcovSCC(uneven, type = "HC0", maxlag = 1))
    # Retain only the supported adjacent pair for each entity.
    fd <- plm(y ~ 0 + x | 0 + z, balanced[balanced$time < 4, ],
              index = c("g", "time"), model = "fd")
    print(coef(fd))
}
