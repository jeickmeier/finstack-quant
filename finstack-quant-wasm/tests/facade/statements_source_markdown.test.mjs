// A parsed markdown document imported through a source mapping. Mirrors
// finstack-quant-py/tests/test_statements_source_markdown.py. Both read the
// fixture the Rust tests use,
// finstack-quant/statements/tests/data/source/three_statements.md and its
// mapping, and check the same hand-computed figures.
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

function builder() {
  const b = new statements.ModelBuilder('borrower');
  b.periods('2024Q1..2025Q4', '2025Q2');
  b.taxonomy(statements.taxonomyLoad('corporate'));
  return b;
}

function evaluate(model) {
  const evaluator = new statements.Evaluator();
  try {
    return evaluator.evaluate(model);
  } finally {
    evaluator.free();
  }
}

const close = (actual, expected) =>
  assert.ok(Math.abs(actual - expected) < 1e-9 * Math.max(1, Math.abs(expected)), `${actual}`);

test('markdown tables are read as text under their headings', () => {
  const table = statements.sourceTableFromMarkdown(DOCUMENT);
  assert.deepEqual(
    table.sections.map((section) => section.id),
    [
      'Condensed Consolidated Statements of Operations',
      'Condensed Consolidated Balance Sheets',
      'Condensed Consolidated Statements of Cash Flows',
      'Key metrics',
    ]
  );
  const income = table.sections[0];
  assert.deepEqual(income.headers, ['Q2 2025', 'Q2 2024', '% change', '6M 2025', 'LTM Jun-25']);
  assert.deepEqual(income.rows[0], {
    label: 'Revenue¹',
    cells: ['$ 1,300', '$ 1,150', '13.0%', '$ 2,500', '$ 4,900'],
  });
  assert.deepEqual(income.rows[3], {
    label: 'Operating expenses:',
    cells: [null, null, null, null, null],
  });

  assert.throws(
    () => statements.sourceTableFromMarkdown('| a | b |\n| --- | --- |\n| x | 1 | 2 |\n'),
    (e) =>
      e.kind === 'validation' &&
      e.message.includes('Markdown line 3: the row has 3 cells and its table has 2 columns')
  );
  assert.throws(
    () => statements.sourceTableFromMarkdown('no table here'),
    (e) => e.kind === 'validation' && /no pipe table with a value column/.test(e.message)
  );
  assert.throws(
    () => statements.sourceTableFromMarkdown(42),
    (e) => e instanceof TypeError && e.kind === 'invalid_type'
  );
});

test('a parsed three-statement document imports', () => {
  const registry = statements.Registry.withBuiltins();
  const b = builder();
  b.importMapped(statements.sourceTableFromMarkdown(DOCUMENT), MAPPING);
  b.addAvailableMetrics(registry);
  registry.free();
  const model = b.build();
  const result = evaluate(model);
  const get = (node, period) => statements.statementResultGet(result, node, period);

  assert.equal(get('revenue', '2025Q2'), 1_300_000);
  assert.equal(get('cogs', '2025Q2'), 730_000);
  assert.equal(get('opex', '2025Q2'), 314_000);
  assert.equal(get('operating_income', '2025Q2'), 256_000);
  assert.equal(get('ebitda', '2025Q2'), 306_000);
  assert.equal(get('net_income', '2024Q2'), 120_000);
  assert.equal(get('total_debt', '2025Q2'), 2_000_000);
  assert.equal(get('total_debt', '2024Q4'), 2_050_000);
  close(get('fin.gross_margin', '2025Q2'), 0.43846153846153846);
  assert.equal(statements.statementResultGetMoney(result, 'revenue', '2025Q2').currency, 'USD');

  // A dash is the zero the mapping states; repeated labels stay apart; a
  // footnote mark is not part of a label; a percentage is an unscaled fraction.
  assert.equal(get('src.income.other', '2024Q2'), 0);
  assert.equal(get('src.income.other_2', '2025Q2'), 2_000);
  assert.equal(get('src.income.research_and_development', '2025Q2'), -50_000);
  assert.equal(get('src.income.gross_margin', '2025Q2'), 0.438);
  assert.equal(
    statements.statementResultGetMoney(result, 'src.income.gross_margin', '2025Q2'),
    undefined
  );
  const revenue = model.nodes['src.income.revenue'];
  assert.equal(revenue.name, 'Revenue¹');
  assert.deepEqual(revenue.meta.source, {
    label: 'Revenue¹',
    section: 'income',
    row: 1,
    tolerance: 1000,
  });
  for (const absent of [
    'src.income.operating_expenses',
    'src.cash_flow.net_income',
    'src.metrics.net_leverage',
  ]) {
    assert.ok(!(absent in model.nodes), absent);
  }
});

