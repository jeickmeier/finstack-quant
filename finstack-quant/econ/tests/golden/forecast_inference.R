# From the workspace root with R packages forecast, sandwich and jsonlite installed:
# Rscript --vanilla finstack-quant/econ/tests/golden/forecast_inference.R
source_path <- "finstack-quant/econ/tests/golden/forecast_inference.R"

# Synthetic quarterly observations. Keep model order different from lexical order.
actual <- c(3.1, 2.5, 4.3, 3.9, 2.6, 3.7, 3.9, 5.2, 4.7, 4.8, 5.1, 4.5)
forecasts <- list(
    trend=c(2.7, 3.0, 3.6, 3.4, 3.2, 3.0, 3.8, 4.3, 4.8, 4.7, 5.0, 4.9),
    analyst=c(3.9, 3.1, 3.8, 4.2, 3.5, 4.4, 4.2, 4.8, 4.1, 4.3, 5.5, 4.2),
    carry=c(3.6, 3.4, 3.2, 3.4, 2.9, 2.4, 4.4, 4.7, 4.9, 5.2, 5.3, 5.6)
)

reference <- function(origins, h, power, models) {
    n <- length(origins)
    contiguous <- all(diff(origins) == 1)
    stopifnot(n == length(actual), n > h)
    # This dense time-distance kernel treats a missing quarter as a real gap.
    # Compare the direct covariance against both R packages on regular dates.
    distance <- abs(outer(origins, origins, "-"))
    kernel <- pmax(1 - distance / h, 0)
    lag_pairs <- vapply(seq_len(h) - 1L, function(lag)
        sum(distance == lag & lower.tri(distance, diag=TRUE)), integer(1))

    calibration <- lapply(models, function(prediction) {
        fit <- lm(actual ~ prediction)
        X <- model.matrix(fit)
        influence <- solve(crossprod(X), t(X)) %*% diag(resid(fit))
        S <- influence %*% kernel %*% t(influence)
        if (contiguous) {
            hac <- sandwich::NeweyWest(fit, lag=h - 1L, prewhite=FALSE, adjust=FALSE)
            stopifnot(max(abs(S - hac)) < 1e-10)
            S <- hac
        }
        difference <- coef(fit) - c(0,1)
        statistic <- drop(crossprod(difference, solve(S, difference)))
        list(intercept=unname(coef(fit)[1]), slope=unname(coef(fit)[2]),
             statistic=statistic, p_value=pchisq(statistic, 2, lower.tail=FALSE))
    })

    pairs <- combn(names(models), 2L, simplify=FALSE)
    comparisons <- lapply(pairs, function(pair) {
        first <- models[[pair[1]]] - actual
        second <- models[[pair[2]]] - actual
        difference <- abs(first)^power - abs(second)^power
        centered <- difference - mean(difference)
        variance <- drop(crossprod(centered, kernel %*% centered)) / n^2
        statistic <- mean(difference) / sqrt(variance)
        if (contiguous) {
            test <- forecast::dm.test(first, second, alternative="two.sided",
                                      h=h, power=power, varestimator="bartlett")
            corrected <- statistic * sqrt((n - h) * (n - h + 1)) / n
            stopifnot(abs(test$statistic - corrected) < 1e-10)
            statistic <- unname(test$statistic)
            p <- test$p.value
        } else {
            p <- 2 * pnorm(-abs(statistic))
        }
        list(first=pair[1], second=pair[2], mean_difference=mean(difference),
             relative_improvement=1 - mean(abs(first)^power)/mean(abs(second)^power),
             statistic=statistic, p_value=p)
    })
    list(horizon=h, loss=if (power == 1L) "absolute" else "squared",
         origins=origins, actual=actual, models=names(models), predictions=models,
         adjustment=if (contiguous) "hln" else "asymptotic",
         lag_pairs=I(lag_pairs), calibration=calibration, comparisons=comparisons)
}

cases <- list(reference(11:22, 1L, 1L, forecasts[1:2]),
              reference(11:22, 3L, 2L, forecasts),
              reference(c(11:13, 15:17, 19:21, 24:26), 3L, 1L, forecasts))
version_of <- function(package) as.character(packageVersion(package))
meta <- list(
    suite_id="econ_forecast_inference",
    description="Mincer-Zarnowitz and paired forecast accuracy tests on exact origin dates",
    reference_source=list(name="R forecast and sandwich",
        version=paste(version_of("forecast"), version_of("sandwich"), sep=" and ")),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=version_of("jsonlite"))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               calibration="lm and NeweyWest, lag h-1, no prewhitening or adjustment, Wald chi-square(2)",
               comparison="dm.test, absolute or squared loss, Bartlett, HLN, two-sided",
               gaps="Dense Bartlett kernel on calendar distances, uncorrected normal DM",
               abs_tolerance=1e-10, rel_tolerance=1e-8))
jsonlite::write_json(list(meta=meta, cases=cases), sub("[.]R$", ".json", source_path),
                     pretty=TRUE, auto_unbox=TRUE, digits=16)
