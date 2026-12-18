// The coverage report of a model built from mapped source rows. Mirrors
// finstack-quant-py/tests/test_statements_coverage.py. Both read the fixture
// the Rust tests use,
// finstack-quant/statements/tests/data/source/three_statements.md and its
// mapping, and check the same statuses.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { statements } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const fixture = (name) =>
  readFileSync(
    new URL(`../../../finstack-quant/statements/tests/data/source/${name}`, import.meta.url),
    'utf8'
  );
const DOCUMENT = fixture('three_statements.md');
const MAPPING = JSON.parse(fixture('three_statements.mapping.json'));

function imported() {
  const b = new statements.ModelBuilder('borrower');
  b.periods('2024Q1..2025Q4', '2025Q2');
  b.taxonomy(statements.taxonomyLoad('corporate'));
  b.importMapped(statements.sourceTableFromMarkdown(DOCUMENT), MAPPING);
  return b;
}

const byId = (entries) => Object.fromEntries(entries.map((entry) => [entry.id, entry]));

test('items say where their figures come from', () => {
  const report = imported().coverage(statements.Registry.withBuiltins());
  assert.equal(report.taxonomy, 'corporate');
  assert.equal(report.items.length, 47);
  const items = byId(report.items);

  const grossProfit = items.gross_profit;
  assert.equal(grossProfit.status, 'reported');
  assert.deepEqual(grossProfit.rows, [
    { node: 'src.income.gross_profit', section: 'income', label: 'Gross profit', row: 3 },
  ]);
  assert.deepEqual(grossProfit.reported_periods, ['2024Q2', '2025Q2']);
  assert.equal(grossProfit.derivation, 'revenue - cogs');
  assert.deepEqual(grossProfit.derived_periods, [
    '2024Q1',
    '2024Q3',
    '2024Q4',
    '2025Q1',
    '2025Q3',
    '2025Q4',
  ]);

  assert.equal(items.ebit.status, 'derived');
  // Reported year to date only: the item resolves and holds nothing.
  assert.equal(items.cfo.status, 'no_data');
  assert.deepEqual(items.cfo.cumulative, [
    'src.cash_flow.net_cash_provided_by_operating_activities.ytd',
  ]);
  assert.equal(items.free_cash_flow.status, 'no_data');
  assert.deepEqual(items.working_capital, {
    id: 'working_capital',
    name: 'Working capital',
    status: 'missing',
    needs: ['current_liabilities'],
  });
  assert.deepEqual(items.cash_interest.blocks, [
    'fin.ebitda_less_capex_coverage',
    'fin.cash_interest_coverage',
  ]);
  assert.deepEqual(report.unmapped[0], {
    node: 'src.income.other_2',
    section: 'income',
    label: 'Other',
    row: 10,
  });
  assert.deepEqual(report.findings, []);
});

test('metrics are available, blocked or without data', () => {
  const registry = statements.Registry.withBuiltins();
  const builder = imported();
  const report = builder.coverage(registry);
  const count = (status) => report.metrics.filter((metric) => metric.status === status).length;
  assert.deepEqual([count('available'), count('no_data'), count('blocked')], [19, 3, 6]);
  const metrics = byId(report.metrics);
  assert.deepEqual(metrics['fin.fixed_charge_coverage'].missing, [
    { id: 'cash_taxes' },
    { id: 'scheduled_cash_interest_due' },
    { id: 'scheduled_principal_due' },
  ]);
  assert.deepEqual(metrics['fin.fcf_to_debt'], {
    id: 'fin.fcf_to_debt',
    name: 'FCF to Debt',
    status: 'no_data',
    no_data: ['cfo', 'capex'],
  });

  // The report agrees with the model that is built and evaluated.
  builder.addAvailableMetrics(registry);
  const model = builder.build();
  const nodeIds = new Set(statements.modelNodeIds(model));
  const evaluator = new statements.Evaluator();
  const result = evaluator.evaluate(model);
  evaluator.free();
  for (const metric of report.metrics) {
    assert.equal(nodeIds.has(metric.id), metric.status !== 'blocked', metric.id);
    if (metric.status === 'no_data') {
      for (const period of ['2024Q2', '2025Q2']) {
        assert.equal(statements.statementResultGet(result, metric.id, period), undefined);
      }
    }
  }
  const margin = statements.statementResultGet(result, 'fin.gross_margin', '2025Q2');
  assert.ok(Math.abs(margin - 0.43846153846153846) < 1e-12);
});

test('the report answers when the build would fail', () => {
  const registry = statements.Registry.withBuiltins();
  const builder = new statements.ModelBuilder('borrower');
  builder.periods('2025Q1..Q2');
  builder.taxonomy(statements.taxonomyLoad('corporate'));
  builder.valueScalar('revenue', { '2025Q1': 100 });
  builder.addMetricFromRegistry('fin.gross_margin', registry);
  const report = builder.coverage(registry);
  assert.deepEqual(byId(report.metrics)['fin.gross_margin'].missing, [
    { id: 'gross_profit', needs: ['cogs'] },
  ]);
  assert.ok(byId(report.items).cogs.blocks.includes('fin.gross_margin'));
  assert.throws(() => builder.build(), /metric 'fin.gross_margin' is missing 'gross_profit'/);
});
