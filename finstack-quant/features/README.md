# finstack-quant-features

Vectorized panel feature transforms for Finstack Quant. The crate turns a flat
value column plus grouping keys into derived feature columns, either
backward-looking per entity (time-series) or partitioned per timestamp
(cross-sectional). Values are `Option<f64>`; `None` and non-finite inputs are
excluded from calculations. Rolling aggregates may still emit at a missing row
when its row window has enough finite observations; current-value transforms
(lag, returns, z-score, rank, filters, drawdown, EWMA, regression residuals)
require a finite current input. Fill and mask operations explicitly handle missing rows.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Position in the stack

A bindings-facing leaf. Depends on `finstack-quant-core` (plus `serde` / `serde_json` /
`schemars` for the JSON entry points and `time` for timestamp keys); no other domain crate depends on it. Its only consumers are the umbrella crate, which re-exports it
as `finstack_quant::features`, and the two binding crates
`finstack-quant-py` and `finstack-quant-wasm`.

There is no financial-domain type here: no `Money`, no currency or day-count
handling. Keys are opaque `String`s sorted lexicographically, so callers pass
ISO-8601 dates (or any other lexicographically ordered key) as strings.
`datetime_order_key` and `naive_datetime_order_key` format native timestamps
in years 0001 through 9999 as such keys. Python accepts one representation
per column (string, date, naive datetime or aware datetime). Datetimes must
resolve to whole nanoseconds and UTC offsets to whole seconds. The year check
follows UTC conversion for aware timestamps. Errors are `finstack_quant_core::Error`; the crate defines no error
type of its own.

## Public API

| Function | Role |
|----------|------|
| `transform_timeseries` | Backward-looking transform per entity, ordered by a sortable key |
| `transform_cross_sectional` | Transform a value column across entities within each time partition |
| `transform_panel_json` | Apply a JSON-specified pipeline of named time-series and cross-sectional operations |
| `transform_panel` | Rust typed-spec variant of `transform_panel_json` with ordered result columns |

These entry points return `finstack_quant_core::Result`. Outputs preserve input
order and length; element `i` of the output corresponds to element `i` of
`values`. Rust transforms accept typed operation selectors. Python and WASM
bindings convert host operation names to those selectors. Rust callers use `TimeSeriesOp`, `CrossSectionalOp`, `PairwiseOp`,
`PanelTransformSpec`, `PanelOperation`, `PanelTransformResult`, and
`PanelTransformColumn` to avoid string dispatch. Each op enum implements
`FromStr` for the canonical snake_case names accepted by the string entry
points.

## Time-series operations

`transform_timeseries(values, entity, order, op, params)` groups rows by
`entity`, sorts each group by `order` (then by input index as a stable
tie-break), and applies `op` within the group.

| `op` | Params (defaults) | Behavior |
|------|-------------------|----------|
| `returns` | `periods` (1) | Simple return `v_t / v_{t-periods} - 1` |
| `log_returns` | `periods` (1) | `ln(v_t / v_{t-periods})`; `None` when the ratio is not positive |
| `diff` | `periods` (1) | Difference `v_t - v_{t-periods}` |
| `lag` | `periods` (1) | Value shifted forward by `periods` |
| `rolling_mean` | `window` (1), `min_periods` (`window`) | Mean over the trailing window |
| `rolling_sum` | `window` (1), `min_periods` (`window`) | Sum over the trailing window |
| `rolling_std` | `window` (1), `min_periods` (`window`) | Sample (Bessel-corrected) std; requires at least 2 finite points |
| `rolling_min` | `window` (1), `min_periods` (`window`) | Minimum over the trailing window |
| `rolling_max` | `window` (1), `min_periods` (`window`) | Maximum over the trailing window |
| `rolling_zscore` | `window` (1), `min_periods` (`window`) | Current value z-score against the trailing window; cannot pass `(n - 1) / sqrt(n)` for `n` values |
| `rolling_robust_zscore` | `window` (1), `min_periods` (`window`) | Current value's distance from the trailing median in normal-consistent median absolute deviations; no cap |
| `rolling_rank` | `window` (1), `min_periods` (`window`) | Current value percentile rank against the trailing window |
| `rolling_quantile` | `window` (1), `min_periods` (`window`), `quantile` (0.5) | Quantile over the trailing window |
| `rolling_skew` | `window` (1), `min_periods` (`window`) | Pandas / Fisher G1 skewness over the trailing window |
| `rolling_kurtosis` | `window` (1), `min_periods` (`window`) | Pandas / Fisher G2 excess kurtosis over the trailing window |
| `rolling_slope` | `window` (1), `min_periods` (`window`) | Linear trend slope per row position; missing rows retain their time gap |
| `rolling_sharpe` | `window` (1), `min_periods` (`window`), `risk_free` (0.0) | Period feature `(mean - risk_free) / sample_std`; not the annualized `analytics` Sharpe |
| `rolling_winsorize` | `window` (1), `min_periods` (`window`), `lower` (0.01), `upper` (0.99) | Clamp current value to trailing quantile bounds |
| `drawdown` | — | Current drawdown from the running peak |
| `hampel_filter` | `window` (1), `min_periods` (`window`), `threshold` (3.0) | Replace outliers with trailing median |
| `exponential_decay_weights` | `window` (1), `half_life` (required) | Current row's normalized exponential-decay weight |
| `ewma_mean` | `span` (required) | Pandas-span EWMA mean of a **return** series (`alpha = 2 / (span + 1)`) |
| `ewma_vol` | `span` (required) | Centered pandas-span EWMA volatility of a **return** series; first finite observation is `None` |
| `ewma_zscore` | `span` (required) | `(x - ewma_mean) / ewma_vol` on the same shared state; `None` on the first finite observation, `0.0` for constant data; cannot pass `sqrt((1 - alpha) / alpha)` |

