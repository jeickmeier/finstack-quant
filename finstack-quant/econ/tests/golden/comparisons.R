# Offline R references, never called by tests. All samples are original.
x <- c(1, 2, 4, 5, 8)
y <- c(2, 4, 6, 9, 13)
z <- c(0, 2, 4, 4, 6, 7)
pair <- list(x, y)
groups <- list(x, y, z)
sample <- unlist(groups)
group <- factor(rep(1:3, lengths(groups)))
u <- c(1, 1, 2, 4, 5, 6, 6, 8)
v <- c(8, 6, 8, 7, 4, 8, 5, 4)
a <- c(1, 3, 6, 9, 10)
b <- c(2, 4, 5)
d <- c(1, 0, -2, -2, 3, 3, 4)
e <- c(-1, 2, 3, 4, 5, 6)
k <- c(6, 4, 5, 3, 1, 2)
case <- function(method, groups, law, ref, ..., statistic = ref$statistic[[1]],
                 ties = list(), excluded = 0L, continuity = FALSE, interval = NULL) {
    list(spec = list(method = method, groups = groups, ...), law = law,
         statistic = statistic, p_value = ref$p.value, ties = ties, excluded = excluded,
         continuity_correction = continuity, interval = interval,
         df = if (!is.null(ref$parameter)) ref$parameter[[1]],
         denominator_df = if (length(ref$parameter) == 2) ref$parameter[[2]])
}
welch <- t.test(x, y)
pearson <- cor.test(u, v)
# Use the sums of squares table of a linear model on normal scores.
scores <- qnorm(rank(sample) / 17)
ss <- anova(lm(scores ~ group))
normal_stat <- ss[["Sum Sq"]][1] / var(scores)
normal_test <- list(statistic = normal_stat, parameter = 2,
                    p.value = pchisq(normal_stat, 2, lower.tail = FALSE))
