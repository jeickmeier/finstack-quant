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
  const smile = new wasm.SabrSmile(params, 100.0, 1.0, 'black_lognormal');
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
  // Reuse the canonical FX-option golden fixture (instrument + calibration
  // envelope) so the market shape cannot drift from the pricing pipeline.
  const fixturePath = join(
    __dirname,
    '..',
    '..',
    '..',
    'finstack-quant',
    'valuations',
    'tests',
    'golden',
    'data',
    'pricing',
    'regression_goldens',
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

test('SabrCalibrator surface: withTolerance, withShift, calibrate, params', () => {
  const forward = 0.03;
  const strikes = [0.01, 0.02, 0.03, 0.04, 0.05];
  const t = 1.0;
  const beta = 0.5;
  const base = new wasm.SabrParameters(0.05, beta, 0.4, -0.1);
  const smile = new wasm.SabrSmile(base, forward, t, 'black_lognormal');
  const vols = smile.generateSmile(strikes);

  // Calibration uses normalized residuals and verifies the final quote fit.
  const calibrator = new wasm.SabrCalibrator().withTolerance(1e-6);
  const fit = calibrator.calibrate(forward, strikes, vols, t, beta, 'black_lognormal');
  assert.equal(Object.getPrototypeOf(fit), Object.prototype);
  assert.ok(fit.total_iterations >= fit.winning_iterations);
  assert.ok(fit.residual_evaluations > 0);
  assert.equal(fit.quote_errors.length, strikes.length);
  assert.ok(fit.max_relative_quote_error <= 1e-6);
  const fitted = wasm.SabrParameters.fromJson(JSON.stringify(fit.parameters));
  assert.equal(fitted.beta, beta);
  assert.ok(fitted.alpha > 0);

  assert.equal(fitted.shift, undefined, 'unshifted Black quotes preserve no displacement');
  assert.ok(fitted.impliedVol(forward, forward, t, 'black_lognormal') > 0);
});

test('withShift("auto") fits a negative-rate smile with a shift', () => {
  const forward = -0.005;
  const strikes = [-0.015, -0.01, -0.005, 0.0, 0.005];
  const t = 1.0;
  const beta = 0.5;
  // The documented ladder rounds -min(strike) + 10bp = 1.6% up to 2%.
  // Synthetic quotes must use that same displacement convention.
  const shifted = new wasm.SabrParameters(0.05, beta, 0.4, -0.1, 0.02);
  const smile = new wasm.SabrSmile(shifted, forward, t, 'shifted_black_lognormal');
  const vols = smile.generateSmile(strikes);

  const fitted = new wasm.SabrCalibrator()
    .withShift('auto')
    .calibrate(forward, strikes, vols, t, beta, 'shifted_black_lognormal');
  const parameters = wasm.SabrParameters.fromJson(JSON.stringify(fitted.parameters));
  assert.equal(typeof parameters.shift, 'number', 'negative-rate fit must carry a shift');
  assert.ok(parameters.shift > 0);
  assert.ok(parameters.isShifted());
  assert.equal(parameters.shift, 0.02);
  const repriced = new wasm.SabrSmile(
    parameters,
    forward,
    t,
    'shifted_black_lognormal'
  ).generateSmile(strikes);
  for (let i = 0; i < vols.length; ++i) {
    assert.ok(
      Math.abs(repriced[i] - vols[i]) < 1e-6,
      'fitted quotes preserve the selected convention'
    );
  }
});