Notes:

- `returns` and `log_returns` yield `None` for a zero prior value.
  A zero current level gives a simple return of −1 against a nonzero prior.
  Log returns require two nonzero levels of the same sign, including two
  negative levels. Both operations count finite observations within an entity.
  Non-finite arithmetic results raise a validation error; they are not missing data.
- Rolling windows span rows and require `min_periods <= window`; a row is `None` until at least
  `min_periods` finite values are present. Some operations raise the effective
  minimum: `rolling_std`, `rolling_zscore`, `rolling_robust_zscore`,
  `rolling_slope`, and `rolling_sharpe` require at least 2 finite points; `rolling_skew` requires
  at least 3 (Fisher G1); `rolling_kurtosis` requires at least 4 (Fisher G2).
  Constant windows emit `0.0` for `rolling_std`, `rolling_zscore` and
  `rolling_slope`, and `None` for `rolling_sharpe`, `rolling_skew` and
  `rolling_kurtosis`, which have no value without dispersion.
- `rolling_zscore` and `ewma_zscore` count the current value in their own mean
  and deviation, so one bad print cannot score high: 6 values cap
  `rolling_zscore` at 2.04, a score of 3 needs at least 11, and span 6 caps
  `ewma_zscore` at 1.58. Use `rolling_robust_zscore` to flag such prints. It
  needs at least 2 finite points, gives `0.0` for a constant window, and `None`
  when more than half of a varying window holds one value, as for the daily
  changes of a rarely marked bond.
- `ewma_corr` equals pandas `ewm(span, adjust=False).corr` on the complete
  pairs. `alpha = 2 / (span + 1)`, so a RiskMetrics decay of 0.94 is span 32.3.
  It removes both means, unlike the RiskMetrics formula. Zero dispersion on
  either side gives `None`, including at span 1. Two pairs with variation on
  both sides at span greater than 1 give 1 or −1 if the minimum count is met.
  For two unrelated series at span 60 the average size of the result is
  0.36 after 10 pairs and 0.14 after 60, against 0.10 in the long run.
  `econ::dcc` is the function for a forecast.
- `drawdown` expects a positive level series (e.g. cumulative value); it reports
  `(value - running_peak) / running_peak`. Nonpositive and missing levels
  yield `None` and leave the entity's peak unchanged.
- `rolling_sharpe` is a period feature `(mean - risk_free) / sample_std` on a
  **return** series. It is not annualized and is not the `analytics`
  `rolling_sharpe` (annualized excess / vol). `risk_free` defaults to `0.0`
  in the same units and over the same period as each return.
- EWMA operations require a finite pandas `span >= 1` (`alpha = 2 /
  (span + 1)`), not a RiskMetrics `lambda`. Pass **returns**, not prices.
  `ewma_mean`, `ewma_vol`, and `ewma_zscore` share one `adjust=False`
  centered, biased variance recursion (`ignore_na=True`, `bias=True` for
  pandas variance comparisons); missing rows skip without decaying. The first
  finite observation has mean `x`; volatility and z-score are `None`. From the
  second finite observation, a constant series has volatility and z-score `0.0`.

