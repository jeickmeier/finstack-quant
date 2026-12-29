// Deterministic growth and elementary math through the public Statements DSL.
import assert from 'node:assert/strict';
import { test } from 'node:test';

import { facade, Q1 } from './statements_parity_support.mjs';

const { statements } = facade;

function model(formula) {
  const builder = new statements.ModelBuilder('rates');
  try {
    builder.periods('2025Q1..2025Q1');
    builder.valueScalar('seed', { [Q1]: 10 });
    builder.valueScalar('tiny', { [Q1]: 5e-324 });
    builder.valueMoney('usd', { [Q1]: { amount: '100', currency: 'USD' } });
    builder.compute('gone', 'lag(seed, 1)');
    builder.compute('result', formula);
    return builder.build();
  } finally {
    builder.free();
  }
}

function evaluate(spec) {
  const evaluator = new statements.Evaluator();
  try {
    return evaluator.evaluate(spec).cells;
  } finally {
    evaluator.free();
  }
}

test('Statements annualization and elementary operations return independently pinned words', () => {
  // Statements tests/functions/nan_handling_tests.rs uses 120-digit powers of
  // exact binary64 inputs. Core tests/data/elementary.rs supplies exact controls.
  for (const [formula, expected] of [
    ['annualize_rate(0.00000000000000001, 252, 1)', 2.5200000000000035e-15],
    ['annualize_rate(0 - 0.00000000000000001, 252, 1)', -2.519999999999997e-15],
    ['annualize_rate(0.02, 2.5, 1)', 0.05075249378719059],
    ['annualize_rate(0 - 0.0001, 2.5, 1)', -0.00024998125031250394],
    ['annualize_rate(0.02, 4, 1)', 0.08243216],
    ['annualize_rate(0.02, 4, 0)', 0.08],
    ['annualize_rate(0 - 1, 4, 1)', -1],
    ['annualize_rate(0 - 1.5, 4, 0)', -6],
    // sqrt(1 - u) - 1 lies strictly below -u/2 for u = 2^-1074.
    ['annualize_rate(0 - tiny, 0.5, 1)', -5e-324],
    ['annualize(seed, 4)', 40],
    ['ln(2)', 0.6931471805599453],
    ['log10(seed)', 1],
    ['exp(0.6931471805599453)', 2],
    ['pow(2, 0.5)', 1.4142135623730951],
    ['pow(2, 0 - 1074)', 5e-324],
  ]) {
    assert.deepEqual(
      evaluate(model(formula)).result[Q1],
      {
        status: 'value',
        source: 'formula',
        value: expected,
      },
      formula
    );
  }
});

test('Statements unavailable operands precede domain validation', () => {
  for (const formula of [
    'annualize_rate(gone, 0, 2)',
    'annualize_rate(seed, gone, 1)',
    'annualize_rate(seed, 4, gone)',
    'ln(gone)',
    'pow(gone, 2)',
  ]) {
    assert.deepEqual(
      evaluate(model(formula)).result[Q1],
      {
        status: 'unavailable',
        reason: 'missing_input',
        source: 'formula',
      },
      formula
    );
  }
});

test('Statements numeric errors identify the formula node, period and cause', () => {
  for (const [formula, cause] of [
    ['annualize_rate(0 - 1.5, 4, 1)', 'below -100%'],
    ['annualize_rate(seed, 0, 2)', 'periods_per_year must be positive and finite'],
    ['annualize_rate(seed, 0 - 4, 0)', 'periods_per_year must be positive and finite'],
    ['annualize_rate(seed, 4, 2)', 'method must be 0 (simple) or 1 (compound)'],
    ['annualize_rate(1, 1024, 1)', 'annualized return calculation is not representable'],
    [
      'annualize_rate(tiny, 0.5, 1)',
      'annualized return lost its positive-growth or nonzero identity',
    ],
    ['ln(0 - 5)', 'ln() is undefined'],
    ['log10(0)', 'log10() is undefined'],
    ['exp(1000)', 'exp() is undefined or overflows'],
    ['pow(0 - 8, 0.5)', 'pow() is undefined or overflows'],
  ]) {
    const spec = model(formula);
    assert.throws(
      () => evaluate(spec),
      (error) => {
        assert.equal(error.name, 'FinstackError');
        assert.equal(error.kind, 'validation');
        assert.match(error.message, /Evaluation error: \[node result\].*in period 2025Q1/);
        assert.ok(error.message.includes(cause), error.message);
        return true;
      },
      formula
    );
  }
});

