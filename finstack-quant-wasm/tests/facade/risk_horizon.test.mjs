// Independent ACT/365F controls.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARALLEL_HORIZON = {
  method: 'parallel',
  execution_policy: 'parallel',
  full_cross_attribution: false,
  residual_abs: 1,
  residual_fraction: 0.001,
};

test('deposit annualization on binary discount knots', () => {
  // Take only the inputs from the original parity case.
  const { instrument, market, as_of, scenario } = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant-py/tests/data/scenarios_wasm_parity.json', import.meta.url)
    )
  ).horizon;
  const report = scenarios.computeHorizonReturn(
    instrument,
    market,
    as_of,
    scenario,
    PARALLEL_HORIZON
  );
  assert.equal(report.horizon_days, 31);
  // One rate shift before the deposit matures. No settlement or FX.
  assert.deepEqual(report.settlement_cash, { currency: 'USD', amount: '0' });
  assert.equal(report.controls.method, 'parallel');
  assert.equal(report.controls.execution_policy, 'parallel');
  assert.equal(report.summary.cross_factor_contribution, 0);
  assert.equal(report.summary.residual_contribution, 0);
  assert.equal(report.summary.fx_translation_active, false);
  assert.equal(report.summary.fx_translation_contribution, null);
  assert.ok(Math.abs(Number(report.initial_value.amount) - 999876.5946955216) < 1e-8);
  assert.ok(Math.abs(Number(report.terminal_value.amount) - 1002266.2667288688) < 1e-8);
  assert.ok(Math.abs(Number(report.attribution.total_pnl.amount) - 2389.6720333471567) < 1e-8);
  assert.ok(Math.abs(report.summary.total_return - 0.00238996696794853) < 1e-12);
  assert.ok(Math.abs(report.summary.annualized_return - 0.028505070795279728) < 1e-12);
  const elected = scenarios.computeHorizonReturn(instrument, market, as_of, scenario, {
    ...PARALLEL_HORIZON,
    model: 'discounting',
  });
  assert.ok(Math.abs(Number(elected.terminal_value.amount) - 1002266.2667288688) < 1e-8);
  assert.equal(elected.controls.model, 'discounting');
  assert.equal(elected.attribution.meta.opening_provenance.model, 'discounting');
  assert.equal(elected.attribution.meta.closing_provenance.model, 'discounting');
  elected.controls.model = 'black76';
  assert.throws(
    () => scenarios.horizonResultTotalReturn(elected),
    /inconsistent horizon pricing provenance/
  );
  // Entry checks require an otherwise valid report produced by the pricer.
  for (const [field, value, message] of [
    ['initial_value', 'invalid', /invalid|decimal/i],
    ['terminal_value', '99', /holder marks and cash do not reconcile/],
    ['rates_curves_pnl', 'EUR', /Currency mismatch/],
  ]) {
    const tampered = structuredClone(report);
    if (field === 'rates_curves_pnl') tampered.attribution[field].currency = value;
    else tampered[field].amount = value;
    for (const bad of [tampered, JSON.stringify(tampered)]) {
      assert.throws(
        () => scenarios.horizonResultAnnualizedReturn(bad),
        (error) => error.kind === 'validation' && message.test(error.message)
      );
    }
  }
  for (const input of [report, JSON.stringify(report)]) {
    assert.ok(Math.abs(scenarios.horizonResultTotalReturn(input) - 0.00238996696794853) < 1e-12);
    assert.ok(
      Math.abs(scenarios.horizonResultAnnualizedReturn(input) - 0.028505070795279728) < 1e-12
    );
    assert.ok(
      Math.abs(scenarios.horizonResultFactorContribution(input, 'carry') - 0.0034203488888842706) <
        1e-12
    );
    assert.ok(
      Math.abs(
        scenarios.horizonResultFactorContribution(input, 'rates_curves') + 0.0010303819209357408
      ) < 1e-12
    );
  }
});

