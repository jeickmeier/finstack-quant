# S9.2 · Ordinary, seasonal and break unit-root tests

This covers the univariate families in D040, D041 and E043 and the
corresponding parts of E041, E045 and E049. Panel roots, bubbles and
cointegration have separate owners. The [Rust fixtures](../roots.rs)
exercise the same entry point as Python `unit_root` and JS `unitRoot`.
All calculations used to prepare the reference values below ran offline.

## Conventions and decision rule

The sample contains complete equally spaced levels, in chronological order.
Periods are consecutive signed integers. A break date denotes the first
affected row. Effective dates refer to the last estimating regression after
dropping the differencing and lag prefix. No observations are imputed.
The test refuses singular designs, negligible residual variation and invalid
trim, lag, date, bandwidth, seasonal or simulation settings.

For AIC and BIC, compare lag orders from zero through the requested maximum
on the common window. Use the number of effective rows times log residual
mean square with penalties 2 or log row count per fitted coefficient. Report
differences from the minimum, choose the lower order on ties and refit on
all rows available at the selected order. Search after GLS detrending in
the efficient tests and on the seasonal equation in HEGY. Break and
Fourier ADF families first select lags on the no-shift ADF regression.
Otherwise the lag count is fixed. Bartlett long-run variances divide by
the effective sample size and use all lags through the supplied bandwidth
with no prewhitening or extra centering.

Every probability and critical value in this operation uses an independent
Gaussian null simulation with the input length, zero prehistory, stream
zero and the supplied PCG seed. The draws are iid for KPSS, integrated
once for ordinary root tests, and integrated at the seasonal lag for HEGY.
There is no drift, level shift, slope change or periodic mean in the
simulated null. Each draw repeats lag, break and frequency selection.
For B simulations the inclusive tail count plus one is divided by B + 1.
At level α the critical value is the floor of α(B + 1) ranked observations
from the selected tail, with strict rejection beyond the threshold. No
interpolation or extrapolation beyond a table is needed. The smallest
attainable probability is 1/(B + 1).

The decisions are marginal. HEGY calibrates under the joint seasonal
null. Null size with nonzero nuisance shifts, partial seasonal roots,
serially correlated or heteroskedastic shocks is unverified. The separate
fixed-order ADF and KPSS operations retain their original tabulated or
response-surface references and probability bounds.

## Deterministic numerical controls

Use levels [2, 1, 3, 2, 4, 5, 3, 4, 2, 5, 4, 7, 8, 8, 3, 6, 2, 1, 3, 1, 3, 6, 4, 2].
Unless stated otherwise, use a constant, one lagged change, bandwidth two
instead of change lags for PP and KPSS, seed 107, significance 0.05 and
39 draws. These short simulations test routing. The larger simulations
below test calibration. Numeric tolerances are absolute, 2e−12 for simple
regressions, 2e−11 for repeated projections and 2e−10 for the 26-column
monthly design with nine residual degrees of freedom. Discrete dates,
order, frequency and tail labels are exact.

