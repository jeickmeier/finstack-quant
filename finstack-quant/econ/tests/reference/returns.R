# R 4.6.1, ivx 2.0.0. Source for predictive.rs reference assertions.
# The package pairs y[-1] with x[-length(x)]. Use complete origin vectors.
library(ivx)
i <- 0:48
panel <- data.frame(
  x = cumsum((i * 5) %% 13 - 6),
  w = cumsum((i * 7) %% 17 - 8),
  y = ((i * 23) %% 37 - 18) / 100
)
options(digits = 16)
for (h in c(1, 3, 6)) {
  model <- ivx(y ~ x + w, data = panel, horizon = h)
  print(list(horizon = h, coefficients = coef(model), se = model$se,
             wald = model$Wald_Joint))
  # Evaluate direct forecast OLS and the expanding mean on completed windows.
  outcomes <- vapply(seq_len(nrow(panel) - h), function(t) {
    sum(panel$y[t + seq_len(h)])
  }, numeric(1))
  origin <- 24:(nrow(panel) - h - 1)
  errors <- vapply(origin, function(t) {
    fit <- lm(outcomes ~ x + w, data = transform(panel[seq_along(outcomes), ], outcomes = outcomes),
              subset = seq_len(t - h + 1))
    forecast <- predict(fit, newdata = panel[t + 1, ])
    outcomes[t + 1] - c(forecast, mean(outcomes[seq_len(t - h + 1)]))
  }, numeric(2))
  print(1 - sum(errors[1, ]^2) / sum(errors[2, ]^2))
}

# Persistent predictor with negatively correlated return innovations.
t <- 1:119
innovation <- ((t * 419) %% 37 - 18) / 100
x <- Reduce(function(prev, z) 0.98 * prev + z, innovation,
            init = 1, accumulate = TRUE)
y <- 0.02 * x[-length(x)] - 0.5 * innovation + ((t * 257) %% 31 - 15) / 200
model <- ivx(y ~ x, data = data.frame(y = c(0, y), x = x), horizon = 12)
print(list(coefficients = coef(model), se = model$se, wald = model$Wald_Joint))

# Pre-event market model with five observations, one-session gap and a
# three-session window. Each issuer and date occurs once so CR1 is HC1.
market <- c(0, .01, -.02, 0, .01, -.01, 0, .01, 0, 0)
A <- c(0, .02, -.04, 0, .02, -.02, .01, .04, .03, 0)
B <- c(0, .01, -.02, 0, .01, -.01, 0, .02, -.02, -.01)
car <- function(stock, at) {
  window <- (at - 1):(at + 1)
  model <- lm(stock ~ market, subset = (at - 7):(at - 3))
  sum(stock[window] - predict(model, data.frame(market = market[window])))
}
cars <- c(car(A, 8), car(B, 9))
print(c(cars = cars, mean = mean(cars), se = sd(cars) / sqrt(length(cars))))

# Q10. Exact and resolved neighbors, with the initial row dated zero.
# A constant three-month sum equals its historical mean at all 22 origins.
outcomes <- rep(3 * 0.01, 46)
zero_errors <- vapply(24:45, function(t) {
  outcomes[t + 1] - mean(outcomes[seq_len(t - 2)])
}, numeric(1))
stopifnot(length(zero_errors) == 22, all(zero_errors == 0))

# The exact tracker has alpha = 0 and beta = 1. Perturb one event day by
# an issuer-specific amount. CR1 reduces to HC1 for unique issuers and dates.
market <- ((0:299) %% 9 - 4) * 0.01
shock <- (1:100) * 1e-6
cars <- vapply(1:100, function(i) {
  at <- 62 + i
  stock <- market
  stock[at] <- stock[at] + shock[i]
  window <- (at - 1):(at + 1)
  fit <- lm(stock ~ market, subset = (at - 61):(at - 2))
  sum(stock[window] - predict(fit, data.frame(market = market[window])))
}, numeric(1))
stopifnot(max(abs(cars - shock)) < 1e-14)
print(c(mean = mean(cars), se = sd(cars) / sqrt(length(cars)), t.test(cars)$conf.int))
