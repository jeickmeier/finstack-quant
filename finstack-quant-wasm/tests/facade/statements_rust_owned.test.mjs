/**
 * Statements and statements-analytics behaviour that Rust owns for both
 * hosts: model ingest and validation, result shapes (`GoalSeekResult`,
 * `DependencyTree`), Rust config types as inputs (`DcfOptions`), non-finite
 * sentinels and strict policies.
 *
 * `finstack-quant-py/tests/test_statements_rust_owned.py` asserts the same
 * cases against the Python bindings with the same inputs and numbers.
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { scenarios, statements, statements_analytics as sa } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const usd = (amount) => ({ amount: String(amount), currency: 'USD' });

function quarter(q, year = 2025) {
  const startMonth = (q - 1) * 3 + 1;
  const endYear = q === 4 ? year + 1 : year;
  const endMonth = q === 4 ? 1 : startMonth + 3;
  const pad = (m) => String(m).padStart(2, '0');
  return {
    id: `${year}Q${q}`,
    start: `${year}-${pad(startMonth)}-01`,
    end: `${endYear}-${pad(endMonth)}-01`,
    is_actual: false,
  };
}

/** One-quarter model: profit = revenue * 0.5, revenue = 100. */
/** A GoalSeekSpec solving `profit` = 60 in 2025Q1 by varying `revenue`. */
function goalSeekSpec(overrides = {}) {
  return {
    target: { kind: 'cell', node: 'profit', period: '2025Q1' },
    target_value: 60,
    target_tolerance: 1e-8,
    driver: { kind: 'cell', node: 'revenue', period: '2025Q1' },
    driver_tolerance: 1e-10,
    max_iterations: 100,
    search: { kind: 'bracket', lower: 0, upper: 200 },
    as_of: '2024-12-31',
    observed_through: '2024-12-31',
    update_model: true,
    ...overrides,
  };
}

function goalSeekModel() {
  return {
    id: 'goal-seek',
    source_snapshot: 'goal-seek-forecast',
    schema_version: 1,
    periods: { calendar: 'gregorian', periods: [quarter(1)] },
    nodes: {
      revenue: { node_id: 'revenue', node_type: 'value', values: { '2025Q1': 100 } },
      profit: { node_id: 'profit', node_type: 'calculated', formula_text: 'revenue * 0.5' },
    },
  };
}

/** Two annual forecast periods with USD ufcf and ebitda flows. */
function dcfModel() {
  const annual = (year) => ({
    id: String(year),
    start: `${year}-01-01`,
    end: `${year + 1}-01-01`,
    is_actual: false,
  });
  return {
    id: 'dcf',
    source_snapshot: 'qualified-dcf-forecast',
    schema_version: 1,
    meta: { currency: 'USD' },
    periods: { calendar: 'gregorian', periods: [annual(2025), annual(2026)] },
    nodes: {
      ufcf: { node_id: 'ufcf', node_type: 'value', values: { 2025: usd(100), 2026: usd(110) } },
      ebitda: { node_id: 'ebitda', node_type: 'value', values: { 2025: usd(50), 2026: usd(60) } },
    },
  };
}

const EXIT_MULTIPLE = { type: 'exit_multiple', terminal_metric: 999.0, multiple: 8.0 };

test('goalSeek returns the Rust GoalSeekResult with the model as an object', () => {
  const updated = sa.goalSeek(goalSeekModel(), goalSeekSpec());
  assert.ok(Math.abs(updated.achieved_value - 60) <= updated.target_tolerance);
  assert.equal(updated.target_value, 60);
  assert.notEqual(updated.original_run.run_id, updated.solved_run.run_id);
  assert.ok(Math.abs(updated.residual) <= updated.target_tolerance);
  assert.ok(updated.evaluations > 0);
  assert.ok(Math.abs(updated.solved_value - 120) < 1e-6);
  assert.equal(typeof updated.model, 'object');
  assert.ok(Math.abs(updated.model.nodes.revenue.values['2025Q1'] - 120) < 1e-6);
  // The updated model chains straight back into another call.
  assert.ok(
    Math.abs(new statements.Evaluator().evaluate(updated.model).cells.profit['2025Q1'].value - 60) <
      1e-6
  );

  const bare = sa.goalSeek(goalSeekModel(), goalSeekSpec({ update_model: false }));
  assert.equal(bare.model, null);
  assert.ok(Math.abs(bare.solved_value - 120) < 1e-6);
});

test('goalSeek requires an explicit update election and valid bounded search', () => {
  const withoutUpdateModel = goalSeekSpec();
  delete withoutUpdateModel.update_model;
  assert.throws(
    () => sa.goalSeek(goalSeekModel(), withoutUpdateModel),
    (e) => e instanceof Error && e.kind === 'validation' && /update_model/.test(e.message)
  );
  assert.throws(
    () => sa.goalSeek(goalSeekModel(), goalSeekSpec({ search: { kind: 'bracket', lower: 1 } })),
    (e) => e instanceof Error && e.kind === 'validation'
  );
  assert.throws(
    () => sa.goalSeekSpec(goalSeekSpec({ target_tolerance: -1e-6 })),
    (e) => e instanceof Error && e.kind === 'validation' && /tolerance/.test(e.message)
  );
});

