# Rscript finstack-quant/econ/tests/reference/regularization.R
# Exhaustively enumerate the 3^p possible slope signs. Solve each active
# normal equation exactly and check the inactive subgradients. Verify the
# results independently with glmnet 5.2, Gaussian coordinate descent.
library(glmnet)
x <- cbind(c(0, 1, 2, 2, 5, 4, 2, 7), c(2, 1, 1, 0, 2, 3, 1, 0))
y <- c(0, 3, 4, 5, 6, 7, 6, 8)
z <- scale(x, center = TRUE, scale = FALSE)
z <- scale(z, center = FALSE, scale = sqrt(colMeans(z^2)))
h <- crossprod(z) / length(y)
u <- drop(crossprod(z, y - mean(y))) / length(y)
penalty <- 0.4
sd_y <- sqrt(mean((y - mean(y))^2))
options(digits = 16)
for (alpha in c(0, 0.35, 1)) {
    l1 <- penalty * alpha
    a <- h + diag(penalty * (1 - alpha), ncol(x))
    # Unit response dispersion avoids glmnet's internal rescaling.
    # If y is divided by sd_y, L1 strength also divides by sd_y and L2 stays fixed.
    lambda <- l1 / sd_y + penalty * (1-alpha)
    model <- glmnet(x, (y-mean(y))/sd_y, alpha = (l1/sd_y)/lambda,
                    lambda = lambda, standardize = TRUE, control = list(thresh = 1e-20))
    reference <- drop(as.matrix(coef(model))) * sd_y
    reference[1] <- reference[1] + mean(y)
    solutions <- 0
    for (s in asplit(as.matrix(expand.grid(-1:1, -1:1)), 1)) {
        active <- s != 0
        b <- numeric(ncol(x))
        if (any(active)) b[active] <- solve(a[active, active, drop=FALSE], (u - l1*s)[active])
        if (!all(sign(b) == s) || any(abs((u - a %*% b)[!active]) > l1)) next
        beta <- b / attr(z, "scaled:scale")
        expected <- c(intercept = mean(y) - sum(beta*colMeans(x)), beta)
        stopifnot(max(abs(expected - reference)) < 1e-8)
        print(c(alpha = alpha, expected))
        solutions <- solutions + 1
    }
    stopifnot(solutions == 1)
}

# Single predictor normal equations and a free intercept in input units.
# The decimals encode one constant, even when computed via a different sum.
x <- c(rep(0.1 + 0.2, 4), rep(0.3, 4))
y <- rep(c(0, 1), each = 4)
stopifnot(diff(range(x)) <= .Machine$double.eps * sum(abs(range(x))))
stopifnot(mean(y) == 0.5, sum(y-mean(y)) == 0)
x <- c(-1,-1,-1, NA, NA, 1,1,1) * 1e-20
x[is.na(x)] <- mean(x, na.rm = TRUE)
z <- (x - mean(x)) / sqrt(mean((x-mean(x))^2))
slope <- (mean(z * (y - mean(y))) - 0.005) / (mean(z^2) + 0.005)
fitted <- mean(y) + z * slope
stopifnot(abs(mean(fitted) - 0.5) < 1e-14, fitted[4] == 0.5)
print(fitted)
