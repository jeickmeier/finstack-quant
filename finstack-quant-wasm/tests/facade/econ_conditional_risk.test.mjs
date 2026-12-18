import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('GJR checks the two feasible shock slopes before accepting a boundary optimum', () => {
  const sample = [
    0.003, -0.002, 0.009, 0.009, -0.008, -0.002, 0.002, 0.0, 0.005, 0.009, -0.007, 0.0, -0.007,
    -0.005, -0.007, 0.001, 0.007, 0.008, -0.008, -0.003, -0.003, 0.008, -0.005, 0.007,
  ];
  const fit = econ.garch(sample, { model: 'gjr_garch' });
  assert.ok(Math.abs(fit.log_likelihood - 89.5011802648649) < 1e-9);
  assert.ok(Math.abs(fit.next_variance - 5.069066681934672e-5) < 1e-10);
  assert.equal(fit.std_errors, null);
});

test('BVAR preserves quantiles and scores when long horizon means are undefined', () => {
  // Independent NumPy worksheet, PCG64 streams 0 and 1..2048 with Box–Muller.
  // Scalar posterior variance 1.5 / chi-square(4), slope N(0.5, variance/2).
  // Direct moving-average expansion with R-7 quantiles. 1e-10 covers inverse-CDF roundoff.
  const controls = {
    1: {
      forecasts: [0.49992896983270735, 0.5706395878714179, 0.9390003006352168],
      p10: [
        -0.648022846623096, -0.7580633741760446, -0.9606309917133551, -0.9811432938336955,
        -1.051102248698033, -1.072662352552521,
      ],
      p50: [
        0.5100311014811918, 0.36312236268480447, 0.24266261918868626, 0.23315043298368282,
        0.1930530590136333, 0.18246648665918574,
      ],
      p90: [
        1.6643420100696718, 1.9467450638937644, 2.208415064537519, 2.5789907532702663,
        2.750822849617057, 3.3604146094879974,
      ],
    },
    2: {
      forecasts: [0.47880111282239723, 0.6058853479921529, 0.44805457086478456],
      p10: [
        -0.6936471505170902, -0.6995481528004576, -0.8485365458214579, -0.9236741545043198,
        -1.0041550022316041, -1.0694505234963638,
      ],
      p50: [
        0.49773603646689657, 0.3985612324466849, 0.2810834618359369, 0.2210534478862265,
        0.22156244366493555, 0.16700640930787608,
      ],
      p90: [
        1.6461696821580123, 1.9115145535843234, 2.1178654398299126, 2.508681143623202,
        2.6750187178386207, 2.9662677229910828,
      ],
    },
  };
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
    for (const [field, expected] of Object.entries(controls[seed])) {
      assert.equal(result[field].length, 6);
      expected.forEach((value, i) => assert.ok(Math.abs(result[field][i] - value) < 1e-10, field));
    }
    assert.deepEqual(result.forecasts.slice(3), [null, null, null]);
    assert.deepEqual(result.forecast_unavailable.slice(0, 3), [null, null, null]);
    assert.ok(result.forecast_unavailable.slice(3).every((reason) => reason?.length));
    assert.equal(result.coverage, 1);
    // Ratio of conjugate marginal likelihoods with seven versus one AR pair.
    assert.ok(Math.abs(result.log_score + 3.2813960886557427) < 1e-10);
  }
});