test('dated DCF takes the Rust DcfOptions, including exit_multiple_metric_node', () => {
  const model = dcfModel();
  const request = {
    cut: { as_of: '2025-01-01', observed_through: '2025-01-01', currency: 'USD' },
    inputs: { wacc: 0.1, terminal_value: EXIT_MULTIPLE, net_debt_override: 0.0 },
    projection: { terminal_date: '2026-12-31' },
    options: {},
  };
  const explicitMetric = sa.evaluateDcf(model, request);
  const byNode = sa.evaluateDcf(model, {
    ...request,
    options: { exit_multiple_metric_node: 'ebitda' },
  });
  assert.notEqual(byNode.enterprise_value.amount, explicitMetric.enterprise_value.amount);
  assert.throws(
    () => sa.evaluateDcf(model, { ...request, options: { exit_multiple: 1 } }),
    (e) => e.kind === 'validation' && /exit_multiple/.test(e.message)
  );
});

const EMPTY_MARKET = {
  credit_indices: [],
  curves: [],
  dividends: [],
  fx: null,
  fx_delta_vol_surfaces: [],
  hierarchy: { roots: [] },
  inflation_indices: [],
  prices: {},
  series: [],
  surfaces: [],
  schema_version: 1,
  vol_cubes: [],
};

test('every model entry point applies the Rust semantic validation', () => {
  const empty = {
    id: 'empty',
    schema_version: 1,
    periods: { calendar: 'gregorian', periods: [] },
    nodes: {},
  };
  const spec = scenarios.parseScenarioSpec({ id: 'noop', operations: [] });
  for (const call of [
    () => statements.validateFinancialModelJson(empty),
    () => statements.modelNodeIds(empty),
    () => new sa.DependencyTracer(empty).dependencyTree('x'),
    () => scenarios.applyScenario(spec, EMPTY_MARKET, '2025-01-01', empty),
  ]) {
    assert.throws(call, (e) => e.kind === 'validation' && /at least one period/.test(e.message));
  }
});

test('capital-structure validators run the Rust validate()', () => {
  const invertedWaterfall = {
    priority_of_payments: ['fees', 'interest', 'amortization', 'equity', 'sweep'],
    available_cash_node: 'cash',
    ecf_sweep: { cash_measure: 'cash', sweep_fraction: 0.5, facilities: 'all_eligible' },
  };
  assert.throws(
    () => statements.validateCapitalStructureSpecJson({ waterfall: invertedWaterfall }),
    (e) => e.kind === 'validation' && /last entry/.test(e.message)
  );
  assert.throws(
    () =>
      statements.validateEcfSweepSpecJson({
        cash_measure: 'ebitda',
        sweep_fraction: 5.0,
        facilities: 'all_eligible',
      }),
    (e) => e.kind === 'validation' && /sweep_fraction/.test(e.message)
  );
  assert.throws(
    () =>
      statements.validatePikToggleSpecJson({
        liquidity_metric: 'cash',
        threshold: 1.0,
        elections: [],
      }),
    (e) => e.kind === 'validation' && /elections/.test(e.message)
  );
  const ok = JSON.parse(
    statements.validateEcfSweepSpecJson({
      cash_measure: 'ebitda',
      sweep_fraction: 0.5,
      facilities: 'all_eligible',
    })
  );
  assert.equal(ok.sweep_fraction, 0.5);
});

test('a prepayment price election validates and round-trips', () => {
  const ecf = { cash_measure: 'ebitda', sweep_fraction: 0.5, facilities: 'all_eligible' };
  for (const price of ['at_par', 'call_schedule']) {
    const checked = JSON.parse(statements.validateEcfSweepSpecJson({ ...ecf, price }));
    assert.equal(checked.price, price);
  }
  assert.throws(() => statements.validateEcfSweepSpecJson({ ...ecf, price: 'par' }), /at_par/);
});

test('computeMultiple treats a null metric as missing', () => {
  assert.equal(
    sa.computeMultiple(
      { id: 'subject', enterprise_value: 8500, ebitda: 1000, revenue: null },
      'ev_ebitda'
    ),
    8.5
  );
  assert.equal(
    sa.computeMultiple({ id: 'subject', enterprise_value: 8500, ebitda: null }, 'ev_ebitda'),
    undefined
  );
  assert.throws(
    () => sa.computeMultiple({ enterprise_value: 8500, ebitda: 1000 }, 'ev_ebitda'),
    (error) => error.kind === 'validation' && /id/.test(error.message)
  );
});

