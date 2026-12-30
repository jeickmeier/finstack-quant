# Offline controls only, prepared with R 4.6.1 and jsonlite.
# Fit each window independently, explicitly including an intercept.
scan_adf <- function(y, minw, lag = 0) {
    dy <- diff(y)
    ends <- (minw + lag + 1):length(y)
    windows <- vapply(ends, function(last) {
        tvalues <- vapply(seq_len(last - minw - lag), function(first) {
            i <- (first + lag):(last - 1)
            design <- cbind(1, y[i])
            for (j in seq_len(lag)) design <- cbind(design, dy[i - j])
            fit <- lm.fit(design, dy[i])
            se <- sqrt(chol2inv(qr.R(fit$qr))[2, 2] * sum(fit$residuals^2) / fit$df.residual)
            unname(fit$coefficients[2] / se)
        }, numeric(1))
        c(tvalues[1], max(tvalues), which.max(tvalues))
    }, numeric(3))
    list(adf = windows[1, ], bsadf = windows[2, ], start = windows[3, ],
         sadf = max(windows[1, ]), gsadf = max(windows[2, ]))
}
# Predeclared 99.999% binomial intervals for the simulated probability
# and for the order statistic around a finite, discrete reference CDF.
band <- function(sample, observed, B, level) {
    confidence <- c(0.000005, 0.999995)
    p <- mean(sample >= observed - 1e-11)
    k <- ceiling(level * (B + 1))
    q <- qbeta(confidence, k, B + 1 - k)
    list(p = p, p_bounds = (qbinom(confidence, B, p) + 1) / (B + 1),
         cv_bounds = unname(quantile(sample, probs = q, type = 1)))
}
sign_matrix <- function(n) as.matrix(expand.grid(rep(list(c(-1, 1)), n)))
signs <- sign_matrix(8)
wild_y <- c(0, 1, -2, 0, 2.5, 6.5, 13, 23, 39)
actual <- scan_adf(wild_y, 5)
wild <- apply(signs, 1, function(w) {
    fit <- scan_adf(c(0, cumsum(w * diff(wild_y))), 5)
    c(fit$sadf, fit$gsadf, fit$adf, fit$bsadf)
})
stats <- c(actual$sadf, actual$gsadf, actual$adf, actual$bsadf)
wild_bands <- lapply(seq_along(stats), function(i) band(wild[i, ], stats[i], 1999, 0.85))

# Variance-ratio targets. R's diff and acf-like direct lag products,
# with the finite sample variance divisor of Lo and MacKinlay.
lm_test <- function(x, q) {
    n <- length(x)
    e <- x - mean(x)
    overlap <- diff(c(0, cumsum(e)), lag = q)
    ratio <- sum(overlap^2) / (q * (n-q+1) * (1-q/n) * var(x))
    theta <- sum(vapply(1:(q-1), function(j) {
        4*(1-j/q)^2*crossprod(head(e^2, -j), tail(e^2, -j)) / sum(e^2)^2
    }, numeric(1)))
    c(ratio, (ratio-1)/sqrt(2*(2*q-1)*(q-1)/(3*q*n)), (ratio-1)/sqrt(theta))
}
vr_y <- c(1, 3, 2, 5, 4, 8, 2, 6, 6.5)
x <- diff(vr_y)
horizons <- c(2, 3)
lm_stats <- vapply(horizons, function(q) lm_test(x, q), numeric(3))
maximum <- apply(abs(lm_stats[2:3, ]), 1, max)
joint_p <- 1 - (2*pnorm(maximum)-1)^2
joint_cutoff <- qnorm((1+sqrt(0.95))/2)
kim <- apply(signs, 1, function(s) {
    vapply(horizons, function(q) abs(lm_test((x-mean(x))*s,q)[3]), numeric(1))
})
kim_bands <- list(band(kim[1, ], abs(lm_stats[3,1]), 4999, 0.95),
                  band(kim[2, ], abs(lm_stats[3,2]), 4999, 0.95),
                  band(apply(kim, 2, max), maximum[2], 4999, 0.95))

# Enumerate 8! permutations and 2^8 sign patterns with matrix contrasts
# for all overlapping sums, independently of rolling updates.
permutations <- function(v) {
    if (length(v) == 1) return(matrix(v, ncol = 1))
    do.call(rbind, lapply(seq_along(v), function(i) cbind(v[i], permutations(v[-i]))))
}
orderings <- permutations(1:8)
inverse <- qnorm(rank(x)/9)
scores <- list(rank(x) - 4.5, inverse - mean(inverse),
               ifelse(x > 0, 1, -1), ifelse(x > mean(x), 1, -1))
wright <- lapply(horizons, function(q) {
    contrasts <- sapply(1:(9-q), function(i) as.numeric(1:8 %in% i:(i+q-1)))
    sd0 <- sqrt(2*(2*q-1)*(q-1)/(3*q*8))
    vr <- function(m) rowSums((m %*% contrasts)^2)/(q*rowSums(m^2))
    lapply(1:4, function(i) {
        values <- scores[[i]]
        observed <- vr(matrix(values,nrow=1))
        z <- (observed-1)/sd0
        null <- if (i == 3) signs else matrix(values[orderings],ncol=8)
        list(ratio = observed, statistic = z,
             test = band(abs(vr(null)-1)/sd0, abs(z), 4999, 0.95))
    })
})
# The public exuber vignette uses 372 weekly levels and one lag.
dax <- as.numeric(aggregate(datasets::EuStockMarkets, nfrequency=52, mean)[,"DAX"])
dax_fit <- scan_adf(dax,38,1)
host_y <- c(0,2,-1,3,2,5,3,7,11,19,32,53,89)
host_vr <- c(1,3,2,5,4,8,2,6,7,4,9)
# Independent null draws. Fix the count limits before executing production.
set.seed(39281)
paths <- lapply(1:100, function(i) list(seed=70000+i,y=c(0,cumsum(rnorm(11)))))
size_limits <- qbinom(c(0.0005,0.9995), 100, 0.10)
controls <- list(host_y=host_y, host_scan=scan_adf(host_y,6), augmented=scan_adf(host_y,6,1),
                 host_vr=host_vr, host_stats=vapply(horizons, function(q) lm_test(diff(host_vr),q), numeric(3)),
                 wild_y=wild_y, wild_bands=wild_bands, dax=dax, dax_sadf=dax_fit$sadf, dax_gsadf=dax_fit$gsadf,
                 vr_y=vr_y, lm_stats=lm_stats, maximum=maximum, joint_p=joint_p,
                 joint_cutoff=joint_cutoff, kim_bands=kim_bands, wright=wright, paths=paths, size_limits=size_limits)
path <- "finstack-quant/econ/tests/golden/bubbles.R"
meta <- list(suite_id="econ_bubbles", description="Right-tailed ADF and variance scaling",
    reference_source=list(name="R stats, datasets and published exuber DAX example",version=as.character(getRversion())),
    generated=list(at="2026-12-29",by="bubbles.R",command=paste("Rscript --vanilla",path)),
    status="provisional",schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(path)),abs_tolerance=2e-10,rel_tolerance=0))
jsonlite::write_json(list(meta=meta,cases=list(controls)),sub("R$","json",path),
    auto_unbox=TRUE,pretty=TRUE,digits=16,null="null")
