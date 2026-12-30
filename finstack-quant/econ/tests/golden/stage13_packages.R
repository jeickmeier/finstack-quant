# Native R reference routines with externally fixed inputs and targets.
# See shared_r.md for comparison scope and tolerances.
source("finstack-quant/econ/tests/golden/package_checks.R", local = TRUE)

preparation <- function() {
    # Period four is held out. Both forecasts are fixed inputs to the
    # inverse routines, separate from the forward-difference outputs.
    levels <- cbind(c(100, 110, 121), c(4, 8, 16))
    forecast <- cbind(c(100, 110, 121, 133.1), c(4, 8, 16, 32))
    stopifnot(identical(as.numeric(window(ts(forecast[, 1]), end = 3)), levels[, 1]),
              identical(as.numeric(window(ts(forecast[, 2]), end = 3)), levels[, 2]))
    check(diff(levels), cbind(c(10, 11), c(4, 8)), 0)
    check(diff(levels, differences = 2), rbind(c(1, 4)), 0)
    check(diffinv(cbind(c(10, 11, 12.1), c(4, 8, 16)), xi = rbind(c(100, 4))), forecast, 1e-12)
    check(diffinv(cbind(c(1, 1.1), c(4, 8)), differences = 2, xi = levels[1:2, ]), forecast, 1e-12)

    logged <- cbind(c(4.605170185988092, 4.700480365792417, 4.795790545596741),
                    c(1.3862943611198906, 2.079441541679836, 2.772588722239781))
    changes <- cbind(rep(0.09531017980432486, 3), rep(0.6931471805599453, 3))
    check(log(levels), logged, 1e-14)
    check(exp(rbind(logged, c(4.891100725401066, 3.4657359027997265))), forecast, 1e-12)
    check(diff(log(levels)), changes[1:2, ], 1e-14)
    check(diff(log(levels), differences = 2), rbind(c(0, 0)), 1e-14)
    check(exp(diffinv(changes, xi = logged[1, , drop = FALSE])), forecast, 1e-12)
    check(exp(diffinv(matrix(0, 2, 2), differences = 2, xi = logged[1:2, ])), forecast, 1e-12)

    # Code 7 differences gross growth factors. Differences of net and
    # gross factors coincide. A third path exercises nonconstant growth.
    check(exp(diff(log(levels))), cbind(c(1.1, 1.1), c(2, 2)), 1e-14)
    check(diff(cbind(c(1.1, 1.1), c(2, 2), c(1.1, 1.2))), rbind(c(0, 0, 0.1)), 1e-14)
    check(diffinv(c(0, 0), xi = 1.1), c(1.1, 1.1, 1.1), 1e-14)
    check(diffinv(c(0, 0), xi = 2), c(2, 2, 2), 0)
    check(diffinv(c(0.1, 0.1), xi = 1.1), c(1.1, 1.2, 1.3), 1e-14)
    check(cumprod(c(100, 1.1, 1.1, 1.1)), forecast[, 1], 1e-12)
    check(cumprod(c(4, 2, 2, 2)), forecast[, 2], 0)
    check(cumprod(c(100, 1.1, 1.2, 1.3)), c(100, 110, 132, 171.6), 1e-12)

    # Repair the observed-but-missing second period. The absent fourth
    # period stays absent when the calendar is aligned to the lag.
    periods <- c(5, 1, 3, 2)
    a <- approx(periods, c(20, 10, 14, NA), xout = c(1, 2, 3, 5))
    check(a$y, c(10, 12, 14, 20), 0)
    check(mean(a$y), 14, 0)
    check(mean(c(20, 10, 14, NA), na.rm = TRUE), 14.666666666666666, 1e-14)
    check(approx(1:3, c(100, 102, 104), xout = 2)$y, 102, 0)
    stopifnot(identical(match(c(0, 1, 2, 4), a$x), c(NA_integer_, 1L, 2L, NA_integer_)))
}

