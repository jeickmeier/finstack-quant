# Rscript --vanilla finstack-quant/econ/tests/golden/conditional.R
# Full stacked structural equations and a dense normal conditioning solve.
source_path <- "finstack-quant/econ/tests/golden/conditional.R"
flatten <- function(x) as.numeric(t(x))
set.seed(20001214)
k <- 2L
n <- 60L
released <- matrix(0, n, k)
for (i in 3:n) {
    released[i,] <- c(.01, .02) + c(.39, .24) * released[i-1,] -
        c(.55, .62) * released[i-2,] + c(.12, -.09) * rev(released[i-1,]) +
        rnorm(2, sd=c(.02, .006))
}

# Common-window BIC selection, then refit using all available rows.
estimate <- function(p, trim=p) {
    idx <- (trim+1L):n
    design <- cbind(1, do.call(cbind, lapply(seq_len(p), function(lag) released[idx-lag,])))
    fit <- stats::lm.fit(design, released[idx,])
    sigma <- crossprod(fit$residuals)/length(idx)
    bic <- as.numeric(determinant(sigma, logarithm=TRUE)$modulus) +
        k*ncol(design)*log(length(idx))/length(idx)
    list(bic=bic, coeff=t(fit$coefficients), sigma=sigma, innovations=fit$residuals)
}
p <- which.min(sapply(1:2, function(p) estimate(p, 2)$bic))
stopifnot(p == 2L)
model <- estimate(p)

reference <- function(known) {
    # Quarter n is fully released. Otherwise n+1 and n+2 have joint bridge
    # errors, with activity already observed in the first pending quarter.
    if (known) {
        initial <- as.numeric(released[n,])
        prior <- matrix(0, 2, 2)
        current <- n
    } else {
        initial <- c(-.011, .023, .004, .017)
        B <- rbind(c(0,0,0),c(.002,0,0),c(.004,.012,0),c(.001,-.001,.003))
        prior <- tcrossprod(B)
        current <- n+2L
    }
    end <- current+3L
    first <- min(n+1L, current)
    d <- k * (end-first+1L)
    axis <- function(period) (period-first)*k + seq_len(k)
    system <- diag(d)
    rhs <- c(initial, rep(0, d-length(initial)))
    noise <- matrix(0, d, d)
    noise[seq_along(initial),seq_along(initial)] <- prior
    for (t in (current+1L):end) {
        rows <- axis(t)
        rhs[rows] <- model$coeff[,1L]
        noise[rows,rows] <- model$sigma
        for (lag in seq_len(p)) {
            A <- model$coeff[,1L+(lag-1L)*k+seq_len(k)]
            if (t-lag >= first) {
                system[rows,axis(t-lag)] <- -A
            } else {
                rhs[rows] <- rhs[rows] + drop(A %*% released[t-lag,])
            }
        }
    }
    # Independent dense solve of the whole path, including contemporaneous
    # correlation and both initial-to-future and future-to-future blocks.
    propagation <- solve(system)
    m <- drop(propagation %*% rhs)
    C <- propagation %*% noise %*% t(propagation)
    H <- diag(d)[c(axis(current+1L)[1L],axis(current+2L)[2L]),]
    V <- diag(c(0, .000009))
    target <- c(m[axis(current+1L)[1L]]-.02, .028)
    gain <- C %*% t(H) %*% solve(H %*% C %*% t(H)+V)
    mean_star <- m+drop(gain %*% (target-H %*% m))
    covariance_star <- C-gain %*% H %*% C
    list(known=known, current=current, end=end, first=first, history=flatten(released),
         initial=initial, prior=flatten(prior), p=p,
         beta=flatten(model$coeff), sigma=flatten(model$sigma), innovations=flatten(model$innovations),
         base_mean=m, base_covariance=flatten(C), scenario_mean=mean_star,
         scenario_covariance=flatten(covariance_star))
}
meta <- list(
    suite_id="econ_conditional", description="Quarterly VAR with joint bridge and mixed hard/noisy guidance",
    reference_source=list(name="R stats and base", version=as.character(packageVersion("stats"))),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)), seed=20001214,
               method="lm.fit, common-window BIC, ML residual covariance, dense block solve",
               axes="quarter then driver, activity and rate in decimals, row-major covariance",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta, cases=list(reference(TRUE),reference(FALSE))),
                     sub("[.]R$", ".json", source_path), pretty=TRUE, auto_unbox=TRUE, digits=16, null="null")
