import { domainSchema } from '../domainSchema.js';

/**
 * Inspect the specification and result schemas for econometric models.
 * @example
 * ```typescript
 * import init, { econ } from "finstack-quant-wasm";
 * await init();
 * const spec = { names: ["cost"], intercept: true, covariance: "hc0", level: 0.95 };
 * const failures = econ.schema.validate("linear_spec.schema.json", spec);
 * console.log(failures.length);
 * ```
 */
export const schema = domainSchema('econ');