## Cross-sectional operations

`transform_cross_sectional(values, time_key, op, params, groups)` partitions rows by
`time_key` (or exact `(time_key, group)` sub-partitions when `groups` is supplied) and applies `op` independently within each partition (partitions are
processed in sorted-key order).

| `op` | Params (defaults) | Behavior |
|------|-------------------|----------|
| `zscore` | — | `(v - mean) / std` using the population std; `0.0` for constant values |
| `demean` | — | `v - mean` |
| `rank` | — | Percentile rank in `[0, 1]`; ties share the lowest rank; a single element maps to `0.0` |
| `percentile_rank` | — | Open-interval percentile rank using average tied positions |
| `quantile_bucket` | `buckets` (10) | Integer bucket label from `0` to `buckets - 1` |
| `robust_zscore` | — | Median/MAD z-score with normal-consistency scaling |
| `minmax_scale` | — | Scale finite values to `[0, 1]` within the partition |
| `clip` | `lower` (`-inf`), `upper` (`inf`) | Clamp to explicit value bounds |
| `clip_by_sigma` | `sigma` (3.0) | Clamp to `mean ± sigma * population_std` |
| `normal_score_transform` | — | Map open-interval percentile ranks to standard-normal scores |
| `long_short_weights` | — | Demean signal values and normalize by gross absolute exposure |
| `cap_weights` | `max_abs` (1.0) | Final absolute cap with zero net and unit gross exposure; infeasible caps fail |
| `fill_missing` | `value` (0.0) | Replace missing or non-finite values with a constant |
| `is_finite` | — | Emit `1.0` for finite inputs and `0.0` otherwise |
| `nan_mask` | — | Emit `1.0` for missing/non-finite inputs and `0.0` otherwise |
| `winsorize` | `lower` (0.01), `upper` (0.99) | Clamp to the linearly interpolated `lower`/`upper` sample quantiles |

`winsorize` requires `0 <= lower <= upper <= 1` and returns a validation error
otherwise. `cap_weights` requires `0 < max_abs <= 1`. It preserves the signs
of the demeaned signal, allocates gross exposure `0.5` to each side, and caps
positions before redistributing remaining exposure proportionally on that side.
Each side needs at least `ceil(0.5 / max_abs)` nonzero signals; otherwise the
call fails. A constant signal produces zero weights. Missing signals stay missing.
`hampel_filter` replaces a nonzero deviation from a zero-MAD median with that median.

## Multi-input and pipeline helpers

| Function | Role |
|----------|------|
| `combine_columns` | Row-wise weighted average of several columns, `sum(w * x) / sum(abs(w))` over the columns present; `weights` (default 1 each, a negative one flips the sign, zero ignores the column) and `min_count` (default: every column with a nonzero weight) |
| `neutralize` | Cross-sectional OLS residuals after exposures, `groups` such as sectors, or both, with optional regression `weights` (`fit_intercept` default `true`, `output` `"residual"` or `"zscore"`); a date with no usable row stays missing, and any other singular or underdetermined date fails. One slope for all dates, with standard errors, is `econ::fixed_effects` |
| `transform_timeseries_pairwise` | Statistics of two columns: rolling covariance, correlation and beta (`rolling_cov`, `rolling_corr`, `rolling_beta`: `window`, `min_periods`), and exponentially weighted correlation (`ewma_corr`: `span`, `min_periods`, default the span rounded up). `rolling_beta` is the quick form for one factor: 3.2 s against 14.5 s with `rolling_regression` for 378,000 rows at window 252 |
| `rolling_regression` | Per-entity rolling OLS on named factors: `intercept`, `beta_<name>`, `r_squared` and `residual` columns (`window`, `min_periods`, `fit_intercept` default `true`). A window that cannot be fitted is missing (unlike `neutralize`). One series without gaps, with standard errors, is `econ::rolling_linear` |
| `risk_scaled_weights` | Inverse-vol scale, demean, then gross-normalize so each cross-section is dollar-neutral |

Python callers can pass pandas or Polars series directly as row-aligned value
and key columns. For indexed data, pass the relevant index values as the key
column. `transform_panel` returns a `PanelTransformResult`, which can export
pandas, Polars, or Arrow tables. Pass the source index to `to_pandas(index=...)`
to preserve it.

