# Scenarios benchmarks

Two Criterion targets. `scenarios.rs` covers composition, market and
instrument shocks, statement operations, rate bindings, serde round-trips, and
credit stress paths at one size. `scenarios_scaling.rs` measures how those
costs grow with operation count, curve count, and book size. The crate sets
`autobenches = false`; both targets are registered as `[[bench]]`.

## Run

```bash
mise run rust-bench                                                    # whole workspace, reduced timing
mise run rust-bench-crate -- finstack-quant-scenarios scenarios        # single target (reduced timing)
mise run rust-bench-crate -- finstack-quant-scenarios scenarios -- curve_parallel_shock
mise run rust-bench-crate -- finstack-quant-scenarios scenarios -- --quick
```

`mise run rust-bench` and `mise run rust-bench-crate` override timing via
`FQ_BENCH_SAMPLE_SIZE`, `FQ_BENCH_WARM_UP_TIME`, `FQ_BENCH_MEASUREMENT_TIME`,
and `FQ_BENCH_NRESAMPLES`. Criterion baselines can be saved or compared via
`-- --save-baseline <name>` and `-- --baseline <name>`.

## Groups

| Group | Cases |
|-------|-------|
| `scenario_composition` | `compose` over 10 specs |
| `curve_parallel_shock` | `single_curve` — 50 bp discount-curve shift |
| `curve_node_shock` | `5_nodes` key-rate bumps |
| `hazard_curve_shock` | `parallel_ig`, `node_hy` par-CDS shifts |
| `fx_shock` | `single_pair` percent move |
| `equity_shock` | `3_equities` in one `EquityPricePct` |
| `vol_surface_shock` | `parallel`, `bucket` equity vol |
| `credit_vol_shock` | `parallel`, `bucket` credit vol |
| `base_correlation_shock` | `parallel`, `bucket` base correlation |
| `instrument_spread_shock` | `by_type` spread shock mutating one 5-year bond (`+100 bp` override) |
| `statement_operations` | `forecast_percent`, `forecast_assign` |
| `complex_multi_operation` | `10_operations` mixed scenario |
| `comprehensive_credit_scenario` | `credit_stress` multi-leg |
| `serde_roundtrip` | `serialize`, `deserialize`, `roundtrip` |
| `rate_bindings` | `with_rate_bindings` curve shock followed by a `RateBinding` statement sync |

### `scenarios_scaling`

| Group | Sizes | What it stresses |
|-------|-------|------------------|
| `scaling_same_curve_ops` | 1 / 8 / 24 / 48 sequential discount bumps on one curve | Sequential flush-before-next-op |
| `scaling_hierarchy_curves` | 16 / 64 / 128 curves under one `HierarchyCurveParallelBp` | Expansion + N synthetic discount rebuilds |
| `scaling_hierarchy_par_cds` | 2 / 4 / 8 hazard curves under one ParCDS hierarchy shock | Expansion + N par-CDS quote replays via `ScenarioEngine::default()` |
| `historical_credit_quote_replay_10bp` | One calibrated credit curve, 10bp pillar spread shock | Calls `valuations::metrics::risk::apply_market_scenario` directly (bypasses `finstack-quant-scenarios`); separate cached-result and fresh-provider cases |
| `scaling_instrument_spread` | 50 / 200 / 500 bonds | Instrument-spread dispatch |
| `scaling_time_roll_instruments` | 10 / 40 / 80 bonds | Time-roll carry (Rayon above 64) |
| `scaling_compose` | 10 / 50 / 200 specs | `compose` |

Most groups rebuild the market context inside `b.iter` so the measurement
includes the engine's own clone/bump path; `scenario_composition` deliberately
pre-builds its specs so it measures composition only.

## Results

HTML reports: `target/criterion/<group>/report/index.html`. Release builds only;
timings vary by hardware. Use `--quick` while iterating.
