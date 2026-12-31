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

test('constant tenors have null scores and PCA restores only a valid decomposition', () => {
  const { DieboldLi, YieldPanel, YieldPca } = facade.models.rates.dtsm;
  const row = [0.01, 0.02, 0.02, 0.01];
  const panel = new YieldPanel([1, 2, 4, 8], [row, row]);
  const model = new DieboldLi(Math.LN2);
  const fitted = model.extractFactors(panel);
  assert.deepEqual(fitted.factors.r_squared, [null, null, null, null]);
  assert.equal(fitted.factors.r_squared_avg, null);
  const history = JSON.parse(fitted.toJson());
  const restored = DieboldLi.fromJson(history);
  assert.equal(restored.factors.r_squared_avg, null);
  history.factors.r_squared.fill(1);
  history.factors.r_squared_avg = 1;
  assert.throws(() => DieboldLi.fromJson(history), /constant/);
  delete history.factors.r_squared_avg;
  assert.throws(() => DieboldLi.fromJson(history), /r_squared_avg/);
  const pca = YieldPca.fitYieldChanges(
    [
      [0.001, 0],
      [0, 0.002],
      [-0.001, 0],
    ],
    [1.0, 5.0],
    'indexed'
  );
  const saved = JSON.parse(pca.toJson());
  const prefix = pca.truncated(1);
  // NumPy sample covariance of the three changes. The full trace is retained
  // after truncation. Allow the last binary64 bits in the spectral solve.
  assert.ok(Math.abs(prefix.total_variance - 0.000002333333333333333) < 1e-20);
  assert.ok(Math.abs(prefix.explained_variance_ratio[0] - 0.5714285714285714) < 1e-14);
  assert.ok(Math.abs(prefix.cumulative_variance[0] - 0.5714285714285714) < 1e-14);
  assert.equal(prefix.explained_variance_ratio[0], pca.varianceExplained[0]);
  assert.equal('eigenvalues' in saved, false);
  saved.loadings[0][0] = 2;
  assert.throws(() => YieldPca.fromJson(saved), /orthonormal/);
  for (const handle of [fitted, model, panel, pca, restored]) handle.free();
});

test('PCA orients the largest tenor loading positively and checks small score directions', () => {
  const { YieldPca } = facade.models.rates.dtsm;
  const pca = YieldPca.fitYieldChanges(
    [
      [0.001, -0.002],
      [-0.001, 0.002],
      [0, 0],
    ],
    [1.0, 5.0],
    'indexed'
  );
  const [first, second] = pca.scenario([1]);
  assert.ok(Math.abs(first + 0.001) < 1e-16);
  assert.ok(Math.abs(second - 0.002) < 1e-16);
  const saved = JSON.parse(pca.toJson());
  saved.spectrum.left[0] = [1e-17, -1e-17, 0];
  assert.throws(() => YieldPca.fromJson(saved), /uncorrelated/);
  pca.free();
});

