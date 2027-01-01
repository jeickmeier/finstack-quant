# finstack-quant-attribution benchmarks

Two Criterion targets and one heap target, `memory`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

| Target | Measures |
| --- | --- |
| `attribution` | Each public call at one size |
| `attribution_scale` | Growth with the number of bonds, positions and curves |

```sh
mise run rust-bench-crate -- finstack-quant-attribution attribution
mise run rust-bench-crate -- finstack-quant-attribution attribution_scale --filter '^attribution/taylor/'
mise run rust-bench-crate -- finstack-quant-attribution attribution_scale --test
```

Every input is built in code, outside the timed loop unless the table says
otherwise. A bench checks no results. Those checks are in the crate's
[tests](../tests).

The bonds have a 5% coupon and a notional of one million. The two markets are one
day apart. The USD discount curve is flat at 4% on eight knots and moves by 5 bp
in `attribution` and by 1 bp in `attribution_scale`. The `fat_market` and
`all_fat` cases add a hazard curve and an inflation curve of ten knots, an FX rate
and an equity price. The bond does not use them, so these cases show the cost of
saving and restoring more market data.

## `attribution`

The first three ids have no group. The others are in `attribution_hot_paths`.

| Case | Measures |
| --- | --- |
| `parallel_1_bond` | `attribute_pnl` with the parallel method on a 5-year bond, run in parallel |
| `waterfall_1_bond` | The waterfall method in the default factor order |
| `parallel_5_bonds` | The parallel method on five bonds of 3 to 11 years |
| `simple_bridge_1_bond` | `pnl_bridge`, which prices twice |
| `metrics_based_precomputed_1_bond` | `attribute_pnl_metrics_based` on valuations made before timing |
| `taylor_1_bond`, `taylor_gamma_1_bond` | The Taylor method without and with gamma |
| `parallel_serial_1_bond` | The parallel method, run serially |
| `parallel_fat_market_1_bond`, `waterfall_fat_market_1_bond` | The same bond with more market data |
| `equity_parallel_1` | A spot equity position |
| `fx_translate_1_bond` | `translate_to_target_currency` from EUR to USD |
| `long_rows_1_bond` | `to_long_table` |
| `snapshot_extract_restore_rates`, `snapshot_extract_restore_all_fat` | `MarketSnapshot::extract` and `restore_market` |
| `return_contribution_1k`, `return_contribution_brinson_1k`, `return_contribution_json_1k` | 1,000 positions: weight times return, with Brinson effects, and from and to JSON |
| `spec_execute_1_bond` | `attribute_pnl_envelope`, which rebuilds the market from the spec |

## `attribution_scale`

| Group | Cases | Sizes |
| --- | --- | --- |
| `attribution` | `simple_bridge`, `metrics_based`, `metrics_based_precomputed`, `parallel`, `parallel_serial`, `waterfall`, `taylor` | 10, 100 and 1,000 bonds of 1 to 10 years |
| `attribution_credit` | `parallel_with_credit_model` | 200 bond specs that share a credit factor model |
| `return_contribution` | `gross`, `brinson` | 100, 1,000 and 10,000 positions |
| `snapshot_extract_restore` | `rates` | 1, 10 and 50 discount curves |

`simple_bridge` is the baseline for the methods. `metrics_based` includes the two
valuations of each bond. The first two groups take 10 samples and the others 20.

## Memory

`memory` reports the peak heap bytes and the number of allocations of three large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `attribution_credit/parallel_with_credit_model/200` | The parallel method on 200 bond specs with a credit factor model |
| `return_contribution/brinson/10000` | `attribute_return_contribution`, 10,000 positions with Brinson effects |
| `attribution_hot_paths/return_contribution_json_1k` | The same call without Brinson effects on 1,000 positions, from and to JSON |

The first case attributes one bond after the other and keeps no result, so its peak
is that of one bond and its allocation count covers all 200.

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-attribution > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-attribution > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Timings

This file holds no timings. Criterion writes them to `target/criterion/`. Use
`--save-baseline <name>` and `--baseline <name>` to compare two revisions. Keep
the three ids without a group stable for those comparisons.