for (const [pnl, terminal, days, end, total, annual, limit] of [
  // 252 ACT/365F years exercise the same log1p inputs as cash A and B.
  // Horizon growth permits one step of evaluation error.
  ['20', '120', 91980, '2276-11-15', 0.2, 0.0007237600292289698, 1.1e-19],
  ['2', '102', 91980, '2276-11-15', 0.02, 7.858494198471287e-5, 1.4e-20],
  ['0.0000000000000001', '100.0000000000000001', 365, '2026-01-15', 1e-18, 1e-18, 0],
  ['-0.0000000000000001', '99.9999999999999999', 365, '2026-01-15', -1e-18, -1e-18, 0],
  ['-100', '0', 365, '2026-01-15', -1, -1, 0],
  ['-120', '-20', 365, '2026-01-15', -1.2, null, 0],
  ['0', '100', 0, '2025-01-15', 0, null, 0],
]) {
  test(`annualization of a ${pnl} USD move to ${terminal} USD over ${days} days`, () => {
    const usd = new core.Currency('USD');
    const opening = core.Money.fromDecimalStr('100', usd);
    const change = core.Money.fromDecimalStr(pnl, usd);
    try {
      const result = scenarios.normalizeHorizonReturn(opening, change, '2025-01-15', end);
      assert.equal(result.total_return, total);
      const value = result.annualized_return;
      if (annual === null) assert.equal(value, null);
      else {
        assert.equal(typeof value, 'number');
        assert.ok(Math.abs(value - annual) <= limit);
      }
    } finally {
      change.free();
      opening.free();
      usd.free();
    }
  });
}

test('horizon positive decimal balance and validation', () => {
  // The holding ratio rounds to -1 while USD 0.01 remains. SCENARIOS-015
  // rejects the 365-day equivalent because it would report a false wipeout.
  const usd = new core.Currency('USD');
  const opening = core.Money.fromDecimalStr('10000000000000000', usd);
  const loss = core.Money.fromDecimalStr('-9999999999999999.99', usd);
  try {
    const holding = scenarios.normalizeHorizonReturn(opening, loss, '2025-01-15', '2025-01-15');
    assert.equal(holding.total_return, -1);
    assert.equal(holding.annualized_return, null);
    assert.throws(
      () => scenarios.normalizeHorizonReturn(opening, loss, '2025-01-15', '2026-01-15'),
      (error) =>
        error.kind === 'computation' &&
        /annualized horizon return collapsed positive growth/.test(error.message)
    );
    // 1e-18 positive growth is distinguishable over 7,300 days.
    const long = scenarios.normalizeHorizonReturn(opening, loss, '2025-01-15', '2045-01-10');
    assert.equal(long.total_return, -1);
    assert.ok(Math.abs(long.annualized_return + 0.8741074588205833) < 1e-12);
  } finally {
    loss.free();
    opening.free();
    usd.free();
  }
});

function projectionInputs(knots, tenor) {
  const market = {
    schema_version: 1,
    fx: null,
    surfaces: [],
    prices: {},
    series: [],
    inflation_indices: [],
    dividends: [],
    credit_indices: [],
    fx_delta_vol_surfaces: [],
    vol_cubes: [],
    hierarchy: null,
    curves: [
      {
        type: 'forward',
        id: 'FWD',
        base: '2025-01-01',
        day_count: 'act_365f',
        index_tenor: tenor,
        knot_points: knots,
        interp_style: 'log_linear',
        extrapolation: 'extend',
      },
    ],
  };
  const model = {
    schema_version: 1,
    id: 'projection',
    periods: {
      calendar: 'gregorian',
      periods: [
        { id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: true },
        { id: '2025Q2', start: '2025-04-01', end: '2025-07-01', is_actual: false },
      ],
    },
    nodes: {
      rate: {
        node_id: 'rate',
        node_type: 'value',
        value_type: { type: 'scalar' },
        values: { '2025Q1': 100, '2025Q2': 200 },
      },
    },
  };
  return { market, model };
}

function project(knots, tenor, operations) {
  const { market, model } = projectionInputs(knots, tenor);
  return scenarios.applyScenario(
    { id: 'forecast', operations },
    market,
    '2025-01-01',
    model,
    undefined,
    undefined,
    { statements: { cutoff: 'full_snapshot', bindings: [] } }
  );
}

function rateBinding(compounding, day_count = 'act_365f', end = '2026-04-01') {
  return {
    kind: 'rate_binding',
    binding: {
      node_id: 'rate',
      source: { kind: 'projection', curve_id: 'FWD', index_id: 'FWD' },
      start: '2026-01-01',
      end,
      compounding,
      day_count,
    },
  };
}

