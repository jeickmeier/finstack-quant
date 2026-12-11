/**
 * The wire codec keeps 64-bit integers exact and fails closed.
 *
 * Pure JavaScript: no WASM is loaded. `codec_engine_documents.test.mjs` runs
 * the codec over the engine's own schemas and examples.
 */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createWireCodec } from '../../codec/codec.mjs';

const schema = {
  type: 'object',
  properties: {
    counter: { type: 'integer', format: 'uint64', minimum: 0 },
    signed: { type: ['integer', 'null'], format: 'int64' },
    amount: { type: 'string' },
    n: { type: 'integer', format: 'uint' },
  },
  required: ['counter', 'amount', 'n'],
  additionalProperties: false,
};
const codec = createWireCodec(schema);

test('resolves escaped definition names without losing wide integer tokens', () => {
  const escaped = createWireCodec({
    $defs: { 'wide/~': { type: 'integer', format: 'uint64', minimum: 1 } },
    type: 'object',
    properties: { value: { $ref: '#/$defs/wide~1~0' } },
    required: ['value'],
    additionalProperties: false,
  });
  const text = '{"value":18446744073709551615}';
  assert.deepEqual(escaped.parse(text), { value: 18446744073709551615n });
  assert.equal(escaped.stringify(escaped.parse(text)), text);
  assert.throws(() => escaped.parse('{"value":0}'));
});

test('preserves full-width integer tokens and decimal strings using schema formats', () => {
  const text =
    '{"counter":18446744073709551615,"signed":-9223372036854775808,"amount":"100.000000000000000001","n":2}';
  const value = codec.parse(text);
  assert.deepEqual(value, {
    counter: (1n << 64n) - 1n,
    signed: -(1n << 63n),
    amount: '100.000000000000000001',
    n: 2,
  });
  assert.equal(codec.stringify(structuredClone(value)), text);
  assert.equal(codec.parse('{"counter":42,"signed":null,"amount":"0","n":0}').counter, 42n);
});

for (const token of ['18446744073709551616', '-1', '"18446744073709551615"', '1.5', '1e1']) {
  test(`rejects invalid uint64 token ${token}`, () => {
    assert.throws(() => codec.parse(`{"counter":${token},"amount":"0","n":1}`));
  });
}

test('requires bigint in host state and rejects rounded numbers before canonicalization', () => {
  const canonicalize = () => {
    throw new Error('must not be called');
  };
  const value = { counter: 42n, amount: '1', n: 1 };
  assert.deepEqual(codec.fromHost(value), value);
  assert.throws(() => codec.fromHost({ ...value, counter: 42 }));
  assert.throws(
    () => codec.stringify({ ...value, counter: Number((1n << 64n) - 1n) }, canonicalize),
    (error) => error.message !== 'must not be called'
  );
  assert.throws(() => codec.fromHost({ ...value, n: 1n }));
});

test('passes the written text through the supplied canonicalizer', () => {
  const seen = [];
  const text = codec.stringify({ counter: 7n, amount: '1', n: 1 }, (written) => {
    seen.push(written);
    return 'canonical';
  });
  assert.equal(text, 'canonical');
  assert.deepEqual(seen, ['{"counter":7,"amount":"1","n":1}']);
});

test('preserves negative and explicit nonzero wide-integer schema bounds', () => {
  const bounded = createWireCodec({
    type: 'integer',
    format: 'int64',
    minimum: -5,
    exclusiveMaximum: 9,
  });
  assert.equal(bounded.parse('-5'), -5n);
  assert.equal(bounded.parse('8'), 8n);
  assert.throws(() => bounded.parse('-6'));
  assert.throws(() => bounded.parse('9'));
  assert.throws(
    () => createWireCodec({ type: 'integer', format: 'int64', maximum: 1e20 }),
    /Unsafe/
  );
});

