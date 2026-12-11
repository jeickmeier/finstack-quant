import type { ZodType } from 'zod';

/**
 * Schema-directed transport between JSON text and plain JavaScript values that
 * keeps every 64-bit integer exact.
 *
 * `JSON.parse` rounds integers above 2^53, which corrupts `uint64` fields such
 * as random seeds. A codec reads the schema's `int64` and `uint64` formats and
 * carries those fields as `bigint`; every other number stays a `number` and
 * decimal strings stay strings. The schema-generated types of
 * `finstack-quant-wasm/types` declare those fields as `number`, so a parsed
 * tree matches them everywhere except at a 64-bit field; the facade's
 * `ValuationResult` type declares them as `bigint` and matches exactly.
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
   * returns it with 64-bit fields converted to `bigint`. A failed
   * `safeParse` reports each issue with its path as an array of keys and
   * indices; `parse` throws `ZodError`.
   */
  validator: ZodType<unknown>;
  /**
   * Parse JSON text without rounding integer tokens.
   *
   * @param text - One JSON document as the engine serialises it; 64-bit fields
   *   must be integer tokens, never strings or exponent forms.
   * @returns The plain value, with `bigint` at every `int64` and `uint64`
   *   field and `number` elsewhere.
   * @throws SyntaxError if `text` is not JSON; `ZodError` if the document does
   *   not match the schema's structure, a 64-bit field is out of range, or a
   *   non-64-bit integer exceeds the safe integer range.
   */
  parse(text: string): unknown;
  /**
   * Check a value built in JavaScript, such as a facade result or its
   * structured clone, and return a validated plain copy.
   *
   * @param value - Plain tree of objects, arrays, strings, booleans, `null`,
   *   finite numbers and `bigint`; every `int64` and `uint64` field must
   *   already be `bigint`.
   * @returns A validated plain copy with the same `bigint` fields.
   * @throws TypeError if a 64-bit field holds a `number`, a number is
   *   non-finite or an unsafe integer, or the tree is cyclic, sparse or holds
   *   a class instance; `ZodError` if the tree does not match the schema.
   */
  fromHost(value: unknown): unknown;
  /**
   * Serialise a value as JSON text, writing each `bigint` as an integer token.
   *
   * @param value - Plain tree as returned by {@link WireCodec.parse} or
   *   {@link WireCodec.fromHost}; a safe-integer `number` is also accepted at
   *   a 64-bit field.
   * @param canonicalize - Optional engine function, such as the facade's
   *   `valuations.valuationResultToJson`, that receives the JSON text,
   *   validates it in Rust and returns canonical text. Omitted, the text is
   *   returned as written.
   * @returns JSON text with keys in the value's own order, or the text
   *   `canonicalize` returned.
   * @throws TypeError or `ZodError` under the conditions of
   *   {@link WireCodec.parse}; rethrows whatever `canonicalize` throws.
   */
  stringify(value: unknown, canonicalize?: (text: string) => string): string;
}

/**
 * Build a codec for one schema. Construction compiles the validators once, so
 * build each codec once and reuse it.
 *
 * @param schema - A self-contained JSON Schema (draft 2020-12) whose
 *   references are all local `#` or `#/...` pointers: the engine's `"bundled"`
 *   schema profile, or the `finstack-quant-wasm/contracts/*` documents. The
 *   canonical profile names shared documents by URL and is rejected. `true`
 *   accepts any JSON value and `false` none.
 * @returns The codec for that schema.
 * @throws Error if the schema references another document, or uses a
 *   construct the codec cannot enforce exactly: `not`, `contains`, `patternProperties` or `propertyNames`, a
 *   64-bit integer with `multipleOf`, `const`, `enum` or a bound outside the
 *   safe integer range, an assertion without an explicit `type`, or an
 *   `unevaluatedProperties` shape other than a closed tagged union.
 *
 * @example
 * ```ts
 * import { createWireCodec } from 'finstack-quant-wasm/codec';
 *
 * const codec = createWireCodec({
 *   type: 'object',
 *   properties: { seed: { type: 'integer', format: 'uint64', minimum: 0 } },
 *   required: ['seed'],
 *   additionalProperties: false,
 * });
 * const value = codec.parse('{"seed":18446744073709551615}') as { seed: bigint };
 * const text: string = codec.stringify(value); // '{"seed":18446744073709551615}'
 * ```
 */
export function createWireCodec(schema: Record<string, unknown> | boolean): WireCodec;