// Independent 90-digit log-linear worksheet, Jan 1 to Apr 1 2026, ACT/360 quote.
for (const [quote, target] of [
  ['simple', 0.07591691412383794],
  ['continuous', 0.0752054794520548],
  [{ periodic: 1 }, 0.07810565668599985],
]) {
  test(`rate binding uses resolved dates and output day count with ${JSON.stringify(quote)}`, () => {
    const result = project(
      [
        [0, 1],
        [1, 0.9559974818331],
        [5, 0.7046880897187134],
      ],
      { count: 3, unit: 'months' },
      [rateBinding(quote, 'act_360')]
    );
    assert.deepEqual(result.report.warnings, []);
    const values = result.model.nodes.rate.values;
    assert.equal(values['2025Q1'], 100);
    assert.ok(Math.abs(values['2025Q2'] - target) < 1e-12);
    const { actions, result: evaluation } = result.report.statements;
    assert.equal(actions[0].effects[0].before, 200);
    assert.ok(Math.abs(actions[0].effects[0].after - target) < 1e-12);
    assert.ok(Math.abs(evaluation.cells.rate['2025Q2'].value - target) < 1e-12);
  });
}

// Flat zero curve. Over the full ACT/365F year the continuous quote moves by ±2⁻⁵².
for (const [bp, target] of [
  [2.220446049250313e-12, 2.220446049250313e-16],
  [-2.220446049250313e-12, -2.220446049250313e-16],
]) {
  test(`tiny projection shock of ${bp} bp`, () => {
    const result = project(
      [
        [0, 1],
        [1, 1],
        [2, 1],
      ],
      { count: 1, unit: 'years' },
      [
        { kind: 'curve_parallel_bp', curve_kind: 'forward', curve_id: 'FWD', bp },
        rateBinding('continuous', 'act_365f', '2027-01-01'),
      ]
    );
    assert.deepEqual(result.report.warnings, []);
    const values = result.model.nodes.rate.values;
    assert.equal(values['2025Q1'], 100);
    assert.ok(Math.abs(values['2025Q2'] - target) < 1e-30);
  });
}

test('projection without tenor needs resolved dates', () => {
  const { market, model } = projectionInputs(
    [
      [0, 1],
      [2, 1],
    ],
    null
  );
  const options = { statements: { cutoff: 'full_snapshot', bindings: [] } };
  const undated = {
    kind: 'rate_binding',
    binding: { node_id: 'rate', curve_id: 'FWD', tenor: '1Y', compounding: 'simple' },
  };
  assert.throws(
    () =>
      scenarios.applyScenario(
        { id: 'forecast', operations: [undated] },
        market,
        '2025-01-01',
        model,
        undefined,
        undefined,
        options
      ),
    (error) => error.kind === 'validation' && error.message.includes('unknown field')
  );
  assert.deepEqual(model.nodes.rate.values, { '2025Q1': 100, '2025Q2': 200 });
  for (const omitted of ['start', 'end']) {
    const invalid = rateBinding('simple');
    delete invalid.binding[omitted];
    assert.throws(
      () =>
        scenarios.applyScenario(
          { id: 'forecast', operations: [invalid] },
          market,
          '2025-01-01',
          model,
          undefined,
          undefined,
          options
        ),
      (error) =>
        error.kind === 'validation' && error.message.includes(`missing field \`${omitted}\``)
    );
    assert.deepEqual(model.nodes.rate.values, { '2025Q1': 100, '2025Q2': 200 });
  }
  // SCENARIOS-012. Equal unit factors have exactly zero log growth over the dated interval.
  const result = scenarios.applyScenario(
    { id: 'forecast', operations: [rateBinding('simple')] },
    market,
    '2025-01-01',
    model,
    undefined,
    undefined,
    options
  );
  assert.deepEqual(result.model.nodes.rate.values, { '2025Q1': 100, '2025Q2': 0 });
  assert.deepEqual(result.report.warnings, []);
  assert.equal(result.report.statements.actions[0].effects[0].before, 200);
  assert.equal(result.report.statements.result.cells.rate['2025Q2'].value, 0);
  assert.deepEqual(model.nodes.rate.values, { '2025Q1': 100, '2025Q2': 200 });
});

