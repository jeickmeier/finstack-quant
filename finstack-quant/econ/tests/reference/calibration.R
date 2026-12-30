# Rscript --vanilla finstack-quant/econ/tests/reference/calibration.R
# Replicate the directional slope test by weighted cross products and a dense
# Bartlett distance kernel. No Rust outputs feed these reference calculations.
e <- c(0,2,-1,0,1,-1,-2,1,-1,0)
delta <- c(1,-1,2,-1,2,0,1,1,-1,2) - e
model <- lm(-e ~ delta)
x <- model.matrix(model)
scores <- solve(crossprod(x), t(x)) %*% diag(residuals(model))
w <- pmax(1 - abs(outer(1:10, 1:10, "-"))/2, 0)
se <- sqrt(diag(scores %*% w %*% t(scores)))[2]
print(c(coef(model), se, 2*pt(-abs(coef(model)[2]/se),8)), digits=16)
print(21 + quantile(-e[1:8], c(.1,.9)), digits=16)

# Repeat the Juniper benchmark with the same historical inputs as bridge.R.
invisible(capture.output(source("finstack-quant/econ/tests/reference/bridge.R")))
for (lag in 1:2) {
    results <- t(vapply(holdout, function(t) {
        delay <- lag - 1L
        point <- predict_at(t, 0L, lag, delay)
        prior <- seq.int(s$nowcast$min_history + lag + 1L, t - delay - 1L)
        u <- y[prior] - vapply(prior, predict_at, numeric(1), months=0L, lag=lag)
        score <- function(interval) {
            err <- y[t] - interval
            c(covered=err[1] >= 0 & err[2] <= 0, width=100*diff(interval),
              pinball=100 * mean(err * (c(.1,.9) - (err < 0))))
        }
        c(score(point + sd(u)*qnorm(c(.1,.9))),
          score(point + quantile(u, c(.1,.9), names=FALSE)))
    }, numeric(6)))
    print(colMeans(results), digits=16)
}
