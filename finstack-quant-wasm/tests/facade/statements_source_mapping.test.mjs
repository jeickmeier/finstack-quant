// A borrower's reported table imported through a source mapping. Mirrors
// finstack-quant-py/tests/test_statements_source_mapping.py: the same table,
// mapping and hand-computed figures.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { statements } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const ROWS = [
  ['Total net sales', [1200, 1300]],
  ['Product costs', [-500, -520]],
  ['Service costs', [-200, -210]],
  ['SG&A', [-250, -260]],
  ['Depreciation and amortisation', [-50, -50]],
  ['Adjusted EBITDA', [310, 320]],
  ['Headcount', [0.9, 0.95]],
  ['Memo: bookings', [1, null]],
];
const MAPPING = {
  taxonomy: 'corporate',
  scale: 1000,
  columns: [
    { header: 'Q1 25', period: '2025Q1' },
    { header: 'Q2 25', period: '2025Q2' },
  ],
  rows: [
    { source: 'Total net sales', section: 'income', to: 'revenue' },
    { source: 'Product costs', section: 'income', to: 'cogs', sign: -1 },
    { source: 'Service costs', section: 'income', to: 'cogs', sign: -1 },
    { source: 'SG&A', section: 'income', to: 'opex', sign: -1 },
    {
      source: 'Depreciation and amortisation',
      section: 'income',
      to: 'depreciation_amortization',
      sign: -1,
    },
    { source: 'Adjusted EBITDA', section: 'income', to: 'ebitda' },
    { source: 'Headcount', section: 'income', kind: 'stock', scale: 1, unit: 'scalar' },
    { source: 'Memo: bookings', section: 'income', ignore: 'not a statement line' },
  ],
};

const income = () => statements.sourceTableFromRows('income', ['Q1 25', 'Q2 25'], ROWS);

