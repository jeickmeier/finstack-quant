import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('Econ plain fit schemas contain only closed records, including nested definitions', () => {
  const path = new URL(
    '../../../finstack-quant/econ/tests/golden/investment_methods.json',
    import.meta.url
  );
  const cases = JSON.parse(readFileSync(path, 'utf8'));
  for (const name of new Set(cases.map(({ output }) => output))) {
    // Traverse local definitions once, without following recursive references.
    const pending = [econ.schema.get(name)];
    while (pending.length) {
      const schema = pending.pop();
      const types = Array.isArray(schema.type) ? schema.type : [schema.type];
      if (types.includes('object') || Object.hasOwn(schema, 'additionalProperties')) {
        assert.equal(schema.additionalProperties, false, `${name} needs a keyed serializer`);
        assert.ok(!Object.hasOwn(schema.properties ?? {}, '__proto__'), name);
      }
      if (schema.$ref) assert.ok(schema.$ref.startsWith('#/'), `${name} needs a bundled schema`);
      for (const [key, value] of Object.entries(schema)) {
        if (key !== 'examples' && value && typeof value === 'object') pending.push(value);
      }
    }
  }
});

test('Econ keeps numeric and inherited labels on ordinary event group objects', () => {
  const labels = ['__proto__', 'constructor', 'prototype', '42', '0042'];
  const { segments, vintages, grades } = econ.evaluateEvents({
    as_of: '2025-01-31',
    capacity: 1,
    outcome: 'deterioration',
    rows: labels.map((label, index) => ({
      entity: label,
      decision: '2025-01-01',
      maturity: '2025-01-31',
      segment: label,
      vintage: label,
      grade: label,
      probability: (index + 1) / (labels.length + 1),
      policy_flag: false,
      event_date: '2025-01-11',
    })),
  });
  for (const map of [segments, vintages, grades]) {
    assert.equal(Object.getPrototypeOf(map), Object.prototype);
    for (const key of labels) {
      assert.ok(Object.hasOwn(map, key), key);
      assert.ok(Object.prototype.propertyIsEnumerable.call(map, key), key);
      assert.equal(map[key].observed, 1);
    }
    assert.deepEqual(JSON.parse(JSON.stringify(map)), map);
  }
});

test('Econ distinguishes explicit missing data from malformed numeric inputs', () => {
  const spec = econ.schema.get('dynamic_regression_spec.schema.json').examples[0];
  const result = econ.dynamicRegression({ ...spec, y: [1, null, 2] });
  assert.deepEqual(result.predicted, [0, 1, 1.5]);
  assert.equal(result.iterations, null);
  assert.equal(result.train_rows, null);
  for (const invalid of [NaN, Infinity, -Infinity, undefined]) {
    assert.throws(() => econ.dynamicRegression({ ...spec, y: [1, invalid, 2] }), {
      kind: 'invalid_type',
    });
  }
});
