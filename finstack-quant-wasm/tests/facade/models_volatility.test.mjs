import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const testDir = dirname(fileURLToPath(import.meta.url));
const wasmPath = join(testDir, '..', '..', 'pkg', 'finstack_quant_wasm_bg.wasm');

if (!existsSync(wasmPath)) {
  throw new Error(`WASM build not found at ${wasmPath}. Run mise run wasm-build.`);
}

const facade = await import('../../index.js');
await facade.default({ module_or_path: readFileSync(wasmPath) });

test('volatility engines are exposed only under models.volatility', () => {
  assert.equal('SabrParameters' in facade.models, false);
  assert.equal('SabrSmile' in facade.models, false);
  assert.equal('SabrCalibrator' in facade.models, false);

  const volatility = facade.models.volatility;
  for (const name of [
    'SabrParameters',
    'SabrSmile',
    'SabrCalibrator',
    'getCubeVol',
    'getCubeVolClamped',
    'getCubeExpirySliceVol',
    'getCubeExpirySliceVolClamped',
    'getFxDeltaPillarVols',
    'getFxDeltaVol',
    'deltaToStrike',
    'strikeToDelta',
  ]) {
    assert.ok(name in volatility, `missing models.volatility.${name}`);
  }
});

test('SABR exact CEV wings and calculation error kind agree with Rust', () => {
  const { SabrParameters, SabrSmile } = facade.models.volatility;
  const model = new SabrParameters(0.03, 0.5, 0.65, -0.25);
  const displaced = new SabrParameters(0.25, 1, 4503599627370496, 0, 18014398509481984);
  const smile = new SabrSmile(displaced, 1, 4.930380657631324e-32, {
    shifted_lognormal: { shift: 18014398509481984.0 },
  });
  // Independent 100-digit Decimal exact CEV distance and midpoint time term.
  for (const [actual, expected] of [
    [model.impliedVol(0.015, 0.001, 4, 'normal'), 0.005034101000346911],
    [model.impliedVol(0.015, 0.001, 4, 'lognormal'), 1.0093553626405432],
    [smile.impliedVol(2), 0.30728551129968007],
  ]) {
    assert.ok(Math.abs(actual - expected) <= 5e-14 * expected, `${actual} vs ${expected}`);
  }
  assert.throws(() => displaced.impliedVol(1, 2, 1, 'lognormal'), { kind: 'validation' });
  const zeroBracket = new SabrParameters(2, 1, 0, 0);
  assert.throws(() => zeroBracket.impliedVol(0.02, 0.02, 6, 'normal'), { kind: 'computation' });
});

test('models.volatility evaluates core data artifacts', () => {
  const cube = new facade.core.VolCube(
    'USD-SWAPTION',
    [1],
    [5],
    [{ alpha: 0.03, beta: 0.5, rho: -0.2, nu: 0.4 }],
    [0.03]
  );
  const vol = facade.models.volatility.getCubeVol(cube, 1, 5, 0.03, 'black_lognormal');
  // QuantLib 1.43 SABR at the 3% forward, 1Y into 5Y.
  assert.ok(Math.abs(vol - 0.17513004435677726) < 1e-12);

  const surface = new facade.core.FxDeltaVolSurface(
    'EURUSD-VOL',
    'EUR/USD',
    [1],
    [0.12],
    [0.01],
    [0.002],
    {}
  );
  const pillars = facade.models.volatility.getFxDeltaPillarVols(surface, 0);
  // Independent ATM, 25D put and 25D call quotes. Check the raw pillars
  // before any display rounding, allowing only binary64 arithmetic error.
  assert.equal(Object.keys(pillars).length, 3);
  for (const [i, quote] of [0.12, 0.117, 0.127].entries()) {
    assert.ok(Math.abs([pillars.atm, pillars.put_25d, pillars.call_25d][i] - quote) < 1e-14);
  }
  const point = facade.models.volatility.getFxDeltaVol(surface, 1, 0.5, 1.1, 'flat', 1e-3);
  assert.equal(point.requested_strike, 0.5);
  assert.equal(point.source_id, 'EURUSD-VOL');
  assert.deepEqual(point.pair, { base: 'EUR', quote: 'USD' });
  assert.equal(point.quote_type, 'black_lognormal');
  assert.equal(point.boundary, 'flat');
  assert.equal(point.delta_rel_tol, 1e-3);
  assert.equal(point.expiry_clock, null);
  assert.equal(point.forward, 1.1);
  assert.ok(Math.abs(point.sigma - 0.117) < 1e-14);
  assert.throws(() => facade.models.volatility.getFxDeltaVol(surface, 1, 0.5, 1.1, 'strict', 1e-3));
  assert.throws(() => facade.models.volatility.deltaToStrike(true, 0.25, 1.1, 0.12, 1, 0));
  // At this width the represented strike rounds to the forward, missing the 25D tail.
  assert.throws(() => facade.models.volatility.deltaToStrike(true, 0.25, 1, 1e-17, 1, 1e-3), {
    kind: 'computation',
  });
  // Python NormalDist inverse at signed forward delta +25% or -25%.
  for (const [isCall, strike] of [
    [true, 1.2013536345363793],
    [false, 1.0218057546571233],
  ]) {
    assert.ok(
      Math.abs(facade.models.volatility.deltaToStrike(isCall, 0.25, 1.1, 0.12, 1, 1e-3) - strike) <
        1e-12
    );
    assert.ok(
      Math.abs(facade.models.volatility.strikeToDelta(isCall, strike, 1.1, 0.12, 1) - 0.25) < 1e-12
    );
  }

  surface.free();
  cube.free();
});

