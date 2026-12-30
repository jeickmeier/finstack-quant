# Offline reference only. Use lm with an offset for the restricted pilot,
# refit the full pseudo-response, and form CR1 from a dense cluster indicator.
x <- 1:8
y <- c(1, 4, 3, 8, 9, 8, 10, 13)
groups <- c(4, -1, 4, 3, 0, -1, 3, 0)
g <- factor(groups)
X <- model.matrix(~ x)
Z <- model.matrix(~ g - 1)
B <- solve(crossprod(X), t(X))
cr1 <- function(fit) {
    scores <- B %*% (resid(fit) * Z)
    sqrt(diag(tcrossprod(scores)) * 4/3 * 7/6)[[2]]
}
fit <- lm(y ~ x)
grid <- c(0, 1, 1.5, 1.7, 2)
signs <- as.matrix(expand.grid(rep(list(c(-1, 1)), 4)))
fixed <- signs[c(1, 2, 4, 5, 9, 11), ]
webb <- rbind(c(-1, 2, 3, 1), c(3, -1, 1, -2), c(1, 1, -2, 3),
              c(-3, 2, -1, 3), c(-2, -3, 2, 1), c(2, -2, -3, -1))
study <- function(restricted, mode, codes) {
    weights <- if (mode == "webb") sign(codes) * sqrt(abs(codes)/2) else codes
    observed <- (coef(fit)[[2]] - grid) / cr1(fit)
    counts <- vapply(seq_along(grid), function(i) {
        b <- grid[i]
        pilot <- if (restricted) lm(y ~ 1 + offset(b*x)) else fit
        center <- if (restricted) b else coef(fit)[[2]]
        draws <- apply(weights, 1, function(w) {
            pseudo <- fitted(pilot) + resid(pilot) * w[as.integer(g)]
            refit <- lm(pseudo ~ x)
            (coef(refit)[[2]] - center) / cr1(refit)
        })
        sum(abs(draws) >= abs(observed[i]) - 64*.Machine$double.eps*max(1, abs(observed[i])))
    }, integer(1))
    p <- counts / nrow(weights)
    list(x = x, y = y, spec = list(names = I("x"), intercept = TRUE, clusters = groups,
         term = "x", nulls = grid, level = 0.75, restricted = restricted,
         weights = mode, draws = if (mode == "exact") list() else codes),
         estimate = coef(fit)[[2]], std_error = cr1(fit), statistics = observed,
         exceedances = counts, p_values = p, accepted = p > 0.25)
}
cases <- list()
for (restricted in c(TRUE, FALSE)) {
    cases <- c(cases, list(study(restricted, "exact", signs),
                          study(restricted, "rademacher", fixed), study(restricted, "webb", webb)))
}
path <- "finstack-quant/econ/tests/golden/wild.R"
meta <- list(suite_id = "econ_wild", description = "One-way wild cluster bootstrap with CR1",
    reference_source = list(name = "base R", version = as.character(getRversion())),
    generated = list(at = "2026-12-29", by = "wild.R", command = paste("Rscript --vanilla", path)),
    status = "provisional", schema_version = 1L,
    extra = list(source_md5 = unname(tools::md5sum(path)), abs_tolerance = 2e-12, rel_tolerance = 0))
jsonlite::write_json(list(meta = meta, cases = cases), sub("R$", "json", path),
                     auto_unbox = TRUE, pretty = TRUE, digits = 16)
