# finstack-quant-statements benchmarks

Two Criterion targets and one heap target, `memory`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

| Target | Measures |
| --- | --- |
| `statements_operations` | Each operation on models of 4 to 24 periods and at most 50 nodes |
| `statements_scale` | Growth of evaluation with paths, periods and formulas |

```sh
mise run rust-bench-crate -- finstack-quant-statements statements_operations
mise run rust-bench-crate -- finstack-quant-statements statements_operations --filter '^model_building/'
mise run rust-bench-crate -- finstack-quant-statements statements_scale --test
```

Every input is built in code. `support/` holds the models that `memory` shares
with the timed cases. The formula check cases confirm before timing that the check
covers every period. The results are checked in the crate's tests.

## `statements_operations`

Models have four quarters unless the table says otherwise.

| Group | Cases |
| --- | --- |
| `model_building` | `simple_value_model` with 1 node, `computed_nodes_model` with 5 and `large_model_50_nodes` |
| `model_evaluation` | `evaluate_value_only`, `evaluate_with_calculations`, `evaluate_with_timeseries`, `evaluate_50_nodes`, and `evaluate_24_periods` with 24 months |
| `dsl_operations` | `parse_simple_formula`, `parse_complex_formula`, `parse_timeseries_formula`, `compile_simple_ast`, `compile_complex_ast` |
| `forecast_methods` | `forecast_forward_fill`, `forecast_growth_rate`, `forecast_seasonal`, `forecast_lognormal`: three forecast quarters |
| `registry_operations` | `create_empty_registry`, `load_builtin_metrics`, `lookup_metric`, `check_metric_exists` |
| `results_export` | `export_to_long_table` and `export_to_wide_table` with 3 nodes, `export_large_to_long_table` and `export_large_to_wide_table` with 21 nodes and 24 months |
| `serialization` | `serialize_model_to_json` and `deserialize_model_from_json` of a model with 5 nodes |
| `end_to_end` | `simple_pl_model` and `complex_financial_model`: build and evaluate |

The export cases time `to_table_long` and `to_table_wide` on results that are
already evaluated.

## `statements_scale`

| Group | Cases | Measures |
| --- | --- | --- |
| `monte_carlo_scaling` | `1000` | 1,000 paths of a normal forecast over eight quarters, with two formulas |
| `rolling_window_scaling` | `rolling_count/25`, `long_history/120` | 25 rolling means of one input over 24 and 120 quarters, with windows of 2 to 7 |
| `large_lbo_model` | `evaluate/100x60`, `prepared/100x60` | 100 nodes over 60 months, with the preparation inside or outside the timed loop |
| `formula_check_scaling` | `60`, `120`, `240`, and `eligible_lag/` with the same sizes | One check on a model of 100 nodes over that many months: a condition on the current month, or one that reads the month before and has an eligibility formula |

Throughput counts paths, formula cells, model cells and checked periods, in the
order of the table.

## Memory

`memory` reports the peak heap bytes and the number of allocations of four large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `monte_carlo_scaling/1000` | `evaluate_monte_carlo`, 1,000 paths over eight quarters |
| `rolling_window_scaling/long_history/120` | `evaluate`, 25 rolling means over 120 quarters |
| `large_lbo_model/evaluate/100x60` | `evaluate`, 100 nodes over 60 months |
| `results_export/export_large_to_long_table` | `to_table_long`, 21 nodes over 24 months |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-statements > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-statements > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Timings

This file holds no timings. Criterion writes them to `target/criterion/`. Use
`--save-baseline <name>` and `--baseline <name>` to compare two revisions.