test('unshifted cube rejects a displaced Black output', () => {
  const { volatility } = facade.models;
  const cube = new facade.core.VolCube(
    'USD-SWAPTION',
    [1],
    [5],
    [{ alpha: 0.03, beta: 0.5, rho: -0.2, nu: 0.4 }],
    [0.03]
  );
  const black = volatility.getCubeVol(cube, 1, 5, 0.03, 'black_lognormal');
  const normal = volatility.getCubeVol(cube, 1, 5, 0.03, 'normal');
  // QuantLib 1.43 sabrVolatility at the quoted ATM node, separately in
  // the Black and Normal conventions. Only binary64 rounding is expected.
  assert.ok(Math.abs(black - 0.17513004435677726) < 1e-14);
  assert.ok(Math.abs(normal - 0.005247406140174934) < 1e-14);
  const shifted = 'shifted_black_lognormal';
  assert.throws(() => volatility.getCubeVol(cube, 1, 5, 0.03, shifted), /shifted/);
  assert.throws(() => volatility.getCubeVolClamped(cube, 1, 5, 0.03, shifted), /shifted/);
  assert.throws(
    () => volatility.materializeCubeTenorSlice(cube, 5, [0.03], shifted, 'vol', 'SABR-TENOR'),
    /shifted/
  );
  assert.throws(
    () => volatility.materializeCubeExpirySlice(cube, 1, [0.03], shifted, 'vol', 'SABR-EXPIRY'),
    /shifted/
  );
  const slice = volatility.materializeCubeExpirySlice(
    cube,
    1,
    [0.03],
    'normal',
    'vol',
    'SABR-EXPIRY'
  );
  assert.equal(slice.quoteType, 'normal');
  slice.free();
  cube.free();
});

test('normal SABR beta zero uses arithmetic moneyness across zero', () => {
  const { SabrParameters } = facade.models.volatility;
  const alpha = 0.008,
    nu = 0.7,
    rho = -0.35,
    expiry = 2;
  const params = new SabrParameters(alpha, 0, nu, rho);
  for (const [forward, strike] of [
    [-0.01, -0.006],
    [-0.002, 0.002],
    [0.01, 0.014],
  ]) {
    // Hagan arithmetic-moneyness limit in 60-digit Decimal. All three
    // contracts have the same minus 40 bp forward-minus-strike gap.
    const expected = 0.00817266441622816;
    assert.ok(Math.abs(params.impliedVol(forward, strike, expiry, 'normal') - expected) < 1e-14);
  }
  params.free();
});

test('SABR calibration rejects a poor final quote fit', () => {
  const calibrator = new facade.models.volatility.SabrCalibrator({
    residual_tolerance: 1e-12,
    step_tolerance: 1e-12,
    max_iterations: 2000,
    nu_bounds: [0.001, 2.0],
    rho_bounds: [-0.99, 0.99],
  });
  assert.throws(
    () =>
      calibrator.calibrate({
        forward: 100,
        strikes: [90, 95, 100, 105, 110],
        market_vols: [0.22, 0.2, 0.19, 0.195, 0.21],
        time_to_expiry: 1,
        beta: 0.5,
        convention: 'lognormal',
        mode: 'free',
        shift: null,
        max_abs_quote_error: 1e-4,
      }),
    /no deterministic SABR start fits every quote/
  );
  calibrator.free();
});