Date-like Python keys use one binding conversion for direct and panel calls: aware datetimes are normalized to UTC with
fixed nanosecond precision; naive datetimes retain wall time with the same
precision. A key column must not mix aware and naive datetimes. Strings remain
opaque; temporal strings must use a consistent timezone and precision. Python
panel values normalize NaN and infinities to missing, just like direct calls.

## Quick examples

### Time-series returns and rolling std

```rust
use finstack_quant_features::{transform_timeseries, TimeSeriesOp};
use serde_json::json;

fn example() -> finstack_quant_core::Result<()> {
let values = vec![Some(12.0), Some(10.0), Some(21.0), Some(20.0)];
let entity = vec!["A".into(), "A".into(), "B".into(), "B".into()];
let order = vec![
    "2026-01-02".into(),
    "2026-01-01".into(),
    "2026-01-02".into(),
    "2026-01-01".into(),
];

let returns = transform_timeseries(
    &values,
    &entity,
    &order,
    TimeSeriesOp::Returns,
    Some(&json!({"periods": 1})),
)?;
let rolling_std = transform_timeseries(
    &values,
    &entity,
    &order,
    TimeSeriesOp::RollingStd,
    Some(&json!({"window": 2, "min_periods": 2})),
)?;
assert_eq!(returns.len(), values.len());
assert_eq!(rolling_std.len(), values.len());
Ok(())
}
```

### Cross-sectional rank and winsorize

```rust
use finstack_quant_features::{transform_cross_sectional, CrossSectionalOp};
use serde_json::json;

fn example() -> finstack_quant_core::Result<()> {
let values = vec![Some(1.0), Some(2.0), Some(100.0), Some(5.0)];
let time_key = vec![
    "2026-01-01".into(),
    "2026-01-01".into(),
    "2026-01-01".into(),
    "2026-01-02".into(),
];

let _ranks = transform_cross_sectional(&values, &time_key, CrossSectionalOp::Rank, None, None)?;
let _winsorized = transform_cross_sectional(
    &values,
    &time_key,
    CrossSectionalOp::Winsorize,
    Some(&json!({"lower": 0.0, "upper": 0.5})),
    None,
)?;
Ok(())
}
```

### JSON pipeline

`transform_panel_json` runs a list of named operations **sequentially**. Each
operation reads the previous column by default; set `input` to `"values"` to
branch from the raw column, or to an earlier operation name. The result is a
JSON object with a single `columns` array, one entry per operation in request
order, each carrying that operation's `name` and its output `values`.
`transform_panel` accepts the same model as Rust structs and returns the
equivalent `PanelTransformResult`. Rust callers use `get_column(name)` for
exact lookup, `get_columns()` for an ordered slice and `into_columns()` to
take ownership. Creating a result with `PanelTransformResult::new(columns)`
or restoring JSON checks every name, length and present cell before lookup.
Every supplied key must be aligned even if no operation uses it.
Time-series operations require `entity` and `order`. Cross-sectional operations
require `time_key`. Operation names must be unique,
non-empty, and must not be the reserved name `values`.

```rust
use finstack_quant_features::transform_panel_json;
use serde_json::json;

fn example() -> finstack_quant_core::Result<()> {
let spec = json!({
    "values": [10.0, 12.0, 20.0, 21.0],
    "entity": ["A", "A", "B", "B"],
    "order": ["2026-01-01", "2026-01-02", "2026-01-01", "2026-01-02"],
    "time_key": ["2026-01-01", "2026-01-02", "2026-01-01", "2026-01-02"],
    "operations": [
        {"name": "ret1", "family": "timeseries", "op": "returns", "params": {"periods": 1}},
        {"name": "rank", "family": "cross_sectional", "op": "rank", "input": "values"}
    ]
});

let result_json = transform_panel_json(&spec.to_string())?;
// result_json => {"columns": [{"name": "ret1", "values": [...]}, ...]}
let _ = result_json;
Ok(())
}
```

The spec uses `serde(deny_unknown_fields)`; unrecognized keys are rejected.

## Conventions

- Keys are opaque `String`s. Time order is lexicographic, so callers who want
  calendar order must pass ISO-8601 (or any other lexicographic clock).
