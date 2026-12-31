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
  assert.ok(Math.abs(models.asianOptionPrice(JSON.stringify(params)) - 4.288130480160119) < 1e-12);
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
  // Undiscounted QuantLib BlackCalculator call premium at the upper bound.
  assert.ok(Math.abs(price - 4.887684583857811) < 1e-12);
  const iv = models.impliedVol(model, 4.887684583857811, { ...controls, max_vol: 0.2 });
  assert.ok(Math.abs(iv - 0.2) < 1e-12);
});

test('Black-76 prices and inverts an undiscounted premium with explicit controls', () => {
  const model = { kind: 'black76', forward: 100, strike: 100, expiry: 1, is_call: true };
  const price = 7.9655674554058;
  assert.ok(Math.abs(models.black76Price(100, 100, 0.2, 1, true) - price) < 1e-10);
  assert.ok(Math.abs(models.impliedVol(model, price, controls) - 0.2) < 1e-9);
  assert.throws(() =>
    models.optionCalculation({ model: { ...model, df: 0.95 }, solve: { kind: 'price', vol: 0.2 } })
  );
  assert.throws(() => models.optionCalculation({ model, solve: { kind: 'implied_vol', price } }));
  assert.throws(() => models.impliedVol(model, price, { ...controls, max_iterations: 0 }));
  assert.throws(() => models.impliedVol({ ...model, forward: 1, strike: 1e-20 }, 1, controls));
});

test('small time values and shifted forward options match independent premiums', () => {
  const model = { kind: 'bachelier', forward: 100, strike: 108, expiry: 1, is_call: true };
  assert.ok(Math.abs(models.impliedVol(model, 7.550262411946499e-17, controls) - 1) < 1e-8);
  for (const level of [0, 1e16]) {
    const atm = { ...model, forward: level, strike: level };
    assert.ok(Math.abs(models.impliedVol(atm, 1, controls) - 2.5066282746310002) < 1e-9);
  }
  const shifted = { ...model, kind: 'shifted_black', forward: -0.005, strike: 0.001, shift: 0.03 };
  // QuantLib BlackCalculator after the 3% displacement.
  const price = 0.0011518261217543823;
  assert.ok(Math.abs(models.blackShiftedPrice(-0.005, 0.001, 0.3, 1, 0.03, true) - price) < 1e-14);
  const solved = models.optionCalculation({
    model: shifted,
    solve: { kind: 'implied_vol', price, controls },
  });
  assert.ok(Math.abs(solved.vol - 0.3) < 1e-9);
  assert.equal(solved.greeks.kind, 'forward');
  for (const greeks of [
    solved.greeks,
    models.blackShiftedGreeks(-0.005, 0.001, 0.3, 1, 0.03, true),
  ]) {
    assert.ok(Math.abs(greeks.delta - 0.28534420530605015) < 1e-9);
    assert.ok(Math.abs(greeks.gamma - 45.29278358500809) < 1e-7);
    assert.ok(Math.abs(greeks.vega - 0.008492396922189014) < 1e-11);
  }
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
  assert.ok(Math.abs(g.delta + 0.460172162722971) < 1e-12);
  assert.ok(Math.abs(models.bachelierGreeks(0.03, 0.03, 0.0075, 1, true).delta - 0.5) < 1e-12);
});

const heston = { v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 };
test('zero-volatility ATM has no Greek bundle and the Bachelier bump remains priced', () => {
  const forward = 0.010000000000000002;
  assert.equal(models.blackShiftedGreeks(forward, 0.01, 0, 1, 0.03, true), null);
  assert.equal(models.blackShiftedPrice(forward, 0.01, 0, 1, 0.03, true), 1.734723475976807e-18);
  const price = models.bachelierPrice(0.03, 0.03, 1e-4, 1, true);
  // Unit-normal ATM density for one basis point of normal volatility.
  assert.ok(Math.abs(price - 0.00003989422804014327) < 2e-15);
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
  // QuantLib 1.43 AnalyticHestonEngine, 192 Gauss-Laguerre nodes.
  assert.ok(Math.abs(call - 9.059506894704409) < 1e-8);
  assert.ok(Math.abs(put - 6.162582014100266) < 1e-8);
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
  // Deterministic integrated variance 0.022706705664732256.
  // Independent QuantLib BlackCalculator and five standard errors from
  // truncated lognormal moments for the declared sample size.
  const expected = 7.36275944022195;
  assert.ok(
    Math.abs(models.bsPrice({ ...contract, volatility: 0.15068744362000525 }) - expected) < 1e-12
  );
  assert.ok(Math.abs(models.hestonPrice(contract, dynamics) - expected) < 1e-12);
  const { estimate: est } = models.monteCarlo.priceHeston(contract, dynamics, {
    num_paths: 4096,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
    seed: '7',
    currency: 'USD',
    antithetic: false,
    use_parallel: false,
  });
  assert.ok(Math.abs(Number(est.mean.amount) - expected) < 0.8104668695792685);
});

