import { ioCases } from './econ_io.mjs';
import { checkMonetary } from './econ_monetary.mjs';
import { workflowCases } from './econ_workflow.mjs';
import { checkVintages } from './econ_vintages.mjs';
import { empiricalCases, rejects } from './econ_empirical.mjs';
import { datedSystems } from './econ_dated.mjs';
import { core } from '../../index.js';
// The same public facade checks run in Node and the browser, with no host shims.
function equal(actual, expected) {
  if (actual !== expected) throw new Error(`Expected ${expected}, got ${actual}`);
}

function close(actual, expected) {
  if (!Number.isFinite(actual) || Math.abs(actual - expected) > 1e-10 + 1e-8 * Math.abs(expected)) {
    throw new Error(`Expected approximately ${expected}, got ${actual}`);
  }
}

// Small, well-conditioned R controls in 2026-12-29-inference.md.
function reference(actual, expected) {
  if (
    !Number.isFinite(actual) ||
    !Number.isFinite(expected) ||
    Math.abs(actual - expected) > 2e-12
  ) {
    throw new Error(`Expected ${expected}, got ${actual}`);
  }
}

function vector(actual, expected) {
  equal(actual.length, expected.length);
  expected.forEach((value, i) => close(actual[i], value));
}

const linearSpec = { names: ['x'], intercept: true, covariance: 'hc0', level: 0.95 };
const x = [-2, -1, 0, 1, 2];
const y = [0, 0, 2, 3, 5];

// The recorder identifies this callback by reference for the Python replay.
export function mean(sample) {
  equal(sample instanceof Float64Array, true);
  return core.mean(sample);
}

function quarterlySlot(origin, horizon) {
  const decision = origin * 90;
  const period = origin + horizon;
  return {
    id: `company-${origin}-${period}`,
    issuer: 'company',
    target: 'cash',
    unit: 'USD',
    origin,
    origin_end: decision,
    period,
    period_end: period * 90,
    decision,
    cutoff: decision - 1,
    slot: 'quarter-end',
    scenario: 'base',
    cohort: 'industrial',
  };
}

function cashRelease(slot, value, delay = 0) {
  return {
    id: `cash-${slot.period}-${delay}`,
    issuer: slot.issuer,
    target: slot.target,
    period: slot.period,
    available: slot.period_end + delay,
    value,
  };
}

