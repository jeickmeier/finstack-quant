# Features algorithm methodology inventory

**Decision status.** FEATURES-001 to FEATURES-022 were accepted on 2026-11-17.
FEATURES-023 and the amendments for robust scores, EWMA correlation,
neutralization and rolling regression date from 2026-12-27.

**Scope.** The [source ledger](coverage.json) maps the 10 Rust files under
[Features](../../../../finstack-quant/features/src) to 23 decisions, with a SHA-256 digest
for each of the seven algorithm files and three support files. The separate `shared_sources` list fingerprints eight revised Core dependencies,
leaving the original Core audit ledger at its historical revision. The 64 calculation
rows below include compositions and shared estimators. They apply to generic
numeric panels. Callers supply keys, units, period basis and adjusted levels.
Features infers no instrument, currency, calendar or frequency.

**History.** The original 2026-11-05 source audit at
`7e82fd03ad98346727769e88dd5ac5d84b56e9fc` covered 11 files and 22 decisions.
The ledger at `54cce58c9851d1eb25a100d695e210ac7b4084ae` preserves those
fingerprints, including the former `timeseries/advanced.rs`. The [baseline review](#baseline-review)
compares the code at that revision with the accepted decisions and separates
production discrepancies from missing evidence.

## Algorithm-level inventory

The evidence column identifies controls. The individual records distinguish
implementation status from executed validation. [ADR 0009](../conventions/0009-missing-and-invalid-data.md)
distinguishes missing, invalid and unestimable data. Its performance-panel
rules apply to analytics.

| Calculation | Method | Selection and limits | Decision | Evidence |
|---|---|---|---|---|
| Entity ordering and trailing membership | Exact entity and order keys, input-order ties, inclusive row windows, input-aligned output | Accepted for time-series and rolling regression | [FEATURES-001](01-ordering-keys-and-partitions.md) | [Tied keys][estimates] |
| Timestamp-to-key conversion | Fixed nanoseconds, aware UTC normalization, naive wall clock | Accepted with checked years, exact offsets, and one native representation per column | [FEATURES-001](01-ordering-keys-and-partitions.md) | [Year and UTC boundaries][keys], [Python admission][pyadmit] |
| Cross-section and grouped membership | Exact time key or key tuple, with repeated entities retained as rows | Accepted for cross-sectional and grouped operations | [FEATURES-001](01-ordering-keys-and-partitions.md) | [Tuple membership][groups] |
| Operation/parameter dispatch | Canonical names, per-operation allowlists, eager validation | Accepted with explicit null rejection and portable integer limits | [FEATURES-002](02-parameters-missing-and-failure.md) | [Typed and wire parameters][admit] |
| Missing inputs and numerical failures | Nonfinite observations are missing. Signed zeros are canonicalized. Numerical failures reject the call. | Accepted for public transforms | [FEATURES-002](02-parameters-missing-and-failure.md) | [Error kinds][errors] |
| Missing-value fill | Finite input or finite replacement | Explicit FillMissing selection | [FEATURES-002](02-parameters-missing-and-failure.md) | [Fill values][transforms] |
| Finiteness and missing masks | Complementary indicators over finite and missing inputs | IsFinite and NanMask | [FEATURES-002](02-parameters-missing-and-failure.md) | [Finite and missing flags][wasmadmit] |
| Pipeline source selection | Previous output by default, raw values for the first operation, and explicit selection of raw or earlier output | Accepted for typed and JSON entry points | [FEATURES-003](03-pipeline-and-wire-contract.md) | [Pipeline branching][audit] |
| Pipeline names and dependency validation | Exact names, earlier dependencies, and aligned supplied keys | Accepted for all pipelines, including empty pipelines | [FEATURES-003](03-pipeline-and-wire-contract.md) | [Preflight][errors], [alignment][admission] |
| Pipeline wire and restored data | Ordered columns array, validated names, lengths, and numeric values | Accepted for execution and restored results | [FEATURES-003](03-pipeline-and-wire-contract.md) | [Result validation][admission] |
| Scaled mean and centering | Checked arithmetic mean and stable centering | Accepted with shared core statistics where equivalent and removal of the mean clamp | [FEATURES-004](04-scaled-statistics-and-quantiles.md) | [Nested cancellation][rolling] |
| Sample/population dispersion | Sample n−1 and population n, with direct scaled SD | Accepted under the operation's sample choice and minimum count | [FEATURES-004](04-scaled-statistics-and-quantiles.md) | [Sample SD][rolling], [population scores][groups] |
| Continuous sample quantiles | Checked Type-7 rank and stable interpolation | Accepted for quantile consumers | [FEATURES-004](04-scaled-statistics-and-quantiles.md) | [Interpolation][partitions] |
| Simple returns | Current divided by nonzero prior minus one | Finite-observation clock | [FEATURES-005](05-finite-observation-returns-and-lags.md) | [Signed levels and overflow][estimates] |
| Log returns | Log ratio of nonzero same-sign values | Finite-observation clock | [FEATURES-005](05-finite-observation-returns-and-lags.md) | [Close and extreme ratios][estimates] |
| Differences | Current minus selected prior finite value | `periods` defaults to 1 | [FEATURES-005](05-finite-observation-returns-and-lags.md) | [Two finite steps and overflow][estimates] |
| Lags | Selected prior finite value at finite current rows | `periods` defaults to 1 | [FEATURES-005](05-finite-observation-returns-and-lags.md) | [Five-date lag patterns][panelcase] |
| Rolling mean | Mean over finite observations in the inclusive row window | Inclusive window, finite observations | [FEATURES-006](06-rolling-aggregates.md) | [Cancellation and gaps][rolling] |
| Rolling sum | Checked, scaled, compensated sum | Inclusive window, finite observations | [FEATURES-006](06-rolling-aggregates.md) | [Mixed signs and overflow][rolling] |
| Rolling standard deviation | Sample SD over finite observations | At least max(min_periods, 2) observations | [FEATURES-006](06-rolling-aggregates.md) | [Subnormal spreads][rolling] |
| Rolling extrema | Finite minimum and maximum | Inclusive window, finite observations | [FEATURES-006](06-rolling-aggregates.md) | [Eligible gaps][estimates] |
| Rolling z-score | Current deviation from the inclusive mean divided by sample SD, bounded by (n−1)/√n in magnitude. Constant windows give zero. | Finite current row and at least max(min_periods, 2) observations | [FEATURES-006](06-rolling-aggregates.md) | [Small deviations][rolling] |
| Rolling robust score | Type-7 median and MAD of the inclusive window with the normal-consistency factor. Constant windows give zero. | Accepted for finite current observations with at least max(min_periods, 2) observations. Missing on a varying zero-MAD window | [FEATURES-006](06-rolling-aggregates.md) | [Bad print and zero MAD][refs] |
| Rolling rank | Lowest tied position divided by n−1. Singleton and constant windows give zero. | Accepted for finite current observations | [FEATURES-007](07-rolling-order-statistics.md) | [Lowest ties and gaps][estimates] |
| Rolling quantile | Type-7 quantile, including eligible windows with a missing current value | Accepted with median as default | [FEATURES-007](07-rolling-order-statistics.md) | [Type-7 at a gap][estimates] |
| Rolling quantile clamp | Clamp finite current to inclusive-window quantiles | Accepted with 0.01 and 0.99 defaults and ordered inclusive bounds | [FEATURES-007](07-rolling-order-statistics.md) | [Equal bounds][estimates], [reapplication][partitions] |
| Rolling skewness | Adjusted Fisher G1. Constant windows yield missing. | At least max(min_periods, 3) finite observations | [FEATURES-008](08-rolling-shape-moments.md) | [Asymmetric and long windows][rolling] |
| Rolling excess kurtosis | Adjusted Fisher G2. Constant windows yield missing. | At least max(min_periods, 4) finite observations | [FEATURES-008](08-rolling-shape-moments.md) | [Zero versus unavailable][rolling] |
| Rolling trend slope | Intercept OLS against original row positions with gaps retained | Accepted in response units per row, with at least max(min_periods, 2) finite responses | [FEATURES-009](09-rolling-row-trend.md) | [Gaps and long windows][rolling] |
| Rolling period Sharpe | Per-period arithmetic excess divided by sample SD. Constant windows yield missing. | `risk_free` in the same period units defaults to zero. No annualization. | [FEATURES-010](10-rolling-period-sharpe.md) | [Extreme ratios][rolling] |
| Positive-level drawdown | Per-entity positive peak. Missing and nonpositive levels preserve the peak. | Accepted with stable relative difference | [FEATURES-011](11-positive-level-drawdown.md) | [Small declines and separate peaks][estimates] |
| Current exponential-decay weight | Normalize current weight over finite-observation ages inside a trailing row window | Accepted with window defaulting to 1 and explicit positive half-life | [FEATURES-012](12-exponential-current-row-weight.md) | [Half-life limits][ewma], [maximum count][time] |
| EWMA mean | Updated-state mean on the finite-observation clock | Required finite span ≥ 1 | [FEATURES-013](13-ewma-mean-volatility-and-scores.md) | [Warm-up and span limits][ewma] |
| EWMA volatility | Centered biased variance and unannualized SD | From the second finite observation | [FEATURES-013](13-ewma-mean-volatility-and-scores.md) | [State and scale][ewma], [historical bits][audit] |
| EWMA score | Score against updated mean and SD, bounded by √((1−α)/α) in magnitude. Use `rolling_robust_zscore` to flag single bad prints. | From the second finite observation | [FEATURES-013](13-ewma-mean-volatility-and-scores.md) | [Updated-state scores][ewma] |
| Cross-sectional population score | Center and divide by population SD. Constant partitions give zero. | Accepted for exact time and grouped partitions | [FEATURES-014](14-cross-sectional-standardization.md) | [Grouped projections][groups], [small scores][partitions] |
| Cross-sectional demeaning | Value minus arithmetic mean in input units | Finite partition members | [FEATURES-014](14-cross-sectional-standardization.md) | [Cancellation][estimates] |
| Robust cross-sectional score | Type-7 median and MAD. A varying zero-MAD partition yields missing. | Normal-consistency factor 0.6744897501960817 | [FEATURES-014](14-cross-sectional-standardization.md) | [Constant and zero-MAD cases][signal] |
| Min-max scaling | Map finite extrema to 0 and 1. Constant partitions give zero. | Finite partition members | [FEATURES-014](14-cross-sectional-standardization.md) | [Interior values][estimates] |
| Closed cross-sectional ranks | Lowest tied zero-based position divided by n−1 | Accepted with singleton rank zero | [FEATURES-015](15-cross-sectional-ranks-and-normal-scores.md) | [Exact tied ranks][groups] |
| Open cross-sectional percentiles | Average tied one-based position divided by n+1 | Accepted with singleton and all-equal percentile 0.5 | [FEATURES-015](15-cross-sectional-ranks-and-normal-scores.md) | [Average positions][groups] |
| Quantile bucket labels | Exact floor of closed rank × buckets, capped at buckets−1 | 10 buckets by default, count in 1–4,294,967,295 | [FEATURES-015](15-cross-sectional-ranks-and-normal-scores.md) | [Boundary 15 of 22][estimates] |
| Normal scores | Core inverse normal at open percentile | Accepted with zero for singleton and all-equal partitions | [FEATURES-015](15-cross-sectional-ranks-and-normal-scores.md) | [Normal quantiles][partitions] |
| Absolute clipping | Finite optional fixed bounds. Reapplication is unchanged. | Accepted with ordered bounds | [FEATURES-016](16-cross-sectional-clipping.md) | [Equal bounds][estimates] |
| Population-sigma clipping | Mean and population SD with scaled cutoff comparisons | Default sigma 3 | [FEATURES-016](16-cross-sectional-clipping.md) | [Large sigma][estimates], [cutoffs][partitions] |
| Cross-sectional winsorization | Type-7 cutoffs recomputed on each pass | Default probabilities 0.01 and 0.99 | [FEATURES-016](16-cross-sectional-clipping.md) | [Repeated clipping][audit] |
| Centered long-short weights | Demean then normalize to unit gross. Constant partitions yield zero. | Net tolerance 32ε and gross tolerance 8ε | [FEATURES-017](17-signal-to-weights.md) | [Near-constant signals][estimates], [allocation][weights] |
| Rank-derived weights | Closed ranks then centered unit-gross weights | Sequential `rank` then `long_short_weights` | [FEATURES-017](17-signal-to-weights.md) | [Rank pipeline][panelcase] |
| Inverse-risk weights | Common-scale signal per comparable positive volatility, then centered unit gross | Accepted with explicit missing and negative-volatility behavior | [FEATURES-017](17-signal-to-weights.md) | [Quotient references][signal], [allocation][weights] |
| Capped neutral allocation | 0.5 per centered sign with capped proportional redistribution | `max_abs` defaults to 1. Strict caps, net and gross checks. | [FEATURES-018](18-capped-neutral-weights.md) | [Capacity boundaries][signal], [redistribution][weights] |
| Rolling covariance | Sample covariance over complete pairs | At least max(min_periods, 2) pairs | [FEATURES-019](19-pairwise-rolling-statistics.md) | [Scale boundaries][pairs] |
| Rolling correlation | Checked Pearson correlation, missing on a constant side | Accepted with complete-pair row windows | [FEATURES-019](19-pairwise-rolling-statistics.md) | [Constant sides][estimates], [complete pairs][pairs] |
| Exponentially weighted correlation | Centered correlation updated on complete pairs only | Require `min_periods` pairs (default ceiling of span) and two varying sides. Missing at incomplete rows. | [FEATURES-013](13-ewma-mean-volatility-and-scores.md), [FEATURES-019](19-pairwise-rolling-statistics.md) | [Complete-pair paths][refs], [EWMA limits][ewma] |
| Rolling beta | Cov(y,x)/Var(x), missing for a constant regressor | Accepted with values as y and other as x | [FEATURES-019](19-pairwise-rolling-statistics.md) | [Regressor direction][estimates], [extreme scales][pairs] |
| OLS design preparation | Complete rows with response and exposure scaling | Accepted with an intercept by default | [FEATURES-020](20-scaled-svd-neutralization.md) | [Factors and group effects][refs] |
| OLS solver and rank | Scaled full-rank SVD with ε × max(n,p) × σmax cutoff | Accepted with exactly determined full-rank fits | [FEATURES-020](20-scaled-svd-neutralization.md) | [Singular-value ratios][fit] |
| Residual evaluation | Checked observed minus fitted in response units | Accepted with small representable residuals preserved | [FEATURES-020](20-scaled-svd-neutralization.md) | [Small raw residuals][fit] |
| Cross-sectional neutralization | OLS by time partition with optional group effects and regression weights | Accepted with partition-specific errors on no fit. A partition without a complete row stays missing | [FEATURES-020](20-scaled-svd-neutralization.md) | [Grouped weighted regressions][refs] |
| Standardized neutral residuals | Intercept OLS then population z-score with a whole-vector roundoff check | `neutralize` with `output="zscore"`, intercept required and no regression weights | [FEATURES-020](20-scaled-svd-neutralization.md) | [Whole-vector threshold][fit] |
| Rolling coefficients | Intercept if selected and a slope per named factor | Fit complete rows, including at an incomplete current row when eligible | [FEATURES-021](21-rolling-regression-residuals.md) | [Two-factor fits][refs], [rank cutoff][fit] |
| Rolling R² | Center about the window mean with an intercept and zero otherwise | Missing when total variation about that reference is zero | [FEATURES-021](21-rolling-regression-residuals.md) | [Two-factor fits][refs] |
| Rolling current-row regression residual | Inclusive full-rank fit with missing outputs for unavailable windows | Accepted with intercept-only fit, rejected empty design, and whole-call numerical errors | [FEATURES-021](21-rolling-regression-residuals.md) | [Missing rows and rank][fit], [window estimates][refs] |
| Weighted average of columns | Signed weighted sum over present columns divided by the sum of absolute weights for those columns | Weights default to 1 each. The default `min_count` requires all nonzero-weight columns. | [FEATURES-023](23-combining-columns.md) | [Signed averages][refs], [small weights][pairs] |
| Hampel median replacement | Type-7 median and MAD, strict scaled threshold, and zero-MAD spike replacement | Accepted with inclusive windows and threshold defaulting to 3 | [FEATURES-022](22-hampel-filter.md) | [Strict equality][signal], [replacement][partitions] |

## Baseline review

These are the 30 entries in the order of the Features register at
`54cce58c9851d1eb25a100d695e210ac7b4084ae`. The classification applies **before**
the changes. “Implemented” means the calculation already followed the decision,
with boundary evidence to check. “Partial” identifies a gap in behavior or an
incomplete investigation. “Missing” refers to requested evidence absent from
the baseline. Current outstanding work belongs in the [register](../FOLLOW_UPS.md#features).

| # | Entry and decision numbers | Baseline | Trace and evidence |
|---:|---|---|---|
| 1 | Complete pairs · 019 | Partial | [Pair dispatch][multi] already handles constant sides. [Pair tests][pairs] probe subnormal scale restoration in covariance and slope. |
| 2 | Centered and inverse-risk weights · 017 | Partial | [Centering][cross] and [risk scaling][multi] address quotient overflow. [Allocation tests][weights] cover skew and near-flat ratios. |
| 3 | Fixed, sigma and quantile clipping · 016 | Partial | [Sigma limits][cross] can lose small cutoffs. [Clipping tests][partitions] distinguish in-range bounds from limits beyond all observations. |
| 4 | Tie ranks and buckets · 015 | Implemented | [Rank kernel][ranks] uses exact bucket arithmetic. [Boundaries][partitions] supplement the [grouped fixture][groups]. |
| 5 | Cross-sectional scoring · 014 | Partial | [Partition transforms][cross] lose small centered values and interior min-max distances. [Score tests][partitions] cover these cases. |
| 6 | Positive-level drawdown · 011 | Implemented | [Running peak][time] uses [proportional change][change]. [Path references][estimates] distinguish interruptions, nearby levels and separate entities. |
| 7 | Period Sharpe · 010 | Partial | [Scaled ratio][ratios] can round twice at the subnormal boundary. [Rolling tests][rolling] distinguish a representable ratio from genuine underflow. |
| 8 | Rolling shape · 008 | Implemented | [Moments][moments] use sample floors and adjusted Fisher estimators. [Rolling tests][rolling] cover long and nearly flat windows. |
| 9 | Rolling order statistics · 007 | Partial | [Rolling dispatch][time] can evaluate an unneeded [quantile][quantile] at a missing current row. [Order tests][partitions] distinguish rank, quantile and clamp eligibility. |
| 10 | Aggregates and scores · 006 | Partial | [Rolling score][time] can lose a residual against a rounded mean. [Rolling tests][rolling] include cancellation. |
| 11 | Shared statistics · 004 | Partial | [Mean][moments] can lose the unit term between cancelling large terms. [Rolling tests][rolling] separate this from true overflow. |
| 12 | Ordering and timestamp admission · 001 | Partial | [Ordering][index] and [Rust timestamps][keys] preserve ties and UTC boundaries. [Python keys][pykeys] need representation and precision checks. |
| 13 | Result shape in module prose · 003 | Obsolete | [Panel source][panel] already describes the [ordered wire array][wire]. Host table views are separate. |
| 14 | Accumulation investigation · 004, 006, 008 | Partial | [Summation][sum] and [moments][moments] replaced ordinary reductions. [Rolling tests][rolling] exercise mixed signs, near constancy and asymmetric windows. |
| 15 | Scale restoration and ratios · 013, 017, 019 | Partial | [Pair tests][pairs], [allocations][weights] and [EWMA vectors][ewma] isolate unequal units, quotient cancellation and updated-state rounding. |
| 16 | Hidden intermediate failures · 010, 022 | Partial | [Risk ratios][ratios] avoid materializing raw SD. [Hampel tests][partitions] cover the strict comparison and the replacement median. |
| 17 | Capped neutral weights · 018 | Partial | [Cap allocation][cross] already checks capacity. [Allocation tests][weights] probe small residual budgets and extreme tails. |
| 18 | Admission, missingness and failure · 002, 012, 015 | Partial | [Parameter checks][types] and [schema][schema] constrain counts. [Admission corpus][admit] and [WASM panel conversion][wpanel] distinguish observations from controls. |
| 19 | Signed returns and lags · 005 | Partial | [Stable ratios][change] handle signed domains. [Lag dispatch][time] needs row context on overflow. See [estimator cases][estimates]. |
| 20 | Row trend · 009 | Implemented | [Window positions][time] retain gaps before calling [simple slope][moments]. [Rolling tests][rolling] include response scale and row count. |
| 21 | Exponential weights · 012 | Partial | [Decay normalization][time] uses `expm1` but tiny half-lives can overflow its argument. See [decay limits][ewma]. |
| 22 | EWMA state · 013 | Partial | [Running state][online] can lose a unit-span mean or an adjacent-level update. [EWMA cases][ewma] check state and projection. |
| 23 | Host outcomes · 002 and operation-specific floors | Partial | [Error kinds][errors], [shared estimates][estimates] and the host suites below distinguish missing cells, valid zeros and rejected calls. |
| 24 | Inclusive Hampel replacement · 022 | Partial | [MAD comparison][quantile] protects the strict cutoff. [Boundary tests][partitions] distinguish an unrepresentable replacement from an unchanged observation. |
| 25 | SVD neutralization · 020 | Partial | [Grouped design][multi] can allocate before checking solver capacity. [Fit tests][fit] probe rank, raw residuals and population scores. |
| 26 | Rolling regression · 021 | Partial | [Rolling design][multi] can classify a workspace failure as no fit. [Fit tests][fit] distinguish missing estimates from failed computation. |
| 27 | Pipeline and restoration · 003 | Partial | [Pipeline][panel] already checks keys and names up front. [Admission tests][admission] probe malformed results and serialization boundaries. |
| 28 | Breadth of numerical evidence · 004–008, 011–012, 014–016, 019, 022 | Partial | [Existing regressions][audit] include sample covariance. [Shared estimators][estimates], [rolling][rolling], [pair][pairs] and [partition cases][partitions] extend scale and boundary coverage. |
| 29 | SVD cutoff and residual threshold · 020–021 | Missing | [Analytical fits][fit] place designs on both sides of the [rank cutoff][svd] and residuals on both sides of the standardization bound. |
| 30 | Current cross-target evidence · 013 | Missing | [Historical bit checks][audit] describe one vector. The [shared cases][ewma] carry numerical references for additional spans, scales and gaps. |

**Previously closed work.** FEATURES-023 was outside those 30 entries. At baseline
the [combination path][multi] applied the accepted signed numerator and
present-column denominator, but ordinary addition could discard small weights
following a dominant one. The [combination tests][pairs] supplement
the [original averages][refs] with a case that exposes this baseline defect.

## Verification

The baseline had 85 passing Rust tests. Replaying the expanded integration
suite against unchanged production code at `54cce58c98` exposed 43 failures
in 147 tests, all in new controls. Baseline tests accessed the original public
columns and checked rejection on export. The revised API rejects invalid
columns earlier, at construction. The two new inline decay checks use
internal helpers and were run only on the revised source. All 149 revised
Features tests passed. The Core suite passed 2,546 tests. Its existing
ignored context-bump work exporter was excluded. The two
fixture harnesses each stop at their first failure, so these counts describe
test outcomes. A single failure can cover several defects.

The [shared inputs][estimates] contain 70 cases with 226 output cells and
14 rejected calls. [State references][ewma] add 45 cases with 152 cells.
The independent state calculation used exact input rationals, direct history
weights and pairwise differences with 800-digit decimal projections. Exact
weighted normal equations and group indicators independently reproduced
750 existing [fit reference][refs] cells within their original bounds.
The [derivations][notes] describe units, precision and comparison budgets.
The original volatility replay and all existing tolerances remain intact.

The Rust tests used rustc 1.100.1 (20ddd0171) on
`aarch64-apple-darwin`. The primary control was an unchanged production
worktree. All 85 original tests remained in the rerun. The additional
weighted-intercept control protects against an overflow introduced during
the change. It passes on the original revision and on the corrected code.
The [capacity sweep](../../../../finstack-quant/features/tests/data/capacity.json)
freezes all 200 inputs and signed targets with identical bits. Existing
thresholds, the five-point EWMA archive and original inputs are unchanged.

Both crate lints included benches. The Statements filter ran 16 EWMA
consumer tests. Criterion smoke mode passed 340 cases across
`features_hot_paths` (134), `features_scaling` (82), Core
`stats_operations` (80), `linalg_operations` (28) and Analytics
`analytics_scaling` (16 rolling-risk cases). These runs check execution
and the benchmarks' existing assertions. They establish no timing claims.

The dev package for `wasm32-unknown-unknown` used wasm-bindgen 0.2.130
and Node 26.7.0. All 216 Features facade tests passed, including 115 shared
estimator and state cases. The two regenerated Features schemas changed descriptions
only. Their compiled canonical forms and reported lengths match the files.

The dev PyO3 extension ran on CPython 3.14.9. All 268 Features tests
passed. Rust, Python and Node each ran the original exact volatility
replay alongside the independent numerical references. Qualification is
limited to these inputs and builds. The compensated state projects
subnormal volatility from its stored prior state, which has finite precision.
A complete history of arbitrary length is not retained. In Core, preparing an
OLS design retains its original predictors to certify exact fits on residual
underflow. That exceptional path can store a triangular set of rational
pivot rows in the number of terms.

The shared least-squares change also affects one generated
[Econometrics example](../../../../finstack-quant/econ/schemas/econ/1/report_fit.schema.json).
For the [fixed request](../../../../finstack-quant/econ/src/schema/reporting.rs),
centered sums are Sxx = 10, Sxy = 13 and Syy = 18. Hence R² is 169/180,
which rounds to 0.9388888888888889. The example increased by one binary64
step. The [independent check](../../../../finstack-quant/econ/tests/shared/reporting.rs)
already has this value and did not change.

The three scoped `mise run goldens` filters passed on all hosts.
Counts below are tests selected by substring. The `econ` filter also
selects vendor reconciliation. Core and Econometrics WASM checks were
rerun after package regeneration finished.

| Filter | Rust | Python | WASM |
|---|---:|---:|---:|
| `features` | 2 | 4 | 4 |
| `core` | 47 | 20 | 18 |
| `econ` | 58 | 54 | 55 |

### Workspace verification on 2027-01-01

The standard `mise run all` gate passed in stages. Generation ran through
`mise run gen-write` and the gate verified the resulting files. Lint and
dependency audits used the repository toolchain and existing advisory filters.
The full WASM run first exposed a lower-level message for unrepresentable
OLS coefficients. The solver now reports its original representation error.
The existing host assertion and the strengthened Rust check both pass.

The resumed WASM stage passed 249 unit and integration tests and 2,815 Node
tests on Node 26.13.0, plus declaration checks. Earlier native runs hit
the 60-second limit or lost Python workers. The final
`mise run all --from rust-test` used six nextest and three pytest workers
with the original selection and time limits. It passed 20,807 Rust tests,
10,084 Python tests and all 153 example notebooks, including both changed
notebooks. Nextest reported 194 skipped. The nightly slow, documentation
and doctest suites and the release tier were outside this run.

## Consumers and evidence limits

- [Python admission tests][pyadmit] cover mixed key representations, timestamp
  precision and UTC rollover. [WASM admission tests][wasmadmit] distinguish
  missing observations, invalid controls and invalid restored values.
- [Rust exports][exports] serve the [workspace API][root] and its [schema registry][registry].
  [Python transforms][py] and [WASM transforms][wasm] call the same Rust entry points.
  The [host ledger][parity] tracks the exposed names. [Panel examples][notebook]
  use the pipeline, single-column operations, pairwise statistics, neutralization
  and column averages.
- [Rust][estimator], [Python][pytest] and [WASM][jstest] consume fixed
  [estimator cases][estimates] and [EWMA cases][ewma].
  [Fixture notes][notes] cover the separate admission,
  grouped projection and multi-column references. [Cross-sectional goldens][goldens]
  cover their specified operations only.
- Hand calculations and external fits support numerical claims within the stated
  tolerances. Same-engine comparisons check invariants, and bit pins protect
  particular builds and vectors. Neither establishes general bit identity across
  targets under the [reproducibility tiers](../../../../INVARIANTS.md#21-reproducibility-tiers).
  See the [central inventory](../README.md#coverage) for adjacent scopes.

[exports]: ../../../../finstack-quant/features/src/lib.rs
[time]: ../../../../finstack-quant/features/src/timeseries.rs
[cross]: ../../../../finstack-quant/features/src/cross_sectional.rs
[index]: ../../../../finstack-quant/features/src/index.rs
[types]: ../../../../finstack-quant/features/src/types.rs
[keys]: ../../../../finstack-quant/features/src/keys.rs
[multi]: ../../../../finstack-quant/features/src/multi.rs
[schema]: ../../../../finstack-quant/features/src/schema.rs
[panel]: ../../../../finstack-quant/features/src/panel.rs
[moments]: ../../../../finstack-quant/core/src/math/stats/moments.rs
[ranks]: ../../../../finstack-quant/core/src/math/stats/ranks.rs
[quantile]: ../../../../finstack-quant/core/src/math/stats/quantile.rs
[online]: ../../../../finstack-quant/core/src/math/stats/online.rs
[ratios]: ../../../../finstack-quant/core/src/math/stats/risk_ratios.rs
[sum]: ../../../../finstack-quant/core/src/math/summation.rs
[change]: ../../../../finstack-quant/core/src/math/log_ratio.rs
[svd]: ../../../../finstack-quant/core/src/math/linalg/svd.rs
[rolling]: ../../../../finstack-quant/features/tests/features/rolling_contract.rs
[pairs]: ../../../../finstack-quant/features/tests/features/pair_contract.rs
[partitions]: ../../../../finstack-quant/features/tests/features/cross_contract.rs
[admission]: ../../../../finstack-quant/features/tests/features/admission_contract.rs
[audit]: ../../../../finstack-quant/features/tests/features/audit_regressions.rs
[fit]: ../../../../finstack-quant/features/tests/features/fit_contract.rs
[weights]: ../../../../finstack-quant/features/tests/features/weight_contract.rs
[errors]: ../../../../finstack-quant/features/tests/features/error_kinds.rs
[transforms]: ../../../../finstack-quant/features/tests/features/transforms.rs
[estimator]: ../../../../finstack-quant/features/tests/features/estimator_contract.rs
[panelcase]: ../../../../finstack-quant/features/tests/features/panel_contract.rs
[estimates]: ../../../../finstack-quant/features/tests/data/estimator_contract.json
[ewma]: ../../../../finstack-quant/features/tests/data/ewma_contract.json
[refs]: ../../../../finstack-quant/features/tests/data/reference_panels.json
[groups]: ../../../../finstack-quant/features/tests/data/grouped_projection.json
[admit]: ../../../../finstack-quant/features/tests/data/panel_admission.json
[signal]: ../../../../finstack-quant/features/tests/data/signal_numerics.json
[notes]: ../../../../finstack-quant/features/tests/data/README.md
[pyadmit]: ../../../../finstack-quant-py/tests/test_features_admission.py
[wasmadmit]: ../../../../finstack-quant-wasm/tests/facade/features_admission.test.mjs
[pykeys]: ../../../../finstack-quant-py/src/bindings/features/parse.rs
[py]: ../../../../finstack-quant-py/src/bindings/features/transforms.rs
[parity]: ../../../../finstack-quant-py/parity_contract.toml
[notebook]: ../../../../finstack-quant-py/examples/notebooks/03_analytics/feature_transforms.ipynb
[pytest]: ../../../../finstack-quant-py/tests/test_features_estimator_contract.py
[wpanel]: ../../../../finstack-quant-wasm/src/api/features/panel.rs
[wasm]: ../../../../finstack-quant-wasm/src/api/features/transforms.rs
[jstest]: ../../../../finstack-quant-wasm/tests/facade/features_estimator_contract.test.mjs
[root]: ../../../../finstack-quant/src/lib.rs
[registry]: ../../../../finstack-quant/src/schema.rs
[wire]: ../../../../finstack-quant/features/schemas/features/1/panel_transform_result.schema.json
[goldens]: ../../../../goldens/data/features/cross_section.json
