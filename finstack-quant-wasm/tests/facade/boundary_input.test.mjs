/**
 * Arguments are converted strictly at the WASM boundary: a wrong type throws a
 * `TypeError` with `kind: "invalid_type"` (never a trap, a coercion or a
 * leak), and structured inputs accept a JSON string or the equivalent plain
 * object, with the Rust types' unknown-field checks applied either way.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, {
  analytics,
  core,
  models,
  portfolio,
  scenarios,
  statements,
  statements_analytics,
  valuations,
} from '../../index.js';

const wasm = await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const golden = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/golden/data/pricing/quantlib/fx_barrier_option/eurusd_up_out_call_3m_quantlib.json',
      import.meta.url
    )
  )
);
const AS_OF = golden.metadata.valuation_date;
const MODEL = golden.model;
const { priceInstrument } = valuations.instruments;

/** A valuation without its wall-clock `meta.timestamp`. */
function stable(result) {
  return { ...result, meta: { ...result.meta, timestamp: null } };
}

function invalidType(label) {
  return (error) => {
    assert.ok(error instanceof TypeError, `expected TypeError, got ${error}`);
    assert.equal(error.kind, 'invalid_type');
    assert.ok(error.message.startsWith(`${label}: `), error.message);
    return true;
  };
}

test('non-string scalar arguments throw TypeError instead of trapping', () => {
  assert.throws(() => new core.Currency({}), invalidType('code'));
  assert.throws(() => new core.Currency(840), invalidType('code'));
  assert.equal(new core.Currency('EUR').toString(), 'EUR');
});

test('epoch-day arguments reject ISO strings, fractions and NaN', () => {
  const dc = core.DayCount.act360();
  const start = core.createDate(2025, 1, 15);
  const end = core.createDate(2025, 4, 15);
  assert.equal(dc.yearFraction(start, end), 0.25);
  assert.throws(() => dc.yearFraction('2025-01-15', end), invalidType('startEpochDays'));
  assert.throws(() => dc.yearFraction(start, end + 0.5), invalidType('endEpochDays'));
  assert.throws(() => dc.yearFraction(Number.NaN, end), invalidType('startEpochDays'));
  assert.throws(() => dc.yearFraction(true, end), invalidType('startEpochDays'));
});

test('date arguments take YYYY-MM-DD only and never drop a time or offset', () => {
  // Local midnight on 31 March 2025 in Tokyo is 30 March in UTC, so keeping
  // only the date part of toISOString() would move the curve back a day.
  const tokyoMidnight = new Date('2025-03-31T00:00:00+09:00').toISOString();
  assert.equal(tokyoMidnight, '2025-03-30T15:00:00.000Z');
  for (const text of [tokyoMidnight, '2025-03-31T00:00:00+09:00', '20250331', '2025-W14-1']) {
    const rejected = (error) =>
      error.kind === 'validation' && error.message.includes(`Invalid date '${text}'`);
    assert.throws(() => core.DiscountCurve.flat('USD-OIS', text, 0.04, 'act_365f'), rejected);
    assert.throws(
      () => priceInstrument(golden.instrument, golden.market.data, text, MODEL),
      rejected
    );
  }
  const curve = core.DiscountCurve.flat('USD-OIS', '2025-03-31', 0.04, 'act_365f');
  assert.equal(curve.baseDate, '2025-03-31');
  curve.free();
});

test('structured inputs accept a JSON string or the same plain object', () => {
  const fromText = priceInstrument(
    JSON.stringify(golden.instrument),
    JSON.stringify(golden.market.data),
    AS_OF,
    MODEL
  );
  const fromObjects = priceInstrument(
    structuredClone(golden.instrument),
    structuredClone(golden.market.data),
    AS_OF,
    MODEL
  );
  assert.deepEqual(stable(fromObjects), stable(fromText));
  assert.ok(Math.abs(fromText.value.amount - golden.expected.npv) < 1e-6);
});

test('plain-object inputs keep the Rust unknown-field checks', () => {
  const instrument = structuredClone(golden.instrument);
  instrument.instrument.spec.not_a_field = 1;
  assert.throws(
    () => priceInstrument(instrument, golden.market.data, AS_OF, MODEL),
    (error) => error.kind === 'validation' && /not_a_field/.test(error.message)
  );
});

