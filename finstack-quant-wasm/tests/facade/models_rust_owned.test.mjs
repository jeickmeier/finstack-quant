/**
 * Closed-form, Monte Carlo and SABR behaviour owned by Rust (WASM-audit slice S15).
 *
 * The same cases are asserted for Python in
 * `finstack-quant-py/tests/models/test_closed_form_rust_owned.py`.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const kind = (expected, pattern) => (error) => {
  assert.ok(error instanceof Error, `expected an Error, got ${typeof error}: ${error}`);
  assert.equal(error.kind, expected, `kind of: ${error.message}`);
  if (pattern) assert.match(error.message, pattern);
  return true;
};

const controls = {
  max_vol: 5,
  vol_tol: 1e-14,
  max_iterations: 150,
  price_abs_tol: 0,
  price_rel_tol: 1e-9,
};

test('analytic Asian prices use every tied fixing and discount only at payment', () => {
  const params = {
    strike: 90,
    option_type: 'call',
    averaging: 'arithmetic',
    volatility: 0.2,
    payment_time: 1.5,
    payment_df: 0.95,
    observed_fixings: [100],
    projected_fixings: [
      { time: 1, forward: 70 },
      { time: 1, forward: 100 },
    ],
  };
  // Tied projections share a draw. This ATM premium is 0.95 × (170/3) × erf(0.2/√8).
  const price = models.asianOptionPrice(params);
  assert.ok(Math.abs(price - 4.288130480160119) < 1e-12);
  assert.equal(models.asianOptionPrice(JSON.stringify(params)), price);
  const oldMarket = {
    spot: 100,
    strike: 100,
    rate: 0.03,
    dividend_yield: 0,
    volatility: 0.2,
    time_to_expiry: 1,
    option_type: 'call',
  };
  assert.throws(() => models.asianOptionPrice(oldMarket), kind('validation'));
  assert.throws(() => models.asianOptionPrice(oldMarket, 12, 'geometric'), kind('invalid_type'));
  const positional = Object.values(params);
  const positionalRows = {
    ...params,
    projected_fixings: params.projected_fixings.map(Object.values),
  };
  for (const malformed of [positional, positionalRows]) {
    assert.throws(() => models.asianOptionPrice(malformed), kind('validation'));
    assert.throws(() => models.asianOptionPrice(JSON.stringify(malformed)), kind('validation'));
  }
  for (const key of Object.keys(params)) {
    const incomplete = { ...params };
    delete incomplete[key];
    assert.throws(() => models.asianOptionPrice(incomplete), kind('validation'));
  }
  for (const changes of [
    { num_fixings: 2 },
    { averaging: 'Arithmetic' },
    { option_type: 'CALL' },
    { volatility: true },
    { observed_fixings: [false] },
    { projected_fixings: [{ time: 1, forward: true }] },
    { projected_fixings: [{ time: 1, forward: 100, weight: 2 }] },
    { payment_time: 0.5 },
    { payment_df: 0 },
    { projected_fixings: [{ time: 0, forward: 100 }] },
    {
      projected_fixings: [
        { time: 1, forward: 100 },
        { time: 0.5, forward: 90 },
      ],
    },
    { projected_fixings: [], observed_fixings: [] },
  ]) {
    assert.throws(() => models.asianOptionPrice({ ...params, ...changes }), kind('validation'));
  }
  const json = JSON.stringify(params);
  for (const duplicate of [
    json.replace('"strike":90', '"strike":80,"strike":90'),
    json.replace('"forward":70', '"forward":80,"forward":70'),
  ]) {
    assert.throws(() => models.asianOptionPrice(duplicate), kind('validation'));
  }
  assert.throws(() => models.asianOptionPrice(params, 2), kind('invalid_type'));
  assert.throws(
    () => models.asianOptionPrice({ ...params, payment_df: Infinity }),
    kind('invalid_type')
  );
  assert.throws(
    () => models.asianOptionPrice({ ...params, observed_fixings: [NaN] }),
    kind('invalid_type')
  );
  assert.throws(
    () =>
      models.asianOptionPrice({
        ...params,
        observed_fixings: [Number.MAX_VALUE],
        projected_fixings: [],
        payment_df: 2,
      }),
    kind('computation')
  );
});

test('small deviations preserve forward moneyness', () => {
  const market = {
    spot: 100,
    strike: 110,
    rate: 0.09531017980432487,
    dividend_yield: 0,
    time_to_expiry: 1,
    volatility: 1e-18,
    option_type: 'call',
  };
  assert.ok(Math.abs(models.bsPrice(market) / 5.427313463753996e-16 - 1) < 1e-12);
  assert.ok(Math.abs(models.bsGreeks(market).delta - 0.9999999713956966) < 1e-14);
});

test('Black-76 inversion includes the repriced upper endpoint', () => {
  const model = { kind: 'black76', forward: 100, strike: 108, expiry: 1, is_call: true };
  const price = models.black76Price(100, 108, 0.2, 1, true);
  const iv = models.impliedVol(model, price, { ...controls, max_vol: 0.2 });
  assert.ok(Math.abs(iv - 0.2) < 1e-12);
});

test('Black-76 prices and inverts an undiscounted premium with explicit controls', () => {
  const model = { kind: 'black76', forward: 100, strike: 100, expiry: 1, is_call: true };
  const price = models.black76Price(100, 100, 0.2, 1, true);
  assert.ok(Math.abs(price - 7.9655674554058) < 1e-10);
  assert.ok(Math.abs(models.impliedVol(model, price, controls) - 0.2) < 1e-9);
  assert.throws(() =>
    models.optionCalculation({ model: { ...model, df: 0.95 }, solve: { kind: 'price', vol: 0.2 } })
  );
  assert.throws(() => models.optionCalculation({ model, solve: { kind: 'implied_vol', price } }));
  assert.throws(() => models.impliedVol(model, price, { ...controls, max_iterations: 0 }));
  assert.throws(() => models.impliedVol({ ...model, forward: 1, strike: 1e-20 }, 1, controls));
});

test('small time values and shifted forward options round trip', () => {
  const model = { kind: 'bachelier', forward: 100, strike: 108, expiry: 1, is_call: true };
  assert.ok(Math.abs(models.impliedVol(model, 7.550262411946499e-17, controls) - 1) < 1e-8);
  for (const level of [0, 1e16]) {
    const atm = { ...model, forward: level, strike: level };
    assert.ok(Math.abs(models.impliedVol(atm, 1, controls) - Math.sqrt(2 * Math.PI)) < 1e-9);
  }
  const shifted = { ...model, kind: 'shifted_black', forward: -0.005, strike: 0.001, shift: 0.03 };
  const price = models.blackShiftedPrice(-0.005, 0.001, 0.3, 1, 0.03, true);
  const solved = models.optionCalculation({
    model: shifted,
    solve: { kind: 'implied_vol', price, controls },
  });
  assert.ok(Math.abs(solved.vol - 0.3) < 1e-9);
  assert.deepEqual(solved.greeks, {
    kind: 'forward',
    ...models.blackShiftedGreeks(-0.005, 0.001, solved.vol, 1, 0.03, true),
  });
});

test('forward kernels reject out-of-domain inputs in Rust', () => {
  assert.throws(
    () => models.black76Price(100, 100, -0.2, 1, true),
    kind('validation', /Invalid Black-76 vol: must be finite and non-negative/)
  );
  assert.throws(
    () => models.bachelierPrice(0.03, 0.03, -0.0075, 1, true),
    kind('validation', /Invalid Bachelier normal_vol: must be finite and non-negative/)
  );
  assert.throws(
    () => models.blackShiftedPrice(-0.005, -0.02, 0.25, 1, 0.01, false),
    kind('validation', /Invalid shifted Black strike \+ shift: must be finite and positive/)
  );
  assert.throws(
    () => models.blackShiftedGreeks(-0.02, 0.01, 0.25, 1, 0.01, true),
    kind('validation', /Invalid shifted Black forward \+ shift: must be finite and positive/)
  );
});

test('forward Greeks are the Rust ForwardGreeks object', () => {
  const g = models.black76Greeks(100, 100, 0.2, 1, false);
  assert.deepEqual(Object.keys(g).sort(), ['delta', 'gamma', 'vega']);
  assert.ok(g.delta > -0.5 && g.delta < -0.4);
  assert.ok(Math.abs(models.bachelierGreeks(0.03, 0.03, 0.0075, 1, true).delta - 0.5) < 1e-12);
});

const heston = { v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 };
test('zero-volatility ATM has no Greek bundle and the Bachelier bump remains priced', () => {
  const forward = 0.010000000000000002;
  assert.equal(models.blackShiftedGreeks(forward, 0.01, 0, 1, 0.03, true), null);
  assert.equal(models.blackShiftedPrice(forward, 0.01, 0, 1, 0.03, true), forward - 0.01);
  const price = models.bachelierPrice(0.03, 0.03, 1e-4, 1, true);
  assert.ok(Math.abs(price * 100e6 * 5 - 19947.114020071636) < 1e-6);
});

const hestonContract = (optionType, dividendYield = 0) =>
  models.optionContractParams({
    spot: 100,
    strike: 100,
    rate: 0.05,
    dividend_yield: dividendYield,
    time_to_expiry: 1,
    option_type: optionType,
  });

test('Fourier Heston delegates typed contracts and variance dynamics to Rust', () => {
  const dynamics = models.hestonParams(heston);
  assert.equal(models.hestonParamsSatisfiesFeller(dynamics), true);
  const call = models.hestonPrice(hestonContract('call', 0.02), dynamics);
  const put = models.hestonPrice(hestonContract('put', 0.02), dynamics);
  const parity = call - put - (100 * Math.exp(-0.02) - 100 * Math.exp(-0.05));
  assert.ok(Math.abs(parity) < 1e-8, `parity residual ${parity}`);
  assert.throws(() => models.hestonPrice(hestonContract('call'), { ...dynamics, r: 0.05 }));
  const contract = hestonContract('put');
  const missingSide = { ...contract };
  delete missingSide.option_type;
  assert.throws(() => models.hestonPrice(missingSide, dynamics), /option_type/);
  assert.equal(
    models.hestonPrice({ ...contract, spot: 2 ** 54, strike: 1, time_to_expiry: 0 }, dynamics),
    0
  );
  assert.throws(
    () => models.hestonPrice({ ...contract, time_to_expiry: 1e-100 }, dynamics),
    kind('computation', /cutoff/)
  );
});

test('Heston prices zero opening variance and zero vol-of-vol', () => {
  const contract = hestonContract('call', 0.02);
  const dynamics = models.hestonParams({ ...heston, v0: 0, vol_of_vol: 0 });
  const volatility = Math.sqrt(0.04 * (1 + Math.expm1(-2) / 2));
  const expected = models.bsPrice({ ...contract, volatility });
  assert.ok(Math.abs(models.hestonPrice(contract, dynamics) - expected) < 1e-12);
  const { estimate: est } = models.monteCarlo.priceHeston(contract, dynamics, {
    num_paths: 4096,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
    seed: '7',
  });
  assert.ok(Math.abs(Number(est.mean.amount) - expected) < 5 * est.stderr);
});

test('one-step Heston preserves the forward with tiny positive vol-of-vol', () => {
  const contract = { ...hestonContract('call'), rate: 0, time_to_expiry: 1 / 12 };
  const dynamics = { ...heston, v0: 0.09, theta: 0.01, vol_of_vol: 0.00001 };
  const controls = {
    num_paths: 8192,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
    seed: '7',
  };
  const { estimate: call } = models.monteCarlo.priceHeston(contract, dynamics, controls);
  const { estimate: put } = models.monteCarlo.priceHeston(
    { ...contract, option_type: 'put' },
    dynamics,
    controls
  );
  const difference = Number(call.mean.amount) - Number(put.mean.amount);
  assert.ok(Math.abs(difference) <= 5 * (call.stderr + put.stderr), `call minus put ${difference}`);
});

test('priceHeston defaults numPaths and seed from the Rust registry and returns a MonteCarloResult with MoneyEstimate', () => {
  const contract = hestonContract('call');
  assert.throws(() => models.monteCarlo.priceHeston(contract, heston));
  assert.throws(() => models.monteCarlo.priceHeston(contract, heston, { num_steps: 1 }));
  const { estimate: est } = models.monteCarlo.priceHeston(contract, heston, {
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
  });
  assert.equal(est.num_paths, 100000);
  assert.equal(typeof est.mean.amount, 'string');
  assert.equal(est.mean.currency, 'USD');
  assert.equal(est.ci_95.length, 2);
  for (const key of ['currency', 'ci_lower', 'ci_upper', 'relative_stderr']) {
    assert.equal(key in est, false, `${key} is not a MoneyEstimate field`);
  }
  // The registry seed is fixed, so the default run is reproducible.
  const { estimate: again } = models.monteCarlo.priceHeston(contract, heston, {
    num_paths: null,
    seed: null,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
  });
  assert.deepEqual(again, est);
  const { estimate: explicit } = models.monteCarlo.priceHeston(hestonContract('put'), heston, {
    num_paths: 500,
    seed: '7',
    time_grid: { type: 'uniform', expiry: 1, num_steps: 4 },
  });
  assert.equal(explicit.num_paths, 500);
});

test('SabrSmile single-strike vol and arbitrage verdict come from Rust', () => {
  const params = new models.volatility.SabrParameters(0.2, 0.5, 0.3, -0.2);
  const smile = new models.volatility.SabrSmile(params, 100, 1, 'black_lognormal');
  const strikes = [80, 90, 100, 110, 120];
  assert.deepEqual(
    strikes.map((k) => smile.impliedVol(k)),
    Array.from(smile.generateSmile(strikes))
  );
  assert.deepEqual(smile.validateNoArbitrage(strikes, 0), {
    vol_surface_id: 'sabr-smile',
    status: 'passed',
    violations: [],
    calendar_coverage_gaps: [],
    counts_by_type: {},
    coverage: [
      ['premium_bounds', 5],
      ['vertical_spreads', 5],
      ['convexity', 4],
    ].map(([check, count]) => ({
      check,
      evaluated: count,
      required: count,
      breaches: 0,
      status: 'passed',
    })),
  });
  assert.equal('arbitrageDiagnostics' in smile, false);
  smile.free();
  params.free();
});

test('SabrCalibrator.withShift accepts explicit displacements and rejects strings and booleans', () => {
  const { SabrCalibrator } = models.volatility;
  const calibrator = new SabrCalibrator();
  for (const invalid of [true, 'auto', 'AUTO']) {
    assert.throws(() => calibrator.withShift(invalid), kind('invalid_type', /shift/));
  }
  assert.throws(() => calibrator.withShift(Number.NaN), kind('validation', /displacement/));
  const fixed = calibrator.withShift(0.02);
  assert.equal(fixed.shift, 0.02);
  assert.equal(fixed.withShift(null).shift, null);
  assert.equal(fixed.withShift(undefined).shift, null);
});

test('optionCalculation preserves intrinsic and returns null for singular Greeks', () => {
  const result = models.optionCalculation({
    model: { kind: 'black76', forward: 105, strike: 100, expiry: 1, is_call: true },
    solve: { kind: 'price', vol: 0 },
  });
  assert.equal(result.price, 5);
  assert.equal(result.greeks, null);
});

test('optionCalculation prices, inverts and returns the model Greeks in one call', () => {
  const blackScholes = {
    kind: 'black_scholes',
    spot: 100,
    strike: 105,
    rate: 0.03,
    div_yield: 0.01,
    expiry: 0.75,
    is_call: false,
  };
  const priced = models.optionCalculation({
    model: blackScholes,
    solve: { kind: 'price', vol: 0.25 },
  });
  assert.equal(
    priced.price,
    models.bsPrice({
      spot: 100,
      strike: 105,
      rate: 0.03,
      dividend_yield: 0.01,
      volatility: 0.25,
      time_to_expiry: 0.75,
      option_type: 'put',
    })
  );
  assert.equal(priced.vol, 0.25);
  assert.deepEqual(priced.greeks, {
    kind: 'black_scholes',
    ...models.bsGreeks({
      spot: 100,
      strike: 105,
      rate: 0.03,
      dividend_yield: 0.01,
      volatility: 0.25,
      time_to_expiry: 0.75,
      option_type: 'put',
    }),
  });
  const bachelier = {
    kind: 'bachelier',
    forward: -0.002,
    strike: 0.001,
    expiry: 1.5,
    is_call: true,
  };
  const normal = models.optionCalculation({
    model: bachelier,
    solve: { kind: 'price', vol: 0.006 },
  });
  const solved = models.optionCalculation(
    JSON.stringify({
      model: bachelier,
      solve: { kind: 'implied_vol', controls, price: normal.price },
    })
  );
  assert.ok(Math.abs(solved.vol - 0.006) < 1e-7);
  assert.equal(solved.greeks.kind, 'forward');
  assert.throws(
    () =>
      models.optionCalculation({
        model: { ...blackScholes, spot: 120, is_call: true },
        solve: { kind: 'implied_vol', controls, price: 1 },
      }),
    (error) => error.kind === 'validation' && /intrinsic/.test(error.message)
  );
  assert.throws(
    () =>
      models.optionCalculation({
        model: { ...blackScholes, df: 1 },
        solve: { kind: 'price', vol: 0.2 },
      }),
    (error) => error.kind === 'validation' && /unknown field/.test(error.message)
  );
});
