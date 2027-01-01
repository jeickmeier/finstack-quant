# Fixed panel references

These literals were prepared outside the suites from order counts, exact
small-sample formulas and a five-slot calendar. No Finstack output entered the
reference calculation. The Rust, Python and WASM tests read the same files.
An ID identifies the same row order and all its missing cells in each suite.

## Grouped projections

`grouped_projection.json` enumerates four independent symbols in row order.
`x`, `m`, `z`, `p` stand for missing, −1, 0 and 1. At time t1 the first and
third rows share g1, the second and fourth share g2. Removing missing cells
leaves an empty, singleton or two-element group. For distinct values a < b,
the low and high rows have closed ranks 0 and 1, open percentiles 1/3 and
2/3, deviations ±(b−a)/2, population scores −1 and +1, min-max scores 0 and
1, and bucket labels 0 and 1. A singleton or tie gives zero except for the
open percentile 1/2. Empty groups have no finite outputs. All six projected
columns and masks are exact, including the binary64 encodings of thirds.

For the ungrouped rank pipeline let n count finite rows, and cᵢ count strictly
smaller observations. Closed rank is cᵢ/(n−1), or zero for one observation.
The centered integer scores n·cᵢ−Σcⱼ divided by their summed magnitudes give
the long-short weights. Zero dispersion gives all zeros. The fixed weights
use one final conversion of each rational. The production path also rounds
intermediate ranks, centering and gross normalization. For nonzero weights all three suites
allow 2e−15 relative error. Zero weights, missing cells and named ranks
are exact.

## Admission

Each of the 106 `panel_admission.json` documents records its family, operation,
shape and parameter choice. The `schema` field applies to both registered and
bundled schemas. A false `valid` means Rust Validation, Python ValueError and
WASM FinstackError of kind validation. A true `valid` has an explicit column
`y`, or an empty array for the zero-operation case. Shape, key, numeric range
and required argument checks apply in the schemas. Effective minimum versus
window and lower versus upper bounds depend on defaults and are checked in
Rust, along with column lengths, names and references. Counts must be whole
numbers after JSON decoding. The integer bounds also admit the equivalent
decimal literals 1.0 and 4294967295.0, which JavaScript serializes as integers.

For [1, 3] a one-observation shift leaves only 1, while a two-observation
shift leaves no value. The rolling means for readiness one are [1, 2].
A two-element rank partition has endpoints 0 and 1, so its last bucket is
exactly one less than the requested count. At EWMA span 3 the two observations
have equal weight, giving mean 2, biased variance 1, volatility 1 and score 1.
The first volatility and score are missing. The two continuous outputs use a
2e−15 relative bound for square roots, weighted subtraction, hypot and division.
The rolling robust score of 3 in [1, 3] is (3 − 2)/1 times the normal upper
quartile.
Masks, discrete outputs and other admission values are exact.

## Multi-column references

`reference_panels.json` holds inputs and outputs of the functions that read
several columns. `tolerance` is the allowed gap for each function, relative
above one and absolute below it. Missing cells match exactly, and `error` cases
fail validation.

- `combine_columns`: averages as exact fractions of the binary64 inputs, rounded
  once, and checked against numpy masked averages. The overflow and tiny-weight
  rows follow by hand: equal values average to themselves, and a column alone
  on its row is returned as it is.
- `neutralize`: residuals of numpy `lstsq` on each date, with one 0/1 column per
  sector present and rows scaled by the root of their weight. The panel has
  three sectors and two exposures. Date d2 lacks a sector, d3 has a sector with
  one name, and d4 has no complete row. The weighted residuals were checked to
  be orthogonal to every column.
- `rolling_robust_zscore`: medians and median absolute deviations as exact
  fractions, times the binary64 normal upper quartile, rounded once. The first
  case is the bad print of the example notebook. The others hold gaps, ties, two
  entities, a constant window and a window with more than half its values equal.
- `rolling_regression`: numpy `lstsq` on the complete rows of each window, with
  two correlated factors, gaps in the values and in each factor, and a second
  entity whose values end constant. `result` holds the columns in output order.
