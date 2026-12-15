# From the workspace root, regenerate with Rscript --vanilla finstack-quant/econ/tests/golden/rd.R
# and then run the independent Python check documented in rd_check.py.
# Calonico, Cattaneo & Titiunik (2014), sections 2 and 3.2.
x <- c(-4.5, -4, -3.5, -2.9, -2, -1.5, -1, -0.3, 0, 0.2, 0.8, 1.4, 1.9, 2.8, 3.5, 4, 4.5)
y <- c(-3, -2.2, -1.9, -0.2, -1.2, 0.6, 0.2, 1.4, 4, 4.3, 3.9, 5.8, 5, 7.3, 7, 8.9, 9)
d <- c(0, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 1, 0, 1, 0, 1)
level <- 0.95
critical <- qnorm((1 + level)/2)

side <- function(right, h, b) {
    take <- (x >= 0) == right
    z <- x[take]
    response <- cbind(y[take], d[take])
    identity <- diag(length(z))
    # Weighted QR on basis responses gives a direct, independent coefficient
    # map. Zero-weight rows remain available to evaluate the other window.
    main <- lm.wfit(cbind(1, z), cbind(response, z^2, identity), pmax(0, 1-abs(z)/h))
    pilot <- lm.wfit(cbind(1, z, z^2), cbind(response, identity), pmax(0, 1-abs(z)/b))
    intercept <- main$coefficients[1, ]
    curvature <- pilot$coefficients[3, ]
    weights <- intercept[-(1:3)]
    adjusted <- weights - intercept[3] * curvature[-(1:2)]
    list(point = intercept[1:2], bias = intercept[3] * curvature[1:2],
         v = crossprod(main$residuals[, 1:2] * weights),
         vbc = crossprod(pilot$residuals[, 1:2] * adjusted))
}

reference <- function(h, b, fuzzy) {
    left <- side(FALSE, h, b)
    right <- side(TRUE, h, b)
    jump <- right$point - left$point
    v <- left$v + right$v
    vbc <- left$vbc + right$vbc
    # Linearize the fuzzy ratio at its conventional first stage and use the
    # joint outcome and treatment covariance for both uncertainty estimates.
    estimate <- if (fuzzy) jump[1]/jump[2] else jump[1]
    gradient <- if (fuzzy) c(1, -estimate)/jump[2] else c(1, 0)
    corrected <- estimate - sum(gradient * (right$bias - left$bias))
    se <- sqrt(drop(t(gradient) %*% v %*% gradient))
    robust <- sqrt(drop(t(gradient) %*% vbc %*% gradient))
    list(id = paste(if (fuzzy) "fuzzy" else "sharp", h, b, sep = "_"),
         spec = list(cutoff = 0, bandwidth = h, bias_bandwidth = b, level = level),
         fuzzy = fuzzy, outcome_jump = jump[1],
         treatment_jump = if (fuzzy) jump[2] else NULL,
         treatment_std_error = if (fuzzy) sqrt(v[2, 2]) else NULL,
         weak_treatment = fuzzy && abs(jump[2]) <= critical * sqrt(v[2, 2]),
         estimate = estimate, std_error = se, bias_corrected = corrected, robust_std_error = robust,
         ci = estimate + c(-1, 1) * critical * se,
         robust_ci = corrected + c(-1, 1) * critical * robust)
}

cases <- list()
for (bw in list(c(3.5, 4.5), c(4.5, 3.5), c(4, 4))) {
    for (fuzzy in c(FALSE, TRUE)) {
        cases[[length(cases)+1]] <- reference(bw[1], bw[2], fuzzy)
    }
}
source_path <- "finstack-quant/econ/tests/golden/rd.R"
meta <- list(
    suite_id = "econ_rd", schema_version = 1L, status = "provisional",
    description = "Sharp and fuzzy discontinuities with narrower, wider and equal pilot windows",
    reference_source = list(name = "R stats::lm.wfit", version = as.character(getRversion()),
                            url = "https://rdpackages.github.io/references/Calonico-Cattaneo-Titiunik_2014_ECMA.pdf"),
    generated = list(at = "2026-12-13", by = "rd.R", command = paste("Rscript --vanilla", source_path),
                     environment = list(jsonlite = as.character(packageVersion("jsonlite")))),
    extra = list(source_md5 = unname(tools::md5sum(source_path)),
                 cross_check = "uv run --no-project --script finstack-quant/econ/tests/golden/rd_check.py",
                 sample = list(score = x, outcome = y, treatment = d),
                 p = 1L, q = 2L, kernel = "triangular", vce = "hc0", ties = "right",
                 abs_tolerance = 1e-10, rel_tolerance = 1e-8))
jsonlite::write_json(list(meta = meta, cases = cases), sub("[.]R$", ".json", source_path),
                     auto_unbox = TRUE, pretty = TRUE, digits = 16, null = "null")
