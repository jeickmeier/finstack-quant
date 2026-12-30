# finstack-quant-features benchmarks

Two Criterion targets, registered in [`../Cargo.toml`](../Cargo.toml) with
`harness = false`. The crate sets `autobenches = false`, so a new file here is
inert until it is added as a `[[bench]]` target.

| Target | Measures |
| --- | --- |
| `features_hot_paths` | Absolute cost of each public entry point for a small, a medium and a large universe |
| `features_scaling` | Growth with rows, window, cross-section width, columns and factor count |

```sh
mise run rust-bench-crate -- finstack-quant-features features_hot_paths
```

Every input is built in the bench. The results are checked in the crate's tests
and in [`goldens/`](../../../goldens/README.md).

## `features_hot_paths`

Sizes are names by days. Rolling windows are 63 days unless the id says
otherwise, and a panel has three factors and ten groups.

| Cases | Sizes |
| --- | --- |
| `cross_section::*`, `grouped::zscore`, `risk_scaled_weights`, `panel::rank_to_weights`, `combine_columns`, `neutralize`, `neutralize::zscore` | 100, 500 and 2,000 by 252 |
| `timeseries::` `returns`, `log_returns`, `lag`, `drawdown`, `ewma_mean`, `ewma_zscore`, and `neutralize::groups+weights` | 100, 250 and 500 by 252 |
| Other rolling `timeseries::*`, `pairwise::*`, `panel_spec` and `panel_json` | 50, 100 and 200 by 252 |
| `timeseries::rolling_winsorize` | 25, 50 and 100 by 126 |
| `rolling_regression` | 20, 40 and 60 by 126 |
| `panel_transport/{native,ties}/{typed,json}` | 100 names by 252, 504 and 1,260 |

Each time-series call first sorts every row by name and date, so those cases
stop at smaller universes. `lag` does almost nothing after that sort. Compare it
with a rolling case to separate the window work from the sort.

`cross_section::weights_from_rank` turns fixed ranks into weights, apart from
the ranking. In `panel_transport` the `ties` input is a sell, hold or buy flag
with a quarter of the names missing, and the `json` cases include decoding and
encoding.

Transforms that share a kernel have one case: `rolling_mean` stands for
`rolling_sum`, `rolling_min` for `rolling_max`, and `ewma_zscore` for `ewma_vol`.

## `features_scaling`

| Group | Sizes |
| --- | --- |
| `scaling_returns`, `scaling_zscore_names` | 50, 100, 200 and 400 names by 252 days |
| `scaling_rolling_mean_rows`, `scaling_grouped_zscore`, `scaling_ewma_corr_rows` | 50, 100 and 200 names by 252 days |
| `scaling_neutralize_groups` | The same, with ten groups and weights |
| `scaling_rolling_mean_window`, `scaling_exp_decay_window` | Windows of 21, 63, 126 and 252 at 100 by 252 |
| `scaling_rolling_rank_window`, `scaling_hampel_window`, `scaling_pairwise_corr_window` | Windows of 21, 63 and 126 at 100 by 252 |
| `scaling_rolling_regression_window` | Windows of 21, 42 and 63 at 50 by 126 |
| `scaling_combine_columns` | 2, 4 and 8 columns at 100 by 252 |
| `scaling_neutralize_factors` | 1, 2, 3 and 5 factors at 100 by 252 |
| `scaling_partition` | Cells of 10, 50 and 200 names, 2,520 cells each: one year of ten sectors in universes of 100, 500 and 2,000 names. Also 100 names over 252, 1,260 and 2,520 days |
| `scaling_partition/*/sparse_ties` | 384 groups of 100 that are constant, hold one observation or are empty |
| `scaling_mixed_partitions` | 1, 32 and 1,024 repetitions of five small groups that leave the ordinary path |
| `risk_scaled_weights/reject_precision` | A group of 1,467 that exceeds the precision budget |

Read the time per element across sizes. Flat is linear, and rising means a
super-linear term. A window sweep may rise where the transform reads its whole
window for each row.

## Fixtures

[`support/fixtures.rs`](support/fixtures.rs) builds the panels with `feature_panel`
from a seed: returns between -2% and 2%, volatilities between 1% and 3%,
exposures, group labels and ISO dates from 2020-01-01. Every 20th row is missing.
When the number of names is a multiple of 20 the same names are always missing.
Otherwise the gaps move from name to name, so more windows are incomplete.

[`support/partition_sweep.rs`](support/partition_sweep.rs) holds the partition
groups of `features_scaling`.

## Adding a case

- Put a new entry point in `features_hot_paths`. Add a sweep to
  `features_scaling` when its cost can grow faster than its input.
- Build the panel outside `b.iter`, from a seed. Give a sweep at least three
  sizes, each one a desk would meet, and set its throughput.

Benches are measurements, not gates. No gate stage compiles them, so lint them
after a change:

```sh
mise run rust-lint-crate -- finstack-quant-features --benches
```
