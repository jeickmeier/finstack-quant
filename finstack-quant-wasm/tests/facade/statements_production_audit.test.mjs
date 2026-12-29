import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { statements, statements_analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function model(values, forecast) {
  return {
    id: 'statement-production',
    schema_version: 1,
    periods: {
      calendar: 'gregorian',
      periods: [
        { id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: true },
        { id: '2025Q2', start: '2025-04-01', end: '2025-07-01', is_actual: false },
        { id: '2025Q3', start: '2025-07-01', end: '2025-10-01', is_actual: false },
        { id: '2025Q4', start: '2025-10-01', end: '2026-01-01', is_actual: false },
      ],
    },
    nodes: {
      revenue: {
        node_id: 'revenue',
        node_type: 'mixed',
        values,
        ...(forecast ? { forecast } : {}),
      },
    },
  };
}

// Compound from Q1's 80 or repeat the two identical seasonal cycles.
// Explicit Q2 replaces only that cell. Subsequent slots keep their phase.
for (const [forecast, q2, q3, q4] of [
  [{ method: 'growth_pct', params: { rate: 0.1 } }, 88, 96.8, 106.48],
  [
    {
      method: 'seasonal',
      params: {
        historical: [100, 60, 120, 80, 100, 60, 120, 80],
        season_length: 4,
        mode: 'additive',
      },
    },
    100,
    60,
    120,
  ],
]) {
  test(`${forecast.method} retains run anchoring and phase across leading explicit forecasts`, () => {
    const baseline = model({ '2025Q1': 80 }, forecast);
    const overridden = structuredClone(baseline);
    overridden.nodes.revenue.values['2025Q2'] = 999;
    const evaluator = new statements.Evaluator();
    try {
      for (const [input, second] of [
        [baseline, q2],
        [overridden, 999],
      ]) {
        const cells = evaluator.evaluate(JSON.stringify(input)).cells.revenue;
        assert.ok(Math.abs(cells['2025Q2'].value - second) < 1e-12);
        assert.ok(Math.abs(cells['2025Q3'].value - q3) < 1e-12);
        assert.ok(Math.abs(cells['2025Q4'].value - q4) < 1e-12);
      }
    } finally {
      evaluator.free();
    }
  });
}

test('formula residual checks accept the tolerance boundary and reject larger residuals', () => {
  const m = model({ '2025Q1': 0, '2025Q2': 0.1, '2025Q3': -0.1, '2025Q4': 0.2 });
  const suite = {
    name: 'residual',
    builtin_checks: [],
    formula_checks: [
      {
        id: 'residual',
        name: 'Residual',
        category: 'accounting_identity',
        severity: 'error',
        mode: 'residual',
        scope: 'all_periods',
        formula: 'revenue',
        message_template: 'residual {period}',
        tolerance: 0.1,
      },
    ],
  };
  const report = statements_analytics.runChecks(
    JSON.stringify(m),
    'full_snapshot',
    JSON.stringify(suite)
  );
  assert.deepEqual(
    report.results[0].findings.map((finding) => finding.period),
    ['2025Q4']
  );
  suite.formula_checks[0].formula = 'revenue <= 0.1';
  suite.formula_checks[0].mode = 'predicate';
  suite.formula_checks[0].tolerance = null;
  assert.deepEqual(
    statements_analytics
      .runChecks(JSON.stringify(m), 'full_snapshot', JSON.stringify(suite))
      .results[0].findings.map((f) => f.period),
    ['2025Q4']
  );
});

test('retained earnings accepts the elected inflow-positive dividend convention', () => {
  const m = model({ '2025Q1': 100, '2025Q2': 100, '2025Q3': 100, '2025Q4': 100 });
  m.nodes.re = {
    node_id: 're',
    node_type: 'value',
    values: { '2025Q1': 1000, '2025Q2': 1080, '2025Q3': 1160, '2025Q4': 1240 },
  };
  m.nodes.div = {
    node_id: 'div',
    node_type: 'value',
    values: { '2025Q1': -20, '2025Q2': -20, '2025Q3': -20, '2025Q4': -20 },
  };
  const suite = {
    name: 'signed-dividends',
    formula_checks: [],
    builtin_checks: [
      {
        type: 'retained_earnings_reconciliation',
        retained_earnings_node: 're',
        net_income_node: 'revenue',
        // 1000 = 920 + 100 of income - 20 of signed dividends.
        opening_balance: { date: '2025-01-01', value: 920 },
        dividends_node: 'div',
        dividends_sign_convention: 'inflow_positive',
      },
    ],
  };
  const report = statements_analytics.runChecks(
    JSON.stringify(m),
    'full_snapshot',
    JSON.stringify(suite)
  );
  assert.equal(report.summary.failed, 0);
});

test('goal seek rejects a discontinuity that brackets the target without reaching it', () => {
  const m = model({ '2025Q1': 1, '2025Q2': 1, '2025Q3': 1, '2025Q4': 1 });
  m.source_snapshot = 'discontinuity-forecast';
  m.periods.periods[0].is_actual = false;
  m.nodes.target = {
    node_id: 'target',
    node_type: 'calculated',
    formula_text: 'if(revenue < 0, 0, 1)',
  };
  assert.throws(
    () =>
      statements_analytics.goalSeek(JSON.stringify(m), {
        target: { kind: 'cell', node: 'target', period: '2025Q4' },
        target_value: 0.5,
        target_tolerance: 1e-9,
        driver: { kind: 'cell', node: 'revenue', period: '2025Q4' },
        driver_tolerance: 1e-10,
        max_iterations: 100,
        as_of: '2024-12-31',
        observed_through: '2024-12-31',
        update_model: true,
        search: { kind: 'bracket', lower: -1, upper: 1 },
      }),
    /residual|target.*tolerance/i
  );
});