[arch 9.0.0](https://arch.readthedocs.io/en/stable/unitroot/unitroot.html)
gave ADF −2.332752699204124, trend KPSS 0.1318078942850803,
PP Z-tau −3.02977858983714 and Z-rho −13.866948749973574.
For the first twelve levels the two PP references are −1.6822140550780356
and −7.463144886868937. PP uses the lagged-level regression residuals
without demeaning, the residual degrees of freedom for the slope standard
error and the effective row count for the short variance.

With no deterministic terms and four candidate difference lags, R 4.6.1
lm on a common 19-row embedded matrix gave relative AIC scores
[0.1359178116116055, 0, 1.880657535983005, 3.6070946749368034,
5.35701139965343] and relative BIC scores [0, 0.8085211675548294,
3.633617682704269, 6.304493800824517, 8.998849504707579].
The corresponding arch refits at one lag and zero lags respectively
gave −0.7284287458899372 and −1.2893674859611994.

For [ERS and Ng–Perron](https://eviews.com/help/content/advtimeser-Unit_Root_Testing.html),
R formed a lower bidiagonal quasi-differencing matrix with diagonal one
and subdiagonal minus the local root. The local root is 1 + c/T with
c = −7 for level and −13.5 for trend. Preserve the initial row. Regress
the transformed levels on the transformed deterministic terms and remove
the estimated terms from the original levels. Fit a no-intercept ADF
on the residuals. Divide the residual mean square by the squared
complement of the sum of lagged-change coefficients for the AR spectrum
at zero. The ERS numerator is the local transformed RSS less the local
root times unit-root transformed RSS. Ng–Perron uses all T−1 lagged
detrended levels divided in squared sum by T² and the squared terminal
level divided by T. The terminal multipliers in MPT are −c and 1−c.

| Terms | DF-GLS (arch) | ERS | MZ-alpha | MZ-t | MSB | MPT |
|---|---:|---:|---:|---:|---:|---:|
| Constant | −2.1261322182022675 | 3.888726322125928 | −7.112938604201659 | −1.8653680321473498 | 0.2622499835785824 | 3.5212793392801998 |
| Trend | −2.2442699866621743 | 12.22238446166973 | −7.67304639085567 | −1.9050531800780737 | 0.2482785953631683 | 12.017768150235595 |

## Seasonal tests

The [HEGY](https://cran.r-project.org/web/packages/uroot/refman/uroot.html)
design regresses a seasonal difference on the real Fourier basis of the
preceding cycle, lagged seasonal differences and deterministic terms.
R lm with explicit quarterly lag polynomials and nested anova comparisons
gave zero-frequency t −2.3226323784825293, first pair F 5.676125525425743,
Nyquist t −1.5550990680194132, seasonal F 4.812593713224668 and all-root
F 5.853604968701259. The two real-root t statistics reject to the left.
Conjugate pairs and joint restrictions reject to the right.

For a trend and seasonal dummies, append [7, 5, 9, 11, 13, 5, 3, 2, 0, 4,
2, 7, 1, 8, 5, 3, 1, 9, 2, 0, 1, 3, 4, 6]. R fft on each lag window
and lm with a seasonal factor gave monthly zero-frequency t
−0.7140137272574366, pair F statistics [3.108176978734578,
2.800470125722426, 3.628348105410006, 2.960516658365979,
6.597168810117473], Nyquist t −3.4723834404451632, seasonal F
4.875344268244902 and all-root F 4.907623376153996. With a three-period
cycle there is no Nyquist root. The corresponding zero-frequency t,
pair F and joint F are −3.251931532004733, 15.88932901592745 and
16.90939240641104.

## Unknown shifts and Fourier alternatives

Use a trend, period labels 1990–2013 and 20% trimming, rounded up to five
rows in every segment. R combn and lm enumerated all 15 single dates and
55 ordered admissible pairs. A level term steps up at the first affected
row. A trend change adds one there and increases by one per row thereafter.
For [minimum LM](https://ideas.repec.org/a/tpr/restat/v85y2003i4p1082-1089.html)
first regress changes on differenced deterministic terms. Accumulate
the residuals from zero, then regress changes on the lagged accumulation,
the differenced terms and lagged residuals. All scans minimize the t ratio
on the lagged level or accumulated state. arch independently confirmed
the Zivot–Andrews level and combined cases.

| Method | Shift | First affected periods | Minimum t |
|---|---|---|---:|
| Zivot–Andrews | Level | 2006 | −4.229991001167154 |
| Zivot–Andrews | Both | 2006 | −3.9761451304815423 |
| Two-break ADF | Level | 2001, 2006 | −5.07420059825554 |
| Two-break ADF | Slope | 2004, 2009 | −4.18779973497015 |
| Two-break ADF | Both | 2001, 2006 | −4.52332499733722 |
| LM | None | None | −2.332752699204124 |
| LM | Level | 2006 | −3.17352202325719 |
| LM | Slope | 2000 | −2.7410390979978 |
| LM | Both | 2001, 2007 | −4.26077161940728 |

[Fourier ADF](https://www.time-series.net/yahoo_site_admin/assets/docs/Enders_Lee_DF_Fourier_tests_Final_version_March_5_2012.40131805.pdf)
adds a sine and cosine at one frequency to the change regression.
[Fourier KPSS](https://time-series.net/assets/docs/Becker_enders_lee.4164735.pdf)
removes the pair from levels along with the specified deterministics.
Searching one through four integer cycles by minimum RSS selected three
in both R regressions. Trend ADF gave −1.6743724795982615 and constant
KPSS gave 0.1703699007158505. Fixing one cycle gave KPSS
0.07300764259386999. At three cycles the nested R anova F statistics
for jointly excluding the sine and cosine were 2.823154165314355 for
ADF and 4.374229329561552 for KPSS. The right-tail calibration for these
auxiliary tests uses the same null process with no periodic terms and
repeats frequency selection.

## Independent calibration controls

For PP, 100,000 length-24 cumulative sums of R Gaussian innovations at
seed 883014 gave empirical left-tail probabilities 0.04955 and 0.02745.
The 5% quantiles were −3.025954314872207 and −12.21447922988795.
With 9,999 PCG draws, allow 0.015 and 0.012 for the respective probabilities,
covering six combined Monte Carlo standard errors. The R 4.5%–5.5%
quantile spreads were 0.0975 and 0.5673. The corresponding local density
estimates motivate critical-value tolerances of 0.20 and 1.1. Z-rho
must reject. Z-tau sits too near the threshold for a discrete decision
comparison between independent streams.

For the probability endpoints, arch ADF with a constant and no lags
on [1, −1, 1, −1, 1, −1, 1, −1, 1, −1, 1, −0.99] gives
−2169.9771469261627. For [1, 2, 4, 8, 16, 32, 64, 128, 256, 512,
1024, 2047] it gives 6462.265937248921. Both designs are deliberately
near-exact AR fits, so the t statistics have a 2e−7 absolute comparison
tolerance. They exercise the extreme simulated ranks, including exact
rejection at the minimum attainable probability 0.025 for 39 replicates.

The [repeated-sample file](../data/roots.csv) was prepared with R 4.6.1,
set.seed(291209), drawing 16 independent standard normals and one
sample.int(2e9, 1) simulation seed per row for 100 rows. Each row stores
the seed, the 16 draws, their cumulative sum and their lag-four recursive
integration from zero. Different methods share the same innovations within
a row. No sample construction occurs during the test. For each family
use 39 simulations per sample and nominal size 10%. The predeclared
binomial acceptance interval is 1 through 23 rejections from R qbinom
at 0.00005 and 0.99995 for 100 trials at probability 0.10.
Check KPSS on stationary data, PP, BIC-selected ADF and frequency-selected
Fourier ADF on random walks, and the HEGY zero-frequency statistic on
seasonal walks. This measures repeated-sample null size under the stated
Gaussian design only.
