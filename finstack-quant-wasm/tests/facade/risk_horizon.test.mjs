// Independent ACT/365F controls.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('deposit annualization on binary discount knots', () => {
  // Take only the inputs from the original parity case.
  const { instrument, market, as_of, scenario } = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant-py/tests/data/scenarios_wasm_parity.json', import.meta.url)
    )
  ).horizon;
  const report = scenarios.computeHorizonReturn(instrument, market, as_of, scenario);
  assert.equal(report.horizon_days, 31);
  assert.ok(Math.abs(Number(report.initial_value.amount) - 999876.5946955216) < 1e-8);
  assert.ok(Math.abs(Number(report.terminal_value.amount) - 1002266.2667288688) < 1e-8);
  assert.ok(Math.abs(Number(report.attribution.total_pnl.amount) - 2389.6720333471567) < 1e-8);
  assert.ok(Math.abs(report.summary.total_return - 0.00238996696794853) < 1e-12);
  assert.ok(Math.abs(report.summary.annualized_return - 0.028505070795279728) < 1e-12);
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

function holding(initial, pnl, terminal, days, end) {
  // The schema supplies the empty factor buckets for a bare result.
  const data = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/scenarios/schemas/scenarios/1/horizon_result.schema.json',
        import.meta.url
      )
    )
  ).examples[0];
  data.initial_value.amount = initial;
  data.terminal_value.amount = terminal;
  data.horizon_days = days;
  data.attribution.meta.t0 = '2025-01-15';
  data.attribution.meta.t1 = end;
  for (const field of ['total_pnl', 'carry', 'mark_to_market_pnl'])
    data.attribution[field].amount = pnl;
  return data;
}

for (const [pnl, terminal, days, end, total, annual, limit] of [
  // 252 ACT/365F years exercise the same log1p inputs as cash A and B.
  // Horizon growth permits one step of evaluation error.
  ['20', '120', 91980, '2276-11-15', 0.2, 0.0007237600292289698, 1.1e-19],
  ['2', '102', 91980, '2276-11-15', 0.02, 7.858494198471287e-5, 1.4e-20],
  ['0.0000000000000001', '100.0000000000000001', 365, '2026-01-15', 1e-18, 1e-18, 0],
  ['-0.0000000000000001', '99.9999999999999999', 365, '2026-01-15', -1e-18, -1e-18, 0],
  ['-100', '0', 365, '2026-01-15', -1, -1, 0],
  ['-120', '-20', 365, '2026-01-15', -1.2, undefined, 0],
  ['0', '100', 0, '2025-01-15', 0, undefined, 0],
]) {
  test(`annualization of a ${pnl} USD move over ${days} days`, () => {
    const data = holding('100', pnl, terminal, days, end);
    for (const input of [data, JSON.stringify(data)]) {
      assert.equal(scenarios.horizonResultTotalReturn(input), total);
      const value = scenarios.horizonResultAnnualizedReturn(input);
      if (annual === undefined) assert.equal(value, undefined);
      else assert.ok(Math.abs(value - annual) <= limit);
    }
  });
}

test('horizon positive decimal balance and validation', () => {
  // A one-cent balance remains after a near-total loss.
  const short = holding('10000000000000000', '-9999999999999999.99', '0.01', 365, '2026-01-15');
  const long = holding('10000000000000000', '-9999999999999999.99', '0.01', 7300, '2045-01-10');
  assert.equal(scenarios.horizonResultTotalReturn(short), -1);
  assert.equal(scenarios.horizonResultAnnualizedReturn(short), undefined);
  assert.equal(scenarios.horizonResultTotalReturn(long), -1);
  assert.ok(Math.abs(scenarios.horizonResultAnnualizedReturn(long) + 0.8741074588205833) < 1e-12);
  assert.throws(
    () =>
      scenarios.horizonResultAnnualizedReturn(holding('invalid', '0', '100', 365, '2026-01-15')),
    (error) => error.kind === 'validation'
  );
});

function project(knots, tenor, operations) {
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
  return scenarios.applyScenario({ id: 'forecast', operations }, market, '2025-01-01', model);
}

function rateBinding(compounding, day_count = null) {
  return {
    kind: 'rate_binding',
    binding: { node_id: 'rate', curve_id: 'FWD', tenor: '1Y', compounding, day_count },
  };
}

// Independent 90-digit log-linear worksheet, Jan 1 to Apr 1 2026, ACT/360 quote.
for (const [quote, target] of [
  ['simple', 0.07591691412383794],
  ['continuous', 0.0752054794520548],
  [{ periodic: 1 }, 0.07810565668599985],
]) {
  test(`rate binding uses index tenor and output day count with ${JSON.stringify(quote)}`, () => {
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
        rateBinding('continuous'),
      ]
    );
    assert.deepEqual(result.report.warnings, []);
    const values = result.model.nodes.rate.values;
    assert.equal(values['2025Q1'], 100);
    assert.ok(Math.abs(values['2025Q2'] - target) < 1e-30);
  });
}

test('missing index tenor leaves the forecast unchanged', () => {
  const result = project(
    [
      [0, 1],
      [2, 1],
    ],
    null,
    [rateBinding('simple')]
  );
  assert.deepEqual(result.model.nodes.rate.values, { '2025Q1': 100, '2025Q2': 200 });
  assert.equal(result.report.warnings.length, 1);
  const [warning] = result.report.warnings;
  assert.equal(warning.kind, 'rate_binding_failed');
  assert.match(warning.reason, /requires index_tenor metadata/);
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
      { kind: 'time_roll_forward', period: '1M', apply_shocks: true, roll_mode: 'calendar_days' },
    ],
  };
  const shift = {
    kind: 'curve_parallel_bp',
    curve_kind: 'discount',
    curve_id: 'USD-OIS',
    bp: 1000,
  };
  const breakeven = scenarios.horizonBreakeven(instrument, market, as_of, hold, shift);
  // The same hold with +25 bp still earns (deposit annualization above), so the root lies above 25 bp.
  assert.ok(breakeven.shift_bp > 25 && breakeven.shift_bp < 1000, `${breakeven.shift_bp}`);
  // Solver tolerance 1e-6 bp on a USD 1m deposit with well under USD 100 per bp.
  assert.ok(Math.abs(Number(breakeven.result.attribution.total_pnl.amount)) < 1e-3);
  assert.throws(() =>
    scenarios.horizonBreakeven(instrument, market, as_of, hold, { ...shift, bp: -1000 })
  );
});
