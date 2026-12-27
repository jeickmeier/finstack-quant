import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ, features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const corpus = (path) =>
  JSON.parse(readFileSync(new URL(`../../../finstack-quant/${path}`, import.meta.url), 'utf8'));
const validation = (error) =>
  error instanceof Error && error.name === 'FinstackError' && error.kind === 'validation';

function checkCells(actual, expected, abs = 0, rel = 0) {
  assert.equal(actual.length, expected.length);
  expected.forEach((value, index) => {
    if (value === null) assert.equal(actual[index], null);
    else {
      assert.equal(typeof actual[index], 'number');
      assert.ok(
        Math.abs(actual[index] - value) <= abs + rel * Math.abs(value),
        `row ${index}: ${actual[index]} != ${value}`
      );
    }
  });
}

test('Raw panel JSON accepts integer-valued decimal counts', () => {
  // Preserve the decimal token through the WASM boundary. JSON.stringify
  // would canonicalize this to 1 before Rust ever saw the document.
  const raw =
    '{"values":[1,3],"entity":["a","a"],"order":["1","2"],"operations":[{"family":"timeseries","name":"y","op":"lag","params":{"periods":1.0}}]}';
  assert.deepEqual(JSON.parse(features.transformPanelJson(raw)).columns, [
    { name: 'y', values: [null, 1] },
  ]);
});

test('Panel admission for typed documents and JSON', () => {
  for (const { id, spec, valid, expected } of corpus('features/tests/data/panel_admission.json')) {
    const document = JSON.stringify(spec);
    if (!valid) {
      assert.throws(() => features.transformPanel(spec), validation, id);
      assert.throws(() => features.transformPanelJson(document), validation, id);
      continue;
    }
    for (const result of [
      features.transformPanel(spec),
      JSON.parse(features.transformPanelJson(document)),
    ]) {
      if (!expected.length) assert.deepEqual(result.columns, []);
      else {
        assert.deepEqual(
          result.columns.map((c) => c.name),
          ['y'],
          id
        );
        const rel = ['ewma_vol-valid', 'ewma_zscore-valid'].includes(id) ? 2e-15 : 0;
        checkCells(features.panelTransformResultGetColumn(result, 'y'), expected, 0, rel);
      }
    }
  }
});

test('Malformed and ambiguous panel documents fail before evaluation', () => {
  for (const raw of [
    '{',
    '{"values":[],"values":[],"operations":[]}',
    '{"values":[],"operations":[],"extra":0}',
  ]) {
    assert.throws(() => features.transformPanelJson(raw), validation);
    assert.throws(() => features.transformPanel(raw), validation);
  }
});

test('Repeated panel evaluation owns its inputs and outputs independently', () => {
  const spec = {
    values: [null, 3, 1, 2],
    time_key: ['day', 'day', 'day', 'day'],
    operations: [
      { family: 'cross_sectional', name: 'rank', op: 'rank' },
      { family: 'cross_sectional', name: 'weights', op: 'long_short_weights', input: 'rank' },
    ],
  };
  const raw = JSON.stringify(spec);
  const first = features.transformPanel(spec);
  const second = features.transformPanel(spec);
  spec.values.length = 0;
  spec.operations.length = 0;
  first.columns.length = 0;
  for (const output of [second, JSON.parse(features.transformPanelJson(raw))]) {
    assert.deepEqual(output.columns, [
      { name: 'rank', values: [null, 1, 0, 0.5] },
      { name: 'weights', values: [null, 0.5, -0.5, 0] },
    ]);
  }
});

test('Nullable groups and restored result validation', () => {
  assert.deepEqual(
    features.transformCrossSectional([1, 3], ['t', 't'], 'rank', undefined, null),
    [0, 1]
  );
  for (const columns of [
    [{ name: ' ', values: [1] }],
    [{ name: 'values', values: [1] }],
    [
      { name: 'a', values: [1] },
      { name: 'a', values: [2] },
    ],
    [
      { name: 'a', values: [1] },
      { name: 'b', values: [1, null] },
    ],
  ])
    assert.throws(() => features.panelTransformResultGetColumn({ columns }, 'a'), validation);
  assert.deepEqual(
    features.panelTransformResultGetColumn(
      { columns: [{ name: 'a', values: [null, 1, null] }] },
      'a'
    ),
    [null, 1, null]
  );
});

