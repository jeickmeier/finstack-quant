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
    ok(result.auc_se > 0 && result.brier_se > 0);
  },
  'converting tied forecasts from cents to dollars leaves the confidence set unchanged'(econ) {
    for (const divisor of [1, 100]) {
      for (const name of ['encompassing', 'model_confidence_set']) {
        const spec = econ.schema.get(`${name}_spec.schema.json`).examples[0];
        const ev = spec.evaluation;
        ev.models = ev.models.filter((m) => m !== 'flat');
        ev.forecasts = ev.forecasts.filter((r) => r.model !== 'flat');
        for (let i = 0; i < 10; i++) {
          const [y, a, b] =
            name === 'encompassing'
              ? [40 + 3 * i, 45 + i, 46 + i]
              : [10 + 3 * i, 11 + 3 * i, 9 + 3 * i];
          ev.actuals[i + 2].value = y / divisor;
          ev.forecasts[2 * i].value = a / divisor;
          ev.forecasts[2 * i + 1].value = b / divisor;
        }
        if (name === 'encompassing') {
          const test = econ.encompassing(spec).groups[0].tests[0];
          deepEqual(test.p_value, null);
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
    spec.x = Array.from({ length: 8 }, (_, i) => [i < 4 ? 0.1 + 0.2 : 0.3]);
    spec.y = Array.from({ length: 8 }, (_, i) => Number(i >= 4));
    const { model } = econ.penalized(spec);
    deepEqual(model.coefficients, [0]);
    const predicted = econ.predictPenalized({ model, names: spec.names, x: spec.x });
    deepEqual(predicted.mean, Array(8).fill(0.5));
  },
  'one independent shock date cannot support projection inference'(econ) {
    const { options } = econ.schema.get('local_projection_spec.schema.json').examples[0];
    Object.assign(options, { horizons: [0], bootstrap: null, bandwidth: 0, lags: 0 });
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
      const local = econ.localProjection({ options, rows: sample });
      const panel = econ.panelProjection({
        options,
        rows: [...sample, ...sample],
        entities: [...sample.map(() => 1), ...sample.map(() => 2)],
      });
      for (const fit of [local, panel]) {
        const response = fit.responses[0];
        ok(Number.isFinite(response.effect));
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
    check(fit.states.filtered_mean, [1 / 1.01, 1 / 1.01], 'posterior mean');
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
      ok(Math.abs(estimated.measurement_variance / 1e12 - 1) < 1e-7);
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
    const market = sessions.map((i) => ((i % 9) - 4) * 0.01);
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
    deepEqual([fit.std_error, fit.p_value, fit.lower, fit.upper], [null, null, null, null]);
    deepEqual(
      fit.unavailable,
      'Clustered CAR variance is unresolved at market and security return precision'
    );
    assets.forEach((asset, i) => {
      asset.returns[62 + i] += (i + 1) * 1e-6;
    });
    const shifted = econ.eventStudy(events);
    deepEqual(Math.abs(shifted.std_error - 2.901149197588312e-6) < 1e-14, true);
  },
  'investment methods accept typed records and return their registered fit shapes'(econ) {
    const cases = new URL(
      '../../../finstack-quant/econ/tests/golden/investment_methods.json',
      import.meta.url
    );
    for (const { name, input, input_index, output, output_index } of JSON.parse(
      readFileSync(cases, 'utf8')
    )) {
      const method = econ[name.replace(/_([a-z])/g, (_, letter) => letter.toUpperCase())];
      const spec = econ.schema.get(input).examples[input_index];
      const result = method(spec);
      deepEqual(econ.schema.validate(output, result), []);
      check(result, econ.schema.get(output).examples[output_index], name);
      throws(() => method({ ...spec, unknown_setting: true }));
      throws(() => method([spec]));
    }
  },
  'issuer deletion withholds only the isolated dynamic panel error'(econ) {
    const spec = econ.schema.get('dynamic_panel_spec.schema.json').examples[0];
    spec.x = spec.entities.map((id, i) => Number(id === 1 && spec.periods[i] >= 3));
    spec.y[1] = spec.y[0];
    for (const twoStep of [false, true]) {
      const fit = econ.dynamicPanel({ ...spec, max_lag: twoStep ? 3 : 2, two_step: twoStep });
      deepEqual(econ.schema.validate('dynamic_panel_fit.schema.json', fit), []);
      deepEqual(fit.std_errors[1], null);
      deepEqual(fit.uncertainty_unavailable, 'growth: not identified after an issuer deletion');
      ok(fit.std_errors[0] > 0);
      ok(Number.isFinite(fit.ar1.statistic));
      ok(Number.isFinite(fit.ar2.statistic));
      const reference = twoStep ? 0.3119050218508013 : 0.3125;
      ok(Math.abs(fit.coefficients[1] - reference) < 1e-10);
    }
  },
};
