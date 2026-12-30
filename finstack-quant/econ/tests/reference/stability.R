# Offline only. From repo root run Rscript --vanilla finstack-quant/econ/tests/reference/stability.R
# Verified with base R 4.6.1. jsonlite is needed only to write frozen null inputs.
options(digits = 16)
response <- c(1, 2, 1, 2, 1, 2, 11, 12, 11, 12, 11, 12, 4, 5, 4, 5, 4, 5)
n <- length(response)
time <- seq_len(n)
dates <- 4:14
stable <- lm(response ~ 1)
# Evaluate F by anova, LM by the auxiliary fit and LR by profiled likelihood.
scans <- t(vapply(dates, function(d) {
  change <- time > d
  split <- lm(response ~ change)
  aux <- lm(residuals(stable) ~ change)
  c(
    F = anova(stable, split)[2, "F"], LM = n * summary(aux)$r.squared,
    LR = as.numeric(2 * (logLik(split) - logLik(stable)))
  )
}, numeric(3)))
print(scans)
print(apply(scans, 2, function(x) c(max(x), mean(x), log(mean(exp(x / 2))))))
print(pf(scans[3, 1], 1, 16, lower.tail = FALSE))
# Expand the estimation sample one row at a time, using forecast standard errors.
errors <- vapply(2:n, function(i) {
  fit <- lm(response ~ 1, subset = time < i)
  (response[i] - coef(fit)[1]) / sqrt(1 + 1 / (i - 1))
}, numeric(1))
fraction <- seq_along(errors) / length(errors)
cs <- cumsum(errors) / (sd(errors) * sqrt(length(errors)))
css <- cumsum(errors^2) / sum(errors^2)
print(cbind(errors, cs, css))
print(c(max(abs(cs) / (1 + 2 * fraction)), max(abs(css - fraction))))
# Enumerate every pair of admissible dates. Retain candidate C in the
# simultaneous acceptance set before projecting the surviving pairs.
pairs <- t(combn(dates, 2))
pairs <- pairs[pairs[, 2] - pairs[, 1] >= 4, , drop = FALSE]
groups <- function(cuts) factor(findInterval(time - 1, cuts))
rss <- apply(pairs, 1, function(cuts) deviance(lm(response ~ groups(cuts))))
print(c(deviance(stable), min(deviance(stable) / (1 + scans[, 1] / 16)), min(rss)))
table <- anova(stable, lm(response ~ groups(pairs[which.min(rss), ])))
print(table)
udmax <- max(scans[, 1], table[2, "F"])
print(c(
  length(dates) * pf(max(scans[, 1]), 1, 16, lower.tail = FALSE),
  nrow(pairs) * pf(table[2, "F"], 2, 15, lower.tail = FALSE),
  length(dates) * pf(udmax, 1, 16, lower.tail = FALSE) + nrow(pairs) * pf(udmax, 2, 15, lower.tail = FALSE)
))
print(tapply(rss, pairs[, 1], min))
print(tapply(rss, pairs[, 2], min))
ok <- rss <= min(rss) * (1 + 2 / 13 * qf(1 - 0.05 / (nrow(pairs) - 1), 2, 13))
print(pairs[ok, , drop = FALSE])
# The null rejection check uses fresh Gaussian outcomes from R with a
# separate PCG calibration seed per experiment. The interval is chosen
# independently of the realized counts.
print(qbinom(c(0.0005, 0.9995), 128, 0.1))
if (identical(Sys.getenv("WRITE_STABILITY_INPUTS"), "1")) {
  set.seed(21703)
  null <- matrix(rnorm(12 * 128), nrow = 128)
  writeLines(jsonlite::toJSON(null, digits = 16), "finstack-quant/econ/tests/data/stability_null.json")
}
# Fit the external factor series using the independent stacked Gaussian
# conditioning implementation and all 18 observed months of its baseline.
invisible(capture.output(source("finstack-quant/econ/tests/reference/factors.R")))
z <- condition(x, baseline$p)$m[3:20]
outcome <- c(
  0.1, 1.5, 3.6, 1.45, 1.9, -1.52, -4.25, -3.27, 0.53,
  -1.55, -5.02, -2.9, -1.98, 2.65, 5.4, 4.95, -0.1, -2.02
)
loss <- function(cuts) deviance(lm(outcome ~ groups(cuts) * z))
single <- sapply(dates, loss)
double <- apply(pairs, 1, loss)
best <- c(deviance(lm(outcome ~ z)), min(single), min(double))
print(z)
print(n * log(best / n) + c(3, 6, 9) * log(n))
d <- dates[which.min(single)]
print(d)
print(coef(lm(outcome ~ z, subset = time <= d)))
print(coef(lm(outcome ~ z, subset = time > d)))
