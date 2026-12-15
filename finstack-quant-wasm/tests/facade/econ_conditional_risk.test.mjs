import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('GJR checks the two feasible shock slopes before accepting a boundary optimum', () => {
  const sample = [
    3, -2, 9, 9, -8, -2, 2, 0, 5, 9, -7, 0, -7, -5, -7, 1, 7, 8, -8, -3, -3, 8, -5, 7,
  ];
  const fit = econ.garch(
    sample.map((v) => v * 0.001),
    { model: 'gjr_garch' }
  );
  assert.ok(Math.abs(fit.log_likelihood - 89.5011802648649) < 1e-9);
  assert.ok(Math.abs(fit.next_variance - 5.069066681934672e-5) < 1e-10);
  assert.equal(fit.std_errors, null);
});

test('BVAR preserves quantiles and scores when long horizon means are undefined', () => {
  for (const seed of [1, 2]) {
    const result = econ.bvar({
      model: { names: ['r'], lags: 1, intercept: false, horizon: 6 },
      x: [1, 1],
      scales: [1],
      own_lag: [0],
      tightness: [1],
      decay: 1,
      seed,
      draws: 2048,
      actuals: Array(6).fill(1),
    });
    assert.deepEqual(econ.schema.validate('bvar_fit.schema.json', result), []);
    assert.ok(result.forecasts.slice(0, 3).every(Number.isFinite));
    assert.deepEqual(result.forecasts.slice(3), [null, null, null]);
    assert.deepEqual(result.forecast_unavailable.slice(0, 3), [null, null, null]);
    assert.ok(result.forecast_unavailable.slice(3).every((reason) => reason?.length));
    assert.ok([...result.p10, ...result.p50, ...result.p90].every(Number.isFinite));
    assert.ok(Number.isFinite(result.coverage) && Number.isFinite(result.log_score));
  }
});
