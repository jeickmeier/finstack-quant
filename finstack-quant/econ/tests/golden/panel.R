# Run from the workspace root. Estimation uses base R and stats. jsonlite
# only writes the reference values, so the Rust tests do not depend on R.
source_path <- "finstack-quant/econ/tests/golden/panel.R"
stopifnot(getRversion() == "4.6.1", packageVersion("jsonlite") == "2.0.0")

# Original synthetic observations. The first fourteen form a 3 x 3 block
# missing one cell and a separate 2 x 3 block. The final four form a chain
# removed by two-way singleton pruning. Scramble the source row order.
data <- data.frame(
    unit = c(1,1,1,2,2,2,3,3,4,4,4,5,5,5,1,6,6,7),
    date = c(-8,2,10,-8,2,10,-8,2,40,42,100,40,42,100,200,200,210,210),
    x = c(2,4,6,5,7,1,4,7,1,5,3,7,6,9,6,1,3,5),
    w = c(5,1,3,0,2,7,6,7,4,5,1,0,8,5,9,8,7,6),
    y = c(3,8,5,9,4,8,4,1,6,3,9,2,7,5,4,-3,1,9)
)[c(18,5,12,1,15,4,2,6,16,13,3,8,9,11,7,17,10,14), ]

reference <- function(id, data, time_effects) {
    # Identify the retained sample analytically from the known chain.
    keep <- if (time_effects) data$date < 200 else data$unit != 7
    d <- data[keep, ]
    U <- model.matrix(~ 0 + factor(unit), d)
    D <- if (time_effects) cbind(U, model.matrix(~ 0 + factor(date), d)) else U
    # Let QR choose an independent basis for the complete dummy matrix.
    basis <- qr(D)
    X <- cbind(d$x, d$w, D[, basis$pivot[seq_len(basis$rank)]])
    model <- lm.fit(X, d$y)
    stopifnot(model$rank == ncol(X))
    residuals <- model$residuals
    n <- nrow(X)
    df <- model$df.residual
    g <- ncol(U)
    B <- solve(crossprod(X))
    scores <- rowsum(X * residuals, d$unit)
    V <- list(classical = B * sum(residuals^2) / df,
              cr0 = B %*% crossprod(scores) %*% B)
    V$cr1 <- V$cr0 * g / (g - 1) * (n - 1) / df
    level <- 0.95
    beta <- unname(model$coefficients[1:2])
    inference <- lapply(names(V), function(method) {
        clustered <- method != "classical"
        nu <- if (clustered) g - 1 else df
        covariance <- unname(V[[method]][1:2, 1:2])
        se <- sqrt(diag(covariance))
        t <- beta / se
        width <- qt((1 + level) / 2, nu) * se
        list(method = method, covariance = covariance, std_errors = se,
             reference_df = nu, cluster_count = if (clustered) g else NULL,
             statistics = t, p_values = 2 * pt(-abs(t), nu),
             lower = beta - width, upper = beta + width)
    })
    list(id = id, names = c("x", "w"), level = level,
         panel = list(entities = data$unit, periods = data$date, time_effects = time_effects),
         x = as.vector(t(data.matrix(data[c("x", "w")]))), y = data$y,
         rows = which(keep) - 1L, singleton_rows = I(which(!keep) - 1L),
         entities = g, periods = length(unique(d$date)),
         components = if (time_effects) ncol(D) - basis$rank else g,
         absorbed_rank = basis$rank, rank = model$rank, residual_df = df,
         coefficients = beta, residuals = unname(residuals), rss = sum(residuals^2),
         inference = inference)
}

joined <- data
joined$date[joined$date == 40] <- 10
joined$date[joined$date == 42] <- 2
cases <- list(reference("disconnected", data, TRUE),
              reference("connected", joined, TRUE),
              reference("entity_only", data, FALSE))
meta <- list(
    suite_id = "econ_panel",
    description = "Unweighted fixed effects from explicit indicator regressions",
    reference_source = list(name = "R stats lm.fit", version = as.character(getRversion()),
        url = "https://stat.ethz.ch/R-manual/R-devel/library/stats/html/lmfit.html"),
    generated = list(at = "2026-12-13", by = "panel.R",
        command = paste("Rscript --vanilla", source_path),
        environment = list(jsonlite = as.character(packageVersion("jsonlite")))),
    status = "provisional", schema_version = 1L,
    extra = list(source_md5 = unname(tools::md5sum(source_path)),
        sample = "Synthetic inputs in original shuffled order, row-major x and zero-based row indices",
        covariance = "Entity CR0 and CR1 = CR0 * G/(G-1) * (N-1)/(N-rank), full dummy rank, t(G-1)",
        citation = "https://cameron.econ.ucdavis.edu/research/Cameron_Miller_JHR_2015.pdf",
        abs_tolerance = 1e-10, rel_tolerance = 1e-10, p_value_rel_tolerance = 1e-9,
        rationale = "Well-conditioned small QR and explicit dummy calculations versus within projection and SVD. Relative probabilities preserve small tails.")
)
jsonlite::write_json(list(meta = meta, cases = cases),
                     "finstack-quant/econ/tests/golden/panel.json",
                     auto_unbox = TRUE, pretty = TRUE, digits = 16, null = "null")
