# Run from the workspace root. See stage9_packages.md for controls and conventions.
golden <- "finstack-quant/econ/tests/golden"
source(file.path(golden, "package_checks.R"))

bubbles <- function() {
    x <- jsonlite::read_json(file.path(golden, "bubbles.json"))$cases[[1]]
    # Keep the full-precision criterion while exposing every failed series.
    compare <- function(label, actual, expected) {
        tryCatch({
            check(actual, expected, 2e-10)
            NULL
        }, error = function(e) paste(label, conditionMessage(e)))
    }
    failures <- character()
    for (lag in 0:1) {
        target <- if (lag == 0) x$host_scan else x$augmented
        fit <- exuber::radf(unlist(x$host_y), minw = 6L, lag = lag)
        label <- paste("lag", lag)
        failures <- c(failures,
                      compare(paste(label, "BADF"), fit$badf[, 1], unlist(target$adf)),
                      compare(paste(label, "BSADF"), fit$bsadf[, 1], unlist(target$bsadf)),
                      compare(paste(label, "SADF"), fit$sadf, target$sadf),
                      compare(paste(label, "GSADF"), fit$gsadf, target$gsadf))
    }
    dax <- exuber::radf(unlist(x$dax), minw = 38L, lag = 1L)
    failures <- c(failures, compare("DAX SADF", dax$sadf, x$dax_sadf),
                  compare("DAX GSADF", dax$gsadf, x$dax_gsadf))
    if (length(failures)) stop(paste(failures, collapse = "; "))
}

johansen <- function() {
    y <- cbind(y = c(1,3,2,2,5,7,6,8,6,5,7,9), x = c(3,2,4,2,3,6,7,7,6,4,5,8))
    # ca.jo reports rank zero last. The second statistic is rank zero for k = 2.
    for (test in c("trace", "eigen")) {
        actual <- vapply(c("const", "none", "trend"), function(d) {
            ca.jo(y, type = test, ecdet = d, K = 2L, spec = "transitory")@teststat[2]
        }, numeric(1))
        target <- if (test == "trace") {
            c(10.84377559638349, 8.684592415465824, 12.890137079675125)
        } else {
            c(7.983870559046547, 7.97568481088275, 7.977649790317559)
        }
        check(actual, target, 2e-10)
    }
}

bounds <- function() {
    d <- data.frame(y = c(1,2,5,2,3,6,7,7,11,10), x = c(1,4,2,3,7,6,5,10,9,8))
    f <- c(28.28631986706812, 15.78990997594769, 16.56451835955959,
           10.249445538205276, 15.33862798761374)
    t <- c(-6.052759455712584, NA, -5.538284193424913, NA, -1.557438673808545)
    for (i in 1:5) {
        form <- if (i == 1) y ~ x - 1 else if (i <= 3) y ~ x else y ~ x + trend(y)
        fit <- ARDL::ardl(form, data = d, order = c(1, 1))
        ft <- ARDL::bounds_f_test(fit, case = i, alpha = .05, pvalue = FALSE)
        check(ft$statistic, f[i], 1e-10)
        if (!is.na(t[i])) {
            tt <- ARDL::bounds_t_test(fit, case = i, alpha = .05, pvalue = FALSE)
            check(tt$statistic, t[i], 1e-10)
        }
    }
}

var_models <- function() {
    cases <- jsonlite::read_json(file.path(golden, "var.json"))$cases
    stopifnot(length(cases) == 2L)
    for (case in cases) {
        target <- case$fit
        spec <- target$spec
        k <- length(spec$names)
        rows <- function(x) matrix(unlist(x), ncol = k, byrow = TRUE)
        y <- rows(case$x)
        colnames(y) <- unlist(spec$names)
        type <- if (spec$intercept) "const" else "none"
        fit <- VAR(y, p = spec$lags, type = type)
        compare <- function(actual, expected) check(actual, expected, 2e-12, 2e-12)
        # vars places its constant last. Quant stores it first.
        coefficients <- matrix(unlist(target$coefficients), nrow = k, byrow = TRUE)
        if (spec$intercept) coefficients <- cbind(coefficients[, -1], coefficients[, 1])
        compare(Bcoef(fit), coefficients)
        compare(residuals(fit), rows(target$innovations))
        compare(fitted(fit), rows(target$fitted))
        compare(roots(fit)[1], target$spectral_radius)
        horizon <- spec$horizon
        forecasts <- predict(fit, n.ahead = horizon)$fcst
        shares <- fevd(fit, n.ahead = horizon)
        reference <- array(unlist(target$fevd), c(k, k, horizon))
        for (i in seq_len(k)) {
            compare(forecasts[[i]][, "fcst"], rows(target$forecasts)[, i])
            compare(shares[[i]], t(reference[, i, ]))
        }
        order <- VARselect(y, lag.max = spec$lags, type = type)$selection
        check(order[1:3], unlist(case$selection[c("aic", "hq", "bic")]), 0)
    }
}

panel <- function() {
    x <- jsonlite::read_json("finstack-quant/econ/tests/data/panel_var.json", simplifyVector = TRUE)
    d <- data.frame(id = x$entities, period = x$periods, a = x$values[, 1], b = x$values[, 2])
    fit <- pvargmm(
        dependent_vars = c("a", "b"), lags = 1L, transformation = "fd",
        data = d, panel_identifier = c("id", "period"), steps = "onestep",
        system_instruments = FALSE, collapse = TRUE, progressbar = FALSE,
        min_instr_dependent_vars = 2L, max_instr_dependent_vars = 3L
    )
    check(coef(fit), rbind(c(-0.1129124988992603, 0.1827586375933177),
                           c(-0.19936335492214721, -0.05913183457083036)), 2e-9)
}

shocks <- function() {
    y <- cbind(y = c(1,2,3,0,1,-2,-1,2,0,-1,4,-2,0,1,3,-3),
               x = c(3,1,2,-2,-1,3,0,4,1,-2,2,1,-1,3,-1,2))
    fit <- vars::VAR(y, p = 1L, type = "const")
    impact <- svars::id.chol(fit)
    check(impact$B, rbind(c(2.10987400794887936, 0),
                          c(0.24237856594812524, 1.8783452600547057)), 1e-11)

    # Zero rows separate the signed pairs so the VAR has zero lag coefficients.
    # Row 10 begins regime two. Lambda's labels are only identified up to permutation.
    z <- cbind(x = c(0,-1,0,-1,0,1,0,1,0,-2,0,-2,0,2,0,2,0),
               y = c(0,-2,0,2,0,-2,0,2,0,-1,0,1,0,-1,0,1,0))
    shifts <- svars::id.cv(vars::VAR(z, p = 1L, type = "const"), SB = 10L, crit = 1e-10)
    lambda <- shifts$Lambda
    stopifnot(identical(dim(lambda), c(2L, 2L)), all(is.finite(lambda)))
    error <- min(max(abs(lambda - rbind(c(4, 0), c(0, .25)))),
                 max(abs(lambda - rbind(c(.25, 0), c(0, 4)))))
    if (error > 1e-6) {
        stop(sprintf("id.cv after %d iterations: Lambda diagonal (%.17g, %.17g), expected (4, 0.25) up to permutation, max error %.9g exceeds 1e-6",
                     shifts$iteration, lambda[1, 1], lambda[2, 2], error))
    }
}

if (sys.nframe() == 0L) {
    studies <- list(urca = johansen, vars = var_models, exuber = bubbles,
                    ARDL = bounds, panelvar = panel, svars = shocks)
    main(studies, commandArgs(TRUE))
}
