import { domainSchema } from '../domainSchema.js';

/**
 * Inspect the specification and result schemas for econometric models.
 *
 * Use `index().artifacts` to find an input or result by `type_name`. Pass its
 * `path` or `$id` to `get` for field descriptions and examples. Use the
 * `"bundled"` profile for a validator without access to the registry.
 * `validate` accepts an object or JSON text and returns a bounded validation report.
 * An empty array confirms the document shape. Sample size, rank and other
 * data-dependent checks still run when you call the estimator.
 *
 * Descriptions use Rust names. Look up `crate::LinearSpec` as `LinearSpec`
 * in the index or a nested type in the enclosing schema's `$defs`. Call
 * functions in camelCase, such as `econ.selectLags` for `select_lags`.
 * Object keys and enum strings retain their exact JSON spellings.
 * @example
 * ```typescript
 * import init, { econ } from "finstack-quant-wasm";
 * await init();
 * const spec = { names: ["cost"], intercept: true, covariance: "hc0", level: 0.95 };
 * const failures = econ.schema.validate("linear_spec.schema.json", spec);
 * if (failures.has_errors) throw new Error(failures.diagnostics[0].message);
 * ```
 */
export const schema = domainSchema('econ');