- `ewma_corr`: pandas `ewm(span, adjust=False).corr` on the complete pairs of
  each entity, with a gap on either side and a side that starts constant.

## Lag and transport inputs

`../../../test-utils/data/five_period_lags.json` encodes each five-date pattern
with absent (`a`), present-null (`n`) and present-finite (`v`, levels 10 through
50 by date) positions and a lag digit. The empty panel is omitted. Exact-period
columns were tabulated by shifting the five calendar slots before selecting
the present rows. Absent or out-of-range source dates give missing_period,
null sources give missing_value. The observation column shifts only the finite
slots and preserves every unavailable current row. Both lags cover all 242
nonempty patterns. The 247 differing cases are a coverage check. Row IDs,
masks, reasons and values are checked directly against the stored columns.

`panel_transport.json` is one complete 100-row partition for host benchmarks.
The 25 copies of each finite level give strict lower counts 0, 25 and 50 over
a closed-rank denominator of 74. The 25 negative and positive positions each
carry one twenty-fifth of a half unit of gross, giving −0.02 and +0.02.
Repeat the partition for each time label without mixing labels. The same
rank, weight and missingness comparisons as above apply on every date.

## Estimator and state references

[`estimator_contract.json`](estimator_contract.json) and
[`ewma_contract.json`](ewma_contract.json) contain fixed public API cases.
They use the binary64 observations represented by the JSON numbers. A tied
order key preserves input order. The keys otherwise identify entities or
cross-sections. Null means unavailable. Error strings identify the original
zero-based row, including failures after earlier outputs would have been valid.

References were prepared outside test execution using hand algebra, CPython
3.14.9 `fractions.Fraction` for binary64 rationals and `decimal.Decimal`
(100 or more significant digits for logarithms and roots). The comparisons
use no absolute floor. Missingness, zeros, masks, ranks, labels, selected
observations, representability boundaries and cases without `rtol` are exact.
Relative bounds of 5e−16 allow rounding in division and elementary functions.
The 2e−15 bound also covers centering, reduction, normalization and Fisher
adjustments. Close risk ratios allow 3e−15 for division, centering and two
normalizations. The near-fit scores allow 1e−14 for two projection passes and
population scoring. The EWMA file states its own bounds per operation.

- **Keys, lags, levels.** At equal keys keep 2 before 4. Their mean is 3,
  followed by 6 for 4 and 8. The finite signed path is −4, −2, 2, 0, 1.
  A simple return allows a sign change, while the negative pair gives log
  return −ln 2. Between 1.5 and its successor the difference is 2⁻⁵².
  Divide by the first level for the return and by the second, with reversed
  sign, for the drawdown. The extreme log magnitude is
  ln((2 − 2⁻⁵²) × 2²⁰⁹⁷). Positive peaks 120 and 40 are independent, even
  across ties, gaps, zero and negative levels.
- **Aggregates.** Two opposed pairs leave 1, hence mean 1/5. Observations
  2 and 4 have sample SD √2. The last sample score of 2, 2, 4 is 2/√3.
  For 1, 1, 2 adjusted G1 is √3. A symmetric line has G1 zero and the
  four-term arithmetic progression has adjusted G2 of −6/5. At positions
  0, 2, 3 the intercept slope for 1, 4, 8 is (31/3)/(14/3). Cash 2 on
  1, 1, 3 gives −1/(2√3), then zero on 1, 3. Opposite maxima with cash
  equal to the positive maximum give −1/√2.
- **Ranks and filters.** Count strictly smaller values for closed ranks,
  and use average one-based ranks over n+1 for normal scores. The Gaussian
  upper quartile is 0.6744897501960817 (independent inverse CDF and Gaussian
  integral checks in the partition tests). With 23 distinct rows and 22
  buckets, each zero-based index is its own label except the last, capped
  at 21. Type 7 puts the first quartile midway between the first two of
  three observations. At Hampel equality the deviation equals the binary64
  scale factor with unit threshold and unit MAD. For −1, 1, B, B at one
  sigma, rationalizing the lower cutoff gives −1/(B+√(B²+2)).
