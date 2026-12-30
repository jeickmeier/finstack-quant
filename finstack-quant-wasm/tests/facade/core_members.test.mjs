/**
 * Core handle members and JSON round-trips bound in S20: Rate/Bps,
 * DayCount (`fromName`, `parse`, `nl365`), Tenor, ForwardCurve, VolCube,
 * FxDeltaVolSurface, FxRateResult and the realized-variance estimators.
 *
 * Every value is computed by the Rust crates. The numeric fixtures are shared
 * with `finstack-quant-py/tests/test_core_members_parity.py`.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

// Shared with test_core_members_parity.py.
const PRICES = [100.0, 101.0, 99.5, 100.2, 102.0];
const OHLC = {
  open: [100.0, 101.0, 99.5, 100.2],
  high: [101.5, 102.0, 100.8, 101.0],
  low: [99.0, 99.2, 98.9, 99.6],
  close: [101.0, 99.5, 100.2, 100.6],
};

test('realized variance requires explicit controls and complete OHLC fields', () => {
  const checkVariance = (actual, expected) =>
    assert.ok(Math.abs(actual - expected) <= 1e-13 * expected);
  assert.equal(core.realizedVariance([100], 252), null);
  assert.equal(core.realizedVariance([100, 100], 252), 0);
  assert.throws(() => core.logReturns([0]), /positive/);
  checkVariance(core.realizedVariance(PRICES, 252), 0.04341008921510013);
  checkVariance(core.realizedVariance(PRICES, 52), 0.008957637457084153);
  const { open, high, low, close } = OHLC;
  checkVariance(
    core.realizedVarianceOhlc({
      open: new Float64Array(open.slice(1)),
      high: high.slice(1),
      low: low.slice(1),
      close: close.slice(1),
      method: 'yang_zhang',
      annualizationFactor: 252,
      previousClose: close[0],
    }),
    0.04489594471070698
  );
  const params = { ...OHLC, method: 'parkinson', annualizationFactor: 252, previousClose: null };
  checkVariance(core.realizedVarianceOhlc(params), 0.04439216444474536);
  for (const key of Object.keys(params)) {
    const missing = { ...params };
    delete missing[key];
    assert.throws(() => core.realizedVarianceOhlc(missing), TypeError);
  }
  assert.throws(() => core.realizedVarianceOhlc({ ...params, frequency: 'daily' }), TypeError);
  assert.throws(() => core.realizedVarianceOhlc({ ...params, method: null }), TypeError);
  assert.throws(
    () => core.realizedVarianceOhlc({ ...params, previousClose: undefined }),
    TypeError
  );
  for (const annualizationFactor of [null, undefined, true, '252']) {
    assert.throws(() => core.realizedVariance(PRICES, annualizationFactor), TypeError);
    assert.throws(() => core.realizedVarianceOhlc({ ...params, annualizationFactor }), TypeError);
  }
  assert.throws(() => core.realizedVariance([1, 1.0001], Number.MIN_VALUE), {
    kind: 'computation',
  });
});

test('Ledoit-Wolf preserves column order and distinguishes range from admission failures', () => {
  // Exact rational reference shared with test_core_binding_input_boundaries.py.
  const panel = new Float64Array([1, 10, 2, 20, 4, 30, 8, 40]);
  const [covariance, intensity] = core.ledoitWolfShrinkage(panel, 4, 2);
  const expected = [26.57945691394153, 19.285490524760633, 19.285490524760633, 105.60804308605847];
  assert.equal(covariance.length, 4);
  for (const [index, value] of expected.entries()) {
    assert.ok(Math.abs(covariance[index] - value) < 1e-13);
  }
  assert.ok(Math.abs(intensity - 0.3292003295735432) < 1e-15);
  assert.throws(() => core.ledoitWolfShrinkage([1e308, -1e308], 2, 1), { kind: 'computation' });
  assert.throws(() => core.ledoitWolfShrinkage([1, NaN], 2, 1), { kind: 'validation' });
});

test('a failed condition leaves a replayable market and original discount clock', () => {
  const market = new core.MarketContext();
  const curve = core.DiscountCurve.flat('USD-OIS', '2025-01-02', 0.04, 'act_365f');
  market.insert(curve);
  const original = market.toJson();
  assert.throws(() => market.condition('2025-01-01'), /on or after source base date/);
  assert.equal(market.toJson(), original);
  const loaded = core.MarketContext.fromJson(market.toJson());
  const horizon = loaded.condition('2025-07-02');
  const restored = core.MarketContext.fromJson(horizon.toJson());
  const conditioned = restored.getDiscount('USD-OIS');
  try {
    // One ACT/365F year at 4% continuously compounded from the new anchor.
    assert.ok(Math.abs(conditioned.df(1.0) - 0.9607894391523232) < 1e-14);
  } finally {
    for (const item of [conditioned, restored, horizon, loaded, curve, market]) item.free();
  }
});

test('Rate and Bps: parse, getters, conversions and JSON', () => {
  const rate = core.Rate.parse('12.5bp');
  assert.equal(rate.asDecimal, 0.00125);
  assert.equal(core.Rate.parse('17.5bp').asBp, 17.5);
  assert.equal(new core.Bps(-1995).asPercent, -19.95);
  const bps = new core.Bps(125);
  assert.equal(typeof bps.asDecimal, 'number');
  assert.equal(bps.asBp, 125);
  assert.equal(bps.asRate.asDecimal, 0.0125);
  assert.equal(bps.asPercent, 1.25);
  assert.equal(new core.Bps(new core.Rate(0.05).asBp).asBp, 500);
  assert.equal(new core.Rate(0.05).asPercent, 5);
  assert.equal(new core.Rate(-0.01).abs().asDecimal, 0.01);
  assert.equal(new core.Rate(0).isZero(), true);
  assert.equal(new core.Bps(-5).isNegative(), true);
  assert.equal(new core.Bps(1).isPositive(), true);
  assert.equal(new core.Rate(0.0525).toJson(), '0.0525');
  assert.equal(new core.Bps(25).toJson(), '25');
  assert.equal(core.Rate.fromJson('0.0525').asDecimal, 0.0525);
  assert.equal(core.Bps.fromJson('25').asBp, 25);
  assert.throws(
    () => core.Rate.parse('abc'),
    (error) => error.kind === 'validation'
  );
});

test('DayCount.fromName is the canonical Rust parser', () => {
  assert.equal(core.DayCount.fromName('act_360').toString(), 'act_360');
  assert.throws(
    () => core.DayCount.fromName('nope'),
    (error) => error.kind === 'validation'
  );
  assert.equal(core.DayCount.fromName(' Act_Act_Isma ').toString(), 'act_act_isma');
  assert.equal(core.DayCount.fromName(' ACT_360 ').toString(), 'act_360');
  assert.equal(core.DayCount.nl365().toString(), 'nl_365');
  assert.equal(typeof core.DayCount.fromName, 'function');
});

test('Tenor members pass through the Rust Tenor', () => {
  const t = core.Tenor.parse('3M');
  assert.equal(t.unit, 'M');
  assert.equal(t.months, 3);
  assert.equal(t.days, undefined);
  assert.equal(t.paymentsPerYear(), 4);
  assert.equal(t.toDaysApprox(), 91);
  assert.equal(core.Tenor.biweekly().days, 14);
  assert.equal(core.Tenor.bimonthly().months, 2);
  assert.equal(core.Tenor.fromPaymentsPerYear(4).toString(), '3M');
  const oneMonth = new core.Tenor(1, core.TenorUnit.months());
  // Month-end clamp; no calendar means no roll.
  assert.deepEqual(
    [
      ...core.dateFromEpochDays(
        oneMonth.addToDate(core.createDate(2025, 1, 31), null, 'unadjusted')
      ),
    ],
    [2025, 2, 28]
  );
  // With a calendar and an explicit convention; there is no default.
  assert.deepEqual(
    [
      ...core.dateFromEpochDays(
        oneMonth.addToDate(core.createDate(2025, 5, 31), 'nyse', 'modified_following')
      ),
    ],
    [2025, 6, 30]
  );
  assert.equal(
    core.Tenor.parse('6M').toYearsWithContext(
      core.createDate(2025, 1, 15),
      core.DayCount.act360(),
      null,
      'unadjusted'
    ),
    0.5027777777777778
  );
  assert.throws(
    () => core.Tenor.fromPaymentsPerYear(5),
    (error) => error.kind === 'validation'
  );
});

test('ForwardCurve flat, queries, getters and JSON round trip', () => {
  const curve = core.ForwardCurve.flat('USD-3M', '2025-01-02', 0.04, 'act_360');
  assert.equal(curve.dayCount, 'act_360');
  assert.equal(curve.interpStyle, 'log_linear');
  assert.equal(curve.extrapolation, 'extend');
  assert.equal(curve.indexTenor, undefined);
  assert.ok(curve.knots instanceof Float64Array);
  assert.ok(curve.factors instanceof Float64Array);
  assert.equal(curve.factors[0], 1);
  assert.ok(Math.abs(curve.rateBetween(0.5, 1.0, 0.5) - 0.04040268005351162) < 1e-12);
  assert.ok(Math.abs(curve.df(1.0) - 0.9607894391523232) < 1e-15);
  assert.equal(curve.df('2025-01-02'), 1);
  const back = core.ForwardCurve.fromJson(curve.toJson());
  assert.equal(back.toJson(), curve.toJson());
});

test('VolCube round trips JSON and exposes its nodes', () => {
  const cube = new core.VolCube(
    'CUBE',
    [1, 2],
    [5],
    [
      { alpha: 0.02, beta: 0.5, rho: -0.2, nu: 0.4 },
      { alpha: 0.03, beta: 0.5, rho: -0.1, nu: 0.3, shift: 0.01 },
    ],
    [0.03, 0.035]
  );
  assert.deepEqual([...cube.expiries], [1, 2]);
  assert.deepEqual([...cube.tenors], [5]);
  assert.deepEqual([...cube.gridShape], [2, 1]);
  assert.deepEqual([...cube.forwards], [0.03, 0.035]);
  assert.equal(cube.params.length, 2);
  assert.equal(cube.paramsAt(1, 0).alpha, 0.03);
  assert.equal(cube.paramsAt(1, 0).shift, 0.01);
  assert.equal(cube.forwardAt(1, 0), 0.035);
  assert.throws(
    () => cube.forwardAt(2, 0),
    (error) =>
      error.kind === 'validation' &&
      error.message.includes('grid index (2, 0) outside shape (2, 1)')
  );
  assert.throws(
    () => cube.paramsAt(-1, 0),
    (error) => error.kind === 'invalid_type'
  );
  assert.equal(core.VolCube.fromJson(cube.toJson()).toJson(), cube.toJson());
});

test('FxDeltaVolSurface round trips JSON and exposes its quotes', () => {
  const clock = new core.VolatilityClock(core.createDate(2025, 1, 15), core.DayCount.act365f());
  const roundTrippedClock = core.VolatilityClock.fromJson(clock.toJson());
  assert.equal(roundTrippedClock.referenceDate, clock.referenceDate);
  assert.equal(roundTrippedClock.dayCount.toString(), 'act_365f');
  assert.ok(Math.abs(clock.expiryTime(core.createDate(2026, 1, 15)) - 1.0) < 1e-12);

  const three = new core.FxDeltaVolSurface('EURUSD', 'EUR/USD', [1], [0.12], [0.01], [0.002], {});
  assert.equal(three.pair, 'EUR/USD');
  assert.equal(three.quoteType, 'black_lognormal');
  assert.equal(three.expiryClock, undefined);
  assert.deepEqual([...three.atmVols], [0.12]);
  assert.deepEqual([...three.rr25d], [0.01]);
  assert.deepEqual([...three.bf25d], [0.002]);
  assert.equal(three.rr10d, undefined);
  assert.equal(three.bf10d, undefined);

  const five = new core.FxDeltaVolSurface('EURUSD', ['EUR', 'USD'], [1], [0.12], [0.01], [0.002], {
    rr10d: [0.02],
    bf10d: [0.005],
    expiryClock: clock,
  });
  assert.equal(five.pair, 'EUR/USD');
  assert.equal(five.expiryClock.referenceDate, clock.referenceDate);
  assert.deepEqual([...five.rr10d], [0.02]);
  assert.deepEqual([...five.bf10d], [0.005]);
  assert.equal(core.FxDeltaVolSurface.fromJson(five.toJson()).toJson(), five.toJson());
  roundTrippedClock.free();
  clock.free();
});

test('FxRateResult round trips its JSON', () => {
  assert.equal('setQuote' in core.FxMatrix.prototype, false);
  const fx = new core.FxMatrix(null);
  fx.setQuotes([['EUR', 'USD', 1.1]]);
  const result = fx.rate('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate());
  assert.equal(result.rate, 1.1);
  const back = core.FxRateResult.fromJson(result.toJson());
  assert.equal(back.rate, result.rate);
  assert.equal(back.triangulated, result.triangulated);
  assert.throws(
    () => core.FxRateResult.fromJson('{"rate":1.1}'),
    (error) => error.kind === 'validation'
  );
});

test('one-one cannot be used as an annualized curve or volatility clock', () => {
  assert.throws(() => core.DiscountCurve.flat('USD', '2025-01-01', 0.05, 'one_one'), /annualized/);
  assert.throws(
    () => core.VolatilityClock.fromJson('{"reference_date":"2025-01-01","day_count":"one_one"}'),
    /annualized/
  );
  const curve = core.DiscountCurve.flat('USD', '2025-01-01', 0.05, 'act_365f');
  try {
    // Offline Decimal at 5% continuous ACT/365F, elapsed days 1, 365, 3652.
    for (const [day, expected] of [
      ['2025-01-02', 0.9998630230808251],
      ['2026-01-01', 0.951229424500714],
      ['2035-01-01', 0.6063645096904668],
    ]) {
      assert.ok(Math.abs(curve.df(day) - expected) < 1e-12);
    }
  } finally {
    curve.free();
  }
});

test('all OHLC target bars contribute to the opening-gap variance', () => {
  const bars = [110, 110, 110];
  for (const method of ['close_to_close', 'yang_zhang']) {
    const params = {
      open: bars,
      high: bars,
      low: bars,
      close: bars,
      method,
      annualizationFactor: 252,
      previousClose: 100,
    };
    const actual = core.realizedVarianceOhlc(params);
    // Decimal annualized squared log return of one 10% gap across three bars.
    assert.ok(Math.abs(actual - 0.7630585514439497) < 1e-12);
    assert.throws(
      () => core.realizedVarianceOhlc({ ...params, previousClose: null }),
      /previous_close/
    );
  }
  assert.equal(
    core.realizedVarianceOhlc({
      open: [110],
      high: [110],
      low: [110],
      close: [110],
      method: 'yang_zhang',
      annualizationFactor: 252,
      previousClose: 100,
    }),
    null
  );
});

test('market context copies preserve fixing keys and isolate scalar inputs', () => {
  const market = new core.MarketContext();
  const series = new core.ScalarTimeSeries(
    'observations',
    [['2025-01-02', 0.035]],
    'step',
    'error'
  );
  let copy;
  let stored;
  try {
    assert.equal(market.insertFixing('USD-SOFR', series), market);
    copy = market.copy();
    assert.equal(copy.insertPrice('SPX-DIV', 0.016), copy);
    copy.insertPrice('SPX', '100', 'USD');
    stored = market.getSeries('FIXING:USD-SOFR');
    assert.equal(stored.id, 'FIXING:USD-SOFR');
    assert.equal(series.id, 'observations');
    assert.deepEqual(market.prices(), {});
    assert.deepEqual(copy.prices(), {
      'SPX-DIV': { unitless: 0.016 },
      SPX: { price: { amount: '100', currency: 'USD' } },
    });
  } finally {
    stored?.free();
    copy?.free();
    series.free();
    market.free();
  }
});

test('market context copies isolate global FX and dated fixings', () => {
  const market = new core.MarketContext();
  const fx = new core.FxMatrix(null);
  const policy = core.FxConversionPolicy.cashflowDate();
  fx.setQuotes([['EUR', 'USD', 1.1]]);
  fx.setQuoteOn('EUR', 'USD', '2025-01-02', policy, 1.05);
  market.insertFx(fx);
  const copy = market.copy();
  const copiedFx = copy.fxRequired();
  try {
    copiedFx.setQuotes([['EUR', 'USD', 1.21]]);
    fx.setQuoteOn('EUR', 'USD', '2025-01-02', policy, 1.07);
    for (const [matrix, date, expected] of [
      [fx, '2025-01-03', 1.1],
      [copiedFx, '2025-01-03', 1.21],
      [copiedFx, '2025-01-02', 1.05],
    ]) {
      const result = matrix.rate('EUR', 'USD', date, policy);
      try {
        assert.equal(result.rate, expected);
      } finally {
        result.free();
      }
    }
  } finally {
    copiedFx.free();
    copy.free();
    fx.free();
    market.free();
    policy.free();
  }
});