test('Grouped transforms and named rank-weight pipeline', () => {
  const time = ['t1', 't1', 't1', 't1'];
  const groups = ['g1', 'g2', 'g1', 'g2'];
  for (const { id, values, grouped, rank, weights } of corpus(
    'features/tests/data/grouped_projection.json'
  )) {
    for (const [op, expected] of Object.entries(grouped)) {
      const params = op === 'quantile_bucket' ? { buckets: 2 } : undefined;
      checkCells(features.transformCrossSectional(values, time, op, params, groups), expected);
    }
    const panel = features.transformPanel({
      values,
      time_key: time,
      operations: [
        { family: 'cross_sectional', name: 'rank', op: 'rank' },
        { family: 'cross_sectional', name: 'weights', op: 'long_short_weights', input: 'rank' },
      ],
    });
    assert.deepEqual(
      panel.columns.map((c) => c.name),
      ['rank', 'weights'],
      id
    );
    checkCells(features.panelTransformResultGetColumn(panel, 'rank'), rank);
    checkCells(features.panelTransformResultGetColumn(panel, 'weights'), weights, 0, 2e-15);
  }
});

test('Exact-period and finite-observation lag fixtures', () => {
  for (const c of corpus('test-utils/data/five_period_lags.json')) {
    const lag = features.transformTimeseries(
      c.values,
      c.ids.map(() => 'A'),
      c.ids,
      'lag',
      { periods: c.lag }
    );
    assert.deepEqual(lag, c.observation, c.id);
    const panel = econ.sample({
      names: ['x'],
      units: ['USD'],
      peers: ['A'],
      data_cutoff: 10,
      as_of: 10,
      lag: c.lag,
      lead: 1,
      rows: c.periods.map((period, index) => ({
        id: c.ids[index],
        entity: 'A',
        period,
        period_end: period,
        available: period,
        revision: 1,
        values: [c.values[index]],
      })),
    });
    assert.deepEqual(
      panel.rows.map((row) => row.id),
      c.ids,
      c.id
    );
    assert.deepEqual(
      panel.lags.map((row) => row[0]),
      c.calendar,
      c.id
    );
    assert.deepEqual(
      panel.lag_reasons.map((row) => row[0]),
      c.reasons,
      c.id
    );
  }
});

test('Neutralization with orthogonal signals and exact fit', () => {
  for (const [values, x, raw, standard] of [
    [
      [1e15, 1000000000000003, 1e15],
      [-1, 0, 1],
      [-1, 2, -1],
      [-0.7071067811865476, 1.4142135623730951, -0.7071067811865476],
    ],
    [
      [3, 5, 7],
      [1, 2, 3],
      [0, 0, 0],
      [0, 0, 0],
    ],
    [
      [-1.000244140625, 0.999755859375, -0.999755859375, 1.000244140625],
      [-1, 1, -1, 1],
      [-0.000244140625, -0.000244140625, 0.000244140625, 0.000244140625],
      [-1, -1, 1, 1],
    ],
  ]) {
    const time = x.map(() => 'd');
    checkCells(features.neutralize(values, time, [x]), raw, 1e-12);
    checkCells(features.neutralize(values, time, [x], { output: 'zscore' }), standard, 1e-12);
    // A date without a complete row has nothing to fit, so it stays missing.
    const missing = x.map(() => null);
    const dates = [...x.map(() => 'c'), ...time];
    for (const [params, expected] of [
      [undefined, raw],
      [{ output: 'zscore' }, standard],
    ])
      checkCells(
        features.neutralize([...values, ...values], dates, [[...missing, ...x]], params),
        [...missing, ...expected],
        1e-12
      );
  }
  for (const output of ['residual', 'zscore'])
    assert.throws(
      () =>
        features.neutralize(
          [1, 2, 3],
          ['d', 'd', 'd'],
          [
            [1, 2, 3],
            [1, 2, 3],
          ],
          { output }
        ),
      validation
    );
});
