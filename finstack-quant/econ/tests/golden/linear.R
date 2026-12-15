# Run from the Quant workspace root. Reference is independent of the Rust SVD.
x <- c(-2, -1, 0, 1, 2, 3, 4, 6)
z <- c(1, 1, -1, 0, 2, -2, 1, 0)
y <- c(2, -3, 1, 3, 6, 1, -2, 7)
w <- c(1, 2, 1, 3, 1, 4, 2, 1)
g <- c(1, 1, 1, 2, 2, 2, 3, 3)
fit <- lm(y ~ x + z, weights = w)
X <- model.matrix(fit)
# Derive the response derivative by refitting each basis vector with QR.
B <- apply(diag(length(y)), 2, function(e) lm.wfit(X, e, w)$coefficients)
A <- B %*% diag(residuals(fit))
n <- length(y)
G <- length(unique(g))
df <- df.residual(fit)
V <- list(classical = vcov(fit), hc0 = tcrossprod(A),
          hc1 = tcrossprod(A) * n/df,
          hc2 = A %*% diag(1/(1-hatvalues(fit))) %*% t(A),
          hc3 = A %*% diag(1/(1-hatvalues(fit))^2) %*% t(A),
          cr0 = crossprod(rowsum(t(A), g)))
V$cr1 <- V$cr0 * G/(G-1) * (n-1)/df
cases <- lapply(names(V), function(id) {
    cov <- V[[id]]
    clustered <- startsWith(id, "cr")
    nu <- if (clustered) G-1 else df
    se <- sqrt(diag(cov))
    b <- coef(fit)
    list(method=id, covariance=unname(cov), beta=unname(b),
         lower=unname(b-qt(.975,nu)*se),
         p_values=unname(2*pt(-abs(b/se),nu)),
         leverage=unname(hatvalues(fit)), cooks=unname(cooks.distance(fit)))
})
source_path <- "finstack-quant/econ/tests/golden/linear.R"
meta <- list(suite_id="econ_wls", description="Weighted covariance and diagnostics by QR",
             reference_source=list(name="R stats",version=as.character(getRversion())),
             generated=list(at="2026-12-13",by="linear.R",
                            command=paste("Rscript --vanilla",source_path)),
             status="provisional",schema_version=1L,
             extra=list(source_md5=unname(tools::md5sum(source_path)),abs_tolerance=1e-11))
jsonlite::write_json(list(meta=meta,cases=cases),
                     "finstack-quant/econ/tests/golden/linear.json",
                     auto_unbox=TRUE,pretty=TRUE,digits=16)
