/** Models-liquidity namespace facade contract. */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const wasmBg = join(__dirname, '..', '..', 'pkg', 'finstack_quant_wasm_bg.wasm');
if (!existsSync(wasmBg)) {
  throw new Error(`WASM build not found at ${wasmBg}. Generate it with: npm run build`);
}

const facade = await import('../../index.js');
await facade.default({ module_or_path: readFileSync(wasmBg) });

const { liquidity } = facade.models;
const expected = [
  'amihudIlliquidity',
  'daysToLiquidate',
  'kyleVolumeProxy',
  'liquidityProfile',
  'liquidityProfileHalfSpread',
  'liquidityProfileMid',
  'liquidityProfileRelativeSpread',
  'liquidityProfileRelativeSpreadVolatility',
  'liquidityProfileSpread',
  'liquidityTier',
  'lvarBangia',
  'lvarBangiaFromReturnVar',
  'rollEffectiveSpread',
  'tradeParams',
  'tradingLiquidity',
  'tradingLiquidityUnitsForValue',
];

function structured(value, label) {
  assert.equal(typeof value, 'object', `${label} must be structured`);
  assert.notEqual(value, null);
  assert.ok(JSON.stringify(value).length > 2);
  return value;
}

const MODEL_CLASSES = ['AlmgrenChrissModel', 'KyleLambdaModel'];