- **Pairs and fits.** For x = 1, 2, 4 and y = 2x, the sample covariance
  is 14/3 and beta is 2. The tied response 1, 1, 2 against 2, 3, 1 gives
  correlation −√3/2. The neutralization cases use x = −1, 0, 1 and
  y = −1, 3d, 1. The fitted line is x+d, so the residual vector is
  (−d, 2d, −d). For d = 2⁻⁴⁶, divide by √2 d. At d = 2⁻⁴⁹ the entire
  vector falls below the solver roundoff bound. Neither case supplies
  fitted values to production.
- **Weights.** With volatilities 3, 3, 6, the deviations of the three
  close ratios are proportional to −18015, −4503, 22518. For symmetric
  capped signals, 3/8 on each extreme leaves 1/8 per side even when
  normalizing the input span first would discard the two inner signals.
- **Range limits.** Write u = 2⁻¹⁰⁷⁴ and M = (2−2⁻⁵²) × 2¹⁰²³.
  A nonzero requested statistic that rounds to zero fails. For min–max
  scaling u/(2−u) rounds up to u, but u/2 is exactly halfway and rounds
  to zero. For −a, a, u the last population score is
  (2u/3)/√(2a²/3 + 2u²/9). Two-pair covariance is Δx Δy/2 and
  beta is Δy/Δx. The nonzero low bits in Δx distinguish the two
  subnormal cases from an exact midpoint. M + 2⁹⁷⁰ is the overflow
  midpoint. Subtracting 2⁹⁰⁰ in the sum or u/4 in the first centered
  deviation puts the result just below it. Failure of a requested mean
  does not imply failure of a dimensionless projection that can be
  evaluated before rounding the mean.
- **EWMA.** The state file records the direct finite-history weights.
  A second calculation used the sum over i < j of wᵢwⱼ(xᵢ−xⱼ)(yᵢ−yⱼ)
  for weighted covariance, with the same series on both axes for variance.
  At span 3 the last mean of 1, −1, u is u/2. After M, −M a final
  1e−100 gives a nonzero mean but a score below u/2. Against 0, 0, 1
  the correlation also falls below u/2. The `archive-math` case uses the
  mathematical standard deviations of the historical five-point path.
  Its independent references and the original binary64 replay serve
  different purposes. For 0 followed by 2u at span s, the second
  volatility in units of u is 2√(2(s−1))/(s+1). At spans
  28.856406460551018 and 28.85640646055102 this is respectively
  0.50000000000000000624 and 0.49999999999999997863 to 20 decimal places.
  Only the first rounds to u. With initial value u and second value zero,
  the retained fraction at span 3.0000000000000004 is strictly above 1/2.

## Capacity and uneven books

The Rust capacity sweep reads [200 fixed rows](capacity.json), each holding
the side count n, the original cap input and the signed weights at saturation.
For equal signals, splitting a half-unit side equally gives ±1/(2n).
CPython 3.14.9 Fraction and an independent 300-digit decimal evaluation
give the same binary64 inputs and signed expectations as the historical sweep.
121 caps round down. Maximum deviation of exact gross from one is 61/2⁵⁹.
The sweep retains its absolute 1e−16 bound. Production checks net within
32 binary64 epsilons of zero and gross within eight of one.

For the 2,001-row book, use the original binary64 signals and volatilities
as exact rationals. Subtract the arithmetic mean of the individual ratios
and divide by the sum of absolute deviations. Row 1,000 has zero signal
and a positive weight because the mean ratio is negative. For the paired
2,000-row book every long matches a short. Divide each magnitude by twice
the sum of the 1,000 magnitudes. All positions fit under the cap.
Fixed rows include the first, last and interior positions. Absolute limits
of 2e−18 and 1e−18 respectively allow about nine ulps at each book's maximum
magnitude for division, centering, accumulation and normalization.
