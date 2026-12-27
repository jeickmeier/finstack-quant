# Statements analytics remainder

## Status

Open. Use the live [valuation/comparison/template register](../../decisions/financial/FOLLOW_UPS.md#statements-analytics-valuation-comparisons-and-templates)
and [credit/impairment register](../../decisions/financial/FOLLOW_UPS.md#statements-analytics-credit-checks-and-impairment)
as the exact backlog; the old 20-slice sequence is not current.

Checked 2026-12-27: the register holds 18 valuation/comparison/template items
and 18 credit/impairment items, all `Reconciliation`.

## Work

1. **Expose observation cutoffs on the host check runners.** Corporate
   valuation already takes an explicit cutoff: its request carries
   `observed_through`, and `evaluate_dcf` evaluates through
   `ObservationCutoff::Through`. Sensitivity runs and covenant checks also
   take a cutoff. What remains are the host check runners `run_checks`,
   `run_three_statement_checks` and `run_credit_underwriting_checks`. They
   hard-code `ObservationCutoff::FullSnapshot`
   (`finstack-quant-py/src/bindings/statements_analytics/checks.rs`,
   `finstack-quant-wasm/src/api/statements_analytics/checks.rs`), while
   Rust `CheckSuite::run_model` takes the cutoff. Add the parameter, then
   qualify a dated replay against an identified snapshot.
2. **Remove the float-only cell view.** `cell_float` still has 23 uses across
   `statements-analytics` (DCF, sensitivity, scenarios, capital structure,
   reports, introspection, units). Migrate them to typed cells, preserving status, reason, and exact monetary amounts at
   each analytics boundary.
3. **Qualify the corporate credit-context route.** The
   [orchestrator migration](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md)
   has landed. Qualify unknown/duplicate references, missing rows, currency,
   collateral and full-path coverage through the current corporate and host
   entry points.
4. **Complete valuation and comparison contracts.** Implement and qualify
   remaining DCF, LBO, corporate analysis, comparables, scoring, goal-seek,
   forecast-error, scenario, sensitivity, variance-bridge, dependency,
   roll-forward, and property-template items in the register.
5. **Complete credit checks and impairment.** Close the open suite-selection,
   stock-flow, interest, growth, tax, leverage/coverage, runway, sequential
   signal, capital summary, CECL exposure/PD, staging, measurement, reversion,
   and WARM items as applicable in the register.
6. **Keep the host surfaces aligned.** Update Python, WASM, schemas,
   examples, declarations, and parity alongside public API changes. Validate
   typed result and error behavior through the actual host routes.

## Acceptance

- No analytics path silently treats missing/masked/unavailable cells as
  floating-point `NaN`.
- The canonical credit-context path has independent corporate and host evidence.
- Each register entry is closed or narrowed only after its stated independent
  qualification and host checks pass.
