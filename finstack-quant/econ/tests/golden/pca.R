# From the workspace root: Rscript --vanilla finstack-quant/econ/tests/golden/pca.R
# Original synthetic training rows with distinct nonzero eigenvalues.
source_path <- "finstack-quant/econ/tests/golden/pca.R"
train <- cbind(a=c(-4,0,2,1,-1,3,5,1), b=c(95,110,97,104,105,108,112,97),
               c=c(0.4,1.2,0.1,1.0,-0.6,0.2,-1.1,0.5))
joint <- rbind(c(2,109,1.2), c(-3,92,-0.2))
colnames(joint) <- colnames(train)
flatten <- function(matrix) as.numeric(t(matrix))

reference <- function(x, holdout, standardize, k) {
    fit <- stats::prcomp(x, center=TRUE, scale.=standardize)
    scales <- if (standardize) unname(fit$scale) else rep(1, ncol(x))
    idx <- seq_len(k)
    loadings <- fit$rotation[,idx,drop=FALSE]
    signs <- apply(loadings, 2, function(axis) sign(axis[which.max(abs(axis))]))
    loadings <- sweep(loadings, 2, signs, "*")
    training <- sweep(fit$x[,idx,drop=FALSE], 2, signs, "*")
    projection <- sweep(predict(fit, holdout)[,idx,drop=FALSE], 2, signs, "*")
    reconstruct <- function(scores) {
        shifted <- sweep(scores %*% t(loadings), 2, scales, "*")
        sweep(shifted, 2, fit$center, "+")
    }
    eigenvalues <- fit$sdev^2
    list(spec=list(names=unname(colnames(x)), standardize=standardize, components=k),
         x=flatten(x), holdout=flatten(holdout), means=unname(fit$center),
         scales=scales, loadings=flatten(loadings), scores=flatten(training),
         projection=flatten(projection), reconstruction=flatten(reconstruct(projection)),
         residuals=flatten(x-reconstruct(training)),
         eigenvalues=eigenvalues[idx], shares=eigenvalues[idx]/sum(eigenvalues))
}

wide <- t(train)
colnames(wide) <- paste0("v", seq_len(ncol(wide)))
cases <- list(reference(train, joint, FALSE, 2L), reference(train, joint, TRUE, 2L),
              reference(train, joint, TRUE, 3L),
              reference(wide, wide[1:2,]+0.3, FALSE, 2L))
meta <- list(
    suite_id="econ_pca", description="Static PCA decomposition and frozen held-out projection",
    reference_source=list(name="R stats", version=as.character(packageVersion("stats"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               method="prcomp, center=TRUE, sample scaling if requested, largest loading positive",
               matrix_order="row-major, observations or series first, retained components second",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta, cases=cases), sub("[.]R$", ".json", source_path),
                     pretty=TRUE, auto_unbox=TRUE, digits=16, null="null")
