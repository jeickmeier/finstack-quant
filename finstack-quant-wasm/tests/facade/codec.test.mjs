/**
 * The wire codec validates plain engine JSON and fails closed.
 *
 * Pure JavaScript: no WASM is loaded. `contract_types.test.mjs` runs
 * the codec over the engine's own schemas and examples.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { z } from 'zod';
import { createWireCodec } from '../../codec/codec.mjs';

const SEED = { type: 'string', pattern: '^(?:0|[1-9][0-9]{0,19})$' };
const schema = {
  type: 'object',
  properties: {
    seed: SEED,
    window: { type: ['integer', 'null'], format: 'int64' },
    amount: { type: 'string' },
    n: { type: 'integer', format: 'uint', minimum: 0 },
  },
  required: ['seed', 'amount', 'n'],
  additionalProperties: false,
};
const codec = createWireCodec(schema);

function checkCodecCases(codec, valid, invalid) {
  for (const value of valid) {
    const text = JSON.stringify(value);
    assert.deepEqual(codec.parse(text), value);
    assert.equal(codec.stringify(value), text);
  }
  for (const value of invalid) {
    const text = JSON.stringify(value);
    assert.throws(() => codec.parse(text), z.ZodError, text);
    assert.throws(() => codec.stringify(value), z.ZodError, text);
  }
}

test('a 64-bit seed is a decimal string and every integer is a plain number', () => {
  const text =
    '{"seed":"18446744073709551615","window":-3,"amount":"100.000000000000000001","n":2}';
  const value = codec.parse(text);
  assert.deepEqual(value, JSON.parse(text));
  assert.equal(codec.stringify(structuredClone(value)), text);
  assert.equal(JSON.stringify(value), text);
});

for (const token of [
  '18446744073709551615',
  '7',
  '"01"',
  '"-1"',
  '"1e3"',
  '"18446744073709551616x"',
]) {
  test(`rejects seed ${token}`, () => {
    assert.throws(() => codec.parse(`{"seed":${token},"amount":"0","n":1}`));
  });
}

test('rejects integers a JSON number cannot carry exactly, and bigint values', () => {
  assert.throws(() => codec.parse('{"seed":"1","amount":"0","n":9007199254740993}'), /unsafe/);
  assert.throws(() => codec.parse('{"seed":"1","amount":"0","n":1.5}'));
  assert.throws(() => codec.parse('{"seed":"1","amount":"0","n":-1}'));
  const canonicalize = () => {
    throw new Error('must not be called');
  };
  assert.throws(
    () => codec.stringify({ seed: '1', amount: '0', n: 1n }, canonicalize),
    /bigint is not a JSON value/
  );
  assert.equal(codec.validator.safeParse({ seed: 1n, amount: '0', n: 1 }).success, false);
});

test('passes the written text through the supplied canonicalizer', () => {
  const seen = [];
  const text = codec.stringify({ seed: '7', amount: '1', n: 1 }, (written) => {
    seen.push(written);
    return 'canonical';
  });
  assert.equal(text, 'canonical');
  assert.deepEqual(seen, ['{"seed":"7","amount":"1","n":1}']);
});

test('keeps explicit integer bounds', () => {
  const bounded = createWireCodec({
    type: 'integer',
    format: 'int64',
    minimum: -5,
    exclusiveMaximum: 9,
  });
  assert.equal(bounded.parse('-5'), -5);
  assert.equal(bounded.parse('8'), 8);
  assert.throws(() => bounded.parse('-6'));
  assert.throws(() => bounded.parse('9'));
});

test('validates through recursive refs, tuples, nullable and non-type unions', () => {
  const nested = createWireCodec({
    $defs: {
      'seed/~': SEED,
      Node: {
        type: 'object',
        properties: {
          mode: { const: 'node' },
          value: { $ref: '#/$defs/seed~1~0' },
          next: { anyOf: [{ $ref: '#/$defs/Node' }, { type: 'null' }] },
        },
        required: ['mode', 'value'],
      },
    },
    oneOf: [
      { $ref: '#/$defs/Node' },
      {
        type: 'array',
        prefixItems: [{ type: 'integer' }, { type: 'string' }],
        minItems: 2,
        maxItems: 2,
      },
    ],
  });
  const text = '{"mode":"node","value":"9007199254740993","next":{"mode":"node","value":"3"}}';
  assert.deepEqual(nested.parse(text), JSON.parse(text));
  assert.deepEqual(nested.parse('[-7,"x"]'), [-7, 'x']);
  assert.throws(() => nested.parse('{"mode":"node","value":3}'));
});

test('a local $ref and its sibling bound both constrain the value', () => {
  const bounded = createWireCodec({
    $defs: { positive: { type: 'integer', minimum: 1 } },
    $ref: '#/$defs/positive',
    type: 'number',
    maximum: 5,
  });
  checkCodecCases(bounded, [1, 5], [0, 1.5, 6]);
});

test('integer versions enforce the literal and the declared domain', () => {
  const schema = { type: 'integer', const: 2, minimum: 0, format: 'uint32' };
  checkCodecCases(createWireCodec(schema), [2], [0, 1, 3, '2']);
  checkCodecCases(createWireCodec({ ...schema, minimum: 3 }), [], [2, 3]);
});

test('closed tagged unions enforce shared and branch-specific constraints', () => {
  const source = {
    type: 'object',
    properties: { size: { type: 'integer', minimum: 1 } },
    required: ['size'],
    oneOf: ['bid', 'ask'].map((side) => ({
      type: 'object',
      properties: {
        side: { const: side },
        [side]: { type: 'number' },
        size: { type: 'integer', maximum: 10 },
      },
      required: ['side', side],
    })),
    unevaluatedProperties: false,
  };
  const original = structuredClone(source);
  const quotes = createWireCodec(source);
  assert.deepEqual(source, original);
  const bid = { side: 'bid', size: 1, bid: 99 };
  const ask = { side: 'ask', size: 10, ask: 101 };
  checkCodecCases(
    quotes,
    [bid, ask],
    [
      { side: 'bid', bid: 99 },
      { side: 'bid', size: 1 },
      { size: 1, bid: 99 },
      { ...bid, size: 0 },
      { ...ask, size: 11 },
      { side: 'bid', size: 1, ask: 101 },
      { ...bid, ask: 101 },
      { ...ask, extra: true },
    ]
  );
  assert.throws(
    () => createWireCodec({ ...source, unevaluatedProperties: true }),
    /Unsupported unevaluatedProperties shape/
  );
  assert.throws(
    () => createWireCodec({ ...source, oneOf: [source.oneOf[0], source.oneOf[0]] }),
    /Unsupported overlapping closed union/
  );
});

test('retains structural failures and rejects non-JSON or lossy trees', () => {
  assert.throws(() => codec.parse('{"seed":"1","n":2}'));
  assert.throws(() => codec.parse('{"seed":"1","n":2,"amount":"x","extra":1}'));
  assert.throws(() => codec.parse('{"seed":"1","n":2,"amount":'), SyntaxError);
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

test('fails closed for constraints it cannot enforce', () => {
  assert.throws(() => createWireCodec({ not: { type: 'integer', minimum: 1 } }), /Unsupported/);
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
      value: { type: 'integer' },
      child: { anyOf: [{ $ref: '#' }, { type: 'null' }] },
    },
    required: ['value'],
  });
  assert.deepEqual(recursive.parse('{"value":1,"child":{"value":2}}'), {
    value: 1,
    child: { value: 2 },
  });
});

test('rejects array properties and bigint values', () => {
  const sparse = Array(1);
  sparse.extra = 'lost';
  assert.throws(() => createWireCodec({}).stringify(sparse));
  assert.throws(() => createWireCodec({ const: 0 }).stringify(18446744073709551615n));
});

test('retains structured paths for wire enums, integers and escaped literal keys', () => {
  const keyed = createWireCodec({
    type: 'object',
    additionalProperties: { type: 'array', items: { type: 'integer', minimum: 0 } },
  });
  const result = keyed.validator.safeParse({ 'a/b~1': [1, -1] });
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

test('schema unions report structural errors on both codec paths', () => {
  const branches = [{ type: 'integer' }, { type: 'number' }];
  const unique = createWireCodec({ oneOf: branches });
  const either = createWireCodec({ anyOf: branches });
  assert.equal(either.stringify(2), '2');
  assert.equal(either.parse('2'), 2);
  assert.throws(() => unique.stringify(2), z.ZodError);
  assert.throws(() => unique.parse('2'), z.ZodError);
  const source = new URL(
    '../../../finstack-quant/core/schemas/dates/1/period_plan.schema.json',
    import.meta.url
  );
  const plan = createWireCodec(JSON.parse(readFileSync(source, 'utf8')));
  const invalid = { calendar: 'invalid', periods: [] };
  assert.throws(() => plan.stringify(invalid), z.ZodError);
  assert.throws(() => plan.parse(JSON.stringify(invalid)), z.ZodError);
  assert.throws(() => plan.stringify({ ...invalid, periods: [1n] }), TypeError);
  const tagged = createWireCodec({
    type: 'object',
    additionalProperties: {
      oneOf: ['a', 'b'].map((kind) => ({
        type: 'object',
        properties: { kind: { const: kind }, x: { type: 'number' } },
        required: ['kind', 'x'],
      })),
    },
  });
  const result = tagged.validator.safeParse({ 'a/b~1': { kind: 'a', x: false } });
  assert.deepEqual(result.error.issues[0].path, ['a/b~1', 'x']);
});

test('hierarchy tags constrain both keys and values through the bundled map schema', () => {
  const source = new URL(
    '../../../finstack-quant/calibration/schemas/calibration/1/calibration.schema.json',
    import.meta.url
  );
  const tags = JSON.parse(readFileSync(source, 'utf8')).$defs.HierarchyNode.properties.tags;
  assert.deepEqual(tags.propertyNames, {
    type: 'string',
    pattern:
      '[^\\u0009-\\u000D\\u0020\\u0085\\u00A0\\u1680\\u2000-\\u200A\\u2028\\u2029\\u202F\\u205F\\u3000]',
  });
  const map = createWireCodec(tags);
  checkCodecCases(
    map,
    [{}, { sector: 'credit', ' desk ': '' }, { ['__proto__']: 'public' }],
    [
      { '': 'credit' },
      { ' \t\n': 'credit' },
      { sector: 123 },
      { sector: null },
      { ['__proto__']: 2 },
    ]
  );
  assert.throws(
    () => createWireCodec({ ...tags, propertyNames: { pattern: '\\S' } }),
    /Unsupported assertion without an explicit type/
  );
  const root = JSON.parse(readFileSync(source, 'utf8'));
  const hierarchy = createWireCodec({ $defs: root.$defs, $ref: '#/$defs/MarketDataHierarchy' });
  checkCodecCases(
    hierarchy,
    [{ roots: [{ name: '\ufeff', node: { tags: { '\ufeff': 'USD' } } }] }],
    [
      { roots: [{ name: '\u0085', node: {} }] },
      { roots: [{ name: 'Rates', node: { tags: { '\u0085': 'USD' } } }] },
    ]
  );
  const malformed = { roots: [{ name: 'Rates', node: { tags: { ['__proto__']: [] } } }] };
  checkCodecCases(hierarchy, [], [malformed]);
  const result = hierarchy.validator.safeParse(malformed);
  assert.equal(result.success, false);
  assert.deepEqual(result.error.issues[0].path, ['roots', 0, 'node', 'tags', '__proto__']);
  for (const propertyNames of [
    false,
    { type: 'integer' },
    { type: 'string', pattern: '.', minLength: 2 },
  ]) {
    assert.throws(
      () => createWireCodec({ ...tags, propertyNames }),
      /Unsupported codec constraint: propertyNames/
    );
  }
});

const strings = {
  type: 'object',
  additionalProperties: { type: 'string' },
  propertyNames: { type: 'string', pattern: '\\S' },
};
const integers = { type: 'object', additionalProperties: { type: 'integer' } };

test('constrained map values respect tagged alternatives', () => {
  const branch = (tag, attributes) => ({
    type: 'object',
    properties: { tag: { const: tag }, attributes },
    required: ['tag', 'attributes'],
    additionalProperties: false,
  });
  const a = branch('a', strings);
  const b = branch('b', integers);
  for (const shape of [
    { anyOf: [a, b] },
    { $defs: { a, b }, oneOf: [{ $ref: '#/$defs/b' }, { $ref: '#/$defs/a' }] },
  ]) {
    const union = createWireCodec(shape);
    const valid = { tag: 'b', attributes: { ['__proto__']: 2 } };
    assert.equal(union.validator.safeParse(valid).success, true);
    checkCodecCases(
      union,
      [valid, { tag: 'a', attributes: { ['__proto__']: 'ok' } }],
      [
        { tag: 'a', attributes: { ['__proto__']: 2 } },
        { tag: 'b', attributes: { ['__proto__']: 'bad' } },
      ]
    );
  }
});

test('constrained map values respect recursive references and overlapping anyOf', () => {
  const recursive = createWireCodec({
    type: 'object',
    properties: {
      attributes: { anyOf: [strings, integers] },
      child: { anyOf: [{ $ref: '#' }, { type: 'null' }] },
    },
    required: ['attributes'],
  });
  const attributes = { ['__proto__']: 2 };
  checkCodecCases(
    recursive,
    [{ attributes, child: { attributes: { ['__proto__']: 'ok' } } }],
    [{ attributes, child: { attributes: { ['__proto__']: 'bad', year: 2025 } } }]
  );
});

test('exclusive map unions count matches after checking every value', () => {
  const exclusive = createWireCodec({ oneOf: [strings, integers] });
  checkCodecCases(
    exclusive,
    [{ ['__proto__']: 2 }, { ['__proto__']: 'ok' }],
    [{}, { ['__proto__']: false }, { ['__proto__']: 2, other: 'bad' }]
  );
});

test('declared properties keep precedence over map catchalls', () => {
  const record = createWireCodec({
    type: 'object',
    properties: {
      tags: strings,
      years: {
        type: 'object',
        properties: { ['__proto__']: { type: 'string' } },
        required: ['__proto__'],
        additionalProperties: { type: 'integer' },
      },
    },
  });
  checkCodecCases(
    record,
    [{ years: { ['__proto__']: 'ok', start: 2025 } }],
    [
      { years: { ['__proto__']: 2 } },
      { years: { start: 'bad' } },
      { years: { start: 2025 } },
      { years: { ['__proto__']: 'ok', start: 'bad' } },
    ]
  );
});
