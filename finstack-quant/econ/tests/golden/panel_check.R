# Optional reference check from the workspace root, outside shipping and CI.
# With the packages below installed in an isolated R_LIBS_USER library, run
# Rscript --vanilla finstack-quant/econ/tests/golden/panel_check.R
# See https://lrberge.github.io/fixest/articles/standard_errors.html and
# https://sandwich.r-forge.r-project.org/reference/vcovCL.html.
stopifnot(getRversion() == "4.6.1", packageVersion("jsonlite") == "2.0.0",
          packageVersion("fixest") == "0.14.2", packageVersion("sandwich") == "3.1-3")

read_suite <- function(name) {
    path <- file.path("finstack-quant/econ/tests/golden", name)
    suite <- jsonlite::read_json(paste0(path, ".json"), simplifyVector = FALSE)
    stopifnot(suite$meta$reference_source$version == as.character(getRversion()),
              suite$meta$extra$source_md5 == unname(tools::md5sum(paste0(path, ".R"))))
    suite
}

check <- function(actual, expected, label, atol, rtol = 0) {
    if (is.matrix(actual)) {
        expected <- do.call(rbind, lapply(expected, unlist))
        stopifnot(identical(dim(actual), dim(expected)))
    } else {
        expected <- unlist(expected)
    }
    stopifnot(length(actual) == length(expected), all(is.finite(actual)), all(is.finite(expected)))
    delta <- abs(actual - expected)
    if (any(delta > atol + rtol * abs(expected))) {
        stop(label, " maximum absolute error ", max(delta))
    }
}

panel <- read_suite("panel")
tol <- panel$meta$extra
stopifnot(identical(vapply(panel$cases, `[[`, "", "id"),
                    c("disconnected", "connected", "entity_only")))
for (case in panel$cases) {
    X <- matrix(unlist(case$x), ncol = 2, byrow = TRUE)
    data <- data.frame(y = unlist(case$y), x = X[, 1], w = X[, 2],
                       unit = unlist(case$panel$entities), date = unlist(case$panel$periods))
    f <- if (case$panel$time_effects) y ~ x + w | unit + date else y ~ x + w | unit
    fit <- fixest::feols(f, data = data, fixef.rm = "singletons", fixef.tol = 1e-11,
                        fixef.iter = 10000, nthreads = 1, notes = FALSE)
    rows <- fixest::obs(fit)
    stopifnot(identical(names(coef(fit)), unlist(case$names)),
              identical(rows - 1L, unlist(case$rows)),
              identical(setdiff(seq_len(nrow(data)), rows) - 1L, unlist(case$singleton_rows)),
              identical(vapply(case$inference, `[[`, "", "method"), c("classical", "cr0", "cr1")))
    compare <- function(actual, expected, metric) {
        check(actual, expected, paste(case$id, metric), tol$abs_tolerance, tol$rel_tolerance)
    }
    compare(coef(fit), case$coefficients, "coefficients")
    compare(residuals(fit), case$residuals, "residuals")
    compare(sum(residuals(fit)^2), case$rss, "rss")
    for (ref in case$inference) {
        method <- ref$method
        vc <- if (method == "classical") "iid" else ~unit
        # Full exact rank discounts a separate redundant indicator in each
        # disconnected component. CR1 applies both G/(G-1) and (N-1)/(N-K).
        correction <- fixest::ssc(K.fixef = "full", K.exact = TRUE, K.adj = method != "cr0",
                                  G.adj = method == "cr1", G.df = "min", t.df = "min")
        V <- vcov(fit, vcov = vc, ssc = correction, vcov_fix = FALSE)
        stopifnot(isTRUE(attr(V, "df.K") == case$rank),
                  isTRUE(nobs(fit) - attr(V, "df.K") == case$residual_df),
                  isTRUE(attr(V, "df.t") == ref$reference_df))
        if (method != "classical") {
            stopifnot(isTRUE(attr(V, "min_cluster_size") == ref$cluster_count))
        }
        compare(V, ref$covariance, paste(method, "covariance"))
        s <- summary(fit, vcov = vc, ssc = correction, vcov_fix = FALSE)
        compare(s$coeftable[, 2], ref$std_errors, paste(method, "standard errors"))
        compare(s$coeftable[, 3], ref$statistics, paste(method, "t statistics"))
        check(s$coeftable[, 4], ref$p_values, paste(case$id, method, "p values"),
              0, tol$p_value_rel_tolerance)
        bounds <- confint(s, level = case$level)
        compare(bounds[, 1], ref$lower, paste(method, "lower"))
        compare(bounds[, 2], ref$upper, paste(method, "upper"))
    }
}

# Original synthetic inputs in linear.R, repeated here to avoid executing the
# generator or overwriting the files being checked.
linear <- read_suite("linear")
x <- c(-2, -1, 0, 1, 2, 3, 4, 6)
z <- c(1, 1, -1, 0, 2, -2, 1, 0)
y <- c(2, -3, 1, 3, 6, 1, -2, 7)
w <- c(1, 2, 1, 3, 1, 4, 2, 1)
g <- c(1, 1, 1, 2, 2, 2, 3, 3)
fit <- lm(y ~ x + z, weights = w)
stopifnot(identical(vapply(linear$cases, `[[`, "", "method"),
                    c("classical", "hc0", "hc1", "hc2", "hc3", "cr0", "cr1")))
for (ref in linear$cases) {
    V <- switch(ref$method,
        classical = vcov(fit),
        cr0 = sandwich::vcovCL(fit, cluster = g, type = "HC0", cadjust = FALSE),
        cr1 = sandwich::vcovCL(fit, cluster = g, type = "HC1", cadjust = TRUE),
        sandwich::vcovHC(fit, type = toupper(ref$method)))
    label <- paste("linear", ref$method)
    atol <- linear$meta$extra$abs_tolerance
    check(V, ref$covariance, paste(label, "covariance"), atol)
    check(coef(fit), ref$beta, paste(label, "coefficients"), atol)
    check(hatvalues(fit), ref$leverage, paste(label, "leverage"), atol)
    check(cooks.distance(fit), ref$cooks, paste(label, "Cook's distance"), atol)
    df <- if (startsWith(ref$method, "cr")) length(unique(g)) - 1L else df.residual(fit)
    se <- sqrt(diag(V))
    check(coef(fit) - qt(.975, df) * se, ref$lower, paste(label, "lower"), atol)
    check(2 * pt(-abs(coef(fit) / se), df), ref$p_values, paste(label, "p values"), atol)
}
message("Matched nine fixest panel cases and seven weighted inference cases (stats and sandwich).")
