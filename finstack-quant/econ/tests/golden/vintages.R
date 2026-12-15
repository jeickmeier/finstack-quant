# Rscript --vanilla finstack-quant/econ/tests/golden/vintages.R
# Run from the workspace root. Base R and stats compute the references.
# jsonlite only serializes the shared cross-language fixture.
source_path <- "finstack-quant/econ/tests/golden/vintages.R"
months <- format(seq(as.Date("2023-01-01"), by="month", length.out=36L), "%Y-%m")
releases <- c("2025-12-03", "2025-12-17", "2025-12-29", "2026-01-09")
n <- length(months)

# Percentage growth over the previous month. A value of 0.5 means 0.5%.
# Fixed design parameters. The initial state is centred at the long-run
# mean with one period of state noise. The survey has the noisier reading.
mu <- .2
phi <- .66
state_sd <- .23
output_sd <- .12
survey_sd <- .20
RNGkind("Mersenne-Twister", "Inversion", "Rejection")
set.seed(371123L)
state <- mu + as.numeric(stats::filter(rnorm(n, sd=state_sd), phi, method="recursive"))
panel <- round(cbind(output=state+rnorm(n, sd=output_sd),
                     survey=state+rnorm(n, sd=survey_sd)), 3L)
history <- panel[-n, ]
revised_output <- round(history[n-1L, "output"] + .14, 3L)
survey <- panel[n, "survey"]

# One joint distribution of all monthly states and noisy readings.
# Solve the whole AR(1) system in one block, with state deviations about mu.
lag <- matrix(0, n, n)
lag[cbind(2:n, 1:(n-1L))] <- 1
state_cov <- state_sd^2 * tcrossprod(solve(diag(n) - phi*lag))
loadings <- kronecker(diag(n), matrix(1, 2L, 1L))
noise <- diag(c(output_sd^2, survey_sd^2))
obs_cov <- loadings %*% state_cov %*% t(loadings) + kronecker(diag(n), noise)
cross <- state_cov[n, , drop=FALSE] %*% t(loadings)
condition <- function(rows) {
    # The final output is always unavailable. Its independent observation
    # noise has zero conditional mean, so its nowcast equals the state mean.
    stopifnot(is.na(rows[n, "output"]))
    values <- as.numeric(t(rows))
    used <- which(!is.na(values))
    gain <- solve(obs_cov[used, used], cross[1L, used])
    c(mean=mu + sum(gain * (values[used]-mu)),
      variance=state_cov[n,n] - sum(gain * cross[1L,used]))
}
initial <- rbind(history, c(NA_real_, NA_real_))
revision <- initial
revision[n-1L, "output"] <- revised_output
release <- revision
release[n, "survey"] <- survey
moments <- vapply(list(initial, revision, release), condition, numeric(2))
stopifnot(moments[1L,2L] > moments[1L,1L], moments[1L,3L] < moments[1L,2L],
          moments[2L,2L] == moments[2L,1L], moments[2L,3L] < moments[2L,2L])

# Both forecasts use only the 35 original complete rows. Compare VAR orders
# on the same 32 response dates by QR and the ML innovation determinant.
system_spec <- list(names=colnames(history), lags=3L, intercept=TRUE, horizon=1L)
common <- stats::embed(history, system_spec$lags + 1L)
bic <- vapply(seq_len(system_spec$lags), function(p) {
    X <- cbind(1, common[, 2L + seq_len(2L*p)])
    fit <- stats::lm.fit(X, common[,1:2])
    stopifnot(fit$rank == ncol(X))
    count <- nrow(X)
    loss <- determinant(crossprod(fit$residuals)/count, logarithm=TRUE)
    stopifnot(loss$sign == 1L)
    as.numeric(loss$modulus) + log(count)*2*fit$rank/count
}, numeric(1))
p <- which.min(bic)

# Refit at the winning lag with all available rows. The shock order is
# output, survey. Impact and lag-one responses are each stored by row.
sample <- stats::embed(history, p+1L)
fit <- stats::lm.fit(cbind(1, sample[,-(1:2)]), sample[,1:2])
B <- t(fit$coefficients)
recent <- history[n-seq_len(p), , drop=FALSE]
var_forecast <- as.numeric(B %*% c(1, as.numeric(t(recent))))
impact <- t(chol(crossprod(fit$residuals)/nrow(sample)))
irf <- c(t(impact), t(B[,2:3] %*% impact))
companion <- rbind(B[,-1L], diag(2L*p)[seq_len(2L*p-2L), , drop=FALSE])
radius <- max(Mod(eigen(companion, only.values=TRUE)$values))

ar <- list(p=1L, d=0L, q=0L, intercept=TRUE, select_p=FALSE, horizon=1L)
output <- history[,"output"]
ar_fit <- stats::lm.fit(cbind(1, head(output,-1L)), tail(output,-1L))
ar_forecast <- sum(ar_fit$coefficients * c(1, tail(output,1L)))
stopifnot(radius < 1, abs(ar_fit$coefficients[2L]) < 1)

kalman <- list(initial_mean=list(mu), initial_covariance=list(state_sd^2),
               transition=list(phi), state_offset=list(mu*(1-phi)),
               process_covariance=list(state_sd^2), observation=c(1,1),
               observation_offset=c(0,0), measurement_covariance=as.numeric(noise),
               horizon=0L)
expected <- list(nowcasts=unname(moments[1L,]), variances=unname(moments[2L,]),
                 bic_lags=p, var_forecast=var_forecast, ar_forecast=ar_forecast, irf=irf)
metadata <- list(
    status="provisional", source="Synthetic monthly output and survey growth",
    units="Month-over-month percent growth. Variances are in squared percentage points.",
    events=c("Initial November history", "November output revision",
             "December survey release", "December output holdout"),
    estimates="December state moments by stacked Gaussian conditioning with fixed parameters",
    variance="State uncertainty excludes the independent output measurement variance",
    benchmarks="Initial history only. R lm.fit by QR. BIC compares months 4 through 35.",
    bic_by_order=bic, var_radius=radius,
    irf_order="Time, response, shock. Output precedes survey. ML covariance divisor.",
    seed=371123L, rng=RNGkind(), data_decimals=3L, abs_tolerance=1e-11,
    R=R.version.string, platform=R.version$platform,
    stats=as.character(packageVersion("stats")), jsonlite=as.character(packageVersion("jsonlite")),
    command=paste("Rscript --vanilla", source_path), source_md5=unname(tools::md5sum(source_path)))
fixture <- list(months=months, history=unname(history), releases=releases,
                revised_output=unname(revised_output), survey=unname(survey),
                actual=unname(panel[n, "output"]), kalman=kalman, system=system_spec,
                ar=ar, expected=expected, metadata=metadata)
jsonlite::write_json(fixture, sub("[.]R$", ".json", source_path),
                     auto_unbox=TRUE, pretty=TRUE, digits=14)
