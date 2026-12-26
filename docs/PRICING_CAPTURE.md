# Pricing paths and lattice windows

Request capture on the price whose paths or tree you want to plot. The
selected model still owns the grid, sampling law, exercise rules and
settlement. The capture belongs to that base valuation. Risk bumps,
calibration trials and the cashflow explanation have separate purposes.
Omit `capture` for ordinary pricing.

The [Python notebook](../finstack-quant-py/examples/notebooks/07_advanced_quant/monte_carlo/pricing_capture.ipynb)
and [WASM report](../finstack-quant-wasm/examples/README.md) show how to
plot Heston prices, American exercise, revolver utilization and a small
American put tree from the pricing data.

## Request a chart

The following objects are alternatives for the `capture` field of pricing
extras. Rust takes a [CaptureRequest](../finstack-quant/models/src/capture/mod.rs)
via `PricingOptions::with_capture`. Python accepts the same data in
`price_instrument(..., extras={"capture": request})`. WASM accepts it in
the pricing extras object as `{ capture: request }`.

| Goal | Request |
| --- | --- |
| Plot three actual paths, with available payoff observations | `{"paths":{"mode":"sample","count":3,"seed":"17","payoffs":true}}` |
| Export every path with the product's default detail | `{"paths":{"mode":"all"}}` |
| Export scalar outcomes only | `{"paths":{"mode":"all","states":false,"events":false,"cashflows":false}}` |
| Draw the first five levels of a pricing tree | `{"tree":{}}` |
| Inspect a later exercise window | `{"tree":{"start_step":12,"levels":3,"max_nodes":500}}` |

Use a model that actually produces the requested observations. Check
`result.capture.error` before reading a dataset. An invalid request can
fail admission. A valid price may also report a diagnostic failure, for
example when the selected algorithm produced no lattice. A capture with
an error has no usable data. A request for both kinds needs both outputs.
When a composite yields observations from one leg, `capture.source` gives
that instrument's ID. Interpret amounts using the leg's native basis and
apply its composite weight separately. Independent datasets from competing
legs produce a diagnostic error. A sibling's exercise decision cannot
change the selected leg's tree.

Direct Monte Carlo pricing takes the inner path request. Rust's
`EuropeanPricer` accepts `.with_capture(PathRequest::sample(3, 17))`.
This Python call prices ten trajectories and retains the three selected by the
diagnostic seed. Changing that seed changes membership independently of
the pricing seed.

```python
from finstack_quant.models.monte_carlo import EuropeanPricer

market = {
    "spot": 100.0, "strike": 100.0, "rate": 0.03, "dividend_yield": 0.0,
    "volatility": 0.2, "time_to_expiry": 1.0, "option_type": "call",
}
grid = {"type": "uniform", "expiry": 1.0, "num_steps": 12}
pricer = EuropeanPricer(num_paths=10, seed=7, use_parallel=False)
result = pricer.price_gbm(
    market, grid, "USD", capture={"mode": "sample", "count": 3, "seed": "17"}
)
assert result.capture is not None and result.capture.error is None
paths = result.capture.paths
assert paths is not None
assert paths.to_numpy().shape == (3, 13, 1)
prices = paths.outcomes_table()
points = paths.points_table()
```

For WASM the corresponding call is
`pricer.priceGbm(market, grid, "USD", { mode: "sample", count: 3, seed: "17" })`.
Both calls expose `result.estimate` for the full price. Keep standalone
`simulate_paths` / `simulatePaths` for process experiments. An independent
simulation can share a seed and still use different draws, event knots,
stream offsets or barrier uniforms.

## Read the data

Rust and Python use the table names below. WASM uses camelCase on the live
datasets, for example `paths.pointsTable()`. After a JSON round trip, use
the [WASM data functions](../finstack-quant-wasm/exports/models/capture.js)
such as `models.capture.pathPointsTable(paths)`.

