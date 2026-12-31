import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const facade = await import('../../index.js');
await facade.default({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('checked Black-Scholes rejects invalid spot inputs', () => {
  for (const spot of [NaN, Infinity, -100, 0]) {
    assert.throws(() =>
      facade.models.bsPrice({
        spot,
        strike: 100,
        rate: 0.05,
        dividend_yield: 0,
        volatility: 0.2,
        time_to_expiry: 1,
        option_type: 'call',
      })
    );
  }
});

test('small analytical premiums and deterministic boundaries retain their scale', () => {
  const { models } = facade;
  const market = {
    spot: 100,
    strike: 100,
    rate: 0,
    dividend_yield: 0,
    volatility: 1e-18,
    time_to_expiry: 1,
    option_type: 'call',
  };
  // Offline Gaussian density at zero for a one-year 1e-18 ATM vol
  // on 100 units. The relative bound allows binary64 tail roundoff.
  const expected = 3.989422804014327e-17;
  for (const price of [
    models.bsPrice(market),
    models.bsPriceMany(market, [100])[0],
    models.black76Price(100, 100, 1e-18, 1, true),
    ...['geometric', 'arithmetic'].map((averaging) =>
      models.asianOptionPrice({
        strike: 100,
        option_type: 'call',
        averaging,
        volatility: 1e-18,
        payment_time: 1,
        payment_df: 1,
        observed_fixings: [],
        projected_fixings: [{ time: 1, forward: 100 }],
      })
    ),
    models.quantoOptionPrice({
      spot: 100,
      strike: 100,
      volatility: 1e-18,
      time: 1,
      option_type: 'call',
      foreign_log_carry: 0,
      payment_df: 1,
      fx_volatility: 0.1,
      correlation: 0,
    }),
  ]) {
    assert.ok(Math.abs(price / expected - 1) < 2e-14);
  }
  const tail = { ...market, spot: 1e200, strike: 1e200, volatility: 4, rate: -152 };
  for (const price of [
    models.bsPrice(tail),
    models.black76Price(1e200, 1.0298198277160991e266, 4, 1, true),
    models.quantoOptionPrice({
      spot: 1e200,
      strike: 1e200,
      volatility: 4,
      time: 1,
      option_type: 'call',
      foreign_log_carry: -152,
      payment_df: 1.0298198277160991e66,
      fx_volatility: 0.1,
      correlation: 0,
    }),
  ]) {
    assert.ok(Math.abs(price / 4.177124093437676e-85 - 1) < 1e-12);
  }
  const deterministic = { ...market, rate: 0.05, volatility: 0 };
  const knockOut = models.barrierOptionPrice(deterministic, 105.12710963760242, 'up', 'out');
  assert.ok(Math.abs(knockOut - 4.877057549928598) < 1e-13);
  const forward = 0.010000000000000002;
  assert.equal(models.blackShiftedPrice(forward, 0.01, 0, 1, 0.03, true), 1.734723475976807e-18);
  const sigma = 5.960464477539063e-8;
  const lookback = models.lookbackOptionPrice({
    spot: 100,
    strike: null,
    volatility: sigma,
    time: 1,
    carry: sigma,
    discount: 1,
    extremum: 100,
    option_type: 'put',
  });
  assert.ok(Math.abs(lookback / 2.5311723006561654e-6 - 1) < 1e-8);
  const cos = {
    ...market,
    volatility: 2.913414348125081e-157,
    spot: 3.432398830065305e156,
    strike: 3.432398830065305e156,
  };
  const controls = { initial_terms: 4096, initial_l: 512, price_abs_tol: 1e-8 };
  assert.ok(Math.abs(models.bsCosPrice(cos, controls) - 0.3989422804014327) < 1e-8);
});

test('one-day Merton quotes require a qualified window', () => {
  for (const strike of [101, 102]) {
    const contract = {
      spot: 100,
      strike,
      rate: 0,
      dividend_yield: 0,
      time_to_expiry: 0.0027397260273972603,
      option_type: 'call',
    };
    assert.throws(
      () =>
        facade.models.mertonJumpCosPrice(contract, 0.1, -0.2, 0.2, 1, {
          initial_terms: 128,
          initial_l: 10,
          price_abs_tol: 1e-8,
        }),
      /window/
    );
  }
});

test('COS rejects an empty expansion', () => {
  assert.throws(() =>
    facade.models.bsCosPrice(
      {
        spot: 100,
        strike: 100,
        rate: 0.05,
        dividend_yield: 0,
        time_to_expiry: 1,
        option_type: 'call',
        volatility: 0.2,
      },
      { initial_terms: 0, initial_l: 10, price_abs_tol: 1e-8 }
    )
  );
});

test('COS reports invalid market inputs as exceptions without a panic', () => {
  for (const invalid of [NaN, Infinity, -100, 0]) {
    for (const isCall of [true, false]) {
      assert.throws(
        () =>
          facade.models.bsCosPrice(
            {
              spot: invalid,
              strike: 100,
              rate: 0.05,
              dividend_yield: 0,
              time_to_expiry: 1,
              option_type: isCall ? 'call' : 'put',
              volatility: 0.2,
            },
            { initial_terms: 128, initial_l: 10, price_abs_tol: 1e-8 }
          ),
        /spot/
      );
      assert.throws(
        () =>
          facade.models.bsCosPrice(
            {
              spot: 100,
              strike: invalid,
              rate: 0.05,
              dividend_yield: 0,
              time_to_expiry: 1,
              option_type: isCall ? 'call' : 'put',
              volatility: 0.2,
            },
            { initial_terms: 128, initial_l: 10, price_abs_tol: 1e-8 }
          ),
        /strike/
      );
    }
  }
  assert.throws(
    () =>
      facade.models.vgCosPrice(
        {
          spot: 100,
          strike: 100,
          rate: 0.05,
          dividend_yield: 0,
          time_to_expiry: 1,
          option_type: 'call',
        },
        -0.2,
        -0.1,
        0.2,
        { initial_terms: 128, initial_l: 10, price_abs_tol: 1e-8 }
      ),
    /sigma/
  );
  assert.throws(
    () =>
      facade.models.mertonJumpCosPrice(
        {
          spot: 100,
          strike: 100,
          rate: 0.05,
          dividend_yield: 0,
          time_to_expiry: 1,
          option_type: 'call',
        },
        0.2,
        -0.1,
        0.1,
        -0.1,
        { initial_terms: 128, initial_l: 10, price_abs_tol: 1e-8 }
      ),
    /lambda/
  );
});

test('SABR diagnostics accept a flat smile on uneven strikes', () => {
  const params = new facade.models.volatility.SabrParameters(0.2, 1, 0, 0);
  const smile = new facade.models.volatility.SabrSmile(params, 100, 1, 'lognormal');
  try {
    const result = smile.validateNoArbitrage([99, 100, 120], 0);
    assert.equal(result.status, 'passed');
    assert.deepEqual(result.violations, []);
    assert.throws(
      () => smile.validateNoArbitrage([100, 99, 120], 0),
      (error) => {
        assert.equal(error.kind, 'validation');
        assert.match(error.message, /strikes must be finite and strictly ascending/);
        return true;
      }
    );
  } finally {
    smile.free();
    params.free();
  }
});

test('seasoned lookbacks match independent continuous-maximum payoff values', () => {
  for (const [strikeType, isCall, expected] of [
    ['fixed', true, 24.326644378668],
    ['floating', false, 21.429719498063],
  ]) {
    const price = facade.models.lookbackOptionPrice({
      spot: 100,
      strike: strikeType === 'fixed' ? 100 : null,
      extremum: 120,
      discount: 0.951229424500714,
      carry: 0.03,
      volatility: 0.2,
      time: 1,
      option_type: isCall ? 'call' : 'put',
    });
    assert.ok(Math.abs(price - expected) < 1e-8, `${strikeType}: ${price} vs ${expected}`);
  }
});

test('prepared exotic inputs require named fields and explicit strike', () => {
  const common = { spot: 100, time: 0, volatility: 0.2, option_type: 'call' };
  for (const [price, request] of [
    [
      facade.models.lookbackOptionPrice,
      { ...common, strike: null, carry: 0.03, discount: 0.5, extremum: 90 },
    ],
    [
      facade.models.quantoOptionPrice,
      {
        ...common,
        strike: 90,
        foreign_log_carry: 0,
        payment_df: 0.5,
        fx_volatility: 0.2,
        correlation: -1,
      },
    ],
  ]) {
    assert.ok(Math.abs(price(request) - 5) < 1e-13);
    const wire = JSON.stringify(request);
    assert.ok(Math.abs(price(wire) - 5) < 1e-13);
    const missing = { ...request };
    delete missing.strike;
    for (const invalid of [
      missing,
      { ...request, rate: 0 },
      Object.values(request),
      wire.replace('"strike":', '"strike":20,"strike":'),
    ]) {
      assert.throws(
        () => price(invalid),
        (error) => error.kind === 'validation'
      );
    }
  }
});

test('lookback rejects inconsistent inclusive history before the expiry payoff', () => {
  const market = {
    spot: 100,
    strike: 100,
    extremum: 99,
    discount: 0.951229424500714,
    carry: 0.03,
    volatility: 0.2,
    time: 0,
    option_type: 'call',
  };
  assert.throws(
    () => facade.models.lookbackOptionPrice(market),
    (error) =>
      error.kind === 'validation' && /maximum .* must be at least current spot/.test(error.message)
  );
});

test('tranche ES preserves empirical tail probability under replication', () => {
  const { PortfolioLossResult } = facade.models.correlation;
  const losses = [0, 0, 10, 20];
  const result = PortfolioLossResult.fromLosses(losses, 0.75).trancheLossStatistics(0, 100, 100);
  const repeated = PortfolioLossResult.fromLosses(
    Array(10).fill(losses).flat(),
    0.75
  ).trancheLossStatistics(0, 100, 100);
  assert.ok(Math.abs(result.expected_shortfall_amount - 20) < 1e-12);
  assert.ok(
    Math.abs(result.expected_shortfall_amount - repeated.expected_shortfall_amount) < 1e-12
  );
});

// Same numbers as finstack-quant-py/tests/test_models_correlation_portfolio_loss.py
// (`PortfolioLossResult.from_losses`): both hosts bind the Rust type.
test('PortfolioLossResult mirrors the Rust handle and validates its JSON', () => {
  const { PortfolioLossResult } = facade.models.correlation;
  assert.equal('trancheLossStatistics' in facade.models.correlation, false);
  const result = PortfolioLossResult.fromLosses(new Float64Array([0, 1, 2, 5, 10]), 0.75);
  assert.ok(result.losses instanceof Float64Array);
  assert.deepEqual(Array.from(result.losses), [0, 1, 2, 5, 10]);
  assert.ok(Math.abs(result.expectedLoss - 3.6) < 1e-12);
  assert.equal(result.var, 5);
  assert.equal(result.confidence, 0.75);
  assert.ok(Math.abs(result.expectedShortfall - 9) < 1e-12);

  const tranche = result.trancheLossStatistics(2.0, 6.0, 100);
  assert.deepEqual(Object.keys(tranche).sort(), [
    'attachment',
    'detachment',
    'expected_loss_amount',
    'expected_loss_fraction',
    'expected_shortfall_amount',
    'expected_shortfall_fraction',
    'prob_attachment_breached',
    'prob_full_writedown',
    'tranche_notional',
    'var_amount',
    'var_fraction',
  ]);

  const json = result.toJson();
  const loaded = PortfolioLossResult.fromJson(json);
  assert.equal(loaded.toJson(), json);
  const doc = JSON.parse(json);
  assert.throws(
    () => PortfolioLossResult.fromJson({ ...doc, var: 99 }),
    (e) => e instanceof Error && e.kind === 'validation'
  );
  assert.throws(
    () => PortfolioLossResult.fromJson({ ...doc, losses: [-1, 2, 3, 4, 5] }),
    (e) => e instanceof Error && e.kind === 'validation'
  );
  assert.throws(
    () => PortfolioLossResult.fromLosses([], 0.75),
    (e) => e instanceof Error && e.kind === 'validation'
  );
  assert.throws(
    () => PortfolioLossResult.fromLosses('[1,2]', 0.75),
    (e) => e instanceof TypeError && e.kind === 'invalid_type'
  );
});

test('inclusive Feller comparison survives overflow and underflow', () => {
  const { models } = facade;
  assert.equal(models.satisfiesFeller(0.5, 0.25, 0.5), true);
  assert.equal(models.satisfiesFeller(1, 0, 0), true);
  assert.equal(models.satisfiesFeller(1e200, 2.5e199, 1e200), false);
  assert.equal(models.satisfiesFeller(1e-200, 2.5e-201, 1e-200), false);
  assert.throws(() => models.satisfiesFeller(0, 0.25, 0.5), /kappa/);
});

test('VG checks the exact forward moment before expiry', () => {
  const contract = {
    spot: 100,
    strike: 99,
    rate: 0,
    dividend_yield: 0,
    time_to_expiry: 0,
    option_type: 'call',
  };
  const config = { initial_terms: 32, initial_l: 10, price_abs_tol: 1e-8 };
  // MODELS-ANALYTIC-11, D(1) is exactly 2^-54 or zero.
  assert.equal(facade.models.vgCosPrice(contract, 1, 0.49999999999999994, 1, config), 1);
  assert.throws(() => facade.models.vgCosPrice(contract, 1, 0.5, 1, config), /forward moment/);
});

test('CIR++ projects the unshifted fixed point through a signed shift', () => {
  // Fixed point and signed shift example from MC-08.
  const request = {
    process: {
      type: 'cir_plus_plus',
      params: { kappa: 1, theta: 0.03125, sigma: 0 },
      shift_curve: [-0.0625, 0.125],
      shift_times: [0, 1],
    },
    scheme: 'qe',
    initial_state: [0.03125],
    time_grid: { type: 'times', times: [0, 0.5, 1] },
    num_paths: 1,
    seed: '42',
    antithetic: false,
    use_parallel: false,
  };
  assert.deepEqual(
    facade.models.monteCarlo.simulatePaths(request).values,
    [-0.03125, -0.03125, 0.15625]
  );
  assert.throws(() =>
    facade.models.monteCarlo.simulatePaths({ ...request, initial_state: [-0.03125] })
  );
});
