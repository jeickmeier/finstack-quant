// Independent forecast and DCF controls through the public WASM facade.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { facade, Q1, Q2 } from './statements_parity_support.mjs';

const { statements, statements_analytics: sa } = facade;
const Q3 = '2025Q3';
const Q4 = '2025Q4';

function forecast(base, spec) {
  const builder = new statements.ModelBuilder('test');
  const evaluator = new statements.Evaluator();
  try {
    builder.periods(spec.method === 'log_normal' ? '2025Q1..Q3' : '2025Q1..Q4', Q1);
    builder.valueScalar('price', { [Q1]: base });
    builder.forecast('price', spec);
    return evaluator.evaluate(builder.build()).cells.price;
  } finally {
    builder.free();
    evaluator.free();
  }
}

test('geometric fades retain extreme signed endpoint levels', () => {
  // Independent signed cube roots in Statements finance_forecast_regressions.rs.
  for (const [base, target, q2, q3] of [
    [1e-200, 1e200, 2.154434690031884e-67, 4.641588833612779e66],
    [1e200, 1e-200, 4.641588833612779e66, 2.154434690031884e-67],
    [-1e200, -1e-200, -4.641588833612779e66, -2.154434690031884e-67],
  ]) {
    const path = forecast(base, {
      method: 'fade_to_target',
      params: { target, shape: 'geometric' },
    });
    assert.equal(path[Q1].value, base);
    for (const [period, expected] of [
      [Q2, q2],
      [Q3, q3],
    ]) {
      assert.ok(Math.abs(path[period].value - expected) < 1e-10 * Math.abs(expected), period);
    }
    assert.equal(path[Q4].value, target);
  }
});

test('exponential fades halve the gap to the target every quarter', () => {
  const path = forecast(-60, {
    method: 'fade_to_target',
    params: { target: 100, shape: 'exponential', half_life: 1 },
  });
  for (const [period, expected] of [
    [Q2, 20],
    [Q3, 60],
    [Q4, 80],
  ]) {
    assert.ok(Math.abs(path[period].value - expected) < 1e-12, period);
  }
});

test('lognormal forecasts reproduce the independent seeded path and zero dispersion control', () => {
  // Independent c1/v1 PCG64 Box-Muller levels, Statements money_integration_tests.rs.
  const spec = { method: 'log_normal', params: { mean: 11.5, std_dev: 0.15, seed: '42' } };
  const first = forecast(100000, spec);
  const replay = forecast(100000, spec);
  for (const [period, expected] of [
    [Q2, 10169306148.191387],
    [Q3, 1080855626631144.8],
  ]) {
    assert.ok(Math.abs(first[period].value - expected) < 1e-13 * expected, period);
    assert.equal(replay[period].value, first[period].value);
  }
  // Zero dispersion and log(2) drift double the unit starting level.
  const deterministic = forecast(1, {
    method: 'log_normal',
    params: { mean: 0.6931471805599453, std_dev: 0, seed: '42' },
  });
  assert.equal(deterministic[Q2].value, 2);
  assert.equal(deterministic[Q3].value, 4);
});

test('forecast domain and range errors identify invalid inputs or failing period', () => {
  const invalid = (base, method, params, message) => {
    assert.throws(() => forecast(base, { method, params }), {
      name: 'FinstackError',
      kind: 'validation',
      message,
    });
  };
  for (const base of [-100, 0]) {
    invalid(
      base,
      'fade_to_target',
      { target: 50, shape: 'geometric' },
      /non-zero and share the same sign/
    );
    invalid(
      base,
      'log_normal',
      { mean: 11.5, std_dev: 0.15, seed: '42' },
      /strictly positive base value/
    );
  }
  invalid(
    50,
    'fade_to_target',
    { target: 0, shape: 'geometric' },
    /geometric shape needs non-zero levels/
  );
  invalid(
    -60,
    'fade_to_target',
    { target: 100, shape: 'exponential' },
    /exponential shape needs a 'half_life'/
  );
  for (const mean of [-1000, 1000]) {
    invalid(
      1,
      'log_normal',
      { mean, std_dev: 0, seed: '42' },
      /not finite and strictly positive at period .*year: 2025, index: 2/
    );
  }
});

