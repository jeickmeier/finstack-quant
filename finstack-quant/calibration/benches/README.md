# finstack-quant-calibration benchmarks

Seven Criterion targets and one heap target, `memory`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

| Target | Measures |
| --- | --- |
| `calibration` | Plans of a discount and a forward step, both solvers on deposits, and rate risk that replays a calibration |
| `df_bootstrap` | Bootstrap of an overnight discount curve on 8, 16 and 22 quotes |
| `fwd_curve` | A three-month forward curve on 4, 8 and 12 contracts |
| `global_calibration` | One global solve against the bootstrap, for discount and hazard curves |
| `credit_calibration` | Issuer hazard curves, single-quote rebuilds, base correlation and credit option volatility |
| `credit_cs01_pricing` | Credit risk that recalibrates par spreads: swaps, options, indices and tranches |
| `sabr_slice` | An equity volatility surface with one SABR fit per expiry, on 5, 21 and 41 strikes |
| `memory` | [Peak heap and allocations](#memory) of the large cases |

```sh
mise run rust-bench-crate -- finstack-quant-calibration credit_calibration

# Run each case once, without recording timings
mise run rust-bench-crate -- finstack-quant-calibration credit_calibration --test
```

Every input is built in the bench or in `support/`. A timed plan must fit, but no
bench checks its numbers. Those checks are in the crate's tests and in
[`goldens/`](../../../goldens/README.md).

No gate stage compiles the benches, so lint them after a change:

```sh
mise run rust-lint-crate -- finstack-quant-calibration --benches
```

## Memory

`memory` reports the peak heap bytes and the number of allocations of five large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `calibration_discount_then_forward_steps/22_12` | A plan of 22 discount quotes, then 12 forward rate agreements |
| `global_discount_curve/numeric_jac/22` | One global solve of 22 quotes with a numerical Jacobian |
| `calibration_base_correlation_full_plan_5_knots` | Discount curve, index hazard curve and the correlation of five tranches |
| `credit_vol/10x21` | A volatility surface of 10 expiries and 21 strikes |
| `cds_dependency_replay_10_knots/shared_recipe` | Discount risk of two credit default swaps that share one recalibration cache |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-calibration > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-calibration > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.
