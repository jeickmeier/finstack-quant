# From workspace root with R packages sandwich and jsonlite available:
# Rscript --vanilla finstack-quant/econ/tests/golden/two_way.R
source_path <- "finstack-quant/econ/tests/golden/two_way.R"

# Four borrowers and three dates with two repeated observations in every cell.
weighted <- expand.grid(copy=1:2, period=c(1,11,512), entity=c(-7,5,100,24))
# An unbalanced panel with nonconsecutive dates, one observation per cell.
panel <- expand.grid(entity=1:5, period=c(10,20,40,80))[-c(4,9,15), ]

reference <- function(d, effects) {
    i <- seq_len(nrow(d))-1
    d$x <- (7*i) %% 11 - 5
    d$y <- 3 + 1.3*d$x + 2*as.numeric(factor(d$entity)) + as.numeric(factor(d$period)) +
        (3*i + (if (effects == "none") 1 else 5)*i^2) %% 13 - 6
    d$w <- 1 + i %% 4
    fit <- switch(effects,
        none=lm(y ~ x, data=d, weights=w),
        entity=lm(y ~ x + factor(entity), data=d),
        both=lm(y ~ x + factor(entity) + factor(period), data=d))
    terms <- if (effects == "none") c("(Intercept)", "x") else "x"
    beta <- coef(fit)[terms]
    df <- min(length(unique(d$entity)), length(unique(d$period))) - 1
    inference <- lapply(c(FALSE, TRUE), function(adj) {
        v <- sandwich::vcovCL(fit, cluster=d[c("entity", "period")],
             type=if (adj) "HC1" else "HC0", cadjust=adj, multi0=FALSE, fix=FALSE)
        cov <- v[terms, terms, drop=FALSE]
        stopifnot(all(eigen(cov, symmetric=TRUE, only.values=TRUE)$values > 0))
        list(method=if (adj) "cr1_two_way" else "cr0_two_way",
             covariance=unname(cov), p_values=I(unname(2*pt(-abs(beta/sqrt(diag(cov))),df))))
    })
    list(effects=effects, entities=d$entity, periods=d$period, x=d$x, y=d$y,
         weights=if (effects == "none") d$w else NULL, rank=fit$rank,
         coefficients=I(unname(beta)), reference_df=df, inference=inference)
}
cases <- list(reference(weighted,"none"),reference(panel,"entity"),reference(panel,"both"))
meta <- list(
    suite_id="econ_two_way", description="Two-way cluster covariance for weighted and absorbed regressions",
    reference_source=list(name="R sandwich::vcovCL", version=as.character(packageVersion("sandwich"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               options="HC0 without cadjust, HC1 with cadjust, multi0=FALSE, fix=FALSE",
               panel="Explicit dummy columns and the slope covariance block",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta,cases=cases), sub("[.]R$", ".json", source_path),
                     auto_unbox=TRUE,pretty=TRUE,digits=16,null="null")
