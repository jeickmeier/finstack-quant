import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('composition preserves caller identity, stable ties, nested blocks and repeats', () => {
  const first = { id: 'a+b', operations: [{ kind: 'equity_price_pct', ids: ['A'], pct: 10 }] };
  const last = {
    id: 'c',
    priority: 10,
    operations: [{ kind: 'equity_price_pct', ids: ['A'], pct: -10 }],
  };
  const middle = {
    id: 'b+c',
    priority: 5,
    operations: [{ kind: 'equity_price_pct', ids: ['A'], pct: 5 }],
  };
  const block = scenarios.composeScenarios('block', [last, first]);
  const nested = scenarios.composeScenarios('whole', [middle, block, first]);
  assert.equal(nested.id, 'whole');
  assert.equal(nested.priority, 0);
  assert.equal(nested.resolution_mode, 'most_specific_wins');
  assert.deepEqual(
    nested.operations.map((op) => op.pct),
    [10, -10, 10, 5]
  );
  assert.equal(scenarios.composeScenarios('empty', []).id, 'empty');
  assert.throws(() => scenarios.composeScenarios(' ', []), /ID/);
  assert.throws(
    () =>
      scenarios.composeScenarios('mixed', [
        first,
        { id: 'empty', operations: [], resolution_mode: 'cumulative' },
      ]),
    /resolution_mode/
  );
});

test('cancellation preserves changes in order and excludes unchanged final targets', () => {
  // SCENARIOS-017 independent example. Integer prices with exact binary factors.
  const market = new core.MarketContext();
  try {
    market.insertEquityQuote('A', 100, 'USD');
    market.insertEquityQuote('B', 80, 'USD');
    const spec = {
      id: 'cancel',
      operations: [
        { kind: 'equity_price_pct', ids: ['A', 'B'], pct: 100 },
        { kind: 'equity_price_pct', ids: ['A'], pct: -50 },
        { kind: 'equity_price_pct', ids: ['B'], pct: 0 },
      ],
    };
    const applied = scenarios.applyScenario(spec, market.toJson(), '2025-01-15');
    assert.deepEqual(applied.market.prices.A, { equity_quote: { value: 100, currency: 'USD' } });
    assert.deepEqual(applied.market.prices.B, { equity_quote: { value: 160, currency: 'USD' } });
    assert.deepEqual(market.getPrice('B'), { equity_quote: { value: 80, currency: 'USD' } });
    const report = applied.report;
    assert.equal(report.user_operations, 3);
    assert.equal(report.operations_applied, 4);
    assert.equal(report.expanded_operations, 3);
    assert.equal(report.changed_actions, 2);
    assert.equal(report.unchanged_actions, 1);
    assert.equal(report.changed_effects, 3);
    assert.deepEqual(report.changes.market_targets, [{ kind: 'equity_price', spot_id: 'B' }]);
    assert.deepEqual(
      report.actions.map((row) => [
        row.operation_index,
        row.phase,
        row.shock_start,
        row.shock_count,
        row.changed_effects,
      ]),
      [
        [0, 'market', 0, 2, 2],
        [1, 'market', 2, 1, 1],
        [2, 'market', 3, 1, 0],
      ]
    );
    assert.deepEqual(
      report.applied_shocks.map((shock) => shock.level_change),
      [
        { before: 100, after: 200 },
        { before: 80, after: 160 },
        { before: 200, after: 100 },
        { before: 160, after: 160 },
      ]
    );
    assert.equal(scenarios.applicationReportWarningCount(report), 0);
    for (const key of [
      'user_operations',
      'expanded_operations',
      'operations_applied',
      'changed_actions',
      'unchanged_actions',
      'changed_effects',
    ]) {
      assert.throws(
        () => scenarios.applicationReportWarningCount({ ...report, [key]: 0 }),
        /action/
      );
    }
    for (const patch of [
      { market_targets: [] },
      { market_targets: [{ kind: 'equity_price', spot_id: 'A' }] },
      { changed_instrument_indices: [0] },
      { statement_nodes: ['income'] },
      { full_reprice_reason: 'fx_routing', all_dirty: true },
      { refresh_reporting_fx: true },
    ]) {
      const changes = { ...report.changes, ...patch };
      assert.throws(
        () => scenarios.applicationReportWarningCount({ ...report, changes }),
        /invalidation/
      );
    }
    for (const key of ['operation_index', 'shock_start', 'shock_count', 'changed_effects']) {
      const tampered = structuredClone(report);
      tampered.actions[1][key] = 0;
      assert.throws(
        () => scenarios.applicationReportEffectiveAsOf(tampered, '2025-01-15'),
        /action/
      );
    }
  } finally {
    market.free();
  }
});

test('composition and node delivery reject omitted controls', () => {
  assert.throws(() => scenarios.composeScenarios(undefined, []), TypeError);
  for (const operation of [
    { kind: 'curve_node_bp', curve_kind: 'discount', curve_id: 'USD-OIS', nodes: [['5Y', 10]] },
    { kind: 'vol_index_node_pts', curve_id: 'VIX', nodes: [['1M', 2]] },
    { kind: 'commodity_curve_node_pct', curve_id: 'WTI', nodes: [['1Y', 5]] },
  ]) {
    assert.throws(
      () => scenarios.parseScenarioSpec({ id: 'missing', operations: [operation] }),
      /match_mode/
    );
  }
});

