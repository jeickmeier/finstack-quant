// Suggestions, alias packs and the diff of a saved mapping. Mirrors
// finstack-quant-py/tests/test_statements_suggest.py. Both read the fixtures
// the Rust tests use, under finstack-quant/statements/tests/data/source, and
// check the same outcomes.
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
const LABELS = JSON.parse(fixture('label_variants.json'));

// The next quarter's report: a new column, a renamed row, a new row and a
// gone row.
function nextQuarter() {
  const document = DOCUMENT.replace(
    '| Q2 2025 | Q2 2024 | % change |',
    '| Q3 2025 | Q2 2024 | % change |'
  )
    .replace('| Cost of sales |', '| Cost of revenue |')
    .replace(
      '| **Operating income** |',
      '| Restructuring charges | (9) | – | n/m | (9) | (9) |\n| **Operating income** |'
    )
    .replace('| Inventories | 300 | 310 |\n', '');
  assert.notEqual(document, DOCUMENT);
  return document;
}

test('real-world labels get the recorded suggestions', () => {
  const taxonomy = statements.taxonomyLoad('corporate');
  assert.ok(LABELS.length > 100);
  for (const expected of LABELS) {
    const source = statements.sourceTableFromRows('statement', ['FY2024'], [[expected.label, [1]]]);
    const [row] = statements.taxonomySuggest(taxonomy, source);
    assert.equal(row.status, expected.status, expected.label);
    assert.equal(row.to, expected.to, expected.label);
    if (expected.candidates) {
      // The fixture gives exact token-set overlap fractions, in rank order.
      assert.equal(row.candidates.length, expected.candidates.length, expected.label);
      expected.candidates.forEach(([item, score], i) => {
        assert.equal(row.candidates[i].item, item, expected.label);
        assert.ok(Math.abs(row.candidates[i].score - score) < 1e-15, expected.label);
      });
    }
  }
});

test('a parsed document is suggested row by row', () => {
  const rows = statements.taxonomySuggest(
    statements.taxonomyLoad('corporate'),
    statements.sourceTableFromMarkdown(DOCUMENT)
  );
  const find = (section, source, occurrence) =>
    rows.find(
      (row) =>
        row.section.includes(section) && row.source === source && row.occurrence === occurrence
    );

  const revenue = find('Operations', 'Revenue¹', 1);
  assert.equal(revenue.to, 'revenue');
  assert.equal(revenue.row, 1);
  assert.equal(revenue.candidates[0].score, 1);
  assert.equal(find('Operations', 'Other', 2).status, 'none');
  assert.equal(find('Operations', 'Other', 2).candidates, undefined);
  assert.equal(find('Operations', 'Net income', 1).to, 'net_income');
  const repeated = find('Cash Flows', 'Net income', 1);
  assert.equal(repeated.status, 'repeated');
  assert.equal(repeated.to, undefined);
  assert.equal(repeated.candidates[0].item, 'net_income');
  assert.ok(!rows.some((row) => row.source === 'Operating expenses:'));

  const proposed = rows.filter((row) => row.to).map((row) => row.to);
  assert.equal(new Set(proposed).size, proposed.length);
});

test('a firm alias teaches the next suggestion', () => {
  const taxonomy = statements.taxonomyLoad('corporate');
  const source = statements.sourceTableFromRows('income', ['FY2024'], [['Fee income', [1]]]);
  assert.equal(statements.taxonomySuggest(taxonomy, source)[0].status, 'none');

  const taught = statements.taxonomyWithAliases(taxonomy, { revenue: ['Fee income', 'Net Sales'] });
  assert.equal(statements.taxonomySuggest(taught, source)[0].to, 'revenue');
  assert.equal(taught.id, taxonomy.id);
  assert.equal(taught.items.length, taxonomy.items.length);
  const aliases = (t) => t.items.find((item) => item.id === 'revenue').aliases;
  assert.deepEqual(aliases(taught), [...aliases(taxonomy), 'Fee income']);
  assert.deepEqual(statements.taxonomyWithAliases(taught, { revenue: ['fee income'] }), taught);
  // The input is not modified, and JSON text is accepted.
  assert.equal(statements.taxonomySuggest(JSON.stringify(taxonomy), source)[0].status, 'none');

  const b = new statements.ModelBuilder('borrower');
  b.periods('2024Q1..2025Q4', '2025Q2');
  b.taxonomy(taught);
  b.importMapped(statements.sourceTableFromMarkdown(DOCUMENT), MAPPING);
});

test('an alias pack is validated', () => {
  const taxonomy = statements.taxonomyLoad('corporate');
  for (const [aliases, message] of [
    [{ revenues: ['Fees'] }, /no item 'revenues'/],
    [{ cogs: ['Net sales'] }, /already an alias of 'revenue'/],
    [{ cogs: [' - '] }, /is blank/],
  ]) {
    assert.throws(
      () => statements.taxonomyWithAliases(taxonomy, aliases),
      (e) => e.kind === 'validation' && message.test(e.message)
    );
  }
});

test('a second period reports only the changed rows', () => {
  assert.deepEqual(
    statements.sourceMappingDiff(MAPPING, statements.sourceTableFromMarkdown(DOCUMENT)),
    {}
  );

  const source = statements.sourceTableFromMarkdown(nextQuarter());
  const changed = statements.sourceMappingDiff(MAPPING, source);
  assert.deepEqual(changed, {
    new_rows: [
      { source: 'Cost of revenue', section: 'income', occurrence: 1, row: 2 },
      { source: 'Restructuring charges', section: 'income', occurrence: 1, row: 8 },
    ],
    gone_rows: [
      { source: 'Cost of sales', section: 'income', to: 'cogs', sign: -1 },
      { source: 'Inventories', section: 'balance', to: 'inventory' },
    ],
    new_columns: [{ header: 'Q3 2025', section: 'income', column: 1 }],
  });
  assert.deepEqual(statements.sourceMappingDiff(JSON.stringify(MAPPING), source), changed);

  // The suggestion for the renamed row is the item the gone row had.
  const renamed = statements
    .taxonomySuggest(statements.taxonomyLoad('corporate'), source)
    .find((row) => row.source === 'Cost of revenue');
  assert.equal(renamed.to, changed.gone_rows[0].to);

  // Import rejects the same document for the same rows.
  const b = new statements.ModelBuilder('borrower');
  b.periods('2024Q1..2025Q4', '2025Q3');
  b.taxonomy(statements.taxonomyLoad('corporate'));
  assert.throws(
    () => b.importMapped(source, MAPPING),
    (error) =>
      /source row 'Cost of revenue'/.test(error.message) &&
      /mapping row 'Inventories'/.test(error.message)
  );
});

test('a diff rejects sections that share a name', () => {
  const source = statements.sourceTableFromMarkdown(
    '## Income\n| | FY2024 |\n|---|---|\n| Revenue | 1 |\n## Operations\n| | FY2024 |\n|---|---|\n| Revenue | 1 |\n'
  );
  const mapping = {
    taxonomy: 'corporate',
    sections: { Operations: 'income' },
    columns: [{ header: 'FY2024', period: '2024' }],
    rows: [{ source: 'Revenue', section: 'income', to: 'revenue' }],
  };
  assert.throws(
    () => statements.sourceMappingDiff(mapping, source),
    (e) => e.kind === 'validation' && /would both be 'income'/.test(e.message)
  );
});
