// Tie-outs of a model imported through a source mapping. Mirrors
// finstack-quant-py/tests/test_statements_tie_out.py. Both read the fixture
// the Rust tests use,
// finstack-quant/statements/tests/data/source/three_statements.md and its
// mapping, and check the same outcomes.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { statements, statements_analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const fixture = (name) =>
  readFileSync(
    new URL(`../../../finstack-quant/statements/tests/data/source/${name}`, import.meta.url),
    'utf8'
  );
const DOCUMENT = fixture('three_statements.md');
const MAPPING = fixture('three_statements.mapping.json');

function model(document, mapping, periods = ['2024Q1..2025Q4', '2025Q2']) {
  const b = new statements.ModelBuilder('borrower');
  b.periods(...periods);
  b.taxonomy(statements.taxonomyLoad('corporate'));
  b.importMapped(statements.sourceTableFromMarkdown(document), JSON.parse(mapping));
  return b.build();
}

function run(spec) {
  const report = statements_analytics.runChecks(
    spec,
    'full_snapshot',
    statements.taxonomyChecks(spec)
  );
  const byCheck = Object.fromEntries(report.results.map((r) => [r.check_id, r.outcome]));
  return { report, byCheck };
}

test('the fixture ties out where it can be checked', () => {
  const spec = model(DOCUMENT, MAPPING);
  const suite = statements.taxonomyChecks(spec);
  assert.equal(suite.name, 'taxonomy_tie_outs');
  assert.equal(statements.checkSuiteSpecBuiltinCheckCount(suite), 0);
  assert.match(suite.description, /adjusted for one-off costs/);

  const { report, byCheck } = run(spec);
  assert.ok(!Object.values(byCheck).includes('fail'));
  // One quarter and six months are reported: no year-to-date sum exists.
  assert.equal(report.outcome, 'incomplete');
  assert.equal(byCheck['tie_out.derived.gross_profit'], 'pass');
  assert.equal(byCheck['tie_out.total.src.balance.total_current_assets'], 'pass');
  assert.equal(byCheck['tie_out.balance_sheet'], 'pass');
  assert.equal(byCheck['tie_out.ytd.src.income.revenue'], 'incomplete');
  assert.ok(!('tie_out.derived.ebitda' in byCheck));
});

test('a wrong sign is listed by the named derivation tie-out', () => {
  const wrong = MAPPING.replace('"to": "cogs", "sign": -1 }', '"to": "cogs" }');
  assert.notEqual(wrong, MAPPING);
  const { report, byCheck } = run(model(DOCUMENT, wrong));
  // A derivation difference is a warning: listed, and not a failure.
  assert.notEqual(report.outcome, 'fail');
  assert.equal(byCheck['tie_out.derived.gross_profit'], 'pass');
  const listed = report.results
    .find((result) => result.check_id === 'tie_out.derived.gross_profit')
    .findings.map((finding) => [finding.period, finding.severity]);
  assert.deepEqual(listed, [
    ['2024Q2', 'warning'],
    ['2025Q2', 'warning'],
  ]);
  assert.equal(byCheck['tie_out.total.src.income.gross_profit'], 'pass');
});

test('a misread digit fails the total tie-out naming the cell', () => {
  const misread = DOCUMENT.replace(
    '| Total current assets | 1,330 |',
    '| Total current assets | 1,380 |'
  );
  assert.notEqual(misread, DOCUMENT);
  const { report } = run(model(misread, MAPPING));
  const result = report.results.find(
    (r) => r.check_id === 'tie_out.total.src.balance.total_current_assets'
  );
  assert.equal(result.findings.length, 1);
  assert.equal(result.findings[0].period, '2025Q2');
  assert.equal(
    result.findings[0].message,
    "2025Q2: total row 'Total current assets' (section 'balance', row 5) differs from the " +
      'sum of its 3 rows; a cell of the total or of a child may be misread'
  );
});

const QUARTERS = `## Income

| | Q1 2025 | Q2 2025 | 6M 2025 |
|---|---|---|---|
| Revenue | 100 | 120 | 220 |
`;

const QUARTERS_MAPPING = JSON.stringify({
  taxonomy: 'corporate',
  currency: 'USD',
  tie_out_tolerance: 2,
  columns: [
    { header: 'Q1 2025', period: '2025Q1' },
    { header: 'Q2 2025', period: '2025Q2' },
    { header: '6M 2025', period: '2025Q2', basis: 'ytd' },
  ],
  rows: [{ source: 'Revenue', section: 'Income', to: 'revenue' }],
});

test('a wrong year-to-date figure fails its cumulative comparison', () => {
  const outcome = (document) =>
    run(model(document, QUARTERS_MAPPING, ['2025Q1..2025Q4', '2025Q2'])).byCheck[
      'tie_out.ytd.src.income.revenue'
    ];
  assert.equal(outcome(QUARTERS), 'pass');
  // Within the stated two units, then outside it.
  assert.equal(outcome(QUARTERS.replace('| 220 |', '| 222 |')), 'pass');
  assert.equal(outcome(QUARTERS.replace('| 220 |', '| 250 |')), 'fail');
});

test('a total names rows the mapping imports', () => {
  const wrong = MAPPING.replace(
    '"total_of": ["Revenue", "Cost of sales"]',
    '"total_of": ["Revenue", "Gross margin"]'
  );
  assert.notEqual(wrong, MAPPING);
  assert.throws(
    () => model(DOCUMENT, wrong),
    (e) => /differ in unit or in kind/.test(e.message)
  );
});