test('structured inputs reject values JSON cannot represent', () => {
  const nan = structuredClone(golden.instrument);
  nan.instrument.spec.strike = Number.NaN;
  assert.throws(
    () => priceInstrument(nan, golden.market.data, AS_OF, MODEL),
    invalidType('instrumentJson')
  );
  const handle = new core.Currency('USD');
  assert.throws(
    () => priceInstrument(handle, golden.market.data, AS_OF, MODEL),
    invalidType('instrumentJson')
  );
  const nested = structuredClone(golden.instrument);
  nested.instrument.spec.notional.currency = handle;
  assert.throws(
    () => priceInstrument(nested, golden.market.data, AS_OF, MODEL),
    invalidType('instrumentJson')
  );
  assert.throws(
    () => priceInstrument(golden.instrument, golden.market.data, AS_OF, MODEL, ['npv', 7]),
    invalidType('metrics[1]')
  );
  assert.throws(
    () => priceInstrument(42, golden.market.data, AS_OF),
    invalidType('instrumentJson')
  );
  assert.throws(
    () => priceInstrument(golden.instrument, golden.market.data, 20260430),
    invalidType('asOf')
  );
});

test('typed arrays become JSON arrays and BigInt values are rejected', () => {
  const market = structuredClone(golden.market.data);
  const surface = market.surfaces.find((s) => Array.isArray(s.expiries));
  assert.ok(surface, 'golden market carries a gridded vol surface');
  const plain = priceInstrument(golden.instrument, market, AS_OF, MODEL);
  surface.expiries = Float64Array.from(surface.expiries);
  const typed = priceInstrument(golden.instrument, market, AS_OF, MODEL);
  assert.deepEqual(stable(typed), stable(plain));

  const bigintMarket = structuredClone(golden.market.data);
  bigintMarket.fx.config.cache_capacity = 256n;
  assert.throws(
    () => priceInstrument(golden.instrument, bigintMarket, AS_OF, MODEL),
    invalidType('marketJson')
  );
});

test('rejected arguments do not grow linear memory or poison the instance', () => {
  const run = () => {
    for (let i = 0; i < 2000; i += 1) {
      assert.throws(() => new core.Currency({}));
      assert.throws(() => priceInstrument(i, '{}', AS_OF));
    }
  };
  run();
  const before = wasm.memory.buffer.byteLength;
  run();
  assert.equal(wasm.memory.buffer.byteLength, before);
  assert.equal(new core.Currency('USD').toString(), 'USD');
});

test('narrow integers reject out-of-range values instead of wrapping', () => {
  assert.throws(() => core.createDate(2025, 257, 1), invalidType('month'));
  assert.throws(() => core.createDate(2025, 1.9, 15), invalidType('month'));
  assert.throws(() => core.createDate('2025', 1, 1), invalidType('year'));
  assert.throws(() => new core.DayCountContext(null, null, 65_788), invalidType('busBasis'));
  assert.deepEqual(Array.from(core.dateFromEpochDays(core.createDate(2025, 1, 15))), [2025, 1, 15]);
});

test('booleans are not coerced by truthiness', () => {
  assert.equal(models.vanillaExpiryPayoff(110, 100, true), 10);
  assert.equal(models.vanillaExpiryPayoff(110, 100, false), 0);
  assert.throws(() => models.vanillaExpiryPayoff(110, 100), invalidType('isCall'));
  assert.throws(() => models.vanillaExpiryPayoff(110, 100, 'true'), invalidType('isCall'));
  assert.throws(() => models.vanillaExpiryPayoff(110, 100, 1), invalidType('isCall'));
});

