# Independent numerical reference for dynamic_panel::tests::matches_plm_pgmm_and_windmeijer.
# Rscript --vanilla finstack-quant/econ/tests/reference/dynamic_panel.R
# Reference R 4.6.1, plm 2.6-7. Compare to absolute tolerance 1e-10.
library(plm)

d <- expand.grid(t = 1:6, firm = 1:12)
d$x <- with(d, (t^2 + 7*firm*t + 5*firm) %% 17 - 8)
d$y <- 0
for (i in seq_len(nrow(d))) {
    f <- d$firm[i]
    t <- d$t[i]
    lagged <- if (t == 1) 0 else d$y[i-1]
    d$y[i] <- lagged/2 + d$x[i]/4 + f + (t^2*f + 3*f^2*t + 9*t) %% 13 - 6
}
options(digits = 16)
print(R.version.string)
print(packageVersion("plm"))
for (step in c("onestep", "twosteps")) {
    fit <- pgmm(y ~ lag(y, 1) + x | lag(y, 2:4) | x,
        data = d, index = c("firm", "t"), effect = "individual",
        model = step, transformation = "d", collapse = TRUE)
    print(step)
    print(coef(fit))
    print(vcovHC(fit))
    print(sapply(1:2, function(k) mtest(fit, k, vcov = vcovHC)$statistic))
    if (step == "twosteps") print(c(sargan(fit)$statistic, sargan(fit)$p.value))
}

# Rebuild all retained moment matrices after each issuer omission, without
# a cross-product downdate. Hold the full-sample first fit fixed when checking
# score support for the corrected second step. Rows with unavailable lagged
# instruments get zero entries. A calendar gap starts a new run.
check <- function(data, max_lag, expected) {
    inputs <- lapply(split(data, data$firm), function(g) {
        k <- seq_len(nrow(g))
        depth <- k - cummax(ifelse(c(TRUE, diff(g$t) != 1), k, 0))
        r <- k[depth >= 2]
        Z <- vapply(2:max_lag, function(h) {
            ifelse(depth[r] >= h, g$y[pmax(r-h, 1)], 0)
        }, numeric(length(r)))
        dx <- diff(g$x)[r-1]
        X <- cbind(diff(g$y)[r-2], dx)
        D <- diag(nrow(g))[r, ] - diag(nrow(g))[r-1, ]
        list(Z = cbind(Z, dx), X = X, y = D %*% g$y, H = tcrossprod(D))
    })
    Z <- do.call(rbind, lapply(inputs, function(a) a$Z))
    X <- do.call(rbind, lapply(inputs, function(a) a$X))
    Y <- do.call(rbind, lapply(inputs, function(a) a$y))
    S <- Reduce("+", lapply(inputs, function(a) crossprod(a$Z, a$H %*% a$Z)))
    M <- crossprod(Z, X)
    W <- t(M) %*% solve(S)
    b <- solve(W %*% M, W %*% crossprod(Z, Y))
    scores <- do.call(rbind, lapply(inputs, function(a) crossprod(a$y - a$X %*% b, a$Z)))
    rank <- function(A) sum(svd(A, nu = 0, nv = 0)$d > 1e-9)
    estimable <- function(A) sapply(seq_len(ncol(A)), function(j) rank(A) > rank(A[, -j, drop = FALSE]))
    support <- rep(TRUE, ncol(X))
    for (i in seq_along(inputs)) {
        kept <- inputs[-i]
        z <- do.call(rbind, lapply(kept, function(a) a$Z))
        x <- do.call(rbind, lapply(kept, function(a) a$X))
        J <- crossprod(z, x)
        support <- support & estimable(J)
        if (rank(scores) == ncol(Z)) support <- support & estimable(scores[-i, ] %*% J)
    }
    stopifnot(identical(unname(support), expected))
    print(list(coef = b, supported = support, two_step_identified = rank(scores) == ncol(Z)))
}
singleton <- d
singleton$x <- with(d, as.numeric(firm == 1 & t >= 3))
singleton$y[2] <- singleton$y[1]
replicated <- singleton
replicated$x[9:12] <- 1
short <- d
short$t[short$firm != 1 & short$t >= 5] <- short$t[short$firm != 1 & short$t >= 5] + 2
check(singleton, 2, c(TRUE, FALSE))
check(singleton, 3, c(TRUE, FALSE))
check(replicated, 3, c(TRUE, TRUE))
check(short, 4, c(TRUE, TRUE))
check(d, 4, c(TRUE, TRUE))

# The second weight is singular with two instruments. With three instruments
# the model fits, but growth still depends on one issuer.
for (step in c("onestep", "twosteps")) {
    last <- if (step == "onestep") 2 else 3
    fit <- pgmm(y ~ lag(y, 1) + x | lag(y, 2:last) | x,
        data = singleton, index = c("firm", "t"), effect = "individual",
        model = step, transformation = "d", collapse = TRUE)
    print(coef(fit))
    print(vcovHC(fit))
    print(sapply(1:2, function(k) mtest(fit, k, vcov = vcovHC)$statistic))
}
