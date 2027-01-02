# finstack-quant-scenarios benchmarks

Two Criterion targets and one heap target, `memory`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

| Target | Measures |
| --- | --- |
| `scenarios` | One small scenario of each kind |
| `scenarios_scaling` | Growth with the number of operations, curves, bonds and specs |

```sh
mise run rust-bench-crate -- finstack-quant-scenarios scenarios
mise run rust-bench-crate -- finstack-quant-scenarios scenarios --filter '^curve_parallel_shock/'
mise run rust-bench-crate -- finstack-quant-scenarios scenarios_scaling --test
```

Every input is built in code. `support/` holds what the targets share. Before
timing, a case that applies a scenario runs it once and checks that the engine
reports no skipped operation. The results are checked in the crate's tests.

A timed run copies the market, and the model or bonds where there are any, and
then applies the scenario. The composition cases copy their specs. Curves,
hazard calibrations and bonds are built outside the timed loop.

## `scenarios`

The market has two discount curves of seven knots, three FX rates, two 3x3
volatility surfaces, a three-knot base correlation curve bound to a 125-name
Gaussian index, two hazard curves
calibrated to four par CDS spreads each, and three equity prices.

| Group | Cases |
| --- | --- |
| `scenario_composition` | `10_scenarios`: `compose_scenarios` over 10 specs of two operations |
| `curve_parallel_shock` | `single_curve`: one discount curve |
| `curve_node_shock` | `5_nodes`: five tenors of one discount curve |
| `fx_shock` | `single_pair` |
| `equity_shock` | `3_equities` in one operation |
| `vol_surface_shock` | `parallel`, and `bucket` over two expiries |
| `base_correlation_shock` | `parallel`, and `bucket` over two detachments |
| `statement_operations` | `forecast_percent` and `forecast_assign` on a node of eight quarters |
| `complex_multi_operation` | `10_operations`: curves, equity, FX, volatility and statements |
| `serde_roundtrip` | `serialize`, `deserialize` and `roundtrip` of a spec with 11 operations |
| `rate_bindings` | `with_rate_bindings`: a curve shock, then a statement node bound to the curve |
| `hazard_curve_shock` | `parallel_ig` and `node_hy`: four par CDS quotes are shocked and calibrated again |
| `credit_vol_shock` | `parallel`, and `bucket` over two expiries and two strikes |
| `instrument_spread_shock` | `by_type`: one bond |
| `comprehensive_credit_scenario` | `credit_stress`: two hazard curves, volatility, correlation and one bond |

## `scenarios_scaling`

| Group | Sizes | Measures |
| --- | --- | --- |
| `scaling_same_curve_ops` | 1, 8, 24 and 48 operations | Parallel shocks of one discount curve, one after the other |
| `scaling_hierarchy_curves` | 16, 64 and 128 curves | One hierarchy shock over discount curves of seven knots |
| `scaling_hierarchy_par_cds_10_knots` | 2, 4 and 8 curves | One hierarchy shock over hazard curves, each calibrated again to ten par CDS quotes |
| `scaling_instrument_spread` | 50, 200 and 500 bonds | One spread shock by instrument type |
| `scaling_time_roll_instruments` | 10, 40 and 80 bonds | A one-month roll. The carry of each bond is computed in parallel |
| `scaling_compose` | 10, 50 and 200 specs | `compose_scenarios` |

## Memory

`memory` reports the peak heap bytes and the number of allocations of five large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `scaling_hierarchy_curves/128` | One hierarchy shock over 128 discount curves |
| `scaling_hierarchy_par_cds_10_knots/8` | One hierarchy shock over eight hazard curves, each calibrated again |
| `scaling_instrument_spread/500` | One spread shock on 500 bonds |
| `scaling_time_roll_instruments/80` | A one-month roll of 80 bonds |
| `scaling_compose/200` | `compose_scenarios`, 200 specs |

The copies of the inputs that a timed run makes are counted.

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-scenarios > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-scenarios > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Timings

This file holds no timings. Criterion writes them to `target/criterion/`. Use
`--save-baseline <name>` and `--baseline <name>` to compare two revisions.