test('handles wide integers through recursive refs, tuples, nullable and non-type unions', () => {
  const nested = createWireCodec({
    $defs: {
      Node: {
        type: 'object',
        properties: {
          mode: { const: 'wide' },
          value: { type: 'integer', format: 'uint64' },
          next: { anyOf: [{ $ref: '#/$defs/Node' }, { type: 'null' }] },
        },
        required: ['mode', 'value'],
      },
    },
    oneOf: [
      { $ref: '#/$defs/Node' },
      {
        type: 'array',
        prefixItems: [{ type: 'integer', format: 'int64' }, { type: 'string' }],
        minItems: 2,
        maxItems: 2,
      },
    ],
  });
  assert.deepEqual(
    nested.parse('{"mode":"wide","value":9007199254740993,"next":{"mode":"wide","value":3}}'),
    { mode: 'wide', value: 9007199254740993n, next: { mode: 'wide', value: 3n } }
  );
  assert.deepEqual(nested.parse('[-9223372036854775808,"x"]'), [-(1n << 63n), 'x']);
  assert.throws(() => nested.parse('{"mode":"wide","value":"3"}'));
});

test('retains structural failures and rejects non-JSON or lossy trees', () => {
  assert.throws(() => codec.parse('{"counter":1,"n":2}'));
  assert.throws(() => codec.parse('{"counter":1,"n":2,"amount":"x","extra":1}'));
  assert.throws(() => codec.parse('{"counter":1,"n":2,"amount":"x","n":3}'));
  const any = createWireCodec({});
  for (const value of [
    NaN,
    Infinity,
    undefined,
    new Date(),
    new Float64Array([1]),
    [undefined],
    Array(2),
  ])
    assert.throws(() => any.stringify(value));
  const cyclic = {};
  cyclic.self = cyclic;
  assert.throws(() => any.stringify(cyclic), /cyclic/);
});

test('fails closed for unsupported wide-integer constraint combinations', () => {
  assert.throws(
    () => createWireCodec({ type: ['integer', 'string'], format: 'uint64' }),
    /Unsupported/
  );
  assert.throws(
    () => createWireCodec({ not: { type: 'integer', format: 'uint64', minimum: 1 } }),
    /Unsupported/
  );
  const unique = createWireCodec({
    type: 'array',
    items: { type: 'integer', format: 'uint64' },
    uniqueItems: true,
  });
  assert.throws(() => unique.parse('[1,2]'), /unsupported wide-integer uniqueness/);
});

test('rejects a schema that references another document', () => {
  assert.throws(
    () =>
      createWireCodec({
        type: 'object',
        properties: {
          when: { $ref: 'https://finstack_quant.dev/schemas/common/1/date.schema.json' },
        },
      }),
    /External \$ref is not supported/
  );
});

test('resolves root recursion from a selected union branch', () => {
  const recursive = createWireCodec({
    type: 'object',
    properties: {
      value: { type: 'integer', format: 'uint64' },
      child: { anyOf: [{ $ref: '#' }, { type: 'null' }] },
    },
    required: ['value'],
  });
  assert.deepEqual(recursive.parse('{"value":1,"child":{"value":2}}'), {
    value: 1n,
    child: { value: 2n },
  });
});

test('rejects array properties and bigint values outside the declared numeric adapter', () => {
  const sparse = Array(1);
  sparse.extra = 'lost';
  assert.throws(() => createWireCodec({}).stringify(sparse));
  assert.throws(() => createWireCodec({ const: 0 }).stringify(18446744073709551615n));
});

test('retains structured paths for wire enums, wide integers and escaped literal keys', () => {
  const keyed = createWireCodec({
    type: 'object',
    additionalProperties: { type: 'array', items: { type: 'integer', format: 'uint64' } },
  });
  const result = keyed.validator.safeParse({ 'a/b~1': [1n, -1n] });
  assert.equal(result.success, false);
  assert.deepEqual(result.error.issues[0].path, ['a/b~1', 1]);
  const enumCodec = createWireCodec({
    type: 'object',
    additionalProperties: { oneOf: [{ const: 'call' }, { const: 'put' }] },
  });
  const invalid = enumCodec.validator.safeParse({ 'a/b~1': 'neither' });
  assert.equal(invalid.success, false);
  assert.deepEqual(invalid.error.issues[0].path, ['a/b~1']);
  assert.match(invalid.error.issues[0].message, /\/a~1b~01:/);
});
