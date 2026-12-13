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
 *
 * `fit` fits a spec to a `TableEnvelope` and returns a `FittedModel` handle
 * that predicts and reports a `Diagnostics` entry for every declared cohort.
 * Cohorts are fitted one at a time, or together under the `"joint"` cohort
 * mode, where a term of scope `"shared"` has one set of coefficients for all
 * of them. What the data of one cohort cannot support is an outcome in those
 * diagnostics, not an error.
 *
 * `FittedModel.publish` gives a `PublishedCurve` handle: every cohort's curve
 * tabulated at nodes, with the spec that produced it. It is the form that is
 * stored, loaded by `PublishedCurve.fromJson` and served: `value` reads one
 * point, named by a `CurveQuery` object, without the training data.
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
 *       scope: "per_cohort",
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
  FittedModel: wasm.FittedModel,
  PublishedCurve: wasm.PublishedCurve,
  fit: wasm.curveFit,
  modelSpecNew: wasm.modelSpecNew,
};
