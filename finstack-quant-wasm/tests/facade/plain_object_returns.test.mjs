/**
 * Facade-shape tests for map-returning WASM functions.
 *
 * The declarations type these returns as plain JS objects; the bindings
 * must therefore serialize with JSON-compatible conventions rather than the
 * serde-wasm-bindgen default, which emits ES2015 `Map`s (whose property
 * reads silently yield `undefined`).
 *
 * Requires the wasm-pack Node build: npm run build:node
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_NODE_DIR = join(__dirname, '..', '..', 'pkg-node');
const WASM_JS = join(PKG_NODE_DIR, 'finstack_quant_wasm.js');

if (!existsSync(WASM_JS)) {
  throw new Error(
    `finstack-quant-wasm Node build not found at ${WASM_JS}. Generate it with: npm run build:node`
  );
}

const wasm = await import(pathToFileURL(WASM_JS).href);

function assertPlainObject(value, label) {
  assert.ok(!(value instanceof Map), `${label} must not be an ES2015 Map`);
  assert.equal(typeof value, 'object', `${label} must be an object`);
  assert.notEqual(value, null, `${label} must not be null`);
  assert.ok(!Array.isArray(value), `${label} must not be an array`);
}

test('SabrSmile.validateNoArbitrage returns a plain object', () => {
  const params = new wasm.SabrParameters(0.2, 1.0, 0.3, -0.2);
  const smile = new wasm.SabrSmile(params, 100.0, 1.0, 'lognormal');
  const diag = smile.validateNoArbitrage([80, 90, 100, 110, 120], 0.0);
  assertPlainObject(diag, 'validateNoArbitrage result');
  assert.equal(diag.status, 'passed');
  assert.ok(Array.isArray(diag.coverage));
  assert.ok(Array.isArray(diag.violations));
  assertPlainObject(diag.counts_by_type, 'arbitrage counts by type');
});

test('listStandardMetricsGrouped returns a plain object of string arrays', () => {
  const grouped = wasm.listStandardMetricsGrouped();
  assertPlainObject(grouped, 'listStandardMetricsGrouped result');
  const groups = Object.keys(grouped);
  assert.ok(groups.length > 0, 'at least one metric group');
  for (const group of groups) {
    assert.ok(Array.isArray(grouped[group]), `group ${group} maps to an array`);
  }
});

test('metricsForInstrument returns the grouped metrics registered for one type', () => {
  const offersWal = (type) => {
    const grouped = wasm.metricsForInstrument(type);
    assertPlainObject(grouped, `metricsForInstrument(${type}) result`);
    return Object.values(grouped).some((ids) => ids.includes('wal'));
  };
  assert.equal(offersWal('fx_option'), false);
  assert.equal(offersWal('structured_credit'), true);
  assert.throws(
    () => wasm.metricsForInstrument('not_an_instrument'),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
});

test('FxOption price and standard option Greeks return plain objects', () => {
  // Reuse the recorded FX-option pin (instrument + calibration
  // envelope) so the market shape cannot drift from the pricing pipeline.
  const fixturePath = join(
    __dirname,
    '..',
    '..',
    '..',
    'finstack-quant',
    'valuations',
    'tests',
    'data',
    'pins',
    'fx_option',
    'gk_eurusd_atm_3m.json'
  );
  const fixture = JSON.parse(readFileSync(fixturePath, 'utf8'));
  const asOf = fixture.metadata.valuation_date;

  const calibrated = wasm.calibrate(JSON.stringify(fixture.market.envelope));
  assertPlainObject(calibrated, 'calibrate result');
  const marketJson = JSON.stringify(calibrated.result.final_market);
  const option = wasm.FxOption.fromJson(JSON.stringify(fixture.instrument));

  const valuation = option.price(marketJson, asOf);
  assertPlainObject(valuation, 'FxOption.price result');
  assert.equal(typeof valuation.instrument_id, 'string', 'instrument_id is directly readable');
  assert.equal(
    typeof valuation.value.amount,
    'string',
    'exact decimal amount is directly readable'
  );
  assert.ok(Number.isFinite(Number(valuation.value.amount)), 'value.amount converts to a number');

  const greeks = wasm.standardOptionGreeks(option.toJson(), marketJson, asOf);
  assertPlainObject(greeks, 'standardOptionGreeks result');
  const entries = Object.entries(greeks);
  assert.ok(entries.length > 0, 'greeks object has own enumerable properties');
  assert.equal(typeof greeks.delta, 'number', 'delta is directly readable');
  for (const [key, value] of entries) {
    assert.equal(typeof value, 'number', `greek ${key} is a number`);
  }
  // Keys keep the Rust STANDARD_OPTION_GREEKS order (not alphabetical).
  const standardOrder = ['delta', 'gamma', 'vega', 'theta', 'rho', 'foreign_rho', 'vanna', 'volga'];
  assert.deepEqual(
    Object.keys(greeks),
    standardOrder.filter((key) => key in greeks),
    'greeks keep the Rust STANDARD_OPTION_GREEKS order'
  );

  // toJson is the compact canonical envelope: byte-identical round trip.
  const canonical = option.toJson();
  assert.ok(!canonical.includes('\n'), 'toJson emits compact JSON');
  assert.equal(JSON.parse(canonical).schema, 'finstack_quant.instrument/1');
  assert.equal(wasm.FxOption.fromJson(canonical).toJson(), canonical);
  assert.equal(option.id, fixture.instrument.instrument.spec.id);
});

test('SabrCalibrator surface: explicit controls, calibrate, params', () => {
  const forward = 0.03;
  const strikes = [0.01, 0.02, 0.03, 0.04, 0.05];
  const t = 1.0;
  const beta = 0.5;
  // Independent Decimal exact-CEV and Hagan midpoint quotes.
  const vols = [
    0.4614530053883254, 0.34327784642103026, 0.29230032075016055, 0.2741699599844549,
    0.2718095630099318,
  ];

  // Calibration uses normalized residuals and verifies the final quote fit.
  const calibrator = new wasm.SabrCalibrator({
    residual_tolerance: 1e-12,
    step_tolerance: 1e-12,
    max_iterations: 2000,
    nu_bounds: [0.001, 2.0],
    rho_bounds: [-0.99, 0.99],
  });
  const fit = calibrator.calibrate({
    forward,
    strikes,
    market_vols: vols,
    time_to_expiry: t,
    beta,
    convention: 'lognormal',
    shift: null,
    mode: 'free',
    max_abs_quote_error: 1e-6,
  });
  assert.equal(Object.getPrototypeOf(fit), Object.prototype);
  assert.ok(fit.total_iterations == null || fit.total_iterations >= fit.winning_iterations);
  assert.ok(fit.residual_evaluations > 0);
  assert.equal(fit.quote_errors.length, strikes.length);
  assert.ok(fit.max_abs_quote_error <= 1e-6);
  const fitted = wasm.SabrParameters.fromJson(JSON.stringify(fit.parameters));
  assert.equal(fitted.beta, beta);
  assert.ok(fitted.alpha > 0);

  assert.equal(fitted.shift, undefined, 'unshifted Black quotes preserve no displacement');
  // Replay the original relative accuracy requirement independently of the absolute fit gate.
  for (const [i, strike] of strikes.entries()) {
    const repriced = fitted.impliedVol(forward, strike, t, 'lognormal');
    assert.ok(Math.abs(repriced - vols[i]) <= 1e-6 * vols[i], `quote at strike ${strike}`);
  }
});

test('calibration preserves the market displacement for negative rates', () => {
  const forward = -0.005;
  const strikes = [-0.015, -0.01, -0.005, 0.0, 0.005];
  const t = 1.0;
  const beta = 0.5;
  const vols = [
    0.6077599246003149, 0.4740883658981478, 0.4134853824051215, 0.3844683330485394,
    0.37155554205605185,
  ];

  const fitted = new wasm.SabrCalibrator({
    residual_tolerance: 1e-12,
    step_tolerance: 1e-12,
    max_iterations: 2000,
    nu_bounds: [0.001, 2.0],
    rho_bounds: [-0.99, 0.99],
  }).calibrate({
    forward,
    strikes,
    market_vols: vols,
    time_to_expiry: t,
    beta,
    convention: { shifted_lognormal: { shift: 0.02 } },
    shift: 0.02,
    mode: 'free',
    max_abs_quote_error: 1e-4,
  });
  const parameters = wasm.SabrParameters.fromJson(JSON.stringify(fitted.parameters));
  assert.equal(typeof parameters.shift, 'number', 'negative-rate fit must carry a shift');
  assert.ok(parameters.shift > 0);
  assert.ok(parameters.isShifted());
  assert.equal(parameters.shift, 0.02);
  const repriced = new wasm.SabrSmile(parameters, forward, t, {
    shifted_lognormal: { shift: 0.02 },
  }).generateSmile(strikes);
  for (let i = 0; i < vols.length; ++i) {
    assert.ok(
      Math.abs(repriced[i] - vols[i]) < 1e-6,
      'fitted quotes preserve the selected convention'
    );
  }
});
