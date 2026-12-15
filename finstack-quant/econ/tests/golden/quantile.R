# Run Rscript --vanilla finstack-quant/econ/tests/golden/quantile.R
# with quantreg 6.1 and jsonlite in an isolated R_LIBS_USER.
source_path <- "finstack-quant/econ/tests/golden/quantile.R"
stopifnot(packageVersion("quantreg") == "6.1")
train <- data.frame(x=c(-3.2,-2.9,-1.7,-1.5,-.8,.2,.5,.9,1.4,1.7,2.6,3.1,3.7),
                    z=c(-.1,-1.2,1.7,.9,-2.3,1.8,1.5,1.4,-.7,-1.9,.3,-.6,.9),
                    y=c(-4.8,-2.1,-.9,-.8,2.4,1.3,1.7,4.8,3.7,1.9,5.6,4.6,7.9))
holdout <- data.frame(x=c(-3.3,1.2,4.8), z=c(1.8,-.5,2.2))
probs <- c(.1,.5,.9)
options(warn=2)
flatten <- function(rows) as.numeric(t(as.matrix(rows)))
reference <- function(intercept) {
    form <- if (intercept) y ~ x + z else y ~ 0 + x + z
    X <- model.matrix(form, train)
    newX <- model.matrix(delete.response(terms(form)), holdout)
    fit <- quantreg::rq(form, data=train, tau=probs, method="br")
    beta <- unname(coef(fit))
    residual <- train$y - X %*% beta
    # Certify a unique optimum by finding exactly k independent zero residual
    # rows with dual scores strictly inside the box at each quantile.
    for (j in seq_along(probs)) {
        r <- residual[,j]
        free <- abs(r) < 1e-10
        known <- probs[j] - (r[!free] < 0)
        stopifnot(sum(free)==ncol(X))
        scores <- solve(t(X[free,]), -crossprod(X[!free,], known))
        stopifnot(all(scores > probs[j]-1+1e-5 & scores < probs[j]-1e-5))
    }
    list(spec=list(names=c("x","z"), intercept=intercept, quantiles=probs),
         x=flatten(train[c("x","z")]), y=train$y, holdout=flatten(holdout),
         coefficients=t(beta), fitted=t(X %*% beta),
         objectives=unname(fit$rho), predictions=t(newX %*% beta))
}

cases <- list(reference(TRUE),reference(FALSE))
meta <- list(
    suite_id="econ_quantile", description="Unique conditional quantiles with and without a constant",
    reference_source=list(name="R quantreg",version=as.character(packageVersion("quantreg"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla",source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               method="rq, Barrodale-Roberts, summed check loss",
               matrix_order="predictors row-major, x then z, no explicit constant. Results by quantile",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta,cases=cases), sub("[.]R$", ".json", source_path),
                     pretty=TRUE, auto_unbox=TRUE, digits=16, null="null")