Check `result.capture.events` for decisions made on the aggregate price.
For example, a Bermudan swaption can compare immediate exercise with
continuation only after all the held-out paths have settled. That comparison
appears once on the result, including when paths were streamed to a callback.
Immediate exercise can also settle the entire contract before any pricing
leg runs. In that case the decision can be the only observation, with no
path zero, no tree and no streamed rows. Training paths remain excluded.

| Dataset and view | Interpretation |
| --- | --- |
| `paths.points_table()` | Group by original `path_id`, order by `step`, plot the selected factor against model years `time` or the supplied civil `date`. Factor descriptors give names and units. |
| `paths.simulation_table()` | Plot additional model steps using `simulation_factors`. WASM calls this `simulationTable()`. This table is empty when the model has no separate grid. Check each grid's time origin before joining. |
| `paths.outcomes_table()` | One row per retained physical leg. Join by `path_id` to see the estimator group, pair or Sobol identity, discounted PV and available product outcomes. |
| `paths.events_table()` | Use the event time for exercise or trigger markers. A bridge hit can fall inside a step. Preserve multiple observations at the same time. |
| `paths.cashflows_table()` | Read the signed amount and currency with the emitting step and payment time or date. Where supplied, multiply by that payment's `discount_factor` to obtain its discounted amount. Use each retained `schedule` for the complete typed schedule where supplied. |
| `tree.nodes_table()` | Identify each node by `(step, index)`. Use the model state as the vertical coordinate. Distinguish the pointwise `raw_value` and the propagated `value` when smoothing applies. |
| `tree.edges_table()` | Join `(step, parent)` to `(step + 1, child)` using the supplied conditional probability. A recombining node may have several parents. |
| `tree.events_table()` | Nodes with decisions or payments, including explicit holds and zero payments. Exercise, call, put and conversion alternatives depend on the instrument. |

For dense arrays use Python `to_numpy()` and `mask()`, or WASM
`models.capture.pathDense(paths)`. Values are ordered by retained row,
step and factor. Use the path-by-step mask to skip padding after an early
exit. Keep a missing payoff distinct from a zero payoff. Use the physical
`path_id` for lookup. For example, the second row of a sample might be
physical path 3.

For Sobol sampling, `group` identifies a replicate. Points in
one replicate contribute to the same estimate. For antithetics it identifies
the paired legs, even when only one was sampled. A leg's `termination_step`
marks its economic end. An engine can continue drawing random numbers
after the last retained observation to preserve its pricing stream.

Plot model time when `date` is missing. Intermediate numerical steps can
fall between calendar observations. A cliquet's final observed date is the
last reset, while its payment can occur later. A Heston `variance` factor
of 0.04 represents an annualized volatility of 20%. For rough Bergomi,
read the initial forward variance curve from the process parameters.
`xi_interval_end_i` and `xi_i` give the end time and variance for interval
`i`, indexed from zero. A linearly interpolated curve uses `xi_time_i`
and `xi_i` for point samples instead.

For a Schwartz–Smith commodity spot option, recover the spot quote as
`exp(x + y)`, where `x` is the short-term log deviation and `y` the
long-term log quote. The `per_unit` basis applies to path PVs and cash.
To reconcile all paths with the position price, multiply the mean path
PV by `parameters["quantity"] * parameters["multiplier"]`.

For a stochastic revolver, read the aggregate PV and draw-option cost from
the valuation details. In Python these are `result.details["data"]["pv"]`
and `result.details["data"]["draw_option_cost"]`. For a retained leg, use
`paths.path(id)` in Rust or Python and `models.capture.path(paths, id)`
in WASM. With cashflows
enabled, the Rust leg's `schedule` contains its `CashFlowSchedule`. The
Python dictionary's `["schedule"]` and the WASM object's `.schedule` carry
the schedule wire data, including principal and reset details. Keep the
leg's `bank_discounts` when stochastic discounting applies. A chart of
signed cash amounts alone cannot reconstruct the schedule.
Use `as_of` as the reported valuation date and `basis` for the units of
the economic outcomes when supplied. Revolver points use time from
commitment and include contractual resets. Its simulation table uses
time from valuation and includes the finer rate, credit and utilization
grid used between observations.

