# Independent national controls from national.md. Quant is exercised separately.
library(leontief)
if (packageVersion("leontief") != "0.5") stop("Review the package's denominator convention before updating")
check <- function(actual, expected) {
    stopifnot(identical(dim(actual), dim(expected)),
              all(is.finite(actual)), max(abs(actual - expected)) <= 1e-12)
}
transactions <- rbind(c(20, 5), c(20, 0))
# leontief 0.5 divides directly by d. The hand table supplies gross output.
gross <- c(100, 50)
a <- input_requirement(transactions, gross)
check(a, rbind(c(.2, .1), c(.2, 0)))
check(output_allocation(transactions, gross), rbind(c(.2, .05), c(.4, 0)))
requirements <- leontief_inverse(a)
check(requirements, rbind(c(1.282051282051282, 0.1282051282051282),
                          c(0.2564102564102564, 1.0256410256410255)))
check(equilibrium_output(requirements, c(75, 30)), cbind(c(100, 50)))
check(equilibrium_output(requirements, c(7.8, 0)), cbind(c(10, 2)))
check(output_multiplier(requirements), cbind(c(1.5384615384615385, 1.1538461538461537)))
check(power_dispersion(requirements), cbind(c(1.1428571428571428, 0.8571428571428571)))
check(sensitivity_dispersion(requirements), cbind(c(1.0476190476190477, 0.9523809523809523)))
message("Stage 11 passed eight national checks with leontief ", packageVersion("leontief"))
