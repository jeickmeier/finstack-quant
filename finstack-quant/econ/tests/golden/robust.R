# Run from the workspace root with Rscript --vanilla finstack-quant/econ/tests/golden/robust.R
source_path <- "finstack-quant/econ/tests/golden/robust.R"
train <- data.frame(x=c(-3,-2,-2,-1,0,0,1,1,2,2,3,4,5),
                    z=c(1,-1,2,0,-2,1,0,3,-2,1,1,0,-1),
                    noise=c(-.2,.3,.1,-.05,-.5,4,.1,.02,-.25,.05,-.3,.15,.1))
train$y <- with(train, 1.1 + .95*x - .35*z + noise)
holdout <- data.frame(x=c(-2.5,1,3.25), z=c(-1,.75,2))
flatten <- function(rows) as.numeric(t(as.matrix(rows)))

reference <- function(intercept, tuning) {
    formula <- if (intercept) y ~ x + z else y ~ 0 + x + z
    # MASS divides the median absolute residual by 0.6745. Match the raw
    # Huber clipping point used with an unrounded Gaussian quartile.
    k <- tuning * (0.6745 / qnorm(.75))
    fit <- MASS::rlm(formula, data=train, method="M", init="ls",
                     scale.est="MAD", psi=MASS::psi.huber, k=k,
                     maxit=200, acc=1e-13, test.vec="resid")
    residuals <- unname(resid(fit))
    scale <- median(abs(residuals)) / qnorm(.75)
    weights <- MASS::psi.huber(residuals / scale, k=tuning)
    stopifnot(fit$converged, abs(fit$s * k - scale * tuning) < 1e-10,
              max(abs(fit$w - weights)) < 1e-10, min(weights) < .5)
    list(spec=list(names=c("x", "z"), intercept=intercept, tuning=tuning,
                   tolerance=1e-12, max_iterations=200),
         x=flatten(train[c("x", "z")]), y=train$y, holdout=flatten(holdout),
         coefficients=unname(coef(fit)), residuals=residuals,
         fitted=unname(fitted(fit)), weights=weights, scale=scale,
         prediction=unname(predict(fit, newdata=holdout)))
}

cases <- list(reference(TRUE, 1.345), reference(FALSE, 1.15))
meta <- list(
    suite_id="econ_robust", description="Huber regression with response outliers",
    reference_source=list(name="R MASS", version=as.character(packageVersion("MASS"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               method="MASS::rlm, OLS start, Huber k=tuning*0.6745/qnorm(.75), MAD scale",
               matrix_order="row-major, x then z, no explicit constant",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta, cases=cases), sub("[.]R$", ".json", source_path),
                     pretty=TRUE, auto_unbox=TRUE, digits=16, null="null")
