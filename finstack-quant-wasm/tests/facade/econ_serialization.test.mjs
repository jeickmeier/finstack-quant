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

test('Econ keeps numeric and inherited issuer keys on ordinary forecast objects', () => {
  const names = new Map([
    ['Alder', '__proto__'],
    ['BoxCo', 'constructor'],
    ['Axis', 'prototype'],
    ['Lathe', '42'],
    ['Mill', '0042'],
  ]);
  const path = new URL(
    '../../../finstack-quant/econ/examples/quarterly_borrower.json',
    import.meta.url
  );
  const spec = JSON.parse(readFileSync(path, 'utf8'));
  spec.models = ['within'];
  spec.scenarios = [];
  spec.combinations = [];
  spec.guidance = [];
  spec.simulation = null;
  spec.targets = spec.targets.filter(({ name }) => name === 'fcf');
  spec.decisions = spec.decisions.filter(({ id }) => id === '2025-09-30');
  spec.decisions[0].horizons = [1];
  for (const row of [...spec.membership, ...spec.releases]) {
    if (names.has(row.entity)) row.entity = names.get(row.entity);
  }
  const { intercepts } = econ.forecast(spec).decisions[0].fits[0].evidence;
  assert.equal(Object.getPrototypeOf(intercepts), Object.prototype);
  for (const key of names.values()) {
    assert.ok(Object.hasOwn(intercepts, key), key);
    assert.ok(Object.prototype.propertyIsEnumerable.call(intercepts, key), key);
    assert.ok(Number.isFinite(intercepts[key]), key);
  }
  assert.deepEqual(JSON.parse(JSON.stringify(intercepts)), intercepts);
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