Structured-credit `price_stochastic` takes the full capture request.
To read every simulated draw cost in order, request all paths and take
the `draw_option_cost` column of the outcomes table. Deal and tranche
aggregates remain available without capture.
The simulation table preserves model drivers even when events are disabled.
For a cash reconciliation use each signed flow once with its own discount
factor. A clean-up decision in the event table is separate from its payments.

A [tree window](../finstack-quant/models/src/capture/tree.rs) keeps whole
levels. The defaults start at step zero and retain at most five levels
and 4,096 nodes. The request limits are 256 levels and 100,000 nodes.
The last displayed level can have continuation value beyond the window.
Check `truncated` and `total_steps` before treating it as maturity. For a
rollback, interpret `root_value` using the supplied basis, quantity, currency
and reference price where applicable. A tree used only to generate states
can have probabilities without node claim values.

For very small branch weights, use `log_probability` when available. The
linear probability can round to zero. A call comparison can include
`call_friction` in addition to contractual proceeds. A term loan priced with
`model_config.call_rate` makes no yes-or-no call decision: `call_probability` is
the chance of a call at that node, `raw_value` blends `call_value` and the held
value by it, and `decision` stays "hold". A convertible can
discount cash separately using `cash_discount_factor` or add a discounted
`recovery` contribution. For a term loan with a settlement-date root, the
valuation-date PV is `root_value * settlement_discount_factor + pre_settlement_pv`.
These adjustments remain available on windows that exclude the root.

## Export all paths

`sample` requires an exact count from one through the smaller of the
physical population and 100,000. Supply an unsigned 64-bit selection seed
as a decimal string on the wire. `all` accepts neither count nor seed.
States, events and cashflows default on. Payoff snapshots default off.
In-memory results are bounded by 100,000 physical trajectories and
512,000,000 bytes of retained data. Detailed schedules can exhaust the
byte budget first.

For larger exports, wrap one synchronous pricing call with an all-path
request. Rust uses `finstack_quant_models::capture::with_path_chunks`,
Python uses `finstack_quant.models.capture.with_path_chunks`, and WASM uses
`models.capture.withPathChunks`. Pass the chunk consumer first and a
zero-argument pricing function second. Process each `PathDataset` before
returning from the callback. Saving every chunk in memory defeats the bound.
Both callbacks must finish synchronously. Python awaitables and JavaScript
promises or thenables cannot confirm delivery. A failed consumer stops the
export. A nested independent price needs its own chunk consumer to stream.

1. Stage each chunk in order. Check `chunk_start`, global physical IDs and
   `num_paths_total`. Keep the typed schedule as well as any tables needed.
2. Wait for the price to return. A successful stream reports
   `capture.streamed_paths` and leaves `capture.paths` absent.
3. Accept the export only when the price succeeded, the diagnostic error
   is absent and the delivered count equals the physical population.
   Discard staged chunks on any failure. Chunk-level quantiles cannot be
   averaged to recover population quantiles.

This example uses the Python market above and counts each chunk's rows
without keeping the individual paths. The one-step grid is sufficient
for the terminal European payoff.

```python
from finstack_quant.models.capture import with_path_chunks

large = EuropeanPricer(num_paths=100_001, seed=7, use_parallel=False)
terminal = {"type": "times", "times": [0.0, 1.0]}
outcomes = {"mode": "all", "states": False, "events": False, "cashflows": False}
sizes = []
export = with_path_chunks(
    lambda chunk: sizes.append(chunk.outcomes_table().num_rows),
    lambda: large.price_gbm(market, terminal, "USD", capture=outcomes),
)
assert export.capture is not None and export.capture.error is None
assert export.capture.paths is None
assert sum(sizes) == export.capture.streamed_paths == 100_001
```

