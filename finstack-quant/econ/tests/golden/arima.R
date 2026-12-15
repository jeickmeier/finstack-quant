# Run from the repository root with Rscript --vanilla. All estimates come
# from the bundled stats package. jsonlite is only the fixture writer.
source_path <- "finstack-quant/econ/tests/golden/arima.R"
# Exact binary recurrence. A QR fit leaves only roundoff, which should
# never become a finite likelihood or one entry in a BIC grid.
exact <- 200 - 100 * 0.5^(0:6)
ar1 <- stats::lm.fit(cbind(1, head(exact, -1)), tail(exact, -1))
stopifnot(all(tail(exact, -1) == 100 + .5 * head(exact, -1)),
          max(abs(ar1$residuals)) <= 1e-12)

shock <- c(2,1,0,-1,-2,1,-2,0,1,3,-2,-1,0,2,-1,1,-2,0,1,-1,1,3,-2,0,2,-1,-2,2,0,1,-2,2)
x <- round(as.numeric(filter(shock + .4 * c(0, head(shock, -1)), .5,
                             method="recursive")), 1)

# Every nonlinear case has two estimated coefficients. For the MA(1)
# constant and mean coincide. The two ARMA cases omit the constant.
control <- list(reltol=1e-14, ndeps=c(1e-6, 1e-6))
css <- function(y, p, d, intercept) {
    fit <- stats::arima(y, order=c(p,d,1L), n.cond=p, include.mean=intercept,
                        method="CSS", transform.pars=FALSE, optim.method="BFGS",
                        optim.control=control)
    stopifnot(fit$code == 0, fit$n.cond == p+d)
    pred <- stats::predict(fit, n.ahead=3L, se.fit=TRUE)
    innovations <- tail(as.numeric(residuals(fit)), length(y)-fit$n.cond)
    stopifnot(isTRUE(all.equal(mean(innovations^2), fit$sigma2)))
    # R puts the MA constant last. Econ puts the equation intercept first.
    beta <- if (intercept) rev(coef(fit)) else coef(fit)
    list(y=y, spec=list(p=p,d=d,q=1L,intercept=intercept,select_p=FALSE,horizon=3L),
         p=p, coefficients=unname(beta), innovations=innovations, variance=fit$sigma2,
         forecasts=as.numeric(pred$pred), forecast_variance=as.numeric(pred$se)^2,
         bic_by_order=numeric())
}

# Score every model on exactly the same rows with QR least squares.
# The BIC parameter count includes the innovation variance.
grid <- embed(x, 4L)
fits <- lapply(0:3, function(p) {
    design <- cbind(1, grid[, 1L + seq_len(p), drop=FALSE])
    stats::lm.fit(design, grid[,1])
})
bic <- vapply(fits, function(fit) {
    n <- nrow(grid)
    n * (1 + log(2*pi*mean(fit$residuals^2))) + (fit$rank+1)*log(n)
}, numeric(1))
stopifnot(which.min(bic) == 1L)
winner <- fits[[1]]
variance <- mean(winner$residuals^2)
selection <- list(y=x, spec=list(p=3L,d=0L,q=0L,intercept=TRUE,select_p=TRUE,horizon=3L),
                  p=0L, coefficients=as.list(unname(winner$coefficients)),
                  innovations=winner$residuals, variance=variance,
                  forecasts=rep(unname(winner$coefficients),3),
                  forecast_variance=rep(variance,3), bic_by_order=bic)
cases <- list(css(x,1L,0L,FALSE), css(x,0L,0L,TRUE),
              css(c(12,12+cumsum(x)),1L,1L,FALSE), selection)
meta <- list(
    suite_id="econ_arima", description="Conditional MA, ARMA, integrated ARMA and AR lag selection",
    reference_source=list(name="R stats", version=as.character(packageVersion("stats"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               css=list(method="CSS", n_cond="p before differencing adjustment",
                        transform_pars=FALSE, optimizer="BFGS", control=control),
               ar="lm.fit with intercept on rows 4 to 32",
               tolerance="Absolute plus relative 1e-6 for CSS, 1e-9 for its variance, 1e-12 for QR"))
jsonlite::write_json(list(meta=meta, cases=cases), sub("[.]R$", ".json", source_path),
                     auto_unbox=TRUE, pretty=TRUE, digits=16)
