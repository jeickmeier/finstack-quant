import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const column = (table, name) => table.columns.find((c) => c.name === name).data.values;

const path = (name, mean) => ({
  name,
  names: ['output', 'rate'],
  first: 12,
  mean,
  covariance: [],
  lags: 1,
  spectral_radius: 0.5,
  coefficients: [],
  innovation_covariance: [],
  innovations: [],
  n_obs: 0,
  restrictions: [],
  fixed_parameters: true,
});

test('econ: conditionalVarTable unstacks quarter-major driver means', () => {
  const table = econ.conditionalVarTable({
    paths: [path('base', [0.01, 0.04, 0.02, 0.05]), path('downside', [-0.01, 0.06, -0.02, 0.07])],
    warnings: [],
  });
  assert.deepEqual(
    table.columns.map((c) => c.name),
    ['path', 'period', 'output', 'rate']
  );
  assert.deepEqual(column(table, 'path'), ['base', 'base', 'downside', 'downside']);
  assert.deepEqual(column(table, 'output'), [0.01, 0.02, -0.01, -0.02]);
  assert.deepEqual(column(table, 'rate'), [0.04, 0.05, 0.06, 0.07]);
});

test('econ: forecast tables give errors and scores against the first release', () => {
  const evaluation = econ.evaluateForecasts({
    as_of: 290,
    models: ['challenger', 'management'],
    schedule: [
      {
        id: 'q3',
        issuer: 'A',
        target: 'revenue',
        unit: 'USDm',
        origin: 2,
        origin_end: 180,
        period: 3,
        period_end: 270,
        decision: 180,
        cutoff: 179,
        slot: 'review',
        scenario: 'base',
        cohort: 'industrial',
      },
    ],
    forecasts: [
      { schedule_id: 'q3', model: 'management', issued: 179, value: 110 },
      { schedule_id: 'q3', model: 'challenger', issued: 178, value: 101 },
    ],
    actuals: [
      { id: 'initial', issuer: 'A', target: 'revenue', period: 3, available: 280, value: 100 },
    ],
  });
  // Errors are forecast minus actual: 101 - 100 and 110 - 100.
  const errors = econ.forecastErrorsTable(evaluation);
  assert.deepEqual(column(errors, 'model'), ['challenger', 'management']);
  assert.deepEqual(column(errors, 'error'), [1, 10]);
  assert.deepEqual(column(econ.forecastScoresTable(evaluation), 'mae'), [1, 10]);
});

test('econ: varianceRatioTable keeps the requested horizon order', () => {
  const table = econ.varianceRatioTable({
    n_obs: 50,
    tests: [
      { horizon: 4, ratio: 0.5, statistic: -2, p_value: 0.04, adjusted_p_value: 0.08 },
      { horizon: 2, ratio: 0.75, statistic: -1, p_value: 0.3, adjusted_p_value: 0.3 },
    ],
  });
  assert.deepEqual(column(table, 'horizon'), [4, 2]);
  assert.deepEqual(column(table, 'adjusted_p_value'), [0.08, 0.3]);
});

test('equilibriumTable unstacks period-major simulated levels', () => {
  const fit = econ.schema.get('equilibrium_fit.schema.json').examples[0];
  const table = econ.equilibriumTable({
    ...fit,
    variables: ['a', 'b'],
    periods: 2,
    simulation: [100, 60, 97, 58],
  });
  assert.deepEqual(column(table, 'a'), [100, 97]);
  assert.deepEqual(column(table, 'b'), [60, 58]);
});

test('trialStdDev is zero for scaled copies of one trial', () => {
  const rows = [
    [0.02, 0.04],
    [-0.01, -0.02],
    [0.03, 0.06],
    [0, 0],
    [0.01, 0.02],
  ];
  assert.equal(econ.trialStdDev(rows), 0);
  assert.throws(() => econ.trialStdDev([[0.01], [0.02], [0.03], [0.04]]));
});
