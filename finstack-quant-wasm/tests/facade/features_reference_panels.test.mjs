import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const data = new URL(
  '../../../finstack-quant/features/tests/data/reference_panels.json',
  import.meta.url
);
const reference = JSON.parse(readFileSync(data, 'utf8'));

function run(item) {
  if (item.function === 'combine_columns') {
    return features.combineColumns(item.columns, item.params);
  }
  if (item.function === 'neutralize') {
    const { values, time_key, exposures, params, groups, weights } = item;
    return features.neutralize(values, time_key, exposures, params, groups, weights);
  }
  if (item.function === 'rolling_robust_zscore') {
    const { values, entity, order, params } = item;
    return features.transformTimeseries(values, entity, order, item.function, params);
  }
  if (item.function === 'rolling_regression') {
    const { values, factors, entity, order, params } = item;
    return features.rollingRegression(values, factors, entity, order, params);
  }
  if (item.function === 'ewma_corr') {
    const { values, other, entity, order, params } = item;
    return features.transformTimeseriesPairwise(
      values,
      other,
      entity,
      order,
      item.function,
      params
    );
  }
  throw new Error(`no runner for ${item.function}`);
}

function compare(actual, target, tolerance) {
  assert.equal(actual.length, target.length);
  target.forEach((expected, row) => {
    if (expected === null) assert.equal(actual[row], null);
    else {
      assert.equal(typeof actual[row], 'number', `row ${row}`);
      const gap = Math.abs(actual[row] - expected);
      assert.ok(gap <= tolerance * Math.max(1, Math.abs(expected)), `row ${row}: ${actual[row]}`);
    }
  });
}

for (const item of reference.cases) {
  test(`reference panel ${item.function} ${item.id}`, () => {
    if (item.error) {
      assert.throws(() => run(item), { name: 'FinstackError', kind: item.error });
      return;
    }
    const tolerance = reference.tolerance[item.function];
    const wrap = (values) => [{ name: 'y', values }];
    const actual = item.result ? run(item).columns : wrap(run(item));
    const target = item.result ?? wrap(item.y);
    assert.deepEqual(
      actual.map((column) => column.name),
      target.map((column) => column.name)
    );
    target.forEach((column, at) => compare(actual[at].values, column.values, tolerance));
  });
}

test('rolling regression reads a non-finite factor value as missing', () => {
  const run = (values, column = {}) =>
    features.rollingRegression(
      [1, 2, 5],
      [{ name: 'x', values, ...column }],
      ['A', 'A', 'A'],
      ['1', '2', '3'],
      { window: 3, min_periods: 2 }
    );
  const fit = run([0, null, 2]);
  compare([fit.columns[1].values[2]], [2], reference.tolerance.rolling_regression);
  assert.deepEqual(run([0, NaN, 2]), fit);
  assert.deepEqual(run(new Float64Array([0, Infinity, 2])), fit);
  assert.throws(() => run([0, 1, 2], { unit: 'bp' }), TypeError);
  assert.throws(() => run([0, 1, 2], { name: 1 }), TypeError);
});