test('non-finite forecast and explanation values are JavaScript numbers', () => {
  const metrics = sa.backtestForecast([0.0, 0.0], [1.0, 2.0]);
  assert.equal(metrics.mape, null);
  assert.equal(metrics.smape, 200);
  assert.equal(metrics.mape_effective_n, 0);
  assert.equal(metrics.mae, 1.5);

  const model = {
    id: 'lag',
    schema_version: 1,
    periods: { calendar: 'gregorian', periods: [quarter(1), quarter(2)] },
    nodes: {
      revenue: { node_id: 'revenue', node_type: 'value', values: { '2025Q1': 100, '2025Q2': 110 } },
      lagged: { node_id: 'lagged', node_type: 'calculated', formula_text: 'lag(revenue, 1)' },
    },
  };
  const results = new statements.Evaluator().evaluate(model);
  assert.throws(
    () => sa.explainFormula(model, JSON.stringify(results), 'lagged', '2025Q1'),
    (e) => e.kind === 'not_found' && /is unavailable \(missing_input\)/.test(e.message)
  );
  // The statement result states the cell as unavailable instead of a number.
  assert.deepEqual(results.cells.lagged['2025Q1'], {
    status: 'unavailable',
    reason: 'missing_input',
    source: 'formula',
  });
});

test('check policies and variance config reject unknown keys', () => {
  const model = goalSeekModel();
  assert.throws(
    () => sa.runCreditUnderwritingChecks(model, 'full_snapshot', { coverage_min_warning: 2.0 }),
    (e) => e.kind === 'validation' && /coverage_min_warning/.test(e.message)
  );
  // A node key of the removed node mappings is such a key.
  assert.throws(
    () => sa.runCreditUnderwritingChecks(model, 'full_snapshot', { debt_node: 'revenue' }),
    (e) => e.kind === 'validation' && /debt_node/.test(e.message)
  );
  assert.throws(
    () => sa.runThreeStatementChecks(model, 'full_snapshot', { cash_node: 'cash' }),
    (e) => e.kind === 'validation' && /cash_node/.test(e.message)
  );
  // No policy is the default policy; a missing item of a core check leaves
  // the suite incomplete.
  const report = sa.runCreditUnderwritingChecks(model, 'full_snapshot');
  const coverage = report.results.find((result) => result.check_id === 'coverage_floor');
  assert.equal(coverage.outcome, 'incomplete');
  assert.ok(coverage.findings[0].nodes.includes('interest_expense'));
  const results = JSON.stringify(new statements.Evaluator().evaluate(model));
  assert.throws(
    () =>
      sa.runVariance(results, results, {
        baseline_label: 'a',
        comparison_label: 'b',
        metrics: ['revenue'],
        metric: ['profit'],
        periods: ['2025Q1'],
      }),
    (e) => e.kind === 'validation' && /metric/.test(e.message)
  );
});

test('DependencyTracer.dependencyTree returns the Rust DependencyTree and dependencyTreeText renders it', () => {
  const model = goalSeekModel();
  const tree = new sa.DependencyTracer(model).dependencyTree('profit');
  assert.deepEqual(tree, {
    node_id: 'profit',
    formula: 'revenue * 0.5',
    children: [{ node_id: 'revenue', formula: null, children: [] }],
  });
  assert.equal(
    new sa.DependencyTracer(model).dependencyTreeText('profit'),
    'profit (revenue * 0.5)\n└── revenue\n'
  );
  assert.equal(sa.traceDependencies, undefined);
});

test('evaluateScenarioSet returns the ScenarioResults map', () => {
  const out = sa.evaluateScenarioSet(goalSeekModel(), {
    scenarios: { base: {}, up: { overrides: { revenue: 200 } } },
  });
  assert.deepEqual(Object.keys(out), ['base', 'up']);
  assert.equal(out.up.cells.profit['2025Q1'].value, 100);
});

test('PIK elections are required and nonempty', () => {
  for (const elections of [undefined, null, []]) {
    const spec = { liquidity_metric: 'cash', threshold: 1 };
    if (elections !== undefined) spec.elections = elections;
    assert.throws(
      () => statements.validatePikToggleSpecJson(spec),
      (e) => e.kind === 'validation'
    );
  }
  assert.throws(
    () =>
      statements.validatePikToggleSpecJson({
        liquidity_metric: 'cash',
        threshold: 1,
        elections: [{ instrument_id: 'TL', pik_fraction: '1.5' }],
      }),
    (e) => e.kind === 'validation' && /pik_fraction/.test(e.message)
  );
  const spec = {
    liquidity_metric: 'cash',
    threshold: 1,
    elections: [{ instrument_id: 'TL', pik_fraction: '0.4' }],
  };
  assert.deepEqual(JSON.parse(statements.validatePikToggleSpecJson(spec)).elections, [
    { instrument_id: 'TL', pik_fraction: '0.4', notice_days: 0, min_coupon_periods: 0 },
  ]);
});
