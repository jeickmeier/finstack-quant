# S8.1 · Group comparisons and association

Quant 0.11.0 development, 29 December 2026. The scope is the group
comparison portion of E048 and D184 in the
[2.1.0 diagnostic API](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/api/teststat.md).
The comparison source is R 4.6.1, independently of the Julia implementation.
Run `Rscript --vanilla finstack-quant/econ/tests/golden/comparisons.R` from
the repository root with jsonlite installed to prepare the fixed suite.
The tests read [the 31 cases](comparisons.json) directly.

## Sampling and inference

Use complete finite observations. Pair by position for paired t, two-sample
signed ranks and correlations. Positive differences mean first minus second.
Other groups are independent. The variance ratio divides the first sample
variance by the second. Variances use n − 1. All omnibus tests report upper
tails. Two-sided tests double the smaller inclusive tail, capped at one.
Confidence intervals are central, independently of the selected alternative.
No multiplicity adjustment is applied.

| Family | Specification and independent reference |
| --- | --- |
| Mean | [R t.test](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/t.test.html) for one sample, paired differences, equal variances and Welch with real degrees of freedom. The Python and WASM example uses the Welch case with means 4 and 6.8, standard error 2.28910462845192, df 6.76395526432478 and p 0.262158101985294. |
| One-way | [R oneway.test](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/oneway.test.html) with both variance assumptions. The Welch reference uses fractional denominator degrees of freedom. |
| Rank sums | [R wilcox.test](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/wilcox.test.html) for Mann–Whitney U and positive signed ranks. Subtract the null and remove zeros before ranking absolute differences. Use midranks for exact ties. Counts come from enumerating ranks by dynamic programming for at most 50 untied observations. Otherwise use the observed rank-score variance under random assignment or random signs and a half-unit continuity correction. |
| Omnibus scores | R kruskal.test and the group sum of squares from R anova on normal scores divided by their pooled sample variance. For van der Waerden use the inverse normal CDF of the pooled midrank divided by N + 1, then center the scores and account for ties in the observed variance. See [van der Waerden (1952)](https://search.r-project.org/CRAN/refmans/PMCMRplus/html/vanWaerdenTest.html). |
| Median | R chisq.test on independently tabulated counts without Yates correction. Include ties below or above, or drop them, as specified. Small-cell examples exercise the asymptotic calculation and provide no calibration guarantee. |
| Dispersion | R var.test, bartlett.test and equal-variance oneway.test on absolute deviations from group means (Levene) or medians (Brown–Forsythe). Siegel–Tukey assumes common location and uses the [smallest-first convention](https://search.r-project.org/CRAN/refmans/jmuOutlier/html/siegel.test.html). Assign ranks from alternate extremes in pairs after rank one. Average scores within ties and compare first-sample U. Smaller U corresponds to greater first-sample spread. The controls use manually assigned scores and R wilcox.test. |
| Association | [R cor.test](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/cor.test.html) for Pearson, Pearson on midranks for the Spearman t approximation, and Kendall tau-b. Report the coefficient itself. Pearson intervals use Fisher z for more than three pairs. Kendall uses the permutation distribution of concordant counts for at most 30 untied pairs, otherwise a tie-adjusted normal law without continuity correction. |

## Acceptance

Compare law, tie runs, exclusions, correction choice and availability of
degrees of freedom exactly. Absolute tolerance 2e−12 covers rounding in
the independent reference distributions and inverse CDFs for these small,
well-conditioned controls. The high-offset cases use exact translations
of adjacent binary64 integers to obtain the corresponding R statistics.
They check contrasts and classification where rounding a physical mean
or median to one binary64 number would change the answer. Reject
non-finite or insufficient observations, invalid pairing, undefined
variance and incompatible hypotheses. The Rust, Python and Node tests
use the full reference suite. Browser coverage is limited to the shared
Welch example and its invalid input.