reports <- function() {
    x <- c(-2, -1, 0, 1, 2)
    y <- c(0, 0, 2, 3, 5)
    fit <- lm(y ~ x)
    check(coef(fit)[c("x", "(Intercept)")], c(1.3, 2), 1e-13)
    check(fitted(fit), c(-0.6, 0.7, 2, 3.3, 4.6), 1e-13)
    check(resid(fit), c(0.6, -0.7, 0, -0.3, 0.4), 1e-13)
    check(predict(fit, data.frame(x = 3)), 5.9, 1e-13)
    check(hatvalues(fit), c(0.6, 0.3, 0.2, 0.3, 0.6), 1e-13)
    check(cooks.distance(fit), c(1.840909090909091, 0.4090909090909091, 0,
                                 0.07513914656771799, 0.8181818181818182), 1e-13)
    check(deviance(fit), 1.1, 1e-13)
    check(logLik(fit), -3.309373334448933, 1e-12)
    check(logLik(lm(y ~ 1)), -10.297027279678524, 1e-12)
    check(AIC(fit), 12.618746668897867, 1e-12)
    check(BIC(fit), 11.447060406200166, 1e-12)
    stopifnot(nobs(fit) == 5L, df.residual(fit) == 3L, fit$rank == 2L)
    check(qt(c(0.95, 0.975, 0.9875), df = 3),
          c(2.353363434801825, 3.182446305283708, 4.176534846104503), 1e-12)
    check(qnorm(c(0.84, 0.95, 0.975)), c(0.994457883209753, 1.644853626951472, 1.959963984540054), 1e-12)

    weights <- c(1, 2, 1, 3, 2)
    weighted <- lm(y ~ x, weights = weights)
    check(coef(weighted), c(1.875, 1.375), 1e-13)
    check(logLik(weighted), -3.227684029882674, 1e-12)
    check(logLik(lm(y ~ 1, weights = weights)), -10.49298431704343, 1e-12)
    check(AIC(weighted), 12.455368059765348, 1e-12)
    check(BIC(weighted), 11.283681797067649, 1e-12)
    check(summary(weighted)$r.squared, 0.9453125, 1e-13)
    binary <- glm(c(0, 1, 1, 1) ~ 1, family = binomial(), control = glm.control(epsilon = 1e-14))
    stopifnot(binary$converged)
    check(coef(binary), 1.0986122886681098, 1e-11)
    check(summary(binary)$coefficients[1, 2], 1.1547005383792515, 1e-10)
    check(logLik(binary), -2.249340578475233, 1e-12)

    # The VAR sample is the original two-equation example in schema/series.rs.
    output <- c(4, 6, 5, 3, 7, 5, 1, 8, 3, 9, 5, 6)
    prices <- c(1, 3, 2, 0, 3, 4, 2, 2, 1, 4, 0, 2)
    system <- embed(cbind(output, prices), 3)
    model <- lm(system[, 1:2] ~ system[, 3:6])
    check(coef(model),
          rbind(c(12.215888739646307, 5.689178979180663),
                c(-0.6401080143272895, -0.3910888179986569),
                c(-0.7578809417207677, -0.20815564137004763),
                c(0.007278374748152599, 0.19953408327736774),
                c(-0.969498544884712, -1.016370047011419)), 1e-12)
    check(summary(model)[[1]]$coefficients[, 2],
          c(3.7264663529398376, 0.39989616859321997, 0.5781907241169251,
            0.38019152395705047, 0.7249508965482515), 1e-12)
    check(summary(model)[[2]]$coefficients[, 2],
          c(1.9559183970358462, 0.2098943607631321, 0.3034762069979783,
            0.19955194161837514, 0.3805065338608863), 1e-12)
}

matrices <- function() {
    regular <- diag(c(4, 1))
    check(svd(regular)$d, c(4, 1), 1e-13)
    check(kappa(regular, exact = TRUE), 4, 1e-13)
    check(solve(regular, c(8, 3)), c(2, 3), 1e-13)
    check(solve(regular), diag(c(0.25, 1)), 1e-13)
    check(chol(regular), diag(c(2, 1)), 1e-13)

    coupled <- rbind(c(4, 2), c(2, 2))
    check(svd(coupled)$d, c(5.23606797749979, 0.7639320225002103), 1e-13)
    check(kappa(coupled, exact = TRUE), 6.854101966249685, 1e-13)
    check(solve(coupled, c(10, 6)), c(2, 1), 1e-13)
    check(solve(coupled), rbind(c(0.5, -0.5), c(-0.5, 1)), 1e-13)
    check(chol(coupled), rbind(c(2, 1), c(0, 1)), 1e-13)

    singular <- rbind(c(1, 2), c(2, 4))
    check(svd(singular)$d, c(5, 0), 1e-13)
    check(MASS::ginv(singular), rbind(c(0.04, 0.08), c(0.08, 0.16)), 1e-13)
    stopifnot(inherits(try(solve(singular, c(1, 2)), silent = TRUE), "try-error"))
    # LAPACK reports a rank warning on this intentional semidefinite input.
    pivot <- chol(singular, pivot = TRUE)
    stopifnot(attr(pivot, "rank") == 1L, identical(attr(pivot, "pivot"), c(2L, 1L)))
    check(pivot, rbind(c(2, 1), c(0, 0)), 1e-13)
    regularized <- rbind(c(2, 2), c(2, 5))
    check(solve(regularized), rbind(c(0.8333333333333334, -0.3333333333333333),
                                    c(-0.3333333333333333, 0.3333333333333333)), 1e-13)
    check(chol(regularized), rbind(c(1.4142135623730951, 1.4142135623730951),
                                   c(0, 1.7320508075688772)), 1e-13)
    rectangular <- rbind(c(1, 0, 0), c(0, 2, 0))
    check(kappa(rectangular, exact = TRUE), 2, 1e-13)
    check(MASS::ginv(rectangular), rbind(c(1, 0), c(0, 0.5), c(0, 0)), 1e-13)
}

