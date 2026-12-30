# Rscript --vanilla finstack-quant/econ/tests/reference/ardl.R
# stats::embed lags the full calendar before
# complete.cases selects one common estimation sample for every lm formula.
set.seed(418L)
t <- 0:47
sales <- round(rnorm(length(t)), 3)
cost <- round(rnorm(length(t)), 3)
season <- factor(t %% 4)
eps <- rnorm(length(t), sd = .15)
signal <- 2 + c(0, .8, -.75, .4)[season] + .8 * sales - .3 * cost +
          .3 * c(0, head(sales, -1)) + .6 * c(0, head(cost, -1)) + eps
y <- round(as.numeric(filter(signal, .55, method = "recursive"))[1:44], 6)
y[23] <- NA
sales[10] <- cost[10] <- NA
d <- data.frame(t = t, y = c(y, rep(NA, 4)), sales, cost, season)
d$y1 <- c(NA, embed(d$y, 2)[,2])
d$y2 <- c(NA, NA, embed(d$y, 3)[,3])
d$sales1 <- c(NA, embed(sales, 2)[,2])
d$cost1 <- c(NA, embed(cost, 2)[,2])
common <- d[complete.cases(d),]
fits <- list(lm(y ~ sales + cost + season, common),
             lm(y ~ y1 + sales + cost + season, common),
             lm(y ~ y1 + sales + cost + sales1 + cost1 + season, common),
             lm(y ~ y1 + y2 + sales + cost + sales1 + cost1 + season, common))
bic <- vapply(fits, BIC, numeric(1))
stopifnot(which.min(bic) == 3)
winner <- fits[[3]]
for (i in 45:48) {
    d$y1[i] <- d$y[i-1]
    d$y[i] <- predict(winner, d[i,])
}
case <- list(y = y, x = cbind(sales, cost), kept = common$t, bic = bic,
             coefficients = unname(coef(winner)), residuals = unname(resid(winner)),
             forecasts = d$y[45:48])
cat(jsonlite::toJSON(case, auto_unbox = TRUE, na = "null", digits = 16), "\n")
