# Pipe fractional_check.py into this offline comparison from the workspace root.
# Targets are fixed independently from the dense base-R worksheet fractional.R.
# No packages are installed here. A missing dependency fails the comparison.
options(digits = 17)
record <- jsonlite::parse_json(readLines(file("stdin"), n = 1L), simplifyVector = TRUE)
x <- c(2, -1, 4, 3, 1, -2, 3, 1, 0, 2, -3, -1)
stopifnot(identical(as.numeric(record$levels), x), identical(dim(record$series), c(2L, 12L)))
orders <- c(.25, -.3)
gph <- c(-0.097889676977526638, 0.603656287578093309)
series <- list(
  c(
    1.25, -2.0625, 3.5703125, 1.533203125, -0.5684814453125, -3.170623779296875,
    2.69026565551757812, -0.22845363616943359, -1.00569394230842590,
    1.28795758634805679, -4.10128950420767069, -0.97533929557539523
  ),
  c(
    1.25, -1.375, 2.96875, 3.07062499999999972, 1.45129687499999993, -1.83362781250000006,
    2.14246817187499961, 0.98980307031249992, -0.12475861720703141,
    1.53638340822460928, -3.07651345540162113, -2.34495083786128333
  )
)

compare <- function(label, actual, expected) {
  stopifnot(is.numeric(actual), length(actual) == length(expected), all(is.finite(actual)))
  error <- max(abs(actual - expected))
  cat(label, "maximum absolute error", error, "\n")
  stopifnot(error <= 2e-12)
}

print(c(Python = record$python, Quant = record$quant, R = as.character(getRversion()), jsonlite = as.character(packageVersion("jsonlite"))))
compare("Quant GPH d and asymptotic SE", c(record$d, record$std_error), gph)
for (i in seq_along(orders)) {
  compare(paste("Quant innovations at d =", orders[i]), record$series[i, ], series[[i]])
}

if (!requireNamespace("fracdiff", quietly = TRUE)) {
  stop("R package fracdiff unavailable. The external comparison did not run.")
}
print(c(fracdiff = as.character(packageVersion("fracdiff"))))
# For n = 12, trunc(n ^ 0.67) gives bins 1 through 5, without trimming.
fit <- fracdiff::fdGPH(x, bandw.exp = 0.67)
compare("fracdiff GPH d and asymptotic SE", c(fit$d, fit$sd.as), gph)
for (i in seq_along(orders)) {
  compare(
    paste("fracdiff differences at d =", orders[i]),
    fracdiff::diffseries(x, d = orders[i]), series[[i]]
  )
}
