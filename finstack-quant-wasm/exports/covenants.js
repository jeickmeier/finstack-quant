import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './covenants/schema.js';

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
 * const terms = (label: string) => ({
 *   label,
 *   scope: "maintenance" as const,
 *   test_frequency: { count: 3, unit: "months" as const },
 *   is_active: true,
 *   cure_period_days: 30,
 *   consequences: [],
 * });
 * const policy = {
 *   rate_increase: "max_rate" as const,
 *   cash_sweep: "max_fraction" as const,
 *   cash_trap: "max_fraction" as const,
 *   accelerate_maturity: "earliest_date" as const,
 * };
 * const specs = covenants.covenantTemplate({
 *   kind: "lbo_standard",
 *   debt_to_ebitda: { terms: terms("max_debt_ebitda"), threshold: 6, metric_id: "debt_to_ebitda", denominator_metric_id: "ebitda" },
 *   interest_coverage: { terms: terms("min_interest_coverage"), threshold: 2, metric_id: "interest_coverage", denominator_metric_id: "interest_expense" },
 *   fixed_charge_coverage: { terms: terms("min_fcc"), threshold: 1.5, metric_id: "fixed_charge_coverage", denominator_metric_id: "fixed_charges" },
 *   max_capex: { terms: terms("max_capex"), threshold: "50000000", metric_id: "capex" },
 *   conflict_policy: policy,
 * });
 * const engine = covenants.CovenantEngine.fromJson(JSON.stringify({ specs }));
 * const reports = engine.evaluate(
 *   { debt_to_ebitda: 4.5, ebitda: 100, interest_coverage: 3, interest_expense: 30, fixed_charge_coverage: 2, fixed_charges: 40, capex: "10000000" },
 *   "2026-03-31",
 *   "maintenance"
 * );
 * for (const id of ["max_debt_ebitda", "min_interest_coverage", "min_fcc", "max_capex"]) {
 *   if (reports[id]?.outcome !== "passed") throw new Error(id);
 * }
 * engine.free();
 * ```
 */
export const covenants = {
  CovenantEngine: wasm.CovenantEngine,
  covenantNew: wasm.covenantNew,
  covenantSpecQualitative: wasm.covenantSpecQualitative,
  covenantSpecWithMetric: wasm.covenantSpecWithMetric,
  covenantTemplate: wasm.covenantTemplate,
  covenantTypeBoundKind: wasm.covenantTypeBoundKind,
  covenantTypeDescriptionText: wasm.covenantTypeDescriptionText,
  covenantTypeId: wasm.covenantTypeId,
  covenantTypeGetThreshold: wasm.covenantTypeGetThreshold,
  forecastBreaches: wasm.forecastBreaches,
  forecastCovenant: wasm.forecastCovenant,
  schema,
  thresholdScheduleThresholdFor: wasm.thresholdScheduleThresholdFor,
};
