import { deepEqual, ok, throws } from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { check } from '../../examples/investment-check.mjs';

export const investmentCases = {
  'facility hazards survive translation and conditional paths preserve ownership'(econ) {
    for (const shift of [0, 1e7]) {
      const spec = econ.schema.get('competing_risks_spec.schema.json').examples[0];
      spec.names = ['x'];
      spec.ridge = 0.01;
      const histories = [];
      for (const [i, counts] of [
        [6, 1, 3],
        [2, 6, 2],
      ].entries()) {
        for (const [j, count] of counts.entries()) {
          const event = [null, 'default', 'refinancing'][j];
          for (let k = 0; k < count; k++) {
            const quarters = [{ period: 1, available: 1, known: 0, event, x: [shift + i] }];
            histories.push({ issuer: String(histories.length), facility: 'L', entry: 1, quarters });
          }
        }
      }
      spec.sample.histories = histories;
      const fit = econ.competingRisks(spec);
      const path = econ.predictSurvival({
        fit,
        names: spec.names,
        scenario: 'base',
        entry: 1,
        x: [[shift], [shift + 1]],
      });
      for (const [i, expected] of [0.1028345, 0.5971655].entries()) {
        ok(Math.abs(path.curve[i].hazards[0] - expected) < 1e-6);
      }
    }
    const spec = econ.schema.get('facility_path_spec.schema.json').examples[0];
    throws(() => econ.facilityPath({ ...spec, owner: 'another borrower' }));
    spec.conditional.curve[0].survival = 0;
    throws(() => econ.facilityPath(spec));
  },
  'migration respects publication dates and complete loan scores retain issuer uncertainty'(econ) {
    const spec = econ.schema.get('evaluate_migration_spec.schema.json').examples[0];
    spec.rows[0].end = 2;
    throws(() => econ.evaluateMigration(spec));
    spec.rows[0].available = spec.as_of + 1;
    deepEqual(econ.evaluateMigration(spec).scored_rows, [1, 2]);
    const sample = econ.schema.get('evaluate_survival_spec.schema.json').examples[0];
    Object.assign(sample.rows[2], { observed: 2, available: 12 });
    const result = econ.evaluateSurvival(sample);
    check(result.auc, 0.75, 'complete AUC');
    check(result.brier, 0.165, 'complete Brier');
    // Delete each of the six issuers in turn (survival.R, complete outcomes).
    // The six Brier scores are .190, .166, .148, .190, .100 and .196.
    check(result.auc_se, 0.3568120160740314, 'complete AUC jackknife');
    check(result.brier_se, 0.07486654793697917, 'complete Brier jackknife');
  },
  'converting tied forecasts from cents to dollars leaves the confidence set unchanged'(econ) {
    // Each independent panel contains [actual, analyst, trend] in one unit.
    for (const panel of [
      {
        encompassing: [
          [40.0, 45.0, 46.0],
          [43.0, 46.0, 47.0],
          [46.0, 47.0, 48.0],
          [49.0, 48.0, 49.0],
          [52.0, 49.0, 50.0],
          [55.0, 50.0, 51.0],
          [58.0, 51.0, 52.0],
          [61.0, 52.0, 53.0],
          [64.0, 53.0, 54.0],
          [67.0, 54.0, 55.0],
        ],
        model_confidence_set: [
          [10.0, 11.0, 9.0],
          [13.0, 14.0, 12.0],
          [16.0, 17.0, 15.0],
          [19.0, 20.0, 18.0],
          [22.0, 23.0, 21.0],
          [25.0, 26.0, 24.0],
          [28.0, 29.0, 27.0],
          [31.0, 32.0, 30.0],
          [34.0, 35.0, 33.0],
          [37.0, 38.0, 36.0],
        ],
      },
      {
        encompassing: [
          [0.4, 0.45, 0.46],
          [0.43, 0.46, 0.47],
          [0.46, 0.47, 0.48],
          [0.49, 0.48, 0.49],
          [0.52, 0.49, 0.5],
          [0.55, 0.5, 0.51],
          [0.58, 0.51, 0.52],
          [0.61, 0.52, 0.53],
          [0.64, 0.53, 0.54],
          [0.67, 0.54, 0.55],
        ],
        model_confidence_set: [
          [0.1, 0.11, 0.09],
          [0.13, 0.14, 0.12],
          [0.16, 0.17, 0.15],
          [0.19, 0.2, 0.18],
          [0.22, 0.23, 0.21],
          [0.25, 0.26, 0.24],
          [0.28, 0.29, 0.27],
          [0.31, 0.32, 0.3],
          [0.34, 0.35, 0.33],
          [0.37, 0.38, 0.36],
        ],
      },
    ]) {
      for (const name of ['encompassing', 'model_confidence_set']) {
        const spec = econ.schema.get(`${name}_spec.schema.json`).examples[0];
        const ev = spec.evaluation;
        ev.models = ev.models.filter((m) => m !== 'flat');
        ev.forecasts = ev.forecasts.filter((r) => r.model !== 'flat');
        for (const [i, [y, a, b]] of panel[name].entries()) {
          ev.actuals[i + 2].value = y;
          ev.forecasts[2 * i].value = a;
          ev.forecasts[2 * i + 1].value = b;
        }
        if (name === 'encompassing') {
          const test = econ.encompassing(spec).groups[0].tests[0];
          deepEqual(test.p_value, null);
          deepEqual(test.adjusted_p_value, null);
          ok(test.unavailable);
        } else {
          const group = econ.modelConfidenceSet(spec).groups[0];
          deepEqual(group.retained, ['analyst', 'trend']);
          deepEqual(group.tests[0].p_value, 1);
        }
      }
    }
  },
  'published and round-tripped mixed fits support prediction'(econ) {
    const published = econ.schema.get('mixed_effects_fit.schema.json').examples[0];
    const training = econ.schema.get('mixed_effects_spec.schema.json').examples[0];
    const saved = JSON.parse(JSON.stringify(econ.mixedEffects(training)));
    const query = econ.schema.get('predict_mixed_spec.schema.json').examples[0];
    for (const fit of [published, saved]) {
      const known = econ.predictMixed({ ...query, fit, issuer: 'A' });
      ok(Math.abs(known.mean - 2.25) < 1e-6);
      const cold = econ.predictMixed({ ...query, fit, issuer: 'new' });
      deepEqual(cold.offset, null);
      ok(Math.abs(cold.mean - 4) < 1e-10);
      fit.random.effects[0].weight = 0.1;
      throws(() => econ.predictMixed({ ...query, fit }));
    }
  },
  'penalized predictions preserve an unpenalized intercept at source precision'(econ) {
    const spec = econ.schema.get('penalized_spec.schema.json').examples[0];
    spec.splits.origins = [];
    spec.lambdas = [0.01];
    spec.x = [
      [0.30000000000000004],
      [0.30000000000000004],
      [0.30000000000000004],
      [0.30000000000000004],
      [0.3],
      [0.3],
      [0.3],
      [0.3],
    ];
    spec.y = [0, 0, 0, 0, 1, 1, 1, 1];
    const { model } = econ.penalized(spec);
    deepEqual(model.coefficients, [0]);
    const predicted = econ.predictPenalized({ model, names: spec.names, x: spec.x });
    deepEqual(predicted.mean, Array(8).fill(0.5));
  },
  'one independent shock date cannot support projection inference'(econ) {
    const localExample = econ.schema.get('local_projection_spec.schema.json').examples[0];
    const panelExample = econ.schema.get('panel_projection_spec.schema.json').examples[0];
    const fitExample = econ.schema.get('projection_fit.schema.json').examples[0];
    throws(
      () => econ.localProjection({ ...localExample, options: localExample.spec }),
      /unknown field `options`/
    );
    throws(
      () => econ.panelProjection({ ...panelExample, options: panelExample.spec }),
      /unknown field `options`/
    );
    const fitErrors = econ.schema.validate('projection_fit.schema.json', {
      ...fitExample,
      options: fitExample.spec,
    });
    ok(fitErrors.has_errors && fitErrors.diagnostics.some((e) => e.message.includes('options')));
    const spec = structuredClone(localExample.spec);
    Object.assign(spec, { horizons: [0], bootstrap: null, bandwidth: 0, lags: 0 });
    const rows = Array.from({ length: 101 }, (_, t) => ({
      period: t,
      controls: [],
      shock: Number(t === 0),
      outcome: (-1) ** t,
    }));
    const iv = rows.map((row, t) => ({
      ...row,
      instrument: row.shock,
      shock: (-1) ** Math.floor(t / 2),
    }));
    for (const sample of [rows, iv]) {
      const local = econ.localProjection({ spec, rows: sample });
      const panel = econ.panelProjection({
        spec,
        rows: [...sample, ...sample],
        entities: [...sample.map(() => 1), ...sample.map(() => 2)],
      });
      for (const fit of [local, panel]) {
        const response = fit.responses[0];
        // The isolated shock raises the mean outcome by one. The first
        // stage has the same unit difference, including within each issuer.
        check(response.effect, 1, 'horizon-zero effect');
        ok(response.unavailable);
        for (const field of [
          'std_error',
          'pointwise',
          'simultaneous',
          'first_stage_wald',
          'ar_p_value',
        ]) {
          deepEqual(response[field], null);
        }
      }
    }
  },
  'dynamic regression uses the same projection for reporting and updating'(econ) {
    const fit = econ.dynamicRegression({
      names: ['a', 'b'],
      x: [16777216, -16777215],
      y: [1],
      initial_mean: [0, 0],
      initial_covariance: [1, 1, 1, 1],
      process_variance: [0, 0],
      measurement_variance: 0.01,
    });
    check(fit.variance, [1.01], 'variance');
    // A shared unit-variance prior and noise variance .01 give both
    // coordinates the same scalar Gaussian posterior.
    check(fit.states.filtered_mean, [0.9900990099009901, 0.9900990099009901], 'posterior mean');
    const fixed = {
      names: ['constant'],
      x: Array(11).fill(1),
      initial_mean: [0],
      initial_covariance: [0],
      process_variance: [0],
      train_rows: 10,
      y: [...Array.from({ length: 10 }, (_, i) => (i % 2 ? 1e6 : -1e6)), null],
    };
    for (const measurement_variance of [1, 1e12]) {
      const estimated = econ.dynamicRegression({ ...fixed, measurement_variance });
      ok(Math.abs(estimated.measurement_variance - 1e12) < 1e5);
    }
    throws(() =>
      econ.dynamicRegression({
        ...fixed,
        measurement_variance: 1,
        initial_covariance: [1],
        y: [...Array(10).fill(2), null],
      })
    );
  },
  'perfect benchmark and exact trackers stay descriptive'(econ) {
    const spec = econ.schema.get('predictive_spec.schema.json').examples[0];
    const forecast = econ.predictive({ ...spec, returns: Array(48).fill(0.01) });
    deepEqual(forecast.forecasts.length, 22);
    deepEqual(forecast.out_of_sample_r2, null);
    deepEqual(
      forecast.comparison_unavailable,
      'Historical-mean squared error is zero or unresolved at input precision'
    );
    const sessions = Array.from({ length: 300 }, (_, i) => i);
    const market = [
      ...Array(33).fill([-0.04, -0.03, -0.02, -0.01, 0, 0.01, 0.02, 0.03, 0.04]).flat(),
      -0.04,
      -0.03,
      -0.02,
    ];
    const assets = Array.from({ length: 100 }, (_, i) => ({
      issuer: String(i),
      returns: [...market],
      announcements: [62 + i],
    }));
    const events = {
      sessions,
      market,
      assets,
      estimation: 60,
      gap: 0,
      before: 1,
      after: 1,
      level: 0.95,
    };
    const fit = econ.eventStudy(events);
    deepEqual(fit.matched, 100);
    deepEqual(Math.abs(fit.mean_car) < 1e-14, true);
    deepEqual([fit.std_error, fit.p_value, fit.lower, fit.upper], [null, null, null, null]);
    deepEqual(
      fit.unavailable,
      'Clustered CAR variance is unresolved at market and security return precision'
    );
    const observed = [
      0.040001, -0.039998, -0.029997, -0.019996, -0.009995, 6e-6, 0.010007, 0.020008, 0.030009,
      0.04001, -0.039989, -0.029988, -0.019987, -0.009986, 1.5e-5, 0.010016, 0.020017, 0.030018,
      0.040019, -0.03998, -0.029979, -0.019978, -0.009977, 2.4e-5, 0.010025, 0.020026, 0.030027,
      0.040028, -0.039971, -0.02997, -0.019969, -0.009968, 3.3e-5, 0.010034, 0.020035, 0.030036,
      0.040037, -0.039962, -0.029961, -0.01996, -0.009959, 4.2e-5, 0.010043, 0.020044, 0.030045,
      0.040046, -0.039953, -0.029952, -0.019951, -0.00995, 5.1e-5, 0.010052, 0.020053, 0.030054,
      0.040055, -0.039944, -0.029943, -0.019942, -0.009941, 6e-5, 0.010061, 0.020062, 0.030063,
      0.040064, -0.039935, -0.029934, -0.019933, -0.009932, 6.9e-5, 0.01007, 0.020071, 0.030072,
      0.040073, -0.039926, -0.029925, -0.019924, -0.009923, 7.8e-5, 0.010079, 0.02008, 0.030081,
      0.040082, -0.039917, -0.029916, -0.019915, -0.009914, 8.7e-5, 0.010088, 0.020089, 0.03009,
      0.040091, -0.039908, -0.029907, -0.019906, -0.009905, 9.6e-5, 0.010097, 0.020098, 0.030099,
      0.0401,
    ];
    assets.forEach((asset, i) => {
      asset.returns[asset.announcements[0]] = observed[i];
    });
    const shifted = econ.eventStudy(events);
    // The 100 excess returns range from one to 100 millionths in single
    // steps, on independent event dates. Sample mean and clustered error.
    deepEqual(Math.abs(shifted.mean_car - 0.0000505) < 1e-14, true);
    deepEqual(Math.abs(shifted.std_error - 2.901149197588312e-6) < 1e-14, true);
  },
  'investment methods accept typed records and return their registered fit shapes'(econ) {
    const cases = new URL(
      '../../../finstack-quant/econ/tests/data/investment/investment_methods.json',
      import.meta.url
    );
    for (const { name, input, input_index, output, output_index } of JSON.parse(
      readFileSync(cases, 'utf8')
    )) {
      const method = econ[name.replace(/_([a-z])/g, (_, letter) => letter.toUpperCase())];
      const spec = econ.schema.get(input).examples[input_index];
      const result = method(spec);
      deepEqual(econ.schema.validate(output, result).has_errors, false);
      // This checks wire parity only. The registry constructs examples
      // with the same engine, so use separate controls for fit accuracy.
      check(result, econ.schema.get(output).examples[output_index], `${name} wire parity`);
      throws(() => method({ ...spec, unknown_setting: true }));
      throws(() => method([spec]));
    }
  },
  'registered investment fits match independent statistical controls'(econ) {
    // The fixture records the independent OLS, sequential Bayesian and
    // multinomial likelihood calculations for these three specimens.
    const controls = JSON.parse(
      readFileSync(
        new URL(
          '../../../finstack-quant/econ/tests/data/investment_fit_controls.json',
          import.meta.url
        ),
        'utf8'
      )
    );
    for (const [name, method] of [
      ['breaks', econ.breaks],
      ['bvar', econ.bvar],
      ['competing_risks', econ.competingRisks],
    ]) {
      const result = method(econ.schema.get(`${name}_spec.schema.json`).examples[0]);
      for (const [field, expected] of Object.entries(controls[name])) {
        check(result[field], expected, `${name}.${field}`);
      }
    }
  },
  'issuer deletion withholds only the isolated dynamic panel error'(econ) {
    const spec = econ.schema.get('dynamic_panel_spec.schema.json').examples[0];
    spec.x = [0, 0, 1, 1, 1, 1, ...Array(66).fill(0)];
    spec.y[1] = spec.y[0];
    // plm::pgmm, vcovHC and mtest on the isolated issuer design in
    // econ/tests/reference/dynamic_panel.R. Allow 1e-10 for solver roundoff.
    for (const [two_step, max_lag, coefficient, se, ar1, ar2] of [
      [false, 2, 0.3125, 0.4742017579247805, -1.08418306882644, 0.1246779854256282],
      [true, 3, 0.3119050218508013, 0.4276558630062606, -1.156651589592382, 0.09142025812537949],
    ]) {
      const fit = econ.dynamicPanel({ ...spec, max_lag, two_step });
      deepEqual(econ.schema.validate('dynamic_panel_fit.schema.json', fit).has_errors, false);
      deepEqual(fit.std_errors[1], null);
      deepEqual(fit.uncertainty_unavailable, 'growth: not identified after an issuer deletion');
      ok(Math.abs(fit.std_errors[0] - se) < 1e-10);
      ok(Math.abs(fit.ar1.statistic - ar1) < 1e-10);
      ok(Math.abs(fit.ar2.statistic - ar2) < 1e-10);
      ok(Math.abs(fit.coefficients[1] - coefficient) < 1e-10);
    }
  },
};
