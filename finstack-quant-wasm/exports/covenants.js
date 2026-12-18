import * as wasm from '../pkg/finstack_quant_wasm.js';

/**
 * Covenant definitions, evaluation and forecasting from the Rust
 * `finstack-quant-covenants` crate.
 *
 * `CovenantEngine` is a handle. Covenant definitions, reports and forecasts
 * cross as plain objects that mirror the canonical Rust serde model (types
 * under `./types`), with their Rust constructors and methods as free
 * functions.
 * @example
 * ```typescript
 * import init, { covenants } from "finstack-quant-wasm";
 * await init();
 * const specs = covenants.covenantTemplate({
 *   kind: "lbo_standard",
 *   initial_leverage: 6,
 *   interest_coverage: 2,
 *   fixed_charge_coverage: 1.5,
 *   max_capex: 50_000_000,
 * });
 * const engine = covenants.CovenantEngine.fromJson(JSON.stringify({ specs }));
 * const reports = engine.evaluate(
 *   { debt_to_ebitda: 4.5, interest_coverage: 3, fixed_charge_coverage: 2, capex: 1e7 },
 *   "2026-03-31"
 * );
 * for (const id of ["max_debt_ebitda", "min_interest_coverage", "min_fcc", "max_capex"]) {
 *   if (reports[id]?.passed !== true) throw new Error(id);
 * }
 * engine.free();
 * ```
 */
export const covenants = {
  CovenantEngine: wasm.CovenantEngine,
  covenantNew: wasm.covenantNew,
  covenantSpecNew: wasm.covenantSpecNew,
  covenantSpecWithMetric: wasm.covenantSpecWithMetric,
  covenantTemplate: wasm.covenantTemplate,
  covenantTypeBoundKind: wasm.covenantTypeBoundKind,
  covenantTypeDescriptionText: wasm.covenantTypeDescriptionText,
  covenantTypeId: wasm.covenantTypeId,
  covenantTypeGetThreshold: wasm.covenantTypeGetThreshold,
  forecastBreaches: wasm.forecastBreaches,
  forecastCovenant: wasm.forecastCovenant,
  thresholdScheduleThresholdFor: wasm.thresholdScheduleThresholdFor,
};
