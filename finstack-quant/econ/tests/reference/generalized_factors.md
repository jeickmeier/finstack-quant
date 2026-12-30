# Generalized dynamic factors, D103 and the GDFM part of E068

The single `generalized_factors` entry point estimates one vintage. All level
rows are oldest first. Supply only information visible at the vintage cutoff.
The full sample estimates a fixed filter. For a sequence of historical estimates
without future rows, use a trailing window and repeat estimation on the original
vintages when releases have been revised.

## Method and units

- Follow [Forni, Hallin, Lippi and Reichlin (2000)](https://pages.stern.nyu.edu/~dbackus/Identification/FHLR_factor_REStat_00.pdf)
  for dynamic principal components. Form lag products of the observed, centered
  panel, optionally dividing each column by its population standard deviation.
  Use the stage 9 Bartlett weights with maximum lag B and stage 9 negative-exponent
  Fourier roots. The density is per cycle per sampling period on 2B + 1 bins.
  Conjugate pairs share eigenvalues. The DC weight is one grid interval and
  the remaining nonnegative bins each represent two intervals.
- The covariance at lag h uses the response at t and regressor at t − h.
  For each pair the sum of available products is divided by the overlap count
  and multiplied by (T − h)/T. Empty overlaps fail. An indefinite estimate is
  projected onto the positive semidefinite cone before recovery. Each reported
  clipped mass is the sum of the removed negative magnitudes at that frequency.
- A positive spectral gap must separate retained and discarded directions.
  A repeated eigenvalue inside the retained subspace poses no orientation
  problem. Invert the projector, truncate to signed lags −B through B, use
  centered zero padding and replace missing inputs by one-sided estimates.
  Apply an inclusive frequency mask to the same projector to isolate cycles.
- [One-sided estimation and forecasting (2005)](https://ideas.repec.org/a/bes/jnlasa/v100y2005p830-840.html)
  ranks contemporaneous directions by signal to noise. For each availability
  pattern whiten the observed total covariance on its positive range and
  diagonalize the whitened common covariance. A signal fraction λ corresponds
  to signal-to-noise ratio λ/(1 − λ) with the same ordering. Optional static
  truncation retains the strongest directions. Multiplying the resulting
  precision-weighted data by common covariance at lag h recovers the common
  signal at h = 0 and predicts it at h > 0. The coincident index averages the
  common deviations after scaling by the observed population deviations.
- With positive history, form the block Toeplitz covariance of the current
  and requested past observations, dropping unavailable entries. Project by
  the same generalized decomposition. Retaining every estimable direction
  gives the finite Wiener–Kolmogorov predictor. Horizon plus history must
  fit the Bartlett span. The one-sided band estimates use the selected common
  spectral bins in the target cross covariance and the full spectrum for the
  regressors. A low-pass mask gives an indicator for each target series.
- [Onatski (2009)](https://onlinelibrary.wiley.com/doi/pdf/10.3982/ecta6964)
  uses the maximum ratio of consecutive spectral eigenvalue gaps over the
  alternatives. Specify a single positive bin and either a positive
  external critical value or a size supported by the
  [automatic selection and rank cutoffs](factor_selection.md).
  Unresolved denominator spacings fail. The test evaluates the final window.
- Integrated models difference adjacent observed levels before estimation
  and accumulate estimated changes from the level preceding the first reported
  estimate. An optional [Johansen system](https://doi.org/10.2307/2938278)
  uses two to twelve named columns of those two-sided common levels, in the
  requested order. The reported canonical directions have a largest absolute
  coefficient of +1. Use the first r rows for rank r. These rank diagnostics
  condition on the estimated common path and omit generated-regressor uncertainty. Cycles remain in changes. The local option uses a rectangular
  trailing time kernel and estimates the right endpoint of each window.
  Only the final window supplies the spectral diagnostics and forecasts.
  Numerical rank and gap checks use 128 times machine epsilon times dimension
  times spectral scale, with unit scale for generalized signal fractions.

## Singular block dynamics

The [Forni–Hallin–Lippi–Zaffaroni block VAR](https://www.barigozzi.eu/MB_DFM_complete_slides.pdf#page=121)
uses the final spectral window. In input order partition the panel into blocks
of q + 1 series, wrapping the final short block to borrow predictors at the
start. Each series has exactly one response equation. Solve the Yule–Walker
equations from the inverse-transformed common covariance at the requested
lags. A singular regressor covariance is an error. Fit no intercept on the
centered data. Report the spectral radius of the resulting companion matrix.

Apply the autoregressive polynomial to the actual centered, optionally scaled
panel, filling unavailable cells with the one-sided estimates. Retain the top
q principal directions of the filtered observations jointly across all blocks.
The impact matrix is the retained loading matrix times the diagonal matrix of
sample score deviations. Each principal shock has unit sample variance with
its largest absolute loading oriented positive. This imposes a rank-q common
innovation covariance and fixes an orthogonal statistical identification.
The stage 9 VAR recursion propagates its impacts. Coefficients and responses
are mapped back to the input units, in changes for integrated data. Responses
beyond impact are finite-horizon quantities even for an unstable fit.

## Independent checks

Run `Rscript --vanilla finstack-quant/econ/tests/reference/generalized_factors.R`
from the workspace root to inspect the offline values. R 4.6.1 uses complex
LAPACK eigenvectors, full positive and negative frequency sums and Cholesky
whitening. Rust uses folded conjugate pairs and symmetric whitening. The
absolute error limit of 2e−10 covers finite precision in those basis changes
and the cumulative reconstruction on this small panel. No reference program
runs during tests.

The main design has 12 dates, four standardized series, two dynamic and two
static factors, B = 2, band [0.15, 0.25] and horizon two. The illustrative
5% cutoff 5.571169796130583 is the R type-seven 95th percentile of 2,000
independent width-two maximum ratios from dimension-40 tridiagonal Gaussian
unitary ensemble matrices at seed 20261230. It demonstrates an external
calibration input. No finite-panel size claim follows from this example.
The missing-block case withholds rows 3–5 of series two, the last two rows
of series one and the last row of series four. A separate sparse mask removes
five observations of series three and produces negative DC mass. Removing a
sixth eliminates lag-two overlap and must fail. The independent one-lag
Wiener–Kolmogorov reference solves a masked dense block system on the final
two ragged rows. It checks levels, future projections and band estimates.

An initial offline R reference reused the filled convolution array for
forecasting. That made imputed observations look available and produced
6.843597995660677 for the next value of series four. Only the two-sided
filter should read that filled copy. The reference now keeps the original
mask for every projection. The imputed two-sided final value of series one
remains 7.938388419671373. The next forecast of series four on the complete
panel is 6.983632477414213 and on the ragged panel is 7.107537940206452.

A separate offline NumPy 2.5.5 check stacked the signed lag matrices in
order 0, 1, 2, −2, −1, computed the FFT, retained the top two Hermitian
eigenpairs and inverted by IFFT. The ragged final row contains only series
two and three, so the rank-two projection there reduces to a dense two-by-two
solve. Stacking the final row above its predecessor leaves zero-based indices
[1, 2, 5, 6, 7] in the eight-coordinate covariance block. Solving that
five-by-five submatrix and applying the retained cross covariance reproduces
the one-lag forecast. Zeroing bins 0, 2 and 3 before IFFT gives the band
target. All 20 entries across the two forecast horizons, lagged nowcast,
lagged forecast and lagged band estimate agree with R within 4e−15.

The host fixture has four nonzero rows on the line (1, 2) separated by zeros,
so its first lag vanishes, the common share is one and the projector has
first row (0.2, 0.4). Rotating the line to (−2, 1) gives (0.8, −0.4).
The noiseless signal is exactly recoverable even though the covariance is
singular. Two equally powered orthogonal series with zero first lag instead
give a tie and a one-component cutoff must fail.

The independent R block controls use dense covariance solves on blocks
(1, 2, 3) and (4, 1, 2), then `prcomp` on panel residuals from `embed`.
The one- and two-lag controls check the recursive responses through step
two, including the direct second lag. In the integrated example R uses
`cancor` between lagged common levels and their changes for columns d, b, a
after centering. The squared canonical correlations are 0.7047425635150736,
0.3783942554704112 and 0.0437824183505580. The structural innovation share
is 0.7875831140810152. The integrated host case uses a Bartlett width of two
selected on eleven transformed rows and tests the first interior bin at 5%.

For a second check, statsmodels 0.15.0 `VECM` with zero lagged differences,
one cointegrating relation and `deterministic="co"` gives the same first
direction after normalizing its largest entry to +1. A separate NumPy SVD
of the centered changes and lagged levels agrees on all three directions.
The standalone statsmodels `coint_johansen` helper at zero differenced
lags pairs changes with contemporaneous levels. That timing gives a leading
squared correlation of 0.77143495 and is excluded from the lagged-level
comparison.

## Scope and differences

The integrated option assumes a common first-difference transformation.
The block model uses one fixed ordering and principal shocks. Permutation
averaging and economic sign or exclusion restrictions are outside this fit.
[Automatic selection and rank cutoffs](factor_selection.md) describe the
pilot sample and supported Tracy–Widom gap-ratio table. The panel requires at least one
available transformed observation per history block and some overlap for every ordered
lag pair. A release calendar or revision attribution belongs to the vintage
operations. The returned period-aligned common rows and index can serve as
regressors for stability analysis, conditional on the fitted estimates.