- `periods` (`returns`, `log_returns`, `diff`, `lag`) counts **finite
  observations** (observation time): a missing row never advances the lag.
  `half_life` and EWMA `span` likewise only advance on finite rows. Rolling
  `window`s span the trailing `window` rows of the entity (not calendar days);
  only finite rows inside the window contribute and `min_periods` of them are
  required. Callers who need business-day half-lives must resample first.
  There is no calendar-aware window implementation.
- Omit a panel operation's `params` object to use defaults. The schema and
  engine reject explicit nulls, null members, unknown keys and nonnumeric
  members. EWMA requires `span` and exponential decay requires `half_life`.
  Rust checks `min_periods <= window` and ordered bounds after resolving
  defaults. Column lengths and references are also checked during execution.
- Inputs are `Option<f64>`; `None` and non-finite values are treated as missing
  and are excluded. Rolling aggregates can emit at missing rows;
  current-value transforms require a finite current observation.
- Output length and ordering always match the input `values` column.
- Standard deviation is sample (Bessel-corrected) for `rolling_std` and
  population for cross-sectional `zscore`.
- Counts (`periods`, `window`, `min_periods`, `buckets`) must be whole numbers in
  1 through 4,294,967,295 on native and wasm32. Integer-valued JSON numbers such
  as `1.0` are accepted. The check applies to the decoded binary64 value.
  A nonzero fractional part is rejected without rounding to a count.
- Dimensionless statistics use scaled calculations rather than an absolute
  variance cutoff. Exactly degenerate samples keep the documented zero result.
- OLS uses a scaled SVD design with a relative rank threshold; exact-fit residuals
  within solver roundoff are zeroed before standardization.
- `risk_scaled_weights` requires common volatility units and horizon. Negative
  volatility is invalid even for missing signals. Zero and nonfinite estimates
  produce missing weights. Exactly proportional pairs give zero. The calculation
  checks indistinguishable ratios against their original binary64 inputs,
  and rejects unresolved precision or a nonzero weight outside binary64 range.
- Median and MAD retain both middle observations through scoring. Hampel uses
  the original trailing window and replaces a value only when its deviation
  strictly exceeds the band, including when the MAD is zero.
- Operation parameters are validated even for empty or unready inputs. Arithmetic
  failures raise validation errors in Rust, `ValueError` in Python, and
  `FinstackError` with `kind="validation"` in WASM, including JSON pipelines.
- `drawdown` takes a **level** series (`value / running_peak - 1`). The
  `analytics` drawdown takes **returns**.
- `rolling_sharpe` is a period feature `(mean - risk_free) / sample_std` on
  returns, not the annualized `analytics` / GIPS Sharpe. `risk_free` defaults
  to `0.0` in the same units as the return series.
- `transform_panel_json` is sequential. Use `input: "values"` to branch from the
  raw column.

## Bindings

- **Python** — compiled entry points under `finstack_quant.features`, declared
  in [`parity_contract.toml`](../../finstack-quant-py/parity_contract.toml).
- **WASM** — the same entry points in camelCase through the `features`
  namespace ([`exports/features.js`](../../finstack-quant-wasm/exports/features.js)):
  `transformTimeseries`, `transformCrossSectional`, `transformPanelJson`,
  `transformTimeseriesPairwise`, `combineColumns`, `neutralize`,
  `riskScaledWeights`, `rollingRegression`. JavaScript
  callers pass `number | null` arrays for values and plain objects for params.

Rust transforms use typed operation selectors. Both bindings convert host
operation names to those selectors and call the same canonical functions.
`transform_panel` / `transformPanel` expose the typed panel pipeline;
`transform_panel_json` / `transformPanelJson` provide its JSON wire form.

## Related

- `finstack-quant-core` — provides `Error`/`Result` used for validation failures.
- `finstack-quant` — re-exports this crate as `finstack_quant::features`.

## Tests

The integration suite is one test binary with its modules in
[`tests/features/`](tests/features); shared reference values are in
[`tests/data/`](tests/data). Criterion targets live under [`benches/`](benches).

## Verification

```bash
mise run rust-lint-crate -- finstack-quant-features
mise run rust-test-crate -- finstack-quant-features
```

The WASM signatures of these transforms come from their `#[wasm_bindgen]`
attributes; `mise run wasm-test` type-checks the published declarations.

Workspace gates (`mise run rust-lint`, `mise run rust-test`, `mise run rust-doc`
— the last one runs doctests) are what CI enforces. Use `cargo nextest`, not
`cargo test`, for crate-scoped runs; see
[`CONTRIBUTING.md`](../../CONTRIBUTING.md).
