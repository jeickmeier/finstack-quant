/**
 * Core-namespace facade smoke tests.
 *
 * Loads the public facade (`index.js` + `exports/core.js`), initializes the
 * web-target wasm module from bytes (Node has no `fetch`-able URL), and
 * exercises a minimal slice of `core`: Currency, Money (including the
 * lossless `amountDecimal` getter), FxDeltaVolSurface construction, and
 * the FxRateResult `rate` / `triangulated` getters.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
const init = facade.default;
const { core } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

// `Money.fromDecimalStr` takes a `Currency` handle, like the `Money` constructor.
const decimalMoney = (amount, code) => core.Money.fromDecimalStr(amount, new core.Currency(code));

test('core namespace exposes expected constructors', () => {
  assert.equal(typeof core.Currency, 'function');
  assert.equal(typeof core.Money, 'function');
  assert.equal(typeof core.FxDeltaVolSurface, 'function');
  assert.equal(typeof core.FxMatrix, 'function');
});

test('core.Currency creation', () => {
  const usd = new core.Currency('USD');
  assert.equal(usd.toString(), 'USD');
});

test('core log-normal CDF preserves underflowed tail probabilities', () => {
  assert.ok(Math.abs(core.logNormCdf(-40) + 804.6084420137538) < 1e-12);
  assert.equal(core.logNormCdf(-Infinity), -Infinity);
  assert.ok(core.logNormCdf(Infinity) === 0);
  for (const evaluate of [core.normCdf, core.normPdf, core.logNormCdf, core.erf]) {
    assert.throws(() => evaluate(NaN), { kind: 'validation' });
  }
  assert.throws(() => core.logNormCdf(-Number.MAX_VALUE), { kind: 'computation' });
  assert.throws(() => core.normPdfWithParams(0, 0, Number.MIN_VALUE), { kind: 'computation' });
  assert.throws(() => core.lnGamma(-1), { kind: 'validation' });
  const cauchyTail = core.studentTCdf(-1e200, 1);
  assert.ok(Math.abs(cauchyTail * 1e200 * Math.PI - 1) < 1e-12);
});

test('core.Money amount and lossless amountDecimal', () => {
  const usd = new core.Currency('USD');
  const m = new core.Money(1234.56, usd);
  assert.equal(m.amount, 1234.56);
  assert.equal(typeof m.amountDecimal, 'string');
  assert.equal(m.amountDecimal, '1234.56');
  const eur = new core.Currency('EUR');
  const converted = m.convertAtRate(eur, '0.9');
  assert.equal(converted.currency.toString(), 'EUR');
  assert.equal(converted.amountDecimal, '1111.104');
  assert.equal(m.convertAtRateF64(eur, 0.9).amountDecimal, '1111.104');
  // Same currency: exactly one; a nonunit rate throws instead of being ignored.
  assert.equal(m.convertAtRate(usd, '1').amountDecimal, '1234.56');
  assert.throws(() => m.convertAtRate(usd, '1.0000000000000000000000000001'), /exactly 1/);
  assert.throws(() => m.convertAtRate(eur, 0.9));
  // Canonical decimal-string scalars are exact; the F64 adapters take numbers.
  assert.equal(m.checkedMul('0.1').amountDecimal, '123.456');
  assert.equal(m.checkedDiv('4').amountDecimal, '308.64');
  assert.throws(() => m.checkedDiv('0'), /division by zero/);
  const subCent = new core.Money(1.2345, usd);
  assert.equal(subCent.amountDecimal, '1.2345');
});

test('core date integer widths match generated runtime types', () => {
  const start = core.createDate(2025, 1, 1);
  const end = core.createDate(2025, 1, 3);
  assert.ok(core.dateFromEpochDays(start) instanceof Int32Array);
  // Hosts subtract epoch days natively; there is no `calendarDays` static.
  assert.equal('calendarDays' in core.DayCount, false);
  assert.equal(end - start, 2);
});

test('core date inputs reject truncation, wrapping and non-finite epoch days', () => {
  for (const value of [257, 1.5, Number.NaN, Infinity, -Infinity]) {
    assert.throws(() => core.createDate(2025, value, 1));
    assert.throws(() => core.createDate(2025, 1, value));
  }
  assert.throws(() => core.createDate(2025.9, 1, 1));
  assert.throws(() => core.createDate(2 ** 32 + 2025, 1, 1));

  const dayCount = core.DayCount.act360();
  const context = new core.DayCountContext();
  const start = core.createDate(2025, 1, 1);
  const end = core.createDate(2025, 1, 3);
  try {
    for (const value of [Number.NaN, Infinity, -Infinity, 0.5, 2 ** 32, -(2 ** 32)]) {
      assert.throws(() => core.dateFromEpochDays(value));
      assert.throws(() => core.adjust(value, 'following', 'target2'));
      assert.throws(() => dayCount.yearFraction(value, end));
      assert.throws(() => dayCount.yearFraction(start, value));
      assert.throws(() => dayCount.signedYearFraction(value, end));
      assert.throws(() => dayCount.yearFraction(start, value, context));
      assert.throws(() => new core.DayCountContext(undefined, undefined, undefined, [value, end]));
      assert.throws(
        () => new core.DayCountContext(undefined, undefined, undefined, [start, value])
      );
    }
    for (const value of [-1, 252.5, 65536, 65788, Number.NaN, Infinity]) {
      assert.throws(
        () => new core.DayCountContext(undefined, undefined, value),
        (error) => error instanceof TypeError && error.kind === 'invalid_type'
      );
    }
    // A zero Bus/252 divisor is a whole number the Rust constructor rejects.
    assert.throws(
      () => new core.DayCountContext(undefined, undefined, 0),
      (error) => error.kind === 'validation' && /Invalid Bus\/252 basis/.test(error.message)
    );
    const validBasis = new core.DayCountContext(undefined, undefined, 252);
    assert.equal(validBasis.busBasis, 252);
    validBasis.free();
    assert.deepEqual([...core.dateFromEpochDays(start)], [2025, 1, 1]);
  } finally {
    context.free();
    dayCount.free();
  }
});

test('core matrix dimensions reject fractional, wrapped and non-finite numbers', () => {
  for (const value of [0, -1, 1.9, Number.NaN, Infinity, 2 ** 32 + 1]) {
    assert.throws(() => core.choleskyDecomposition([4], value));
    assert.throws(() => core.applyLowerTriangular([2], value, [4]));
  }
  assert.throws(() => core.choleskyDecomposition([], 65536));
  assert.deepEqual([...core.choleskyDecomposition([4], 1)], [2]);
  // The system dimension is `b.length`, as in Rust and Python.
  assert.deepEqual([...core.choleskySolve([2], [4])], [1]);
  assert.deepEqual([...core.applyLowerTriangular([2], 1, [4])], [8]);
});

test('core Cholesky solve rejects non-finite inputs and overflowing solutions', () => {
  for (const value of [Number.NaN, Infinity, -Infinity]) {
    assert.throws(() => core.choleskySolve([value], [1]));
    assert.throws(() => core.choleskySolve([1], [value]));
  }
  assert.throws(() => core.choleskySolve([1e-160], [1]));
  assert.deepEqual([...core.choleskySolve([2, NaN, 1, 3], [6, 12])], [1, 1]);
});

test('core correlation documents canonical missing-data and constant-series behavior', () => {
  assert.equal(core.correlation([], []), undefined);
  assert.equal(core.correlation([1], [2]), undefined);
  assert.equal(core.correlation([1, 1], [2, 3]), undefined);
  assert.throws(() => core.correlation([1, 2], [3]), /dimensions do not match/);
});

test('core ACT/ACT ICMA short-month rolls require a reference period', () => {
  const dayCount = core.DayCount.actActIsma();
  const context = new core.DayCountContext(null, core.Tenor.monthly().toString());
  for (const [year, month, day] of [
    [2025, 2, 28],
    [2024, 2, 29],
    [2025, 4, 30],
  ]) {
    const start = core.createDate(year, month, day);
    const end = core.createDate(year, month + 1, 31);
    assert.throws(() => dayCount.yearFraction(start, end, context), /coupon_period/);
    const reference = new core.DayCountContext(null, '1M', null, [start, end]);
    assert.ok(Math.abs(dayCount.yearFraction(start, end, reference) - 1 / 12) < 1e-12);
  }
});

test('wasm-bindgen handles expose free and conditional Symbol.dispose', () => {
  const usd = new core.Currency('USD');
  assert.equal(typeof usd.free, 'function');
  if (Symbol.dispose) {
    assert.equal(usd[Symbol.dispose], usd.free);
  }
  usd.free();
});

test('DiscountCurve uses canonical forward and accepts negative-rate curves directly', () => {
  const options = {
    id: 'CHF-OIS',
    baseDate: '2025-01-01',
    knots: [0, 1, 1, 1.002],
    interp: 'linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  };
  const curve = new core.DiscountCurve(options);
  try {
    assert.ok(curve.forward(0, 1) < 0);
    assert.equal(curve.forwardRate, undefined);
  } finally {
    curve.free();
  }
});

test('DiscountCurve accepts typed-array options and rejects unknown fields', () => {
  const options = {
    id: 'USD-OIS',
    baseDate: '2025-01-01',
    knots: new Float64Array([0, 1, 1, 0.99]),
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  };
  const curve = new core.DiscountCurve(options);
  try {
    assert.equal(curve.df(1), 0.99);
  } finally {
    curve.free();
  }
  assert.throws(
    () => new core.DiscountCurve({ ...options, interpolation: 'linear' }),
    /unknown field/
  );
});

test('DiscountCurve options are strict and require explicit interp, extrapolation, and dayCount', () => {
  const knots = new Float64Array([0, 1, 1, 0.98, 5, 0.88]);
  const curve = new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-01',
    knots,
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const explicit = new core.DiscountCurve(
    JSON.stringify({
      id: 'USD-OIS',
      baseDate: '2025-01-01',
      knots: [...knots],
      interp: 'monotone_convex',
      extrapolation: 'extend',
      dayCount: 'act_365f',
    })
  );
  assert.equal(curve.df(2.5), explicit.df(2.5));
  assert.throws(
    () =>
      new core.DiscountCurve({
        id: 'X',
        baseDate: '2025-01-01',
        knots,
        interp: 'monotone_convex',
        extrapolation: 'extend',
      }),
    /missing field `dayCount`/
  );
  for (const legacy of [{ validationMode: 'negative_rate_friendly' }, { forwardFloor: -0.01 }]) {
    assert.throws(
      () =>
        new core.DiscountCurve({
          id: 'X',
          baseDate: '2025-01-01',
          knots,
          interp: 'monotone_convex',
          extrapolation: 'extend',
          dayCount: 'act_365f',
          ...legacy,
        }),
      (error) => error.kind === 'validation' && /unknown field/.test(error.message)
    );
  }
  assert.throws(
    () =>
      new core.DiscountCurve({
        id: 'X',
        baseDate: '2025-01-01',
        knots,
        interp: 'monotone_convex',
        extrapolation: 'extend',
        dayCountt: 'act_360',
      }),
    (error) => error.kind === 'validation' && /unknown field `dayCountt`/.test(error.message)
  );
  assert.throws(() => new core.DiscountCurve('X', '2025-01-01', knots), /options/);
});

test('ForwardCurve options expose indexTenor', () => {
  const curve = new core.ForwardCurve({
    id: 'USD-SOFR',
    baseDate: '2025-01-01',
    knots: [0, 1, 1, Math.exp(-0.045)],
    dayCount: 'act_360',
    interp: 'log_linear',
    extrapolation: 'extend',
    indexTenor: '3M',
  });
  try {
    assert.equal(curve.indexTenor, '3M');
  } finally {
    curve.free();
  }
});

test('ForwardCurve options accept typed arrays', () => {
  const options = {
    id: 'USD-SOFR',
    baseDate: '2025-01-01',
    knots: new Float64Array([1, Math.exp(-0.045)]),
    dayCount: 'act_360',
    interp: 'log_linear',
    extrapolation: 'extend',
  };
  const curve = new core.ForwardCurve(options);
  try {
    assert.deepEqual([...curve.knots], [0, 1]);
    assert.ok(Math.abs(curve.df(1) - Math.exp(-0.045)) < 1e-15);
  } finally {
    curve.free();
  }
  assert.throws(
    () => new core.ForwardCurve({ ...options, interpolation: 'linear' }),
    /unknown field/
  );
});

test('core VolCube is a data-only artifact', () => {
  const cube = new core.VolCube(
    'NORMAL',
    [1],
    [2],
    [{ alpha: 0.01, beta: 0, rho: -0.2, nu: 0.4 }],
    [0.02]
  );
  assert.equal(cube.id, 'NORMAL');
  assert.equal(cube.interpolationMode, 'vol');
  for (const name of ['vol', 'volClamped', 'volNormal', 'volNormalClamped']) {
    assert.equal(name in cube, false, `obsolete core evaluator ${name} remains`);
  }
});

test('core VolCube takes SABR node objects only', () => {
  assert.throws(
    () => new core.VolCube('FLAT', [1], [2], [0.01, 0, -0.2, 0.4, 0], [0.02]),
    (error) => error.kind === 'validation' && /paramsRowMajor/.test(error.message)
  );
  const cube = new core.VolCube(
    'VALID-AFTER-REJECTION',
    [1],
    [2],
    [{ alpha: 0.01, beta: 0, rho: -0.2, nu: 0.4 }],
    [0.02]
  );
  try {
    assert.equal(cube.id, 'VALID-AFTER-REJECTION');
  } finally {
    cube.free();
  }
});

test('core.FxDeltaVolSurface constructs from 25-delta quotes', () => {
  const surface = new core.FxDeltaVolSurface(
    'EURUSD-VOL',
    'EUR/USD',
    [0.25, 0.5, 1.0],
    [0.1, 0.11, 0.12],
    [-0.01, -0.012, -0.015],
    [0.002, 0.0025, 0.003],
    {
      deltaConvention: 'forward_unadjusted',
      atmConvention: 'delta_neutral_straddle',
      butterflyConvention: 'smile',
    }
  );
  assert.equal(surface.id, 'EURUSD-VOL');
  assert.equal(surface.pair, 'EUR/USD');
  assert.equal(surface.expiries.length, 3);
});

test('core FX delta surfaces require all three quote conventions', () => {
  const fields = {
    deltaConvention: 'forward_unadjusted',
    atmConvention: 'delta_neutral_straddle',
    butterflyConvention: 'smile',
  };
  for (const key of Object.keys(fields)) {
    const partial = { ...fields };
    delete partial[key];
    assert.throws(
      () => new core.FxDeltaVolSurface('FX', 'EUR/USD', [1], [0.1], [0.01], [0.002], partial)
    );
  }
  assert.throws(() => new core.FxDeltaVolSurface('FX', 'EUR/USD', [1], [0.1], [0.01], [0.002]));
});

test('core FX delta surface validates options, currency pair, and absent wings', () => {
  const surface = new core.FxDeltaVolSurface(
    'EURUSD',
    [new core.Currency('EUR'), new core.Currency('USD')],
    [1],
    [0.1],
    [0],
    [0],
    {
      deltaConvention: 'forward_unadjusted',
      atmConvention: 'delta_neutral_straddle',
      butterflyConvention: 'smile',
    }
  );
  try {
    assert.equal(surface.pair, 'EUR/USD');
    assert.equal(surface.expiries.length, 1);
  } finally {
    surface.free();
  }
  assert.throws(
    () =>
      new core.FxDeltaVolSurface('EURUSD', 'EUR/USD', [1], [0.1], [0], [0], {
        deltaConvention: 'forward_unadjusted',
        atmConvention: 'delta_neutral_straddle',
        butterflyConvention: 'smile',
        rr10d: [],
        bf10d: [],
      })
  );
  assert.throws(
    () =>
      new core.FxDeltaVolSurface('EURUSD', 'EUR/USD', [1], [0.1], [0], [0], {
        deltaConvention: 'forward_unadjusted',
        atmConvention: 'delta_neutral_straddle',
        butterflyConvention: 'smile',
        rr10d: [0],
      })
  );
  assert.throws(
    () =>
      new core.FxDeltaVolSurface('EURUSD', 'EUR/USD', [1], [0.1], [0], [0], {
        deltaConvention: 'forward_unadjusted',
        atmConvention: 'delta_neutral_straddle',
        butterflyConvention: 'smile',
        unknownKey: true,
      })
  );
  assert.throws(
    () =>
      new core.FxDeltaVolSurface('EURUSD', 'EUR/EUR', [1], [0.1], [0], [0], {
        deltaConvention: 'forward_unadjusted',
        atmConvention: 'delta_neutral_straddle',
        butterflyConvention: 'smile',
      })
  );
});

test('core FX pair convention keeps the supplied order and explicit pip size', () => {
  const usdeur = new core.FxPairConvention('USD', 'EUR', 0.0001);
  assert.equal(usdeur.base.toString(), 'USD');
  assert.equal(usdeur.quote.toString(), 'EUR');
  const conv = new core.FxPairConvention('USD', 'JPY', 0.01);
  assert.equal(conv.pipSize, 0.01);
  assert.ok(Math.abs(conv.ratePoints(50) - 0.5) < 1e-12);
  assert.throws(() => new core.FxPairConvention('USD', 'USD', 0.0001), { kind: 'validation' });
  assert.throws(() => new core.FxPairConvention('EUR', 'USD', 0), { kind: 'validation' });
  assert.ok(Math.abs(core.invertFxRate(1.1) - 1 / 1.1) < 1e-12);
});

test('core.FxMatrix quote updates invalidate cached crosses', () => {
  for (const pinned of [false, true]) {
    const fx = new core.FxMatrix('USD');
    const policy = core.FxConversionPolicy.cashflowDate();
    const date = '2025-01-02';
    fx.setQuotes([['GBP', 'USD', 1.25]]);
    const setEurUsd = (rate) =>
      pinned
        ? fx.setQuoteOn('EUR', 'USD', date, policy, rate)
        : fx.setQuotes([['EUR', 'USD', rate]]);
    setEurUsd(1.1);
    assert.ok(
      Math.abs(fx.rate('EUR', 'GBP', date, core.FxConversionPolicy.cashflowDate()).rate - 0.88) <
        1e-12
    );
    setEurUsd(1.2);
    const result = fx.rate('EUR', 'GBP', date, core.FxConversionPolicy.cashflowDate());
    assert.ok(Math.abs(result.rate - 0.96) < 1e-12);
    assert.equal(result.triangulated, true);
    assert.ok(
      Math.abs(
        fx.rate('GBP', 'EUR', date, core.FxConversionPolicy.cashflowDate()).rate - 1 / 0.96
      ) < 1e-12
    );
    assert.equal(fx.rate('GBP', 'USD', date, core.FxConversionPolicy.cashflowDate()).rate, 1.25);
    assert.equal(fx.rate('GBP', 'USD', date, policy).rate, 1.25);
  }
});

test('core.Money.fromDecimalStr accepts exact fixed and scientific text', () => {
  for (const [text, expected, currency] of [
    ['12345678901234567890.12345', '12345678901234567890.12345', 'USD'],
    ['1.2345e3', '1234.5', 'EUR'],
    ['0.1e29', '10000000000000000000000000000', 'USD'],
    ['-7.9228162514264337593543950335e28', '-79228162514264337593543950335', 'USD'],
    ['0e999999', '0', 'USD'],
  ]) {
    const m = decimalMoney(text, currency);
    try {
      assert.equal(m.amountDecimal, expected);
      assert.equal(m.currency.toString(), currency);
    } finally {
      m.free();
    }
  }
  for (const [text, formatted] of [
    ['1.00e-27', '0.0000000000000000000000000010'],
    ['2000e-31', '0.0000000000000000000000000002'],
  ]) {
    const m = decimalMoney(text, 'USD');
    try {
      assert.equal(m.formatWith(28, false), formatted);
    } finally {
      m.free();
    }
  }
});

test('core.Money.fromDecimalStr rejects inexact amounts', () => {
  for (const text of [
    '1.24500000000000000000000000001',
    '1.23450000000000000000000000001e3',
    'NaN',
    '1e-29',
    '1e29',
    '1.23e-28',
  ]) {
    assert.throws(() => decimalMoney(text, 'USD'), /exactly representable/);
  }
  assert.throws(() => decimalMoney('1.0', 'NOPE'));
});

test('core.Money formatWith honours returned rounding modes', () => {
  for (const [mode, amount, expected] of [
    ['bankers', '1.245', 'USD 1.24'],
    ['bankers', '1.255', 'USD 1.26'],
    ['midpoint_away_from_zero', '-1.245', 'USD -1.25'],
    ['midpoint_away_from_zero', '1.241', 'USD 1.24'],
    ['toward_zero', '-1.259', 'USD -1.25'],
    ['floor', '-1.241', 'USD -1.25'],
    ['floor', '1.249', 'USD 1.24'],
    ['ceil', '1.241', 'USD 1.25'],
    ['ceil', '-1.249', 'USD -1.24'],
  ]) {
    const m = decimalMoney(amount, 'USD');
    try {
      assert.equal(m.formatWith(2, true, ',', mode), expected);
      assert.equal(m.amountDecimal, amount);
    } finally {
      m.free();
    }
  }
});

test('core.Money formatWith applies native defaults and JPY zero scale', () => {
  const usd = decimalMoney('1234.567', 'USD');
  try {
    assert.equal(usd.formatWith(), 'USD 1234.57');
    assert.equal(usd.formatWith(2, true, ','), 'USD 1,234.57');
  } finally {
    usd.free();
  }
  const jpy = decimalMoney('1.5', 'JPY');
  try {
    assert.equal(jpy.formatWith(0), 'JPY 2');
  } finally {
    jpy.free();
  }
});

test('core.Money formatWith rejects invalid options and still frees the handle', () => {
  const m = decimalMoney('1.245', 'USD');
  try {
    for (const decimals of [-1, 1.5, Number.NaN, Infinity, '2', 29, 1_000_001]) {
      assert.throws(
        () => m.formatWith(decimals),
        /decimals: expected a non-negative whole number|decimals: expected a number|precision/,
        `decimals=${decimals}`
      );
    }
    assert.throws(() => m.formatWith(2, true, ',,'), /single character/);
    assert.throws(() => m.formatWith(2, true, ',', 'half_up'));
  } finally {
    m.free();
  }
});

test('core.Money round requires an explicit scale and mode (record 012 #8)', () => {
  const table = {
    bankers: ['2', '-2'],
    midpoint_away_from_zero: ['3', '-3'],
    toward_zero: ['2', '-2'],
    floor: ['2', '-3'],
    ceil: ['3', '-2'],
  };
  const half = decimalMoney('2.5', 'USD');
  const minusHalf = decimalMoney('-2.5', 'USD');
  const tiny = decimalMoney('0.001', 'USD');
  try {
    for (const [mode, [up, down]] of Object.entries(table)) {
      const a = half.round(0, mode);
      const b = minusHalf.round(0, mode);
      try {
        assert.equal(a.formatWith(0, false), up, mode);
        assert.equal(b.formatWith(0, false), down, mode);
      } finally {
        a.free();
        b.free();
      }
    }
    const zero = tiny.round(2, 'bankers');
    try {
      assert.equal(zero.formatWith(2, false), '0.00');
    } finally {
      zero.free();
    }
    for (const scale of [-1, 1.5, '2']) {
      assert.throws(() => half.round(scale, 'bankers'), TypeError, `scale=${scale}`);
    }
    assert.throws(() => half.round(29, 'bankers'), /0\.\.=28/);
    assert.throws(() => half.round(2, 'away_from_zero'));
    assert.throws(() => half.round(2));
  } finally {
    half.free();
    minusHalf.free();
    tiny.free();
  }
});

test('core.FinstackConfig selects no rounding mode or ingest scale by default', () => {
  const cfg = new core.FinstackConfig();
  try {
    assert.equal(cfg.roundingMode, undefined);
    assert.equal(cfg.ingestScale('USD'), undefined);
    const scaled = cfg.withIngestScale('USD', 2);
    try {
      assert.equal(scaled.ingestScale('USD'), 2);
      assert.equal(cfg.ingestScale('USD'), undefined);
    } finally {
      scaled.free();
    }
  } finally {
    cfg.free();
  }
});

test('core.FxMatrix rate returns FxRateResult with rate/triangulated getters', () => {
  const fx = new core.FxMatrix(null);
  const policy = core.FxConversionPolicy.cashflowDate();
  fx.setQuoteOn('EUR', 'USD', '2025-01-15', policy, 1.1);
  const result = fx.rate('EUR', 'USD', '2025-01-15', policy);
  assert.equal(typeof result.rate, 'number');
  assert.equal(result.rate, 1.1);
  assert.equal(typeof result.triangulated, 'boolean');
  assert.equal(result.triangulated, false);
  const reused = fx.rate('EUR', 'USD', '2025-01-15', policy);
  assert.equal(reused.rate, 1.1);
  assert.match(policy.toString(), /cashflow/i);
});

test('FxMatrix exposes the atomic batch setter without a singleton alias', () => {
  assert.equal('setQuote' in core.FxMatrix.prototype, false);
  const fx = new core.FxMatrix(null);
  fx.setQuotes([['EUR', 'USD', 1.1]]);
  assert.equal(
    fx.rate('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    1.1
  );
});

test('FxMatrix with no pivot uses reciprocal quotes and requires an explicit pivot for crosses', () => {
  const fx = new core.FxMatrix(null);
  const policy = core.FxConversionPolicy.cashflowDate();
  fx.setQuotes([
    ['EUR', 'USD', 1.1],
    ['GBP', 'USD', 1.25],
  ]);
  assert.equal(fx.rate('USD', 'EUR', '2025-01-02', policy).rate, 1 / 1.1);
  assert.throws(() => fx.rate('EUR', 'GBP', '2025-01-02', policy));
});

test('applyLowerTriangularMany transforms non-square draws in row-major order', () => {
  const factor = new Float64Array([2, 999, 1, 3]);
  const draws = new Float64Array([1, 2, -1, 1, 0.5, 0]);
  assert.deepEqual([...core.applyLowerTriangularMany(factor, 2, draws)], [2, 7, -2, 2, 1, 0.5]);
  assert.throws(() => core.applyLowerTriangularMany(factor, 2, [1, 2, 3]), /row/);
});