test('clamped cube preserves small quotes and invalid model domains', () => {
  const low = new facade.core.VolCube(
    'LOW',
    [1],
    [5],
    [{ alpha: 0.0001, beta: 1, rho: 0, nu: 0.3 }],
    [0.02]
  );
  const checked = facade.models.volatility.getCubeVol(low, 1, 5, 0.02, 'black_lognormal');
  const clamped = facade.models.volatility.getCubeVolClamped(low, 1, 5, 0.02, 'black_lognormal');
  // Independent 80-digit Decimal ATM beta-one result from sabr_smile_reference.sabr_float.
  assert.ok(Math.abs(checked - 0.00010075000000000001) < 1e-14);
  assert.ok(Math.abs(clamped - checked) < 1e-14);
  const invalid = new facade.core.VolCube(
    'INVALID',
    [1],
    [5],
    [{ alpha: 0.008, beta: 0.5, rho: 0, nu: 0.3 }],
    [-0.01]
  );
  assert.throws(
    () => facade.models.volatility.getCubeVolClamped(invalid, 1, 5, -0.01, 'black_lognormal'),
    /effective forward must be positive/
  );
  low.free();
  invalid.free();
});

test('canonical volatility state constructors preserve named parameters and optional wings', () => {
  const c = {
    id: 'STATE',
    expiries: [1],
    tenors: [5],
    params: [{ alpha: 0.03, beta: 0.5, rho: -0.2, nu: 0.4, shift: null }],
    forwards: [0.03],
    interpolation_mode: 'vol',
  };
  for (const shift of [null, 0.03]) {
    c.params[0].shift = shift;
    const family = shift === null ? 'black_lognormal' : 'shifted_black_lognormal';
    const fromJson = facade.core.VolCube.fromJson(JSON.stringify(c));
    const positional = new facade.core.VolCube(
      'STATE',
      [1],
      [5],
      [{ alpha: 0.03, beta: 0.5, rho: -0.2, nu: 0.4, shift }],
      [0.03],
      'vol'
    );
    try {
      assert.equal(
        facade.models.volatility.getCubeVol(fromJson, 1, 5, 0.025, family),
        facade.models.volatility.getCubeVol(positional, 1, 5, 0.025, family)
      );
      assert.equal(
        facade.models.volatility.getCubeVol(fromJson, 1, 5, 0.025, 'normal'),
        facade.models.volatility.getCubeVol(positional, 1, 5, 0.025, 'normal')
      );
    } finally {
      fromJson.free();
      positional.free();
    }
  }
  assert.throws(
    () => facade.core.VolCube.fromJson(JSON.stringify({ ...c, unknown: true })),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () =>
      facade.core.VolCube.fromJson(
        JSON.stringify({ ...c, params: [{ ...c.params[0], alpha: -1 }] })
      ),
    (error) => error.kind === 'validation'
  );
  const s = {
    id: 'FX-STATE',
    pair: { base: 'EUR', quote: 'USD' },
    expiries: [1],
    atm_vols: [0.12],
    rr_25d: [0.01],
    bf_25d: [0.002],
    rr_10d: null,
    bf_10d: null,
    expiry_clock: null,
  };
  for (const wings of [false, true]) {
    const state = { ...s, rr_10d: wings ? [0.02] : null, bf_10d: wings ? [0.004] : null };
    const fromJson = facade.core.FxDeltaVolSurface.fromJson(JSON.stringify(state));
    const positional = new facade.core.FxDeltaVolSurface(
      'FX-STATE',
      'EUR/USD',
      [1],
      [0.12],
      [0.01],
      [0.002],
      {
        ...(wings ? { rr10d: [0.02], bf10d: [0.004] } : {}),
      }
    );
    try {
      assert.equal(
        facade.models.volatility.getFxDeltaVol(fromJson, 1, 1.12, 1.1, 'flat', 1e-3).sigma,
        facade.models.volatility.getFxDeltaVol(positional, 1, 1.12, 1.1, 'flat', 1e-3).sigma
      );
      assert.equal(
        Object.keys(facade.models.volatility.getFxDeltaPillarVols(positional, 0)).length,
        wings ? 5 : 3
      );
    } finally {
      fromJson.free();
      positional.free();
    }
  }
  assert.throws(
    () => facade.core.FxDeltaVolSurface.fromJson(JSON.stringify({ ...s, rr_10d: [0.02] })),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => facade.core.FxDeltaVolSurface.fromJson(JSON.stringify({ ...s, unknown: true })),
    (error) => error.kind === 'validation'
  );
});

