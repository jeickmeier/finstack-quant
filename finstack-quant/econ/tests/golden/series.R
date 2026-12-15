# Run from the Quant workspace root with:
# Rscript --vanilla finstack-quant/econ/tests/golden/series.R
# All numeric references use base R; jsonlite only serializes the fixture.

flat <- function(x) as.numeric(x)

transform_series <- function(x, code) {
    if (code == 1L) return(x)
    if (code == 2L) return(diff(x))
    if (code == 3L) return(diff(x, differences = 2L))
    if (code == 4L) return(log(x))
    if (code == 5L) return(diff(log(x)))
    if (code == 6L) return(diff(log(x), differences = 2L))
    if (code == 7L) return(diff(x[-1L] / x[-length(x)] - 1))
    stop("unknown transformation code")
}

inverse_series <- function(z, code, anchors) {
    if (code == 1L) return(z)
    if (code == 4L) return(exp(z))
    if (code == 2L) return(anchors[1] + cumsum(z))
    if (code == 5L) return(exp(log(anchors[1]) + cumsum(z)))
    if (code == 3L) {
        delta <- diff(anchors)
        level <- anchors[2]
        out <- numeric(length(z))
        for (i in seq_along(z)) {
            delta <- delta + z[i]
            level <- level + delta
            out[i] <- level
        }
        return(out)
    }
    if (code == 6L) {
        delta <- diff(log(anchors))
        level <- log(anchors[2])
        out <- numeric(length(z))
        for (i in seq_along(z)) {
            delta <- delta + z[i]
            level <- level + delta
            out[i] <- exp(level)
        }
        return(out)
    }
    if (code == 7L) {
        growth <- anchors[2] / anchors[1] - 1
        growth <- growth + cumsum(z)
        return(anchors[2] * cumprod(1 + growth))
    }
    stop("unknown transformation code")
}

levels <- c(100, 110, 121, 132, 145.2, 159.72)
transforms <- lapply(1:7, function(code) {
    anchors_n <- c(0L, 1L, 2L, 0L, 1L, 2L, 2L)[code]
    anchors <- if (anchors_n == 0L) numeric() else levels[seq_len(anchors_n)]
    transformed <- transform_series(levels, code)
    list(code = code, levels = levels, anchors = I(anchors),
         transformed = transformed,
         restored = inverse_series(transformed, code, anchors))
})

# Dates are intentionally shuffled and include a missing calendar period.
periods <- c(4L, 1L, 2L, 7L, 5L, 3L, 8L)
y <- c(8, 1, 3, 9, 2, 5, 4)
x <- c(1, 4, 0, 3, 6, 2, 5)
order <- order(periods)
dates <- as.numeric(periods[order])
yc <- y[order] - mean(y)
xc <- x[order] - mean(x)
max_lag <- 3L
bandwidth <- 3L
lags <- lapply(0:max_lag, function(h) {
    left <- which((dates - h) %in% dates)
    right <- match(dates[left] - h, dates)
    list(count = length(left), yy = sum(yc[left] * yc[right]),
         yx = sum(yc[left] * xc[right]), xy = sum(xc[left] * yc[right]),
         xx = sum(xc[left] * xc[right]))
})
acf <- vapply(lags, function(z) z$yy / lags[[1]]$yy, numeric(1))
pacf <- rep(1, length(acf))
coef <- numeric(max_lag)
variance <- 1
for (k in seq_len(max_lag)) {
    prediction <- if (k == 1L) 0 else sum(coef[seq_len(k - 1L)] * acf[k:2])
    reflection <- (acf[k + 1L] - prediction) / variance
    old <- coef
    if (k > 1L) {
        for (j in seq_len(k - 1L)) {
            coef[j] <- old[j] - reflection * old[k - j]
        }
    }
    coef[k] <- reflection
    pacf[k + 1L] <- reflection
    variance <- variance * (1 - reflection) * (1 + reflection)
}

kernel_weight <- function(kernel, u) {
    if (kernel == "bartlett") return(1 - u)
    if (u <= 0.5) return(1 - 6 * u^2 * (1 - u))
    2 * (1 - u)^3
}
correlogram <- function(kernel) {
    weights <- vapply(0:bandwidth, function(h) {
        if (h == 0L) 0.5 else kernel_weight(kernel, h / (bandwidth + 1))
    }, numeric(1))
    hac <- c(
        sum(weights * vapply(lags, function(z) 2 * z$yy, numeric(1))) / length(y),
        sum(weights * vapply(lags, function(z) z$yx + z$xy, numeric(1))) / length(y),
        sum(weights * vapply(lags, function(z) 2 * z$xx, numeric(1))) / length(y)
    )
    list(kernel = kernel, n_obs = length(y), periods = periods, y = y, other = x,
         max_lag = max_lag, fit_df = 1L, bandwidth = bandwidth,
         pair_counts = vapply(lags, `[[`, integer(1), "count"),
         autocovariance = vapply(lags, function(z) z$yy / length(y), numeric(1)),
         acf = acf, pacf = pacf,
         cross_correlation = c(
             rev(vapply(lags[-1], function(z) z$xy, numeric(1))),
             lags[[1]]$yx,
             vapply(lags[-1], function(z) z$yx, numeric(1))
         ) / sqrt(lags[[1]]$yy * lags[[1]]$xx),
         ljung_box = NULL, p_value = NULL,
         unavailable = "Ljung–Box requires consecutive periods",
         long_run_covariance = list(c(hac[1], hac[2]), c(hac[2], hac[3])))
}

source_path <- "finstack-quant/econ/tests/golden/series.R"
meta <- list(
    suite_id = "econ_series",
    description = "McCracken–Ng stationarity transformations and gap-aware correlograms",
    reference_source = list(name = "base R", version = as.character(getRversion())),
    generated = list(at = "2026-12-13", by = "series.R",
                     command = paste("Rscript --vanilla", source_path)),
    status = "provisional",
    schema_version = 1L,
    extra = list(source_md5 = unname(tools::md5sum(source_path)),
                 abs_tolerance = 2e-12, rel_tolerance = 2e-12)
)
jsonlite::write_json(
    list(meta = meta, cases = list(list(
        transforms = transforms,
        correlograms = list(correlogram("bartlett"), correlogram("parzen"))
    ))),
    "finstack-quant/econ/tests/golden/series.json",
    auto_unbox = TRUE, pretty = TRUE, digits = 16, null = "null"
)
