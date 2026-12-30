# Pythonic results: spec

**Status:** Complete. Groups A through F were implemented on 29 December 2026
as a follow-up to the plot accessors work (PR 254). Ten comparison functions
remain in `reporting.plots`.

All 121 baseline figures checked for groups C through F matched byte for byte.
The vintage forecast notebook adds a separate ARIMA chart. Full verification
remains open because the OSV audit could not resolve `api.osv.dev` and the
sandbox blocked Jupyter IPC sockets.

The original specification follows.

## Problem

After charts moved to `obj.plot`, 56 functions remain in `reporting.plots`.
About 48 of them exist because the API returns or takes something without a
suitable type: a dictionary, a generic table, or a loop the user writes.

## Goal

- A call that produces one result returns one typed object, with attributes,
  tab completion, table exports and `.plot`.
- Functions remain only for comparing independent objects.

## Scope

| Group | Functions | Proposed change |
|---|---|---|
| A. Risk ladder (3) | `pnl_ladder`, `delta_ladder`, `gamma_ladder` | `risk_ladder` returns a `RiskLadder` |
| B. Other single outputs (5) | `tornado`, `vm_calls`, `credit_scores`, `projected_fixings`, `quantile_fan` | A result class each, or a method on the object they come from |
| C. Econometrics (24) | See below | `econ.*` returns result classes |
| D. Sweeps (11) | `price_profile`, `metric_grid`, `metric_history`, `price_yield`, `price_spread`, `horizon_sweep`, `pik_toggle`, `prepayment_sensitivity`, `mc_convergence`, `estimate_profile`, `execution_cost` | A sweep call returns one result object |
| E. Contract terms (5) | `cds_spread_curve`, `cds_option_smile`, `tranche_losses`, `futures_curve`, `fx_forward_curve` | Results carry the key terms of their instrument |
| F. Comparisons (8) | `metric_comparison`, `scenario_comparison`, `cs01`, `cds_legs`, `spread_duration`, `fund_multiples`, `property_coverage`, `metric_tests` | No change |

### Group C by source

| Source | Charts |
|---|---|
| `econ.linear`, `econ.iv` | `coefficients`, `residuals`, `influence` |
| `econ.rolling_linear` | `rolling_coefficient` |
| `econ.correlogram` | `correlogram` |
| `econ.did` | `event_study` |
| `econ.garch` | `conditional_variance` |
| `econ.regime` | `regime_probability` |
| `econ.pca` | `pca_scree`, `pca_loadings` |
| `econ.kalman` | `kalman_state` |
| `econ.arima`, `econ.var` | `forecast_path`, `impulse_response`, `variance_decomposition` |
| `econ.evaluate_forecasts` | `forecast_errors`, `quantile_calibration` |
| `econ.explain_forecast` | `forecast_revision` |
| `econ.decompose` | `output_decomposition` |
| `econ.signal_study` | `information_coefficient`, `quantile_returns`, `signal_decay` |
| `econ.spread_study` | `spread_history`, `spread_zscore` |
| `econ.risk_replay` | `var_backtest` |

## Target usage

```python
ladder = risk_ladder(...)
ladder.plot()          # P&L
ladder.plot.gamma()

fit = econ.linear(...)
fit.coefficients
fit.plot()             # coefficients
fit.plot.influence()
```

## Constraints

- Calculations stay in Rust. Bindings only wrap and convert (ADR 0001).
- Charts follow ADR 0050: one route per input and no aliases.
- No backward compatibility. Old dictionary access and functions are removed.
- New names need approval (ADR 0003). Python and WASM stay in parity, or the
  ledger records why not (ADR 0005).
- Notebooks, stubs, the chart index and the changelog change in the same slice.

## Check before planning

1. Which Rust types already sit behind the `econ` dictionaries?
2. What does `risk_ladder` return in Rust, Python and WASM, and who else reads
   that table?
3. Does any code or notebook depend on `econ` results being plain dictionaries,
   such as JSON export or `fit["..."]` lookups?
4. Can `projected_fixings` become a chart on `CashFlowSchedule` without a new
   class?

## Decisions needed

| # | Question | Suggestion |
|---|---|---|
| D1 | Replace the `econ` dictionaries with classes? This reopens D4 of the plot accessors plan. | Yes |
| D2 | One sweep API for all instruments, or one per case? | One, if a single design covers price, metric and simulation sweeps |
| D3 | Should a sweep take a repricing callback, as `risk_ladder` does? | Yes, for consistency |
| D4 | Should `ValuationResult` carry instrument terms? | Decide last: it affects every valuation |
| D5 | Are `metric_history` and `fund_multiples` sweeps by date or comparisons? | Treat both the same way |

## Order

1. **A:** small and self-contained. Use it as the pilot.
2. **B:** one class or method at a time.
3. **C:** the largest gain. Split it by source.
4. **D:** `price_profile` alone appears in 17 notebooks.
5. **E:** only after decision D4.

## Done when

- Every function left in `plots` compares independent objects.
- Notebook charts match their earlier images, except where a change is intended.
- `mise run all --full` passes.