test('normal implied volatility supports negative forwards', () => {
  const controls = {
    max_vol: 5,
    vol_tol: 1e-14,
    max_iterations: 150,
    price_abs_tol: 0,
    price_rel_tol: 1e-9,
  };
  // QuantLib 1.43 bachelierBlackFormula, unit discount, 60 bp normal vol.
  for (const [isCall, premium] of [
    [true, 0.0019268221292225432],
    [false, 0.002926822129222543],
  ]) {
    const model = {
      kind: 'bachelier',
      forward: -0.002,
      strike: -0.001,
      expiry: 1,
      is_call: isCall,
    };
    const price = facade.models.bachelierPrice(model.forward, model.strike, 0.006, 1, isCall);
    assert.ok(Math.abs(price - premium) < 1e-14);
    assert.ok(Math.abs(facade.models.impliedVol(model, premium, controls) - 0.006) < 1e-12);
  }
  const { convertAtmVolatility } = facade.models.volatility;
  const small = { shifted_lognormal: { shift: 1e-13 } };
  const large = { shifted_lognormal: { shift: 2e-13 } };
  const converted = convertAtmVolatility(0.2, small, large, 0, 1, 1e-12, 1e-9);
  // NormalDist inversion of the ATM Black premium with doubled shift.
  assert.ok(Math.abs(converted - 0.09987507822239498) < 1e-9);
  assert.equal(convertAtmVolatility(0, small, large, 0, 1, 1e-12, 1e-9), 0);
  assert.throws(() => convertAtmVolatility(0.2, small, small, 0, Infinity, 1e-12, 1e-9));
});

// MODB-020: twin of the Python SABR typed-surface additions.
test('SABR parameters, smile and calibrator expose the Rust members', () => {
  const { SabrParameters, SabrSmile, SabrCalibrator } = facade.models.volatility;
  const params = new SabrParameters(0.2, 1.0, 0.3, -0.3, 0.01);
  const copy = SabrParameters.fromJson(params.toJson());
  assert.deepEqual(
    [copy.alpha, copy.beta, copy.nu, copy.rho, copy.shift],
    [0.2, 1.0, 0.3, -0.3, 0.01]
  );
  assert.throws(() => SabrParameters.fromJson('{"alpha":-0.2,"beta":1,"nu":0.3,"rho":0}'), {
    kind: 'validation',
  });
  // `fromJson` takes a plain object as well as JSON text, like every other handle.
  const fromObject = SabrParameters.fromJson({ alpha: 0.2, beta: 1.0, nu: 0.3, rho: -0.3 });
  assert.equal(fromObject.toJson(), new SabrParameters(0.2, 1.0, 0.3, -0.3).toJson());
  assert.throws(() => SabrParameters.fromJson({ alpha: -0.2, beta: 1, nu: 0.3, rho: 0 }), {
    kind: 'validation',
  });
  assert.throws(() => SabrParameters.fromJson(1), { kind: 'invalid_type' });
  assert.equal(new SabrParameters(0.2, 1.0, 0.3, -0.2).beta, 1.0);
  assert.equal(new SabrParameters(0.2, 0.5, 0.3, -0.2).beta, 0.5);
  assert.equal(new SabrParameters(0.01, 0.0, 0.3, -0.2).beta, 0.0);
  assert.equal(new SabrParameters(0.01, 0.0, 0.3, -0.2, 0.02).shift, 0.02);
  assert.equal(new SabrParameters(0.2, 1.0, 0.3, -0.2, 0.02).shift, 0.02);

  const smile = new SabrSmile(new SabrParameters(0.2, 1.0, 0.3, -0.2), 100, 1, 'lognormal');
  assert.ok(smile.strikeFromAtmDelta(0.25, true, 1e-10) > 100);
  assert.ok(smile.strikeFromAtmDelta(0.25, false, 1e-10) < 100);
  const strikes = [80, 90, 100, 110, 120];
  assert.equal(smile.validateNoArbitrage(strikes, 1e-8).status, 'passed');
  assert.throws(() => smile.validateNoArbitrage([120, 100, 80], 0), { kind: 'validation' });
  assert.deepEqual(
    Array.from(
      smile.repairArbitrage(strikes, 0, 10, {
        max_vol: 50,
        vol_tol: 1e-15,
        max_iterations: 200,
        price_abs_tol: 0,
        price_rel_tol: 1e-8,
      }).vols
    ),
    Array.from(smile.generateSmile(strikes))
  );

  const stressedParams = new SabrParameters(0.1, 1, 1, -0.25);
  const stressed = new SabrSmile(stressedParams, 100, 10, 'lognormal');
  assert.equal(stressed.validateNoArbitrage([80, 85, 90], 1e-8).status, 'failed');
  assert.throws(
    () =>
      stressed.repairArbitrage([80, 85, 90], 1e-8, 0.01, {
        max_vol: 50,
        vol_tol: 1e-15,
        max_iterations: 200,
        price_abs_tol: 0,
        price_rel_tol: 1e-8,
      }).vols,
    { kind: 'validation' }
  );
  assert.equal(
    stressed.repairArbitrage([80, 85, 90], 1e-8, 10, {
      max_vol: 50,
      vol_tol: 1e-15,
      max_iterations: 200,
      price_abs_tol: 0,
      price_rel_tol: 1e-8,
    }).vols.length,
    3
  );
  stressed.free();
  stressedParams.free();

  assert.throws(
    () =>
      new SabrCalibrator({
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [2, 2],
        rho_bounds: [-0.99, 0.99],
      }),
    /open interval/
  );
});

