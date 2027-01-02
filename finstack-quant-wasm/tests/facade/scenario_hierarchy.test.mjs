import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const fixture = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant/scenarios/tests/data/hierarchy_overlap.json', import.meta.url),
    'utf8'
  )
);

test('hierarchy keeps typed placement and suppression order through execution', () => {
  const market = new core.MarketContext();
  const asOf = '2025-01-15';
  market.insert(core.DiscountCurve.flat('A', asOf, 0.04, 'act_365f'));
  market.insert(core.DiscountCurve.flat('B', asOf, 0.04, 'act_365f'));
  market.setHierarchy(fixture.hierarchy);
  const result = scenarios.applyScenario(fixture.scenario, market.toJson(), asOf);
  const shocked = core.MarketContext.fromJson(result.market);
  assert.deepEqual(shocked.hierarchy, fixture.hierarchy);
  assert.deepEqual(result.report.hierarchy_selections, fixture.selections);
  assert.equal(result.report.expanded_operations, 6);
  // Offline one-year factors and absolute tolerance rationale in hierarchy_overlap.json.
  assert.ok(Math.abs(shocked.getDiscount('A').df(1) - Number('0.9559974818330999')) < 1e-14);
  assert.ok(Math.abs(shocked.getDiscount('B').df(1) - 0.958390465520947) < 1e-14);
  result.report.hierarchy_selections[0].matched_depth = 2;
  assert.throws(
    () => scenarios.applicationReportWarningCount(result.report),
    /matched path and depth/
  );
  shocked.free();
  market.free();
});

test('hierarchy rejects duplicate tag keys and extra association fields', () => {
  const market = new core.MarketContext();
  assert.throws(
    () => market.setHierarchy('{"roots":[{"name":"R","node":{"tags":{"a":"x","a":"y"}}}]}'),
    /duplicate/i
  );
  const invalid = structuredClone(fixture.hierarchy);
  invalid.roots[0].node.children[0].node.targets[0].currency = 'USD';
  assert.throws(() => market.setHierarchy(invalid), /string "currency", expected "kind" or "id"/);
  assert.equal(market.hierarchy, undefined);
  market.free();
});

test('the first direct failure precedes later hierarchy binding', () => {
  const input = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant/scenarios/tests/data/first_error.json', import.meta.url),
      'utf8'
    )
  );
  const market = new core.MarketContext();
  try {
    market.insertEquityQuote('SPX', 100, 'USD');
    market.setHierarchy(input.hierarchy);
    assert.throws(
      () => scenarios.applyScenario(input.scenario, market.toJson(), '2025-01-15'),
      /Market data not found: FIRST/
    );
    assert.deepEqual(market.getPrice('SPX'), { equity_quote: { value: 100, currency: 'USD' } });
  } finally {
    market.free();
  }
});

test('hierarchy uses Unicode White_Space for segments and keys', () => {
  const market = new core.MarketContext();
  const valid = { roots: [{ name: '\ufeff', node: { tags: { '\ufeff': 'USD' } } }] };
  try {
    market.setHierarchy(valid);
    assert.deepEqual(market.hierarchy, valid);
    for (const invalid of [
      { roots: [{ name: '\u0085', node: {} }] },
      { roots: [{ name: 'Rates', node: { tags: { '\u0085': 'USD' } } }] },
    ]) {
      assert.throws(() => market.setHierarchy(invalid), /whitespace-only/);
      assert.deepEqual(market.hierarchy, valid);
    }
  } finally {
    market.free();
  }
});

test('hierarchy preserves literal tag names and selects the exact nested placement', () => {
  const market = new core.MarketContext();
  try {
    const day = '2025-01-15';
    market.insert(core.DiscountCurve.flat('A', day, 0.04, 'act_365f'));
    market.insert(core.DiscountCurve.flat('B', day, 0.04, 'act_365f'));
    const tree = structuredClone(fixture.hierarchy);
    const tags = { ['__proto__']: 'credit', constructor: 'desk', '01': 'rates' };
    tree.roots[0].node.children[0].node.tags = tags;
    market.setHierarchy(tree);
    assert.deepEqual(market.hierarchy, tree);
    const operation = {
      kind: 'hierarchy_curve_parallel_bp',
      curve_kind: 'discount',
      target: {
        path: ['Rates'],
        tag_filter: { predicates: [{ equals: { key: '__proto__', value: 'credit' } }] },
      },
      bp: 50,
    };
    const result = scenarios.applyScenario(
      { id: 'credit', operations: [operation] },
      market.toJson(),
      day
    );
    assert.deepEqual(result.market.hierarchy, tree);
    assert.deepEqual(
      result.report.hierarchy_selections.map((entry) => entry.matched_path),
      [['Rates', '2']]
    );
    const shocked = core.MarketContext.fromJson(result.market);
    try {
      // The 50 bp increase makes A's flat continuous rate 4.5%.
      // The independent one-year factor and bound are in hierarchy_overlap.json.
      assert.ok(Math.abs(shocked.getDiscount('A').df(1) - Number('0.9559974818330999')) < 1e-14);
    } finally {
      shocked.free();
    }
  } finally {
    market.free();
  }
});
