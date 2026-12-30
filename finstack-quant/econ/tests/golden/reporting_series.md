# ARDL and SARIMA reporting controls

## ARDL

The regression has one lag of the outcome and a contemporaneous driver.
Calendar quarter 6 has no outcome, so both 6 and 7 drop out. The first
quarter supplies a lag only. Moving quarter 10 to the front of the input
checks the mapping back to original row indices. These independent base R
commands supplied the coefficient, standard error, BIC and recursive
conditional means in the test.

```r
options(digits = 16)
x <- 0:10
y <- c(2, 2, 5, 7, 8, 12, NA, 11, 13, 14, 18)
f <- lm(y[-1] ~ y[-11] + x[-1])
summary(f)
BIC(f)
b <- coef(f)
first <- b[1] + b[2] * 18 + b[3] * 11
c(first, b[1] + b[2] * first + b[3] * 12)
```

## SARIMA

For the quarterly random walk with fixed unit innovation variance,
the fitted value repeats the previous year's quarter. All eight observed
differences equal one. Forecasts repeat 3, 4, 5, 6, 3. The first four
forecasts each have one new shock. The fifth has two independent shocks
and a standard error of √2. Across five steps, Bonferroni coverage at 95%
uses the 99.5th normal percentile for the upper endpoint.

For the estimated white noise regression, the errors 1, −1, 0, 0, −1, 1
are orthogonal to the constant and the driver. The intercept is one and
the slope is two. The Gaussian variance estimate is 4/6. The driver's
centered sum of squares is 17.5. Prediction conditions on fixed estimates.
These base R expressions supplied the test endpoints and likelihood.

```r
options(digits = 16)
c(3 - qnorm(.975), 6 + qnorm(.975), 3 + sqrt(2) * qnorm(.995))
logLik(lm(c(2, 2, 5, 7, 8, 12) ~ I(0:5)))
se <- sqrt((4/6) / 17.5)
c(se, 2 - qnorm(.975) * se, 13 + qnorm(.975) * sqrt(4/6))
```
