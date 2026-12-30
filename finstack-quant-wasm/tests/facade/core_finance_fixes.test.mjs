/** Public facade regressions for core financial conventions and numerics. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, models, portfolio } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('monotone-convex interpolation uses uncollared Hagan-West on a flat first strip', () => {
  const curve = new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-01',
    knots: [0, 1, 1, 1, 2, 0.9950124791926823, 3, 0.9656054162575665],
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  try {
    assert.equal(curve.df(0), 1);
    assert.equal(curve.df(1), 1);
    // Offline 60-digit Decimal integration of the uncollared Hagan-West
    // first strip. Absolute 1e-14 allows for interpolation in binary64.
    for (const [t, expected] of [
      [0.1, 1.0001237576573472],
      [0.3333333333333333, 1.0003704389659442],
      [0.5, 1.0004688598804494],
      [0.9, 1.000213772846159],
    ]) {
      assert.ok(Math.abs(curve.df(t) - expected) < 1e-14);
    }
  } finally {
    curve.free();
  }
});

test('ACT/ACT ICMA enforces contained single-period slices and preserves roll day across February', () => {
  const dc = core.DayCount.actActIsma();
  const start = core.createDate(2025, 1, 30);
  const february = core.createDate(2025, 2, 28);
  const end = core.createDate(2025, 3, 15);
  const march30 = core.createDate(2025, 3, 30);
  const monthly = core.Tenor.monthly().toString();
  const firstCtx = new core.DayCountContext(null, monthly, null, [start, february]);
  const secondCtx = new core.DayCountContext(null, monthly, null, [february, march30]);
  try {
    assert.throws(() => dc.yearFraction(start, end, firstCtx), /coupon_period/);
    // One full monthly ICMA period, then 15 days of the 30-day March period.
    assert.ok(Math.abs(dc.yearFraction(start, february, firstCtx) - 0.08333333333333333) < 1e-14);
    assert.ok(Math.abs(dc.yearFraction(february, end, secondCtx) - 0.041666666666666664) < 1e-14);
  } finally {
    firstCtx.free();
    secondCtx.free();
    dc.free();
  }
});

test('ACT/365L partial accrual uses the enclosing coupon denominator', () => {
  const dc = core.DayCount.act365l();
  const start = core.createDate(2023, 10, 15);
  const middle = core.createDate(2023, 12, 15);
  const end = core.createDate(2024, 4, 15);
  const semiAnnual = core.Tenor.semiAnnual().toString();
  const frequency = new core.DayCountContext(null, semiAnnual);
  const context = new core.DayCountContext(null, semiAnnual, null, [start, end]);
  const validation = (fragment) => (error) => {
    assert.equal(error.kind, 'validation');
    assert.match(error.message, fragment);
    return true;
  };
  try {
    const partial = dc.yearFraction(start, middle, context);
    const remaining = dc.yearFraction(middle, end, context);
    assert.ok(Math.abs(partial - 0.16666666666666666) < 1e-14);
    // 61, 122 and 183 days with the leap-year denominator of the coupon.
    assert.ok(Math.abs(remaining - 0.3333333333333333) < 1e-14);
    assert.ok(Math.abs(dc.yearFraction(start, end, context) - 0.5) < 1e-14);
    assert.throws(() => dc.yearFraction(start, middle), validation(/coupon_period/));
    assert.throws(() => dc.yearFraction(start, middle, frequency), validation(/coupon_period/));
  } finally {
    context.free();
    frequency.free();
    dc.free();
  }
});

test('ICMA rejects reference dates that do not share the nominal coupon grid', () => {
  const dc = core.DayCount.actActIsma();
  const context = new core.DayCountContext(null, core.Tenor.semiAnnual().toString(), null, [
    core.createDate(2025, 1, 15),
    core.createDate(2025, 7, 16),
  ]);
  try {
    assert.throws(
      () => dc.yearFraction(core.createDate(2024, 7, 15), core.createDate(2025, 1, 15), context),
      (error) => {
        assert.equal(error.kind, 'validation');
        assert.match(error.message, /unadjusted/);
        return true;
      }
    );
  } finally {
    context.free();
    dc.free();
  }
});

test('calendar history and exact joint coverage reach the facade', () => {
  const nyse = new core.HolidayCalendar('nyse');
  const joint = new core.HolidayCalendar('nyse+sse');
  const bse = new core.HolidayCalendar('bse');
  try {
    const sept = (day) => core.createDate(2001, 9, day);
    assert.equal(nyse.isHoliday(sept(11)), true);
    assert.equal(nyse.isBusinessDay(core.createDate(2018, 12, 5)), false);
    assert.equal(nyse.countBusinessDays(sept(10), sept(18)), 2);
    assert.equal(core.adjust(sept(11), 'following', 'nyse'), sept(17));
    assert.deepEqual(bse.metadata.supported_periods, bse.supportedPeriods);
    assert.deepEqual(bse.supportedPeriods[3], {
      from: '2015-01-01',
      through: '2026-12-31',
      basis: 'published',
    });
    assert.equal(bse.metadata.purpose, 'exchange_trading');
    assert.throws(
      () => bse.countBusinessDays(core.createDate(2005, 7, 29), core.createDate(2008, 11, 27)),
      (error) => error.kind === 'validation' && /2005-07-30/.test(error.message)
    );
    assert.equal(joint.supportedPeriods[0].from, '1990-12-19');
    assert.throws(
      () => joint.isBusinessDay(core.createDate(1990, 12, 18)),
      (error) => error.kind === 'validation' && /1990-12-18/.test(error.message)
    );
  } finally {
    bse.free();
    joint.free();
    nyse.free();
  }
});

test('holiday-label calendars cannot roll, settle or join', () => {
  const nerc = new core.HolidayCalendar('nerc');
  try {
    assert.equal(nerc.metadata.purpose, 'holiday_labels');
    assert.equal(nerc.isHoliday(core.createDate(2026, 12, 25)), true);
    const labelsOnly = (error) =>
      error.kind === 'validation' && /holiday labels/.test(error.message);
    assert.throws(() => core.adjust(core.createDate(2026, 7, 4), 'following', 'nerc'), labelsOnly);
    assert.throws(() => core.addBusinessDays(core.createDate(2026, 7, 2), 1, 'nerc'), labelsOnly);
    assert.throws(() => new core.HolidayCalendar('nerc+usny'), labelsOnly);
  } finally {
    nerc.free();
  }
});

test('Hong Kong and Japanese date adjustment observes substitutions and collisions', () => {
  for (const code of ['hkex', 'hkhk']) {
    assert.equal(
      core.adjust(core.createDate(2026, 4, 3), 'following', code),
      core.createDate(2026, 4, 8)
    );
    for (const [month, day] of [
      [5, 25],
      [6, 19],
      [10, 19],
    ]) {
      const holiday = core.createDate(2026, month, day);
      assert.ok(core.adjust(holiday, 'following', code) > holiday);
    }
  }
  for (const code of ['jpx', 'jpto']) {
    assert.equal(
      core.adjust(core.createDate(2026, 5, 5), 'following', code),
      core.createDate(2026, 5, 7)
    );
    assert.equal(
      core.adjust(core.createDate(2026, 9, 22), 'following', code),
      core.createDate(2026, 9, 24)
    );
  }
});

test('XIRR ignores zero dated anchors and rejects rootless cashflows', () => {
  const flows = [
    { date: '2030-01-01', amount: -100 },
    { date: '2031-01-01', amount: 110 },
  ];
  const zero = { date: '2025-01-01', amount: 0 };
  // Exactly 365 days from USD 100 to USD 110.
  assert.ok(Math.abs(portfolio.mwrXirr(JSON.stringify([zero, ...flows])) - 0.1) < 1e-12);
  assert.ok(Math.abs(portfolio.mwrXirr(JSON.stringify(flows)) - 0.1) < 1e-12);
  const dates = ['2030-01-01', '2031-01-01', '2032-01-01'];
  for (const amounts of [
    [-100, 100, -100],
    [-1, 10000, -100000000],
  ]) {
    const rootless = amounts.map((amount, i) => ({ date: dates[i], amount }));
    assert.throws(() => portfolio.mwrXirr(JSON.stringify([zero, ...rootless])));
  }
});

test('volatility-index queries reject negative extensions and forbidden tails', () => {
  const params = {
    id: 'VIX',
    dayCount: 'act_365f',
    interp: 'linear',
    baseDate: '2025-01-01',
    knots: [0, 30, 0.25, 20],
  };
  for (const extrapolation of ['extend', 'error']) {
    const curve = new core.PriceCurve({ ...params, kind: 'vol_index', extrapolation });
    try {
      assert.equal(curve.price(0), 30);
      assert.equal(curve.price(0.25), 20);
      for (const query of [1, '2026-01-01']) assert.throws(() => curve.price(query));
    } finally {
      curve.free();
    }
  }
  const commodity = new core.PriceCurve({ ...params, kind: 'price', extrapolation: 'extend' });
  try {
    assert.equal(commodity.price(1), -10);
  } finally {
    commodity.free();
  }
});

test('dividend schedules round-trip entitlement and payment dates and reject mixed currency', () => {
  const empty = new core.MarketContext();
  const state = JSON.parse(empty.toJson());
  empty.free();
  const event = {
    event_id: 'Q1',
    ex_date: '2025-04-01',
    pay_date: '2025-07-01',
    amount: { amount: '10', currency: 'USD' },
  };
  state.dividends = [
    { id: 'EQ-DIV', underlying: 'EQ', share_basis: 'EQ', currency: 'USD', events: [event] },
  ];
  const restored = core.MarketContext.fromJson(JSON.stringify(state));
  try {
    assert.deepEqual(JSON.parse(restored.toJson()).dividends, state.dividends);
  } finally {
    restored.free();
  }
  event.amount.currency = 'JPY';
  assert.throws(() => core.MarketContext.fromJson(JSON.stringify(state)));
});

test('core stepwise audit 2026-12 regressions hold across WASM facade', () => {
  // Slices 1 & 2: smooth normCdf & high-precision standardNormalInvCdf.
  const k = Math.SQRT1_2;
  assert.ok(
    core.normCdf(0.7071067811865466) <= core.normCdf(k) &&
      core.normCdf(k) <= core.normCdf(0.7071067811865486)
  );
  assert.ok(Math.abs(core.standardNormalInvCdf(1e-300) - -37.0470962993612) < 1e-12);

  // Slice 3: high-df Student-t & BetaRecovery.quantile off statrs.
  assert.ok(Math.abs(core.studentTInvCdf(0.025, 3e7) - -1.9599640636157651) < 1e-12);
  assert.ok(Math.abs(core.studentTCdf(1.96, 1e18) - 0.9750021048517795) < 1e-12);
  const recovery = new models.credit.lgd.BetaRecovery(0.4, 0.2);
  try {
    const q = recovery.quantile(0.5);
    // Median of Beta(2,3) by independent bisection on its quartic CDF.
    assert.ok(Math.abs(q - 0.3857275681323895) < 1e-12);
  } finally {
    recovery.free();
  }

  // Slice 7: Schedule fixing dates adjust period starts to reset dates before fixing lag.
  const gblo = core.Schedule.builder(core.createDate(2025, 3, 15), core.createDate(2025, 9, 15))
    .frequency('3M')
    .stubRule('none')
    .grid('natural')
    .adjustWith('modified_following', 'gblo')
    .fixingLagBusinessDays(0)
    .build();
  const eom = core.Schedule.builder(core.createDate(2025, 5, 31), core.createDate(2025, 11, 30))
    .frequency('6M')
    .stubRule('none')
    .grid('end_of_month')
    .adjustWith('modified_following', 'target2')
    .fixingLagBusinessDays(2)
    .build();
  try {
    // Python datetime epoch days for 17 March, 16 June and 28 May 2025.
    assert.deepEqual(Array.from(gblo.fixingDates), [20164, 20255]);
    assert.deepEqual(Array.from(eom.fixingDates), [20236]);
  } finally {
    gblo.free();
    eom.free();
  }

  // Slice 8: Money.checkedMulF64 admits deep discount factors without scale > 28 cliff.
  const vnd = new core.Money(25_000_000_000_000, new core.Currency('VND'));
  const pv = vnd.checkedMulF64(9.357622968840175e-14);
  try {
    assert.ok(Math.abs(pv.amount - 2.339405742210044) < 1e-12);
  } finally {
    pv.free();
    vnd.free();
  }
});

test('shifted variance and the exact R7 rank survive host conversion', () => {
  // Two units separate the observations. The binary64 approximation to
  // one third gives an exact R7 rank of 1 - 2^-54 for four observations.
  assert.equal(core.variance([1e16, 10_000_000_000_000_002]), 2);
  assert.equal(core.quantile([-9_007_199_254_740_992, 0, 1, 2], 0.3333333333333333), -0.5);
  assert.throws(
    () => core.variance([0, 1e-200]),
    (error) => error.kind === 'computation'
  );
});

test('covariance survives cancellation and price midpoints use stable ratios', () => {
  const x = [18_014_398_509_481_984, 0, 1],
    y = [0, 1, -1];
  for (const order of [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
  ]) {
    assert.equal(
      core.covariance(
        order.map((i) => x[i]),
        order.map((i) => y[i])
      ),
      -0.5
    );
  }
  const a = 6.748370691814795e161,
    b = 2.2227587494850775e-162;
  for (const [left, right] of [
    [a, b],
    [b, a],
  ]) {
    const curve = new core.PriceCurve({
      id: 'P',
      baseDate: '2025-01-02',
      knots: [0, left, 1, right],
      kind: 'price',
      dayCount: 'act_365f',
      interp: 'log_linear',
      extrapolation: 'flat',
    });
    assert.ok(Math.abs(curve.price(0.5) - 1.224744871391589) < 1e-13);
    curve.free();
  }
});

test('calendar-aware price dates, explicit tenor roll and typed compounding', () => {
  const baseDate = '2025-01-02';
  const opts = {
    id: 'WTI',
    baseDate,
    points: [
      [baseDate, -1],
      ['2025-02-03', 2],
    ],
    kind: 'price',
    dayCount: 'bus_252',
    interp: 'linear',
    extrapolation: 'flat',
  };
  assert.throws(() => core.PriceCurve.fromDates(opts));
  const dated = { ...opts, calendarId: 'nyse' };
  assert.throws(() => core.PriceCurve.fromDates(JSON.stringify(dated)), TypeError);
  assert.throws(() => core.PriceCurve.fromDates(Object.values(dated)), TypeError);
  assert.throws(() => core.PriceCurve.fromDates({ ...dated, extra: 1 }));
  assert.throws(() => core.PriceCurve.fromDates({ ...dated, interp: 'monotone_convex' }));
  assert.throws(() =>
    core.PriceCurve.fromDates({
      ...dated,
      points: [
        ['2025-01-04', 1],
        ['2025-01-05', 2],
      ],
    })
  );
  const price = core.PriceCurve.fromDates(dated);
  assert.deepEqual([...price.knots], [0, 0.07936507936507936]);
  price.free();
  const tenor = core.Tenor.parse('1M');
  const dc = core.DayCount.act360();
  assert.throws(
    () => tenor.addToDate(0, null),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => tenor.toYearsWithContext(0, dc, null),
    (e) => e.kind === 'validation'
  );
  assert.throws(() => tenor.addToDate(0, undefined, 'unadjusted'), TypeError);
  assert.throws(() => tenor.toYearsWithContext(0, dc, undefined, 'unadjusted'), TypeError);
  tenor.free();
  dc.free();
  const period = core.compoundingPeriodic(2);
  const args = ['D', baseDate, [1, 0.04, 2, 0.05], period, 'act_365f', 'log_linear', 'extend'];
  const d = core.DiscountCurve.fromZeroRates(...args);
  const f = core.ForwardCurve.fromZeroRates(...args);
  assert.ok(Math.abs(d.zeroRate(1, period) - 0.04) < 1e-14);
  assert.equal(d.zeroRate(1, period), d.zeroRate(1, 'periodic(2)'));
  assert.ok(Math.abs(d.df(1) - f.df(1)) < 1e-14);
  assert.throws(() => d.zeroRate(1, { periodic: 0 }));
  d.free();
  f.free();
});

test('FX pair spelling follows the Rust parser', () => {
  const surface = (pair) =>
    new core.FxDeltaVolSurface('FX', pair, [1], [0.12], [0.01], [0.002], {});
  for (const pair of ['EURUSD', 'eur/Usd', ['EUR', 'USD'], { base: 'EUR', quote: 'USD' }])
    surface(pair).free();
  for (const pair of [' EUR/USD ', 'USD/USD', ['EUR', 'EUR'], { base: 'USD', quote: 'USD' }])
    assert.throws(() => surface(pair));
});

test('hazard and tolerance inputs distinguish booleans from numbers', () => {
  const base = '2025-01-02';
  const dates = [
    ['2026-01-02', 0.02],
    ['2027-01-02', 0.03],
  ];
  const hazard = core.HazardCurve.flat('H', base, 0.02, 0.4, 'act_365f');
  try {
    for (const makeCurve of [
      (r) => core.HazardCurve.flat('H', base, 0.02, r, 'act_365f'),
      (r) => core.HazardCurve.fromDates('H', base, dates, 'act_365f', r),
      (r) => core.HazardCurve.fromSurvivalProbs('H', base, [1, 0.98, 2, 0.96], r, 'act_365f'),
      (r) => hazard.withRecoveryRate(r),
    ]) {
      for (const flag of [false, true]) assert.throws(() => makeCurve(flag), TypeError);
      for (const recovery of [0, 0.25, 1]) {
        const curve = makeCurve(recovery);
        assert.equal(curve.recoveryRate, recovery);
        curve.free();
      }
    }
  } finally {
    hazard.free();
  }
  for (const flag of [false, true]) {
    assert.throws(() => core.HazardCurve.flat('H', base, flag, 0.4, 'act_365f'), TypeError);
  }
});

test('zero-rate knots reject booleans', () => {
  assert.throws(
    () =>
      core.ForwardCurve.fromZeroRates(
        'F',
        '2025-01-02',
        [1, true, 2, 0.04],
        'continuous',
        'act_365f',
        'linear',
        'flat'
      ),
    TypeError
  );
});