test('small correlated scores and nonfinite PCA yields cannot escape validation', () => {
  const { YieldPca } = facade.models.rates.dtsm;
  const state = {
    tenors: [1, 2, 3],
    loadings: [[1, 0, 0, 0, 1, 0, 0, 0, 1], 3, 3],
    spectrum: {
      exponent: 1,
      singular_values: [0.7071067811865476, 7.071067811865476e-9, 3.535533905932738e-9],
      left: [
        [
          0.7071067811865476, -0.7071067811865476, 0.0, 0.0, 0.0, 0.0, 0.7071067811865476,
          -0.7071067811865476, 0.0, 0.0, 0.7071067811865476, -0.7071067811865476,
        ],
        4,
        3,
      ],
    },
    cadence: 'indexed',
    mean_origin: [[0, 0, 0], 3, null],
    mean_offset: [[0, 0, 0], 3, null],
  };
  assert.throws(() => YieldPca.fromJson(state), /uncorrelated/);
  const pca = YieldPca.fitYieldChanges(
    [
      [-2, 0],
      [2, 0],
    ],
    [1.0, 5.0],
    'indexed'
  );
  const computation = (e) => e.kind === 'computation';
  assert.equal(pca.componentsForThreshold(0), 0);
  assert.deepEqual(pca.reconstruct(0), [
    [0, 0],
    [0, 0],
  ]);
  assert.deepEqual(pca.truncated(0).scores, [[], []]);
  assert.throws(() => pca.applyScenario([1, 6], [0, 0], []), /tenor grid/);
  for (const threshold of [-1, 1.1, NaN, Infinity]) {
    assert.throws(
      () => pca.componentsForThreshold(threshold),
      (e) => e.kind === 'validation'
    );
  }
  assert.throws(() => pca.scenario([1e308]), computation);
  assert.throws(() => pca.applyScenario([1.0, 5.0], [1e308, 0], [4e307]), computation);
  pca.free();
});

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
  const { DieboldLi, YieldPanel } = facade.models.rates.dtsm;
  const tenors = [1, 2, 5, 10];
  // Offline NumPy Nelson-Siegel loadings at lambda 0.7308 on factor rows
  // (1,0,1), (0,1,1), (1,1,-1), (0,-1,1), (-1,-1,-1), (0,0,-1).
  // Independent least squares and stationary linear solve give the references
  // below. The absolute tolerance allows for two successive numerical fits.
  const yields = [
    [1.2279405084549697, 1.2936789349181237, 1.2407006489064836, 1.1360744860080425],
    [0.9374046339778317, 0.8192228636303936, 0.5072886697286759, 0.272819128040787],
    [1.4815236170678923, 1.2318649937941464, 1.025887371915709, 1.0006701560247024],
    [-0.48152361706789243, -0.23186499379414627, -0.025887371915708862, -0.0006701560247022453],
    [-1.9374046339778317, -1.8192228636303938, -1.507288669728676, -1.272819128040787],
    [-0.22794050845496966, -0.2936789349181237, -0.24070064890648354, -0.1360744860080424],
  ];
  const unfitted = new DieboldLi(0.7308);
  const short = new YieldPanel(tenors, yields.slice(0, 5));
  const extracted = unfitted.extractFactors(short);
  const tooShort = (err) => err.kind === 'validation' && /at least 6/.test(err.message);
  assert.throws(() => extracted.fitVar('indexed'), tooShort);
  assert.throws(() => unfitted.fit(short, 'indexed'), tooShort);
  const panel = new YieldPanel(tenors, yields);
  const model = unfitted.fit(panel, 'indexed');
  const mean = Array.from(model.longRunMean);
  const close = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-12);
  const intercept = Array.from(model.intercept);
  const forecast = model.forecast(1);
  for (let i = 0; i < 3; i++) {
    close(intercept[i], [0.1, 0, -0.4][i]);
    close(mean[i], [-0.08333333333333333, -0.25, -0.3333333333333333][i]);
    close(model.phi[0][i], [-0.6, 0.8, 0.1][i]);
    close(model.phi[1][i], [-0.5, 0.5, 0.5][i]);
    close(model.phi[2][i], [1.4, -0.2, -0.4][i]);
    close(forecast.factors[i], [0, -0.5, 0][i]);
    close(model.qCov[0][i], [0.4, 1, 0.4][i]);
  }
  const snapshot = JSON.parse(model.toJson());
  snapshot.dynamics.phi = [[1, 0, 0, 0, 0.5, 0, 0, 0, 0.5], 3, 3];
  assert.throws(() => DieboldLi.fromJson(snapshot), /strictly stable/);
  for (const handle of [model, panel, extracted, short, unfitted]) handle.free();
});

test('sample volatility remains usable when absolute variance underflows', () => {
  const pca = facade.models.rates.dtsm.YieldPca.fitYieldChanges(
    [
      [1e-200, 0],
      [-1e-200, 0],
    ],
    [1, 5],
    'indexed'
  );
  // Record 28. The two opposite changes have sample volatility sqrt(2) * 1e-200.
  assert.equal(pca.numComponents, 1);
  assert.throws(
    () => pca.eigenvalues,
    (e) => e.kind === 'computation'
  );
  const [first, second] = pca.scenario([1]);
  assert.ok(Math.abs(first - 1.414213562373095e-200) < 1e-214);
  assert.equal(second, 0);
  pca.free();
});
