# Run from the Quant workspace root with Rscript --vanilla
# finstack-quant/econ/tests/golden/did.R, optionally followed by --check.
# Statistical reference: Callaway and Sant'Anna (2021), doi:10.1016/j.jeconom.2020.12.001.
# Base R regressions provide an independent reference for the unadjusted,
# never-treated, no-anticipation case. jsonlite is used only to exchange results.
source_path <- "finstack-quant/econ/tests/golden/did.R"
target_path <- "finstack-quant/econ/tests/golden/did.json"
entity <- rep(0:30, each = 4)
period <- rep(1:4, 31)
cohort <- ifelse(entity < 7, 2, ifelse(entity < 18, 3, 0))
path <- ifelse(cohort == 2, c(0, 2, 4, 6)[period],
               ifelse(cohort == 3, c(0, 0, 10, 12)[period], 0))
noise <- (((entity + 3) * (period + 6)) %% 13) / 4
y <- 3 * entity + c(3, 1, 5, 8)[period] + path + noise
treated <- cohort != 0 & period >= cohort
level <- 0.95
step <- 1e-4

# Estimate every cell by the interaction in a saturated two-by-two regression.
# Recalculate all cohort weights when perturbing an entity's observation mass.
fit <- function(weights) {
    estimates <- numeric()
    events <- numeric()
    n <- numeric()
    for (g in 2:3) for (t in 1:4) {
        s <- cohort %in% c(g, 0) & period %in% c(t, g - 1)
        a <- as.numeric(cohort[s] == g)
        b <- as.numeric(period[s] == t)
        result <- if (t == g - 1) 0 else {
            model <- lm(y[s] ~ a * b, weights = weights[entity[s] + 1])
            stopifnot(model$rank == 4)
            unname(coef(model)["a:b"])
        }
        estimates <- c(estimates, result)
        events <- c(events, t - g)
        n <- c(n, sum(weights[entity[cohort == g & period == t] + 1]))
    }
    avg <- function(k) weighted.mean(estimates[k], n[k])
    dynamic <- vapply(sort(unique(events)), function(i) avg(events == i), numeric(1))
    c(estimates, dynamic, avg(events >= 0))
}

weights <- rep(1, 31)
estimate <- fit(weights)
joint_covariance <- function(h) {
    jacobian <- vapply(seq_along(weights), function(i) {
        delta <- h * (seq_along(weights) == i)
        (fit(weights + delta) - fit(weights - delta)) / (2 * h)
    }, numeric(length(estimate)))
    tcrossprod(jacobian)
}
covariance <- joint_covariance(step)
std_error <- sqrt(diag(covariance))
radius <- qnorm((1 + level) / 2) * std_error
labels <- c(sprintf("cell(%d,%d)", rep(2:3, each = 4), rep(1:4, 2)),
            sprintf("event(%d)", -2:2), "simple")
# A second step size checks numerical differentiation before saving a fixture.
tolerance <- 5e-9
stopifnot(length(estimate) == length(labels), all(is.finite(estimate)),
          all(is.finite(covariance)), all(estimate[c(1, 6, 10)] == 0),
          abs(tail(estimate, 1) - 327.5 / 43) < 1e-12,
          max(abs(covariance - joint_covariance(2 * step))) < tolerance)

case <- list(y = y, treated = treated,
             spec = list(entities = entity, periods = period, level = level),
             labels = labels, estimates = estimate, std_errors = std_error,
             lower = estimate - radius, upper = estimate + radius,
             covariance = covariance)
meta <- list(
    suite_id = "econ_did",
    description = "Two adoption cohorts and never-treated controls using universal g-1 baselines",
    reference_source = list(name = "R stats::lm", version = as.character(getRversion())),
    generated = list(at = "2026-12-13", by = "did.R",
                     command = paste("Rscript --vanilla", source_path),
                     environment = list(jsonlite = as.character(packageVersion("jsonlite")))),
    status = "provisional", schema_version = 1L,
    extra = list(source_md5 = unname(tools::md5sum(source_path)),
                 case_weight_step = step, abs_tolerance = tolerance,
                 inference = "Pointwise normal intervals from entity case-weight derivatives")
)
suite <- list(meta = meta, cases = list(case))
args <- commandArgs(trailingOnly = TRUE)
if (identical(args, "--check")) {
    stored <- jsonlite::read_json(target_path, simplifyVector = FALSE)
    stopifnot(identical(stored$meta$extra$source_md5, meta$extra$source_md5),
              identical(stored$meta$suite_id, meta$suite_id), length(stored$cases) == 1)
    saved <- stored$cases[[1]]
    stopifnot(identical(names(saved), names(case)))
    for (field in c("y", "treated", "spec", "labels")) {
        stopifnot(identical(unname(unlist(saved[[field]])), unname(unlist(case[[field]]))))
    }
    for (field in c("estimates", "std_errors", "lower", "upper", "covariance")) {
        actual <- unlist(saved[[field]])
        reference <- as.vector(case[[field]])
        stopifnot(length(actual) == length(reference), max(abs(actual - reference)) < tolerance)
    }
    message("Verified all DiD estimates, intervals and joint covariance against R.")
} else {
    stopifnot(length(args) == 0)
    jsonlite::write_json(suite, target_path, auto_unbox = TRUE, pretty = TRUE, digits = 16)
}