## Equivalence checklist

The baseline is revision `f2bea7482b`. Test names below identify the
original behavior even where an entry point or test has been replaced.
Each row defines an acceptance check. Execution status is tracked separately.
Run the same inputs with capture disabled, sampled,
complete and streamed where supported. Compare the original economic
results and every selected observation across Rust, Python and WASM.

| Capability and baseline test | Shared API and required comparison |
| --- | --- |
| **Membership and replay** · `fixed_budget_capture_records_exact_ranked_ids_and_execution`, `exact_capture_is_bounded_and_preserves_id_order` | `PathRequest::sample(3, 17)` on ten physical paths returns IDs 2, 3, 5. Compare `path(id)`, process parameters, correlation, factor order, pricing seed and execution settings. A full-size sample passes `is_complete()`. Preserve decimal-string seeds above the JavaScript safe-integer range. |
| **Same execution** · `test_serial_vs_parallel_bit_identical_for_varying_payoff`, `captured_rough_heston_paths_reset_history_and_match_streaming_prices` | At fixed inputs and partitioning, keep native estimates and path outcomes bit-identical across execution modes. Match full and sampled rows by ID. Compare cross-target floats using the owning test's tolerance. Pricing errors must remain errors. |
| **Payoff timing** · `capture_reports_only_defined_payoffs_and_keeps_the_same_price`, `captured_settlement_reads_exactly_once_per_complete_path`, `test_price_with_capture_captures_initial_payoff_snapshot` | With `payoffs` enabled preserve the origin, nullable intermediate observations, literal zero, one terminal settlement read and separately discounted `pv`. Check cashflow timing, signed amounts and event order. |
| **Paired and Sobol sampling** · `test_maturity_only_lsmc_counts_pairs_and_uses_pair_mean_standard_error`, `grid_entry_points_preserve_estimates_and_capture_contracts` | A paired group `g` owns physical IDs `2g` and `2g+1`. Retaining one leg leaves the group mean and uncertainty unchanged. Check `partner` and reflection flags. Preserve Sobol replicate, point, actual grid, bridge construction and block spread. |
| **Descriptive statistics** · `test_apply_captured_path_statistics_interpolates_even_sample_percentiles`, `streaming_lrm_preserves_captured_quantiles_and_serial_parallel_bit_identity` | `DistributionSummary` carries population, currency and count. Retained PVs 10 and 40 give min, Q25, median, Q75, max of 10, 17.5, 25, 32.5, 40. Preserve likelihood-ratio `price_distribution` over all independent groups, including pair means. |
| **Control variates and exercise** · `asian_pair_philox_matches_captured_moments_and_parallel_bits`, `replay_is_disjoint_and_does_not_refit` | Keep discounted target `pv` and `control` on the same pricing leg. Reconcile the adjusted estimate using its original control rule. Preserve held-out stream offsets, decisions and separate LSMC training boundaries. No synthetic paths for deterministic prices. |
| **Standalone paths** · `test_simulate_paths_is_typed_deterministic_and_shaped`, `test_path_summary_round_trips_through_json_and_pickle`, `test_path_summary_to_dataframe_has_one_column_per_factor` | Preserve standalone simulation, origin, explicit knots, antithetic order, flat coordinates, factor lookup by name or index, NumPy, Arrow, pandas and Polars views. Check JSON and Python pickle round trips on the current types. |
| **Revolver outcomes** · `test_price_with_paths_returns_every_path_and_the_option_cost`, `parallel_mc_is_deterministic_across_runs`, WASM `valuations_instruments.test.mjs` | Request all via registered pricing. Compare both full-run Money estimates, counts, standard errors, intervals, per-leg PV and signed draw cost. Eight paired groups yield 16 outcomes. Tie the cost mean to the metric. A deterministic facility has no stochastic path dataset. |
| **Revolver cashflows** · `raw_cashflow_schedule_matches_full_pricing_path_averages`, `stochastic_hull_white_rates_keep_the_index_basis` | Compare every selected `schedule` including notional, opening stock, principal changes, flow kinds, resets, accrual and balance dates. Reconcile closing stocks and mean schedule. Check utilization, rate, spread, observation dates, model years and applicable dated bank discounts. Repeat on streamed rows. |
| **Structured credit** · `test_stochastic_pool_reports_draws_and_the_option_cost_by_tranche`, `tranche_option_costs_sum_to_the_deal_cost_and_equity_bears_the_most`, `stochastic_waterfall_matches_independent_cashflow_vectors` | Recover the ordered physical draw-cost distribution from the outcome table. Reconcile the deal and tranche summaries, reserve funding, waterfall and original scenario count. Preserve deal and tranche pricing without path export. |
| **Tree geometry and claims** · `binomial_tree_prices_are_bit_pinned`, `short_rate_tree_prices_are_bit_pinned`, `joint_probabilities_preserve_marginals_at_skewed_nodes`, `test_lsmc_vs_tree_sanity` | Compare the original full-grid price with each window. Check node identity, adjacent edge endpoints, probability sums at complete parents, actual event times and claim decisions. Verify non-root windows, truncation, boundary branches and native-to-position scaling. |
| **Storage and delivery** · `test_price_with_capture_rejects_full_capture_above_budget`, `parallel_capture_charges_the_merge_buffer_before_allocation` | Reject oversized in-memory capture. Stream 120,000 legs from 60,000 paired groups without gaps, duplicates or a second run. Compare every streamed row to in-memory capture on a smaller fixture. Exercise callback failure and a subsequent independent price. |
| **Host contracts** · `test_models_wasm_parity.py`, `models_parity.test.mjs`, `valuation_seed.test.mjs`, `test_parity_ledger.py` | Compare request validation, absent fields, masks, schedules, table types, IDs and error handling. Check generated schemas, stubs and facade declarations. Reject obsolete wire shapes and remove redundant capture paths. |

