import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import init, { core, covenants, statements, statements_analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const CUTOFF = '2023-12-31';
const QUARTERS = ['2024Q1', '2024Q2', '2024Q3', '2024Q4'];
const PERIOD_STARTS = ['2024-01-01', '2024-04-01', '2024-07-01', '2024-10-01', '2025-01-01'];
const values = (series) =>
  Object.fromEntries(QUARTERS.map((quarter, index) => [quarter, series[index]]));
const node = (nodeId, extra) => ({ node_id: nodeId, ...extra });

// LTM leverage is NaN until four quarters of EBITDA exist (2024Q4).
const MODEL = JSON.stringify({
  id: 'borrower',
  periods: {
    calendar: 'gregorian',
    periods: QUARTERS.map((id, index) => ({
      id,
      start: PERIOD_STARTS[index],
      end: PERIOD_STARTS[index + 1],
      is_actual: false,
    })),
  },
  nodes: {
    ebitda: node('ebitda', { node_type: 'value', values: values([25, 25, 25, 25]) }),
    interest_expense: node('interest_expense', {
      node_type: 'value',
      values: values([5, 5, 5, 10]),
    }),
    total_debt: node('total_debt', { node_type: 'value', values: values([300, 300, 300, 300]) }),
    ltm_ebitda: node('ltm_ebitda', { node_type: 'calculated', formula_text: 'ttm(ebitda)' }),
    leverage: node('leverage', {
      node_type: 'calculated',
      formula_text: 'total_debt / ltm_ebitda',
    }),
    interest_coverage: node('interest_coverage', {
      node_type: 'calculated',
      formula_text: 'ebitda / interest_expense',
    }),
  },
  schema_version: 1,
  source_snapshot: 'approved-forecast',
});
const evaluator = new statements.Evaluator();
const market = new core.MarketContext();
const RESULTS = evaluator.evaluateWithMarket(MODEL, market.toJson(), CUTOFF, CUTOFF);
const SNAPSHOT = evaluator.evaluate(MODEL);
market.free();
evaluator.free();

const spec = (covenantType, label, metricId, denominatorMetricId = null) => ({
  covenant: {
    covenant_type: covenantType,
    test_frequency: { count: 3, unit: 'months' },
    consequences: [],
    is_active: true,
    scope: 'maintenance',
    label,
    cure_period_days: null,
  },
  ...(metricId !== null ? { metric_id: metricId } : {}),
  ...(denominatorMetricId !== null ? { denominator_metric_id: denominatorMetricId } : {}),
});
const COVERAGE = spec(
  { kind: 'min_interest_coverage', threshold: 3.0 },
  'min_interest_coverage',
  'interest_coverage',
  'interest_expense'
);
const LEVERAGE = spec(
  { kind: 'max_debt_to_ebitda', threshold: 3.5 },
  'max_debt_to_ebitda',
  'leverage',
  'ebitda'
);

/** Coverage tested throughout; leverage added by a window from `start`. */
function withEngine(start, body) {
  const engine = covenants.CovenantEngine.fromJson(
    JSON.stringify({
      specs: [COVERAGE],
      windows: [{ start, end: '2024-12-31', covenants: [LEVERAGE, COVERAGE] }],
    })
  );
  try {
    return body(engine);
  } finally {
    engine.free();
  }
}

const request = (leverageNode = 'leverage') => ({
  scope: 'maintenance',
  covenant_ids: ['min_interest_coverage', 'max_debt_to_ebitda'],
  periods: QUARTERS,
  observed_through: CUTOFF,
  bindings: {
    interest_coverage: { node: 'interest_coverage', unit: { kind: 'ratio' } },
    interest_expense: { node: 'interest_expense', unit: { kind: 'ratio' } },
    leverage: { node: leverageNode, unit: { kind: 'ratio' } },
    ebitda: { node: 'ebitda', unit: { kind: 'ratio' } },
  },
});
const forecastConfig = {
  scope: 'maintenance',
  mode: { kind: 'deterministic' },
  breach_probability_cutoff: null,
};

test('verified assessment retains inactive and incomplete periods', () => {
  const report = withEngine('2024-07-01', (engine) =>
    statements_analytics.assessStatementCovenants(engine, MODEL, RESULTS, request())
  );
  assert.equal(report.provenance.run_id, RESULTS.provenance.run_id);
  assert.deepEqual(
    report.periods.map((row) => [row.date, row.assessments[1].outcome]),
    [
      ['2024-03-31', 'inactive'],
      ['2024-06-30', 'inactive'],
      ['2024-09-30', 'incomplete'],
      ['2024-12-31', 'passed'],
    ]
  );
  assert.equal(report.periods[2].assessments[1].missing_metric, 'leverage');
  assert.equal(report.periods[3].assessments[1].report.actual_value, 3);
});

test('explicit bindings apply equally to verified assessment and forecast', () => {
  withEngine('2024-07-01', (engine) => {
    const modelRequest = request('interest_coverage');
    const report = statements_analytics.assessStatementCovenants(
      engine,
      MODEL,
      RESULTS,
      modelRequest
    );
    const forecast = statements_analytics.forecastStatementCovenants(
      engine,
      MODEL,
      RESULTS,
      modelRequest,
      forecastConfig
    );
    assert.deepEqual(forecast.assessment, report);
    assert.deepEqual(
      forecast.breaches.map((breach) => [breach.covenant_id, breach.headroom_raw]),
      [
        ['max_debt_to_ebitda', -1.5],
        ['min_interest_coverage', -0.5],
      ]
    );
  });
});

test('full snapshot and an invalid forecast config fail validation', () => {
  withEngine('2024-10-01', (engine) => {
    assert.throws(
      () => statements_analytics.assessStatementCovenants(engine, MODEL, SNAPSHOT, request()),
      (error) => error.kind === 'validation' && /elected cutoff/.test(error.message)
    );
    assert.throws(
      () => statements_analytics.forecastStatementCovenants(engine, MODEL, RESULTS, request(), {}),
      (error) => error.kind === 'validation' && /missing field/.test(error.message)
    );
    assert.throws(
      () =>
        statements_analytics.forecastStatementCovenants(engine, MODEL, RESULTS, request(), {
          scope: 'maintenance',
          mode: { kind: 'analytic', volatility: 0.2 },
          breach_probability_cutoff: 0.05,
        }),
      (error) => error.kind === 'validation' && /reference_date/.test(error.message)
    );
  });
});

test('statementCovenantAssessmentTable preserves non-null columns and requires_external_assessment', () => {
  const neg = spec({ kind: 'negative', restriction: 'no new liens' }, 'neg_liens', null);
  const engine = covenants.CovenantEngine.fromJson(JSON.stringify({ specs: [COVERAGE, neg] }));
  try {
    const req = {
      scope: 'maintenance',
      covenant_ids: ['min_interest_coverage', 'neg_liens'],
      periods: ['2024Q1'],
      observed_through: CUTOFF,
      bindings: {
        interest_coverage: { node: 'interest_coverage', unit: { kind: 'ratio' } },
        interest_expense: { node: 'interest_expense', unit: { kind: 'ratio' } },
      },
    };
    const report = statements_analytics.assessStatementCovenants(engine, MODEL, RESULTS, req);
    assert.equal(report.periods[0].assessments[1].outcome, 'requires_external_assessment');
    const table = statements_analytics.statementCovenantAssessmentTable(report);
    const byName = Object.fromEntries(table.columns.map((col) => [col.name, col.data.values]));
    assert.deepEqual(
      table.columns.map((col) => col.name),
      [
        'period',
        'date',
        'is_actual',
        'covenant_id',
        'outcome',
        'passed',
        'threshold',
        'threshold_source',
        'headroom_raw',
        'missing_metric',
      ]
    );
    assert.deepEqual(byName.covenant_id, ['min_interest_coverage', 'neg_liens']);
    assert.deepEqual(byName.outcome, ['passed', 'requires_external_assessment']);
    assert.deepEqual(byName.period, ['2024Q1', '2024Q1']);
  } finally {
    engine.free();
  }
});
