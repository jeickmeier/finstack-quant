import * as wasm from '../../pkg/finstack_quant_wasm.js';
import { domainSchema } from '../domainSchema.js';

/**
 * Registry-backed JSON Schemas of the valuations wire format.
 *
 * Each accessor returns the JSON Schema document as a plain object that always matches this build;
 * `index` / `get` / `validate` cover every schema the valuations crate publishes.
 * @example
 * ```typescript
 * import init, { valuations } from "finstack-quant-wasm";
 * await init();
 * const types = valuations.schema.instrumentTypes();
 * console.log(types.includes("bond"));
 * ```
 */
export const schema = {
  ...domainSchema('valuations'),
  instrumentTypes: wasm.instrumentTypes,
  validateInstrumentEnvelopeJson: wasm.validateInstrumentEnvelopeJson,
  validateInstrumentTypeJson: wasm.validateInstrumentTypeJson,
};