test('corporate DCF preserves per-period discounting for tiny annual WACC', () => {
  const builder = new statements.ModelBuilder('dcf');
  try {
    builder.periods('2025..2026');
    builder.sourceSnapshot('qualified-dcf-forecast');
    builder.withMeta('currency', 'USD');
    builder.valueMoney('ufcf', {
      2025: { amount: '100', currency: 'USD' },
      2026: { amount: '110', currency: 'USD' },
    });
    const result = sa.evaluateDcf(builder.build(), {
      cut: { as_of: '2025-01-01', observed_through: '2025-01-01', currency: 'USD' },
      inputs: {
        wacc: 1e-16,
        terminal_value: { type: 'exit_multiple', multiple: 8, terminal_metric: 999 },
      },
      projection: { terminal_date: '2026-12-31' },
      options: { equity_bridge: { total_debt: 25, cash: 0 } },
    });
    // Offline 120-digit Decimal, exact binary64 WACC. Discount each receipt
    // and the 7992 exit value by (1+wacc)^(-days/365.25), with 364 and 729 days.
    assert.equal(result.wacc, 1e-16);
    assert.deepEqual(result.periods, [
      {
        period_id: '2025',
        date: '2025-12-31',
        free_cash_flow: 100,
        discount_years: 0.9965776865160849,
        discount_factor: 0.9999999999999999,
        present_value: 99.99999999999999,
      },
      {
        period_id: '2026',
        date: '2026-12-31',
        free_cash_flow: 110,
        discount_years: 1.995893223819302,
        discount_factor: 0.9999999999999998,
        present_value: 109.99999999999997,
      },
    ]);
    assert.equal(result.terminal_discount_years, 1.995893223819302);
    // One binary64 step on the summed explicit PV and the rounded money fields.
    assert.ok(Math.abs(Number(result.pv_explicit.amount) - 209.99999999999997) < 3e-14);
    assert.ok(Math.abs(Number(result.terminal_value_pv.amount) - 7991.999999999998) < 1e-12);
    assert.ok(Math.abs(Number(result.enterprise_value.amount) - 8201.999999999998) < 2e-12);
    assert.ok(Math.abs(Number(result.equity_value.amount) - 8176.999999999998) < 1e-12);
  } finally {
    builder.free();
  }
});

function equityDcf(wacc, terminal) {
  return {
    schema: 'finstack_quant.instrument/1',
    instrument: {
      type: 'discounted_cash_flow',
      spec: {
        id: 'TEST-DCF-GORDON',
        currency: 'USD',
        flows: [
          ['2025-04-01', { amount: '15', currency: 'USD' }],
          ['2026-01-01', { amount: '85', currency: 'USD' }],
        ],
        wacc,
        terminal_value: { type: 'gordon_growth', stable_growth_rate: 0.02 },
        valuation_date: '2025-01-01',
        forecast_timing: { kind: 'midpoints', period_starts: ['2025-01-01', '2025-04-01'] },
        terminal_date: terminal,
        normalized_annual_fcff: { amount: '120', currency: 'USD' },
        equity_bridge: {},
        attributes: {},
      },
    },
  };
}

test('equity DCF discounts at asymmetric midpoints and a separate terminal date', () => {
  // Equity DCF tests.rs midpoint worksheet, independently evaluated at 120
  // decimal digits. Receipts at days 45 and 227.5, Gordon value at day 365.
  const market = new facade.core.MarketContext();
  const { priceInstrument } = facade.valuations.instruments;
  try {
    for (const [wacc, equity, terminal] of [
      [0.08, 1984.8683910690415, 1888.9883924374133],
      [0.0801, 1981.5459940594137, 1885.670837269767],
      [0.0799, 1988.2018981881306, 1892.3170569947492],
    ]) {
      const result = priceInstrument(
        equityDcf(wacc, '2026-01-01'),
        market.toJson(),
        '2025-01-01',
        'default',
        ['enterprise_value', 'terminal_value_pv', 'equity_value']
      );
      assert.equal(result.value.currency, 'USD');
      assert.ok(Math.abs(Number(result.value.amount) - equity) < 1e-9);
      assert.ok(Math.abs(result.measures.enterprise_value - equity) < 1e-9);
      assert.ok(Math.abs(result.measures.equity_value - equity) < 1e-9);
      assert.ok(Math.abs(result.measures.terminal_value_pv - terminal) < 1e-9);
    }
    assert.throws(
      () => priceInstrument(equityDcf(0.08, '2025-12-31'), market.toJson(), '2025-01-01'),
      {
        name: 'FinstackError',
        kind: 'validation',
        message: /DCF terminal date must be after valuation and at or after the final forecast/,
      }
    );
  } finally {
    market.free();
  }
});