test('Statements rejects money units for every annualize_rate operand', () => {
  for (const args of ['usd, 4, 1', 'seed, usd, 1', 'seed, 4, usd']) {
    assert.throws(() => model(`annualize_rate(${args})`), {
      name: 'FinstackError',
      kind: 'validation',
      message: /node 'result'.*Dimensional mismatch in annualize_rate: operands must be scalar/,
    });
  }
});

test('Statements growth_rate handles an extreme two-year ratio and terminal loss', () => {
  // Statements finance_temporal_regressions.rs, extreme endpoint ratio and terminal loss.
  const builder = new statements.ModelBuilder('levels');
  try {
    builder.periods('2023..2025');
    builder.valueScalar('levels', { 2023: 1e-200, 2025: 1e200 });
    builder.valueScalar('terminal', { 2023: 100, 2024: 121, 2025: 0 });
    builder.compute('growth', 'growth_rate(levels, 2)');
    builder.compute('loss', 'growth_rate(terminal, 2)');
    const cells = evaluate(builder.build());
    assert.ok(Math.abs(cells.growth['2025'].value - 1e200) < 1e188);
    assert.equal(cells.loss['2025'].value, -1);
  } finally {
    builder.free();
  }
});

test('IFRS 9 and CECL apply the annual effective rate at mid-year', () => {
  // Statements Analytics analysis_ecl.rs, 120-digit Decimal one-year BBB
  // control with a 5% effective annual discount rate and mid-year loss.
  const sa = facade.statements_analytics;
  const loan = {
    id: 'one-year',
    currency: 'USD',
    ead: 1000000,
    lgd: 0.45,
    eir: 0.05,
    remaining_maturity_years: 1,
  };
  const schedule = [
    [0, 0],
    [1, 0.02],
    [2, 0.04],
    [5, 0.1],
  ];
  const config = { bucket_width_years: 1, lgd_type: 'point_in_time' };
  const ifrs = sa.computeEcl(loan, schedule, 'stage1', config);
  assert.equal(ifrs.scenario_breakdown.length, 1);
  const { measurement } = ifrs.scenario_breakdown[0];
  assert.equal(measurement.status, 'measured');
  assert.equal(measurement.result.buckets.length, 1);
  const [bucket] = measurement.result.buckets;
  assert.deepEqual([bucket.t_start, bucket.t_end], [0, 1]);
  assert.ok(Math.abs(bucket.discount_factor - 0.9759000729485332) < 3e-16);
  assert.ok(Math.abs(bucket.ecl - 8783.100656536799) < 1e-10);
  assert.ok(Math.abs(ifrs.ecl - 8783.100656536799) < 1e-10);
  const base = { id: 'base', weight: '1.0', pd_schedule: schedule };
  for (const [discount, expected] of [
    [true, 8783.100656536799],
    [false, 9000],
  ]) {
    const result = sa.computeCecl(loan, [base], {
      bucket_width_years: 1,
      forecast_horizon_years: 2,
      reversion_method: 'immediate',
      historical_annual_pd: 0.02,
      impaired_dpd_threshold: 90,
      impaired_qualitative_triggers_enabled: true,
      impaired_time_to_recovery_years: 1,
      discount_expected_losses: discount,
      methodology: 'pd_lgd_ead',
    });
    assert.equal(result.horizon, 1);
    assert.ok(Math.abs(result.ecl - expected) < 1e-10);
  }
  const invalid = { ...loan, eir: -0.01 };
  for (const call of [
    () => sa.computeEcl(invalid, schedule, 'stage1', config),
    () => sa.computeCecl(invalid, [base]),
  ]) {
    assert.throws(call, {
      name: 'FinstackError',
      kind: 'validation',
      message: /Exposure 'one-year': EIR must be finite and non-negative/,
    });
  }
});
