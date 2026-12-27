# Valuations and bindings remainder

## Status

Open. This replaces the former 19-finding plan with confirmed gaps and
reproduction work. The old findings are not automatically defects; consult
the owning
[financial follow-up register](../../decisions/financial/FOLLOW_UPS.md)
before changing financial behavior.

Checked 2026-12-27: items 1–3 are still present in the source after the
valuations simplification in #251. Item 4 and the reproduction queue have
not been rechecked.

## Confirmed work

1. **Remove unused history state.** `MarketHistory.window_days` remains a
   public field/constructor argument but is not consumed by calculations.
   Remove it with its serde/schema/example and host surfaces in one slice:
   `valuations/core/src/metrics/risk/market_history.rs`, the Python
   `MarketHistory` constructor, `__repr__` and getter in
   `finstack-quant-py/src/bindings/valuations/instruments/pricing.rs`, the
   `_pricing.pyi` stub, the generated `_wire/valuations.pyi` type, and the
   WASM `MarketHistory` wire shape.
2. **Validate valuation measures.** `ValuationResult::with_measures` accepts
   non-finite values. `measures` and `metric_conventions` are also public
   fields of `ValuationResult` (`valuations/core/src/results/valuation_result.rs`),
   and about 40 call sites in `valuations/core/src` insert into
   `measures` directly. Identify all writers and enforce the chosen invariant
   at a boundary that cannot be bypassed through public state; that likely
   means making the fields private.
3. **Make cashflow export failures explicit.** Replace the success-shaped
   `cashflow_trace_unavailable` fallback in
   `valuations/core/src/instruments/cashflow_export.rs` (asserted by
   `valuations/tests/core/cashflow_export.rs`) with repository-standard error
   propagation or a documented diagnostic-only API contract.
4. **Reconcile risk and binding gaps.** Recheck bucketed DV01/CS01 replay,
   missing-curve behavior, same-day cash, bounded WASM market loading,
   facade parity, and `CoverageRules` docs/fields against current source and
   accepted records. Implement only confirmed gaps.

## Reproduction queue

Before any code change, add focused failing tests for the remaining items
previously marked Repro, including basket NAV/delta, composite metrics,
finite-difference rounding, historical VaR, option Greeks, and OIS/CDS
boundaries. Close an item if the test demonstrates current behavior satisfies
the owning contract.

## Acceptance

- Every surviving finding is current, source-backed, and linked to its owner
  decision.
- Public API changes include Python/WASM documentation, schema and parity
  updates where applicable.
- Focused valuation tests and relevant binding checks pass; then run
  `mise run slice-gate`.
