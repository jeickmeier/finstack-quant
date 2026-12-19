import { domainSchema } from '../domainSchema.js';

/**
 * Registry of the JSON Schemas one domain crate publishes.
 *
 * Schemas are rendered by this build, so they always describe the wire format it accepts.
 * The Python `finstack_quant.<crate>.schema` functions return the same documents as JSON text.
 * @example
 * ```typescript
 * import init, { calibration } from "finstack-quant-wasm";
 * await init();
 * const schema = calibration.schema;
 * const file = "hull_white_swaption_quote.schema.json";
 * if (!schema.index().artifacts.some((row) => row.path.endsWith(file))) throw new Error("Missing schema");
 * if (schema.get(file).title !== "Hull-White Swaption Quote") throw new Error("Wrong document");
 * if (schema.validate(file, {}).length === 0) throw new Error("Missing required fields accepted");
 * ```
 */
export const schema = domainSchema('calibration');
