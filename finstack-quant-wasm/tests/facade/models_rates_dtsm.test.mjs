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

test('DTSM is exposed only under models.rates.dtsm', () => {
  assert.equal('nelsonSiegelYields' in facade.core, false);
  assert.equal(typeof facade.models.rates.dtsm.nelsonSiegelYields, 'function');

  const yields = facade.models.rates.dtsm.nelsonSiegelYields(
    0.7308,
    [0.03, -0.01, 0.005],
    [1, 5, 10]
  );
  const expected = [0.024045061287046227, 0.02853762303631049, 0.02931292600971276];
  assert.equal(yields.length, 3);
  Array.from(yields).forEach((value, i) => assert.ok(Math.abs(value - expected[i]) < 1e-15));
});

test('nelsonSiegelYields takes factors as one [level, slope, curvature] array like Rust and Python', () => {
  const { nelsonSiegelYields } = facade.models.rates.dtsm;
  assert.throws(
    () => nelsonSiegelYields(0.7308, [0.03, -0.01], [1, 5, 10]),
    (err) => err.kind === 'validation' && /exactly 3 entries/.test(err.message)
  );
  assert.throws(
    () => nelsonSiegelYields(0.7308, 0.03, [1, 5, 10]),
    (err) => err.kind === 'invalid_type'
  );
});

test('VAR needs six dates, distinguishes intercept from mean and admits singular innovations', () => {
  const { DieboldLi, YieldPanel, nelsonSiegelYields } = facade.models.rates.dtsm;
  const tenors = [1, 2, 5, 10];
  const factors = [
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, -1],
    [0, -1, 1],
    [-1, -1, -1],
    [0, 0, -1],
  ];
  const yields = factors.map((row) => Array.from(nelsonSiegelYields(0.7308, row, tenors)));
  const unfitted = new DieboldLi();
  const short = new YieldPanel(tenors, yields.slice(0, 5));
  const extracted = unfitted.extractFactors(short);
  const tooShort = (err) => err.kind === 'validation' && /at least 6/.test(err.message);
  assert.throws(() => extracted.fitVar(), tooShort);
  assert.throws(() => unfitted.fit(short), tooShort);
  const panel = new YieldPanel(tenors, yields);
  const model = unfitted.fit(panel);
  const mean = Array.from(model.longRunMean);
  const close = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-12);
  const intercept = Array.from(model.intercept);
  const forecast = model.forecast(1);
  for (let i = 0; i < 3; i++) {
    close(intercept[i], [0.1, 0, -0.4][i]);
    close(mean[i], intercept[i] + model.phi[i].reduce((sum, x, j) => sum + x * mean[j], 0));
    close(forecast.factors[i], [0, -0.5, 0][i]);
    close(model.qCov[0][i], [0.4, 1, 0.4][i]);
  }
  const snapshot = JSON.parse(model.toJson());
  snapshot.dynamics.phi = [[1, 0, 0, 0, 0.5, 0, 0, 0, 0.5], 3, 3];
  assert.throws(() => DieboldLi.fromJson(snapshot), /strictly stable/);
  for (const handle of [model, panel, extracted, short, unfitted]) handle.free();
});
