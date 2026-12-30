# Block principal components and dynamic factors · 2026-12-29

The stage 10 inventory assigns D101 and D102 to static and dynamic
factors and D108 to mixed-frequency dynamic nowcasting. The associated
export families include E014, E066 and the dynamic factor part of E015. The scope
reference is MacroEconometricModels.jl 2.1.0 at
`6df1a43128650bef96b84d5391a6262bd93b30b9`. The controls below use
original panels. No reference values came from that package.

## Independent controls

From the repository root, run
`Rscript --vanilla finstack-quant/econ/tests/reference/factor_models.R`.
The [R 4.6.1 worksheet](factor_models.R) uses `stats::prcomp`, `lm`,
dense joint Gaussian conditioning, explicit conditional second moments
and direct matrix products. It includes the future months as additional
prior coordinates. The [Rust tests](../factor_models.rs) compare fixed
results from the worksheet. The absolute tolerance of 2e−8 covers
differences in singular vectors, QR regressions, conditional covariance
factorizations and successive EM updates. Block membership, iteration
counts, selected ranks, availability masks and release IDs are exact.

For a second independent comparison run
`uv run --no-project python finstack-quant/econ/tests/reference/factor_models.py`
in an environment with NumPy and statsmodels 0.15.0. The
[Python comparison](factor_models.py) calls
[DynamicFactorMQ](https://www.statsmodels.org/stable/generated/statsmodels.tsa.statespace.dynamic_factor_mq.DynamicFactorMQ.html)
at each E-step on the two monthly series. It uses known initial mean zero
and variance one, externally standardized data and a white measurement
error. The M-step fixes the innovation variance at one to match the
normalization of the Rust model. The unrestricted package EM estimator
also estimates that variance.

| Monthly control | Dense R | DynamicFactorMQ |
| --- | ---: | ---: |
| Initial original-unit log likelihood | −18.224068615973 | −18.224068615949 |
| Initial next-month estimate of A | 1.275215733317 | 1.275215733311 |
| Updates to tolerance 0.0001 | 46 | 46 |
| Final original-unit log likelihood | −16.634238831670 | −16.634238831524 |
| Final factor autoregression | −0.654422843636 | −0.654422843642 |
| Final next-month estimate of A | 1.487717672135 | 1.487717672131 |

The last training observations are in month 5. Month 6 is an empty
row of the Rust grid and the first out-of-sample date of the Python
and R controls. A revision of month 5 arrives in month 6. The cutoff
excludes it and the fitted values above still apply.

## Static method

Each disjoint block uses the existing thin-SVD PCA. Center columns,
optionally divide by sample standard deviations and orient full tied
subspaces deterministically. Reject truncation inside a tie. Retain
the block scores in their original order and multiply each loading
by its column scale to reconstruct the original units. The centered
rows (−1, −2), (0, 0) and (1, 2) give a single singular value √10.
Standardization gives singular value 2. Separate tests exercise
repeated eigenvalues and a partition with reversed series order.

The [rank selection reference](https://ageconsearch.umn.edu/record/340510/files/Ditzen.pdf#page=5)
describes the Bai–Ng, Ahn–Horenstein and Onatski procedures. The three
ICp rules minimize log residual variance plus a linear rank penalty
from zero through the cap. An exact fit is terminal. Ratios compare
successive eigenvalues or successive reductions in log residual
variance, starting at one. The growth ratio needs two remaining positive
eigenvalues. Onatski estimates a slope on five edge eigenvalues against
successive index powers 2/3, using twice the absolute slope as the gap
cutoff. Refit at the candidate edge until stable, failing at 64 updates.
The paired impulse fixture has seven positive eigenvalues and a cap
of two. All six selectors choose one.

For prediction, fit the joint score VAR with a constant. The latent
response to each orthogonal innovation uses ordered Cholesky
identification. Multiply each response by original-unit loadings
to obtain the panel effect. Normal intervals combine VAR forecast
variance with the unconditional series residual variance using the
training count divisor. This assumes white idiosyncratic errors
independent of future factor innovations. Both forecast methods hold
loadings and dynamic parameters fixed. The predictive bootstrap draws
nonwrapping blocks of centered, aligned VAR innovations and panel
residuals. It preserves the contemporaneous dependence within each
resampled row.

The control uses 16 two-step paths, unit block length and the sample
5th and 95th percentiles with R type 7 interpolation. The 32 stored
indices are the NumPy 2.5.5 PCG64 raw words modulo five after setting
state 43, increment one and advancing once. This matches seed 42,
stream zero. The fixed draws test path order and quantile interpolation.
This sample is too small for precise tail inference.

## Dynamic method

The [mixed-frequency model](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp1189.pdf)
uses observed-cell likelihoods and constrained loading updates.
The existing archive selector chooses the latest available publication
per series and month. A training column must have at least rank plus
two observed cells. Forecast-only rows do not participate in
initialization or parameter estimation.

- Group factors with identical monthly loading support. Initialize
  each group by PCA on within-vintage standardized monthly series with
  absent values replaced by zero for that step. Scale each score by
  its estimated innovation standard deviation. Regress each
  measurement on its allowed scores after aggregation, using only
  observed dates with complete initial aggregation windows.
- Omitting `transition_lags` estimates diagonal AR(1) transitions with
  independent unit innovations. A positive value estimates a full VAR
  of that order. Initial states, including pre-sample lags, have unit
  variance and zero cross-covariances. Each measurement has independent white noise.
  Enabling an idiosyncratic state adds a monthly AR(1) component,
  aggregated using the same weights as the common signal.
- Initially split the residual variance equally between measurement
  noise and the additional component. Normalize its innovation variance
  for the squared aggregation weights and the initial autoregression.
  Estimate that autoregression on consecutive residual pairs when
  available, otherwise initialize at zero. Keep the initial covariance
  fixed during estimation.
- Two-step estimation smooths these estimates once. EM also updates
  autoregressions, idiosyncratic innovation variances, restricted
  loadings and white measurement variances. The lag stack supplies
  conditional cross moments. Only observed releases enter each
  measurement update. Scalar AR estimates are bounded by 0.999 in
  absolute value. White measurement and idiosyncratic innovation
  variances have a floor of 1e−8 in standardized units.
  Convergence uses the absolute change in standardized log likelihood
  divided by one plus its previous absolute value.
- The default impact matrix is the lower Cholesky factor of the
  innovation covariance in the initialized factor order. Multiply this
  matrix on the right by any supplied orthogonal rotation. Responses use
  the fitted transition powers and measurement map. Quarterly common
  components and responses are rolling monthly windows. Nowcasts and
  forecasts return values only on eligible dates. Already released
  values have zero conditional uncertainty.

The second dense check combines two monthly blocks and a quarterly
sum. It includes a missing last monthly observation, an idiosyncratic
AR state on that series, an excluded loading and an orthogonal
rotation. The original-unit log likelihood is −93.4586394522. One
constrained EM update gives −90.6127765271. The relative change
0.04301798 meets the specified one-update control tolerance of 0.05.

## Full monthly factor transitions

A positive `transition_lags` fits a VAR without an intercept on the
centered PCA scores. The initial VAR conditions on the first p rows
and estimates innovation covariance using a T−p divisor. Rescaling
each score by its marginal innovation standard deviation preserves
loading restrictions across blocks. The initial covariance therefore
has a unit diagonal and estimated off-diagonal entries.

The EM fit estimates all lag matrices and the full innovation
covariance. For month t, stack the p preceding factor vectors in
descending date order. The smoother retains an extra lag to recover
the joint conditional second moments of this stack and the current
factor. The regression update solves the summed lag normal equations.
The covariance update divides the expected residual cross-product
by T−1. Every transition from month two enters this likelihood
because pre-sample states have a specified prior. The independent
R check constructs the previous dates directly from the full path
covariance. Singular innovations and deficient score designs fail.

Forecasts begin one month after the last grid date. Propagate both
the final filtered mean and its full conditional covariance, adding
innovation variance each month. Observation intervals include the
extra measurement noise. The companion radius concerns the common
factors. Unstable estimates carry a false stability flag and still
produce finite-horizon projections when representable. The planted
unstable case has radius 1.179757797 and a two-month conditional
factor variance of 2.401372436.

The two-block ragged panel above also supplies a VAR(2) control.
The [Python worksheet](factor_models.py) uses statsmodels 0.15.0
`VAR.fit` with trend disabled and `KalmanSmoother` with a known
initial prior. Both the Python package and the R joint-conditioning
calculation give a two-step original-unit log likelihood of
−84.5150869569 and a quarter-ahead sum forecast of 3.4246559275.
The two noncommuting lag matrices distinguish the response and
predictor axes. The R EM calculation reaches relative tolerance
0.001 after 22 updates, with log likelihood −71.2580779719,
innovation cross-covariance 0.2002048989 and a quarter-ahead sum
forecast of 1.6185052811. Testing the complete rotation after
Cholesky identification checks that innovations have the estimated
joint covariance.

## Scope

Static estimation requires a complete panel. Dynamic estimation allows
ragged releases and monthly or quarter-end stock, sum, average and
growth measurements. Both diagonal and full monthly transitions
support optional independent idiosyncratic AR(1) components in
addition to white measurement noise. Gaussian intervals condition
on fitted parameters. Statsmodels covers the monthly EM smoother
and mixed-frequency two-step estimates. The joint mixed-frequency
EM control uses dense R algebra.
The [Julia comparison](../../../../goldens/data/econ/julia/latent_extended.md) covers the paired
impulse panel, its rank selection and its static reconstruction.

The 2026-12-29 scoped Rust run passed all thirteen
`factor_models` controls and all nine existing `factors` unit tests.
Both external worksheets ran independently.