Current checks span the three public surfaces.

- The [engine regressions](../finstack-quant/models/src/monte_carlo/engine/tests.rs)
  include `test_captured_price_captures_initial_payoff_snapshot`,
  `test_captured_price_rejects_full_capture_above_budget`,
  `fixed_capture_selection_and_workspace_limits` and
  `streamed_all_preserves_each_antithetic_leg_above_the_retained_limit`.
- Rust covers [membership, restoration and ordered delivery](../finstack-quant/models/src/capture/tests.rs),
  [quantiles](../finstack-quant/models/src/capture/distribution.rs),
  [table views](../finstack-quant/models/src/capture/tables.rs) and
  [revolver outcomes and schedules](../finstack-quant/valuations/fixed-income/src/revolving_credit/pricing/unified.rs).
- Python fixtures include [standalone simulation](../finstack-quant-py/tests/models/test_monte_carlo.py),
  [revolver pricing](../finstack-quant-py/tests/test_typed_revolving_credit.py)
  and [pool and tranche pricing](../finstack-quant-py/tests/test_instrument_pool_bindings.py).
- [WASM capture tests](../finstack-quant-wasm/tests/facade/pricing_capture.test.mjs)
  compare direct and registered pricing, ordered chunks and typed, JSON
  and prepared lattice results.

See [engine execution](decisions/financial/models-monte-carlo/01-engine-and-estimation.md),
[selection and storage](decisions/financial/models-monte-carlo/28-capture-and-simulation-contracts.md),
[controlled pricing](decisions/financial/models-monte-carlo/27-control-variate.md)
and [revolver valuation](decisions/financial/valuations-other-fixed-income/11-revolver-monte-carlo-credit.md).