test('mixed-beta SABR interpolation preserves the two observed endpoint quotes', () => {
  const cube = new facade.core.VolCube(
    'MIXED',
    [1],
    [5, 10],
    [
      { alpha: 0.04, beta: 0.5, rho: 0, nu: 0 },
      { alpha: 0.2, beta: 1, rho: 0, nu: 0 },
    ],
    [0.04, 0.04]
  );
  try {
    const vol = (tenor) =>
      facade.models.volatility.getCubeVol(cube, 1, tenor, 0.04, 'black_lognormal');
    assert.ok(Math.abs(vol(5) - 0.20008333333333) < 1e-12);
    assert.ok(Math.abs(vol(10) - 0.2) < 1e-12);
    for (const tenor of [7.5, 7.50000001]) assert.throws(() => vol(tenor), /different beta/);
  } finally {
    cube.free();
  }
});

test('shifted Black requires an explicit family even when the strike is negative', () => {
  const vol = facade.models.volatility;
  // Beta one with zero vol-of-vol has constant Black volatility in displaced rates.
  const node = { alpha: 0.2, beta: 1, rho: 0, nu: 0, shift: 0.02 };
  const cube = new facade.core.VolCube('SHIFT', [1], [5], [node], [-0.01]);
  try {
    const sigma = vol.getCubeVol(cube, 1, 5, -0.01, 'shifted_black_lognormal');
    assert.ok(Math.abs(sigma - 0.2) < 1e-14);
    assert.throws(() => vol.getCubeVol(cube, 1, 5, -0.01, 'black_lognormal'), /displacement/);
    assert.throws(
      () => vol.materializeCubeExpirySlice(cube, 1, [-0.01], 'black_lognormal', 'vol', 'BLACK'),
      /displacement/
    );
  } finally {
    cube.free();
  }
});

test('stored quotes only blend matching displacements', () => {
  const vol = facade.models.volatility;
  const nodes = [0.02, 0.04, 0.04, 0.04].map((shift) => ({
    alpha: 0.2,
    beta: 1,
    rho: 0,
    nu: 0,
    shift,
  }));
  const cube = new facade.core.VolCube('SHIFT', [1, 3], [5, 10], nodes, Array(4).fill(0.03));
  const strikes = [0.02, 0.03, 0.04];
  const surface = vol.materializeCubeTenorSlice(
    cube,
    5,
    strikes,
    'shifted_black_lognormal',
    'vol',
    'SABR-TENOR'
  );
  const slice = vol.materializeCubeExpirySlice(
    cube,
    1,
    strikes,
    'shifted_black_lognormal',
    'vol',
    'SABR-EXPIRY'
  );
  for (const lookup of [vol.getSurfaceVol, vol.getSurfaceVolClamped]) {
    assert.ok(Math.abs(lookup(surface, 1, 0.03) - 0.2) < 1e-14);
    assert.throws(() => lookup(surface, 2, 0.03), /different displacements/);
  }
  for (const lookup of [vol.getCubeExpirySliceVol, vol.getCubeExpirySliceVolClamped]) {
    assert.ok(Math.abs(lookup(slice, 10, 0.03) - 0.2) < 1e-14);
    assert.throws(() => lookup(slice, 7.5, 0.03), /different displacements/);
  }
  slice.free();
  surface.free();
  cube.free();
});

test('normal ATM delta strikes respect the SABR backbone', () => {
  const { SabrParameters, SabrSmile } = facade.models.volatility;
  const additive = new SabrSmile(new SabrParameters(0.01, 0, 0.3, -0.1), -0.001, 1, 'normal');
  const positive = new SabrSmile(new SabrParameters(0.5, 1, 0, 0), 0.01, 1, 'normal');
  assert.ok(additive.strikeFromAtmDelta(0.99, true, 1e-10) < 0);
  assert.throws(() => positive.strikeFromAtmDelta(0.99, true, 1e-10), /backbone/);
  additive.free();
  positive.free();
});
