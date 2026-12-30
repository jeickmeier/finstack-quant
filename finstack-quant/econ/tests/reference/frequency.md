# Stage 9.1 · Spectral tests and long-run covariance

D033, D038, D039, E078 and E097. Quant 0.11.0 development targets
[MacroEconometricModels.jl v2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The [Rust controls](../frequency.rs) compare the public methods with fixed
values from [frequency.R](frequency.R) using base R 4.6.1. Run the worksheet
offline using `Rscript finstack-quant/econ/tests/reference/frequency.R`.
Expect absolute errors below 2e−12 on these small, well-conditioned cases.
This allows for the direct Fourier sums versus the R FFT, distinct QR/SVD
paths, and the evaluation of the Kolmogorov distribution. Check integer
labels, masks, dimensions, and rejection cases exactly.

## D038 and D039 · Response and autoregressive spectra

At frequency f in cycles per observation let z = exp(−2πif).
The linear response is B(z)/(1−Σφⱼzʲ). The numerator starts at lag
zero. The upper grid endpoint is 0.5. Report magnitude and phase in
radians. For white driving noise multiply its variance by squared gain.
These are two-sided densities evaluated at nonnegative frequencies.
Do not double them or compare them directly to the
[one-sided powers per Fourier bin](spectrum.md).
Reject unstable denominators. When polynomial cancellation brings the
numerator within eight machine epsilons times its length times the sum
of absolute coefficients, report zero gain and unavailable phase.
Treat an equally unresolved denominator as a failure.

The fitted model uses conditional least squares with a fixed positive
AR order. Discard that number of initial rows and estimate the variance
by dividing innovation sum of squares by the remaining row count. Only
the centered process contributes to its spectrum. Compare the AR(2)
with R `lm` and direct complex evaluation. Conditional estimates differ
from the Yule–Walker defaults in
[R spec.ar](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/spec.ar.html).
For the four-equation no-constant example with observations 1, 1, 0, 1,
0.5, the slope is 0.5 and the conditional innovation variance is 0.375.
For an AR(1) with feedback 0.5 and unit white-noise variance the endpoint
densities are 4 and 4/9.

The [spectral reference](https://api.friedman.jp/MacroEconometricModels.jl/dev/timeseries/spectral_density/)
also lists Burg autoregression. This is a moving scope reference.
For that method, compare the forward and backward prediction recursion with
[R ar.burg](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/ar.html)
using recursive variance (`var.method=1`). Initialize variance with the
demeaned mean square. Multiply by one minus the squared reflection
coefficient at each step. Select the smallest minimizing order by comparing
n log(variance) + 2p for p from zero through the requested maximum. On the
twelve observations, AIC selects order three whereas fixing order four
gives lower innovation variance. Check both densities against `spec.ar`.

The [filter catalogue](https://api.friedman.jp/MacroEconometricModels.jl/stable/timeseries/bandpass_filters/)
motivates three additional response controls. Use the infinite-history
HP trend response 1/(1+λ|1−z|⁴) and its cycle complement. The finite
Baxter–King response uses the [time-domain weights](filters.md) symmetrically,
with signed real response and phase π for a negative value. The Hamilton
benchmark uses 1−zʰ. It represents horizon differencing alone, independent
of sample-specific fitted prediction coefficients. No phase is assigned
at a zero of the transfer function.

## D033 · Circular historical reconstruction

Keep both conjugate bins for each retained positive frequency below
Nyquist. Keep DC and even-length Nyquist only once. Cutoffs include both
endpoints. Check the nine-point case against the R FFT and inverse FFT.
For 2, 3, 2, 1 the quarter-cycle component is 0, 1, 0, −1 and the
remainder is the level two. Require consecutive periods and at least one
retained bin. Full-sample periodic extension uses future rows. It is
unsuitable for real-time signals.

## D039 and E097 · Gaussian white-noise tests

Use m = floor((n−1)/2) interior frequencies, with no taper, padding,
smoothing or fitted trend. Exclude both the zero frequency and even-length
Nyquist. Under independent Gaussian noise, the resulting ordinates are
independent exponentials with a common scale. Dividing by their sum yields
uniform simplex spacings. Reject samples without positive interior power.

* [Fisher's g](https://fisher.stats.uwo.ca/faculty/aim/epubs/mhts/rmts.pdf#page=50)
  is the largest spacing. The exact upper tail adds alternating
  binomial(m,j) × (1−jg)^(m−1) over positive j with jg below one.
  When the initial term exceeds one, evaluate the complement as the
  nonnegative simplex slice volume. Set x = 1/g. The density Bₘ of a
  sum of m independent uniform draws gives the volume fraction
  (m−1)! Bₘ(x)/x^(m−1). Substitution into the cardinal spline recurrence
  yields the positive update in the estimator. The 13-row impulse pair
  tests this branch against the R alternating sum. Values below minimum
  representable probability can round to zero.
* [Bartlett's test](https://support.sas.com/documentation/cdl/en/etsug/63939/HTML/default/etsug_spectra_sect014.htm)
  uses the first m−1 cumulative spacings as uniform order statistics.
  Report the two-sided Kolmogorov distance, evaluating both sides of each
  jump. Apply the asymptotic Brownian bridge survival function to the
  distance times √(m−1), using the same law as R `ks.test(..., exact=FALSE)`.
  This asymptotic approximation can be inaccurate for small m.
* Separately report the spectral reference's uniform grid convention.
  Compare cumulative power at j with j/m. Evaluate the asymptotic bridge
  at √m times this maximum absolute deviation. Keep this convention distinct
  from testing the m−1 uniform order statistics. For the tied example the
  grid distance is 1/6, while the jump-based distance is 1/2.
* The eight observations 1, 0, 0, 0, −1, 0, 0, 0 have equal power in
  bins one and three and no other power. The first maximum is bin one.
  Fisher's g is 0.5, its exact upper tail is 0.75, and the cumulative
  fractions 0.5 and 0.5 yield Kolmogorov distance 0.5.

### Precision of the R reference

The initial nine-row and tied-peak checks exposed a precision limit in
R 4.6.1. Its `stats:::pkolmogorov_two_asymp` passes a series tolerance of
1e−6, coarser than the 2e−12 comparison threshold. The worksheet reports
those observations and independently evaluates the same registered
`C_pkolmogorov_two_limit` routine with series tolerance 1e−15. The latter
values supply both the jump and grid probability controls.

| Sample | Default R jump probability | Higher precision R jump probability |
| --- | ---: | ---: |
| Nine rows | 0.53424433314258324 | 0.53424421515631737 |
| Eight rows with tied peaks | 0.69937419993527605 | 0.69937419913101539 |
| Thirteen rows | 0.93429307215419399 | 0.93429307215419388 |

As an additional offline check, summing 80 terms of the alternating
Kolmogorov survival series at 60 decimal digits reproduced all six
high-precision probabilities within 3e−16. For distance D and sample
size r, term j starts at j = 1 and equals 2(−1)^(j−1) exp(−2rj²D²).

## E078 · Long-run covariance

Use the same exact-pair [calendar lag windows](2026-12-29-time-series.md)
as HAC inference. Follow [Andrews and Monahan (1992)](https://doi.org/10.2307/2951574)
for the idea of autoregressive filtering and recoloring.
When requested, subtract column means using all rows before fitting a
VAR(1) without intercept. Drop the first row, compute the kernel covariance
of the uncentered innovations, and apply (I−A)⁻¹ on the left and its
transpose on the right. Solve twice with the same full-rank factorization.
Use effective row count, effective row count minus one, or the unnormalized
sum throughout. This divisor choice is independent of centering.
For the scalar AR(1) observations above, zero bandwidth and the rows
divisor give a recolored estimate of 1.5.

The bivariate reference uses `lm.fit`, dense Bartlett pair weights, and
`solve` under the same convention. Test all four kernels at zero bandwidth
on raw scores. Preserve exact calendar differences on gapped data without
prewhitening. Reject gaps under VAR(1), deficient fits, singular innovation
covariances, and unstable companion roots. No positive semidefinite
projection or automatic bandwidth selection is applied.

## Qualification

The [pinned Julia cases](../../../../goldens/data/econ/julia/series.md) compare the consecutive
unwhitened kernels and a rectangular quadrature pair. For additional
variants match estimators, lag order, endpoint
and taper treatment, noise null, continuous density versus power per bin,
and prewhitening row divisor before comparing. The Fisher law and Bartlett
calibration above apply to a raw Gaussian white-noise sample. Residual
tests after fitting a model require separate calibration. The direct DFT
and spacing recurrence have quadratic worst-case work guards.

## Case map and fingerprints

| Operation | Controls in [frequency.rs](../frequency.rs) |
| --- | --- |
| `transfer` | Rational filter on four frequencies, first-difference zero at DC, unstable feedback and invalid grids |
| `ar_spectrum` | Conditional AR(2), missing interior date and degenerate fit |
| `burg_spectrum` | Centered fixed order four and AIC-selected order three, constant series |
| `filter_response` | HP trend and cycle, Baxter–King window, Hamilton difference, rejected horizons and cutoffs |
| `fourier_filter` | Odd-grid R FFT, DC and Nyquist isolation, empty pass band and missing date |
| `periodogram_test` | Both exact-tail evaluation paths, first tied peak, Nyquist exclusion and zero interior power |
| `long_run_covariance` | Raw score sums, [gapped Bartlett and Parzen](../../../../goldens/data/econ/series.json), [gapped Tukey–Hanning and quadratic spectral](hac_windows.R), scalar and bivariate prewhitening, unstable and deficient VAR |

The fourteen controls use the following SHA-256 inputs.

| File | SHA-256 |
| --- | --- |
| frequency.rs | `64d2dfa9984f1858c2202d4521448b123792d04e81de50c1acbc1b39326b61fb` |
| frequency.R | `be95e9d449a016c30c262c4271f7aad626869c506160d9877ad11ab048f92813` |
| hac_windows.R | `64adcad89f60f32b6381513222322c7d8d3b00572000f55693ea788bed3dbb7d` |
| series.json | `f32b9f7141e8f346927438a64f34feb499c4a2a07c9715299a0c10e07b72f3f6` |
