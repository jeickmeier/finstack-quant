check <- function(actual, expected, tolerance, relative = 0) {
    if (!is.numeric(actual) || !is.numeric(expected) || !length(expected) ||
        !identical(dim(actual), dim(expected)) || length(actual) != length(expected) ||
        !all(is.finite(actual)) || !all(is.finite(expected))) {
        stop("missing, nonfinite or incorrectly shaped data for ", deparse1(substitute(actual)))
    }
    bad <- which(abs(actual - expected) > pmax(tolerance, relative * abs(expected)))
    if (length(bad)) {
        i <- bad[1]
        stop(sprintf("%s element %d: %.17g, expected %.17g",
                     deparse1(substitute(actual)), i, actual[i], expected[i]))
    }
}

main <- function(studies, requested) {
    if (!length(requested)) requested <- names(studies)
    if (!all(requested %in% names(studies))) stop("Unknown package in request")
    passed <- vapply(requested, function(pkg) {
        tryCatch({
            suppressPackageStartupMessages(library(pkg, character.only = TRUE))
            message(pkg, " ", packageVersion(pkg))
            studies[[pkg]]()
            message(pkg, " passed")
            TRUE
        }, error = function(e) {
            message(pkg, " failed: ", conditionMessage(e))
            FALSE
        })
    }, logical(1))
    if (!all(passed)) stop("Failed checks: ", paste(names(passed)[!passed], collapse = ", "))
}
