import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('Native non-finite observations are missing only in the request values array', () => {
  const spec = {
    values: [NaN, Infinity, -Infinity, null, -0, 3],
    time_key: ['d', 'd', 'd', 'd', 'd', 'd'],
    operations: [
      { name: 'finite', family: 'cross_sectional', op: 'is_finite' },
      { name: 'missing', family: 'cross_sectional', op: 'nan_mask', input: 'values' },
      {
        name: 'filled',
        family: 'cross_sectional',
        op: 'fill_missing',
        input: 'values',
        params: { value: 7 },
      },
    ],
  };
  const expected = {
    columns: [
      { name: 'finite', values: [0, 0, 0, 0, 1, 1] },
      { name: 'missing', values: [1, 1, 1, 1, 0, 0] },
      { name: 'filled', values: [7, 7, 7, 7, 0, 3] },
    ],
  };
  assert.deepEqual(features.transformPanel(spec), expected);
  assert.deepEqual(JSON.parse(features.transformPanelJson(spec)), expected);
  assert.throws(
    () =>
      features.transformPanel({
        ...spec,
        operations: [
          { name: 'bad', family: 'cross_sectional', op: 'fill_missing', params: { value: NaN } },
        ],
      }),
    { kind: 'invalid_type' }
  );
  assert.throws(() => features.transformPanel({ ...spec, entity: [Infinity] }), {
    kind: 'invalid_type',
  });
  const invalid = {
    columns: [
      { name: 'a', values: [1] },
      { name: 'b', values: [NaN] },
    ],
  };
  assert.throws(() => features.panelTransformResultGetColumn(invalid, 'a'), {
    kind: 'invalid_type',
  });
  assert.throws(
    () =>
      features.panelTransformResultGetColumn(
        '{"columns":[{"name":"a","values":[1]},{"name":"b","values":[1e400]}]}',
        'a'
      ),
    { kind: 'validation' }
  );
});

test('FEATURES-001 tied opaque keys retain input order and require strings', () => {
  // In order 2, 4, 8, the two-row means are missing, 3 and 6.
  assert.deepEqual(
    features.transformTimeseries([8, 2, 4], ['a', 'a', 'a'], ['02', '01', '01'], 'rolling_mean', {
      window: 2,
    }),
    [6, null, 3]
  );
  assert.throws(
    () => features.transformTimeseries([1, 2], ['a', 'a'], ['01', new Date(0)], 'lag'),
    { kind: 'invalid_type' }
  );
});

test('Empty requests still validate keys, control types and duplicate parameter names', () => {
  for (const key of ['entity', 'order', 'time_key']) {
    const spec = { values: [1], operations: [], [key]: [] };
    assert.throws(() => features.transformPanel(spec), {
      kind: 'validation',
      message: /length mismatch/,
    });
    assert.throws(() => features.transformPanelJson(JSON.stringify(spec)), {
      kind: 'validation',
      message: /length mismatch/,
    });
  }
  const raw =
    '{"values":[],"entity":[],"order":[],"operations":[{"family":"timeseries","name":"d","op":"lag","params":{"periods":null,"periods":1}}]}';
  assert.throws(() => features.transformPanel(raw), { kind: 'validation', message: /duplicate/ });
  assert.throws(() => features.transformPanelJson(raw), {
    kind: 'validation',
    message: /duplicate/,
  });
  assert.throws(() => features.transformTimeseries([], [], [], 'lag', '{"periods":1}'), {
    kind: 'validation',
  });
});

test('Opaque keys and column names reject unpaired UTF-16 without conflating U+FFFD', () => {
  const spec = {
    values: [1, 3, 2],
    time_key: ['\ufffd', '\ufffd', '\ud83d\ude80'],
    operations: [{ name: '\ufffd', family: 'cross_sectional', op: 'rank' }],
  };
  // Two distinct values in the first partition, one singleton in the second.
  assert.deepEqual(features.transformCrossSectional(spec.values, spec.time_key, 'rank'), [0, 1, 0]);
  const panel = features.transformPanel(spec);
  assert.deepEqual(panel.columns, [{ name: '\ufffd', values: [0, 1, 0] }]);
  assert.deepEqual(features.panelTransformResultGetColumn(panel, '\ufffd'), [0, 1, 0]);

  const invalid = { kind: 'invalid_type', message: /surrogate/ };
  for (const lone of ['\ud800', '\udfff']) {
    const keys = ['\ufffd', lone, '\ud83d\ude80'];
    assert.throws(() => features.transformCrossSectional(spec.values, keys, 'rank'), invalid);
    assert.throws(() => features.transformPanel({ ...spec, time_key: keys }), invalid);
    assert.throws(
      () =>
        features.transformPanelJson({
          ...spec,
          operations: [{ ...spec.operations[0], name: lone }],
        }),
      invalid
    );
    assert.throws(() => features.panelTransformResultGetColumn(panel, lone), invalid);
    assert.throws(
      () => features.transformPanelJson(`{"values":[1],"order":["${lone}"],"operations":[]}`),
      invalid
    );
    assert.throws(() => features.transformPanel({ ...spec, [lone]: 1 }), invalid);
  }
});

test('Fill canonicalizes a negative zero parameter and observation', () => {
  assert.deepEqual(
    features.transformCrossSectional([null, -0], ['d', 'd'], 'fill_missing', { value: -0 }),
    [0, 0]
  );
});
