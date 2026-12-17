# Run from the Quant workspace root with Rscript --vanilla finstack-quant/econ/tests/golden/var.R.
# Base R supplies every estimate and test. jsonlite only writes the fixture.
# Series are synthetic. All lags refer to equally spaced consecutive rows.
flat <- function(x) as.numeric(t(x))
stack <- function(blocks) unlist(lapply(blocks, flat), use.names = FALSE)

reference <- function(x, p, intercept, horizon) {
    k <- ncol(x)
    rows <- seq_len(k)
    sample <- embed(x, p + 1L)
    y <- sample[, rows]
    n <- nrow(y)
    lags <- sample[, -rows]
    X <- if (intercept) cbind(1, lags) else lags
    fit <- lm.fit(X, y)
    stopifnot(fit$rank == ncol(X))
    B <- t(fit$coefficients)
    U <- fit$residuals
    sigma <- crossprod(U) / n
    L <- t(chol(sigma))
    Z <- forwardsolve(L, t(U))
    stopifnot(max(abs(tcrossprod(Z) / n - diag(k))) < 1e-12)

    # Companion powers provide a direct reference for each date, independently
    # of the Rust lag recursions. State blocks run from most to least recent.
    m <- k * p
    A <- rbind(B[, ncol(X) - m + seq_len(m)], diag(m)[seq_len(m - k), , drop = FALSE])
    drift <- if (intercept) B[, 1] else numeric(k)
    radius <- max(Mod(eigen(A, only.values = TRUE)$values))
    powers <- Reduce("%*%", rep(list(A), max(n, horizon)), init = diag(m), accumulate = TRUE)
    maps <- lapply(powers, function(P) P[rows, ])
    responses <- lapply(maps, function(M) M[, rows] %*% L)
    level <- function(h) Reduce("+", maps[seq_len(h)])[, rows] %*% drift
    forecast <- lapply(seq_len(horizon), function(h) {
        state <- flat(x[nrow(x) - seq_len(p) + 1L, ])
        maps[[h + 1L]] %*% state + level(h)
    })
    covariance <- lapply(seq_len(horizon), function(h) {
        tcrossprod(do.call(cbind, responses[seq_len(h)]))
    })
    shares <- lapply(seq_len(horizon), function(h) {
        parts <- Reduce("+", lapply(responses[seq_len(h)], function(M) M^2))
        parts / rowSums(parts)
    })
    initial <- lapply(seq_len(n), function(i) maps[[i + 1L]] %*% lags[1, ])
    deterministic <- lapply(seq_len(n), level)
    history <- lapply(seq_len(n), function(i) {
        contributions <- Reduce("+", lapply(seq_len(i), function(j) {
            responses[[i - j + 1L]] %*% diag(Z[, j])
        }))
        restored <- initial[[i]] + deterministic[[i]] + rowSums(contributions)
        stopifnot(max(abs(restored - y[i, ])) < 1e-11)
        contributions
    })

    # Refit each restricted equation and compare the nested models by ANOVA.
    tests <- list()
    for (cause in rows) {
        omit <- as.integer(intercept) + cause + k * (seq_len(p) - 1L)
        restricted <- X[, -omit, drop = FALSE]
        for (response in setdiff(rows, cause)) {
            null <- lm(y[, response] ~ restricted - 1)
            full <- lm(y[, response] ~ X - 1)
            test <- anova(null, full)
            tests[[length(tests) + 1L]] <- list(
                cause = cause - 1L, response = response - 1L, statistic = test$F[2],
                df_num = as.integer(test$Df[2]), df_den = df.residual(full),
                p_value = test[["Pr(>F)"]][2])
        }
    }
    # Retain the maximum-order estimation rows in every smaller model.
    scores <- lapply(seq_len(p), function(order) {
        design <- X[, seq_len(k * order + intercept), drop = FALSE]
        errors <- lm.fit(design, y)$residuals
        loss <- as.numeric(determinant(crossprod(errors) / n, logarithm = TRUE)$modulus)
        d <- ncol(design) * k
        list(lags = order, aic = loss + 2 * d/n, hq = loss + 2 * log(log(n)) * d/n,
             bic = loss + log(n) * d/n)
    })
    best <- function(field) which.min(vapply(scores, function(s) s[[field]], numeric(1)))
    list(
        x = flat(x),
        fit = list(
            spec = list(names = colnames(x), lags = p, intercept = intercept, horizon = horizon),
            n_obs = n, coefficients = flat(B), fitted = flat(fit$fitted.values),
            innovations = flat(U), covariance = flat(sigma), spectral_radius = radius,
            stable = radius < 1, forecasts = stack(forecast), forecast_covariance = stack(covariance),
            irf = stack(responses[seq_len(horizon + 1L)]), fevd = stack(shares),
            shocks = as.numeric(Z), initial = stack(initial), deterministic = stack(deterministic),
            history = stack(history), granger = tests),
        selection = list(n_obs = n, aic = best("aic"), hq = best("hq"), bic = best("bic"),
                         scores = scores))
}

data <- cbind(
    output = c(4, 6, 5, 3, 7, 5, 1, 8, 3, 9, 5, 6, 6, 8, 4, 9, 2, 4, 3, 8),
    prices = c(1, 3, 2, 0, 3, 4, 2, 2, 1, 4, 0, 2, 4, 3, 2, 5, 3, 4, 2, 1),
    policy = c(2, 1, 0, 1, 4, 3, 0, 1, 3, 5, 6, 7, 5, 2, 3, 5, 1, 0, 4, 5))
cases <- list(reference(data, 2L, TRUE, 4L),
              reference(data[, c("prices", "output")], 3L, FALSE, 5L))

source_path <- "finstack-quant/econ/tests/golden/var.R"
meta <- list(suite_id = "econ_var", description = "Multivariate QR fits, ANOVA, companion powers and lag scores",
             reference_source = list(name = "R stats", version = as.character(getRversion())),
             generated = list(at = "2026-12-13", by = "var.R",
                              command = paste("Rscript --vanilla", source_path)),
             status = "provisional", schema_version = 1L,
             extra = list(source_md5 = unname(tools::md5sum(source_path)),
                          abs_tolerance = 2e-12, rel_tolerance = 2e-12))
jsonlite::write_json(list(meta = meta, cases = cases),
                     "finstack-quant/econ/tests/golden/var.json",
                     auto_unbox = TRUE, pretty = TRUE, digits = 16)