export const econCases = {
  ...empiricalCases,
  ...ioCases,
  ...workflowCases,
  'New Keynesian policy rules, rate floor, estimation and intervention': checkMonetary,
  'growth release vintages and posterior retention': checkVintages,
  'dated system forecasts and historical reconstruction'(econ) {
    datedSystems(econ, equal, close, vector);
  },
  'two-sided HP components on the input calendar'(econ) {
    const spec = { y: [1, 2, 10, 4, 5], periods: [1, 2, 3, 4, 5], lambda: 1, iterations: 1 };
    const fit = econ.hp(spec);
    equal(JSON.stringify(fit.periods), '[1,2,3,4,5]');
    [1.2916666666666667, 3.75, 5.916666666666667, 5.75, 5.291666666666667].forEach((value, i) =>
      reference(fit.trend[i], value)
    );
    reference(fit.cycle[2], 4.083333333333333);
    const chart = econ.exhibit({
      title: 'Output gap',
      source: 'HP impulse',
      x_label: 'Quarter',
      x_unit: 'index',
      data: { hp: { fit, variable: 'output', unit: 'USD' } },
      groups: ['cycle'],
    });
    equal(chart.panels[0].series.length, 1);
    const cycle = chart.panels[0].series[0];
    equal(cycle.group, 'cycle');
    vector(cycle.x, [1, 2, 3, 4, 5]);
    reference(cycle.y[2], 4.083333333333333);
    const boosted = econ.hp({ ...spec, iterations: 2 });
    equal(boosted.iterations, 2);
    reference(boosted.trend[2], 6.71875);
    rejects('validation', () => econ.hp({ ...spec, periods: [1, 2, 3, 5, 6] }), /consecutive/);
  },
  'ordered Schur swap recovers planted shocks across coupled SVARMA blocks'(econ) {
    // Fixed real root and complex pair from econ/tests/reference/svarma.R.
    const coupled = econ.svarma({
      y: [
        [0, 1, -1],
        [-0.625, 0.5, 2.5],
        [-0.25, -1, 1],
        [1.875, 0.5, -1],
        [-2.625, -0.5, -0.5],
        [1.875, 0.5, -0.5],
      ],
      ar: [],
      ma: [
        [
          [2, 0.25, -0.125],
          [0, 0, -0.5],
          [0, 0.5, 0],
        ],
      ],
      impact: [
        [1, 0, 0],
        [0, 1, 0],
        [0, 0, 1],
      ],
      method: { kind: 'filter' },
      degrees_of_freedom: 6,
      root_tolerance: 1e-6,
      max_regimes: 4,
      trim: 0,
    });
    equal(coupled.regime_count, 4);
    equal(coupled.regimes[0].regime, 'mixed');
    equal(coupled.regimes[0].unstable, 1);
    const planted = [
      [0, 1, -1],
      [-1, 0, 2],
      [2, 0, 1],
      [-2, 1, -1],
      [1, -1, -1],
      [0, 0, 0],
    ];
    equal(coupled.regimes[0].shocks.length, planted.length);
    planted.forEach((row, i) => vector(coupled.regimes[0].shocks[i], row));
  },
  'overlapping Welch segments with ordinary circular Daniell smoothing'(econ) {
    const fit = econ.spectrum({
      y: [2, -1, 0, 5, 2, 3, -2, 3, 0, 1, -1, 0, 3],
      other: [-1, 2, 1, 0, 0, 5, 2, 1, -2, 3, 4, 3, 2],
      demean: true,
      taper: 0,
      segment_length: 7,
      overlap: 2,
      smooth: 1,
    });
    equal(fit.segments, 2);
    equal(fit.dropped_tail, 1);
    [0.3492731859888245, 0.5690951539070893, 1.360544217687075, 1.802720095478237].forEach(
      (value, i) => reference(fit.power[i], value)
    );
    [0.009454280465106013, 0.2533499808515342, 0.06434947319214203, 0.08280047932473368].forEach(
      (value, i) => reference(fit.coherence[i], value)
    );
  },
  'cross spectrum keeps signed phase and unresolved bins'(econ) {
    const spec = {
      y: [0, 1, 0, -1],
      other: [1, 0, -1, 0],
      periods: [0, 1, 2, 3],
      demean: true,
      taper: 0,
      overlap: 0,
      smooth: 0,
    };
    const fit = econ.spectrum(spec);
    equal(JSON.stringify(fit.frequency), '[0,0.25,0.5]');
    [0, 0.5, 0].forEach((value, i) => reference(fit.power[i], value));
    [0, -0.5, 0].forEach((value, i) => reference(fit.cross_imag[i], value));
    equal(fit.phase[0], null);
    reference(fit.phase[1], -1.5707963267948966);
    equal(fit.phase[2], null);
    equal(JSON.stringify(fit.coherence), '[null,1,null]');
    rejects('validation', () => econ.spectrum({ ...spec, periods: [0, 1, 3, 4] }), /consecutive/);
  },
  'wild cluster CR1 with enumerated and fixed multipliers'(econ) {
    // R offset regressions and dense cluster indicators from wild.R of the econ goldens.
    const design = [1, 2, 3, 4, 5, 6, 7, 8];
    const outcome = [1, 4, 3, 8, 9, 8, 10, 13];
    const base = {
      names: ['x'],
      intercept: true,
      clusters: [4, -1, 4, 3, 0, -1, 3, 0],
      term: 'x',
      nulls: [0, 1, 1.5, 1.7, 2],
      level: 0.75,
    };
    const signs = [
      [-1, -1, -1, -1],
      [1, -1, -1, -1],
      [1, 1, -1, -1],
      [-1, -1, 1, -1],
      [-1, -1, -1, 1],
      [-1, 1, -1, 1],
    ];
    const webb = [
      [-1, 2, 3, 1],
      [3, -1, 1, -2],
      [1, 1, -2, 3],
      [-3, 2, -1, 3],
      [-2, -3, 2, 1],
      [2, -2, -3, -1],
    ];
    for (const [restricted, weights, draws, counts, accepted] of [
      [true, 'exact', [], [2, 2, 14, 8, 2], [false, false, true, true, false]],
      [false, 'exact', [], [0, 2, 12, 10, 2], [false, false, true, true, false]],
      [true, 'rademacher', signs, [1, 1, 6, 3, 1], [false, false, true, true, false]],
      [false, 'rademacher', signs, [0, 1, 5, 4, 1], [false, false, true, true, false]],
      [true, 'webb', webb, [0, 0, 5, 2, 0], [false, false, true, true, false]],
      [false, 'webb', webb, [0, 2, 5, 4, 2], [false, true, true, true, true]],
    ]) {
      const fit = econ.wildCluster(design, outcome, { ...base, restricted, weights, draws });
      equal(fit.cluster_count, 4);
      equal(fit.replications, weights === 'exact' ? 16 : 6);
      equal(JSON.stringify(fit.exceedances), JSON.stringify(counts));
      equal(JSON.stringify(fit.accepted), JSON.stringify(accepted));
      reference(fit.estimate, 1.5476190476190479);
      reference(fit.std_error, 0.21914486395847158);
      equal(fit.statistics.length, 5);
      fit.statistics.forEach((statistic, i) =>
        reference(
          statistic,
          [
            7.062082221157257, 2.4988906321017996, 0.21729483757407067, -0.6953434802370206,
            -2.0643009569536583,
          ][i]
        )
      );
    }
    // NumPy PCG64 schedule and R CR1 controls in reference/2026-12-29-inference.md and reference/generators.md.
    for (const [replications, exceedances] of [
      [31, [3, 1, 24, 15, 3]],
      [2000, [88, 70, 1686, 954, 110]],
    ]) {
      const seeded = econ.wildCluster(design, outcome, {
        ...base,
        restricted: true,
        weights: 'webb',
        seed: 42,
        replications,
      });
      equal(seeded.seed, 42);
      equal(JSON.stringify(seeded.exceedances), JSON.stringify(exceedances));
    }
    rejects(
      'validation',
      () =>
        econ.wildCluster(design, outcome, {
          ...base,
          restricted: true,
          weights: 'webb',
          draws: [[0], [1]],
        }),
      /multiplier/
    );
  },

  'identical rows with and without a missing calendar period'(econ) {
    const values = [1, 3, 5, 8, 2, 9, 4];
    for (const [kernel, regular, dated] of [
      ['bartlett', 1.9744897959183676, 1.9336734693877553],
      ['tukey_hanning', 2.352776671759101, 2.400720394308438],
      ['quadratic_spectral', 2.523487117570883, 2.840716638522222],
      ['parzen', 1.7838010204081631, 1.3692602040816324],
    ]) {
      const spec = {
        other: [4, 0, 2, 1, 6, 3, 5],
        max_lag: 3,
        fit_df: 1,
        bandwidth: 3,
        kernel,
        demean: true,
      };
      const rows = econ.correlogram(values, spec);
      equal(JSON.stringify(rows.pair_counts), '[7,6,5,4]');
      reference(rows.acf[1], -0.303951367781155);
      reference(rows.ljung_box, 1.6684266980049145);
      reference(rows.long_run_covariance[0][1], regular);
      const calendar = econ.correlogram(values, { ...spec, periods: [1, 2, 3, 4, 5, 7, 8] });
      equal(JSON.stringify(calendar.pair_counts), '[7,5,4,4]');
      reference(calendar.acf[1], -0.09194528875379938);
      reference(calendar.long_run_covariance[0][1], dated);
      equal(calendar.ljung_box, null);
      equal(calendar.p_value, null);
    }
    const predictors = [1, 2, 3, 4, 5, 6, 7, 8];
    const outcome = [1, 4, 3, 8, 9, 8, 10, 13];
    const model = {
      ...linearSpec,
      periods: [-2, -1, 1, 4, 5, 6, 7, 8],
      covariance: { hac: { bandwidth: 2, kernel: 'bartlett' } },
    };
    reference(econ.linear(predictors, outcome, model).covariance[1][1], 0.00834204776644849);
    rejects(
      'validation',
      () => econ.linear(predictors, outcome, { ...model, periods: [1, 1, 2, 3, 4, 5, 6, 7] }),
      /increasing/
    );
  },

  'panel release cutoffs and explicit missing revisions'(econ) {
    const original = {
      id: 'r1',
      entity: 'A',
      period: 1,
      period_end: 15,
      available: 16,
      revision: 1,
      values: [10],
    };
    const spec = {
      names: ['sales'],
      units: ['USD'],
      peers: ['A'],
      data_cutoff: 30,
      as_of: 32,
      lag: 1,
      lead: 1,
      rows: [
        { ...original, id: 'r2', period: 2, period_end: 30, available: 32, values: [12] },
        original,
        { ...original, id: 'r3', available: 34, revision: 2, values: [null] },
      ],
    };
    const panel = econ.sample(spec);
    vector(panel.source_rows, [1, 0]);
    equal(panel.positions[2], null);
    equal(panel.exclusions.length, 1);
    equal(panel.exclusions[0].source_row, 2);
    equal(panel.exclusions[0].reason, 'not_released');
    equal(panel.leads[0][0], 12);
    equal(panel.lags[1][0], 10);
    equal(panel.differences[1][0], 2);
    equal(panel.lag_reasons[0][0], 'missing_period');
    const later = econ.sample({ ...spec, as_of: 34 });
    vector(later.source_rows, [2, 0]);
    equal(later.exclusions.length, 1);
    equal(later.exclusions[0].source_row, 1);
    equal(later.exclusions[0].reason, 'superseded');
    equal(later.present[0][0], false);
    equal(later.differences[1][0], null);
    equal(later.difference_reasons[0][0], 'missing_current');
    equal(later.difference_reasons[1][0], 'missing_value');
    equal(econ.schema.validate('sample_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('sample.schema.json', later).has_errors, false);
    rejects('validation', () => econ.sample({ ...spec, lag: 0 }));
    rejects('invalid_type', () => econ.sample(JSON.stringify(spec)));
  },

  'promoted forecasting kernels compose and validate schemas'(econ) {
    // NumPy least squares on the 11 lagged responses, with a constant
    // and contemporaneous orders. Forecast with lagged output 5 and orders 4.
    const x = [[1], [4], [0], [3], [6], [2], [5], [1], [4], [0], [3], [6]];
    const y = [1.5, 3.4, 1.8, 3.7, 5.6, 2, 3.9, 2.3, 4.2, 2.6, 2.5, 4.4];
    const periods = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    const ardlSpec = {
      names: ['orders'],
      orders: [{ p: 1, q: 0 }],
      seasonal: false,
    };
    const fit = econ.ardl(x, y, periods, ardlSpec);
    equal(fit.order.p, 1);
    vector(fit.coefficients, [1.87370084786858, -0.008579642217, 0.4728443731681]);
    equal(econ.schema.validate('ardl_spec.schema.json', ardlSpec).has_errors, false);
    equal(econ.schema.validate('ardl_fit.schema.json', fit).has_errors, false);
    rejects('invalid_type', () => econ.ardl(x, [1, undefined, ...y.slice(2)], periods, ardlSpec));
    rejects('invalid_type', () => econ.ardl(x, y, ['0', ...periods.slice(1)], ardlSpec));

    const predSpec = {
      history: [[11, 5]],
      drivers: [
        [11, [3]],
        [12, [4]],
      ],
      end: 12,
    };
    const pred = econ.predictArdl(fit, predSpec);
    vector(pred.periods, [12]);
    vector(pred.mean, [3.7221801294559453]);
    const report = econ.report({
      model: {
        kind: 'ardl',
        spec: ardlSpec,
        x: x.flat(),
        y,
        periods,
        response: 'output',
        predict: predSpec,
      },
    });
    vector(
      econ.reportTable(report).columns[2].data.values,
      [1.87370084786858, -0.008579642217, 0.4728443731681]
    );
    vector(econ.reportPredictionTable(report).columns[2].data.values, [3.7221801294559453]);
    equal(report.prediction_band, 'unavailable');
    const quarterly = {
      title: 'Quarterly output',
      source: 'Distributed lags',
      x_label: 'Fiscal quarter',
      x_unit: 'ordinal',
    };
    const target = { variable: 'output', unit: 'USD' };
    const residuals = econ.exhibit({ ...quarterly, data: { ardl: { fit, unit: 'USD' } } });
    // R lm(y[-1] ~ y[-12] + orders[-1]) drops quarter zero to form the lag.
    vector(residuals.panels[0].series[0].x, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    close(residuals.panels[0].series[0].y[0], -0.352208877215457);
    close(residuals.panels[0].series[0].y[10], -0.289317981334644);
    const forecast = econ.exhibit({
      ...quarterly,
      data: { ardl_prediction: { fit: pred, ...target } },
    });
    vector(forecast.panels[0].series[0].x, [12]);
    vector(forecast.panels[0].series[0].y, [3.7221801294559453]);
    equal(forecast.panels[0].series[0].band, null);
    equal(econ.schema.validate('ardl_prediction_spec.schema.json', predSpec).has_errors, false);
    equal(econ.schema.validate('ardl_prediction.schema.json', pred).has_errors, false);

    // Period, quarter end, release date, output, first-month order date, orders.
    const vintages = [
      [0, 0, 10, 2.4, -40, 3],
      [1, 90, 100, 3.5, 50, 6],
      [2, 180, 190, 2.5, 140, 2],
      [3, 270, 280, 3.6, 230, 5],
      [4, 360, 370, 1.8, 320, 1],
      [5, 450, 460, 2.9, 410, 4],
      [6, 540, 550, 4, 500, 7],
      [7, 630, 640, 3, 590, 3],
      [8, 720, 730, 3.3, 680, 6],
    ];
    const releases = vintages.map(([period, period_end, available, value]) => ({
      id: `q-${period}`,
      entity: 'macro',
      name: 'output',
      period,
      period_end,
      available,
      value,
    }));
    const monthly = vintages.map(([period, , , , available, value]) => ({
      id: `ord-${period}-1`,
      name: 'orders',
      period,
      month: 1,
      available,
      value,
    }));
    const nowcastSpec = {
      entity: 'macro',
      targets: ['output'],
      releases,
      monthly,
      rules: [
        { target: 'output', indicator: 'orders', aggregation: 'sum', weights: null, growth: false },
      ],
      calendar: vintages.map(([period, period_end]) => ({ period, period_end })),
      first: 8,
      last: 8,
      period_end: 720,
      cutoff: 710,
      previous_cutoff: null,
      window: null,
      min_history: 4,
      min_errors: 2,
    };
    const nowcastFit = econ.nowcast(nowcastSpec);
    // Output in periods 1-7 regressed on prior output and current orders by
    // NumPy least squares. At cutoff 710, the new predictor row is [1,3,6].
    vector(nowcastFit.means, [3.7686113188731]);
    equal(nowcastFit.rows[0].period, 8);
    equal(econ.schema.validate('nowcast_spec.schema.json', nowcastSpec).has_errors, false);
    equal(econ.schema.validate('nowcast_fit.schema.json', nowcastFit).has_errors, false);

    const varSpec = {
      names: ['orders'],
      history: periods.map((t) => [t, x[t]]),
      initial: null,
      current: 11,
      end: 12,
      max_lags: 1,
      scenarios: [
        {
          name: 'stress',
          restrictions: [
            {
              driver: 'orders',
              horizon: 1,
              unit: 'index',
              value: -0.5,
              relative: true,
              variance: 0,
            },
          ],
        },
      ],
    };
    const varFit = econ.conditionalVar(varSpec);
    equal(varFit.paths.length, 2);
    // OLS orders on a constant and own lag, then a -0.5 index point shock.
    equal(varFit.paths[0].first, 11);
    vector(varFit.paths[0].mean.flat(), [6, 1.5448430493273548]);
    vector(varFit.paths[1].mean.flat(), [6, 1.0448430493273548]);
    equal(econ.schema.validate('conditional_var_spec.schema.json', varSpec).has_errors, false);
    equal(econ.schema.validate('conditional_var_fit.schema.json', varFit).has_errors, false);

    const combSpec = {
      combination: { models: ['m1', 'm2'], method: 'inverse_mse', window: 2 },
      history: [
        { decision: 10, actual: 3, forecasts: [4, 5] },
        { decision: 20, actual: 3, forecasts: [4, 5] },
      ],
      current: [10, 6],
      draws: [
        [9, 11],
        [5, 7],
      ],
      probabilities: [0.25, 0.5, 0.75],
    };
    const comb = econ.combineForecasts(combSpec);
    close(comb.fit.weights[0], 0.8);
    close(comb.point, 9.2);
    const constrained = econ.combineForecasts({
      combination: { models: ['a', 'b'], method: 'granger_ramanathan', window: 2 },
      history: [
        { decision: 1, actual: 10, forecasts: [11, 12] },
        { decision: 2, actual: 10, forecasts: [11, 8] },
      ],
      current: [12, 7],
      draws: null,
      probabilities: null,
    });
    vector(constrained.fit.weights, [0.8, 0.2]);
    close(constrained.point, 11);
    equal(econ.schema.validate('combination_spec.schema.json', combSpec).has_errors, false);
    equal(econ.schema.validate('combination_result.schema.json', comb).has_errors, false);

    const simSpec = {
      fit,
      history: [[11, 5]],
      drivers: [],
      path: varFit.paths[0],
      end: 12,
      macro_innovations: null,
      simulation: { seed: 42, replications: 8, retain_draws: false },
    };
    const sim = econ.simulateArdl(simSpec);
    equal(sim.steps.length, 1);
    equal(sim.steps[0].distribution.successful, 8);
    const draws = { ardl_simulation: { fit: sim, ...target } };
    const interval = econ.exhibit({ ...quarterly, data: draws, level: 0.8 }).panels[0].series[0];
    vector(interval.x, [12]);
    equal(interval.band.kind, 'prediction');
    equal(interval.band.level, 0.8);
    rejects('validation', () => econ.exhibit({ ...quarterly, data: draws, level: 0.95 }));
    equal(econ.schema.validate('ardl_simulation_spec.schema.json', simSpec).has_errors, false);
    equal(econ.schema.validate('ardl_simulation.schema.json', sim).has_errors, false);
  },

  'matched forecasts and actual revisions visible at the cutoff'(econ) {
    const slot = quarterlySlot(2, 1);
    const key = { schedule_id: slot.id, issued: slot.cutoff };
    const spec = {
      as_of: slot.period_end + 1,
      schedule: [slot],
      models: ['challenger', 'management', 'seasonal'],
      forecasts: [
        { ...key, model: 'management', value: 110 },
        { ...key, model: 'seasonal', value: 96 },
        {
          ...key,
          model: 'challenger',
          value: 101,
          lower: 99,
          upper: 103,
          p10: 98,
          p50: 101,
          p90: 104,
        },
      ],
      actuals: [cashRelease(slot, 100), cashRelease(slot, 999, 2)],
    };
    const result = econ.evaluateForecasts(spec);
    equal(result.matched, 1);
    equal(result.excluded, 0);
    equal(result.rows[0].actual_row, 0);
    equal(result.rows[0].actual_available, slot.period_end);
    equal(result.rows[0].schedule.id, slot.id);
    vector(result.rows[0].forecast_rows, [2, 0, 1]);
    vector(result.rows[0].errors, [1, 10, -4]);
    equal(result.loss, 'absolute');
    const summary = result.summaries[0];
    close(summary.scores.challenger.mae, 1);
    close(summary.scores.challenger.bias, 1);
    close(summary.scores.challenger.rmse, 1);
    close(summary.scores.challenger.coverage, 1);
    close(summary.scores.challenger.interval.width, 6);
    equal(summary.scores.challenger.crossings, 0);
    const crossed = econ.evaluateForecasts({
      ...spec,
      forecasts: [
        ...spec.forecasts.slice(0, 2),
        { ...key, model: 'challenger', value: 101, p50: 101, crossed: true },
      ],
    });
    const diagnostic = crossed.summaries[0].scores.challenger;
    equal(diagnostic.crossings, 1);
    equal(crossed.cohorts[0].crossings.challenger, 1);
    equal(diagnostic.interval, null);
    vector(
      diagnostic.quantiles.map((q) => q.level),
      [0.5]
    );
    close(summary.scores.challenger.quantiles[1].pinball, 0.5);
    equal(summary.scores.challenger.calibration.statistic, null);
    equal(summary.comparisons.length, 3);
    close(summary.comparisons[0].mean_difference, -9);
    close(summary.comparisons[1].mean_difference, -3);
    close(summary.comparisons[0].relative_improvement, 0.9);
    equal(summary.comparisons[0].p_value, null);
    const incomplete = econ.evaluateForecasts({ ...spec, forecasts: spec.forecasts.slice(1) });
    equal(incomplete.matched, 0);
    equal(incomplete.counts.missing, 1);
    equal(incomplete.summaries[0].comparisons.length, 0);
    const noAttempts = econ.evaluateForecasts({ ...spec, forecasts: [] });
    equal(noAttempts.counts.missing, 3);
    const failed = econ.evaluateForecasts({
      ...spec,
      forecasts: [
        { ...key, model: 'management', reason: 'missing inputs' },
        ...spec.forecasts.slice(1),
      ],
    });
    equal(failed.counts.failed, 1);
    equal(failed.counts.missing, 0);
    const later = { ...spec, as_of: slot.period_end + 2 };
    const revised = econ.evaluateForecasts(later);
    equal(revised.rows[0].actual_row, 1);
    close(revised.summaries[0].scores.challenger.bias, -898);
    close(revised.summaries[0].scores.challenger.coverage, 0);
    const first = econ.evaluateForecasts({ ...later, policy: 'first' });
    equal(first.rows[0].actual_id, spec.actuals[0].id);
    close(first.summaries[0].scores.challenger.bias, 1);
    equal(econ.schema.validate('forecast_evaluation_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('forecast_evaluation.schema.json', result).has_errors, false);
    rejects('validation', () => econ.evaluateForecasts({ ...spec, schedule: [] }));
    rejects('validation', () =>
      econ.evaluateForecasts({ ...spec, schedule: [{ ...slot, origin_end: slot.decision - 1 }] })
    );
    rejects('validation', () =>
      econ.evaluateForecasts({ ...spec, forecasts: [{ ...spec.forecasts[0], steps: 0 }] })
    );
    rejects('validation', () =>
      econ.evaluateForecasts({
        ...spec,
        forecasts: spec.forecasts.map((point) => ({ ...point, issued: slot.decision })),
      })
    );
    rejects('invalid_type', () => econ.evaluateForecasts([]));
    for (const frequency of ['quarterly', 'monthly']) {
      rejects(
        'validation',
        () => econ.evaluateForecasts({ ...spec, frequency }),
        /unknown field `frequency`/
      );
    }
  },

  'named forecast models, reversed losses and exact calendar overlap'(econ) {
    const models = ['peer median', 'AR(1)'];
    const values = [3, 5, 2, 8, 7, 4, 6, 9];
    // Forecast inputs fixed independently of the observed release vector.
    const predictions = [
      [2, 5, 3, 7, 7, 5, 5, 9],
      [2, 5, 3, 10, 6, 4, 7, 11],
    ];
    const schedule = values.map((_, i) => quarterlySlot(i + 1, 2));
    const spec = {
      as_of: 1000,
      models,
      schedule,
      loss: 'squared',
      bootstrap: { seed: 83, replications: 20, block_length: 3 },
      forecasts: schedule.flatMap((slot, i) =>
        models.map((model, j) => ({
          schedule_id: slot.id,
          issued: slot.cutoff,
          base_period: i,
          base_id: `cash-${i}-0`,
          steps: 3,
          model,
          value: predictions[j][i],
        }))
      ),
      actuals: [
        ...[0, 1, 2].map((period) => cashRelease(quarterlySlot(period, 0), 0)),
        ...values.map((value, i) => cashRelease(schedule[i], value)),
      ],
    };
    const evaluation = econ.evaluateForecasts(spec);
    const group = evaluation.summaries[0];
    equal(group.horizon, 2);
    equal(group.tested_depth, 3);
    vector(group.lag_pairs, [8, 7, 6]);
    close(group.scores['peer median'].calibration.p_value, 0.2599577031628767);
    const [pair] = group.comparisons;
    equal(pair.first, models[0]);
    equal(pair.second, models[1]);
    equal(pair.adjustment, 'hln');
    close(pair.mean_difference, -0.875);
    // The depth-three Bartlett covariance is 139/96. The squared HLN factor is 30/64.
    close(pair.statistic, -1.4081596745627778);
    close(pair.p_value, 0.2019124135360132); // Two-sided Student, 7 df.

    const [block] = evaluation.cohorts[0].comparisons;
    // NumPy PCG64 stream zero. R-7 percentiles on 20 contiguous block draws.
    close(block.mean_difference, -0.875);
    close(block.lower, -1.071875);
    close(block.upper, 0.065625);
    const reversed = econ.evaluateForecasts({ ...spec, models: [...models].reverse() });
    const [reverse] = reversed.summaries[0].comparisons;
    close(reverse.statistic, 1.4081596745627778);
    close(reverse.p_value, 0.2019124135360132);
    for (const base of [
      { base_period: null, base_id: null, steps: 3 },
      { base_period: 0, base_id: 'cash-0-0', steps: 4 },
    ]) {
      const forecasts = spec.forecasts.slice();
      forecasts[2] = { ...forecasts[2], ...base };
      const report = econ.evaluateForecasts({
        ...spec,
        forecasts,
        bootstrap: { ...spec.bootstrap, block_length: 4 },
      });
      const descriptive = report.summaries[0];
      equal(descriptive.tested_depth, null);
      equal(typeof descriptive.inference_unavailable, 'string');
      close(descriptive.comparisons[0].mean_difference, -0.875);
      equal(descriptive.comparisons[0].p_value, null);
      equal(descriptive.scores['peer median'].calibration.p_value, null);
      const cohort = report.cohorts[0].comparisons[0];
      equal(cohort.lower, null);
      equal(cohort.upper, null);
      equal(typeof cohort.unavailable, 'string');
    }
    const gapped = econ.evaluateForecasts({
      ...spec,
      schedule: schedule.filter((_, i) => i !== 3),
      forecasts: spec.forecasts.filter((point) => point.schedule_id !== schedule[3].id),
    });
    vector(gapped.summaries[0].lag_pairs, [7, 5, 4]);
    equal(gapped.summaries[0].comparisons[0].adjustment, 'asymptotic');
    rejects('validation', () => econ.evaluateForecasts({ ...spec, models: ['cash', 'cash'] }));
    rejects('validation', () =>
      econ.evaluateForecasts({
        ...spec,
        models: [models[0], '__proto__'],
        forecasts: spec.forecasts.map((f) =>
          f.model === models[1] ? { ...f, model: '__proto__' } : f
        ),
      })
    );
  },

  'weighted forecast explanations reconcile drivers, release revisions and updates'(econ) {
    const spec = {
      target: 'FCF',
      period: 4,
      decision: 10,
      components: [
        { model: 'management', weight: 0.8, forecast: 10 },
        { model: 'challenger', weight: 0.2, forecast: 6, realized: 5 },
      ],
      actual: { first: 4, first_day: 20, latest: 3, latest_day: 30 },
      update: {
        decision: 15,
        components: [
          { model: 'management', weight: 0.8, forecast: 8, assumptions: 8 },
          { model: 'challenger', weight: 0.2, forecast: 6 },
        ],
      },
    };
    const report = econ.explainForecast(spec);
    close(report.forecast, 9.2);
    close(report.update.forecast, 7.6);
    close(report.update.change, -1.6);
    close(report.update.assumptions, -1.6);
    close(report.error.driver_error, 0.2);
    close(report.error.residual_error, 0.2);
    close(report.error.unattributed, 4.8);
    close(report.error.first_error, 5.2);
    close(report.error.revision, 1);
    close(report.error.latest_error, 6.2);
    equal(econ.schema.validate('explanation_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('forecast_explanation.schema.json', report).has_errors, false);
    rejects('validation', () =>
      econ.explainForecast({ ...spec, components: spec.components.slice(1) })
    );
    rejects('validation', () => econ.explainForecast({ ...spec, decision: 20 }));
    rejects('invalid_type', () => econ.explainForecast(JSON.stringify(spec)));
  },

  'event scoring and decisions at a shared review capacity'(econ) {
    const common = {
      decision: '2025-01-01',
      maturity: '2025-01-31',
      segment: 'trade',
      vintage: '2025Q1',
    };
    const spec = {
      as_of: '2025-01-31',
      capacity: 1,
      outcome: 'deterioration',
      rows: [
        { ...common, entity: 'A', probability: 0.8, policy_flag: false, event_date: '2025-01-11' },
        { ...common, entity: 'B', probability: 0.2, policy_flag: true },
      ],
    };
    const result = econ.evaluateEvents(spec);
    equal(result.overall.observed, 1);
    close(result.overall.brier, 0.04);
    close(result.overall.auc, 1);
    close(result.overall.model.precision, 1);
    close(result.overall.model.mean_lead_days, 10);
    equal(result.overall.policy.missed, 1);
    equal(result.segments.trade.observed, 1);
    equal(result.vintages['2025Q1'].observed, 1);
    equal(econ.schema.validate('event_evaluation_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('event_evaluation.schema.json', result).has_errors, false);
    const pending = econ.evaluateEvents({ ...spec, as_of: '2025-01-15' });
    equal(pending.overall.count, 0);
    equal(pending.decisions[0].exclusion, 'pending');
    equal(pending.decisions[0].model, true);
    equal(pending.decisions[1].model, false);
    spec.rows[0].probability = 0;
    equal(econ.evaluateEvents(spec).overall.log_loss, null);
    rejects('validation', () => econ.evaluateEvents({ ...spec, capacity: 0 }));
    rejects('invalid_type', () => econ.evaluateEvents(null));
  },

  'event groups keep user labels as own enumerable data properties'(econ) {
    const labels = ['__proto__', 'constructor', 'toString', '東京'];
    const result = econ.evaluateEvents({
      as_of: '2025-01-31',
      capacity: 1,
      outcome: 'deterioration',
      rows: labels.map((label, index) => ({
        entity: label,
        decision: '2025-01-01',
        maturity: '2025-01-31',
        segment: label,
        vintage: label,
        grade: label,
        probability: [0.2, 0.4, 0.6, 0.8][index],
        policy_flag: false,
        event_date: '2025-01-11',
      })),
    });
    for (const group of [result.segments, result.vintages, result.grades]) {
      equal(Object.getPrototypeOf(group), Object.prototype);
      equal(Object.keys(group).length, labels.length);
      const saved = JSON.parse(JSON.stringify(group));
      for (const [index, label] of labels.entries()) {
        equal(Object.hasOwn(group, label), true);
        close(group[label].expected, [0.2, 0.4, 0.6, 0.8][index]);
        close(saved[label].expected, [0.2, 0.4, 0.6, 0.8][index]);
      }
    }
  },

  'binary logit probabilities, inference and prediction from a saved fit'(econ) {
    const spec = { names: ['signal'], intercept: true };
    const signal = new Float64Array([0, 0, 0, 0, 1, 1, 1, 1]);
    const fit = econ.logit(signal, [0, 0, 0, 1, 0, 1, 1, 1], spec);
    equal(fit.names.join(','), 'intercept,signal');
    equal(fit.n_obs, 8);
    equal(fit.ridge, 0);
    // Saturated binomial log odds and inverse Fisher information for two groups of four.
    vector(fit.coefficients, [-1.0986122886681098, 2.1972245773362196]);
    vector(fit.std_errors, [1.1547005383792515, 1.632993161855452]);
    vector(fit.probabilities, [0.25, 0.25, 0.25, 0.25, 0.75, 0.75, 0.75, 0.75]);
    close(fit.log_likelihood, -4.498681156950466);
    equal(econ.schema.validate('logit_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('logit_fit.schema.json', fit).has_errors, false);

    const saved = JSON.parse(JSON.stringify(fit));
    const probabilities = econ.predictLogit(saved, [[0], [0.5], [1]], spec.names);
    equal(probabilities instanceof Float64Array, true);
    vector(probabilities, [0.25, 0.5, 0.75]);
    vector(econ.predictLogit(fit, new Float64Array([-1000, 1000]), spec.names), [0, 1]);
    rejects('invalid_type', () => econ.predictLogit(fit, [1], [1]));
    rejects('validation', () => econ.predictLogit(fit, [1], ['other']));
    rejects('validation', () => econ.predictLogit(fit, [[0, 1], []], spec.names));
    rejects('validation', () => econ.predictLogit({ ...fit, coefficients: [] }, [1], spec.names));

    const constant = econ.logit([], [0, 1, 1, 1], { names: [], intercept: true });
    vector(constant.coefficients, [1.0986122886681098]);
    vector(econ.predictLogit(constant, [], []), [0.75]);
    rejects('validation', () => econ.predictLogit(constant, [[], []], []));
  },

  'logit separation, ridge penalty and binary outcome checks'(econ) {
    const spec = { names: ['signal'], intercept: true };
    const signal = [[-1], [-1], [1], [1]];
    const outcomes = [0, 0, 1, 1];
    rejects('validation', () => econ.logit(signal, outcomes, spec));
    rejects('validation', () => econ.logit([-1, 0, 0, 1], outcomes, spec));
    rejects('validation', () => econ.logit(signal, [0, 0, 0, 0], spec));
    rejects('validation', () => econ.logit(signal, [0, 0.5, 1, 0], spec));
    rejects('invalid_type', () => econ.logit(signal, [0, true, 1, 0], spec));
    rejects('validation', () => econ.logit(signal, [0, 1, 1, 0], { ...spec, ridge: -1 }));

    // At slope log(3), the summed likelihood score and the penalty derivative are both 1.
    const fit = econ.logit(signal, outcomes, { ...spec, ridge: 0.9102392266268374 });
    vector(fit.coefficients, [0, 1.0986122886681098]);
    vector(fit.probabilities, [0.25, 0.25, 0.75, 0.75]);
    close(fit.log_likelihood, -1.1507282898071236);
    equal(fit.std_errors, null);
    equal(econ.schema.validate('logit_fit.schema.json', fit).has_errors, false);
  },

  'quantile regression, adjacent crossings and independent resampling'(econ) {
    const spec = { names: ['group'], intercept: true, quantiles: [0.25, 0.75] };
    const group = new Float64Array([0, 0, 0, 0, 0, 1, 1, 1, 1, 1]);
    const outcomes = [-2, -1, 0, 1, 2, 3, 4, 6, 8, 9];
    const fit = econ.quantile(group, outcomes, spec);
    vector(fit.coefficients[0], [-1, 5]);
    vector(fit.coefficients[1], [1, 7]);
    equal(fit.crossings, 0);
    equal(fit.uncertainty, null);
    const saved = JSON.parse(JSON.stringify(fit));
    const result = econ.predictQuantile(saved, [[1], [-2]], spec.names);
    vector(result.predictions[0], [4, -11]);
    vector(result.predictions[1], [8, -13]);
    equal(result.crossings, 1);
    equal(econ.schema.validate('quantile_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('quantile_fit.schema.json', fit).has_errors, false);
    equal(econ.schema.validate('quantile_prediction.schema.json', result).has_errors, false);
    const median = econ.quantile([], [1, 2, 3, 4, 5, 6, 7, 8, 9], {
      names: [],
      intercept: true,
      quantiles: [0.5],
      bootstrap: { seed: 2026, replications: 20 },
    });
    vector(econ.predictQuantile(median, [], []).predictions[0], [5]);
    equal(median.uncertainty.cluster_count, null);
    equal(median.uncertainty.lower.length, 1);
    rejects('validation', () =>
      econ.quantile(group, outcomes, { ...spec, quantiles: [0.5, 0.25] })
    );
    rejects('validation', () => econ.predictQuantile(fit, [1], ['other']));
    rejects('invalid_type', () => econ.predictQuantile('fit', [1], spec.names));
  },

  'Huber weights, stored predictions and issuer bootstrap'(econ) {
    const signal = [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3];
    const clusters = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
    const outcomes = [
      1.7, 1.7, 3.7, 7.7, 1.9, 1.9, 3.9, 7.9, 2.1, 2.1, 4.1, 8.1, 2.3, 2.3, 4.3, 8.3,
    ];
    const spec = {
      names: ['x'],
      intercept: true,
      bootstrap: { seed: 17, replications: 20, clusters },
    };
    const fit = econ.robust(
      signal.map((v) => [v]),
      outcomes,
      spec
    );
    vector(fit.coefficients, [1, 2]);
    equal(fit.uncertainty.cluster_count, 4);
    equal(fit.uncertainty.failed, 0);
    equal(fit.uncertainty.lower.length, 2);
    equal(fit.uncertainty.upper.length, 2);
    equal(econ.schema.validate('robust_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('robust_fit.schema.json', fit).has_errors, false);
    const forecast = econ.predictRobust(
      JSON.parse(JSON.stringify(fit)),
      new Float64Array([2, -1]),
      ['x']
    );
    equal(forecast instanceof Float64Array, true);
    vector(forecast, [5, -1]);
    const report = econ.report({
      model: { kind: 'robust', fit, response: 'return', predict: [2, -1] },
    });
    equal(report.coefficient_band, 'percentile');
    equal(report.prediction_band, 'unavailable');
    close(report.predictions[0].estimate, 5);
    close(report.predictions[1].estimate, -1);
    const clipped = econ.robust([], [-100, -2, -1, 1, 2, 100], { names: [], intercept: true });
    vector(econ.predictRobust(clipped, [], []), [0]);
    // Median absolute residual 2, normal consistency factor and Huber cutoff 1.345.
    close(clipped.scale, 2.965204437011204);
    vector(clipped.weights, [0.03988199967780069, 1, 1, 1, 1, 0.03988199967780069]);
    rejects('validation', () => econ.robust(signal, outcomes, { ...spec, tuning: 0 }));
    rejects('validation', () =>
      econ.robust(signal, outcomes, { ...spec, bootstrap: { seed: 2, clusters: [1] } })
    );
    rejects('validation', () => econ.predictRobust(fit, [1], ['wrong']));
  },

  'component projection, training scaling and reconstruction'(econ) {
    const spec = { names: ['spread', 'rate'], standardize: false, components: 1 };
    const observations = [
      [-1, -2],
      [0, 0],
      [1, 2],
    ];
    const fit = econ.pca(observations, spec);
    equal(fit.rank, 1);
    vector(fit.singular_values, [3.1622776601683795]);
    vector(fit.eigenvalues, [5]);
    vector(fit.explained_variance, [1]);
    // The positive loading vector is the normalized direction (1, 2).
    const report = econ.report({ model: { kind: 'pca', fit } });
    equal(report.terms[0], 'PC1');
    equal(report.coefficient_band, 'unavailable');
    vector(
      econ.reportTable(report).columns[2].data.values,
      [0.4472135954999579, 0.8944271909999159]
    );
    const chart = econ.exhibit({
      title: 'Collinear pair',
      source: 'Rank-one training sample',
      x_label: 'Component',
      x_unit: 'ordinal',
      data: { pca: fit },
    });
    vector(chart.panels[0].series[0].x, [1]);
    vector(chart.panels[0].series[0].y, [1]);
    const saved = JSON.parse(JSON.stringify(fit));
    const projected = econ.projectPca(saved, new Float64Array([2, 4, -3, -6]), spec.names);
    vector(projected.flat(), [4.47213595499958, -6.708203932499369]);
    vector(econ.reconstructPca(saved, projected).flat(), [2, 4, -3, -6]);
    equal(econ.schema.validate('pca_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('pca_fit.schema.json', fit).has_errors, false);
    const scaled = econ.pca([9, 2, 10, 4, 11, 6], {
      names: spec.names,
      standardize: true,
      threshold: 0.95,
    });
    vector(scaled.scales, [1, 2]);
    vector(econ.projectPca(scaled, [[12, 8]], spec.names)[0], [2.8284271247461903]);
    vector(econ.reconstructPca(scaled, [0]).flat(), [10, 4]);
    rejects('validation', () => econ.pca(observations, { ...spec, threshold: 0.8 }));
    rejects('validation', () => econ.pca([[0, 0], [1], [2, 2, 3]], spec));
    rejects('validation', () => econ.projectPca(fit, [[0, 1]], ['rate', 'spread']));
    rejects('validation', () => econ.reconstructPca(fit, [[0, 1]]));
    rejects('invalid_type', () => econ.reconstructPca(fit, [false]));
  },

  'published fit examples remain executable after schema rounding'(econ) {
    const fit = econ.schema.get('pca_fit.schema.json').examples[0];
    equal(econ.schema.validate('pca_fit.schema.json', fit).has_errors, false);
    const scores = econ.projectPca(fit, [[3, 4]], fit.names);
    vector(scores[0], [3]);
    vector(econ.reconstructPca(fit, scores)[0], [3, 0]);
    fit.loadings[0][0] = 0.99;
    rejects('validation', () => econ.projectPca(fit, [[3, 4]], fit.names));
    rejects('validation', () => econ.reconstructPca(fit, scores));

    const linear = econ.schema.get('linear_fit.schema.json').examples[0];
    vector(econ.predict(linear, [[3]], ['x']).mean, [5.9]);
    const robust = econ.schema.get('robust_fit.schema.json').examples[0];
    vector(econ.predictRobust(robust, [[2]], ['x']), [8]);
    const logit = econ.schema.get('logit_fit.schema.json').examples[0];
    vector(econ.predictLogit(logit, [[0], [1]], ['signal']), [0.25, 0.75]);
    const quantile = econ.schema.get('quantile_fit.schema.json').examples[0];
    vector(econ.predictQuantile(quantile, [], []).predictions.flat(), [1, 3, 5]);
    const panel = econ.schema.get('fe_fit.schema.json').examples[0];
    equal(econ.panelDependence(panel).entities, 4);
  },

  'linear estimates, leverage, ordering and schema'(econ) {
    const flat = new Float64Array([9, ...x, 9]).subarray(1, 6);
    const result = econ.linear(flat, y, linearSpec);
    vector(result.coefficients, [2, 1.3]);
    equal(result.names.join(','), 'intercept,x');
    vector(result.covariance[0], [0.044, -0.016]);
    vector(result.covariance[1], [-0.016, 0.0266]);
    vector(result.leverage, [0.6, 0.3, 0.2, 0.3, 0.6]);
    close(result.rss, 1.1);
    const order = [3, 1, 4, 0, 2];
    const reordered = econ.linear(
      order.map((i) => new Float64Array([x[i]])),
      order.map((i) => y[i]),
      linearSpec
    );
    vector(result.residuals, [0.6, -0.7, 0, -0.3, 0.4]);
    vector(reordered.coefficients, [2, 1.3]);
    vector(reordered.residuals, [-0.3, -0.7, 0.4, 0.6, 0]);
    equal(econ.schema.validate('linear_fit.schema.json', result).has_errors, false);
    equal(econ.schema.validate('linear_spec.schema.json', linearSpec).has_errors, false);
  },

  'linear inference omits only unsupported terms'(econ) {
    const rows = Array.from({ length: 400 }, (_, i) => (i < 200 ? [1, i % 2 ? -1 : 1] : [0, 1]));
    const outcomes = Array.from({ length: 400 }, (_, i) => (i < 200 ? [10, -10] : [9, 11])[i % 2]);
    const fit = econ.linear(rows, outcomes, {
      names: ['flag', 'trend'],
      intercept: false,
      covariance: 'hc1',
      level: 0.95,
    });
    equal(econ.schema.validate('linear_fit.schema.json', fit).has_errors, false);
    vector(fit.coefficients, [0, 10]);
    close(fit.std_errors[0], 0);
    close(fit.covariance[0][0], 0);
    equal(
      fit.warnings.some((warning) => warning.includes('flag')),
      true
    );
    const { columns } = econ.coefficientTable(fit);
    [fit.statistics, fit.p_values, fit.lower, fit.upper].forEach((values, i) => {
      equal(values[0], null);
      equal(Number.isFinite(values[1]), true);
      equal(columns[i + 3].data.values[0], null);
      equal(columns[i + 3].data.values[1], values[1]);
    });
    rejects('validation', () => econ.coefficientTable({ ...fit, lower: [0, fit.lower[1]] }));
  },

  'conditional means, interval coverage and coefficient tables'(econ) {
    const fit = econ.linear(x, y, { ...linearSpec, level: 0.9 });
    const prediction = econ.predict(fit, [[0], [1]], ['x']);
    vector(prediction.mean, [2, 3.3]);
    // OLS HC0 sandwich and Student critical 2.3533634348 (3 df).
    vector(prediction.std_errors, [0.20976176963403032, 0.196468827043885]);
    vector(prediction.lower, [1.5063543213239494, 2.837637446356517]);
    vector(prediction.upper, [2.493645678676051, 3.7623625536434826]);
    equal(prediction.level, 0.9);
    equal(econ.schema.validate('prediction.schema.json', prediction).has_errors, false);
    vector(econ.predict(fit, new Float64Array([0, 1]), ['x']).mean, [2, 3.3]);
    const { columns } = econ.coefficientTable(fit);
    equal(
      columns.map((column) => column.name).join(','),
      'term,estimate,std_error,statistic,p_value,lower,upper,level'
    );
    equal(columns[0].data.values.join(','), 'intercept,x');
    vector(columns[1].data.values, [2, 1.3]);
    vector(columns[7].data.values, [0.9, 0.9]);
    rejects('invalid_type', () => econ.coefficientTable(JSON.stringify(fit)));
    rejects('invalid_type', () => econ.predict(Object.values(fit), [[1]], ['x']));
    rejects('invalid_type', () => econ.predict(JSON.stringify(fit), [[1]], ['x']));
    rejects('validation', () => econ.predict({ ...fit, extra: true }, [[1]], ['x']));
    rejects('validation', () => econ.coefficientTable({ ...fit, coefficients: [] }));
    rejects('invalid_type', () => econ.predict(fit, [[1]], [1]));
    rejects('validation', () => econ.predict(fit, [[1]], ['other']));
    rejects('validation', () => econ.predict(fit, [[1, 2], []], ['x']));
    rejects('validation', () => econ.predict(fit, [Infinity], ['x']));

    const constant = econ.linear([], y, { ...linearSpec, names: [] });
    vector(econ.predict(constant, [], []).mean, [2]);
    vector(econ.predict(constant, [[]], []).mean, [2]);
    rejects('validation', () => econ.predict(constant, [[], []], []));
  },

  'weights, cluster correction and integer codes'(econ) {
    // NumPy pseudoinverse on the whitened design with leave-one-out HC3 residuals.
    for (const weights of [
      [1, 1, 2, 2, 3],
      [9, 9, 18, 18, 27],
    ]) {
      const weighted = econ.linear(x, y, { ...linearSpec, covariance: 'hc3', weights });
      equal(weighted.weighted, true);
      vector(weighted.coefficients, [2.020547945205479, 1.3630136986301364]);
      vector(
        weighted.covariance.flat(),
        [0.14181988419769725, -0.0353673596478385, -0.0353673596478385, 0.11838657295390095]
      );
    }
    const clustered = { ...linearSpec, covariance: 'cr1', clusters: [-2, -2, 5, 5, 8] };
    const fit = econ.linear(x, y, clustered);
    equal(fit.cluster_count, 3);
    equal(fit.reference_df, 2);
    const raw = econ.linear(x, y, { ...clustered, covariance: 'cr0' });
    // Grouped score sandwich with three clusters and two fitted coefficients.
    vector(fit.covariance.flat(), [0.0208, 0.0184, 0.0184, 0.0196]);
    vector(raw.covariance.flat(), [0.0104, 0.0092, 0.0092, 0.0098]);
    for (const bad of [1.2, 2 ** 31, true]) {
      rejects('validation', () => econ.linear(x, y, { ...clustered, clusters: [bad, 1, 2, 2, 3] }));
    }
    rejects('validation', () => econ.linear(x, y, { ...linearSpec, weights: [1, 0, 1, 1, 1] }));
  },

  'two-way clustering, retained panel labels and cross-sectional dependence'(econ) {
    const spec = {
      names: [],
      intercept: true,
      covariance: 'cr0_two_way',
      clusters: [1, 1, 2, 2],
      other_clusters: [1, 2, 1, 2],
      level: 0.95,
    };
    const responses = [0, 0, 2, 2];
    const raw = econ.linear([], responses, spec);
    close(raw.covariance[0][0], 0.25);
    equal(raw.reference_df, 1);
    equal(raw.cluster_count, 2);
    equal(raw.other_cluster_count, 2);
    equal(raw.intersection_count, 4);
    const corrected = econ.linear([], responses, { ...spec, covariance: 'cr1_two_way' });
    close(corrected.covariance[0][0], 0.6666666666666666);
    rejects('validation', () => econ.linear([], responses, { ...spec, other_clusters: [1, 2] }));
    const panel = {
      entities: [10, 10, 10, 20, 20, 20],
      periods: [1, 2, 3, 1, 2, 3],
      time_effects: false,
    };
    const fe = econ.fixedEffects([1, -2, 1, 1, -2, 1], [0, -2, 2, 0, -2, 2], {
      panel,
      names: ['x'],
      covariance: 'cr0_two_way',
      level: 0.95,
    });
    equal(fe.fit.other_cluster_count, 3);
    equal(fe.fit.intersection_count, 6);
    close(fe.fit.covariance[0][0], 0.027777777777777776);
    equal(fe.entities.length, 6);
    equal(fe.periods[3], 1);
    equal(fe.residual_tolerances.length, 6);
    const report = econ.panelDependence(JSON.parse(JSON.stringify(fe)));
    equal(report.valid_pairs, 1);
    equal(report.excluded_pairs, 0);
    equal(report.pairs[0].overlap, 3);
    close(report.mean_correlation, 1);
    close(report.cd, 1.7320508075688772);
    close(report.p_value, 0.0832645166635504);
    equal(econ.schema.validate('panel_dependence.schema.json', report).has_errors, false);
    rejects('validation', () => econ.panelDependence({ ...fe, periods: [1, 2] }));
    rejects('invalid_type', () => econ.panelDependence(null));
    const x = [
      1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1,
      2, 3,
    ];
    const entities = [
      0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 5, 5, 5, 6, 6, 6, 7, 7, 7, 8, 8, 8, 9, 9, 9, 10,
      10, 10,
    ];
    for (const y of [
      [
        1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3, 2,
        0, 4,
      ],
      [
        10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20,
        30, 10, 20, 30, 10, 20, 30, 20, 0, 40,
      ],
    ]) {
      const mixed = econ.fixedEffects(x, y, {
        panel: {
          entities,
          periods: x,
          time_effects: false,
        },
        names: ['x'],
        covariance: 'classical',
        level: 0.95,
      });
      const result = econ.panelDependence(mixed);
      equal(result.valid_pairs, 0);
      equal(result.excluded_pairs, 55);
      equal(result.cd, null);
      equal(result.p_value, null);
    }
  },

  'strict shapes, rank and scalar types'(econ) {
    rejects('validation', () => econ.linear([[0, 1], [], [2], [3], [4]], y, linearSpec));
    rejects('validation', () =>
      econ.linear(
        x.map((v) => [v, v]),
        y,
        { ...linearSpec, names: ['a', 'b'] }
      )
    );
    rejects('validation', () => econ.linear([0, 1, 2, 3, Infinity], y, linearSpec));
    rejects('validation', () => econ.linear(x, y, { ...linearSpec, intercept: 'true' }));
    rejects('validation', () => econ.linear(x, y, { ...linearSpec, unknown: 42 }));
    rejects('invalid_type', () => econ.linear(x, y, JSON.stringify(linearSpec)));
    rejects('invalid_type', () => econ.linear(x, y, [['x'], true, 'hc0', 0.95, null, null, null]));
    rejects('invalid_type', () => econ.linear(new DataView(new ArrayBuffer(0)), y, linearSpec));
    const oversized = new Array(2 ** 31);
    Object.defineProperty(oversized, 0, {
      get() {
        throw new Error('Read an oversized array before checking the length');
      },
    });
    rejects('validation', () => econ.linear(x, oversized, linearSpec));
    for (const bad of ['1', true, null, undefined]) {
      rejects('invalid_type', () => econ.linear([[bad], [1], [2], [3], [4]], y, linearSpec));
    }
  },

  'within regression, two-stage least squares and Anderson–Rubin'(econ) {
    const entities = [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3];
    const periods = [0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2];
    const panel = { entities, periods, time_effects: true };
    const z = [-1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0, -1];
    const d = [-2, 0, 2, 0, 0, 0, 0, 0, 0, 2, 0, -2];
    const response = [-8, 0, 8, 2, 0, -2, -2, 0, 2, 8, 0, -8];
    const levels = [-8, 1, 10, 3, 2, 1, 0, 3, 6, 11, 4, -3];
    const fe = { panel, names: ['treatment'], covariance: 'cr1', level: 0.95 };
    const within = econ.fixedEffects(d, levels, fe);
    close(within.fit.coefficients[0], 4);
    vector(econ.coefficientTable(within.fit).columns[1].data.values, [4]);
    rejects('validation', () => econ.predict(within.fit, [[1]], ['treatment']));
    equal(within.panel.absorbed_rank, 6);
    const absorbed = econ.report({
      model: { kind: 'fixed_effects', x: d, y: levels, response: 'outcome', spec: fe },
    });
    // Four entity intercepts, two independent time effects and one treatment slope.
    equal(absorbed.rank, 7);
    equal(absorbed.residual_df, 5);
    vector(econ.reportTable(absorbed).columns[2].data.values, [4]);
    const spec = {
      controls: [],
      instruments: ['assignment'],
      treatment: 'treatment',
      intercept: true,
      covariance: 'classical',
      level: 0.95,
    };
    const iv = econ.iv(
      [],
      response,
      d,
      z.map((value) => [value]),
      spec
    );
    vector(iv.fit.coefficients, [0, 3]);
    vector(econ.coefficientTable(iv.fit).columns[1].data.values, [0, 3]);
    const model = {
      kind: 'iv',
      spec,
      controls: [],
      y: response,
      treatment: d,
      instruments: z,
      response: 'outcome',
    };
    const ordered = econ.report({ model, options: { terms: ['treatment', 'intercept'] } });
    equal(ordered.coefficients[0].term, 'treatment');
    vector(econ.reportTable(ordered).columns[2].data.values, [3, 0]);
    rejects('validation', () => econ.report({ model: { ...model, instruments: [] } }));
    rejects('validation', () => econ.predict(iv.fit, [[1]], ['treatment']));
    close(iv.partial_r_squared, 0.5);
    const ar = econ.andersonRubin([], response, d, z, spec, 3);
    close(ar.statistic, 0);
    close(ar.p_value, 1);
    const panelSpec = { ...spec, panel, intercept: false, covariance: 'cr1' };
    const fit = econ.iv([], levels, d, new Float64Array(z), panelSpec);
    close(fit.fit.coefficients[0], 3);
    close(fit.partial_r_squared, 0.5);
    equal(fit.panel.entities, 4);
    rejects('invalid_type', () => econ.andersonRubin([], response, d, z, spec, '3'));
    rejects('validation', () => econ.iv([], levels, d, z, { ...panelSpec, intercept: true }));
    rejects('validation', () => econ.iv([], response, d, z, { ...panelSpec, covariance: 'hc1' }));
    rejects('validation', () =>
      econ.fixedEffects(d, levels, {
        ...fe,
        panel: { ...panel, periods: periods.map(() => 1) },
      })
    );
  },

  'staggered policy adoption and support'(econ) {
    const entities = Array.from({ length: 12 }, (_, i) => Math.floor(i / 4));
    const periods = entities.map((_, i) => 1 + (i % 4));
    const spec = { entities, periods, level: 0.95 };
    const treated = [false, true, true, true, false, false, true, true, false, false, false, false];
    const outcomes = [1, 4, 7, 10, 2, 3, 14, 17, 3, 4, 5, 6];
    const fit = econ.did(outcomes, treated, spec);
    vector(
      fit.events.filter((e) => e.event_time >= 0).map((e) => e.effect.estimate),
      [6, 8, 6]
    );
    close(fit.simple.estimate, 6.8);
    equal(fit.simple.std_error, null);
    equal(fit.simple.lower, null);
    equal(fit.simple.upper, null);
    equal(fit.simple.unavailable.includes('control'), true);
    close(fit.covariance.at(-1).at(-1), 5.6448);
    const reference = fit.events.find((e) => e.event_time === -1).effect;
    equal(reference.std_error, 0);
    equal(reference.unavailable, null);
    equal(fit.controls, 1);
    equal(fit.names.length, fit.covariance.length);
    rejects('invalid_type', () => econ.did(outcomes, treated.map(Number), spec));
    rejects('validation', () =>
      econ.did(
        outcomes,
        treated.map((v, i) => v && i !== 3),
        spec
      )
    );
  },

  'sharp and fuzzy score cutoffs'(econ) {
    const scores = [
      -4, -4, -4, -4, -3, -3, -3, -3, -2, -2, -2, -2, -1, -1, -1, -1, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2,
      2, 2, 3, 3, 3, 3, 4, 4, 4, 4,
    ];
    const takeup = [
      1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 0, 1, 1, 1,
      0, 1, 1, 1, 0,
    ];
    const sharpOutcome = [
      -7, -7, -7, -7, -5, -5, -5, -5, -3, -3, -3, -3, -1, -1, -1, -1, 6, 6, 6, 6, 8, 8, 8, 8, 10,
      10, 10, 10, 12, 12, 12, 12, 14, 14, 14, 14,
    ];
    const outcome = [
      -3, -7, -7, -7, -1, -5, -5, -5, 1, -3, -3, -3, 3, -1, -1, -1, 5, 5, 5, 1, 7, 7, 7, 3, 9, 9, 9,
      5, 11, 11, 11, 7, 13, 13, 13, 9,
    ];
    const spec = { cutoff: 0, bandwidth: 5, bias_bandwidth: 5, level: 0.95 };
    const sharp = econ.rd(scores, sharpOutcome, null, spec);
    close(sharp.estimate, 5);
    close(sharp.bias_corrected, 5);
    equal(sharp.n_right, 20);
    const fuzzy = econ.rd(scores, outcome, takeup, spec);
    close(fuzzy.outcome_jump, 2);
    close(fuzzy.treatment_jump, 0.5);
    close(fuzzy.estimate, 4);
    rejects('validation', () => econ.rd(scores, outcome, takeup, { ...spec, bandwidth: 1 }));
  },

  'unit root disables conditional projection'(econ) {
    const series = [
      [1, 6],
      [2, 0],
      [3, 17],
      [3, 17],
      [5, 5],
      [6, 22],
      [7, 16],
    ];
    const fit = econ.var(series, { names: ['x', 'z'], lags: 1, intercept: true, horizon: 1 });
    equal(fit.stable, false);
    rejects('validation', () =>
      econ.conditionalVar({
        names: ['x', 'z'],
        history: series.map((row, period) => [period, row]),
        current: 6,
        end: 7,
        max_lags: 1,
        scenarios: [],
      })
    );
  },

  'VAR horizon indexing and shock normalization'(econ) {
    const series = [0, 1, 0, 2, 1, 2, 3];
    const spec = { names: ['x'], lags: 1, intercept: true, horizon: 2 };
    const model = econ.var(
      series.map((v) => [v]),
      spec
    );
    equal(model.n_obs, 6);
    equal(model.stable, true);
    vector(model.coefficients, [1.25, 0.25]);
    vector(model.forecasts, [2, 1.75]);
    vector(model.fevd, [1, 1]);
    // Scalar AR(1) OLS. The innovation variance is RSS / 6. Shock
    // responses are in units of one innovation standard deviation.
    vector(model.irf, [0.9354143466934853, 0.23385358667337133, 0.05846339666834283]);
    vector(model.covariance, [0.875]);
    vector(model.forecast_covariance, [0.875, 0.9296875]);
    vector(model.initial, [0, 0, 0, 0, 0, 0]);
    vector(model.deterministic, [1.25, 1.5625, 1.640625, 1.66015625, 1.6650390625, 1.666259765625]);
    vector(model.history, [-0.25, -1.5625, 0.359375, -0.66015625, 0.3349609375, 1.333740234375]);
    rejects('validation', () => econ.var(series, { ...spec, lags: 0 }));
    rejects('validation', () => econ.var(series, { ...spec, horizon: 2 ** 31 }));
  },

  'Kalman observations, missing dates and forecasts'(econ) {
    const spec = {
      initial_mean: [0],
      initial_covariance: [1],
      transition: [1],
      state_offset: [0],
      process_covariance: [0.25],
      observation: [1],
      observation_offset: [0],
      measurement_covariance: [3],
      horizon: 1,
    };
    const fit = econ.kalman([4, null], spec);
    equal(fit.observed, 1);
    vector(fit.filtered_mean, [1, 1]);
    vector(fit.filtered_covariance, [0.75, 1]);
    vector(fit.forecast_covariance, [4.25]);
    const labels = { names: ['output'], states: ['level'] };
    const system = {
      system: spec,
      y: [4, 0],
      observed: [true, false],
      initialization: 'explicit',
      regularization: 0,
    };
    // Both missing-value encodings have one measurement. The one-step forecast
    // includes observation noise, so its standard error is sqrt(4.25).
    for (const model of [
      { kind: 'kalman', spec, y: [4, null], ...labels },
      { kind: 'linear_state', spec: system, ...labels },
    ]) {
      const report = econ.report({ model });
      equal(report.n_obs, 2);
      close(report.log_likelihood, -3.612085713764618);
      equal(report.prediction_band, 'prediction');
      vector(econ.reportTable(report).columns[2].data.values, [0, 1]);
      const predictions = econ.reportPredictionTable(report);
      vector(predictions.columns[2].data.values, [1]);
      vector(predictions.columns[3].data.values, [2.0615528128088303]);
      rejects('validation', () => econ.report({ model: { ...model, states: [] } }));
    }
    const chart = econ.exhibit({
      title: 'Filtered state',
      source: 'One missing observation',
      x_label: 'Date',
      x_unit: 'index',
      data: { kalman: { fit, names: ['output'], units: ['USD'], view: 'filtered' } },
    });
    vector(chart.panels[0].series[0].x, [0, 1]);
    vector(chart.panels[0].series[0].y, [1, 1]);
    rejects('invalid_type', () => econ.kalman([4, undefined], spec));
    rejects('validation', () => econ.kalman([4, NaN], spec));
  },

  'sector quantities and prices'(econ) {
    const spec = {
      sectors: ['A', 'B'],
      transactions: [
        [20, 5],
        [20, 0],
      ],
      final_demand: [75, 30],
      demand_shock: [7.8, 0],
      cost_shock: [0.078, 0],
    };
    const fit = econ.leontief(spec);
    vector(fit.output, [100, 50]);
    vector(fit.output_change, [10, 2]);
    vector(fit.leontief_price_change, [0.1, 0.01]);
    vector(fit.ghosh_value_change, [10, 0.5]);
    rejects('validation', () => econ.leontief({ ...spec, sectors: ['A', 'A'] }));
  },

  'stable structural dynamics and response timing'(econ) {
    const spec = {
      variables: ['output'],
      shocks: ['demand'],
      current: [1],
      lagged: [0.8],
      constant: [2],
      loadings: [0.3],
      innovations: [1, 0, 0],
      horizon: 3,
    };
    const fit = econ.equilibrium(spec);
    vector(fit.steady_state, [10]);
    vector(fit.responses, [0.3, 0.24, 0.192]);
    vector(fit.simulation, [10.3, 10.24, 10.192]);
    rejects('validation', () => econ.equilibrium({ ...spec, current: [] }));
  },

  'linear GMM, instrument shapes and overidentification'(econ) {
    const spec = { names: ['d'], instruments: ['z'], intercept: true, weighting: 'two_step' };
    const values = [0, 0, 2, 2];
    const outcome = [1, 3, 7, 9];
    const fit = econ.gmm(values, outcome, new Float64Array([-1, -1, 1, 1]), spec);
    vector(fit.coefficients, [2, 3]);
    equal(fit.df, 0);
    equal(fit.hansen_j, null);
    rejects('validation', () => econ.gmm(values, outcome, [[-1], [-1, 1], [], [1]], spec));
  },

  'lag selection on a common sample'(econ) {
    const series = [1, 0, -1, 1, 1, 0, -1, 1];
    const spec = { names: ['x'], lags: 2, intercept: false, horizon: 2 };
    const selected = econ.selectLags(series, spec);
    equal(selected.n_obs, 6);
    vector([selected.aic, selected.hq, selected.bic], [2, 2, 2]);
    vector(
      selected.scores.map((row) => row.lags),
      [1, 2]
    );
    rejects('validation', () => econ.selectLags(series, { ...spec, lags: 20 }));
  },

  'serial dependence and calendar gaps'(econ) {
    const series = [1, 2, 3, 4];
    const spec = { max_lag: 2, fit_df: 0, bandwidth: 1, kernel: 'bartlett', demean: true };
    const fit = econ.correlogram(series, spec);
    vector(fit.acf, [1, 0.25, -0.3]);
    close(fit.long_run_covariance[0][0], 1.5625);
    const gapped = econ.correlogram(series, { ...spec, periods: [1, 2, 4, 5] });
    equal(gapped.ljung_box, null);
    equal(gapped.p_value, null);
    rejects('validation', () => econ.correlogram(series, { ...spec, max_lag: 4 }));
  },

  'one-sample and paired inference for a custom metric'(econ) {
    const a = new Float64Array([1, 2, 3, 4, 5, 6, 7, 8]);
    const b = [2, 2, 5, 1, 0, 4, 2, 4];
    const spec = { seed: 42, block_length: 2, replications: 99 };
    const single = econ.metricTest(a, null, mean, { ...spec, null_value: 4.5 });
    equal(single.estimate_b, null);
    equal(single.estimate, 4.5);
    equal(single.p_value, 1);
    const paired = econ.metricTest(a, b, mean, spec);
    equal(paired.estimate_a, 4.5);
    equal(paired.estimate_b, 2.5);
    equal(paired.estimate, 2);
    // NumPy PCG64, 99 shared circular-block draws. Rank 95 of absolute errors.
    const spread = econ.metricTest([-1, 0, -2, 3, 5, 2, 5, 4], null, mean, spec);
    for (const result of [paired, spread]) {
      close(result.std_error, 0.9937689165251946);
      close(result.p_value, 0.06);
      close(result.lower, 0);
      close(result.upper, 4);
    }
    equal(econ.schema.validate('metric_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('metric_test.schema.json', paired).has_errors, false);
    rejects('validation', () => econ.metricTest(a, b.slice(1), mean, spec));
    rejects('validation', () => econ.metricTest(a, null, () => 1, spec));
    rejects('validation', () => econ.metricTest(a, null, () => NaN, spec));
    rejects('invalid_type', () => econ.metricTest(a, null, 'mean', spec));
    rejects('invalid_type', () => econ.metricTest(a, null, () => '1', spec));
    rejects('invalid_type', () => econ.metricTest(a, null, async () => 1, spec));
    rejects('invalid_type', () => econ.metricTest(a, null, () => Promise.resolve(1), spec));
  },

  'paired Sharpe inference on aligned monthly excess returns'(econ) {
    const a = new Float64Array([0.02, -0.01, 0.01, 0.03, -0.02, 0.01, 0.01, -0.01]);
    const b = [-0.01, -0.02, 0.01, 0.01, 0.01, 0.02, 0.01, -0.02];
    const spec = { periods_per_year: 12, bandwidth: 1, level: 0.95 };
    const test = econ.sharpeTest(a, b, spec);
    equal(test.n_obs, 8);
    close(test.difference, 0.7458084010846013);
    const reverse = econ.sharpeTest(b, a, spec);
    // Paired influence scores, Bartlett lag one, two-sided normal interval.
    close(test.statistic, 0.5342483933336544);
    close(reverse.statistic, -0.5342483933336544);
    close(test.p_value, 0.5931696916599634);
    close(reverse.p_value, 0.5931696916599634);
    close(test.lower, -1.9902926779883114);
    close(test.upper, 3.4819094801575137);
    close(reverse.lower, -3.4819094801575137);
    close(reverse.upper, 1.9902926779883114);
    equal(econ.schema.validate('sharpe_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('sharpe_test.schema.json', test).has_errors, false);
    rejects('validation', () => econ.sharpeTest(a, b.slice(1), spec));
    rejects('validation', () => econ.sharpeTest(a, a, spec));
    rejects('invalid_type', () => econ.sharpeTest(a, b, JSON.stringify(spec)));
  },

  'unit roots, scaling and mean reversion on evenly spaced levels'(econ) {
    const levels = new Float64Array([
      10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16,
    ]);
    const spec = { lags: 1, regression: 'constant' };
    const test = econ.adf(levels, spec);
    equal(test.n_obs, 14);
    close(test.statistic, -1.8996613749959839);
    equal(econ.schema.validate('adf_spec.schema.json', spec).has_errors, false);
    equal(econ.schema.validate('adf_test.schema.json', test).has_errors, false);
    rejects('validation', () => econ.adf(levels, { ...spec, lags: 16 }));
    const scaling = econ.hurst(levels, 4);
    equal(scaling.lag_std_dev.length, 4);
    close(scaling.exponent, 0.45602317694649647);
    equal(econ.schema.validate('hurst_fit.schema.json', scaling).has_errors, false);
    rejects('invalid_type', () => econ.hurst(levels, 2.5));
    rejects('validation', () => econ.hurst(levels, 1));
    const ar = econ.meanReversion(levels);
    equal(ar.n_obs, 15);
    close(ar.phi, 0.6180811808118073);
    close(ar.half_life, 1.4406486828235685);
    equal(econ.schema.validate('mean_reversion.schema.json', ar).has_errors, false);
    const explosive = econ.meanReversion([1, 2, 4, 8, 16]);
    equal(explosive.equilibrium, null);
    equal(explosive.half_life, null);
    rejects('validation', () => econ.meanReversion([1, 2]));
  },

  'conditional ARIMA levels and forecast uncertainty'(econ) {
    const spec = { p: 0, d: 1, q: 0, intercept: true, select_p: false, horizon: 2 };
    const levels = [1, 3, 4, 7, 9];
    const model = econ.arima(levels, spec);
    vector(model.coefficients, [2]);
    close(model.variance, 0.5);
    vector(model.forecasts, [11, 13]);
    vector(model.forecast_variance, [0.5, 1]);
    rejects('validation', () => econ.arima(levels, { ...spec, d: 3 }));
  },

  'transaction margins and sector output decomposition'(econ) {
    const sectors = ['A', 'B'];
    const spec = {
      sectors,
      transactions: [
        [1, 1],
        [1, 1],
      ],
      row_targets: [3, 7],
      column_targets: [4, 6],
    };
    const fit = econ.balance(spec);
    vector(fit.transactions[0], [1.2, 1.8]);
    vector(fit.transactions[1], [2.8, 4.2]);
    rejects('validation', () => econ.balance({ ...spec, column_targets: [4, 2] }));
    const base = {
      sectors,
      transactions: [
        [20, 5],
        [20, 0],
      ],
      final_demand: [75, 30],
    };
    const current = {
      sectors,
      transactions: [
        [40, 10],
        [40, 0],
      ],
      final_demand: [150, 60],
    };
    const decomposition = econ.decompose({ base, current });
    vector(decomposition.change, [100, 50]);
    vector(decomposition.technology, [0, 0]);
    vector(decomposition.final_demand, [100, 50]);
    const contributions = econ.exhibit({
      title: 'Output growth',
      source: 'Unchanged technology',
      x_label: 'Sector',
      x_unit: 'index',
      groups: ['final_demand', 'technology'],
      data: { decomposition: { fit: decomposition, unit: 'USD' } },
    }).panels[0].series;
    equal(contributions[0].x_labels.join(','), 'A,B');
    vector(contributions[0].y, [100, 50]);
    vector(contributions[1].y, [0, 0]);
    rejects('validation', () =>
      econ.decompose({ base, current: { ...current, sectors: ['A', 'C'] } })
    );
  },

  'finite-state Bellman policy and transition support'(econ) {
    const spec = {
      states: ['empty', 'stocked'],
      actions: ['hold', 'sell'],
      rewards: [0, 0, 0, 2],
      feasible: [true, false, true, true],
      transitions: [0, 1, 0, 0, 0, 1, 1, 0],
      discount: 0.5,
      method: 'policy_iteration',
      tolerance: 1e-10,
      max_iterations: 100,
    };
    for (const method of ['policy_iteration', 'anderson']) {
      const fit = econ.bellman({ ...spec, method });
      equal(fit.method, method);
      vector(fit.values, [1.3333333333333333, 2.6666666666666665]);
      vector(fit.policy, [0, 1]);
      vector(fit.transition, [0, 1, 1, 0]);
    }
    rejects('validation', () => econ.bellman({ ...spec, discount: 1 }));
  },

  'stationarity codes and anchored inversion'(econ) {
    const values = [100, 110, 121, 129];
    for (const code of [1, 2, 3, 4, 5, 6, 7]) {
      const transformed = econ.transform(new Float64Array(values), code);
      const count = [0, 0, 1, 2, 0, 1, 2, 2][code];
      equal(transformed.length, values.length - count);
      const path = econ.inverseTransform(transformed, code, values.slice(0, count));
      vector(path, values.slice(count));
    }
    close(econ.transform(values, 7)[0], 0);
    rejects('invalid_type', () => econ.transform(values, 1.5));
    rejects('invalid_type', () => econ.transform(values, true));
    rejects('validation', () => econ.inverseTransform([0], 7, []));
  },
};
