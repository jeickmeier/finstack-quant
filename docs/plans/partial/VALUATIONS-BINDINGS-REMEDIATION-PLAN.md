# Valuations and bindings: status

**Superseded on 29 December 2026.** The [completed remainder plan](../complete/VALUATIONS-BINDINGS-REMAINDER.md)
records the outcome. The source review below describes the earlier state.

## Landed or closed

- `zero_rate_from_df` validates both the discount factor and time before its
  non-positive-time return; the earlier validation-order finding is no longer
  open.
- Several former audit findings were already fixed, refuted, or tied to
  explicit product decisions. Reproduce uncertain findings before proposing
  behavior changes.

## Findings at the time of review

- `MarketHistory.window_days` remains a public field and constructor argument;
  the former plan records that no calculation consumes it.
- `ValuationResult::with_measures` stores the supplied map without checking
  measure finiteness.
- Credit-adjusted cashflow export still converts a pricing error into a
  `cashflow_trace_unavailable` trace step.
- The former review also records open bucketed-risk, same-day-cash, bounded
  WASM market-loading, and binding-parity questions; recheck each before
  scheduling it.

## Verification

Source inspection only; no valuation tests, binding builds, or parity checks
were run for this status update.
