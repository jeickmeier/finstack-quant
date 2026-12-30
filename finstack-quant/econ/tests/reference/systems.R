# Offline numerical references. Dense Kronecker weights and bordered normal
# equations provide an independent route to the estimates and covariance.
options(digits = 17)
x <- c(-3, -2, -1, 0, 1, 2, 3, 4)
w <- c(1, -1, 2, 4, 3, 0, 2, 5)
y <- c(1, 3, 5, 4, 7, 4, 8, 9)
v <- c(3, 1, 4, 6, 5, 1, 8, 8)
a <- c(-4, -1, -2, 1, 3, 1, 3, 5)
b <- c(0, 1, 2, 3, 5, 1, 0, 4)
d <- c(2, -1, 0, 4, 2, 0, 1, 6)
equal_slopes <- matrix(c(0, 1, 0, -1), nrow = 1)
both <- rbind(equal_slopes, c(1, 0, 1, 0))
project <- function(Z, D) {
    if (is.null(Z)) D else Z %*% solve(crossprod(Z), crossprod(Z, D))
}
solve_system <- function(W = w, Z1 = NULL, Z2 = NULL, R = NULL, q = NULL, it = FALSE) {
    X1 <- cbind(1, x)
    X2 <- cbind(1, W)
    X <- as.matrix(Matrix::bdiag(X1, X2))
    H <- as.matrix(Matrix::bdiag(project(Z1, X1), project(Z2, X2)))
    Y <- c(y, v)
    beta <- as.vector(solve(crossprod(H), crossprod(H, Y)))
    S <- function(h) crossprod(matrix(Y - X %*% h, ncol = 2)) / 8
    for (i in 1:1000) {
        sigma <- S(beta)
        B <- kronecker(solve(sigma), diag(8))
        A <- t(H) %*% B %*% H
        rhs <- t(H) %*% B %*% Y
        if (!is.null(R)) {
            A <- rbind(cbind(A, t(R)), cbind(R, matrix(0, nrow(R), nrow(R))))
            rhs <- c(rhs, q)
        }
        cov <- solve(A)[1:4, 1:4]
        nextb <- as.vector(solve(A, rhs))[1:4]
        delta <- max(abs(beta - nextb)) / max(1, max(abs(beta)))
        beta <- nextb
        if (!it || delta <= 1e-12) break
    }
    stopifnot(!it || delta <= 1e-12)
    final <- S(beta)
    centered <- c(y - mean(y), v - mean(v))
    residual <- Y - X %*% beta
    B <- kronecker(solve(final), diag(8))
    list(iter = i, beta = beta, cov = cov, sigma = sigma, final = final,
         se = sqrt(diag(cov)), fitted = X %*% beta, residual = residual,
         r2 = 1 - as.numeric(t(residual) %*% B %*% residual) /
                  as.numeric(t(centered) %*% B %*% centered),
         ll = -4 * (2 * (1 + log(2 * pi)) + log(det(final))))
}
references <- list(
    sur = solve_system(),
    identical = solve_system(W = x),
    restricted = solve_system(R = equal_slopes, q = 0),
    affine = solve_system(R = both, q = c(0.5, 7), it = TRUE),
    iterated = solve_system(it = TRUE),
    common = solve_system(Z1 = cbind(1, a, b), Z2 = cbind(1, a, b)),
    distinct = solve_system(Z1 = cbind(1, a, b), Z2 = cbind(1, b, d))
)
print(references)
stopifnot(max(abs(references$identical$beta - c(coef(lm(y ~ x)), coef(lm(v ~ x))))) < 2e-10)

# A second offline path checks each weighted solve against nlme::gls
# with correlation and observation variances fixed at their last GLS weights.
# With sigma=1, REML preserves that fixed covariance scale. nlme's ML
# presentation would multiply vcov by N/(N-p) even for a fixed sigma.
verify_gls <- function(ref, W = w, Z1 = NULL, Z2 = NULL, basis = diag(4), offset = numeric(4)) {
    regressors <- as.matrix(Matrix::bdiag(project(Z1, cbind(1,x)), project(Z2, cbind(1,W))))
    data <- data.frame(response = c(y,v) - regressors %*% offset,
                       id = rep(1:8, 2), variance = rep(diag(ref$sigma), each = 8))
    data$H <- I(regressors %*% basis)
    corr <- nlme::corCompSymm(value = cov2cor(ref$sigma)[1,2], form = ~1 | id, fixed = TRUE)
    fit <- nlme::gls(response ~ 0 + H, data = data, correlation = corr, method = "REML",
                    weights = nlme::varFixed(~variance), control = nlme::glsControl(sigma = 1))
    stopifnot(max(abs(offset + basis %*% coef(fit) - ref$beta)) < 2e-10)
    stopifnot(max(abs(basis %*% vcov(fit) %*% t(basis) - ref$cov)) < 2e-10)
}
verify_gls(references$sur)
verify_gls(references$identical, W = x)
verify_gls(references$iterated)
verify_gls(references$restricted, basis = rbind(c(1,0,0), c(0,1,0), c(0,0,1), c(0,1,0)))
verify_gls(references$affine, basis = rbind(c(1,0), c(0,1), c(-1,0), c(0,1)),
           offset = c(0,0.5,7,0))
verify_gls(references$common, Z1 = cbind(1,a,b), Z2 = cbind(1,a,b))
verify_gls(references$distinct, Z1 = cbind(1,a,b), Z2 = cbind(1,b,d))

if ("--systemfit" %in% commandArgs(trailingOnly = TRUE)) {
    library(systemfit)
    print(packageVersion("systemfit"))
    equations <- list(demand = y ~ x, supply = v ~ w)
    compare <- function(ref, method = "SUR", maxiter = 1, ...) {
        controls <- systemfit.control(methodResidCov = "noDfCor", method3sls = "GLS",
                                      residCovRestricted = FALSE, maxiter = maxiter, tol = 1e-12)
        fit <- systemfit(equations, method = method, control = controls, ...)
        stopifnot(max(abs(coef(fit) - ref$beta)) < 2e-10)
        stopifnot(max(abs(as.matrix(vcov(fit)) - ref$cov)) < 2e-10)
    }
    compare(references$sur)
    compare(references$restricted, restrict.matrix = equal_slopes, restrict.rhs = 0)
    compare(references$iterated, maxiter = 100)
    compare(references$common, "3SLS", inst = ~ a + b)
    compare(references$distinct, "3SLS", inst = list(~ a + b, ~ b + d))
}
