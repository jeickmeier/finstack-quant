import type { ZodType } from 'zod';

/**
 * Schema-directed validation of engine JSON, as text or as a plain value.
 *
 * Numbers used for integers are within the safe integer range. Decimal
 * amounts and 64-bit seeds such as `"18446744073709551615"` are strings.
 * The codec validates values against the schema and reports failures by path.
 * JavaScript cannot preserve every JSON token distinction. In particular,
 * `JSON.parse` maps `10` and `10.0` to the same number. A c2 identity can
 * distinguish those tokens in untyped data. For scenario archives, retain
 * the original `applyScenarioJson` text and pass it directly to
 * `parseApplicationResult` or `applicationResultReplay`.
 *
 * @example
 * ```ts
 * import { createWireCodec } from 'finstack-quant-wasm/codec';
 * import type { ValuationResult } from 'finstack-quant-wasm';
 *
 * // `schemaText` is the engine's bundled schema, for example Python
 * // `finstack_quant.schema.get("valuation_result.schema.json", "bundled")`,
 * // and `resultText` is `ValuationResult.to_json()` from the same service.
 * declare const schemaText: string;
 * declare const resultText: string;
 * const codec = createWireCodec(JSON.parse(schemaText));
 * const result = codec.parse(resultText) as ValuationResult;
 * const roundTrip: string = codec.stringify(result);
 * ```
 */
export interface WireCodec {
  /**
   * Zod validator that checks a plain tree against the schema's structure and
   * returns a plain copy. A failed `safeParse` reports each issue with its
   * path as an array of keys and indices; `parse` throws `ZodError`. The tree
   * holds objects, arrays, strings, booleans, `null` and finite numbers; a
   * `bigint`, a class instance, a cyclic or sparse tree, and an integer
   * outside the safe range are issues.
   */
  validator: ZodType<unknown>;
  /**
   * Parse and validate JSON text.
   *
   * @param text - One JSON document as the engine serialises it.
   * @returns The plain value `JSON.parse` gives, validated against the schema.
   * @throws SyntaxError if `text` is not JSON; `ZodError` if the document does
   *   not match the schema's structure or holds an integer outside the safe
   *   integer range (a 64-bit seed written as a number instead of a string).
   */
  parse(text: string): unknown;
  /**
   * Validate a value and serialise it as JSON text.
   *
   * @param value - Plain tree as returned by {@link WireCodec.parse} or by a
   *   facade function.
   * @param canonicalize - Optional engine function, such as the facade's
   *   `valuations.valuationResultToJson`, that receives the JSON text,
   *   validates it in Rust and returns canonical text. Omitted, the text is
   *   returned as written.
   * @returns JSON text with keys in the value's own order, or the text
   *   `canonicalize` returned.
   * @throws TypeError if the tree holds a `bigint`, a non-finite number, an
   *   unsafe integer or a class instance, or is cyclic or sparse; `ZodError`
   *   if it does not match the schema; rethrows whatever `canonicalize` throws.
   */
  stringify(value: unknown, canonicalize?: (text: string) => string): string;
}

/**
 * Build a codec for one schema. Construction compiles the validators once, so
 * build each codec once and reuse it.
 *
 * @param schema - A self-contained JSON Schema (draft 2020-12) whose
 *   references are all local `#` or `#/...` pointers: the engine's `"bundled"`
 *   schema profile. The canonical profile names shared documents by URL and is
 *   rejected. `true` accepts any JSON value and `false` none.
 * @returns The codec for that schema.
 * @throws Error if the schema references another document, or uses a
 *   construct the codec cannot enforce exactly: `not`, `contains`,
 *   `patternProperties`, any `propertyNames` shape except a typed string
 *   pattern on a string-valued map, an assertion without an explicit
 *   `type`, or an `unevaluatedProperties` shape other than a closed tagged union.
 *
 * @example
 * ```ts
 * import { createWireCodec } from 'finstack-quant-wasm/codec';
 *
 * const codec = createWireCodec({
 *   type: 'object',
 *   properties: {
 *     num_paths: { type: 'integer', minimum: 1 },
 *     seed: { type: 'string', pattern: '^(?:0|[1-9][0-9]{0,19})$' },
 *   },
 *   required: ['num_paths', 'seed'],
 *   additionalProperties: false,
 * });
 * const text = '{"num_paths":4096,"seed":"18446744073709551615"}';
 * const value = codec.parse(text) as { num_paths: number; seed: string };
 * const written: string = codec.stringify(value); // same text
 * ```
 */
export function createWireCodec(schema: Record<string, unknown> | boolean): WireCodec;
