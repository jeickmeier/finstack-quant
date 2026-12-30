import * as wasm from '../pkg/finstack_quant_wasm.js';

/**
 * Every JSON Schema the workspace publishes, across all domains.
 *
 * Each `index()` row names its `domain`. Use this registry for `models`
 * contracts such as `almgren_chriss_model.schema.json`. The nested
 * `models.factor.schema` namespace covers the separate `factor_model` domain.
 * @example
 * ```typescript
 * import init, { schema } from "finstack-quant-wasm";
 * await init();
 * const failures = schema.validate("bond.schema.json", {});
 * console.log(schema.domains(), failures.diagnostics.map((failure) => failure.message));
 * ```
 */
export const schema = {
  index: wasm.schemaIndex,
  get: wasm.schemaGet,
  validate: wasm.schemaValidate,
  domains: wasm.schemaDomains,
};
