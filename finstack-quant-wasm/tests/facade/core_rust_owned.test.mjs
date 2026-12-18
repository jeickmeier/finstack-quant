/**
 * Core primitives, dates and market data: behaviour owned by Rust, identical
 * in both hosts.
 *
 * Every value and message below is produced by the Rust crates (currency
 * parser, `Money::checked_neg`, `try_repr_div_f64`, `RoundingMode::FromStr`,
 * `DayCount::*year_fraction(start, end, ctx)`, `FxDeltaVolSurface::new`,
 * `DayCountContextState::new`, `HazardCurveBuilder::build`), not by the
 * bindings. `finstack-quant-py/tests/test_core_rust_owned.py` asserts the same
 * strings for the Python twins.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const validation = (message) => (error) => {
  assert.ok(error instanceof Error, `expected an Error, got ${typeof error}: ${error}`);
  assert.equal(error.kind, 'validation', `kind of: ${error.message}`);
  assert.equal(error.message, message);
  return true;
};

test('one Rust currency parser: case-insensitive, not trimmed, error names the code', () => {
  assert.equal(new core.Currency('usd').toString(), 'USD');
  assert.equal(new core.Currency('usd').numeric, 840);
  for (const [build, code] of [
    [() => new core.Currency(' USD '), ' USD '],
    [() => new core.Currency('XXX'), 'XXX'],
    [() => new core.FxPairConvention(' usd', 'EUR', 0.0001), ' usd'],
  ]) {
    assert.throws(
      build,
      validation(
        `Validation error: Invalid currency code "${code}": not a supported ISO-4217 alphabetic code`
      )
    );
  }
});

// Twin of `test_money_text_amount_is_trimmed_by_the_rust_decimal_parser` in
// finstack-quant-py/tests/test_core_rust_owned.py.
test('Money text amounts are trimmed by the Rust decimal parser', () => {
  const usd = new core.Currency('USD');
  for (const text of [' 100.25 ', '\t100.25\n']) {
    assert.equal(
      core.Money.fromDecimalStr(text, usd).toJson(),
      '{"amount":"100.25","currency":"USD"}'
    );
  }
  for (const text of ['100 .25', ' ', 'abc']) {
    assert.throws(
      () => core.Money.fromDecimalStr(text, usd),
      (error) =>
        error.kind === 'validation' &&
        error.message.includes('decimal value must be exactly representable as Decimal')
    );
  }
});

test('Money.checkedNeg is the exact Rust checked_neg and cannot throw', () => {
  const usd = new core.Currency('USD');
  const cases = [
    [new core.Money(0, usd), '{"amount":"0","currency":"USD"}'],
    [core.Money.fromDecimalStr('0.00', usd), '{"amount":"0","currency":"USD"}'],
    [core.Money.fromDecimalStr('1.2500', usd), '{"amount":"-1.25","currency":"USD"}'],
  ];
  for (const [money, expected] of cases) {
    const negated = money.checkedNeg();
    assert.equal(negated.toJson(), expected);
    assert.equal(negated.checkedNeg().toJson(), money.toJson());
  }
  assert.equal(new core.Money(0, usd).checkedNeg().toString(), 'USD 0.00');
});

test('Money arithmetic carries the Rust checked_* names', () => {
  const usd = new core.Currency('USD');
  const a = core.Money.fromDecimalStr('10.50', usd);
  const b = core.Money.fromDecimalStr('0.25', usd);
  assert.equal(a.checkedAdd(b).amountDecimal, '10.75');
  assert.equal(a.checkedSub(b).amountDecimal, '10.25');
  assert.equal(a.checkedMulF64(2).amount, 21);
  assert.equal(a.checkedDivF64(2).amount, 5.25);
  for (const legacy of ['add', 'sub', 'mulScalar', 'divScalar', 'negate']) {
    assert.equal(legacy in a, false, legacy);
  }
  assert.throws(
    () => a.checkedAdd(new core.Money(1, new core.Currency('EUR'))),
    (error) => error.kind === 'validation' && /currency/i.test(error.message)
  );
});

test('zero scalar division is the Rust validation error', () => {
  const m = new core.Money(10, new core.Currency('USD'));
  assert.throws(() => m.checkedDivF64(0), validation('Validation error: division by zero'));
});

test('Money.fromDecimalStr takes a Currency handle, like the Money constructor', () => {
  assert.throws(() => core.Money.fromDecimalStr('1', 'USD'));
});

test('formatWith parses rounding with the serde names and defaults in Rust', () => {
  const m = core.Money.fromDecimalStr('2.345', new core.Currency('USD'));
  assert.equal(m.formatWith(2), m.formatWith(2, true, null, 'bankers'));
  assert.throws(
    () => m.formatWith(2, true, null, 'BANKERS'),
    validation(
      'Validation error: invalid value "BANKERS": unknown variant `BANKERS`, expected one of ' +
        '`bankers`, `midpoint_away_from_zero`, `toward_zero`, `floor`, `ceil`'
    )
  );
});

test('yearFraction and signedYearFraction take an optional context', () => {
  const start = core.createDate(2024, 3, 1);
  const end = core.createDate(2024, 9, 1);
  const act365l = core.DayCount.act365l();
  // Act/365L is defined per coupon period: the enclosing period's end year
  // selects the denominator (2025 -> 365, 2024 -> 366); frequency is unused.
  const annual = new core.DayCountContext(null, '1Y', null, [start, core.createDate(2025, 3, 1)]);
  const semiAnnual = new core.DayCountContext(null, '6M', null, [start, end]);
  assert.equal(act365l.yearFraction(start, end, annual), 0.5041095890410959);
  assert.equal(act365l.yearFraction(start, end, semiAnnual), 0.5027322404371585);
  assert.equal(act365l.signedYearFraction(end, start, semiAnnual), -0.5027322404371585);
  assert.equal(act365l.signedYearFraction(end, start, annual), -0.5041095890410959);
  // No context (omitted or null) is the empty context, which Act/365L rejects.
  for (const call of [
    () => act365l.yearFraction(start, end),
    () => act365l.yearFraction(start, end, null),
    () => act365l.signedYearFraction(end, start),
  ]) {
    assert.throws(
      call,
      validation(
        'Validation error: ACT/365L requires the enclosing coupon_period in DayCountContext'
      )
    );
  }
  const act360 = core.DayCount.act360();
  assert.equal(act360.yearFraction(start, end), act360.yearFraction(start, end, null));
  assert.equal(act360.signedYearFraction(end, start), -act360.yearFraction(start, end));

  const bus252 = core.DayCount.bus252();
  const nyse = new core.DayCountContext('nyse');
  assert.equal(bus252.yearFraction(start, end, nyse), 0.503968253968254);
  assert.equal(bus252.signedYearFraction(end, start, nyse), -0.503968253968254);
  assert.throws(
    () => bus252.signedYearFraction(end, start),
    validation('DayCount::Bus252 requires a holiday calendar in DayCountContext')
  );
  // The borrowed context is still usable after the call.
  assert.equal(bus252.yearFraction(start, end, nyse), 0.503968253968254);
  assert.equal('yearFractionWithContext' in act365l, false);
});

test('DayCountContext is built by DayCountContextState::new', () => {
  const message =
    'Validation error: coupon period start must be before end, got start=1970-01-11 end=1970-01-06';
  assert.throws(() => new core.DayCountContext(null, null, null, [10, 5]), validation(message));
  // Like Python, JSON is validated on load through DayCountContextState::new.
  assert.throws(
    () =>
      core.DayCountContext.fromJson(
        '{"calendar_id":null,"frequency":null,"bus_basis":null,' +
          '"coupon_period":["1970-01-11","1970-01-06"],"end_is_termination_date":false}'
      ),
    (e) => e.kind === 'validation' && e.message.includes(message)
  );
  const ctx = new core.DayCountContext('nyse', '3M', 252, [10, 20], true);
  assert.equal(ctx.calendarId, 'nyse');
  assert.equal(ctx.frequency.toString(), '3M');
  assert.equal(ctx.busBasis, 252);
  assert.deepEqual(ctx.couponPeriod, [10, 20]);
  assert.equal(ctx.endIsTerminationDate, true);
  const back = core.DayCountContext.fromJson(ctx.toJson());
  assert.equal(back.toJson(), ctx.toJson());
  const empty = new core.DayCountContext();
  assert.equal(empty.calendarId, undefined);
  assert.equal(empty.frequency, undefined);
  assert.equal(empty.couponPeriod, undefined);
  assert.equal(empty.endIsTerminationDate, undefined);
  const epoch = new core.DayCountContext(null, null, null, [0, 90]);
  const copy = new core.DayCountContext(null, null, null, epoch.couponPeriod);
  assert.deepEqual(copy.couponPeriod, [0, 90]);
  copy.free();
  epoch.free();
  for (const legacy of ['withCalendar', 'withFrequency', 'withBusBasis', 'withCouponPeriod']) {
    assert.equal(legacy in empty, false, legacy);
  }
});

test('FxMatrix.rate requires an explicit conversion policy', () => {
  const fx = new core.FxMatrix(null);
  fx.setQuotes([['EUR', 'USD', 1.1]]);
  const cashflowDate = core.FxConversionPolicy.cashflowDate();
  assert.equal(fx.rate('EUR', 'USD', '2025-01-02', cashflowDate).rate, 1.1);
  // Record CORE-CONVENTIONS-013 #1: the policy is required, with no default.
  assert.throws(() => fx.rate('EUR', 'USD', '2025-01-02'));
  assert.throws(() => fx.rate('EUR', 'USD', '2025-01-02', null));
  assert.equal(cashflowDate.toString(), 'cashflow_date');
  assert.equal('rateDefault' in fx, false);
  assert.equal('rateWithDefaultPolicy' in fx, false);
});

test('FxDeltaVolSurface wing pairing is the Rust constructor check', () => {
  const message = 'Validation error: rr_10d and bf_10d must both be provided or both omitted';
  assert.throws(
    () =>
      new core.FxDeltaVolSurface('X', 'EUR/USD', [1], [0.1], [0.01], [0.005], {
        rr10d: [0.02],
      }),
    validation(message)
  );
  assert.throws(
    () =>
      new core.FxDeltaVolSurface('X', 'EUR/USD', [1], [0.1], [0.01], [0.005], {
        bf10d: [0.01],
      }),
    validation(message)
  );
});

test('VolCube keeps the Rust from_grid interpolation default when omitted', () => {
  const params = [{ alpha: 0.01, beta: 0.5, rho: -0.2, nu: 0.4 }];
  assert.equal(new core.VolCube('C', [1], [2], params, [0.02]).interpolationMode, 'vol');
  assert.equal(
    new core.VolCube('C', [1], [2], params, [0.02], 'total_variance').interpolationMode,
    'total_variance'
  );
});

test('VolSurface and VolCubeExpirySlice require explicit grid conventions and reject unknown options', () => {
  const validOpts = {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  };
  const s = new core.VolSurface('S', [1], [100], [0.2], validOpts);
  assert.deepEqual(Array.from(s.secondaryValues), [100]);
  assert.equal(s.expiryClock, undefined);
  assert.equal('withDisplacements' in s, false);
  assert.throws(() => new core.VolSurface('S', [1], [100], [0.2]), TypeError);
  assert.throws(
    () =>
      new core.VolSurface('S', [1], [100], [0.2], {
        secondaryAxis: 'strike',
        quoteType: 'black_lognormal',
      }),
    TypeError
  );
  assert.throws(
    () =>
      new core.VolSurface('S', [1], [100], [0.2], {
        ...validOpts,
        bogus: 1,
      }),
    validation(
      'Validation error: unknown VolSurface option `bogus`; allowed keys are secondaryAxis, quoteType, interpolationMode, displacements, expiryClock'
    )
  );
  assert.throws(() => new core.VolCubeExpirySlice('SLICE', 1, [5], [0.03], [0.2]), TypeError);
});

test('VolSurface.flat is a marked level and a one-node grid is not', () => {
  const { getSurfaceVol, getSurfaceVolClamped } = models.volatility;
  const flat = core.VolSurface.flat('EQ-VOL', 0.2, 'strike', 'black_lognormal');
  assert.equal(flat.isFlat, true);
  assert.deepEqual(Array.from(flat.gridShape), [1, 1]);
  assert.deepEqual(
    [Array.from(flat.expiries), Array.from(flat.secondaryValues), Array.from(flat.vols)],
    [[1], [1], [0.2]]
  );
  assert.equal(flat.interpolationMode, 'vol');
  // The level answers the checked lookup far from the stored node.
  assert.equal(getSurfaceVol(flat, 0.75, 4200), 0.2);
  assert.equal(getSurfaceVol(flat, 30, 0.0025), 0.2);
  assert.equal(getSurfaceVolClamped(flat, 0.75, 4200), 0.2);
  assert.throws(
    () => getSurfaceVol(flat, 0, 100),
    validation('Validation error: volatility expiry must be positive, got 0')
  );

  // The mark is stored, and survives JSON and a market round trip.
  const payload = JSON.parse(flat.toJson());
  assert.equal(payload.flat, true);
  assert.equal(core.VolSurface.fromJson(flat.toJson()).toJson(), flat.toJson());
  const market = core.MarketContext.fromJson(new core.MarketContext().insert(flat).toJson());
  assert.equal(market.getSurface('EQ-VOL').isFlat, true);
  assert.equal(getSurfaceVol(market.getSurface('EQ-VOL'), 0.75, 4200), 0.2);

  // The same node without the mark is an observed one-quote grid.
  const observed = new core.VolSurface('EQ-VOL', [1], [1], [0.2], {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  });
  assert.equal(observed.isFlat, false);
  assert.equal('flat' in JSON.parse(observed.toJson()), false);
  assert.notEqual(observed.toJson(), flat.toJson());
  assert.equal(getSurfaceVol(observed, 1, 1), 0.2);
  assert.throws(
    () => getSurfaceVol(observed, 0.75, 1),
    validation('Validation error: volatility coordinate 0.75 is out of bounds [1, 1]')
  );

  // One stored form: a marked document must be exactly what `flat` writes.
  assert.throws(
    () => core.VolSurface.fromJson(JSON.stringify({ ...payload, expiries: [2] })),
    (error) =>
      error.kind === 'validation' &&
      /must store exactly one node at expiry 1 and secondary coordinate 1/.test(error.message)
  );
  assert.throws(
    () => core.VolSurface.flat('EQ-VOL', 0.2, 'strike', 'shifted_black_lognormal'),
    validation(
      'Validation error: a flat volatility surface cannot carry a displacement; build a shifted Black grid with VolSurface::from_grid'
    )
  );
  assert.throws(
    () => core.VolSurface.flat('EQ-VOL', -0.01, 'strike', 'black_lognormal'),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => core.VolSurface.flat('EQ-VOL', 0.2), TypeError);
  const normal = core.VolSurface.flat('IR-VOL', 0.008, 'tenor', 'normal');
  assert.deepEqual([normal.secondaryAxis, normal.quoteType], ['tenor', 'normal']);
});

const hazardOptions = (knots, recoveryRate) => ({
  id: 'HZ',
  baseDate: '2025-01-01',
  knots,
  recoveryRate,
  dayCount: 'act_365f',
});

test('HazardCurve recovery errors and precedence come from the Rust builder', () => {
  assert.throws(
    () => new core.HazardCurve(hazardOptions([1.0, 0.01, 5.0, 0.02], 1.5)),
    validation('Validation error: Invalid recovery_rate: must be finite and in [0, 1], got 1.5')
  );
  assert.throws(
    () => new core.HazardCurve(hazardOptions([1.0, -0.02], 0.4)),
    validation('Values must be non-negative')
  );
});

test('HazardCurve survival interpolation is intrinsic and obsolete options are rejected', () => {
  const options = hazardOptions([1.0, 0.02, 5.0, 0.03], 0.4);
  const curve = new core.HazardCurve(options);
  assert.equal(JSON.parse(curve.toJson()).survival_interp, undefined);
  assert.throws(
    () => new core.HazardCurve({ ...options, interp: 'log_linear' }),
    /unknown field.*interp/
  );
});

test('tiny annual zero rates avoid subtractive cancellation', () => {
  const df = 0.99999999;
  const curve = new core.DiscountCurve({
    id: 'TINY',
    baseDate: '2025-01-01',
    knots: [0, 1, 1, df],
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  // Decimal annual effective rate of the exact binary64 knot.
  assert.ok(Math.abs(curve.zeroRate(1, 'periodic(1)') - 1.0000000150247594e-8) < 1e-23);
  assert.throws(
    () => curve.zeroRate(1, 'annual'),
    (error) => error.kind === 'validation' && /unknown compounding/.test(error.message)
  );
  curve.free();
});

test('plain-object constructor factories use Rust validation and defaults', () => {
  assert.deepEqual(core.toleranceConfigNew(), { generic_epsilon: 1e-10 });
  assert.deepEqual(core.toleranceConfigNew(null), core.toleranceConfigNew());
  for (const epsilon of [0, -1, NaN, Infinity]) {
    assert.throws(
      () => core.toleranceConfigNew(epsilon),
      (error) => error.kind === 'validation'
    );
  }
  assert.throws(
    () => core.toleranceConfigNew('small'),
    (error) => error.kind === 'invalid_type'
  );
  for (const [name, score, minimum] of [
    ['', 50, 40],
    ['A', 101, 90],
    ['A', 50, -1],
    ['A', NaN, 40],
    ['A', 50, Infinity],
  ]) {
    assert.throws(
      () => core.ratingLevelTryNew(name, score, minimum),
      (error) => error.kind === 'validation'
    );
  }
  const high = core.ratingLevelTryNew('A', 90, 85);
  const low = core.ratingLevelTryNew('B', 70, 0);
  const gap = core.ratingLevelTryNew('B', 70, 65);
  for (const ratings of [[], [high, high], [low, high], [high, gap]]) {
    assert.throws(
      () => core.scorecardScaleTryNew('invalid', ratings, null),
      (error) => error.kind === 'validation'
    );
  }
  assert.equal('description' in core.scorecardScaleTryNew('valid', [high, low]), false);
  for (const params of [
    [0, 0.5, 0.4, -0.3],
    [0.2, 1.1, 0.4, -0.3],
    [0.2, 0.5, -0.1, -0.3],
    [0.2, 0.5, 0.4, 1],
    [NaN, 0.5, 0.4, -0.3],
    [0.2, 0.5, 0.4, -0.3, Infinity],
  ]) {
    assert.throws(
      () => core.sabrParameterDataNew(...params),
      (error) => error.kind === 'validation'
    );
  }
  assert.equal('shift' in core.sabrParameterDataNew(0.2, 0.5, 0.4, -0.3), false);
  assert.equal(core.sabrParameterDataNew(0.2, 0.5, 0.4, -0.3, -0.01).shift, -0.01);
});

test('Currency has one alphabetic string surface', () => {
  const currency = new core.Currency('usd');
  assert.equal(currency.toString(), 'USD');
  assert.equal(currency.numeric, 840);
  assert.equal('code' in currency, false);
  currency.free();
});

test('HazardCurve conditionalDefaultProb preserves tiny PD and survival underflow', () => {
  // One-year constant-hazard PD, calculated offline in 60-digit Decimal.
  for (const [rate, expected] of [
    [0, 0],
    [1e-18, 1e-18],
    [0.02, 0.0198013266932447],
    [10, 0.9999546000702375],
  ]) {
    const curve = new core.HazardCurve({
      id: 'CONDITIONAL',
      baseDate: '1900-01-01',
      knots: [100, 7, 101, rate],
      recoveryRate: 0.4,
      dayCount: 'act_365f',
    });
    assert.ok(curve.sp('2025-01-01') < 1e-12);
    if (rate === 10) assert.equal(curve.sp('2025-01-01'), 0);
    const actual = curve.conditionalDefaultProb('2025-01-01', '2026-01-01');
    assert.ok(Math.abs(actual - expected) <= Math.abs(expected) * 1e-12);
    assert.equal(curve.conditionalDefaultProb('2025-01-01', '2025-01-01'), 0);
    assert.throws(
      () => curve.conditionalDefaultProb('1899-01-01', '1900-01-01'),
      (error) => error.kind === 'validation' && /precedes HazardCurve base_date/.test(error.message)
    );
    assert.throws(() => curve.conditionalDefaultProb('2026-01-01', '2025-01-01'), /end >= start/);
    assert.throws(() => curve.conditionalDefaultProb('bad', '2026-01-01'));
    assert.throws(() => curve.conditionalDefaultProb(1, '2026-01-01'), TypeError);
    curve.free();
  }
});

test('Money accepts optional borrowed FinstackConfig and exposes abs, ratio, checkedCmp', () => {
  const usd = new core.Currency('USD');
  const eur = new core.Currency('EUR');
  const cfg = new core.FinstackConfig('bankers').withIngestScale('USD', 2);

  const m1 = new core.Money(10.125, usd, cfg);
  const m2 = core.Money.fromDecimalStr('10.135', usd, cfg);
  assert.equal(m1.amountDecimal, '10.12');
  assert.equal(m2.amountDecimal, '10.14');

  assert.equal(new core.Money(-5.5, usd).abs().amountDecimal, '5.5');
  assert.equal(new core.Money(10, usd).ratio(new core.Money(4, usd)), 2.5);
  assert.equal(m1.checkedCmp(m2), -1);
  assert.equal(m1.checkedCmp(m1), 0);
  assert.equal(m2.checkedCmp(m1), 1);

  assert.throws(
    () => m1.ratio(new core.Money(1, eur)),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => m1.checkedCmp(new core.Money(1, eur)),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => new core.Money(1, usd, {}),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );

  cfg.free();
  assert.throws(() => new core.Money(1, usd, cfg), /freed/);

  m1.free();
  m2.free();
  eur.free();
  usd.free();
});
