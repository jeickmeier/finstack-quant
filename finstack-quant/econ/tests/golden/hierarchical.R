# Independent unbalanced random-intercept REML control. One issuer has one row.
library(nlme)
d <- data.frame(
    issuer = rep(LETTERS[1:5], c(3, 2, 4, 3, 1)),
    sector = rep(c("Food", "Retail"), c(5, 8)),
    x = c(0, 1, 3, 2, 4, 1, 0, 1, 3, 3, 1, 4, 1),
    y = c(10, 11, 17, 17, 21, 25, 24, 26, 30, 24, 20, 28, 23))
fit <- lme(y ~ x + sector, data = d, random = ~ 1 | issuer, method = "REML",
           control = lmeControl(niterEM = 80, tolerance = 1e-10))
options(digits = 16)
print(fixef(fit))
print(ranef(fit))
print(fit$sigma^2)
print(as.numeric(getVarCov(fit)))
print(packageVersion("nlme"))

# Check the variance ratio independently. Default EM initialization stopped
# about 2e-5 short of the variance optimum on this small, unbalanced sample.
X <- model.matrix(~x+sector, d)
Z <- model.matrix(~0+issuer, d)
df <- nrow(X) - ncol(X)
objective <- function(v, components = FALSE) {
    V <- diag(nrow(d)) + v * tcrossprod(Z)
    P <- solve(V)
    G <- t(X) %*% P %*% X
    b <- solve(G, t(X) %*% P %*% d$y)
    r <- d$y - X %*% b
    s2 <- drop(t(r) %*% P %*% r) / df
    if (components) return(c(s2, v * s2))
    log(det(V)) + log(det(G)) + df * log(s2)
}
v <- optimize(objective, c(0,100), tol=1e-12)$minimum
stopifnot(max(abs(objective(v, TRUE) - c(fit$sigma^2,as.numeric(getVarCov(fit))))) < 1e-5)

# Two competing modes. Use a dense 184 × 184 covariance and a scalar
# optimization in each basin, independently of the grouped QR score.
g <- rep(1:7, c(rep(1,4), rep(60,3)))
d <- data.frame(y = c(rep(c(-2.13,2.13),2),
                     rep(c(-.16,0,.16),each=60) + rep(c(-1,1),90)*sqrt(59/60)))
Z <- model.matrix(~0+factor(g))
X <- matrix(1, nrow(d), 1)
df <- nrow(d) - 1
profile <- function(v) objective(v) + df * log(df)
small <- optimize(profile, c(0,.1), tol=1e-12)
large <- optimize(profile, c(.1,5), tol=1e-12)
for (fit in list(small, large)) {
    v <- fit$minimum
    print(c(criterion = fit$objective, ratio = v, offset = 2.13 * v/(1+v)))
}
stopifnot(small$objective < large$objective, small$objective < profile(0))
