/** Independent post-sweep allocations, workout recoveries and monthly pool probabilities. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { cashflows, models, portfolio, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function relative(actual, expected, tolerance) {
  assert.ok(Number.isFinite(actual));
  assert.ok(
    Math.abs(actual - expected) <= tolerance * Math.abs(expected),
    `${actual} vs ${expected}`
  );
}

const book = (variance, covariance, maxSweeps = 1000) => ({
  scheme: 'risk_budget',
  total_capital: '900',
  capital_decimal_places: 2,
  strategies: [
    { id: 'a', risk_budget: '0.125' },
    { id: 'b', risk_budget: '0.875' },
  ],
  covariance: {
    strategy_ids: ['a', 'b'],
    column_ids: ['a', 'b'],
    values: [
      [variance, covariance],
      [covariance, variance],
    ],
    horizon: 'annual',
    source: 'sample',
    cutoff: '2025-01-03',
    currency: 'USD',
    return_basis: 'simple_total_return',
  },
  risk_budget_controls: { tolerance: 1e-12, max_sweeps: maxSweeps },
});

// With correlation -1/4 the unique positive weights (1/3, 2/3) have
// variance 4/9 of either sleeve's and fractional risk shares (1/8, 7/8).
for (const [variance, covariance, volatility] of [
  [1, -0.25, 0.6666666666666666],
  [1e-300, -2.5e-301, 6.666666666666667e-151],
  [1e300, -2.5e299, 6.666666666666667e149],
]) {
  test(`allocateWeights solves unequal budgets after sweeps at variance ${variance}`, () => {
    const result = portfolio.allocateWeights(book(variance, covariance));
    const diag = result.diagnostics.risk_budget;
    assert.equal(diag.active_count, 2);
    assert.ok(diag.sweeps > 0 && diag.sweeps <= 1000);
    assert.ok(diag.max_relative_error >= 0 && diag.max_relative_error <= 1e-12);
    relative(diag.portfolio_volatility, volatility, 1e-12);
    assert.equal(result.allocations.length, 2);
    const [a, b] = result.allocations;
    assert.deepEqual([a.id, b.id], ['a', 'b']);
    assert.ok(Math.abs(a.weight - 0.3333333333333333) < 1e-12);
    assert.ok(Math.abs(b.weight - 0.6666666666666666) < 1e-12);
    relative(a.risk_contribution, 0.125, 1e-12);
    relative(b.risk_contribution, 0.875, 1e-12);
    assert.deepEqual([a.capital, b.capital], ['300', '600']);
  });
}

test('allocateWeights distinguishes an invalid matrix from exhausted sweeps', () => {
  assert.throws(
    () => portfolio.allocateWeights(book(1, 1)),
    (error) => error.kind === 'validation' && /strictly positive definite/.test(error.message)
  );
  assert.throws(
    () => portfolio.allocateWeights(book(1, -0.25, 1)),
    (error) => error.kind === 'computation' && /did not converge/.test(error.message)
  );
});

const { lgd } = models.credit;
const workout = (years, rate) =>
  lgd.WorkoutLgd.builder()
    .collateral({ id: 1, collateral_type: 'real_estate', book_value: 80, haircut: 0.3 })
    .workoutYears(years)
    .discountRate(rate)
    .costs(new lgd.WorkoutCosts(0.05, 0.03))
    .build();

// USD 56 proceeds less USD 8 costs, EAD 100. Offline 500-digit Decimal
// annual discounting of USD 48 using the exact binary64 rate and horizon.
for (const [years, rate, net, loss, recovery] of [
  [2, 0.05, 43.53741496598639, 0.564625850340136, 0.43537414965986393],
  [1e17, 1e-17, 17.658213176229232, 0.8234178682377077, 0.17658213176229232],
]) {
  test(`workout LGD discounts recoveries and costs for ${years} years`, () => {
    const result = workout(years, rate).evaluate(100);
    relative(result.net_recovery, net, 2e-15);
    assert.ok(Math.abs(result.lgd - loss) < 1e-15);
    assert.ok(Math.abs(result.recovery_rate - recovery) < 1e-15);
  });
}

test('workout discount admits the minimum subnormal and rejects lost growth or zero EAD', () => {
  // A 100% annual rate over 1,074 years gives the minimum subnormal DF.
  assert.equal(workout(1074, 1).evaluate(100).net_recovery, 2.37e-322);
  assert.throws(
    () => workout(1200, 1).evaluate(100),
    (error) =>
      error.kind === 'computation' && /discounted workout proceeds underflowed/.test(error.message)
  );
  assert.throws(
    () => workout(2, 0.05).evaluate(0),
    (error) => error.kind === 'validation' && /must be positive/.test(error.message)
  );
});

// Independent 500-digit Decimal survival powers of the exact binary64 inputs.
// The annual and monthly columns are each used as original inputs.
for (const [rate, monthly, annual] of [
  [0.06, 0.005143012831822946, 0.5240796851857467],
  [1.2e-19, 1.0000000000000001e-20, 1.44e-18],
  [1e-300, 8.333333333333334e-302, 1.2e-299],
  [0.9999999999999999, 0.9531779038476037, 1],
]) {
  test(`credit mortality preserves survival for rate ${rate}`, () => {
    relative(cashflows.annualToMonthly(rate), monthly, 8.88e-16);
    relative(cashflows.monthlyToAnnual(rate), annual, 8.88e-16);
  });
}

test('mortality distinguishes a positive subnormal rate from genuine underflow', () => {
  assert.equal(cashflows.annualToMonthly(3.5e-323), 5e-324);
  assert.equal(cashflows.monthlyToAnnual(5e-324), 6e-323);
  assert.throws(
    () => cashflows.annualToMonthly(5e-324),
    (error) =>
      error.kind === 'computation' &&
      /positive mortality cannot be resolved at the requested frequency/.test(error.message)
  );
  for (const convert of [cashflows.annualToMonthly, cashflows.monthlyToAnnual]) {
    assert.equal(convert(-0), 0);
    assert.equal(convert(1), 1);
    assert.throws(
      () => convert(NaN),
      (error) => error.kind === 'validation' && /must be a decimal/.test(error.message)
    );
  }
});

function pool(hazard, loading) {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  const spec = fixture.instrument.instrument.spec;
  const maturity = '2024-02-01';
  Object.assign(spec, {
    loss_recognition: 'at_liquidation',
    loss_allocation: 'par_preserving',
    frequency: { unit: 'months', count: 1 },
    first_payment_date: maturity,
    maturity,
    prepayment_spec: { curve: 'constant', cpr: 0.2 },
    default_spec: { curve: 'constant', cdr: 0 },
    recovery_spec: { curve: 'constant', rate: 0, lag_months: 0 },
    stochastic_prepay_spec: {
      model: 'factor_correlated',
      base_spec: { curve: 'constant', cpr: 0.2 },
      log_loading: loading,
    },
    stochastic_default_spec: {
      model: 'lognormal_intensity',
      base_hazard: hazard,
      log_loading: loading,
      mean_reversion: 0,
    },
  });
  Object.assign(spec.pool.assets[0], { maturity, rate: 0 });
  Object.assign(spec.tranches.tranches[0], { maturity, coupon: { fixed: { rate: '0' } } });
  // Splice exact u64 seed 16584765242662799853 (exceeds Number.MAX_SAFE_INTEGER) as JSON integer.
  const dealJson = JSON.stringify(fixture.instrument).replace(
    '"id":"CLO-EXAMPLE",',
    '"id":"CLO-EXAMPLE","stochastic_seed":16584765242662799853,'
  );
  return [valuations.instruments.StructuredCredit.fromJson(dealJson), fixture.market];
}

// Independent Random123 Philox4x32-10, FNV seed 16584765242662799853 for
// CLO-EXAMPLE on 2024-01-01, streams 0 and 1, cosine Box-Muller and mirrors.
// Offline 115-digit Decimal survival roots of shocked 20% CPR and exponential
// survival for the compensated Cox intensity over one month. Tolerances allow
// binary64 rounding of the normal draw, log intensity and rate conversions.
const shocks = [
  [-2.2321768135672984, 0.005630438227650324, 2.6941652248414838e-20],
  [2.2321768135672984, 0.07558200872444679, 2.8906942153751063e-21],
  [-0.07872973195410768, 0.01763758608414787, 9.1792909122166e-21],
  [0.07872973195410768, 0.019248318193823142, 8.484324012815729e-21],
];

for (const [hazard, loading, expected] of [
  [0.12, 0, Array(4).fill([0.018423470126248325, 0.009950166250831945])],
  [1.2e-19, 0, Array(4).fill([0.018423470126248325, 1.0000000000000001e-20])],
  [1.2e-19, 0.5, shocks.map(([, smm, mdr]) => [smm, mdr])],
]) {
  test(`monthly Cox and prepayment events at hazard ${hazard}, loading ${loading}`, () => {
    const [deal, market] = pool(hazard, loading);
    try {
      const result = deal.priceStochastic(market, '2024-01-01', 2, true, {
        paths: { mode: 'all', events: true },
      });
      assert.equal(result.capture.error, null);
      const paths = result.capture.paths;
      assert.equal(paths.num_paths_total, 4);
      assert.equal(paths.paths.length, 4);
      for (const [i, [smm, mdr]] of expected.entries()) {
        const path = paths.paths[i];
        assert.equal(path.path_id, i);
        for (const [kind, target] of [
          ['systematic_z', shocks[i][0]],
          ['smm', smm],
          ['mdr', mdr],
        ]) {
          const events = path.events.filter((event) => event.kind === kind);
          assert.equal(events.length, 1);
          relative(events[0].value, target, 1e-14);
          if (kind === 'mdr' && hazard === 1.2e-19 && loading === 0) {
            assert.ok(Math.abs(events[0].value - 1e-20) < 2e-36);
          }
        }
      }
    } finally {
      deal.free();
    }
  });
}

test('Cox default model rejects negative intensity', () => {
  assert.throws(
    () => pool(-0.01, 0.5),
    (error) => error.kind === 'validation' && /non.?negative/.test(error.message)
  );
});
