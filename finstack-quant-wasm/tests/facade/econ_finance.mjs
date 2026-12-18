import { core } from '../../index.js';
// Shared by the Node facade suite, browser and Python replay recorder.
function equal(actual, expected) {
  if (actual !== expected) throw new Error(`Expected ${expected}, got ${actual}`);
}

function close(actual, expected) {
  if (!Number.isFinite(actual) || Math.abs(actual - expected) > 1e-10 + 1e-8 * Math.abs(expected)) {
    throw new Error(`Expected approximately ${expected}, got ${actual}`);
  }
}

export function jointMean(rows) {
  equal(
    rows.every((row) => row instanceof Float64Array && row.length === 2),
    true
  );
  return {
    x: core.mean(rows.map((row) => row[0])),
    xy: core.mean(rows.map((row) => row[1])),
  };
}

export const jointScalar = (rows) => jointMean(rows).xy;

const spread = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16];
const report = {
  regression: 'constant',
  lags: 1,
  bandwidth: 2,
  max_lag: 5,
  horizons: [2, 4],
  interval: { seed: 42, replications: 99 },
};

export const financeCases = {
  'joint inference preserves common dates and adjusts a family of hypotheses'(econ) {
    // Fixed x and cross-product columns. Resampling preserves their alignment.
    const data = [
      [0, 0],
      [1, 4],
      [2, 2],
      [3, 6],
      [4, 20],
    ];
    const spec = { names: ['x', 'xy'], seed: 42, block_length: 2, replications: 99 };
    const family = econ.jointMetricTest(data, jointMean, {
      ...spec,
      null_values: { x: 1, xy: 6 },
    });
    equal(family.metrics[0].name, 'x');
    close(family.metrics[0].estimate, 2);
    close(family.metrics[1].estimate, 6.4);
    // NumPy PCG64 circular-block worksheet. Sample covariance and rank-95
    // absolute standardized maxima, Romano-Wolf stepdown with ties.
    const cov = [
      [0.4206307977736549, 1.5557204700061842],
      [1.5557204700061842, 8.18714491857349],
    ];
    equal(family.metrics.length, 2);
    equal(family.covariance.length, 2);
    for (const [i, [se, p, lower, upper]] of [
      [0.6485605582932521, 0.2, 0.8, 3.2],
      [2.8613187376756, 0.97, 1.105841356979039, 11.694158643020963],
    ].entries()) {
      equal(family.covariance[i].length, 2);
      cov[i].forEach((value, j) => close(family.covariance[i][j], value));
      const test = family.metrics[i];
      close(test.std_error, se);
      close(test.p_value, p);
      close(test.adjusted_p_value, p);
      close(test.simultaneous_lower, lower);
      close(test.simultaneous_upper, upper);
      equal(test.simultaneous_lower <= test.lower, true);
      equal(test.simultaneous_upper >= test.upper, true);
    }
    const single = econ.jointMetricTest(Float64Array.from(data.flat()), jointScalar, {
      ...spec,
      alternative: 'greater',
    });
    close(single.metrics[0].std_error, 2.8613187376756);
    close(single.metrics[0].lower, 2);
    equal(single.metrics[0].upper, null);
    const adjusted = econ.adjustPValues([0.03, 0.01, 0.2], 'holm');
    equal(adjusted instanceof Float64Array, true);
    close(adjusted[0], 0.06);
    close(adjusted[1], 0.03);
    close(adjusted[2], 0.2);
  },

  'benchmark losses and deflated Sharpe use per-period units'(econ) {
    const returns = [0.02, -0.01, 0.04, -0.03, 0.05, 0.01];
    const deflated = econ.deflatedSharpe(returns, { effective_trials: 10, trial_std_dev: 0.1 });
    // Bailey-Lopez de Prado normal probability with ten independent trials.
    close(deflated.p_value, 0.2741430705201571);
    close(deflated.probability, 0.7258569294798429);
    const spec = { names: ['fund'], seed: 42, block_length: 2, replications: 99 };
    const losses = [[-0.02], [0.01], [-0.04], [0.03], [-0.05], [-0.01]];
    // Stationary bootstrap. Seven exceedances, plus-one correction.
    for (const [test, statistic] of [
      [econ.realityCheck, 0.03265986323710904],
      [econ.spaTest, 1.7380014290994192],
    ]) {
      const result = test(Array(6).fill(0), losses, spec);
      close(result.differences[0], 0.013333333333333334);
      close(result.statistic, statistic);
      close(result.p_value, 0.08);
    }
  },

  'HAC regression, restrictions, exposure windows and break tests'(econ) {
    const x = Array.from({ length: 8 }, (_, i) => [i + 1]);
    const y = [1, 4, 3, 8, 9, 8, 10, 13];
    const regression = { names: ['x'], intercept: true, level: 0.95 };
    const periods = [1, 2, 4, 5, 6, 7, 8, 9];
    const hac = { bandwidth: 1, kernel: 'bartlett' };
    const fit = econ.linear(x, y, { ...regression, covariance: { hac }, periods });
    const wald = econ.waldTest(fit, { restrictions: [[0, 1]], targets: [1] });
    // Dense Bartlett date-distance kernel, no finite sample correction.
    close(fit.coefficients[1], 1.5476190476190477);
    close(fit.std_errors[1], 0.10819889083008899);
    close(wald.statistic, 25.61600938822144);
    const rolling = econ.rollingLinear(x, y, { ...regression, ...hac, periods, window: 4 });
    equal(rolling.end_periods.join(','), '5,6,7,8,9');
    const classical = { ...regression, covariance: 'classical' };
    equal(econ.chowTest(x, y, 4, classical).denominator_df, 4);
    equal(econ.cusumTest(econ.linear(x, y, classical)).n_obs, 8);
  },

  'stationarity, uncertainty and continuous-time calibration agree on levels'(econ) {
    const study = econ.reversionReport(spread, report);
    // Independent OLS on fifteen lag pairs, KPSS with Bartlett lag 2,
    // Lo-MacKinlay overlapping 4-period variance ratio. NumPy PCG64
    // residual bootstrap inverts the two-tailed t tests on the AR grid.
    close(study.kpss.statistic, 0.27939484746918136);
    close(
      econ.kpss(spread, { bandwidth: 2, regression: 'constant' }).statistic,
      0.27939484746918136
    );
    const vr = econ.varianceRatio(spread, report.horizons);
    close(study.variance_ratio.tests[1].ratio, 1.1596953578336553);
    close(vr.tests[1].ratio, 1.1596953578336553);
    const interval = econ.halfLifeInterval(spread, report.interval);
    for (const estimate of [interval, study.half_life_interval]) {
      close(estimate.phi_lower, 0.3361625364656033);
      close(estimate.phi, 0.6180811808118073);
      close(estimate.half_life, 1.4406486828235685);
    }
    const ou = econ.ouFit(spread, 0.25);
    close(ou.half_life, 0.3601621707058921);
    close(ou.speed, 1.9245418784583244);
  },

  'residual critical values, system rank and holdout weights'(econ) {
    const y = [1, 3, 2, 2, 5, 7, 6, 8, 6, 5, 7, 9];
    const x = [3, 2, 4, 2, 3, 6, 7, 7, 6, 4, 5, 8];
    const names = ['y', 'x'];
    close(
      econ.engleGranger(y, x, { lags: 0, regression: 'constant' }).p_value,
      0.00385826021486392
    );
    const system = econ.johansen(
      y.flatMap((v, i) => [v, x[i]]),
      { names, lags: 2, regression: 'constant' }
    );
    close(system.eigenvalues[0], 0.5495771546514379);
    const periods = Array.from({ length: 64 }, (_, i) => i);
    const data = [
      [10, 0],
      [14, 2],
      [17, 4],
      [23, 3],
      [23, 5],
      [29, 7],
      [34, 6],
      [35, 8],
      [40, 10],
      [40, 9],
      [40, 11],
      [45, 13],
      [41, 12],
      [45, 14],
      [43, 16],
      [46, 15],
      [42, 17],
      [46, 19],
      [49, 18],
      [55, 20],
      [55, 22],
      [61, 21],
      [66, 23],
      [67, 25],
      [72, 24],
      [72, 26],
      [72, 28],
      [77, 27],
      [73, 29],
      [77, 31],
      [75, 30],
      [78, 32],
      [74, 34],
      [78, 33],
      [81, 35],
      [87, 37],
      [87, 36],
      [93, 38],
      [98, 40],
      [99, 39],
      [104, 41],
      [104, 43],
      [104, 42],
      [109, 44],
      [105, 46],
      [109, 45],
      [107, 47],
      [110, 49],
      [106, 48],
      [110, 50],
      [113, 52],
      [119, 51],
      [119, 53],
      [125, 55],
      [130, 54],
      [131, 56],
      [136, 58],
      [136, 57],
      [136, 59],
      [141, 61],
      [137, 60],
      [141, 62],
      [139, 64],
      [142, 63],
    ];
    const study = econ.spreadStudy(data, { names, periods, train_end: 31, report });
    equal(study.holdout.n_obs, 32);
    // Least squares on periods 0-31, population dispersion, first holdout at 32.
    close(study.weights[0], 1);
    close(study.weights[1], -2.0749555588265265);
    close(study.engle_granger.hedge_ratio, 2.0749555588265265);
    close(study.training_mean, 14.64057564057567);
    close(study.training_std, 4.2499763556980605);
    close(study.holdout_spread[0], 3.4515109998981046);
    close(study.holdout_z_scores[0], -2.6327357387944237);
  },

  'forward returns freeze membership before measuring signal strength'(econ) {
    const ids = ['A', 'B', 'C', 'D'];
    const published = [0, 0.01, 0.02, 0.03];
    const signals = ids.map((entity, i) => ({ entity, period: 1, available: 1, values: [i] }));
    signals.push({ ...signals[0], available: 2, values: [99] });
    const panel = econ.forwardReturns({
      names: ['x'],
      horizon: 1,
      delays: [0],
      as_of: 2,
      signals,
      returns: ids.map((entity, i) => ({ entity, period: 2, available: 2, value: published[i] })),
    });
    equal(panel.rows.length, 4);
    equal(panel.rows[0].values[0], 0);
    const study = econ.signalStudy(panel, { signal: 'x', quantiles: 2, bandwidth: 0 });
    close(study.delays[0].ic.mean, 1);
    const premia = econ.famaMacbeth(panel, { bandwidth: 0 });
    close(premia.delays[0].coefficients[1].mean, 0.01);
  },

  'overlapping signal windows use calendar support for each date mean'(econ) {
    // Independently supplied return histories for A1 through A4 in period order.
    const observations = [
      [-0.0126, -0.0095, -0.0064, -0.0033],
      [-0.0052, 0.001, 0.0072, 0.0134],
      [0.0022, 0.0115, -0.0193, -0.01],
      [0.0096, -0.0181, -0.0057, 0.0067],
      [0.017, -0.0076, 0.0079, -0.0167],
      [-0.0157, 0.0029, -0.0186, 0.0],
      [-0.0083, 0.0134, -0.005, 0.0167],
      [-0.0009, -0.0162, 0.0086, -0.0067],
      [0.0065, -0.0057, -0.0179, 0.01],
      [0.0139, 0.0048, -0.0043, -0.0134],
      [-0.0188, 0.0153, 0.0093, 0.0033],
      [-0.0114, -0.0143, -0.0172, 0.02],
      [-0.004, -0.0038, -0.0036, -0.0034],
      [0.0034, 0.0067, 0.01, 0.0133],
      [0.0108, 0.0172, -0.0165, -0.0101],
      [0.0182, -0.0124, -0.0029, 0.0066],
      [-0.0145, -0.0019, 0.0107, -0.0168],
      [-0.0071, 0.0086, -0.0158, -0.0001],
      [0.0003, 0.0191, -0.0022, 0.0166],
      [0.0077, -0.0105, 0.0114, -0.0068],
      [0.0151, 0.0, -0.0151, 0.0099],
      [-0.0176, 0.0105, -0.0015, -0.0135],
      [-0.0102, -0.0191, 0.0121, 0.0032],
      [-0.0028, -0.0086, -0.0144, 0.0199],
      [0.0046, 0.0019, -0.0008, -0.0035],
      [0.012, 0.0124, 0.0128, 0.0132],
      [0.0194, -0.0172, -0.0137, -0.0102],
      [-0.0133, -0.0067, -0.0001, 0.0065],
      [-0.0059, 0.0038, 0.0135, -0.0169],
      [0.0015, 0.0143, -0.013, -0.0002],
      [0.0089, -0.0153, 0.0006, 0.0165],
      [0.0163, -0.0048, 0.0142, -0.0069],
      [-0.0164, 0.0057, -0.0123, 0.0098],
      [-0.009, 0.0162, 0.0013, -0.0136],
      [-0.0016, -0.0134, 0.0149, 0.0031],
      [0.0058, -0.0029, -0.0116, 0.0198],
      [0.0132, 0.0076, 0.002, -0.0036],
      [-0.0195, 0.0181, 0.0156, 0.0131],
      [-0.0121, -0.0115, -0.0109, -0.0103],
      [-0.0047, -0.001, 0.0027, 0.0064],
      [0.0027, 0.0095, 0.0163, -0.017],
      [0.0101, 0.02, -0.0102, -0.0003],
      [0.0175, -0.0096, 0.0034, 0.0164],
      [-0.0152, 0.0009, 0.017, -0.007],
      [-0.0078, 0.0114, -0.0095, 0.0097],
      [-0.0004, -0.0182, 0.0041, -0.0137],
      [0.007, -0.0077, 0.0177, 0.003],
      [0.0144, 0.0028, -0.0088, 0.0197],
      [-0.0183, 0.0133, 0.0048, -0.0037],
      [-0.0109, -0.0163, 0.0184, 0.013],
      [-0.0035, -0.0058, -0.0081, -0.0104],
      [0.0039, 0.0047, 0.0055, 0.0063],
      [0.0113, 0.0152, 0.0191, -0.0171],
      [0.0187, -0.0144, -0.0074, -0.0004],
      [-0.014, -0.0039, 0.0062, 0.0163],
      [-0.0066, 0.0066, 0.0198, -0.0071],
      [0.0008, 0.0171, -0.0067, 0.0096],
      [0.0082, -0.0125, 0.0069, -0.0138],
      [0.0156, -0.002, -0.0196, 0.0029],
      [-0.0171, 0.0085, -0.006, 0.0196],
      [-0.0097, 0.019, 0.0076, -0.0038],
      [-0.0023, -0.0106, -0.0189, 0.0129],
      [0.0051, -0.0001, -0.0053, -0.0105],
      [0.0125, 0.0104, 0.0083, 0.0062],
      [0.0199, -0.0192, -0.0182, -0.0172],
      [-0.0128, -0.0087, -0.0046, -0.0005],
      [-0.0054, 0.0018, 0.009, 0.0162],
      [0.002, 0.0123, -0.0175, -0.0072],
      [0.0094, -0.0173, -0.0039, 0.0095],
      [0.0168, -0.0068, 0.0097, -0.0139],
      [-0.0159, 0.0037, -0.0168, 0.0028],
      [-0.0085, 0.0142, -0.0032, 0.0195],
      [-0.0011, -0.0154, 0.0104, -0.0039],
      [0.0063, -0.0049, -0.0161, 0.0128],
      [0.0137, 0.0056, -0.0025, -0.0106],
      [-0.019, 0.0161, 0.0111, 0.0061],
      [-0.0116, -0.0135, -0.0154, -0.0173],
      [-0.0042, -0.003, -0.0018, -0.0006],
      [0.0032, 0.0075, 0.0118, 0.0161],
      [0.0106, 0.018, -0.0147, -0.0073],
      [0.018, -0.0116, -0.0011, 0.0094],
      [-0.0147, -0.0011, 0.0125, -0.014],
      [-0.0073, 0.0094, -0.014, 0.0027],
      [0.0001, 0.0199, -0.0004, 0.0194],
      [0.0075, -0.0097, 0.0132, -0.004],
      [0.0149, 0.0008, -0.0133, 0.0127],
      [-0.0178, 0.0113, 0.0003, -0.0107],
      [-0.0104, -0.0183, 0.0139, 0.006],
      [-0.003, -0.0078, -0.0126, -0.0174],
      [0.0044, 0.0027, 0.001, -0.0007],
      [0.0118, 0.0132, 0.0146, 0.016],
      [0.0192, -0.0164, -0.0119, -0.0074],
      [-0.0135, -0.0059, 0.0017, 0.0093],
      [-0.0061, 0.0046, 0.0153, -0.0141],
      [0.0013, 0.0151, -0.0112, 0.0026],
      [0.0087, -0.0145, 0.0024, 0.0193],
      [0.0161, -0.004, 0.016, -0.0041],
      [-0.0166, 0.0065, -0.0105, 0.0126],
      [-0.0092, 0.017, 0.0031, -0.0108],
      [-0.0018, -0.0126, 0.0167, 0.0059],
      [0.0056, -0.0021, -0.0098, -0.0175],
      [0.013, 0.0084, 0.0038, -0.0008],
      [-0.0197, 0.0189, 0.0174, 0.0159],
      [-0.0123, -0.0107, -0.0091, -0.0075],
      [-0.0049, -0.0002, 0.0045, 0.0092],
      [0.0025, 0.0103, 0.0181, -0.0142],
      [0.0099, -0.0193, -0.0084, 0.0025],
      [0.0173, -0.0088, 0.0052, 0.0192],
      [-0.0154, 0.0017, 0.0188, -0.0042],
      [-0.008, 0.0122, -0.0077, 0.0125],
      [-0.0006, -0.0174, 0.0059, -0.0109],
      [0.0068, -0.0069, 0.0195, 0.0058],
      [0.0142, 0.0036, -0.007, -0.0176],
      [-0.0185, 0.0141, 0.0066, -0.0009],
      [-0.0111, -0.0155, -0.0199, 0.0158],
      [-0.0037, -0.005, -0.0063, -0.0076],
      [0.0037, 0.0055, 0.0073, 0.0091],
      [0.0111, 0.016, -0.0192, -0.0143],
      [0.0185, -0.0136, -0.0056, 0.0024],
      [-0.0142, -0.0031, 0.008, 0.0191],
      [-0.0068, 0.0074, -0.0185, -0.0043],
      [0.0006, 0.0179, -0.0049, 0.0124],
      [0.008, -0.0117, 0.0087, -0.011],
      [0.0154, -0.0012, -0.0178, 0.0057],
      [-0.0173, 0.0093, -0.0042, -0.0177],
      [-0.0099, 0.0198, 0.0094, -0.001],
      [-0.0025, -0.0098, -0.0171, 0.0157],
      [0.0049, 0.0007, -0.0035, -0.0077],
      [0.0123, 0.0112, 0.0101, 0.009],
      [0.0197, -0.0184, -0.0164, -0.0144],
      [-0.013, -0.0079, -0.0028, 0.0023],
      [-0.0056, 0.0026, 0.0108, 0.019],
      [0.0018, 0.0131, -0.0157, -0.0044],
      [0.0092, -0.0165, -0.0021, 0.0123],
      [0.0166, -0.006, 0.0115, -0.0111],
      [-0.0161, 0.0045, -0.015, 0.0056],
      [-0.0087, 0.015, -0.0014, -0.0178],
      [-0.0013, -0.0146, 0.0122, -0.0011],
      [0.0061, -0.0041, -0.0143, 0.0156],
      [0.0135, 0.0064, -0.0007, -0.0078],
      [-0.0192, 0.0169, 0.0129, 0.0089],
      [-0.0118, -0.0127, -0.0136, -0.0145],
      [-0.0044, -0.0022, 0.0, 0.0022],
      [0.003, 0.0083, 0.0136, 0.0189],
      [0.0104, 0.0188, -0.0129, -0.0045],
      [0.0178, -0.0108, 0.0007, 0.0122],
      [-0.0149, -0.0003, 0.0143, -0.0112],
      [-0.0075, 0.0102, -0.0122, 0.0055],
      [-0.0001, -0.0194, 0.0014, -0.0179],
      [0.0073, -0.0089, 0.015, -0.0012],
      [0.0147, 0.0016, -0.0115, 0.0155],
      [-0.018, 0.0121, 0.0021, -0.0079],
      [-0.0106, -0.0175, 0.0157, 0.0088],
      [-0.0032, -0.007, -0.0108, -0.0146],
      [0.0042, 0.0035, 0.0028, 0.0021],
      [0.0116, 0.014, 0.0164, 0.0188],
      [0.019, -0.0156, -0.0101, -0.0046],
      [-0.0137, -0.0051, 0.0035, 0.0121],
      [-0.0063, 0.0054, 0.0171, -0.0113],
      [0.0011, 0.0159, -0.0094, 0.0054],
      [0.0085, -0.0137, 0.0042, -0.018],
      [0.0159, -0.0032, 0.0178, -0.0013],
      [-0.0168, 0.0073, -0.0087, 0.0154],
      [-0.0094, 0.0178, 0.0049, -0.008],
      [-0.002, -0.0118, 0.0185, 0.0087],
      [0.0054, -0.0013, -0.008, -0.0147],
      [0.0128, 0.0092, 0.0056, 0.002],
      [-0.0199, 0.0197, 0.0192, 0.0187],
      [-0.0125, -0.0099, -0.0073, -0.0047],
      [-0.0051, 0.0006, 0.0063, 0.012],
      [0.0023, 0.0111, 0.0199, -0.0114],
      [0.0097, -0.0185, -0.0066, 0.0053],
      [0.0171, -0.008, 0.007, -0.0181],
      [-0.0156, 0.0025, -0.0195, -0.0014],
      [-0.0082, 0.013, -0.0059, 0.0153],
      [-0.0008, -0.0166, 0.0077, -0.0081],
      [0.0066, -0.0061, -0.0188, 0.0086],
      [0.014, 0.0044, -0.0052, -0.0148],
      [-0.0187, 0.0149, 0.0084, 0.0019],
      [-0.0113, -0.0147, -0.0181, 0.0186],
      [-0.0039, -0.0042, -0.0045, -0.0048],
      [0.0035, 0.0063, 0.0091, 0.0119],
      [0.0109, 0.0168, -0.0174, -0.0115],
      [0.0183, -0.0128, -0.0038, 0.0052],
      [-0.0144, -0.0023, 0.0098, -0.0182],
      [-0.007, 0.0082, -0.0167, -0.0015],
      [0.0004, 0.0187, -0.0031, 0.0152],
      [0.0078, -0.0109, 0.0105, -0.0082],
      [0.0152, -0.0004, -0.016, 0.0085],
      [-0.0175, 0.0101, -0.0024, -0.0149],
      [-0.0101, -0.0195, 0.0112, 0.0018],
      [-0.0027, -0.009, -0.0153, 0.0185],
      [0.0047, 0.0015, -0.0017, -0.0049],
      [0.0121, 0.012, 0.0119, 0.0118],
      [0.0195, -0.0176, -0.0146, -0.0116],
      [-0.0132, -0.0071, -0.001, 0.0051],
      [-0.0058, 0.0034, 0.0126, -0.0183],
      [0.0016, 0.0139, -0.0139, -0.0016],
      [0.009, -0.0157, -0.0003, 0.0151],
      [0.0164, -0.0052, 0.0133, -0.0083],
      [-0.0163, 0.0053, -0.0132, 0.0084],
      [-0.0089, 0.0158, 0.0004, -0.015],
      [-0.0015, -0.0138, 0.014, 0.0017],
      [0.0059, -0.0033, -0.0125, 0.0184],
      [0.0133, 0.0072, 0.0011, -0.005],
      [-0.0194, 0.0177, 0.0147, 0.0117],
      [-0.012, -0.0119, -0.0118, -0.0117],
      [-0.0046, -0.0014, 0.0018, 0.005],
      [0.0028, 0.0091, 0.0154, -0.0184],
      [0.0102, 0.0196, -0.0111, -0.0017],
      [0.0176, -0.01, 0.0025, 0.015],
      [-0.0151, 0.0005, 0.0161, -0.0084],
      [-0.0077, 0.011, -0.0104, 0.0083],
      [-0.0003, -0.0186, 0.0032, -0.0151],
      [0.0071, -0.0081, 0.0168, 0.0016],
      [0.0145, 0.0024, -0.0097, 0.0183],
      [-0.0182, 0.0129, 0.0039, -0.0051],
      [-0.0108, -0.0167, 0.0175, 0.0116],
      [-0.0034, -0.0062, -0.009, -0.0118],
      [0.004, 0.0043, 0.0046, 0.0049],
      [0.0114, 0.0148, 0.0182, -0.0185],
      [0.0188, -0.0148, -0.0083, -0.0018],
      [-0.0139, -0.0043, 0.0053, 0.0149],
      [-0.0065, 0.0062, 0.0189, -0.0085],
      [0.0009, 0.0167, -0.0076, 0.0082],
      [0.0083, -0.0129, 0.006, -0.0152],
      [0.0157, -0.0024, 0.0196, 0.0015],
      [-0.017, 0.0081, -0.0069, 0.0182],
      [-0.0096, 0.0186, 0.0067, -0.0052],
      [-0.0022, -0.011, -0.0198, 0.0115],
      [0.0052, -0.0005, -0.0062, -0.0119],
      [0.0126, 0.01, 0.0074, 0.0048],
      [0.02, -0.0196, -0.0191, -0.0186],
      [-0.0127, -0.0091, -0.0055, -0.0019],
      [-0.0053, 0.0014, 0.0081, 0.0148],
      [0.0021, 0.0119, -0.0184, -0.0086],
      [0.0095, -0.0177, -0.0048, 0.0081],
      [0.0169, -0.0072, 0.0088, -0.0153],
      [-0.0158, 0.0033, -0.0177, 0.0014],
      [-0.0084, 0.0138, -0.0041, 0.0181],
      [-0.001, -0.0158, 0.0095, -0.0053],
      [0.0064, -0.0053, -0.017, 0.0114],
      [0.0138, 0.0052, -0.0034, -0.012],
      [-0.0189, 0.0157, 0.0102, 0.0047],
      [-0.0115, -0.0139, -0.0163, -0.0187],
      [-0.0041, -0.0034, -0.0027, -0.002],
      [0.0033, 0.0071, 0.0109, 0.0147],
      [0.0107, 0.0176, -0.0156, -0.0087],
      [0.0181, -0.012, -0.002, 0.008],
      [-0.0146, -0.0015, 0.0116, -0.0154],
      [-0.0072, 0.009, -0.0149, 0.0013],
    ];
    const signals = [];
    const returns = [];
    for (const [t, row] of observations.entries()) {
      const period = t + 1;
      returns.push({ entity: 'Index', period, available: period, value: 0 });
      for (const [entity, score, value] of [
        ['A1', 1, row[0]],
        ['A2', 2, row[1]],
        ['A3', 3, row[2]],
        ['A4', 4, row[3]],
      ]) {
        if (t < 240)
          signals.push({ entity, period: t, available: t, member: true, values: [score] });
        returns.push({ entity, period, available: period, value });
      }
    }
    const spec = {
      names: ['score'],
      signal: 'score',
      benchmark: 'Index',
      cash: 'Index',
      returns,
      signals,
      as_of: 251,
      horizons: [12],
      delays: [0],
      quantiles: 2,
      level: 0.95,
    };
    const { study, premia } = econ.evaluateSignals(spec).horizons[0];
    // R signal_evaluation.R inference() on the 240 12-period paths.
    // Equal-weight high-minus-low and lm(return ~ score), Parzen HAC, Student tails.
    for (const [estimate, mean, se, p] of [
      [study.delays[0].spread, 0.001832326166081512, 0.004240166134115782, 0.680758768289799],
      [
        premia.delays[0].coefficients[1],
        0.001825500802700326,
        0.001277320862856609,
        0.2029454549613222,
      ],
    ]) {
      equal(estimate.kernel, 'parzen');
      equal(estimate.bandwidth, 47);
      equal(estimate.disjoint_windows, 20);
      close(estimate.reference_df, 5.99286544747307);
      close(estimate.mean, mean);
      close(estimate.std_error, se);
      close(estimate.p_value, p);
    }
    const short = econ.evaluateSignals({ ...spec, signals: signals.slice(0, 48) });
    const result = short.horizons[0].study.delays[0].spread;
    equal(result.disjoint_windows, 1);
    equal(result.p_value, null);
    close(result.mean, -0.012292273564750386);
    equal(result.unavailable.includes('disjoint'), true);
  },

  'residual diagnostics, distribution refits and regime filtering'(econ) {
    const y = [
      -1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9,
    ];
    const lm = econ.archLm(y, { lags: 2 });
    // Auxiliary least squares on 22 lag pairs.
    close(lm.statistic, 12.428996745738951);
    close(lm.r_squared, 0.564954397533589);
    const fit = econ.distributionFit(y, { family: 'normal', seed: 42, replications: 19 });
    close(fit.location, 0);
    const switching = econ.markovSwitching(y);
    // R nlminb on the stationary two-state Gaussian likelihood. Allow
    // 1e-5 relative optimizer error in variance and 1e-6 in probabilities.
    equal(Math.abs(switching.variances[0] - 0.6572853757508179) < 0.000006, true);
    equal(Math.abs(switching.variances[1] - 81.72875058161345) < 0.0008, true);
    const filtered = [
      [0.830913323125973, 0.1690866768740268],
      [0.968642349638496, 0.031357650361504],
      [0.962456448923598, 0.0375435510764023],
      [0.982071277283695, 0.0179287227163051],
      [0.967437767648406, 0.0325622323515939],
      [0.962225023565838, 0.0377749764341617],
      [0, 1],
      [0, 1],
      [0, 1],
      [0, 1],
      [0, 1],
      [0, 1],
      [0.425633836156509, 0.5743661638434908],
      [0.809664309116333, 0.1903356908836671],
      [0.966177109303199, 0.0338228906968012],
      [0.961982421202255, 0.0380175787977454],
      [0.963855067307631, 0.0361449326923687],
      [0.982199159950134, 0.0178008400498661],
      [0, 1],
      [0, 1],
      [0, 1],
      [0, 1],
      [0, 1],
      [0, 1],
    ];
    equal(switching.filtered.length, filtered.length);
    filtered.forEach((pair, i) =>
      pair.forEach((value, j) => equal(Math.abs(switching.filtered[i][j] - value) < 1e-6, true))
    );
  },

  'volatility forecasts start with next conditional variance'(econ) {
    const y = [
      0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2, -1.5, 1.7, -1.9, 1.2, -1, 0.4, -0.3, 0.3, -0.2, 0.3, -0.2,
      1.6, -1.3, 1.9, -1.6, 1.3, -1, 0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
    ];
    const fit = econ.garch(y, {});
    const path = econ.volatilityForecast(fit, { horizon: 2, seed: 42 });
    // Gaussian likelihood with fixed initial second moment. Newton score
    // solution on the beta=0 boundary, positive one-sided loss derivative.
    // 1e-6 absolute covers optimizer termination in variance and shock units.
    for (const [actual, expected] of [
      [fit.omega, 0.388731690034372],
      [fit.alpha, 0.563148253946345],
      [fit.beta, 0],
      [fit.next_variance, 0.439415032889543],
      [path.variance[0], 0.439415032889543],
      [path.variance[1], 0.636187498563894],
      [path.volatility[0], 0.662883875870837],
      [path.volatility[1], 0.797613627368473],
    ]) {
      equal(Math.abs(actual - expected) < 1e-6, true);
    }
  },

  'signed VaR and expected shortfall backtest only matured dates'(econ) {
    const actual = [-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06];
    const threshold = Array(8).fill(-0.03);
    const spec = { confidence: 0.95 };
    const result = econ.riskBacktest(actual, threshold, Array(8).fill(-0.05), spec);
    equal(result.breaches, 3);
    close(result.mean_breach_actual, -0.05);
    const history = econ.riskReplay(actual, {
      ...spec,
      periods: [1, 2, 3, 4, 5, 6, 7, 8],
      window: 4,
      model: 'historical',
    });
    equal(history.backtest.n_obs, 4);
    equal(history.forecasts[0].issued, 4);
    equal(history.forecasts[0].breached, false);
    equal(history.forecasts[3].breached, true);
    close(history.forecasts[0].es, -0.05);
  },
};
