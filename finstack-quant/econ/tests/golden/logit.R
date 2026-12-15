# From the workspace root: Rscript --vanilla finstack-quant/econ/tests/golden/logit.R
# The design and the three holdout profiles are synthetic, in original units.
source_path <- "finstack-quant/econ/tests/golden/logit.R"
train <- data.frame(x=c(-3,-2,-2,-1,0,0,1,1,2,2,3,4),
                    z=c(1,-1,2,0,-2,1,0,3,-2,1,1,0),
                    y=c(0,1,0,0,1,0,0,1,1,0,1,1))
holdout <- data.frame(x=c(-1.5,.75,3.25), z=c(2,-.5,1.5))
flatten <- function(rows) as.numeric(t(as.matrix(rows)))

reference <- function(intercept, ridge) {
    formula <- if (intercept) y ~ x + z else y ~ 0 + x + z
    X <- model.matrix(formula, train)
    if (ridge == 0) {
        fit <- stats::glm(formula, data=train, family=binomial(link="logit"),
                          control=glm.control(epsilon=1e-14, maxit=100L))
        stopifnot(fit$converged, fit$rank == ncol(X))
        beta <- unname(coef(fit))
        se <- unname(sqrt(diag(vcov(fit))))
        p <- unname(fitted(fit))
        prediction <- unname(predict(fit, holdout, type="response"))
        ll <- as.numeric(logLik(fit))
    } else {
        # Optimize the summed binary loss. Exclude the constant from the penalty.
        w <- ifelse(colnames(X) == "(Intercept)", 0, ridge)
        loss <- function(beta) {
            p <- plogis(drop(X %*% beta))
            value <- -sum(dbinom(train$y, 1, p, log=TRUE)) + sum(w * beta^2)/2
            attr(value, "gradient") <- drop(crossprod(X, p - train$y)) + w * beta
            attr(value, "hessian") <- crossprod(X, X * (p * (1-p))) + diag(w)
            value
        }
        fit <- stats::nlm(loss, rep(0, ncol(X)), gradtol=1e-12, steptol=1e-13)
        stopifnot(fit$code == 1L, max(abs(fit$gradient)) < 1e-11)
        beta <- fit$estimate
        se <- NULL
        p <- as.numeric(plogis(X %*% beta))
        newX <- model.matrix(delete.response(terms(formula)), holdout)
        prediction <- as.numeric(plogis(newX %*% beta))
        ll <- sum(dbinom(train$y, 1, p, log=TRUE))
    }
    list(spec=list(names=c("x", "z"), intercept=intercept, ridge=ridge),
         x=flatten(train[c("x", "z")]), y=train$y, holdout=flatten(holdout),
         coefficients=beta, std_errors=se, probabilities=p, prediction=prediction,
         log_likelihood=ll)
}

cases <- list(reference(TRUE, 0), reference(FALSE, 0),
              reference(TRUE, 1.75), reference(FALSE, 1.75))
meta <- list(
    suite_id="econ_logit", description="Binary response fits and held-out probabilities",
    reference_source=list(name="R stats", version=as.character(packageVersion("stats"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               mle="glm, binomial logit, dispersion one, epsilon 1e-14",
               ridge="nlm, summed loss, penalty on raw slopes only, gradtol 1e-12",
               matrix_order="row-major, x then z, no explicit constant",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta, cases=cases), sub("[.]R$", ".json", source_path),
                     pretty=TRUE, auto_unbox=TRUE, digits=16, null="null")
