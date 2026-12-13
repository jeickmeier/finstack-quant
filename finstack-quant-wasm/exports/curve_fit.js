import * as wasm from '../pkg/finstack_quant_wasm.js';

/**
 * Penalized additive curve fits.
 *
 * A model is a `ModelSpec`: how rows are grouped into cohorts, the response
 * column and its unit label, the weight scheme, the additive terms (one
 * natural cubic spline that carries the level, plus categorical effects) with
 * their penalties, the loss, the hyperparameter values and the solve controls.
 * The spec names every column it reads and defaults nothing. A `ModelSpec` is a
 * plain object; `modelSpecNew` checks one in Rust and returns it in canonical
 * form.
 * @example
 * ```typescript
 * import init, { curve_fit } from "finstack-quant-wasm";
 * await init();
 * const spec = curve_fit.modelSpecNew({
 *   schema: "finstack_quant.curve_fit_spec/1",
 *   cohort: { mode: "pooled", label: "ALL" },
 *   response: { column: "spread", transform: "identity", unit: "bp" },
 *   weights: { kind: "raw", column: "weight" },
 *   terms: [
 *     {
 *       kind: "spline",
 *       name: "base",
 *       x: "duration",
 *       basis: "natural_cubic",
 *       knots: { kind: "fixed", values: [1, 5, 10] },
 *       penalties: [{ kind: "curvature", weight: "lambda" }],
 *     },
 *   ],
 *   loss: { kind: "squared" },
 *   search: { kind: "fixed", values: { lambda: { scalar: 1 } } },
 *   control: { tolerance: 1e-8, max_iterations: 50, min_pivot: 1e-10 },
 * });
 * console.log(spec.terms.length);
 * ```
 */
export const curve_fit = {
  modelSpecNew: wasm.modelSpecNew,
};
