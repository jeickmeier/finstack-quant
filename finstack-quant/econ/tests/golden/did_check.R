# Independent optional check of golden/did.json against Callaway and Sant'Anna.
# Run from the Quant workspace root with Rscript --vanilla and a temporary library
# containing did, DRDID and jsonlite. No packages are installed by this script.
#   R_LIBS_USER="$lib" Rscript --vanilla finstack-quant/econ/tests/golden/did_check.R
# Public methods: https://bcallaway11.github.io/did/reference/att_gt.html
#                 https://bcallaway11.github.io/did/reference/aggte.html
#
# 2026-12-13 reference run: R 4.6.1, did 2.5.1, DRDID 1.4.1, jsonlite 2.0.0.
# Simple ATT 7.616279069767440, standard error 0.930142118128345.
# Maximum absolute differences from the base-R fixture across all 14 estimates:
# estimates 4.62e-14, SE 1.78e-10, joint covariance 2.65e-10, limits 3.48e-10.
# The small inference differences include numerical case-weight differentiation
# in did.R. The package comparison uses the reported analytic influences.
versions <- vapply(c("did", "DRDID", "jsonlite"), function(pkg) {
    as.character(packageVersion(pkg))
}, character(1))
print(c(R = as.character(getRversion()), versions))
suite <- jsonlite::read_json("finstack-quant/econ/tests/golden/did.json",
                             simplifyVector = FALSE)
stopifnot(identical(suite$meta$suite_id, "econ_did"), length(suite$cases) == 1)
case <- suite$cases[[1]]
df <- data.frame(y = unlist(case$y), period = unlist(case$spec$periods),
                 entity = unlist(case$spec$entities), treated = unlist(case$treated))
# In the R package, cohort = 0 means never treated.
df$cohort <- ave(seq_len(nrow(df)), df$entity, FUN = function(i) {
    if (any(df$treated[i])) min(df$period[i][df$treated[i]]) else 0L
})
stopifnot(all(df$treated == (df$cohort > 0 & df$period >= df$cohort)))
# Every non-reference interval in this fixture requires replicated controls
# and replicated adoption cohorts. Count entities once, regardless of periods.
groups <- df$cohort[!duplicated(df$entity)]
stopifnot(any(groups == 0), all(table(groups) >= 2))
alpha <- 1 - case$spec$level
m <- did::att_gt(yname = "y", tname = "period", idname = "entity",
                 gname = "cohort", xformla = ~1, data = df,
                 panel = TRUE, allow_unbalanced_panel = FALSE,
                 control_group = "nevertreated", base_period = "universal",
                 anticipation = 0, est_method = "dr", alp = alpha,
                 bstrap = FALSE, cband = FALSE, compute_inffunc = TRUE)
s <- did::aggte(m, type = "simple", bstrap = FALSE, cband = FALSE, alp = alpha)
d <- did::aggte(m, type = "dynamic", bstrap = FALSE, cband = FALSE, alp = alpha)

labels <- c(sprintf("cell(%d,%d)", m$group, m$t),
            sprintf("event(%d)", d$egt), "simple")
stopifnot(identical(labels, unlist(case$labels)), length(labels) == 14, m$n == 31)
estimates <- c(m$att, d$att.egt, s$overall.att)
se <- c(m$se, d$se.egt, s$overall.se)
influence <- cbind(as.matrix(m$inffunc), d$inf.function$dynamic.inf.func.e,
                   s$inf.function$simple.att)
stopifnot(nrow(influence) == m$n, ncol(influence) == length(labels))
covariance <- crossprod(influence) / m$n^2

# did reports NA standard errors on normalized references. Verify their
# deterministic zero estimates and influence columns before mapping to zero.
baseline <- c(m$t == m$group - 1, d$egt == -1, FALSE)
stopifnot(identical(is.na(se), baseline), all(estimates[baseline] == 0),
          all(influence[, baseline] == 0))
se[baseline] <- 0
stopifnot(max(abs(sqrt(diag(covariance)) - se)) < 1e-12)
radius <- qnorm(1 - alpha / 2) * se

compare <- function(actual, expected) {
    stopifnot(identical(dim(actual), dim(expected)), length(actual) == length(expected))
    max(abs(actual - expected))
}
errors <- c(
    estimates = compare(estimates, unlist(case$estimates)),
    std_errors = compare(se, unlist(case$std_errors)),
    covariance = compare(covariance, do.call(rbind, lapply(case$covariance, unlist))),
    lower = compare(estimates - radius, unlist(case$lower)),
    upper = compare(estimates + radius, unlist(case$upper))
)
print(c(simple = s$overall.att, std_error = s$overall.se), digits = 16)
print(errors, digits = 10)
stopifnot(max(errors) <= suite$meta$extra$abs_tolerance)