test('point-date FX and equity delivery preserve quote basis and expose the 1/11 discrepancy', () => {
  // SCENARIOS-004 reference examples. The period-end pin overrides the 1.0 global.
  const market = new core.MarketContext();
  const fx = new core.FxMatrix('USD');
  const policy = core.FxConversionPolicy.periodEnd();
  const asOf = '2025-01-15';
  try {
    fx.setQuotes([
      ['EUR', 'USD', 1.0],
      ['USD', 'JPY', 150],
      ['EUR', 'JPY', 180],
    ]);
    fx.setQuoteOn('EUR', 'USD', asOf, policy, 1.2);
    market.insertFx(fx);
    market.insertEquityQuote('A', 100, 'USD').insertPrice('B', '123.4567', 'CAD');
    const pair = { kind: 'market_fx_pct', base: 'EUR', quote: 'USD', pct: 10 };
    const spec = {
      id: 'prices',
      operations: [
        { ...pair, policy: 'period_end' },
        { kind: 'equity_price_pct', ids: ['A'], pct: -60 },
        { kind: 'equity_price_pct', ids: ['A'], pct: -60 },
        { kind: 'equity_price_pct', ids: ['B'], pct: 10 },
      ],
    };
    const result = scenarios.applyScenario(spec, market.toJson(), asOf);
    const [spot, first, second, money] = result.report.applied_shocks.map((row) => row.shock);
    assert.deepEqual(
      [spot.kind, spot.on, spot.policy, spot.before, spot.after],
      ['fx', asOf, 'period_end', 1.2, 1.32]
    );
    assert.equal(spot.comparisons.length, 1);
    const [cross] = spot.comparisons;
    assert.deepEqual([cross.from, cross.to, cross.direct], ['EUR', 'JPY', 180]);
    assert.equal(cross.outcome.status, 'compared');
    assert.equal(cross.outcome.implied, 198);
    assert.ok(Math.abs(cross.outcome.relative_difference - 0.09090909090909091) < 1e-15);
    assert.deepEqual(
      result.report.warnings.map((row) => row.kind),
      ['fx_triangulation_inconsistent']
    );
    assert.deepEqual(first.after, { equity_quote: { value: 40, currency: 'USD' } });
    assert.deepEqual(second.after, { equity_quote: { value: 16, currency: 'USD' } });
    assert.deepEqual(money.after, { price: { amount: '135.80237', currency: 'CAD' } });
    assert.deepEqual(result.market.prices.A, { equity_quote: { value: 16, currency: 'USD' } });
    assert.deepEqual(market.getPrice('A'), { equity_quote: { value: 100, currency: 'USD' } });
    market.insertPrice('BETA', 1.2);
    for (const operation of [
      pair,
      { ...pair, policy: 'period_end', pct: true },
      { kind: 'equity_price_pct', ids: ['A'], pct: false },
      { kind: 'equity_price_pct', ids: ['BETA'], pct: 0 },
    ]) {
      assert.throws(() =>
        scenarios.applyScenario({ id: 'invalid', operations: [operation] }, market.toJson(), asOf)
      );
    }
  } finally {
    market.free();
    policy.free();
    fx.free();
  }
});

test('standalone delivery binds the reported owner, unit and action to the discount curve', () => {
  const market = new core.MarketContext();
  const asOf = '2025-01-15';
  const curve = core.DiscountCurve.flat('USD-OIS', asOf, 0.04, 'act_365f');
  try {
    market.insert(curve);
    const spec = {
      id: 'rates',
      operations: [
        { kind: 'curve_parallel_bp', curve_kind: 'discount', curve_id: 'USD-OIS', bp: 25 },
      ],
    };
    const { report } = scenarios.applyScenario(spec, market.toJson(), asOf);
    assert.equal(report.applied_shocks[0].shock.unit, 'bp');
    assert.equal(report.actions[0].curve.request.bp, 25);
    const wrongUnit = structuredClone(report);
    wrongUnit.applied_shocks[0].shock.unit = 'percent';
    assert.throws(() => scenarios.applicationReportWarningCount(wrongUnit), /action/);
    const wrongFamily = structuredClone(report);
    wrongFamily.applied_shocks[0].applies_to.target.curve_kind = 'forward';
    wrongFamily.changes.market_targets[0].curve_kind = 'forward';
    assert.throws(() => scenarios.applicationReportWarningCount(wrongFamily), /action/);
    const wrongAmount = structuredClone(report);
    wrongAmount.actions[0].curve.request.bp = 30;
    wrongAmount.applied_shocks[0].shock.value = 30;
    assert.throws(() => scenarios.applicationReportWarningCount(wrongAmount), /action/);
  } finally {
    curve.free();
    market.free();
  }
});
