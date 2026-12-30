# Generalized factor bandwidth and dynamic rank controls

D103 and E068 extend the [dynamic factor controls](generalized_factors.md).
The [offline R script](factor_selection.R) uses R 4.6.1, the existing
independent full complex DFT and LAPACK decomposition. Run
`Rscript --vanilla finstack-quant/econ/tests/reference/factor_selection.R`
from the workspace root. Tests use the explicit input panel and frozen
results. The absolute tolerance of 2e-10 matches the underlying spectral
projection tests and allows for different eigensolvers and whitening.

## Spectral and local time bandwidths

With `bandwidth = 0`, choose the maximum Bartlett lag separately for
each transformed estimation window of length W. The reference rule
`floor(4 (W / 100)^(2/9))` follows the
[standard Bartlett default](https://www.statsmodels.org/stable/generated/statsmodels.stats.sandwich_covariance.cov_hac.html).
Require a positive lag below W. Each window of five through eight rows
in the reference panel gives lag two. The ordinary fixed positive
bandwidth remains available.

For a data-driven rectangular time kernel supply at least two distinct
`auto_window` lengths of at least three transformed rows. The longest
length M sets the initial training period. Compare one-step common
forecasts over the next floor(sqrt(M)) dates using rolling origins.
Each projection uses only rows preceding its target. Evaluate squared
forecast errors over all observed target cells. If standardized,
divide each error by the corresponding series population deviation
in the first M training rows, fixed across candidates. For integrated
panels work in first differences, dropping target cells with either
endpoint absent. All candidate fits need identified components and
room for a one-step projection after the specified history.

The lowest mean squared error wins, with exact ties going to the
shorter window. The pilot is excluded from output. Estimate all later
endpoints with the same selected span. For integrated data the final
pilot level anchors the reported path. The choice uses only the pilot,
so a subsequent revision leaves the winner and earlier endpoints
unchanged when the required earlier observations are unchanged.

The complete panel scores on dates 9 and 10 are 1.332495825578416,
1.488748092017915, 1.106133585302414 and 1.147154236365907 for spans
5 through 8. Span 7 wins. Omitting series four on date 9 yields scores
0.9544808987339022, 1.3649224886519256 and 1.3468866874251508 for spans
6 through 8. Span 6 wins. Differencing gives scores 2.238419393709616
and 1.985140362228762 for spans 6 and 7 over transformed dates 8 and 9.
Each case emits original dates 11 and 12.

## Complex spectral edge cutoffs

The built-in test uses [Onatski (2008), Table 1](https://doi.org/10.1214/07-AAP454)
for the maximum of consecutive spacing ratios of the joint type-two
Tracy–Widom edge. [Onatski (2009)](https://doi.org/10.3982/ECTA6964)
applies the statistic to a prespecified interior spectral frequency.
The table column equals the upper alternative rank minus the null rank.
Choose upper-tail sizes 0.10, 0.05 or 0.01 and one through eight
alternatives. Other calibrations require an explicit positive cutoff.
Exactly one of size and explicit cutoff is required. These tabulated
quantiles approximate an asymptotic law. They do not establish
finite-panel size or control searches over multiple frequencies.

The R reference for the final eight rows gives adjacent spacing ratios
4.3429388260926425 and 0.6530914418328152 at 0.2 cycles per period.
The width-one test rejects at 10 percent and does not reject at
5 percent. For width two, the same maximum exceeds the 10 percent
cutoff and falls below the 1 percent cutoff. Tests check the cutoffs
and strict exceedance decisions separately.
