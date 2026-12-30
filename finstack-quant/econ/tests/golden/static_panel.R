# Independent offline reference only. Run Rscript --vanilla on this file.
# Uses dense dummy projections and the inverse block covariance directly.
options(digits = 16)
g <- rep(1:5, c(4, 5, 4, 5, 4))
t <- c(1, 2, 4, 5, 1:5, 2:5, 1:5, 1:4)
x <- c(1, 3, 2, 6, 2, 3, 8, 5, 2, 6, 4, 7, 3, 0, 3, 1, 7, 2, 4, 8, 3, 9)
y <- c(5, 6, 9, 11, 9, 12, 16, 14, 8, 5, 3, 6, 1, 7, 12, 9, 16, 10, 18, 21, 15, 24)
h <- c(0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 1, 1, 0, 1, 0, 1, 0, 0, 1, 0, 1, 0)
D <- model.matrix(~ factor(g) - 1)
ng <- colSums(D)
N <- length(x)
G <- length(ng)
X <- cbind(1, x)
P <- D %*% solve(crossprod(D)) %*% t(D)

# Between, consecutive first differences and the nested dummy models.
b <- lm.fit(solve(crossprod(D), crossprod(D, X)), solve(crossprod(D), crossprod(D, y)))
print(coef(b))
fd <- which(diff(t) == 1 & diff(g) == 0)
fdx <- diff(x)[fd]
fdy <- diff(y)[fd]
fm <- lm(fdy ~ fdx - 1)
print(coef(fm))
print(fd)
pm <- lm(y ~ x)
fe <- lm(y ~ x + factor(g))
print(coef(fe))
print(anova(pm, fe)$F)
print(anova(pm, fe)$"Pr(>F)")
joint <- lm(y ~ x + factor(g) + factor(t) + factor(h))
print(summary(joint)$coefficients[2, ])

# Two-way CR1 slope covariance by residualizing the predictor alone.
partial <- resid(lm(x ~ factor(g) + factor(t) + factor(h)))
scores <- resid(joint) * partial
cluster <- function(codes) {
  totals <- tapply(scores, codes, sum)
  sum(totals^2) * length(totals) / (length(totals) - 1)
}
meat <- cluster(g) + cluster(t) - cluster(seq_along(scores))
print(meat * (N - 1) / df.residual(joint) / sum(partial^2)^2)

# Swamy-Arora using the repeated between design, then GLS and Hausman.
be <- lm.fit(P %*% X, P %*% y)
ve <- deviance(fe) / df.residual(fe)
vmu <- (sum(resid(be)^2) - (G - 2) * ve) / (N - sum(diag(solve(t(X) %*% P %*% X, t(X) %*% D %*% t(D) %*% X))))
print(c(ve, vmu))
print(1 - sqrt(ve / (ve + ng * vmu)))
V <- diag(N) * ve + vmu * tcrossprod(D)
gls <- function(X) {
  Vi <- solve(V)
  f <- solve(t(X) %*% Vi %*% X, t(X) %*% Vi %*% y)
  e <- y - X %*% f
  B <- solve(t(X) %*% Vi %*% X)
  C <- B * as.numeric(t(e) %*% Vi %*% e) / (N - ncol(X))
  print(f)
  print(C)
  if (ncol(X) == 2) {
    hausman <- (coef(fe)[2] - f[2])^2 / (vcov(fe)[2, 2] - B[2, 2])
    print(c(hausman, pchisq(hausman, 1, lower.tail = FALSE)))
  }
}
gls(X)
gls(cbind(X, P %*% x))

# Unbalanced LM, modified Wald and Wooldridge auxiliary slope with CR1.
lmstat <- N^2 / (2 * sum(ng * (ng - 1))) * (sum(crossprod(D, resid(pm))^2) / deviance(pm) - 1)^2
print(c(lmstat, pchisq(lmstat, 1, lower.tail = FALSE)))
e <- resid(fe)
s <- sum((tapply(e^2, g, mean) - mean(e^2))^2 / (tapply(e^2, g, var) / ng))
print(c(s, pchisq(s, G, lower.tail = FALSE)))
p <- which(diff(fd) == 1)
a <- resid(fm)[p]
b <- resid(fm)[p + 1]
aux <- lm(b ~ a - 1)
groups <- g[fd[p]]
print(groups)
se <- sqrt(sum(tapply(a * resid(aux), groups, sum)^2) * (length(unique(groups)) / (length(unique(groups)) - 1))) / sum(a^2)
f <- ((coef(aux) + 0.5) / se)^2
print(c(coef(aux), se, f, pf(f, 1, length(unique(groups)) - 1, lower.tail = FALSE)))

# Binding examples. Only the first two observations of each unit are adjacent.
x <- rep(1:3, 3)
y <- c(1, 3, 4, 2, 5, 6, 0, 1, 4)
g <- rep(1:3, each = 3)
print(anova(lm(y ~ x), lm(y ~ x + factor(g)))$F)
print(coef(lm(c(2, 3, 1) ~ c(1, 1, 1) - 1)))

# A zero between residual gives a negative unrestricted entity variance.
# Include a unit-level slope, whose mean should not be added a second time.
x <- c(1, 0, 2, 2, 1, 3, 2, 4, 3, 6, 3, 3)
y <- c(0, 1, 2, 4, 0, 2, 3, 2, 4, 5, 2, 5)
g <- rep(1:4, each = 3)
z <- rep(c(0, 1, 1, 0), each = 3)
print(coef(lm(y ~ x + z)))
print(coef(lm(y ~ x + z + ave(x, g))))