test('cumulative columns land on sibling nodes', () => {
  const b = builder();
  b.importMapped(statements.sourceTableFromMarkdown(DOCUMENT), MAPPING);
  const model = b.build();
  const result = evaluate(model);
  const get = (node, period) => statements.statementResultGet(result, node, period);

  assert.equal(get('src.income.revenue.ytd', '2025Q2'), 2_500_000);
  assert.equal(get('src.income.revenue.ltm', '2025Q2'), 4_900_000);
  assert.equal(get('src.metrics.adjusted_ebitda.ltm', '2025Q2'), 1_100_000);
  assert.equal(get('revenue', '2025Q2'), 1_300_000);
  const ytd = model.nodes['src.income.revenue.ytd'];
  assert.equal(ytd.name, 'Revenue¹ (YTD)');
  assert.deepEqual(ytd.meta.source, {
    label: 'Revenue¹',
    section: 'income',
    row: 1,
    tolerance: 1000,
    basis: 'ytd',
  });
  assert.ok(!('src.income.headcount_period_end.ytd' in model.nodes));

  // The cash flow statement is reported year to date only.
  assert.equal(get('src.cash_flow.capital_expenditures.ytd', '2025Q2'), -120_000);
  assert.equal(get('src.cash_flow.capital_expenditures.ytd', '2024Q2'), -110_000);
  assert.equal(get('src.cash_flow.capital_expenditures', '2025Q2'), undefined);
  assert.equal(get('capex', '2025Q2'), undefined);
});

test('a text cell is never coerced', () => {
  const markdown =
    '| | Q1 25 | Q2 25 |\n|---|---|---|\n| Sales | 1,00 | - |\n| Margin | 12% | 4.5x |\n';
  const mapping = {
    taxonomy: 'corporate',
    columns: [
      { header: 'Q1 25', period: '2025Q1' },
      { header: 'Q2 25', period: '2025Q2' },
    ],
    rows: [
      { source: 'Sales', section: 'table_1', to: 'revenue' },
      { source: 'Margin', section: 'table_1', kind: 'stock' },
    ],
  };
  const b = builder();
  b.valueScalar('cash', { '2025Q1': 5 });
  assert.throws(
    () => b.importMapped(statements.sourceTableFromMarkdown(markdown), mapping),
    (e) =>
      e.kind === 'validation' &&
      e.message.includes("cell ('Sales', column 1 'Q1 25') in section 'table_1' holds '1,00'") &&
      e.message.includes("cell ('Margin', column 2 'Q2 25') in section 'table_1' holds '4.5x'") &&
      e.message.includes(
        "cell ('Margin', column 1 'Q1 25') in section 'table_1' is a percentage ('12%')"
      ) &&
      e.message.includes(
        "1 cell(s) hold a dash, the first ('Sales', column 2 'Q2 25') in section 'table_1'"
      )
  );
  assert.deepEqual(Object.keys(b.build().nodes), ['cash']);

  // With the dash stated, the unreadable row ignored and the percentage row
  // a scalar, the same text imports.
  const fixed = {
    ...mapping,
    dash: 'missing',
    columns: [mapping.columns[0], { header: 'Q2 25', ignore: 'not read' }],
    rows: [
      { source: 'Sales', section: 'table_1', ignore: 'misprinted' },
      { ...mapping.rows[1], unit: 'scalar' },
    ],
  };
  const again = builder();
  again.importMapped(statements.sourceTableFromMarkdown(markdown), fixed);
  const result = evaluate(again.build());
  assert.equal(statements.statementResultGet(result, 'src.table_1.margin', '2025Q1'), 0.12);
});
