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
intermediate ranks, centering and gross normalization. Its absolute allowance
of 2e−15 covers those operations in units of gross exposure. Missingness and
named rank values are checked exactly.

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