numerics <- function() {
    # PORT independently estimates the bounded regression.
    design <- data.frame(x1 = c(1, 0, 1, 0), x2 = c(0, 1, 0, 1), y = c(2, -1, 4, 1))
    fit <- nls(y ~ beta * x1 + alpha * x2, design, start = c(beta = 0, alpha = 0.25),
               algorithm = "port", lower = c(-1, -Inf), upper = c(1, Inf))
    stopifnot(fit$convInfo$isConv)
    check(coef(fit), c(1, 0), 1e-10)
    check(resid(fit), c(1, -1, 3, 1), 1e-10)
    check(deviance(fit), 12, 1e-10)
    # A Gaussian log likelihood has its unconstrained maximum at -2.
    optimum <- optim(1, dnorm, mean = -2, log = TRUE, method = "L-BFGS-B",
                     lower = 0, control = list(fnscale = -1))
    stopifnot(optimum$convergence == 0L)
    check(optimum$par, 0, 1e-12)
    check(qlogis(0.75), 1.0986122886681098, 1e-14)
    check(plogis(1.0986122886681098), 0.75, 1e-14)
    # Right-tail probability for the binary64 coordinate 0.999999 on [-1, 1].
    check(qlogis(5.000000000143778e-7, lower.tail = FALSE), 14.508657238495339, 1e-13)
    check(plogis(14.508657238495339, lower.tail = FALSE), 5.000000000143778e-7, 1e-19)
    check(dlogis(7.2543286192476695, scale = 0.5), 9.999995000287556e-7, 1e-19)
    check(dlogis(c(0, 0.5493061443340549), scale = 0.5), c(0.5, 0.375), 1e-14)
    check(dlogis(c(0, 0.5493061443340549), scale = 0.5, log = TRUE),
          c(-0.6931471805599453, -0.9808292530117262), 1e-14)
    check(log(c(0.3, 0.5)), c(-1.203972804325936, -0.6931471805599453), 1e-14)
    check(exp(c(-1.203972804325936, -0.6931471805599453)), c(0.3, 0.5), 1e-14)
    check(pnorm(8, lower.tail = FALSE), 6.220960574271784e-16, 1e-28)
    check(integrate(.Primitive("^"), 0, 1, e2 = 6)$value, 0.14285714285714285, 1e-14)
    check(integrate(function(x) x^4 * dnorm(x, sd = 2), -Inf, Inf, rel.tol = 1e-12)$value,
          48, 1e-10)
    check(integrate(function(x) x * dlnorm(x), 0, Inf, rel.tol = 1e-12)$value,
          1.6487212707001282, 1e-11)
}

generators <- function() {
    # Fixed innovations make the generator comparison independent of the RNG.
    # The three columns are the constant, predictor and additive innovation.
    check(tcrossprod(rbind(c(1, 2, 0), c(1, -2, 1)), rbind(c(1, 0.5, 1))), cbind(c(2, 1)), 0)
    path <- arima.sim(model = list(ar = 0.5, ma = 0.25, order = c(1, 1, 1)),
                      n = 4, innov = c(1, 0, -1, 0), n.start = 2, start.innov = c(0, 0))
    check(path, c(0, 1, 1.75, 1.125, 0.5625), 1e-14)
    check(plogis(c(0, 0)), c(0.5, 0.5), 1e-14)
    check(dlogis(c(0, 0)), c(0.25, 0.25), 1e-14)
    # Stationary mean and unique second moments of the two-equation VAR.
    check(solve(rbind(c(0.5, -0.25), c(0, 0.75)), c(0.1, 0.2)),
          c(0.3333333333333333, 0.26666666666666666), 1e-13)
    check(solve(rbind(c(0.75, -0.25, -0.0625), c(0, 0.875, -0.0625), c(0, 0, 0.9375)),
                c(1, 0.5, 1.25)), c(1.6666666666666667, 0.6666666666666666, 1.3333333333333333), 1e-13)
}

critical <- function() {
    # Published KPSS right-tail grid. Include both censoring boundaries.
    tail <- c(0.10, 0.05, 0.025, 0.01)
    check(approx(c(0.347, 0.463, 0.574, 0.739), tail, xout = c(0, 0.405, 1), rule = 2)$y,
          c(0.10, 0.075, 0.01), 1e-14)
    check(approx(c(0.119, 0.146, 0.176, 0.216), tail, xout = c(0, 0.161, 1), rule = 2)$y,
          c(0.10, 0.0375, 0.01), 1e-14)
    # MacKinnon (2010) Table 2, intercept and one series. Predeclared
    # basis at 100 effective observations in ascending inverse powers.
    table <- rbind(c(-3.43035, -6.5393, -16.786, -79.433),
                   c(-2.86154, -2.8903, -4.234, -40.040),
                   c(-2.56677, -1.5384, -2.809, 0))
    check(tcrossprod(table, rbind(c(1, 0.01, 0.0001, 0.000001))),
          cbind(c(-3.497501033, -2.89090644, -2.5824349)), 1e-13)
}

for (study in c("preparation", "reports", "matrices", "numerics", "generators", "critical")) {
    get(study)()
    message(study, " passed")
}
message("Stage 13 reference studies passed with ", R.version.string, ", stats ",
        packageVersion("stats"), " and MASS ", packageVersion("MASS"))