test('models.liquidity exposes exactly the moved API', () => {
  assert.deepEqual(Object.keys(liquidity).sort(), [...MODEL_CLASSES, ...expected]);
  assert.equal(liquidity.kyleVolumeProxy.length, 3);
  assert.equal(liquidity.lvarBangia.length, 3);
  assert.throws(
    () => liquidity.lvarBangia(-100, 0.02, 0.01, 0.99, 500),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
  for (const key of expected) assert.equal(typeof liquidity[key], 'function');
});

test('portfolio retains no liquidity compatibility exports', () => {
  for (const key of expected) assert.equal(key in facade.portfolio, false);
});

test('liquidity rejects boolean controls and observations', () => {
  const model = new liquidity.AlmgrenChrissModel(0, 1, 1);
  const trade = { quantity: 100, horizon_days: 1, daily_volatility: 0.03, reference_price: 10 };
  try {
    for (const call of [
      () => new liquidity.AlmgrenChrissModel(false, 1, 1),
      () => model.optimalTrajectory(trade, 4, false),
      () => new liquidity.KyleLambdaModel(true),
      () => liquidity.lvarBangia(-1, 100, true),
      () => liquidity.daysToLiquidate(200, 100, true),
      () => liquidity.liquidityTier(3, [true, 5, 20, 60]),
      () => liquidity.rollEffectiveSpread([false, true]),
      () => liquidity.amihudIlliquidity([0.01], [true]),
      () => liquidity.kyleVolumeProxy([0.01], [true], 100),
    ]) {
      assert.throws(call, (error) => error.kind === 'invalid_type');
    }
    assert.throws(
      () => liquidity.tradeParams({ ...trade, quantity: true }),
      (error) => error.kind === 'validation'
    );
  } finally {
    model.free();
  }
});

test('models.liquidity preserves estimator and risk results', () => {
  assert.equal(liquidity.rollEffectiveSpread([0.01, -0.01, 0.01, -0.01]), 0.02);
  assert.equal(liquidity.rollEffectiveSpread(new Float64Array([0.01, -0.01, 0.01, -0.01])), 0.02);
  assert.deepEqual(liquidity.daysToLiquidate(1_000_000, 250_000, 0.2), {
    kind: 'finite',
    days: 20,
  });
  assert.equal(liquidity.liquidityTier(3, [1, 5, 20, 60]), 'tier2');
  // Returns 0.25, -0.5 and 1.0 with 100 of cash traded on each of the last three days.
  const history = liquidity.tradingLiquidity([4, 5, 2.5, 5], [10, 20, 40, 20]);
  assert.equal(history.observation_days, 4);
  assert.equal(history.last_close, 5);
  assert.equal(history.avg_daily_volume, 22.5);
  assert.ok(Math.abs(history.kyle_proxy - 0.125) < 1e-15);
  assert.equal(liquidity.tradingLiquidityUnitsForValue(history, 50), 10);
  assert.throws(() => liquidity.tradingLiquidity([4, 5], [10]));
  assert.equal(liquidity.kyleVolumeProxy([0.01, -0.02], [100, 200], 50), 0.005);
  assert.ok(Math.abs(liquidity.amihudIlliquidity([0.01, -0.02], [100, 200]) - 0.0001) < 1e-15);

  const lvar = structured(liquidity.lvarBangia(-100_000, 1_000_000, 0.002), 'lvarBangia result');
  // A 1% return VaR on USD 2m is USD -20,000; half a 0.6% spread on USD 2m is USD 6,000.
  const fromReturn = structured(
    liquidity.lvarBangiaFromReturnVar(-0.01, 2_000_000, 0.006),
    'lvarBangiaFromReturnVar result'
  );
  assert.deepEqual(
    [fromReturn.var, fromReturn.spread_cost, fromReturn.lvar],
    [-20_000, 6_000, -26_000]
  );
  assert.throws(
    () => liquidity.lvarBangiaFromReturnVar(0.01, 1, 0),
    (error) => error.kind === 'validation'
  );
  assert.deepEqual(Object.keys(lvar).sort(), ['lvar', 'lvar_ratio', 'spread_cost', 'var']);
  assert.ok(lvar.lvar <= lvar.var);

  const proxy = liquidity.kyleVolumeProxy([0.01], [10_000], 100);
  assert.ok(Math.abs(proxy - 0.0001) < 1e-15);
  const kyle = new liquidity.KyleLambdaModel(proxy);
  const trade = { quantity: 10_000, horizon_days: 1, daily_volatility: 0.02, reference_price: 100 };
  assert.ok(Math.abs(kyle.estimateCost(trade).total_cost - 5000) < 1e-8);
  assert.deepEqual(kyle.uniformTrajectory(trade, 2).quantities, [5000, 5000]);
  kyle.free();
  const model = new liquidity.AlmgrenChrissModel(0, 2e-5, 0.5);
  const impact = structured(
    model.estimateCost({
      quantity: 10_000,
      horizon_days: 1,
      daily_volatility: 0.02,
      reference_price: 100,
    }),
    'estimateCost result'
  );
  model.free();
  assert.deepEqual(Object.keys(impact).sort(), [
    'cost_bp',
    'execution_risk',
    'permanent_impact',
    'temporary_impact',
    'total_cost',
  ]);
});

test('Bangia ratios are null only at zero VaR and reject overflow', () => {
  for (const zero of [0, -0]) {
    const result = liquidity.lvarBangia(zero, 100, 0.02);
    assert.equal(result.lvar, -1);
    assert.equal(result.lvar_ratio, null);
    assert.equal(JSON.parse(JSON.stringify(result)).lvar_ratio, null);
  }
  assert.equal(liquidity.lvarBangia(-1e-16, 1, 2e-16).lvar_ratio, 2);
  assert.throws(
    () => liquidity.lvarBangia(-Number.MIN_VALUE, 100, 0.02),
    (error) => error.kind === 'computation'
  );
});

test('numeric series are arrays, not JSON strings', () => {
  for (const call of [
    () => liquidity.rollEffectiveSpread('[0.01,-0.01,0.01,-0.01]'),
    () => liquidity.amihudIlliquidity('[0.01]', [100]),
    () => liquidity.kyleVolumeProxy([0.01], '[100]', 50),
  ]) {
    assert.throws(call, (e) => e instanceof TypeError && e.kind === 'invalid_type');
  }
});

// Same cases as finstack-quant-py/tests/test_models_liquidity.py: the Rust
// `liquidity_tier` owns the thresholds rule for both hosts.
test('liquidityTier takes custom thresholds validated in Rust', () => {
  assert.throws(() => liquidity.liquidityTier(3, null));
  assert.equal(liquidity.liquidityTier(3, [0.5, 2, 10, 30]), 'tier3');
  assert.equal(liquidity.liquidityTier(12, [1, 2, 3, 4]), 'tier5');
  for (const bad of [
    [4, 3, 2, 1],
    [-1, 0, 1, 2],
    [0, 1, 2, 3],
    [1, NaN, 2, 3],
  ]) {
    assert.throws(
      () => liquidity.liquidityTier(3, bad),
      (e) => e instanceof Error && e.kind === 'validation'
    );
  }
  assert.throws(
    () => liquidity.liquidityTier(3, [1, 2, 3]),
    (e) => e instanceof TypeError && e.kind === 'invalid_type'
  );
});

test('quote and execution inputs validate at authoring and restore', () => {
  const profile = {
    instrument_id: 'XYZ',
    observation_days: 20,
    bid: 99.5,
    ask: 100.5,
    avg_daily_volume: 1_000_000,
    spread_volatility: { kind: 'absolute', value: 0.05 },
  };
  assert.deepEqual(liquidity.liquidityProfile(JSON.stringify(profile)), profile);
  assert.equal(liquidity.liquidityProfileMid(profile), 100);
  assert.equal(liquidity.liquidityProfileSpread(profile), 1);
  assert.equal(liquidity.liquidityProfileRelativeSpread(profile), 0.01);
  assert.equal(liquidity.liquidityProfileHalfSpread(profile), 0.5);
  assert.equal(liquidity.liquidityProfileRelativeSpreadVolatility(profile), 0.0005);
  assert.equal(
    liquidity.liquidityProfileRelativeSpreadVolatility({ ...profile, spread_volatility: null }),
    null
  );
  const validation = (e) => e instanceof Error && e.kind === 'validation';
  for (const bad of [
    { instrument_id: ' x' },
    { mid: 100 },
    { spread_volatility: 0 },
    { bid: 101 },
    { spread_volatility_kind: 'absolute' },
    { observation_days: 0 },
  ]) {
    assert.throws(() => liquidity.liquidityProfile({ ...profile, ...bad }), validation);
    assert.throws(
      () => liquidity.liquidityProfileSpread(JSON.stringify({ ...profile, ...bad })),
      validation
    );
  }
  const params = { quantity: 1, horizon_days: 2, daily_volatility: 0, reference_price: 100 };
  assert.deepEqual(liquidity.tradeParams(params), params);
  for (const bad of [{ reference_price: null }, { profile }, { daily_volatility: -1 }]) {
    assert.throws(() => liquidity.tradeParams({ ...params, ...bad }), validation);
    assert.throws(() => liquidity.tradeParams(JSON.stringify({ ...params, ...bad })), validation);
  }
  assert.throws(
    () => liquidity.liquidityProfileRelativeSpread(42),
    (e) => e instanceof TypeError && e.kind === 'invalid_type'
  );
});

test('nonfinite trade inputs fail before estimation or serialization', () => {
  const params = { quantity: -1000, horizon_days: 4, daily_volatility: 0.02, reference_price: 50 };
  const model = new liquidity.AlmgrenChrissModel(0.001, 0.02, 1);
  const invalidType = (e) => e instanceof TypeError && e.kind === 'invalid_type';
  const validation = (e) => e instanceof Error && e.kind === 'validation';
  const restored = liquidity.tradeParams(JSON.stringify(params));
  assert.deepEqual(restored, params);
  assert.deepEqual(model.estimateCost(restored), model.estimateCost(params));
  for (const bad of [NaN, Infinity, -Infinity]) {
    for (const key of Object.keys(params)) {
      const invalid = { ...params, [key]: bad };
      assert.throws(() => liquidity.tradeParams(invalid), invalidType);
      assert.throws(() => model.estimateCost(invalid), invalidType);
      // JSON.stringify emits null. Also exercise nonstandard numeric tokens.
      const wire = JSON.stringify(invalid);
      for (const text of [wire, wire.replace('null', String(bad))]) {
        assert.throws(() => liquidity.tradeParams(text), validation);
        assert.throws(() => model.estimateCost(text), validation);
      }
    }
    assert.throws(() => liquidity.rollEffectiveSpread([0, bad]), validation);
    assert.throws(() => liquidity.amihudIlliquidity([bad], [100]), validation);
    assert.throws(() => liquidity.kyleVolumeProxy([0.01], [bad], 100), validation);
  }
  model.free();
});

test('capacity, arithmetic and trajectory boundaries match the Rust owner', () => {
  const u = Number.MIN_VALUE;
  assert.deepEqual(liquidity.daysToLiquidate(u, u, 0.5), { kind: 'finite', days: 2 });
  assert.deepEqual(liquidity.daysToLiquidate(1, 0, 0.1), { kind: 'no_capacity' });
  assert.throws(
    () => liquidity.daysToLiquidate(0, 0, 2),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => liquidity.rollEffectiveSpread([-1]),
    (e) => e.kind === 'validation'
  );
  assert.equal(liquidity.rollEffectiveSpread([0, 1e-200]), 1e-200);
  const params = { quantity: -1000, horizon_days: 4, daily_volatility: 0.02, reference_price: 50 };
  const kyle = new liquidity.KyleLambdaModel(2);
  const model = new liquidity.AlmgrenChrissModel(0.001, 0.02, 1);
  const nonlinear = new liquidity.AlmgrenChrissModel(0.001, 0.02, 0.9999999999999999);
  assert.equal(kyle.estimateCost({ ...params, quantity: 0 }).cost_bp, null);
  assert.equal(kyle.estimateCost({ ...params, quantity: 1e154 }).total_cost, 1e308);
  assert.equal(liquidity.kyleVolumeProxy([Number.MAX_VALUE], [3], 3), Number.MAX_VALUE);
  const boundary = {
    quantity: 5,
    horizon_days: 3,
    daily_volatility: 1,
    reference_price: 3.5953862697246315e307,
  };
  assert.equal(kyle.estimateCost(boundary).execution_risk, Number.MAX_VALUE);
  assert.ok(Math.abs(model.optimalTrajectory(params, 2, 0.005).expected_cost - 6119.328971) < 1e-6);
  assert.throws(() => nonlinear.optimalTrajectory(params, 2, 0.005));
  assert.throws(() => new liquidity.AlmgrenChrissModel(0, 0, 1));
  for (const n of [4_294_967_295, 100_000_000, Number.MAX_SAFE_INTEGER]) {
    assert.throws(() => kyle.uniformTrajectory(params, n));
    assert.throws(() => model.optimalTrajectory(params, n, 0));
  }
  assert.throws(() => model.optimalTrajectory({ ...params, horizon_days: u }, 2, 0));
  nonlinear.free();
  model.free();
  kyle.free();
});
