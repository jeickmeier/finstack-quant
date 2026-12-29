/**
 * Facade tests for the statements / statements_analytics computation results.
 *
 * These entry points return structured JavaScript objects (not JSON strings
 * and not ES2015 `Map`s), matching the typed results the Python bindings
 * return from the same Rust code.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
const init = facade.default;
const { statements, statements_analytics } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

const MODEL_JSON = JSON.stringify({
  id: 'facade-model',
  periods: {
    calendar: 'gregorian',
    periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
  },
  nodes: {
    revenue: {
      node_id: 'revenue',
      node_type: 'value',
      values: { '2025Q1': 100000.0 },
    },
  },
  schema_version: 1,
});

test('statements model ingestion rejects node IDs that alias another forecast cache', () => {
  const model = JSON.parse(MODEL_JSON);
  model.nodes.cost = {
    node_id: 'revenue',
    node_type: 'value',
    values: { '2025Q1': 40000.0 },
  };
  const payload = JSON.stringify(model);
  const evaluator = new statements.Evaluator();
  try {
    for (const load of [
      statements.validateFinancialModelJson,
      (json) => evaluator.evaluate(json),
    ]) {
      assert.throws(
        () => load(payload),
        (error) => {
          assert.equal(error.kind, 'validation');
          assert.match(error.message, /does not match its embedded node_id/);
          return true;
        }
      );
    }
  } finally {
    evaluator.free();
  }
});

test('statements model ingestion rejects observations outside the model timeline', () => {
  const model = JSON.parse(MODEL_JSON);
  model.nodes.revenue.values['2025Q2'] = 200000.0;
  assert.throws(
    () => statements.validateFinancialModelJson(JSON.stringify(model)),
    /2025Q2.*not present in the model timeline/
  );
});

test('statements model ingestion reserves the wide-export timeline column', () => {
  const model = JSON.parse(MODEL_JSON);
  model.nodes = {
    period_id: { node_id: 'period_id', node_type: 'value', values: { '2025Q1': 100.0 } },
  };
  assert.throws(
    () => statements.validateFinancialModelJson(JSON.stringify(model)),
    /period_id.*reserved/
  );
});

const SENSITIVITY_CONFIG_JSON = JSON.stringify({
  mode: 'diagonal',
  parameters: [
    {
      target: { kind: 'cell', node_id: 'revenue', period_id: '2025Q1' },
      base_value: 100000.0,
      perturbations: [90000.0, 100000.0, 110000.0],
    },
  ],
  target_metrics: ['revenue'],
});

function assertStructured(value, label) {
  assert.ok(!(value instanceof Map), `${label} must not be an ES2015 Map`);
  assert.equal(typeof value, 'object', `${label} must be an object, not a JSON string`);
  assert.notEqual(value, null, `${label} must not be null`);
  const serialized = JSON.stringify(value);
  assert.ok(serialized.length > 2, `${label} must round-trip through JSON: ${serialized}`);
  return JSON.parse(serialized);
}

test('statements.Evaluator.evaluate returns a structured StatementResult', () => {
  const result = new statements.Evaluator().evaluate(MODEL_JSON);
  const roundTripped = assertStructured(result, 'Evaluator.evaluate result');
  // Property reads resolve directly off the returned object, not only after
  // a JSON round trip.
  assert.ok(result.cells, 'cells is directly readable');
  assert.ok(Object.keys(result.cells).includes('revenue'), 'revenue node present');
  assert.ok(roundTripped.cells.revenue, 'revenue survives serialization');
});

test('statements.Evaluator.evaluateMonteCarlo returns a structured object', () => {
  const config = JSON.stringify({ n_paths: 10, seed: '42', metrics: ['revenue'] });
  const results = new statements.Evaluator().evaluateMonteCarlo(MODEL_JSON, config);
  assertStructured(results, 'evaluateMonteCarlo result');
});

test('statements_analytics.runSensitivity returns a structured object', () => {
  const result = statements_analytics.runSensitivity(MODEL_JSON, SENSITIVITY_CONFIG_JSON);
  assertStructured(result, 'runSensitivity result');

  const entries = statements_analytics.generateTornadoEntries(
    JSON.stringify(result),
    'revenue',
    '2025Q1'
  );
  assert.ok(Array.isArray(entries), 'generateTornadoEntries returns an array');
  assert.equal(entries[0].parameter_id, 'revenue@2025Q1');
  assert.equal(typeof entries[0].downside, 'number');
  assert.equal(typeof entries[0].upside, 'number');
});

test('statements_analytics.runChecks returns a structured CheckReport', () => {
  const spec = JSON.stringify({
    name: 'formula suite',
    builtin_checks: [],
    formula_checks: [
      {
        id: 'revenue_positive',
        name: 'Revenue must be positive',
        category: 'internal_consistency',
        severity: 'error',
        mode: 'predicate',
        scope: 'all_periods',
        formula: 'revenue > 0',
        message_template: 'Revenue not positive in {period}',
        tolerance: null,
      },
    ],
  });
  const report = statements_analytics.runChecks(MODEL_JSON, 'full_snapshot', spec);
  assertStructured(report, 'runChecks result');
  assert.equal(report.results[0].check_id, 'revenue_positive');
  assert.equal(report.summary.failed, 0);

  const builder = new statements.ModelBuilder('check-replay');
  builder.periods('2025Q1..Q2', '2025Q2');
  builder.valueScalar('revenue', { '2025Q1': 100, '2025Q2': 125 });
  builder.availabilityDates('revenue', { '2025Q1': '2025-04-25', '2025Q2': '2025-07-25' });
  builder.sourceSnapshot('quarterly-releases');
  const snapshot = builder.build();
  const dated = statements_analytics.runChecks(snapshot, '2025-04-25', spec);
  assert.equal(dated.outcome, 'incomplete');
  assert.deepEqual(
    dated.results[0].findings.map((finding) => finding.period),
    ['2025Q2']
  );
  assert.equal(statements_analytics.runChecks(snapshot, '2025-07-25', spec).outcome, 'pass');

  const evaluator = new statements.Evaluator();
  try {
    const full = evaluator.evaluate(snapshot);
    assert.throws(
      () => statements_analytics.runChecks(snapshot, '2025-04-25', spec, full),
      /cutoff/
    );
  } finally {
    evaluator.free();
    builder.free();
  }
});

test('statements_analytics.evaluateScenarioSet returns a structured object', () => {
  const scenarioSet = JSON.stringify({
    scenarios: { upside: { parent: null, overrides: { revenue: 200000.0 } } },
  });
  const results = statements_analytics.evaluateScenarioSet(MODEL_JSON, scenarioSet);
  assertStructured(results, 'evaluateScenarioSet result');
  assert.ok(results.upside, 'scenario key is directly readable');
});

test('statements_analytics.creditAssessment returns a structured object', () => {
  const evaluated = new statements.Evaluator().evaluate(MODEL_JSON);
  const assessment = statements_analytics.creditAssessment(JSON.stringify(evaluated), '2025Q1');
  assertStructured(assessment, 'creditAssessment result');
  assert.equal(assessment.period, '2025Q1', 'assessment period is directly readable');
});

test('credit assessments require a reporting period even without credit nodes', () => {
  const evaluator = new statements.Evaluator();
  try {
    const evaluated = evaluator.evaluate(MODEL_JSON);
    for (const period of ['2025Q2', '2025']) {
      assert.throws(() => statements_analytics.creditAssessment(evaluated, period), {
        kind: 'validation',
        message: /not a period of the statement results/,
      });
    }
    const assessment = statements_analytics.creditAssessment(evaluated, '2025Q1');
    assert.equal(
      statements_analytics.creditAssessmentToText(assessment),
      'Credit Assessment as of 2025Q1\n\n'
    );
    assert.equal(
      statements_analytics.creditAssessmentToText(JSON.stringify(assessment)),
      'Credit Assessment as of 2025Q1\n\n'
    );
    assert.throws(() => statements_analytics.creditAssessmentToText('{}'), { kind: 'validation' });
  } finally {
    evaluator.free();
  }
});

test('statement unavailable cells survive JSON.stringify as typed cells', () => {
  const model = JSON.parse(MODEL_JSON);
  model.nodes.lagged = {
    node_id: 'lagged',
    node_type: 'calculated',
    formula_text: 'lag(revenue, 1)',
  };
  const result = new statements.Evaluator().evaluate(JSON.stringify(model));
  assert.deepEqual(result.cells.lagged['2025Q1'], {
    status: 'unavailable',
    reason: 'missing_input',
    source: 'formula',
  });
  assert.deepEqual(JSON.parse(JSON.stringify(result)).cells.lagged['2025Q1'], {
    status: 'unavailable',
    reason: 'missing_input',
    source: 'formula',
  });
});

test('statement declarations cannot relabel explicit foreign money', () => {
  const model = JSON.parse(MODEL_JSON);
  model.nodes.revenue.values['2025Q1'] = { amount: '100', currency: 'EUR' };
  model.nodes.revenue.value_type = { type: 'monetary', currency: 'USD' };
  assert.throws(
    () => new statements.Evaluator().evaluate(JSON.stringify(model)),
    /declares.*explicit values/
  );
});

test('statements.parseFormula returns the canonical text Python parse_formula returns', () => {
  // Same literal as the Python `parse_formula` doctest.
  assert.equal(statements.parseFormula('revenue-cogs'), 'revenue - cogs');
  assert.equal(statements.parseFormula('(revenue-cogs)/revenue'), '(revenue - cogs) / revenue');
  assert.equal(statements.parseAndCompile('revenue * 0.5'), undefined);
  assert.throws(
    () => statements.parseAndCompile('revenue +'),
    (error) => error.kind === 'validation'
  );
});

test('statements capital warnings are typed and the rescaling warnings are rejected', () => {
  const evaluator = new statements.Evaluator();
  try {
    const result = evaluator.evaluate(MODEL_JSON);
    result.meta.warnings = [
      {
        capital_structure: {
          period: '2025Q1',
          warning: { kind: 'interest_shortfall', instrument_id: 'TL', amount: 12.5 },
        },
      },
    ];
    assert.equal(statements.statementResultGet(result, 'revenue', '2025Q1'), 100000);
    // An opening-balance mismatch is an error, so no result carries these.
    for (const obsolete of [
      { kind: 'residual_scale_mismatch', applied_ratio: 10000000 },
      { kind: 'scale_clamped', raw_ratio: 10000000, clamped_ratio: 1 },
    ]) {
      result.meta.warnings[0].capital_structure.warning = obsolete;
      assert.throws(
        () => statements.statementResultGet(result, 'revenue', '2025Q1'),
        new RegExp(obsolete.kind)
      );
    }
  } finally {
    evaluator.free();
  }
});

test('statements correlated paths retain sampled shocks when peer values round flat', () => {
  function run(method, rho, tiny) {
    const model = JSON.parse(MODEL_JSON);
    model.id = 'direct-shocks';
    model.periods = {
      calendar: 'gregorian',
      periods: [1, 2, 3, 4].map((quarter) => ({
        id: `2025Q${quarter}`,
        start: `2025-${String(quarter * 3 - 2).padStart(2, '0')}-01`,
        end: quarter === 4 ? '2026-01-01' : `2025-${String(quarter * 3 + 1).padStart(2, '0')}-01`,
        is_actual: quarter === 1,
      })),
    };
    const params = {
      std_dev: tiny ? 1e-20 : 0.1,
      seed: '42',
      ...(method === 'mean_reverting'
        ? { long_run_mean: tiny ? 1e16 : 100, reversion_speed: 0.1 }
        : { mean: 0 }),
    };
    model.nodes = {
      peer: {
        node_id: 'peer',
        node_type: 'mixed',
        values: { '2025Q1': tiny ? 1e16 : 100 },
        forecast: { method, params },
      },
    };
    for (const [node, peer, correlation, seed] of [
      ['follower', 'peer', rho, 19],
      ['child', 'follower', 0.6, 23],
    ]) {
      model.nodes[node] = {
        node_id: node,
        node_type: 'mixed',
        formula_text: `${peer} * 0 + 100`,
        values: { '2025Q1': 100 },
        forecast: {
          method: 'normal',
          params: { mean: 0, std_dev: 1, seed: String(seed), correlation_with: peer, correlation },
        },
      };
    }
    const evaluator = new statements.Evaluator();
    try {
      return evaluator.evaluateMonteCarlo(
        JSON.stringify(model),
        JSON.stringify({
          n_paths: 16,
          seed: '7',
          metrics: ['peer', 'follower', 'child'],
          percentiles: [0.5],
          include_path_data: true,
        })
      );
    } finally {
      evaluator.free();
    }
  }
  function paths(result, metric) {
    const columns = result.path_data.columns;
    return columns[3].data.values.filter((_, i) => columns[2].data.values[i] === metric);
  }
  for (const method of ['normal', 'log_normal', 'mean_reverting']) {
    for (const rho of [-1, 0, 0.6, 1]) {
      const baseline = run(method, rho, false);
      const rounded = run(method, rho, true);
      // A log-normal level is restored from its logarithm, so it is flat to rounding.
      assert.ok(paths(rounded, 'peer').every((value) => Math.abs(value / 1e16 - 1) < 1e-12));
      for (const metric of ['follower', 'child'])
        assert.deepEqual(
          paths(rounded, metric),
          paths(baseline, metric),
          `${method}, rho=${rho}, ${metric}`
        );
    }
  }
});

test('model restoration rejects a second Jan 1 in place of Jan 2', () => {
  const model = JSON.parse(MODEL_JSON);
  model.periods = facade.core.buildPeriods('2025D001..D365');
  model.nodes.revenue.values = { '2025D001': 1 };
  assert.equal(model.periods.periods.length, 365);
  model.periods.periods[1] = model.periods.periods[0];
  assert.throws(() => statements.validateFinancialModelJson(JSON.stringify(model)), /unique/);
});

test('financial model derivations preserve literal metadata and the source model', () => {
  const builder = new statements.ModelBuilder('model-copy');
  builder.periods('2025Q1..Q1');
  builder.value('revenue', { '2025Q1': 100 });
  const original = builder.build();
  const derived = statements.financialModelSpecWithCurrency(
    statements.financialModelSpecWithMeta(original, 'literal', '{"revision":1}'),
    'USD'
  );
  assert.equal(derived.meta.literal, '{"revision":1}');
  assert.equal(derived.meta.currency, 'USD');
  assert.equal(original.meta, undefined);
  const resumed = statements.ModelBuilder.fromSpec(derived);
  resumed.asMoney('margin', 'revenue * 0.5');
  const extended = resumed.build();
  assert.equal(statements.financialModelHasNode(extended, 'margin'), true);
  const evaluator = new statements.Evaluator();
  try {
    const result = evaluator.evaluate(extended);
    const margin = statements.statementResultGetMoney(result, 'margin', '2025Q1');
    assert.equal(Number(margin.amount), 50);
    assert.equal(margin.currency, 'USD');
  } finally {
    evaluator.free();
  }
  assert.equal(statements.financialModelHasNode(derived, 'margin'), false);
  assert.throws(
    () => statements.financialModelSpecWithReportingCurrency(derived, 'EUR'),
    /needs a capital structure/
  );
});
