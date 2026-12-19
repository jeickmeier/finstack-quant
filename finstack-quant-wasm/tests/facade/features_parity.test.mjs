/**
 * Facade tests for the typed panel pipeline and the operation-selector twins
 * of the Python `features` classes (parity slice P3).
 *
 * The Python fixture checks exact host parity. The separate hand-worked
 * columns below check decimal returns, ranks and rolling means.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const GOLDEN = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/features_wasm_parity.json', import.meta.url),
    'utf8'
  )
);
const core = (message) => message.replace(/^Validation error: /, '');

test('transformPanel returns the Python transform_panel columns as an object', () => {
  const result = features.transformPanel(GOLDEN.spec);
  // Last valid price returns, within-day relative ranks and two-row
  // available-value means. Absolute 1e-12 allows for binary64 rounding.
  const columns = {
    ret: [null, 0.01, null, 0.0297029702970297, null, 0.1, 0.1, -0.1],
    rank: [null, 0, null, 1, null, 1, 0, 0],
    ma: [100, 100.5, 101, 104, 50, 52.5, 57.75, 57.475],
  };
  for (const [name, expected] of Object.entries(columns)) {
    const actual = features.panelTransformResultGetColumn(result, name);
    assert.equal(actual.length, expected.length);
    expected.forEach((value, i) => {
      if (value === null) assert.equal(actual[i], null);
      else assert.ok(Number.isFinite(actual[i]) && Math.abs(actual[i] - value) < 1e-12);
    });
  }
  assert.deepEqual(result, GOLDEN.expected);
  assert.deepEqual(features.transformPanel(JSON.stringify(GOLDEN.spec)), GOLDEN.expected);
  const text = features.transformPanelJson(GOLDEN.spec);
  assert.deepEqual(result, JSON.parse(text));

  for (const [name, values] of Object.entries(GOLDEN.columns)) {
    assert.deepEqual(features.panelTransformResultGetColumn(result, name), values, name);
    assert.deepEqual(features.panelTransformResultGetColumn(text, name), values, name);
  }
  // Python raises KeyError for a missing column.
  assert.equal(GOLDEN.missing_column_error.exception, 'KeyError');
  assert.throws(
    () => features.panelTransformResultGetColumn(result, 'nope'),
    (error) => error.kind === 'not_found' && /nope/.test(error.message)
  );
});

test('transformPanel rejects what Python transform_panel rejects', () => {
  const { reserved_name_error: reserved } = GOLDEN;
  assert.equal(reserved.exception, 'ValueError');
  assert.throws(
    () =>
      features.transformPanel({
        ...GOLDEN.spec,
        operations: [{ family: 'timeseries', name: 'values', op: 'diff' }],
      }),
    (error) => error.kind === 'validation' && error.message.includes(core(reserved.message))
  );
  assert.throws(
    () => features.transformPanel({ ...GOLDEN.spec, unknown_field: 1 }),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => features.transformPanel(5), TypeError);
});

for (const [type, golden] of Object.entries(GOLDEN.ops)) {
  const prefix = type[0].toLowerCase() + type.slice(1);
  test(`${prefix}Values / ${prefix}ParamKeys match Python ${type}`, () => {
    assert.deepEqual(features[`${prefix}Values`](), golden.values);
    for (const [op, keys] of Object.entries(golden.param_keys)) {
      assert.deepEqual(features[`${prefix}ParamKeys`](op), keys, op);
    }
    assert.equal(golden.unknown_error.exception, 'ValueError');
    assert.throws(
      () => features[`${prefix}ParamKeys`]('nope'),
      (error) =>
        error.kind === 'validation' && error.message.includes(core(golden.unknown_error.message))
    );
    assert.throws(() => features[`${prefix}ParamKeys`](1), TypeError);
  });
}