test('one-step Heston prices calls and puts with tiny positive vol-of-vol', () => {
  const contract = { ...hestonContract('call'), rate: 0, time_to_expiry: 0.08333333333333333 };
  const dynamics = { ...heston, v0: 0.09, theta: 0.01, vol_of_vol: 0.00001 };
  const controls = {
    num_paths: 8192,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
    seed: '7',
    currency: 'USD',
    antithetic: false,
    use_parallel: false,
  };
  const { estimate: call } = models.monteCarlo.priceHeston(contract, dynamics, controls);
  const { estimate: put } = models.monteCarlo.priceHeston(
    { ...contract, option_type: 'put' },
    dynamics,
    controls
  );
  // QuantLib AnalyticHestonEngine for one 30/360 month. Five standard
  // errors from the near-deterministic lognormal limit for each payoff.
  assert.ok(Math.abs(Number(call.mean.amount) - 3.3306333370332757) < 0.28291956605606383);
  assert.ok(Math.abs(Number(put.mean.amount) - 3.3306333370332757) < 0.25656367623800297);
});

test('priceHeston requires explicit run settings and returns a MonteCarloResult with MoneyEstimate', () => {
  const contract = hestonContract('call');
  assert.throws(() => models.monteCarlo.priceHeston(contract, heston));
  assert.throws(() => models.monteCarlo.priceHeston(contract, heston, { num_steps: 1 }));
  assert.throws(() =>
    models.monteCarlo.priceHeston(contract, heston, {
      time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
    })
  );
  const { estimate: est } = models.monteCarlo.priceHeston(contract, heston, {
    num_paths: 100000,
    seed: '42',
    currency: 'USD',
    antithetic: false,
    use_parallel: false,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
  });
  assert.equal(est.num_paths, 100000);
  assert.equal(typeof est.mean.amount, 'string');
  assert.equal(est.mean.currency, 'USD');
  assert.equal(est.ci_95.length, 2);
  for (const key of ['currency', 'ci_lower', 'ci_upper', 'relative_stderr']) {
    assert.equal(key in est, false, `${key} is not a MoneyEstimate field`);
  }
  // A fixed seed reproduces the estimate.
  const { estimate: again } = models.monteCarlo.priceHeston(contract, heston, {
    num_paths: 100000,
    seed: '42',
    currency: 'USD',
    antithetic: false,
    use_parallel: false,
    time_grid: { type: 'times', times: [0, contract.time_to_expiry] },
  });
  assert.deepEqual(again, est);
  const { estimate: explicit } = models.monteCarlo.priceHeston(hestonContract('put'), heston, {
    num_paths: 500,
    seed: '7',
    currency: 'USD',
    antithetic: false,
    use_parallel: false,
    time_grid: { type: 'uniform', expiry: 1, num_steps: 4 },
  });
  assert.equal(explicit.num_paths, 500);
});

test('SabrSmile single-strike vol and arbitrage verdict come from Rust', () => {
  const params = new models.volatility.SabrParameters(0.2, 0.5, 0.3, -0.2);
  const smile = new models.volatility.SabrSmile(params, 100, 1, 'lognormal');
  const strikes = [80, 90, 100, 110, 120];
  // Independent Decimal exact-CEV and Hagan midpoint quotes, Black convention.
  const expected = [
    0.03861786331105466, 0.028023864660766815, 0.020138083333333334, 0.02257592210561366,
    0.028563920145348875,
  ];
  const generated = smile.generateSmile(strikes);
  assert.equal(generated.length, expected.length);
  for (const [i, strike] of strikes.entries()) {
    assert.ok(Math.abs(smile.impliedVol(strike) - expected[i]) < 1e-12);
    assert.ok(Math.abs(generated[i] - expected[i]) < 1e-12);
  }
  assert.deepEqual(smile.validateNoArbitrage(strikes, 0), {
    vol_surface_id: 'sabr-smile',
    status: 'passed',
    violations: [],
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
      gaps: [],
    })),
  });
  assert.equal('arbitrageDiagnostics' in smile, false);
  smile.free();
  params.free();
});

