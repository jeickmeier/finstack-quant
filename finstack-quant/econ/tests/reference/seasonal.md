# Seasonal adjustment controls

Stage 10.3 covers D087 and E099 through `seasonal_adjustment` and
`seasonal_reconstruction`. P001 has partial coverage through the typed
adjustment inputs and results, serialization and schema examples. The
[production tests](../seasonal.rs) use explicit observations and frozen
targets. [seasonal.R](seasonal.R) is an offline generator run with base
R 4.6.1. The test binary and published packages require neither R nor
Census software.

## Regression and calendar

The quarterly example starts in 2018 Q1 and contains 24 observations.
The explicit model is a seasonal random walk with no ordinary difference,
no intercept and innovations of variance one. Its two forecast levels
are the last observed Q1 and Q2, 20 and 25. Chronological backcasts
use the first observed Q3 and Q4, 17 and 14. In estimation mode the
variance is re-estimated for each vintage. The level likelihood is
−41.98853619545. The log likelihood of transformed levels is
16.55771531226 before subtracting 59.83672526221 for the Jacobian
on the twenty scored observations. Automatic transformation therefore
chooses levels. Log inputs must be strictly positive. Log predictions
are conditional medians on the input scale.

Gregorian flow regressors follow tables 4.1 and 7.30 of the
[Census X-13ARIMA-SEATS reference manual](https://www2.census.gov/software/x-13arima-seats/x13as/unix-linux/documentation/docx13as.pdf).
The six weekday counts subtract Sundays. February uses actual length
less 28.25. The eight days before Easter Sunday 2024 all fell in March.
The published March and April means over 1600–2099 are 0.382 and
0.618. A unit Easter coefficient gives effects 0.618 and −0.618.
An independent check with Python's `datetime`, `calendar` and
`dateutil.easter` counts 1,528 and 2,472 such days respectively.
The combined monthly control uses weekday coefficients 1 through 6,
leap coefficient 2 and Easter coefficient 8. The calendar contributions
in February, March and April 2024 are 5.5, −5.056 and −1.944.
A pulse of 10, a permanent step of 8 and a temporary change of 6
with retention 0.5 begin in May, June and July.

Automatic intervention screening ranks absolute conditional innovation
scores for each available scored date. It refits after each inclusion.
The independent R regressions on isolated pulse, step and geometric
profiles give coefficients 32, 32 and 32.29546356208. Explicit
interventions are in coefficient order. Level shifts are restored to
trend, pulses and temporary changes to irregular. Calendar and seasonal
effects are removed from the adjusted series. An empty order list
compares the four models with one ordinary and one seasonal difference
and independently zero or one MA term per factor. On the 45-point
control, R `stats::arima` selects only the seasonal MA.

The first reference used R's integrated model on levels with default
diffuse initialization `kappa = 1e6`. It gave coefficient −0.66602665028
and AIC 110.1065130238. That likelihood approximates the initial levels
by a finite variance. The Rust exact likelihood conditions on the first
five levels and scores the remaining 40 ordinary and seasonal differences.
The offline script retains both runs. On those same 40 differences R's
stationary likelihood gives AIC 110.10594184626. Independent optimization
of the full 40 by 40 Toeplitz Gaussian covariance gives coefficient
−0.66604455137 and AIC 110.10594184625. The controls check all four
stationary likelihood scores and the direct covariance optimum with
the original 2e−5 tolerance.

With automatic differencing, the common d and D become upper bounds.
The regression-adjusted HEGY joint seasonal decision precedes level
KPSS tests. The zero-bandwidth KPSS statistic for the quarterly levels
is 1.59863657087, so a maximum ordinary difference of one is used when
the seasonal bound is zero. If transformations select different integration
orders, the likelihood comparison uses one-step Gaussian densities over
the common window implied by both upper bounds. Predictions in reverse
use the selected model with fixed dynamics.

## Extraction and revisions

The fixed symmetric X-11 filters use a centered annual average,
3×3 preliminary and 3×5 final seasonal filters, annual normalization
and five-term quarterly or thirteen-term monthly Henderson trends.
Eight years of backcasts and forecasts on each side supply every
symmetric window. Beyond the last complete centered annual average at
either end of the extension, the nearest complete average is retained.
A partial year there can create a spurious irregular even for exactly
repeating quarters. The R check uses separate `stats::filter` calls by
quarter and tabulated five-term Henderson weights. It checks additive
and log decompositions and repeats estimation after withholding the
last year. The first and last revised quarters change by −0.14017013
and 0.14404866. On the direct additive example, trend 20, seasonal 4
and irregular −1 produce 23 and adjusted 19. The multiplicative
control with trend 20, seasonal 4, irregular 0.75 and calendar 0.5
produces 30 and adjusted 15.

### Log-additive trend in levels

The [Census manual, section 7.19](https://www2.census.gov/software/x-13arima-seats/x13as/unix-linux/documentation/docx13ashtml.pdf#page=242)
describes the back-transformation bias in a trend computed on log data.
The [Thomson–Ozaki study](https://www.census.gov/library/working-papers/2002/adrm/thomson-01.html)
explains why separate component transformations can affect interpretation.
The 2026-12-30 executable replay isolated this effect after matching the
preliminary and final seasonal spans. Census SAVE table BCF exposes the
correction independently of the reported trend.

For log seasonal factors S and detrended log series D8, the correction is
a Henderson average of exp(S) multiplied by exp(mean((D8 − S)²)/2).
The average has length seven for quarterly data and 23 for monthly data.
The second moment includes the full extraction span, including any model
extensions. Multiplying the geometric trend by this factor and dividing
the preliminary irregular by the same factor preserves the seasonally
adjusted levels. Trend shifts and irregular interventions return after
this step. Additive extraction, forecast medians and SEATS retain their
own definitions.

The historical uncorrected R calculations remain in `seasonal.R`. They
gave 14.30803601176883 for the first quarterly trend and 0.9915663090490977
for the twentieth irregular. Those were geometric back-transformations.
The independent `log_x11` worksheet uses local cubic regressions and
ridge projections at the extended boundaries. Its corrected results
are 13.73038213734490 and 1.000415050547324 respectively. The first
correction factor is 0.9596273119561074. The Census BCF table gives
0.959627311956067. The last adjusted level remains 24.17729296390681.
For the separate 48-month control the first and last corrected trends
are 24.97289275960286 and 30.34886479920839. The filtered-level tolerance
remains 2e−12.

### Configurable filters

The optional X-11 specification selects a Henderson span from the
irregular-to-trend movement ratio and a seasonal span from the moving
seasonality ratio. The thresholds follow the
[trend selection documentation](https://cran.r-project.org/web/packages/publishTC/publishTC.pdf#page=33)
and [JDemetra seasonal filter procedure](https://jdemetra-new-documentation.netlify.app/m-x11-decomposition).
The quarterly control gives I/C of 0.474641 and an initial MSR of
3.370702. Withholding one year to resolve this ambiguous ratio gives
4.618201 and selects a 3×5 average. The monthly control selects 3×9
with a specified 23-term Henderson filter. Model-based extension for
the configurable spans reserves twelve years per side.

Asymmetric endpoints use minimum-revision weights. The independent R
control extrapolates missing ordinates by ridge regression, then applies
the complete average. It recovers Henderson weights from local cubic
regressions. The quarterly endpoint trend is 14.19579848459. For
seasonal filters the noise-to-slope ratio is 9.5, within the range
studied for [asymmetric seasonal averages](https://www.bundesbank.de/resource/blob/925522/080a44e1dbb0f9a7fa56ace6a456dc85/472B63F073F071307366337C94F8C870/2026-02-23-dkp-07-data.pdf#page=16).
The annual normalizer uses 3.5. These endpoint weights need not reproduce
the Census program's tabulated asymmetric filters.

With sigma limits, the preliminary B and C passes estimate local
irregular scales in five-year windows, re-estimate after excluding
extremes and interpolate weights between the limits. The SI correction
uses four full-weight same-season neighbors or the same-season mean.
The final D pass estimates components on corrected levels. In the
40-quarter control, observation 18 is 60, its weight is zero and the
published irregular is 31.86136627509. The R controls allow absolute
differences of 2e−11 for endpoints and 2e−10 for repeated weighting and
long moving averages because ridge and direct end weights accumulate
different floating-point errors.

SEATS splits the seasonal difference into a zero-frequency trend
factor and the remaining seasonal harmonics. It transfers the minimum
of each signal spectrum to the irregular, then applies finite-sample
conditional expectation with diffuse initial levels. The R control
identifies the split by QR fitting complex powers at 200 frequencies,
searches for minima on a 16,384-point grid with local refinement,
and solves the full stacked difference equations for signal levels.
For fixed ordinary and seasonal MA coefficients −0.5 and −0.6 the
canonical irregular variance shares are 0.34859375 quarterly and
0.36002596090 monthly. The quarterly pair −0.4 and 0.8 gives a
negative share and a diagnostic with no substituted extraction.

The absolute tolerances are 2e−12 for filtered levels, 2e−11 for
likelihoods, 1e−10 for linear regression, 2e−9 for the independent
spectral and finite-sample solves, and 2e−5 for nonlinear likelihood
optimization. These reflect different summation orders, matrix
factorizations and convergence rules.

## Boundaries

The [additional SEATS controls](seasonal_seats.md) cover AR poles,
deterministic terms and longer MA factors. Inadmissible decompositions
retain the fitted regression, predictions and failure diagnostic.
The [external executable comparison](x13.md) is separate from package
tests. The
[pinned Julia workflow](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/timeseries/seasonal_adjustment.md)
uses distinct extraction conventions, covered in the
[paired study](../../../../goldens/data/econ/julia/latent_extended.md).