# Median is four. Below, above and discard conventions give separate tables.
mood <- function(low, high) {
    # Small cells here intentionally exercise the reported asymptotic statistic.
    suppressWarnings(chisq.test(rbind(low, high), correct = FALSE))
}
# For the sorted union of a and b the outside-in scores are 1,4,5,8,7,6,3,2.
st <- wilcox.test(c(1, 5, 6, 3, 2), c(4, 8, 7), exact = TRUE)
# Tied observations at positions four and five pool scores eight and seven.
st_tied <- wilcox.test(c(1, 5, 7.5, 3, 2), c(4, 7.5, 6), exact = FALSE)
# Adjacent representable integers. Obtain invariant location statistics on
# the exact translations [0,1] and [1,2] to avoid rounding a physical mean.
large <- list(c(4503599627370496, 4503599627370497), c(4503599627370497, 4503599627370498))
mt <- list(c(3L, 4L, 2L))
ct <- list(c(2L, 2L), c(2L, 3L))
cases <- list(
    case("one_sample_t", list(x), "student_t", t.test(x, mu = 2, alternative = "greater"),
         null = 2, alternative = "greater"),
    case("paired_t", pair, "student_t", t.test(x, y, paired = TRUE)),
    case("pooled_t", list(x, z), "student_t", t.test(x, z, var.equal = TRUE)),
    case("welch_t", pair, "student_t", welch, interval = as.numeric(welch$conf.int)),
    case("anova", groups, "fisher_f", oneway.test(sample ~ group, var.equal = TRUE)),
    case("welch_anova", groups, "fisher_f", oneway.test(sample ~ group)),
    case("mann_whitney", pair, "normal", wilcox.test(x, y, exact = FALSE),
         ties = list(c(2L, 2L)), continuity = TRUE),
    case("mann_whitney", list(a, b), "exact",
         wilcox.test(a, b, alternative = "greater", exact = TRUE), alternative = "greater", ties = list(integer())),
    case("wilcoxon", pair, "normal", wilcox.test(x, y, paired = TRUE, exact = FALSE),
         ties = list(I(2L)), continuity = TRUE),
    case("wilcoxon", list(d), "normal", wilcox.test(d, exact = FALSE),
         ties = list(c(2L, 2L)), excluded = 1L, continuity = TRUE),
    case("wilcoxon", list(e), "exact", wilcox.test(e, exact = TRUE), ties = list(integer())),
    case("kruskal_wallis", groups, "chi_squared", kruskal.test(groups), ties = mt),
    case("van_der_waerden", groups, "chi_squared", normal_test, ties = mt),
    case("median", groups, "chi_squared", mood(c(3, 2, 4), c(2, 3, 2)), ties = list(I(4L))),
    case("median", groups, "chi_squared", mood(c(2, 1, 2), c(3, 4, 4)),
         median_ties = "above", ties = list(I(4L))),
    case("median", groups, "chi_squared", mood(c(2, 1, 2), c(2, 3, 2)),
         median_ties = "discard", ties = list(I(4L)), excluded = 4L),
    case("variance_ratio", list(x, z), "fisher_f", var.test(x, z)),
    case("variance_ratio", pair, "fisher_f", var.test(x, y, alternative = "less"), alternative = "less"),
    case("bartlett", groups, "chi_squared", bartlett.test(groups)),
    case("levene", groups, "fisher_f",
         oneway.test(abs(sample - ave(sample, group)) ~ group, var.equal = TRUE)),
    case("brown_forsythe", groups, "fisher_f",
         oneway.test(abs(sample - ave(sample, group, FUN = median)) ~ group, var.equal = TRUE)),
    case("siegel_tukey", list(a, b), "exact", st, ties = list(integer())),
    case("pearson", list(u, v), "student_t", pearson, statistic = pearson$estimate[[1]],
         interval = as.numeric(pearson$conf.int)),
    # Spearman with a Student approximation is Pearson correlation of midranks.
    case("spearman", list(u, v), "student_t", cor.test(rank(u), rank(v)),
         statistic = cor(u, v, method = "spearman"), ties = ct),
    case("kendall", list(u, v), "normal", cor.test(u, v, method = "kendall", exact = FALSE),
         statistic = cor(u, v, method = "kendall"), ties = ct),
    case("kendall", list(e, k), "exact",
         cor.test(e, k, method = "kendall", exact = TRUE, alternative = "less"),
         alternative = "less", statistic = cor(e, k, method = "kendall"),
         ties = list(integer(), integer())),
    case("siegel_tukey", list(c(1, 3, 4, 9, 10), c(2, 4, 6)), "normal", st_tied,
         ties = list(I(2L)), continuity = TRUE),
    case("pooled_t", large, "student_t", t.test(c(0, 1), c(1, 2), var.equal = TRUE)),
    case("anova", large, "fisher_f",
         oneway.test(c(0, 1, 1, 2) ~ factor(c(1, 1, 2, 2)), var.equal = TRUE)),
    case("one_sample_t", large[1], "student_t", t.test(c(0, 1)), null = 4503599627370496),
    case("median", list(c(4503599627370496, 4503599627370496),
                        c(4503599627370497, 4503599627370497)), "chi_squared",
         mood(c(2, 0), c(0, 2)), median_ties = "discard", ties = list(I(0L)))
)
path <- "finstack-quant/econ/tests/golden/comparisons.R"
meta <- list(suite_id = "econ_comparisons", description = "Group and association tests",
    reference_source = list(name = "base R stats", version = as.character(getRversion())),
    generated = list(at = "2026-12-29", by = "comparisons.R", command = paste("Rscript --vanilla", path)),
    status = "provisional", schema_version = 1L,
    extra = list(source_md5 = unname(tools::md5sum(path)), abs_tolerance = 2e-12, rel_tolerance = 0))
jsonlite::write_json(list(meta = meta, cases = cases), sub("R$", "json", path),
                     auto_unbox = TRUE, pretty = TRUE, digits = 16, null = "null")
