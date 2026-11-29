import { domainSchema } from '../domainSchema.js';

/**
 * Registry of the JSON Schemas the cashflows crate publishes.
 * @example
 * ```typescript
 * import init, { cashflows } from "finstack-quant-wasm";
 * await init();
 * const contract = cashflows.schema.get("schedule_params.schema.json");
 * console.log(contract.title);
 * ```
 */
export const schema = { ...domainSchema('cashflows') };