function builder() {
  const b = new statements.ModelBuilder('borrower');
  b.periods('2025Q1..Q4', '2025Q2');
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

test('a foreign table in thousands gives standard items and margins', () => {
  const registry = statements.Registry.withBuiltins();
  const b = builder();
  b.importMapped(income(), MAPPING);
  b.addAvailableMetrics(registry);
  registry.free();
  const model = b.build();

  const sales = model.nodes['src.income.total_net_sales'];
  assert.equal(sales.name, 'Total net sales');
  assert.deepEqual(sales.meta.source, {
    label: 'Total net sales',
    section: 'income',
    row: 1,
    tolerance: 1000,
  });
  assert.equal(
    model.nodes.cogs.formula_text,
    '-src.income.product_costs - src.income.service_costs'
  );
  assert.equal(
    model.nodes.ebitda.formula_text,
    'coalesce(src.income.adjusted_ebitda, ebit + depreciation_amortization)'
  );
  assert.ok(!('src.income.memo_bookings' in model.nodes));

  const result = evaluate(model);
  const get = (node, period) => statements.statementResultGet(result, node, period);
  assert.equal(get('src.income.product_costs', '2025Q1'), -500_000);
  assert.equal(get('src.income.headcount', '2025Q1'), 0.9);
  assert.equal(get('cogs', '2025Q1'), 700_000);
  assert.equal(get('gross_profit', '2025Q1'), 500_000);
  close(get('fin.gross_margin', '2025Q1'), 0.4166666666666667);
  // The reported EBITDA (310) is used, not the derived 300.
  assert.equal(get('ebitda', '2025Q1'), 310_000);
  close(get('fin.ebitda_margin', '2025Q1'), 0.25833333333333336);
});

test('a reported subtotal wins in actuals and the derivation fills forecasts', () => {
  const b = builder();
  b.importMapped(income(), { ...MAPPING, currency: 'USD' });
  for (const item of ['revenue', 'cogs', 'opex', 'depreciation_amortization']) {
    b.forecast(item, { method: 'growth_pct', params: { rate: 0 } });
  }
  const result = evaluate(b.build());
  assert.equal(statements.statementResultGet(result, 'ebitda', '2025Q2'), 320_000);
  // Flat forecasts: 1300 - 730 - 260 = 310 of EBIT, plus 50 of D&A.
  close(statements.statementResultGet(result, 'ebitda', '2025Q3'), 360_000);
  assert.equal(statements.statementResultGetMoney(result, 'ebitda', '2025Q2').currency, 'USD');
  // A row that states unit 'scalar' stays a plain number.
  assert.equal(
    statements.statementResultGetMoney(result, 'src.income.headcount', '2025Q1'),
    undefined
  );
  assert.equal(statements.statementResultGet(result, 'src.income.headcount', '2025Q1'), 0.9);
});

test('source tables are checked and combine', () => {
  const table = income();
  assert.deepEqual(table.sections[0].rows[7], { label: 'Memo: bookings', cells: [1, null] });
  const balance = statements.sourceTableFromRows(
    'balance',
    ['Q1 25', 'Q2 25'],
    [['Cash', [90, 95]]]
  );
  const combined = statements.sourceTableAppend(table, balance);
  assert.deepEqual(
    combined.sections.map((section) => section.id),
    ['income', 'balance']
  );
  assert.equal(table.sections.length, 1);
  assert.throws(
    () => statements.sourceTableAppend(combined, balance),
    (e) => e.kind === 'validation' && /already has a section 'balance'/.test(e.message)
  );
  assert.throws(
    () => statements.sourceTableFromRows('income', ['Q1 25'], [['Sales', [1, 2]]]),
    (e) => e.kind === 'validation' && /2 cells for 1 columns/.test(e.message)
  );
});

test('an import lists every problem and changes nothing', () => {
  const rows = MAPPING.rows.slice(0, -1).map((row) => ({ ...row }));
  rows[0].to = 'turnover';
  const b = builder();
  b.valueScalar('cash', { '2025Q1': 5 });
  assert.throws(
    () =>
      b.importMapped(income(), {
        ...MAPPING,
        rows,
        columns: [{ header: 'Q1 25', period: '2025Q1' }],
      }),
    (e) =>
      e.kind === 'validation' &&
      e.message.includes("maps to 'turnover', which is not an item of taxonomy 'corporate'") &&
      e.message.includes("source row 'Memo: bookings' (section 'income') is not in the mapping") &&
      e.message.includes("column 2 'Q2 25' (section 'income') has no entry in the mapping")
  );
  assert.throws(
    () => b.importMapped(income(), { ...MAPPING, rows: [{ source: 'Sales', section: 'income' }] }),
    (e) => e.kind === 'validation' && /must set exactly one of/.test(e.message)
  );
  assert.deepEqual(Object.keys(b.build().nodes), ['cash']);

  const bare = new statements.ModelBuilder('bare');
  bare.periods('2025Q1..Q4');
  assert.throws(() => bare.importMapped(income(), MAPPING), /the builder has no taxonomy/);
});

test('a mapping sets the model currency and dates every figure', () => {
  const document = {
    ...MAPPING,
    currency: 'USD',
    available_on: '2025-08-14',
    columns: [
      { header: 'Q1 25', period: '2025Q1', available_on: '2025-05-10' },
      { header: 'Q2 25', period: '2025Q2' },
    ],
  };
  const b = builder();
  b.importMapped(income(), document);
  const model = b.build();
  assert.equal(model.meta.currency, 'USD');
  // The column's own date, then the document's.
  assert.deepEqual(model.nodes['src.income.total_net_sales'].availability_dates, {
    '2025Q1': '2025-05-10',
    '2025Q2': '2025-08-14',
  });

  const other = builder();
  other.currency('EUR');
  assert.throws(
    () => other.importMapped(income(), document),
    /the mapping is in USD and the model's currency is/
  );
});

const REVENUE_ROWS = [
  ['Product', [60, 50]],
  ['Service', [40, 30]],
  ['Total revenue', [100, 80]],
];

const revenueMapping = (columns, total) => ({
  taxonomy: 'corporate',
  columns,
  rows: [
    { source: 'Product', section: 'income', to: 'revenue' },
    { source: 'Service', section: 'income', to: 'revenue' },
    { source: 'Total revenue', section: 'income', ...total },
  ],
});

test('a total and its children cannot map to one item', () => {
  const table = statements.sourceTableFromRows('income', ['Q1 25', 'Q2 25'], REVENUE_ROWS);
  const doubled = revenueMapping(MAPPING.columns, {
    to: 'revenue',
    total_of: ['Product', 'Service'],
  });
  assert.throws(
    () => builder().importMapped(table, doubled),
    /both map to 'revenue', which would count the child twice/
  );

  const typo = revenueMapping(MAPPING.columns, {
    to: 'revenue',
    total_of: [{ source: 'Product', occurence: 2 }],
  });
  assert.throws(
    () => builder().importMapped(table, typo),
    /did not match any variant of untagged enum TotalChild/
  );
});

test('a total and a row beneath its subtotal cannot map to one item', () => {
  const table = statements.sourceTableFromRows(
    'income',
    ['Q1 25', 'Q2 25'],
    [...REVENUE_ROWS.slice(0, 2), ['Net sales', [100, 80]], REVENUE_ROWS[2]]
  );
  const doubled = {
    taxonomy: 'corporate',
    columns: MAPPING.columns,
    rows: [
      { source: 'Product', section: 'income', to: 'revenue' },
      { source: 'Service', section: 'income', to: 'revenue' },
      { source: 'Net sales', section: 'income', kind: 'flow', total_of: ['Product', 'Service'] },
      { source: 'Total revenue', section: 'income', to: 'revenue', total_of: ['Net sales'] },
    ],
  };
  assert.throws(
    () => builder().importMapped(table, doubled),
    /which it totals through 'Net sales' \(section 'income'\), both map to 'revenue'/
  );
});

test('a total mapped beside its lines is a coverage finding', () => {
  const b = builder();
  b.importMapped(
    statements.sourceTableFromRows('income', ['Q1 25', 'Q2 25'], REVENUE_ROWS),
    revenueMapping(MAPPING.columns, { to: 'revenue' })
  );
  const findings = b.coverage(statements.Registry.withBuiltins()).findings;
  assert.deepEqual(
    findings.map((finding) => [finding.code, finding.item]),
    [['double_counted', 'revenue']]
  );
  assert.match(
    findings[0].message,
    /row 'Total revenue' \(section 'income'\) equals the sum of the other rows/
  );
  assert.equal(findings[0].rows.length, 3);
});

test('a position entry that states its header matches only that column', () => {
  const columns = [
    { section: 'income', column: 1, header: 'Q1 25', period: '2025Q1' },
    { section: 'income', column: 2, header: 'Q2 25', period: '2025Q2' },
  ];
  const document = revenueMapping(columns, { ignore: 'total' });
  builder().importMapped(
    statements.sourceTableFromRows('income', ['Q1 25', 'Q2 25'], REVENUE_ROWS),
    document
  );

  // The next document has other columns at the same positions.
  const following = statements.sourceTableFromRows('income', ['Q2 25', 'Q3 25'], REVENUE_ROWS);
  assert.throws(
    () => builder().importMapped(following, document),
    /column 1 'Q2 25' .* has no entry in the mapping/
  );
});

test('one figure mapped twice to an item is a coverage finding', () => {
  const netIncome = [['Net income', [10, 8]]];
  const table = statements.sourceTableAppend(
    statements.sourceTableFromRows('income', ['Q1 25', 'Q2 25'], netIncome),
    statements.sourceTableFromRows('cash_flow', ['Q1 25', 'Q2 25'], netIncome)
  );
  const b = builder();
  b.importMapped(table, {
    taxonomy: 'corporate',
    columns: MAPPING.columns,
    rows: [
      { source: 'Net income', section: 'income', to: 'net_income' },
      { source: 'Net income', section: 'cash_flow', to: 'net_income' },
    ],
  });
  const findings = b.coverage(statements.Registry.withBuiltins()).findings;
  assert.deepEqual(
    findings.map((finding) => [finding.code, finding.item]),
    [['double_counted', 'net_income']]
  );
  assert.match(findings[0].message, /so the item counts them twice/);
});