test('SABR request rejects non-numeric model shifts', () => {
  const calibrator = new models.volatility.SabrCalibrator({
    residual_tolerance: 1e-12,
    step_tolerance: 1e-12,
    max_iterations: 2000,
    nu_bounds: [0.001, 2.0],
    rho_bounds: [-0.99, 0.99],
  });
  for (const [shift, expectedKind] of [
    [true, 'validation'],
    ['auto', 'validation'],
    ['AUTO', 'validation'],
    [Number.NaN, 'invalid_type'],
  ]) {
    assert.throws(
      () =>
        calibrator.calibrate({
          forward: 0.03,
          strikes: [0.01, 0.02, 0.03],
          market_vols: [0.2, 0.19, 0.18],
          time_to_expiry: 1,
          beta: 0.5,
          convention: 'lognormal',
          shift,
          mode: 'free',
          max_abs_quote_error: 1e-4,
        }),
      kind(expectedKind, /request/)
    );
  }
  calibrator.free();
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
  const market = {
    spot: 100,
    strike: 105,
    rate: 0.03,
    dividend_yield: 0.01,
    volatility: 0.25,
    time_to_expiry: 0.75,
    option_type: 'put',
  };
  // QuantLib 1.43 BlackCalculator, annual theta and per-unit vega and rhos.
  assert.ok(Math.abs(priced.price - 10.51401990593468) < 1e-12);
  assert.ok(Math.abs(models.bsPrice(market) - 10.51401990593468) < 1e-12);
  assert.equal(priced.vol, 0.25);
  assert.equal(priced.greeks.kind, 'black_scholes');
  for (const g of [priced.greeks, models.bsGreeks(market)]) {
    assert.ok(Math.abs(g.delta + 0.5151904646486103) < 1e-12);
    assert.ok(Math.abs(g.gamma - 0.018267777743512306) < 1e-12);
    assert.ok(Math.abs(g.vega - 34.252083269085574) < 1e-12);
    assert.ok(Math.abs(g.theta + 4.362879018372337) < 1e-12);
    assert.ok(Math.abs(g.rho_r + 46.52479977809678) < 1e-12);
    assert.ok(Math.abs(g.rho_q - 38.63928484864577) < 1e-12);
  }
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
  // QuantLib bachelierBlackFormula, undiscounted.
  const premium = 0.00167257897483642;
  assert.ok(Math.abs(normal.price - premium) < 1e-14);
  const solved = models.optionCalculation(
    JSON.stringify({
      model: bachelier,
      solve: { kind: 'implied_vol', controls, price: premium },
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

test('a delta hedge of a short call keeps one dated ledger', () => {
  const call = {
    spot: 100,
    strike: 100,
    rate: 0.05,
    dividend_yield: 0.02,
    volatility: 0.2,
    time_to_expiry: 1,
    option_type: 'call',
  };
  const ledger = models.deltaHedge(call, -1, '2025-01-15', [['2025-01-22', 103]]);
  assert.equal(ledger.quantity, -1);
  assert.deepEqual(
    ledger.rows.map((row) => row.date),
    ['2025-01-15', '2025-01-22']
  );
  // Textbook Black-Scholes at 40 digits (mpmath), as in the Rust test.
  const expected = {
    option_value: 10.97161868915168,
    shares: 0.641542014671016,
    cash: -55.11550950882918,
    interest: -0.0474255840735968,
    dividends: 0.0231846398007214,
    pnl: -0.00830068686621392,
    gamma_theta_pnl: -0.0119151722375699,
  };
  for (const [name, value] of Object.entries(expected)) {
    assert.ok(Math.abs(ledger.rows[1][name] - value) < 1e-11, name);
  }
  const table = models.deltaHedgeTable(ledger);
  assert.equal(table.columns[0].name, 'date');
  assert.equal(table.columns.length, 11);
  for (const closes of [[], [['2025-01-15', 100]], [['2026-01-16', 100]]]) {
    assert.throws(() => models.deltaHedge(call, -1, '2025-01-15', closes), kind('validation'));
  }
});

test('LSMC settings need only the contract terms and default to serial paths', () => {
  const contract = {
    time_grid: { type: 'uniform', expiry: 1, num_steps: 50 },
    exercise_at_start: true,
    currency: 'USD',
  };
  const pricer = new models.monteCarlo.LsmcPricer(contract);
  assert.deepEqual(
    [pricer.trainingPaths, pricer.numPaths, pricer.seed, pricer.antithetic],
    [20000, 20000, '42', true]
  );
  assert.deepEqual([pricer.useParallel, pricer.basisDegree], [false, 3]);
  pricer.free();
  for (const term of Object.keys(contract)) {
    const incomplete = { ...contract };
    delete incomplete[term];
    assert.throws(() => new models.monteCarlo.LsmcPricer(incomplete), kind('validation'));
  }
});