test('counts reject negatives, fractions and oversized values before Rust sizes anything', () => {
  const cos = {
    spot: 100,
    strike: 100,
    rate: 0.05,
    dividend_yield: 0,
    time_to_expiry: 1,
    option_type: 'call',
  };
  // The optional expansion count travels separately from the model inputs.
  const badCount = /config|initial_terms/;
  const bsCos = (nTerms) =>
    models.bsCosPrice(
      { ...cos, volatility: 0.2 },
      { initial_terms: nTerms, initial_l: 10, price_abs_tol: 1e-8 }
    );
  assert.ok(bsCos(256) > 0);
  assert.throws(() => bsCos(-1), badCount);
  assert.throws(() => bsCos(2.5), badCount);
  assert.throws(() => bsCos(1_000_000), /initial_terms/);
  // The other COS kernels share the count check (audit finding F128).
  for (const price of [
    (nTerms) =>
      models.vgCosPrice({ ...cos }, 0.2, -0.14, 0.2, {
        initial_terms: nTerms,
        initial_l: 10,
        price_abs_tol: 1e-8,
      }),
    (nTerms) =>
      models.mertonJumpCosPrice({ ...cos }, 0.2, -0.1, 0.15, 0.5, {
        initial_terms: nTerms,
        initial_l: 10,
        price_abs_tol: 1e-8,
      }),
  ]) {
    assert.ok(price(256) > 0);
    for (const bad of [-1, 2.5, 2 ** 53]) assert.throws(() => price(bad), badCount);
    assert.throws(() => price(1_000_000), /initial_terms/);
  }
});

test('u64 seeds accept safe integers or decimal strings and reject wrapping', () => {
  const model = new models.credit.MertonModel(100, 0.2, 80, 0.05);
  const paths = (seed) => model.simulatePaths(2, 2, 1, seed, false).toJson();
  assert.equal(paths('7'), paths(7));
  assert.notEqual(paths('18446744073709551615'), paths(7));
  for (const seed of [-1, '-1', '07', '7.0', '', '18446744073709551616', 7n, 2 ** 53, null])
    assert.throws(() => paths(seed), invalidType('seed'));
  assert.throws(() => model.simulatePaths(2, 2, 1, '7', 'no'), invalidType('antithetic'));
});

test('scenario priority uses the canonical integer contract', () => {
  assert.equal(scenarios.parseScenarioSpec({ id: 'x', operations: [], priority: 3 }).priority, 3);
  assert.throws(
    () => scenarios.parseScenarioSpec({ id: 'x', operations: [], priority: 1.5 }),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => scenarios.parseScenarioSpec({ id: 'x', operations: [], priority: 2 ** 31 }),
    (error) => error.kind === 'validation'
  );
});

test('string arrays must be arrays of strings (portfolio metrics)', () => {
  const spec = {
    id: 'empty',
    name: 'Empty',
    base_currency: 'USD',
    as_of: AS_OF,
    entities: {},
    positions: [],
  };
  assert.equal(
    typeof portfolio.valuePortfolio(
      portfolio.Portfolio.fromSpec(spec),
      core.MarketContext.fromJson(golden.market.data),
      false,
      []
    ),
    'object'
  );
  for (const bad of ['dv01', 5, {}, new Set(['theta'])]) {
    assert.throws(
      () =>
        portfolio.valuePortfolio(
          portfolio.Portfolio.fromSpec(spec),
          core.MarketContext.fromJson(golden.market.data),
          false,
          bad
        ),
      invalidType('metrics')
    );
  }
});

test('Rust types reject unknown keys and non-finite numbers in object inputs', () => {
  const options = {
    id: 'F',
    baseDate: '2025-01-01',
    knots: [0, 1, 1, 0.9656054162575665],
    dayCount: 'act_360',
    interp: 'log_linear',
    extrapolation: 'extend',
  };
  assert.equal(new core.ForwardCurve(options).id, 'F');
  assert.equal(
    new core.ForwardCurve({ ...options, knots: Float64Array.from(options.knots) }).id,
    'F'
  );
  assert.throws(
    () => new core.ForwardCurve({ ...options, dayCont: 'act_360' }),
    (error) => error.kind === 'validation' && /dayCont/.test(error.message)
  );
  assert.throws(
    () =>
      valuations.instruments.FxForward.fromJson(
        valuations.instruments.instrumentEnvelopeFromSpec('fx_forward', {
          contract_rate: Number.NaN,
        })
      ),
    invalidType('spec')
  );
});

test('producer results feed consumers directly as objects', () => {
  const model = {
    id: 'm',
    periods: {
      calendar: 'gregorian',
      periods: [{ id: '2025Q1', start: '2025-01-01', end: '2025-04-01', is_actual: false }],
    },
    nodes: {
      revenue: { node_id: 'revenue', node_type: 'value', values: { '2025Q1': 100 } },
    },
    schema_version: 1,
  };
  const results = new statements.Evaluator().evaluate(model);
  assert.deepEqual(
    statements_analytics.creditAssessment(results, '2025Q1'),
    statements_analytics.creditAssessment(JSON.stringify(results), '2025Q1')
  );
});