test('statement assignment and scaling retain exact decimal Money', () => {
  // SCENARIOS-012. The Decimal change is exactly USD 1,000 and would be lost in binary64.
  const market = {
    schema_version: 1,
    fx: null,
    surfaces: [],
    prices: {},
    series: [],
    inflation_indices: [],
    dividends: [],
    credit_indices: [],
    fx_delta_vol_surfaces: [],
    vol_cubes: [],
    hierarchy: null,
    curves: [],
  };
  const model = {
    schema_version: 1,
    id: 'sales',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
    },
    nodes: {
      sales: {
        node_id: 'sales',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'USD' },
        values: { '2025Q1': { amount: '100', currency: 'USD' } },
      },
    },
  };
  const spec = {
    id: 'tiny',
    operations: [
      {
        kind: 'stmt_forecast_assign',
        node_id: 'sales',
        value: { amount: '100000000000000000000', currency: 'USD' },
      },
      { kind: 'stmt_forecast_percent', node_id: 'sales', pct: 1e-15 },
    ],
  };
  assert.throws(
    () => scenarios.applyScenario(spec, market, '2025-01-01', model),
    (error) => error.kind === 'validation' && error.message.includes('explicit observation cutoff')
  );
  const result = scenarios.applyScenario(spec, market, '2025-01-01', model, undefined, undefined, {
    statements: { cutoff: 'full_snapshot', bindings: [] },
  });
  const expected = { amount: '100000000000000001000', currency: 'USD' };
  assert.deepEqual(result.model.nodes.sales.values['2025Q1'], expected);
  const { actions, result: evaluation } = result.report.statements;
  assert.deepEqual(actions[0].effects[0].before, { amount: '100', currency: 'USD' });
  assert.deepEqual(actions[1].effects[0].after, expected);
  assert.deepEqual(evaluation.cells.sales['2025Q1'].value, expected);
});

test('breakeven retains selected equity actions under an explicit trial ID', () => {
  const { instrument, market, as_of } = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant-py/tests/data/scenarios_wasm_parity.json', import.meta.url)
    )
  ).horizon;
  market.prices = {
    SPX: { equity_quote: { value: 100, currency: 'USD' } },
    RTY: { equity_quote: { value: 80, currency: 'USD' } },
  };
  const equity = scenarios.buildTemplateComponent('gfc_2008', 'gfc_2008_equity');
  const shift = {
    kind: 'curve_parallel_bp',
    curve_kind: 'discount',
    curve_id: 'USD-OIS',
    bp: 1000,
  };
  assert.throws(
    () => scenarios.horizonBreakeven(instrument, market, as_of, equity, shift, PARALLEL_HORIZON),
    /compose_scenarios with a distinct scenario ID/
  );
  const trial = scenarios.composeScenarios('deposit-gfc-rate-root', [equity]);
  const solved = scenarios.horizonBreakeven(
    instrument,
    market,
    as_of,
    trial,
    shift,
    PARALLEL_HORIZON
  );
  // The deposit is independent of the equity moves. Its same-day USD P&L is zero at 0 bp.
  assert.equal(solved.shift_bp, 0);
  assert.equal(Number(solved.result.attribution.total_pnl.amount), 0);
  assert.equal(solved.result.attribution.total_pnl.currency, 'USD');
  const report = solved.result.scenario_report;
  assert.equal(report.scenario_id, 'deposit-gfc-rate-root');
  assert.deepEqual(report.template_lineage[0].components, ['gfc_2008_equity']);
  assert.deepEqual(report.actions[2].curve.request, {
    kind: 'curve_parallel_bp',
    curve_kind: 'discount',
    curve_id: 'USD-OIS',
    bp: 0,
  });
});

test('horizon breakeven zeroes the horizon P&L on a rate rise', () => {
  const { instrument, market, as_of } = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant-py/tests/data/scenarios_wasm_parity.json', import.meta.url)
    )
  ).horizon;
  const hold = {
    id: 'hold_1m',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '1M',
        apply_shocks: true,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] },
      },
    ],
  };
  const shift = {
    kind: 'curve_parallel_bp',
    curve_kind: 'discount',
    curve_id: 'USD-OIS',
    bp: 1000,
  };
  const breakeven = scenarios.horizonBreakeven(
    instrument,
    market,
    as_of,
    hold,
    shift,
    PARALLEL_HORIZON
  );
  // The same hold with +25 bp still earns (deposit annualization above), so the root lies above 25 bp.
  assert.ok(breakeven.shift_bp > 25 && breakeven.shift_bp < 1000, `${breakeven.shift_bp}`);
  // The single repayment cancels from the PV equation. After 31 days, 150 remain.
  // Independent Decimal evaluation of the first monotone-convex interval:
  // u = 62/365, f0 = -2 ln(.98), f1 = 2 ln(.98/.96),
  // -ln D31 = (f0 u - (f1 - f0)(u - u^3)/4)/2. Then b = -3650000 ln D31 / 150.
  assert.ok(Math.abs(breakeven.shift_bp - 83.08647812064441) <= 1e-6);
  // Solver tolerance 1e-6 bp on a USD 1m deposit with well under USD 100 per bp.
  assert.ok(Math.abs(Number(breakeven.result.attribution.total_pnl.amount)) < 1e-3);
  assert.throws(() =>
    scenarios.horizonBreakeven(
      instrument,
      market,
      as_of,
      hold,
      { ...shift, bp: -1000 },
      PARALLEL_HORIZON
    )
  );
});
