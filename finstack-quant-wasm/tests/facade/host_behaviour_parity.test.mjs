/**
 * Behaviour the WASM host shares with Python for fluent mutators and for the
 * portfolio members that compute or validate in Rust.
 *
 * The same cases are asserted in
 * `finstack-quant-py/tests/test_host_behaviour_parity.py`.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { cashflows, core, models, portfolio, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const throwsKind = (fn, kind, pattern) =>
  assert.throws(fn, (error) => {
    assert.equal(error.kind, kind, error.message);
    if (pattern) assert.match(error.message, pattern);
    return true;
  });

// Shared with test_host_behaviour_parity.py.
const MATRIX = {
  base_currency: 'USD',
  position_ids: ['A', 'B'],
  factor_ids: ['F1', 'F2', 'F3'],
  data: [
    [1.0, 2.0, 3.0],
    [4.0, 5.0, 6.0],
  ],
};

test('ScheduleBuilder setters update the builder in place and return it', () => {
  const builder = core.Schedule.builder(core.createDate(2025, 1, 15), core.createDate(2025, 7, 15));
  assert.equal(builder.frequency('1M'), builder);
  // Statement style (no chaining) applies the setting, as in Python.
  builder.grid('end_of_month');
  assert.equal(builder.stubRule('short_front').adjustWith('following', 'nyse'), builder);
  assert.equal(builder.paymentLagDays(2).fixingLagBusinessDays(1), builder);
  assert.equal(builder.grid('natural').frequency('3M').stubRule('short_back'), builder);
  assert.equal(builder.unadjusted().adjustWith('following', 'nyse'), builder);
  const spec = builder.toSpec();
  assert.deepEqual(spec.frequency, { count: 3, unit: 'months' });
  assert.equal(spec.stub, 'short_back');
  assert.equal(spec.grid, 'natural');
  assert.equal(spec.business_day_convention, 'following');
  assert.equal(spec.calendar_id, 'nyse');
  assert.equal(spec.payment_lag_days, 2);
  assert.equal(spec.fixing_lag_business_days, 1);
  assert.equal('cds_imm_mode' in spec, false);

  // A rejected setter leaves the builder unchanged and usable.
  throwsKind(() => builder.frequency('nope'), 'validation');
  throwsKind(() => builder.adjustWith('modified_following', 5), 'invalid_type');
  assert.deepEqual(builder.toSpec(), spec);
});

test('MarketContext inserts update the context in place and return it', () => {
  const market = new core.MarketContext();
  const curve = core.DiscountCurve.flat('USD-OIS', '2025-01-02', 0.04, 'act_365f');
  assert.equal(market.insert(curve), market);
  assert.equal(market.insertPrice('SPX', 5900.0).insertPrice('SPOT', 185.25, 'USD'), market);
  assert.equal(market.contains('USD-OIS'), true);
  assert.deepEqual(market.getPrice('SPX'), { unitless: 5900.0 });
  throwsKind(() => market.insertPrice(5, 1.0), 'invalid_type');
});

test('compoundingPeriodic validates positive integers and emits wire form', () => {
  assert.deepEqual(core.compoundingPeriodic(2), { periodic: 2 });
  assert.deepEqual(core.compoundingPeriodic(12), { periodic: 12 });
  throwsKind(() => core.compoundingPeriodic(0), 'validation');
  throwsKind(() => core.compoundingPeriodic(-1), 'invalid_type');
});

test('compounding admission and range errors match Python', () => {
  // Exact binary64 denominator 2^-54. Offline Decimal log quote.
  assert.equal(core.compoundingDfFromRate('simple', -3, 0.3333333333333333), 18014398509481984);
  const quote = core.compoundingConvertRate('simple', -3, 0.3333333333333333, 'continuous');
  assert.ok(Math.abs(quote - -112.28984325071114) < 5e-14);
  assert.deepEqual(core.compoundingPeriodic(4294967295), { periodic: 4294967295 });
  for (const invalid of [2.5, 4294967296, NaN, Infinity]) {
    throwsKind(() => core.compoundingPeriodic(invalid), 'invalid_type');
  }
  throwsKind(() => core.compoundingDfFromRate('simple', -3, 0.33333333333333337), 'validation');
  throwsKind(() => core.compoundingDfFromRate('continuous', 800, 1), 'computation');
  throwsKind(() => core.compoundingRateFromDf('simple', 1e150, 1), 'computation');
  throwsKind(() => core.compoundingConvertRate('semi_annual', -1.99, 100, 'simple'), 'computation');
});

test('compounding conversions match Python', () => {
  const close = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-14, `${actual}`);
  // Offline Decimal values for 5% over two years.
  close(core.compoundingDfFromRate('simple', 0.05, 2), 0.9090909090909091);
  close(core.compoundingDfFromRate(core.compoundingPeriodic(2), 0.05, 2), 0.905950644799755);
  close(core.compoundingRateFromDf('simple', 0.9090909090909091, 2), 0.05);
  close(core.compoundingConvertRate('semi_annual', 0.05, 2, core.compoundingPeriodic(1)), 0.050625);
  throwsKind(() => core.compoundingRateFromDf('simple', 0.9, 0), 'validation');
});

test('discount interval resolution and signed tails match Python', () => {
  // CORE-MARKET-01, offline Decimal with exact binary64 factors.
  const curve = new core.DiscountCurve({
    id: 'CLOSE',
    baseDate: '2025-01-01',
    knots: [0, 1, 1, 0.1, 2, 0.10000000000000002],
    interp: 'log_linear',
    extrapolation: 'error',
    dayCount: 'act_365f',
  });
  assert.ok(Math.abs(curve.forward(1, 2) - -1.3877787807814454e-16) < 5e-32);
  throwsKind(() => curve.df(-0.25), 'validation');
  throwsKind(() => curve.forward(1, 2.1), 'validation');
  throwsKind(() => curve.zeroRate(0, 'continuous'), 'validation');
  const extend = core.DiscountCurve.flat('EXTEND', '2025-01-01', 0.04, 'act_365f');
  assert.ok(Math.abs(extend.df(-1) - 1.0408107741923882) < 5e-16);
  curve.free();
  extend.free();
});

test('rateTable and overnight fixings match Python', () => {
  const column = (table, name) => table.columns.find((entry) => entry.name === name).data.values;
  const curve = core.DiscountCurve.fromZeroRates(
    'USD-OIS',
    '2025-01-02',
    [1, 0.04, 5, 0.05],
    'continuous',
    'act_365f',
    'log_linear',
    'extend'
  );
  const forwards = column(curve.rateTable([1, 5], 'continuous'), 'forward_rate');
  assert.ok(Math.abs(forwards[1] - 0.0525) < 1e-12);

  const market = new core.MarketContext();
  const fixings = [6, 7, 8, 9, 10].map((day, index) => [
    `2025-01-${String(day).padStart(2, '0')}`,
    [0.039, 0.0405, 0.042, 0.0435, 0.045][index],
  ]);
  market.insertSeries(new core.ScalarTimeSeries('FIXING:USD-SOFR', fixings, 'step', 'error'));
  const table = cashflows.floatingRateSpecOvernightFixings(
    {
      index_id: 'USD-SOFR',
      forward_curve_id: 'USD-SOFR',
      spread_bp: '0',
      gearing: '1',
      gearing_includes_spread: true,
      overnight_index_constraints: 'daily',
      reset_lag_days: 0,
      fixing_calendar_id: 'sofr',
      compounding: { compounded_in_arrears: { lookback_days: 0 } },
      overnight_basis: 'act_360',
    },
    '2025-01-06',
    '2025-01-13',
    market,
    '2025-01-14'
  );
  assert.deepEqual([...column(table, 'weight_days')], [1, 1, 1, 1, 3]);
  assert.deepEqual([...column(table, 'raw_rate')], [0.039, 0.0405, 0.042, 0.0435, 0.045]);
  assert.ok(Math.abs(column(table, 'raw_growth').at(-1) - 0.0008335839765070544) < 1e-15);
  assert.ok(Math.abs(column(table, 'accrued_return').at(-1) - 0.0008335839765070544) < 1e-15);
});

test('sensitivityMatrix accessors read the wire matrix and reject out-of-range indices', () => {
  assert.equal(models.factor.sensitivityMatrixDelta(MATRIX, 1, 2), 6.0);
  assert.equal(models.factor.sensitivityMatrixDelta(JSON.stringify(MATRIX), 0, 1), 2.0);
  assert.deepEqual([...models.factor.sensitivityMatrixPositionDeltas(MATRIX, 1)], [4.0, 5.0, 6.0]);
  assert.deepEqual([...models.factor.sensitivityMatrixFactorDeltas(MATRIX, 1)], [2.0, 5.0]);
  for (const invalid of [
    { ...MATRIX, position_ids: ['A', 'A'] },
    { ...MATRIX, position_ids: ['A', ' '] },
    { ...MATRIX, factor_ids: ['x', 'y', 'x'] },
    { ...MATRIX, factor_ids: ['x', 'y', ''] },
  ]) {
    throwsKind(
      () => models.factor.sensitivityMatrixDelta(invalid, 0, 0),
      'validation',
      /(?:blank|duplicate) (?:position|factor) id/
    );
  }
  // Row-major storage: (0, 3) would read (1, 0) without the Rust bounds check.
  throwsKind(
    () => models.factor.sensitivityMatrixDelta(MATRIX, 0, 3),
    'validation',
    /factor_idx 3 out of bounds for 3 factors/
  );
  throwsKind(
    () => models.factor.sensitivityMatrixDelta(MATRIX, 2, 0),
    'validation',
    /position_idx 2 out of bounds for 2 positions/
  );
  throwsKind(() => models.factor.sensitivityMatrixPositionDeltas(MATRIX, 2), 'validation');
  throwsKind(() => models.factor.sensitivityMatrixFactorDeltas(MATRIX, 3), 'validation');
  throwsKind(() => models.factor.sensitivityMatrixDelta(MATRIX, -1, 0), 'invalid_type');
  throwsKind(
    () => models.factor.sensitivityMatrixDelta({ ...MATRIX, data: [[1.0]] }, 0, 0),
    'validation'
  );
});

test('exposure constraint shorthands validate in Rust and return the wire object', () => {
  const limit = portfolio.constraintExposureLimit('rating', 'CCC', 0.1, 'ccc cap');
  const minimum = portfolio.constraintExposureMinimum('rating', 'CCC', 0.1, 'ccc cap');
  assert.equal(limit.metric_bound.op, 'le');
  assert.equal(limit.metric_bound.rhs, 0.1);
  assert.equal(limit.metric_bound.label, 'ccc cap');
  assert.deepEqual({ ...minimum.metric_bound, op: 'le' }, limit.metric_bound);

  throwsKind(() => portfolio.constraintExposureLimit('rating', 'CCC', 1.5), 'validation');
  throwsKind(() => portfolio.constraintExposureMinimum('rating', 'CCC', -0.5), 'validation');
});

test('optimization status and constraint diagnostics use Rust policies', () => {
  assert.equal(portfolio.optimizationStatusIsFeasible('optimal'), true);
  assert.equal(portfolio.optimizationStatusIsFeasible('infeasible'), false);
  assert.equal(portfolio.optimizationStatusIsFeasible('unbounded'), false);
  assert.equal(portfolio.optimizationStatusIsFeasible({ error: { message: 'solver' } }), false);
  throwsKind(() => portfolio.optimizationStatusIsFeasible('feasible'), 'validation');

  assert.equal(portfolio.constraintLabel({ budget: { rhs: 1 } }), 'budget');
  assert.equal(portfolio.constraintLabel({ max_turnover: { max_turnover: 0.2 } }), undefined);
  assert.equal(
    portfolio.constraintLabel({ max_turnover: { max_turnover: 0.2, label: 'cap' } }),
    'cap'
  );
});

test('portfolioMetricsRequireTotal fails with not_found for a metric that was not aggregated', () => {
  const metrics = {
    aggregated: {
      dv01: {
        metric_id: 'dv01',
        basis: { aggregation: 'native_money', shock: 'direct_rate' },
        currency: 'USD',
        total: 12.5,
        by_entity: {},
      },
    },
    by_position: {},
  };
  assert.equal(portfolio.portfolioMetricsRequireTotal(metrics, 'dv01'), 12.5);
  assert.equal(portfolio.portfolioMetricsGetTotal(metrics, 'cs01'), undefined);
  throwsKind(
    () => portfolio.portfolioMetricsRequireTotal(metrics, 'cs01'),
    'not_found',
    /metric 'cs01'/
  );
});

test('portfolio aggregation keeps factor quantities and records a withheld risk batch', () => {
  const instrument = valuations.instruments.Equity.example();
  const position = new portfolio.Position('holding', instrument.toJson(), 0.01);
  const book = portfolio.Portfolio.builder('book', 'EUR', '2025-01-15').position(position).build();
  const market = new core.MarketContext();
  const fx = new core.FxMatrix(null);
  try {
    market.insertPrice('AAPL-SPOT', 100, 'USD');
    fx.setQuotes([['USD', 'EUR', 0.92]]);
    market.insertFx(fx);
    const priced = portfolio.valuePortfolio(book, market, true, ['delta']);
    const row = priced.position_values.holding;
    assert.equal(row.fx_rate, 0.92);
    assert.deepEqual(row.metric_bases['delta::AAPL-SPOT'], {
      aggregation: 'factor_quantity',
      shock: 'none',
    });
    const totals = portfolio.aggregateMetrics(priced);
    assert.equal(portfolio.portfolioMetricsRequireTotal(totals, 'delta::AAPL-SPOT'), 1);
    assert.equal(totals.aggregated['delta::AAPL-SPOT'].currency, null);
    assert.equal(totals.subtotals, undefined);

    market.insertPrice('AAPL-FWD_T', 1, 'USD');
    const menu = ['delta', 'equity_forward_price'];
    throwsKind(
      () => portfolio.valuePortfolio(book, market, true, menu),
      'validation',
      /delivery_date/
    );
    const degraded = portfolio.valuePortfolio(book, market, false, menu);
    assert.deepEqual(degraded.total_base_currency, priced.total_base_currency);
    assert.deepEqual(degraded.degraded_positions, ['holding']);
    const failed = degraded.position_values.holding.valuation_result;
    assert.equal(failed.measures.delta, undefined);
    const incomplete = portfolio.aggregateMetrics(degraded);
    assert.deepEqual(incomplete.by_position.holding.metric_failure, failed.metric_failure);
    for (const key of menu) {
      throwsKind(
        () => portfolio.portfolioMetricsRequireTotal(incomplete, key),
        'validation',
        /unavailable/
      );
    }
    assert.equal(failed.metric_failure.cause, 'validation');
    assert.equal(failed.metric_failure.metric_id, 'equity_forward_price');
    assert.deepEqual(failed.metric_failure.withheld_metrics, ['delta']);
  } finally {
    for (const handle of [fx, market, book, position, instrument]) handle.free();
  }
});

test('partial and ambiguous groups cannot supply key-only totals', () => {
  const group = (shock, total) => ({
    metric_id: 'dv01',
    basis: { aggregation: 'native_money', shock },
    currency: 'USD',
    total,
    by_entity: { desk: total },
  });
  const curve = group('callable_oas', 346.027595);
  const workout = group('workout_yield', -432.662567);
  for (const [groups, reason] of [
    [[curve, workout], /ambiguous/],
    [[{ ...curve, missing_positions: ['P2'] }], /incomplete/],
  ]) {
    const metrics = { aggregated: {}, by_position: {}, subtotals: { dv01: groups } };
    assert.equal(portfolio.portfolioMetricsGetTotal(metrics, 'dv01'), undefined);
    assert.equal(portfolio.portfolioMetricsGetMetric(metrics, 'dv01'), undefined);
    throwsKind(() => portfolio.portfolioMetricsRequireTotal(metrics, 'dv01'), 'validation', reason);
  }
});