test('typed model parameters keep deny_unknown_fields (sviImpliedVol)', () => {
  const params = { a: 0.02, b: 0.1, rho: -0.3, m: 0.0, sigma: 0.2 };
  assert.ok(models.volatility.sviImpliedVol(params, 0, 1) > 0);
  assert.throws(
    () => models.volatility.sviImpliedVol({ ...params, sigmma: 0.2 }, 0, 1),
    (error) => error.kind === 'validation' && /sigmma/.test(error.message)
  );
});

test('capacities reject negative and fractional values instead of wrapping', () => {
  new portfolio.InstrumentArtifactCache(8).free();
  assert.throws(() => new portfolio.InstrumentArtifactCache(-1), invalidType('capacity'));
  assert.throws(() => new portfolio.InstrumentArtifactCache(1.5), invalidType('capacity'));
});

test('numbers are not coerced by ToNumber (F372)', () => {
  const market = {
    spot: 100,
    strike: 100,
    rate: 0.05,
    dividend_yield: 0,
    volatility: 0.2,
    time_to_expiry: 1,
    option_type: 'call',
  };
  assert.ok(Math.abs(models.bsPrice(market) - 10.4506) < 1e-4);
  for (const invalid of [
    { ...market, rate: null },
    { ...market, spot: '100' },
    { ...market, volatility: [0.2] },
    { ...market, time_to_expiry: 1n },
    { ...market, time_to_expiry: undefined },
    { ...market, time_to_expiry: Number.NaN },
    { ...market, option_type: true },
  ]) {
    assert.throws(() => models.bsPrice(invalid));
  }
  assert.throws(() => models.bsPrice(100), invalidType('market'));
});

test('number arrays must be arrays of numbers or Float64Array', () => {
  const returns = [0.01, -0.02, 0.015, 0.003];
  assert.equal(
    analytics.sharpe(returns, 0, 252),
    analytics.sharpe(Float64Array.from(returns), 0, 252)
  );
  assert.equal(core.mean([1, 2, 3]), 2);
  assert.throws(() => analytics.sharpe('0.01,0.02'), invalidType('returns'));
  assert.throws(() => analytics.sharpe({}), invalidType('returns'));
  assert.throws(() => analytics.sharpe(null), invalidType('returns'));
  assert.throws(() => core.mean('abc'), invalidType('data'));
  assert.throws(() => core.mean([1, '2', 3]), invalidType('data[1]'));
  // eslint-disable-next-line no-sparse-arrays -- a hole is not a number
  assert.throws(() => core.mean([1, , 3]), invalidType('data[1]'));

  assert.throws(() => core.mean([1, new Number(2)]), invalidType('data[1]'));
  assert.throws(() => core.mean([1, Number.NaN]), /finite/);
  assert.throws(() => core.mean([1, Number.POSITIVE_INFINITY]), /finite/);
  assert.equal(core.finiteCount([1, Number.NaN, Number.POSITIVE_INFINITY]), 1);
});

test('analytics numeric policy inputs reject omission, null and wrong types', () => {
  const returns = [0.01, -0.02, 0.015, 0.003];
  const byDefault = analytics.sharpe(returns, 0, 252);
  assert.throws(() => analytics.sharpe(returns), invalidType('riskFreeRate'));
  assert.throws(() => analytics.sharpe(returns, null, null), invalidType('riskFreeRate'));
  assert.throws(() => analytics.sharpe(returns, undefined, undefined), invalidType('riskFreeRate'));
  assert.notEqual(analytics.sharpe(returns, 0.02, 252), byDefault);
  assert.throws(() => analytics.sharpe(returns, '0.02'), invalidType('riskFreeRate'));
  assert.throws(() => analytics.sharpe(returns, 0, true), invalidType('periodsPerYear'));
});

test('class methods and constructors check numbers too', () => {
  const usd = new core.Currency('USD');
  const money = new core.Money(10, usd);
  assert.equal(money.checkedMulF64(2.5).amount, 25);
  assert.throws(() => money.checkedMulF64('2'), invalidType('factor'));
  assert.throws(() => money.checkedMulF64(null), invalidType('factor'));
  assert.throws(() => new core.Money('10', usd), invalidType('amount'));
});
