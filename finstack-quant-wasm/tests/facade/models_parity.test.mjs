/**
 * Cross-host fixtures for the `models` namespaces (parity slice P5).
 *
 * Each case computes one result through the WASM facade and compares it with
 * `finstack-quant-py/tests/data/models_wasm_parity.json`. The pytest
 * `finstack-quant-py/tests/test_models_wasm_parity.py` computes the same cases
 * through the Python binding against the same file, so both hosts are pinned to
 * one read-only Rust baseline for host agreement. The calls are in
 * `models_cases.mjs`. `goldens/wasm/models_independent.test.mjs` tests the
 * financial quantities, and `models_pins.json` holds the reference rows that
 * replay a seeded stream or restate a registry.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../index.js';
import {
  ALTMAN_Z,
  ALTMAN_Z_DOUBLE_PRIME,
  ALTMAN_Z_PRIME,
  CASES,
  EXPOSURES,
  GRADES,
  OHLSON,
  PATH_SPECS,
  ZMIJEWSKI,
  assertSelected,
  moneyAmountNumber,
  plain,
} from './models_cases.mjs';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const data = (name) =>
  JSON.parse(
    readFileSync(new URL(`../../../finstack-quant-py/tests/data/${name}`, import.meta.url))
  );
const PARITY = data('models_wasm_parity.json');
const PINS = data('models_pins.json');

// Monte Carlo and iterative results go through libm on each target; everything
// else is closed form. See INVARIANTS.md section 2.1.
const REL_TOL = 1e-9;
const ABS_TOL = 1e-12;

const { correlation, credit, monteCarlo } = models;

test('joint probabilities are exposed by the validated Bernoulli distribution', () => {
  assert.equal('jointProbabilities' in correlation, false);
  const pair = new correlation.CorrelatedBernoulli(0.5, 0.5, 0);
  assert.deepEqual(Array.from(pair.getJoint()), [0.25, 0.25, 0.25, 0.25]);
});

test('Heston paths derive opening variance from the variance dynamics', () => {
  const spec = PATH_SPECS.heston;
  const opening = [spec.initial_state[0], spec.process.v0];
  assert.deepEqual(monteCarlo.simulatePaths(spec).values.slice(0, 2), opening);
  assert.throws(
    () => monteCarlo.simulatePaths({ ...spec, initial_state: opening }),
    /one initial_state value/
  );
  const { vol_of_vol, ...rest } = spec.process;
  assert.throws(() =>
    monteCarlo.simulatePaths({ ...spec, process: { ...rest, sigma_v: vol_of_vol } })
  );
});

function assertClose(actual, expected, where) {
  if (typeof expected === 'number') {
    const actualNum = where.endsWith('.amount') ? moneyAmountNumber(actual, where) : actual;
    assert.equal(typeof actualNum, 'number', where);
    const tolerance = Math.max(
      ABS_TOL,
      REL_TOL * Math.max(Math.abs(actualNum), Math.abs(expected))
    );
    assert.ok(Math.abs(actualNum - expected) <= tolerance, `${where}: ${actualNum} vs ${expected}`);
  } else if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual), where);
    assert.equal(actual.length, expected.length, where);
    expected.forEach((item, index) => assertClose(actual[index], item, `${where}[${index}]`));
  } else if (expected !== null && typeof expected === 'object') {
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), where);
    for (const key of Object.keys(expected))
      assertClose(actual[key], expected[key], `${where}.${key}`);
  } else {
    assert.equal(actual, expected, where);
  }
}

for (const [name, { source, abs_tol, expected }] of Object.entries(PINS)) {
  test(`WASM matches the seeded or registry pin: ${name}`, () => {
    assertSelected(plain(CASES[name]()), expected, abs_tol, `${name} (${source})`);
  });
}

test('every facade case has a cross-host parity row', () => {
  assert.deepEqual(Object.keys(CASES).sort(), Object.keys(PARITY).sort());
});

for (const [name, compute] of Object.entries(CASES)) {
  test(`WASM matches the cross-host fixture: ${name}`, () => {
    assertClose(plain(compute()), PARITY[name], name);
  });
}

test('option market construction shares the validated greeks inputs', () => {
  const wire = {
    spot: 101.0,
    strike: 94.0,
    rate: 0.037,
    dividend_yield: 0.011,
    volatility: 0.24,
    time_to_expiry: 0.65,
    option_type: 'put',
  };
  const market = models.optionMarketParams(wire);
  assert.deepEqual(market, wire);
  assert.deepEqual(models.bsGreeks(market), models.bsGreeks(wire));
  const zeroVol = models.optionMarketParams({ ...wire, volatility: 0.0 });
  assert.equal(models.bsGreeks(zeroVol), null);
  assert.deepEqual(models.bsGreeksMany(zeroVol, [95, 105]), [null, null]);
  assert.throws(() => models.optionMarketParams({ ...wire, volatility: Number.NaN }), /volatility/);
});

test('option contract inputs are shared by closed-form and COS pricing', () => {
  const contract = models.optionContractParams({
    spot: 100,
    strike: 85,
    rate: 0.05,
    dividend_yield: 0.02,
    time_to_expiry: 1,
    option_type: 'call',
  });
  const market = models.optionContractParamsWithVolatility(contract, 0.2);
  assert.deepEqual(models.optionMarketParamsContract(market), contract);
  assert.ok(
    Math.abs(
      models.bsCosPrice(market, { initial_terms: 256, initial_l: 10, price_abs_tol: 1e-8 }) -
        models.bsPrice(market)
    ) < 1e-8
  );
  assert.throws(() => models.optionContractParams({ ...contract, strike: 0 }), /strike/);
});

test('direct SVI fit rejects a negative annual volatility error budget', () => {
  assert.throws(
    () =>
      models.volatility.calibrateSvi(
        [80, 90, 100, 110, 120],
        [0.24, 0.22, 0.2, 0.19, 0.185],
        100,
        1,
        -0.01,
        {
          seed: { a: 0.04, b: 0.1, rho: 0.0, m: 0.0, sigma: 0.1 },
          residual_tolerance: 1e-12,
          step_tolerance: 1e-12,
          max_iterations: 300,
          density_points: [-2.0, -1.0, -0.5, -0.3, -0.1, 0.0, 0.1, 0.3, 0.5, 1.0, 2.0],
          density_tolerance: 1e-10,
        }
      ),
    /maximum annual volatility error/
  );
});

test('credit input factories reject nonfinite data', () => {
  const config = { num_paths: 100, seed: '42', confidence: 0.99, copula: { type: 'gaussian' } };
  const factories = [
    [correlation.creditExposure, EXPOSURES[0], 'notional'],
    [correlation.portfolioLossConfig, config, 'confidence'],
    [credit.pd.masterScaleGrade, GRADES[0], 'upper_pd'],
    [credit.scoring.altmanZScoreInput, ALTMAN_Z, 'ebit_to_total_assets'],
    [credit.scoring.altmanZPrimeInput, ALTMAN_Z_PRIME, 'sales_to_total_assets'],
    [
      credit.scoring.altmanZDoublePrimeInput,
      ALTMAN_Z_DOUBLE_PRIME,
      'book_equity_to_total_liabilities',
    ],
    [credit.scoring.ohlsonOScoreInput, OHLSON, 'log_total_assets_adjusted'],
    [credit.scoring.zmijewskiInput, ZMIJEWSKI, 'net_income_to_total_assets'],
  ];
  for (const [make, fields, key] of factories) {
    assert.deepEqual(make(fields), fields);
    assert.deepEqual(make(JSON.stringify(fields)), fields);
    for (const bad of [NaN, Infinity, -Infinity]) {
      assert.throws(
        () => make({ ...fields, [key]: bad }),
        (e) => e.kind === 'invalid_type'
      );
    }
  }
  assert.throws(
    () => correlation.creditExposure({ ...EXPOSURES[0], factor_loadings: [0.1, NaN] }),
    (e) => e.kind === 'invalid_type'
  );
});
