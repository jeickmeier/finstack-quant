# Valuations and bindings: status

**Status:** Partial. This source review is narrowed to confirmed open items,
items requiring reproduction, and items whose status must be refreshed before
implementation.

## Landed or closed

- `zero_rate_from_df` validates both the discount factor and time before its
  non-positive-time return; the earlier validation-order finding is no longer
  open.
- Several former audit findings were already fixed, refuted, or tied to
  explicit product decisions. Reproduce uncertain findings before proposing
  behavior changes.

## Confirmed remaining work

- `MarketHistory.window_days` remains a public field and constructor argument;
  the former plan records that no calculation consumes it.
- `ValuationResult::with_measures` stores the supplied map without checking
  measure finiteness.
- Credit-adjusted cashflow export still converts a pricing error into a
  `cashflow_trace_unavailable` trace step.
- The former review also records open bucketed-risk, same-day-cash, bounded
  WASM market-loading, and binding-parity questions; recheck each before
  scheduling it.

See [Valuations and bindings remainder](../todo/VALUATIONS-BINDINGS-REMAINDER.md).

## Verification

Source inspection only; no valuation tests, binding builds, or parity checks
were run for this status update.
