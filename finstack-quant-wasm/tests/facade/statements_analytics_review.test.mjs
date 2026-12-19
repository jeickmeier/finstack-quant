import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import init, { core, statements, statements_analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('zero forecast percentages use round-trippable null values', () => {
  const metrics = statements_analytics.backtestForecast([0, 0], [0, 0]);
  assert.equal(metrics.mae, 0);
  assert.equal(metrics.rmse, 0);
  assert.equal(metrics.mape, null);
  assert.equal(metrics.smape, null);
  assert.equal(metrics.mape_effective_n, 0);
  assert.deepEqual(JSON.parse(JSON.stringify(metrics)), metrics);
  assert.equal(statements_analytics.backtestForecast([0], [1]).smape, 200);
});

test('backtesting rejects non-finite observations and arithmetic overflow', () => {
  for (const value of [NaN, Infinity, -Infinity]) {
    assert.throws(() => statements_analytics.backtestForecast([value], [0]), /finite/);
    assert.throws(() => statements_analytics.backtestForecast([0], [value]), /finite/);
  }
  assert.throws(
    () => statements_analytics.backtestForecast([Number.MAX_VALUE], [-Number.MAX_VALUE]),
    /overflow/
  );
  const huge = statements_analytics.backtestForecast([1e200], [0]);
  assert.equal(huge.mae, 1e200);
  assert.equal(huge.rmse, 1e200);
});

test('exit-multiple DCF sensitivity has no terminal growth shock', () => {
  const model = {
    id: 'dcf-review',
    source_snapshot: 'dcf-review-forecast',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025', start: '2025-01-01', end: '2026-01-01', is_actual: false }],
    },
    nodes: {
      ufcf: {
        node_id: 'ufcf',
        node_type: 'value',
        values: { 2025: { amount: '100', currency: 'USD' } },
      },
    },
    meta: { currency: 'USD' },
    schema_version: 1,
  };
  const asOf = '2025-01-01';
  const evaluator = new statements.Evaluator();
  const market = new core.MarketContext();
  try {
    const results = evaluator.evaluateWithMarket(model, market.toJson(), asOf, asOf);
    const result = statements_analytics.dcfSensitivityOnResults(
      model,
      results,
      {
        cut: { as_of: asOf, observed_through: asOf, currency: 'USD' },
        inputs: {
          wacc: 0.1,
          terminal_value: { type: 'exit_multiple', multiple: 9, terminal_metric: 100 },
          net_debt_override: 0,
        },
        projection: { terminal_date: '2025-12-31' },
        options: {},
      },
      {
        wacc: { low: '0.01', high: '0.01' },
        terminal: { parameter: 'exit_multiple', shocks: { kind: 'absolute', low: '1', high: '1' } },
      }
    );
    assert.deepEqual(result.pairs.map((pair) => pair.parameter_id).sort(), [
      'exit_multiple',
      'wacc',
    ]);
    const table = statements_analytics.dcfShockReportToTable(result);
    assert.equal(table.columns[0].name, 'parameter_id');
  } finally {
    evaluator.free();
    market.free();
  }
});

test('an annual identifier on a half-year interval is not a canonical plan', () => {
  const model = {
    id: 'annual-stub-review',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025', start: '2025-07-01', end: '2026-01-01', is_actual: false }],
    },
    nodes: {
      ufcf: {
        node_id: 'ufcf',
        node_type: 'value',
        values: { 2025: { amount: '100', currency: 'USD' } },
      },
    },
    meta: { currency: 'USD' },
    schema_version: 1,
  };
  assert.throws(
    () =>
      statements_analytics.evaluateDcf(model, {
        cut: { as_of: '2025-01-01', observed_through: '2025-01-01', currency: 'USD' },
        inputs: { wacc: 0.1, terminal_value: { type: 'gordon_growth', stable_growth_rate: 0.02 } },
        projection: { terminal_date: '2025-12-31' },
        options: {},
      }),
    /calendar bounds/
  );
});

test('tornado rejects joint scenarios mislabeled as diagonal JSON', () => {
  const model = {
    id: 'joint-shocks',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
    },
    nodes: {
      revenue: { node_id: 'revenue', node_type: 'value', values: { '2025Q1': 100 } },
      cost: { node_id: 'cost', node_type: 'value', values: { '2025Q1': 20 } },
      profit: { node_id: 'profit', node_type: 'calculated', formula_text: 'revenue - cost' },
    },
    schema_version: 1,
  };
  const result = statements_analytics.runSensitivity(
    JSON.stringify(model),
    JSON.stringify({
      mode: 'full_grid',
      parameters: [
        {
          target: { kind: 'cell', node_id: 'revenue', period_id: '2025Q1' },
          base_value: 100,
          perturbations: [90, 110],
        },
        {
          target: { kind: 'cell', node_id: 'cost', period_id: '2025Q1' },
          base_value: 20,
          perturbations: [10, 30],
        },
      ],
      target_metrics: ['profit'],
    })
  );
  result.config.mode = 'diagonal';
  assert.throws(
    () => statements_analytics.generateTornadoEntries(JSON.stringify(result), 'profit', '2025Q1'),
    /exactly one/
  );
});
