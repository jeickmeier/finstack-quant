# Rscript finstack-quant/econ/tests/reference/correction.R
# Requires urca 1.3-4. The first fit uses a levels relationship followed by
# an independent conditional regression. The second uses rank-one ca.jo
# with the intercept outside the cointegrating relation.
library(urca)
options(digits = 16)
print(packageVersion("urca"))
t <- 1:48
x <- 100 + cumsum((17*t^2 + 53*t) %% 101 - 47)
y <- 2*x + 10 + (11*t^2 + 7*t) %% 41
for (trend in c(FALSE, TRUE)) {
  long <- if (trend) lm(y ~ x + t) else lm(y ~ x)
  design <- data.frame(
    dy = diff(y)[-1],
    equilibrium = residuals(long)[2:47],
    dx = diff(x)[-1],
    dy1 = diff(y)[-47],
    dx1 = diff(x)[-47]
  )
  short <- lm(dy ~ ., data = design)
  print(coef(short))
  future <- c(x, 397, 398, 396)
  path <- y
  for (i in 49:51) {
    last <- i - 1
    fitted <- predict(long, data.frame(x = future[last], t = last))
    update <- data.frame(
      equilibrium = unname(path[last] - fitted),
      dx = future[i] - future[last],
      dy1 = path[last] - path[last - 1],
      dx1 = future[last] - future[last - 1]
    )
    path[i] <- path[last] + predict(short, update)
  }
  print(tail(path, 3))
}
basket <- cbind(y, x)
test <- ca.jo(basket, type = "trace", ecdet = "none", K = 2, spec = "transitory")
model <- cajorls(test, r = 1)
print(test@teststat)
print(model$beta)
coef <- coef(model$rlm)
print(coef)
print(crossprod(residuals(model$rlm)) / nrow(test@Z0))
for (i in 49:51) {
  last <- basket[i - 1, ]
  ect <- last %*% model$beta
  change <- c(ect, 1, last - basket[i - 2, ]) %*% coef
  basket <- rbind(basket, last + change)
}
print(tail(basket, 3))
