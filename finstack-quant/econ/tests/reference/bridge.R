# Rscript --vanilla finstack-quant/econ/tests/reference/bridge.R
# Independent expanding-window QR replay of Juniper output, a decimal growth
# rate. Freeze the choice of months, lag, 80% normal diagnostic and support
# thresholds before scoring the 2023Q1 to 2025Q3 quarter-close decisions.
s <- jsonlite::fromJSON("finstack-quant/econ/examples/quarterly_borrower.json")
q <- subset(s$releases, entity == "macro" & name == "output" & period <= 8102)
q <- q[order(q$period, q$available), ]
stopifnot(all(q$available[duplicated(q$period)] > max(q$period_end)))
q <- q[!duplicated(q$period), ]
m <- subset(s$nowcast$monthly, name == "orders" & period <= 8102)
holdout <- which(q$period >= 8092)
d <- subset(s$decisions, slot == "close" & origin %in% q$period[holdout])
# In this fixture every output first release is 23 days after quarter end.
# No output revision precedes the final cutoff. Each close sees exactly
# months one and two and the immediately preceding quarterly outcome.
stopifnot(all(diff(q$period) == 1), all(q$available == q$period_end + 23),
          identical(d$origin, q$period[holdout]), all(d$cutoff == d$period_end - 1),
          all(table(m$period, m$month) == 1),
          all((m$available < q$period_end[match(m$period, q$period)]) == (m$month < 3)))
y <- q$value

predict_at <- function(t, months, lag, delay = 0L) {
    X <- cbind(1, c(rep(NA_real_, lag), head(y, -lag)))
    if (months > 0) {
        level <- as.numeric(rowsum(m$value[m$month <= months], m$period[m$month <= months]))
        X <- cbind(X, c(NA_real_, tail(level, -1) / head(level, -1) - 1))
    }
    train <- seq.int(lag + 1L, t - delay - 1L)
    fit <- stats::lm.fit(X[train, , drop=FALSE], y[train])
    stopifnot(fit$rank == ncol(X))
    sum(X[t, ] * fit$coefficients)
}

score <- function(t, months, lag, calendar = FALSE) {
    # In the delayed case only the current lag-one filing is held back.
    # Refit prior errors with contemporaneously released outcomes. Their
    # predictor still uses the specified lag even if a fresher one exists.
    delay <- lag - 1L
    point <- predict_at(t, months, lag, delay)
    if (calendar) {
        months <- 2L
        lag <- 1L
    }
    prior <- seq.int(s$nowcast$min_history + lag + 1L, t - delay - 1L)
    errors <- vapply(prior, predict_at, numeric(1), months=months, lag=lag) - y[prior]
    variance <- if (length(prior) >= s$nowcast$min_errors) var(errors) else NA_real_
    half <- qnorm(0.9) * sqrt(variance)
    c(point=point, variance=variance, support=length(prior), width=200*half,
      below=y[t] < point-half, above=y[t] > point+half)
}

for (case in list(c(2,1), c(1,1), c(0,1), c(0,2))) {
    for (calendar in c(FALSE, TRUE)) {
        results <- t(vapply(holdout, score, numeric(6), months=case[1], lag=case[2],
                            calendar=calendar))
        print(c(months=case[1], lag=case[2], calendar=calendar,
                dates=nrow(results), withheld=sum(is.na(results[, "width"])),
                min=min(results[, "support"]), max=max(results[, "support"]),
                colMeans(results[, c("width", "below", "above")], na.rm=TRUE)))
        print(tail(results, 1L), digits=14)
    }
}
