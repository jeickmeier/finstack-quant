# Independent QR, explicit issuer dummies and dense Bartlett kernel.
# Run Rscript finstack-quant/econ/tests/reference/projection.R to reproduce
# the reference values embedded in src/projection.rs. Base R 4.6.1.
t <- 0:11
y <- c(1, 3, 4, 5, 2, 6, 1, 8, 4, 2, 7, 3)
x <- (5*t) %% 7 - 3
sample_rows <- function(h, panel = FALSE, cumulative = FALSE) {
    j <- 2:(length(t)-h)
    one <- function(y, issuer) data.frame(
        y = if (cumulative) sapply(j, function(i) sum(y[i:(i+h)])) else y[j+h],
        date = t[j], shock = x[j], lag_shock = x[j-1], lag_y = y[j-1], id = issuer)
    first <- one(y, 0)
    if (panel) rbind(first, one(y + 20 + t %% 3, 1)) else first
}
estimate <- function(data, z = data$shock) {
    # Regress on predetermined controls and a single excluded instrument.
    Z <- model.matrix(~ lag_shock + lag_y + z, data)
    if (any(data$id == 1)) Z <- cbind(Z, issuer = data$id)
    d <- qr.solve(Z, cbind(data$y, data$shock))
    slope <- d["z", 1] / d["z", 2]
    weights <- qr.solve(Z, diag(nrow(Z)))["z", ]
    u <- cbind(data$y, data$shock) - Z %*% d
    se <- function(e) {
        scores <- rowsum(weights*e, group = data$date)
        dist <- abs(outer(sort(unique(data$date)), sort(unique(data$date)), "-"))
        sqrt(drop(t(scores) %*% pmax(1 - dist/2, 0) %*% scores))
    }
    c(slope = unname(slope), se = unname(se((u[,1] - slope*u[,2]) / d["z", 2])),
      first = unname((d["z", 2]/se(u[,2]))^2), ar = unname(2*pnorm(-abs(d["z", 1]/se(u[,1])))))
}
options(digits = 16)
for (h in 0:1) {
    d <- sample_rows(h)
    print(estimate(d)[1:2])
    print(estimate(sample_rows(h, panel=TRUE))[1:2])
    print(estimate(sample_rows(h, cumulative=TRUE))[1:2])
    print(estimate(d, d$shock + (d$date %% 3)*0.4))
    print(estimate(d, d$date %% 2))
}

# Leave-one-date identification, independent QR and an explicit intercept.
# The reduced form and first stage both use z alongside the intercept.
i <- 0:100
z <- as.numeric(i == 0)
x <- (-1)^floor(i/2)
y <- (-1)^i
X <- cbind(1, z)
stopifnot(qr(X)$rank == 2, qr(X[-1, ])$rank == 1,
          all.equal(unname(qr.solve(X, y)[2]), 1),
          all.equal(unname(qr.solve(X, x)[2]), 1))
issuer <- rep(0:1, each=101)
Xp <- cbind(1, issuer, rep(z, 2))
stopifnot(qr(Xp)$rank == 3, qr(Xp[rep(i,2) != 0, ])$rank == 2)

# No residual score variation in the slope direction even with nonzero RSS.
x <- rep(c(-1, 0, 1, 0), 25)
y <- rep(c(-3, 1, 3, -1), 25)
stopifnot(all(x * (y - 3*x) == 0), sum((y - 3*x)^2) == 50)

# Simultaneous 99% binomial acceptance, three marginal plus one family
# interval per design for two designs. See projection_qualification.
print(qbinom(c(0.01/16, 1-0.01/16), 2000, 0.95))
