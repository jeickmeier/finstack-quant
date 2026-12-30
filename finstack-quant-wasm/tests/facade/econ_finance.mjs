import { verify } from './econ_empirical.mjs';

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
    x: rows.reduce((sum, row) => sum + row[0], 0) / rows.length,
    xy: rows.reduce((sum, row) => sum + row[0] * row[1], 0) / rows.length,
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
  'pair formation, basket projection and causal signals'(econ) {
    const names = ['a', 'b', 'c'];
    const distances = econ.pairDistances(
      [
        [2, 4, 8],
        [4, 4, 16],
        [2, 6, 8],
      ],
      names
    );
    equal(JSON.stringify(distances), '[[0,1.25,0],[1.25,0,1.25],[0,1.25,0]]');
    const levels = econ.basketSpread(
      [
        [2, 1, 1],
        [6, 2, 2],
        [5, 1, 1],
      ],
      [1, -1, -1]
    );
    equal(JSON.stringify(levels), '[0,2,3]');
    equal(JSON.stringify(econ.spreadScores([0, 2], [4, 2, 0])), '[3,1,-1]');
    equal(JSON.stringify(econ.rollingSpreadScores([0, 2, 4, 2, 0], 2)), '[3,-1,-3]');
    const targets = econ.bandPositions([3, 3, 1, 2, 1, 0.5, -2, -1, 3, 0, -2], 2, 0.5);
    equal(JSON.stringify(targets), '[0,0,0,-1,-1,0,1,1,0,0,1]');
    // Independent NumPy VAR projection documented in econ/tests/diagnostic.rs.
    const x = [
      [1, 2, 4],
      [2, 4, 3],
      [3, 5, 6],
      [5, 2, 2],
      [2, 7, 8],
      [6, 8, 4],
      [9, 2, 1],
      [4, 8, 7],
      [3, 9, 6],
      [7, 3, 4],
      [8, 7, 3],
      [2, 8, 2],
    ];
    const w = econ.leastPredictableBasket(x, names);
    close(w[0], 0.8015241554693517);
    close(w[1], -0.306518611947481);
    close(w[2], 1);
    const fit = econ.constrainedBasket(x, {
      names: ['a', 'b', 'c'],
      grid: [-2, -1, 0, 1, 2],
      gross_units: 4,
      max_net_units: 0,
      max_legs: 3,
      min_std: 1.5,
      max_std: 2,
      exposures: [{ loadings: [1, 2, -1], lower: 0, upper: 1 }],
      turnover: { previous_units: [2, 0, -2], max_units: 2 },
    });
    equal(JSON.stringify(fit.units), '[2,-1,-1]');
    equal(JSON.stringify(fit.weights), '[0.5,-0.25,-0.25]');
    equal(fit.feasible, 2);
    equal(fit.turnover_units, 2);
    equal(fit.exposures[0], 0.25);
    close(fit.spread_std, 1.9402223609466405);
    close(fit.predictability, 0.17622251878464326);
    close(fit.lower_bound, 5.656469250114321e-5);
  },
  'four-leg vine and exact subsets match independent R controls'(econ) {
    const names = ['a', 'b', 'c', 'd'];
    const x = [
      [3, 3, 11, 13],
      [18, 16, 1, 6],
      [2, 2, 12, 9],
      [5, 15, 2, 16],
      [12, 3, 17, 8],
      [13, 9, 12, 7],
      [10, 7, 3, 10],
      [6, 9, 18, 17],
      [10, 4, 15, 18],
      [10, 2, 3, 8],
      [6, 12, 18, 10],
      [16, 9, 17, 11],
      [16, 11, 6, 17],
      [3, 7, 10, 12],
      [4, 13, 8, 2],
      [3, 5, 10, 13],
    ];
    const fit = econ.mixedVine(x, {
      names,
      training: 12,
      student_df: 5,
      selection: {
        mode: 'per_edge',
        families: [['student_t', 'gaussian', 'frank'], ['student_t', 'clayton'], ['gumbel']],
      },
    });
    equal(fit.edges[0][0].family, 'student_t');
    equal(fit.probabilities.length, 4);
    equal(Math.abs(fit.probabilities[1] - 0.3530410737594892) < 5e-7, true);
    const auto = econ.mixedVine(x, {
      names,
      training: 12,
      student_df: 5,
      selection: {
        mode: 'automatic',
        families: [
          'independence',
          'gaussian',
          'student_t',
          'clayton',
          'gumbel',
          'frank',
          'clayton90',
          'clayton180',
          'clayton270',
          'gumbel90',
          'gumbel180',
          'gumbel270',
        ],
      },
    });
    equal(auto.edges[0][2].family, 'clayton90');
    equal(auto.edges[2][0].family, 'independence');
    close(auto.edges[0][2].aic, -4.8910391127696);
    equal(Math.abs(auto.probabilities[1] - 0.224218110376211) < 5e-7, true);
    const sparse = econ.sparseBasket(x, { names, max_legs: 3, search: 'exhaustive' });
    equal(JSON.stringify(sparse.evaluated), '[6,4]');
    equal(JSON.stringify(sparse.selected), '["b","c","d"]');
    close(sparse.path[1], 0.0118652883755105);
  },
  'relative value methods match independent R controls'(econ) {
    const names = ['a', 'b', 'c'];
    const x = [
      [1, 2, 4],
      [2, 4, 3],
      [3, 5, 6],
      [5, 2, 2],
      [2, 7, 8],
      [6, 8, 4],
      [9, 2, 1],
      [4, 8, 7],
      [3, 9, 6],
      [7, 3, 4],
      [8, 7, 3],
      [2, 8, 2],
    ];
    const fit = econ.partialCointegration(
      [4, 3, 6, 2, 8, 4, 1, 7, 6, 4, 3, 2],
      [1, 2, 3, 5, 2, 6, 9, 4, 3, 7, 8, 2],
      10,
      [-0.5, 0, 0.5, 0.8],
      [0, 0.25, 0.5, 0.75, 1]
    );
    close(fit.beta, -0.8045834294976081);
    close(fit.transient[11], -2.5578732166837388);
    const vine = econ.vineScores(x, names, 8);
    close(vine.probabilities[0], 0.03240930771717486);
    close(vine.probabilities[3], 0.00002864147309422478);
    close(econ.ouPassage(-0.5, 1, 0, 1, 1), 4.731392761083201);
    const cycle = econ.ouThresholds(0, 1, 1, 0.5);
    close(cycle.exit, 0.7786247197212174);
    close(cycle.cycle_time, 6.871890462090074);
    const sparse = econ.sparseBasket(x, { names, max_legs: 2, search: 'forward' });
    equal(JSON.stringify(sparse.selected), '["a","c"]');
    close(sparse.weights[0], 0.7306148841409833);
    const groups = econ.pairClusters(x, names, 0.501);
    equal(JSON.stringify(groups.labels), '[0,1,0]');
    const residuals = econ.kernelResiduals(x, names, 8, 1, 0.1);
    equal(residuals.length, 4);
    close(residuals[0], -0.9110789199625691);
    close(residuals[3], -5.732742407865034);
  },
  'corrected DCC separates training covariance history from held-out periods'(econ) {
    const spec = econ.schema.get('dcc_spec.schema.json').examples[0];
    const fit = econ.dcc({ ...spec, corrected: true });
    equal(fit.corrected, true);
    equal(fit.history[0].period, 1);
    equal(fit.history[20].period, 21);
    equal(fit.history.length, 21);
    equal(fit.forecasts[0].period, 22);
    // Raw second moments and corrected profile from tests/reference/conditional_covariance.R.
    close(fit.history[0].covariance[0], 0.0007);
    close(fit.history[0].covariance[3], 0.00052380952380952);
    equal(Math.abs(fit.target[1] - 0.29182806782554) <= 1e-5, true);
    equal(Math.abs(fit.forecasts[0].covariance[1] - 0.00036472068448305) <= 1e-8, true);
  },

  'joint inference preserves common dates and adjusts a family of hypotheses'(econ) {
    const data = [
      [0, 1],
      [1, 4],
      [2, 1],
      [3, 2],
      [4, 5],
    ];
    const spec = { names: ['x', 'y'], seed: 42, block_length: 2, replications: 99 };
    const family = econ.jointMetricTest(data, jointMean, {
      ...spec,
      null_values: { x: 1, xy: 6 },
    });
    equal(family.metrics[0].name, 'x');
    close(family.metrics[0].estimate, 2);
    close(family.metrics[1].estimate, 6.4);
    close(family.covariance[0][1], family.covariance[1][0]);
    for (const test of family.metrics) {
      equal(test.adjusted_p_value >= test.p_value, true);
      equal(test.simultaneous_lower <= test.lower, true);
      equal(test.simultaneous_upper >= test.upper, true);
    }
    const single = econ.jointMetricTest(Float64Array.from(data.flat()), jointScalar, {
      ...spec,
      alternative: 'greater',
    });
    close(single.metrics[0].std_error, family.metrics[1].std_error);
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
    close(deflated.p_value + deflated.probability, 1);
    const spec = { names: ['fund'], seed: 42, block_length: 2, replications: 99 };
    const losses = returns.map((value) => [-value]);
    for (const test of [econ.realityCheck, econ.spaTest]) {
      const result = test(Array(6).fill(0), losses, spec);
      close(result.differences[0], 0.08 / 6);
      equal(result.p_value > 0 && result.p_value <= 1, true);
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
    close(wald.statistic, ((fit.coefficients[1] - 1) / fit.std_errors[1]) ** 2);
    const rolling = econ.rollingLinear(x, y, { ...regression, ...hac, periods, window: 4 });
    equal(rolling.end_periods.join(','), '5,6,7,8,9');
    const slopes = econ.exhibit({
      title: 'Rolling exposure',
      source: 'Four observations per window',
      x_label: 'Window end',
      x_unit: 'period',
      variables: ['x'],
      data: { rolling: { fit: rolling, units: ['USD', 'USD per contract'] } },
    });
    // R lm(y ~ x) on each four-row window, including the calendar gap in the first two.
    verify(
      slopes.panels[0].series[0],
      {
        x: [5, 6, 7, 8, 9],
        y: [2, 2, 1.6, 0.5, 1.4],
        unit: 'USD per contract',
        band: { kind: 'confidence', level: 0.95 },
      },
      'rolling slopes',
      1e-10
    );
    const classical = { ...regression, covariance: 'classical' };
    equal(econ.chowTest(x, y, 4, classical).denominator_df, 4);
    equal(econ.cusumTest(econ.linear(x, y, classical)).n_obs, 8);
  },

  'stationarity, uncertainty and continuous-time calibration agree on levels'(econ) {
    const study = econ.reversionReport(spread, report);
    close(
      study.kpss.statistic,
      econ.kpss(spread, { bandwidth: 2, regression: 'constant' }).statistic
    );
    const vr = econ.varianceRatio(spread, report.horizons);
    close(study.variance_ratio.tests[1].ratio, vr.tests[1].ratio);
    const interval = econ.halfLifeInterval(spread, report.interval);
    close(study.half_life_interval.phi_lower, interval.phi_lower);
    const ou = econ.ouFit(spread, 0.25);
    close(ou.half_life, interval.half_life * 0.25);
    close(Math.exp(-ou.speed * 0.25), interval.phi);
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
    const data = periods.map((i) => [2 * i + spread[i % 16], i + ((i * 7) % 3)]);
    const study = econ.spreadStudy(data, { names, periods, train_end: 31, report });
    equal(study.holdout.n_obs, 32);
    close(study.weights[1], -study.engle_granger.hedge_ratio);
    close(
      study.holdout_z_scores[0],
      (study.holdout_spread[0] - study.training_mean) / study.training_std
    );
  },

  'forward returns freeze membership before measuring signal strength'(econ) {
    const ids = ['A', 'B', 'C', 'D'];
    const signals = ids.map((entity, i) => ({ entity, period: 1, available: 1, values: [i] }));
    signals.push({ ...signals[0], available: 2, values: [99] });
    const panel = econ.forwardReturns({
      names: ['x'],
      horizon: 1,
      delays: [0],
      as_of: 2,
      signals,
      returns: ids.map((entity, i) => ({ entity, period: 2, available: 2, value: i * 0.01 })),
    });
    equal(panel.rows.length, 4);
    equal(panel.rows[0].values[0], 0);
    const study = econ.signalStudy(panel, { signal: 'x', quantiles: 2, bandwidth: 0 });
    close(study.delays[0].ic.mean, 1);
    const premia = econ.famaMacbeth(panel, { bandwidth: 0 });
    close(premia.delays[0].coefficients[1].mean, 0.01);
  },

  'overlapping signal windows use calendar support for each date mean'(econ) {
    const signals = [];
    const returns = [];
    for (let t = 0; t < 251; t++) {
      const period = t + 1;
      returns.push({ entity: 'Index', period, available: period, value: 0 });
      for (let i = 1; i <= 4; i++) {
        const entity = `A${i}`;
        const value = ((((i * 31 + 43) * period) % 401) - 200) * 0.0001;
        if (t < 240) signals.push({ entity, period: t, available: t, member: true, values: [i] });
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
    for (const estimate of [study.delays[0].spread, premia.delays[0].coefficients[1]]) {
      equal(estimate.kernel, 'parzen');
      equal(estimate.bandwidth, 47);
      equal(estimate.disjoint_windows, 20);
      close(estimate.reference_df, 5.99286544747307);
      equal(Number.isFinite(estimate.p_value), true);
    }
    const short = econ.evaluateSignals({ ...spec, signals: signals.slice(0, 48) });
    const result = short.horizons[0].study.delays[0].spread;
    equal(result.disjoint_windows, 1);
    equal(result.p_value, null);
    equal(Number.isFinite(result.mean), true);
    equal(result.unavailable.includes('disjoint'), true);
  },

  'residual diagnostics, distribution refits and regime filtering'(econ) {
    const y = [
      -1, 0, 1, 0, -1, 1, 10, -11, 8, -9, 10, -6, 1, -1, 0, 1, -1, 0, 8, -11, 11, -9, 8, -9,
    ];
    const lm = econ.archLm(y, { lags: 2 });
    close(lm.statistic, (y.length - 2) * lm.r_squared);
    const fit = econ.distributionFit(y, { family: 'normal', seed: 42, replications: 19 });
    close(fit.location, y.reduce((s, v) => s + v, 0) / y.length);
    const switching = econ.regime({
      y,
      names: [],
      x: [],
      lags: 0,
      train_rows: y.length,
    });
    equal(switching.means[0] <= switching.means[1], true);
    // statsmodels MarkovRegression controls and optimizer tolerances in econ/tests/fit.rs.
    const regimes = econ.report({ model: { kind: 'regime', fit: switching, response: 'return' } });
    verify(
      regimes,
      {
        equations: ['return [state 1]', 'return [state 2]'],
        coefficient_band: 'unavailable',
        log_likelihood: -67.37583738139641,
      },
      'regime likelihood',
      1e-8
    );
    const means = econ.reportTable(regimes).columns[2].data.values;
    verify(means[0], -0.0242718125795162, 'low-state mean', 2e-6);
    verify(means[1], 0.0217479631024831, 'high-state mean', 2e-5);
    close(switching.durations[0] * switching.transition[0][1], 1);
    close(switching.durations[1] * switching.transition[1][0], 1);
    equal(switching.filtered.length, y.length);
    for (const [a, b] of switching.filtered) close(a + b, 1);
  },

  'volatility forecasts start with next conditional variance'(econ) {
    const y = [
      0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2, -1.5, 1.7, -1.9, 1.2, -1, 0.4, -0.3, 0.3, -0.2, 0.3, -0.2,
      1.6, -1.3, 1.9, -1.6, 1.3, -1, 0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
    ];
    const fit = econ.garch(y, {});
    const path = econ.volatilityForecast(fit, { horizon: 2, seed: 42 });
    close(path.variance[0], fit.next_variance);
    close(path.variance[1], fit.omega + fit.persistence * fit.next_variance);
    close(path.volatility[1] ** 2, path.variance[1]);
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
    // Every trailing window contains the 5% loss. The final 6% loss has not matured at issuance.
    const comparison = econ.exhibit({
      title: 'Historical shortfall',
      source: 'Four trailing observations',
      x_label: 'Realization',
      x_unit: 'period',
      groups: ['actual', 'es'],
      data: { risk_replay: { fit: history, unit: 'decimal return' } },
    });
    verify(
      comparison.panels[0].series,
      [
        { group: 'actual', x: [5, 6, 7, 8], y: [0.01, 0.02, 0.03, -0.06] },
        { group: 'es', x: [5, 6, 7, 8], y: [-0.05, -0.05, -0.05, -0.05] },
      ],
      'matured returns and ES',
      1e-10
    );
  },
};
