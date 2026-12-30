# External reference check from the workspace root. See moments.md.
# Rscript --vanilla finstack-quant/econ/tests/reference/moments_check.R
# Requires the CRAN gmm package in the calling R environment.
sample <- read.csv("finstack-quant/econ/tests/data/moments.csv")
stopifnot(nrow(sample) == 200L, all(is.finite(as.matrix(sample))))
print(c(R = as.character(getRversion()), gmm = as.character(packageVersion("gmm"))))
fit <- gmm::gmm(y ~ x, ~ z1 + z2, data = sample, vcov = "MDS")
test <- gmm::specTest(fit)$test
stopifnot(
    length(coef(fit)) == 2L,
    max(abs(coef(fit) - c(1.1475061072304333, 0.6358179540873119))) <= 1e-7,
    identical(dim(test), c(1L, 2L)),
    abs(test[1, "J-test"] - 0.04845180237409213) <= 1e-7,
    abs(test[1, "P-value"] - 0.825779489324426) <= 1e-7
)
print(test, digits = 16)
