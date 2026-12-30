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
  const report = econ.report({
    model: {
      kind: 'garch',
      fit,
      response: 'variance',
      forecast: { horizon: 1, seed: 42, simulations: 1000 },
    },
  });
  assert.equal(report.coefficient_band, 'unavailable');
  assert.ok(Math.abs(report.predictions[0].estimate - 5.069066681934672e-5) < 1e-10);
  assert.equal(report.predictions[0].lower, null);
});

test('BVAR preserves quantiles and scores when long horizon means are undefined', () => {
  // Independent NumPy worksheet, PCG64 stream 0 and SplitMix64(0..2047) with Box–Muller.
  // Scalar posterior variance 1.5 / chi-square(4), slope N(0.5, variance/2).
  // Direct moving-average expansion with R-7 quantiles. 1e-10 covers inverse-CDF roundoff.
  const controls = {
    1: {
      forecasts: [0.5107764582314754, 0.6531025165958453, 1.135414109758503],
      p10: [
        -0.6061067922160366, -0.7408724202922342, -0.875494545226179, -0.8780326395353995,
        -1.0447480194964793, -1.044138609841133,
      ],
      p50: [
        0.4971476271637747, 0.40921242276974135, 0.30207200628004693, 0.23252101837975825,
        0.20794418989850835, 0.1752756406916572,
      ],
      p90: [
        1.6835472529544322, 2.112997714143934, 2.2808850906187064, 2.746708894049694,
        2.961611407000268, 3.53788927092116,
      ],
    },
    2: {
      forecasts: [0.5367607754232832, 0.7842631192326908, 1.913774033914524],
      p10: [
        -0.653575738558878, -0.6659011534764753, -0.8730311461938552, -0.8418886825378205,
        -1.080980275764886, -1.0150881926539173,
      ],
      p50: [
        0.5289174749963026, 0.39169810912068115, 0.2752091918597478, 0.2528693167026491,
        0.208369599834967, 0.191892131909223,
      ],
      p90: [
        1.7101440600723536, 2.064084819904745, 2.050550573762695, 2.622598219496958,
        2.7350354166239033, 3.543625007137477,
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
    assert.deepEqual(econ.schema.validate('bvar_fit.schema.json', result).has_errors, false);
    for (const [field, expected] of Object.entries(controls[seed])) {
      assert.equal(result[field].length, 6);
      expected.forEach((value, i) => assert.ok(Math.abs(result[field][i] - value) < 1e-10, field));
    }
    assert.deepEqual(result.forecasts.slice(3), [null, null, null]);
    const chart = econ.exhibit({
      title: 'Posterior forecasts',
      source: 'One AR pair',
      x_label: 'Horizon',
      x_unit: 'periods',
      data: { bvar: { fit: result, units: ['decimal'] } },
    });
    const median = chart.panels[0].series[0];
    assert.deepEqual(median.x, [1, 2, 3, 4, 5, 6]);
    assert.equal(median.band.kind, 'prediction');
    assert.equal(median.band.level, 0.8);
    for (const [field, actual] of [
      ['p50', median.y],
      ['p10', median.band.lower],
      ['p90', median.band.upper],
    ]) {
      assert.equal(actual.length, 6);
      controls[seed][field].forEach((value, i) => {
        assert.ok(Number.isFinite(actual[i]));
        assert.ok(Math.abs(actual[i] - value) < 1e-10, field);
      });
    }
    assert.deepEqual(result.forecast_unavailable.slice(0, 3), [null, null, null]);
    assert.ok(result.forecast_unavailable.slice(3).every((reason) => reason?.length));
    assert.equal(result.coverage, 1);
    // Ratio of conjugate marginal likelihoods with seven versus one AR pair.
    assert.ok(Math.abs(result.log_score + 3.2813960886557427) < 1e-10);
  }
});
