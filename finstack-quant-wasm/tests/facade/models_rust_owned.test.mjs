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

test('Black-76 pricing and discounted option calculation reject a non-positive df', () => {
  for (const df of [0, -0.95]) {
    assert.throws(
      () => models.black76Price(100, 100, df, 0.2, 1, true),
      kind('validation', /Invalid Black-76 df: must be finite and positive/)
    );
    assert.throws(
      () =>
        models.optionCalculation({
          model: { kind: 'black76', forward: 100, strike: 100, df, expiry: 1, is_call: true },
          solve: { kind: 'implied_vol', price: 7.5 },
        }),
      kind('validation', /implied vol requires positive forward, strike, df/)
    );
  }
});

test('Black-76 forward implied volatility uses the undiscounted premium', () => {
  const forward = 100;
  const strike = 100;
  const volatility = 0.2;
  const expiry = 1;
  const df = 0.95;
  const price = models.black76Price(forward, strike, df, volatility, expiry, true);
  assert.ok(Math.abs(price - 7.5673) < 1e-4);
  const impliedVol = models.volatility.impliedVolBlack(price / df, forward, strike, expiry, true);
  assert.ok(Math.abs(impliedVol - volatility) < 1e-8);
});

test('forward kernels reject out-of-domain inputs in Rust', () => {
  assert.throws(
    () => models.black76Price(100, 100, 0.95, -0.2, 1, true),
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
    () => models.blackShiftedVega(-0.02, 0.01, 0.25, 1, 0.01),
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
  assert.throws(() =>
    models.hestonPrice(hestonContract('call'), dynamics, { u_max: 2, panels: 1, gl_order: 3 })
  );
});

test('priceHeston defaults numPaths and seed from the Rust registry and returns MoneyEstimate', () => {
  const contract = hestonContract('call');
  const est = models.monteCarlo.priceHeston(contract, heston, { num_steps: 1 });
  assert.equal(est.num_paths, 100000);
  assert.equal(typeof est.mean.amount, 'string');
  assert.equal(est.mean.currency, 'USD');
  assert.equal(est.ci_95.length, 2);
  for (const key of ['currency', 'ci_lower', 'ci_upper', 'relative_stderr']) {
    assert.equal(key in est, false, `${key} is not a MoneyEstimate field`);
  }
  // The registry seed is fixed, so the default run is reproducible.
  const again = models.monteCarlo.priceHeston(contract, heston, {
    num_paths: null,
    seed: null,
    num_steps: 1,
  });
  assert.deepEqual(again, est);
  const explicit = models.monteCarlo.priceHeston(hestonContract('put'), heston, {
    num_paths: 500,
    seed: 7n,
    num_steps: 4,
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
    passed: true,
    violations: [],
    counts_by_type: {},
    counts_by_severity: {},
  });
  assert.equal('arbitrageDiagnostics' in smile, false);
  smile.free();
  params.free();
});

test('SabrCalibrator.withShift parses "auto" in Rust and rejects booleans', () => {
  const { SabrCalibrator } = models.volatility;
  new SabrCalibrator().withShift('auto').free();
  // The host union is the Rust `SabrShift` serde form: null, a number or "auto".
  assert.throws(
    () => new SabrCalibrator().withShift(true),
    kind('validation', /shift: .*got bool/)
  );
  assert.throws(() => new SabrCalibrator().withShift(Number.NaN), kind('invalid_type', /^shift:/));
  const fixed = new SabrCalibrator().withShift(0.02);
  assert.equal(fixed.shift, 0.02);
  assert.equal(fixed.withShift(undefined).shift, null);
  assert.throws(
    () => new SabrCalibrator().withShift('AUTO'),
    kind('validation', /SABR shift must be null\/None, a number, or "auto"/)
  );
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
  assert.equal(priced.implied_vol, 0.25);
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
    JSON.stringify({ model: bachelier, solve: { kind: 'implied_vol', price: normal.price } })
  );
  assert.ok(Math.abs(solved.implied_vol - 0.006) < 1e-7);
  assert.equal(solved.greeks.kind, 'forward');
  assert.throws(
    () =>
      models.optionCalculation({
        model: { ...blackScholes, spot: 120, is_call: true },
        solve: { kind: 'implied_vol', price: 1 },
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
