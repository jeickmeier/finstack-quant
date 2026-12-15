// The same public facade checks run in Node and the browser, with no host shims.
function equal(actual, expected) {
  if (actual !== expected) throw new Error(`Expected ${expected}, got ${actual}`);
}

function close(actual, expected) {
  if (!Number.isFinite(actual) || Math.abs(actual - expected) > 1e-10 + 1e-8 * Math.abs(expected)) {
    throw new Error(`Expected approximately ${expected}, got ${actual}`);
  }
}

function vector(actual, expected) {
  equal(actual.length, expected.length);
  expected.forEach((value, i) => close(actual[i], value));
}

function rejects(kind, call) {
  try {
    call();
  } catch (error) {
    if (error.kind !== kind) throw error;
    return;
  }
  throw new Error(`Expected a ${kind} error`);
}

const linearSpec = { names: ['x'], intercept: true, covariance: 'hc0', level: 0.95 };
const x = [-2, -1, 0, 1, 2];
const y = [0, 0, 2, 3, 5];

function quarterlySlot(origin, horizon) {
  const decision = origin * 90;
  const period = origin + horizon;
  return {
    id: `company-${origin}-${period}`,
    issuer: 'company',
    target: 'cash',
    unit: 'USD',
    origin,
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
    equal(panel.exclusions[2], 'not_released');
    equal(panel.leads[0][0], 12);
    equal(panel.lags[1][0], 10);
    equal(panel.differences[1][0], 2);
    equal(panel.lag_reasons[0][0], 'missing_period');
    const later = econ.sample({ ...spec, as_of: 34 });
    vector(later.source_rows, [2, 0]);
    equal(later.exclusions[1], 'superseded');
    equal(later.present[0][0], false);
    equal(later.differences[1][0], null);
    equal(later.difference_reasons[0][0], 'missing_current');
    equal(later.difference_reasons[1][0], 'missing_value');
    equal(econ.schema.validate('sample_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('sample.schema.json', later).length, 0);
    rejects('validation', () => econ.sample({ ...spec, lag: 0 }));
    rejects('invalid_type', () => econ.sample(JSON.stringify(spec)));
  },

  'quarterly forecasts use only releases known before the borrower decision'(econ) {
    const decision = {
      id: 'q1',
      origin: 4,
      period_end: 50,
      decision: 49,
      cutoff: 48,
      slot: 'close',
      horizons: [0],
    };
    const release = {
      id: 'r',
      entity: 'A',
      name: 'fcf',
      period: 0,
      period_end: 1,
      available: 2,
      value: 12,
    };
    const revision = { ...release, id: 'later', available: 49, value: 35 };
    const spec = {
      issuers: ['A'],
      targets: [{ name: 'fcf', unit: 'USD', higher_better: true }],
      decisions: [decision],
      releases: [release, revision],
      models: ['seasonal'],
    };
    const run = econ.forecast(spec);
    equal(run.schedule.length, 1);
    equal(run.forecasts.length, 1);
    equal(run.forecasts[0].schedule_id, run.schedule[0].id);
    close(run.forecasts[0].value, 12);
    close(run.rows[0].value, 12);
    equal(econ.schema.validate('quarterly_forecast_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('forecast_run.schema.json', run).length, 0);
    const review = econ.evaluateForecasts({
      as_of: 55,
      models: ['seasonal', 'desk'],
      schedule: run.schedule,
      forecasts: [
        ...run.forecasts,
        { schedule_id: run.schedule[0].id, model: 'desk', issued: 48, value: 9 },
      ],
      actuals: [cashRelease(run.schedule[0], 10, 5)],
    });
    equal(review.matched, 1);
    vector(review.rows[0].errors, [2, -1]);
    equal(review.summaries[0].comparisons[0].p_value, null);
    const missing = econ.forecast({ ...spec, releases: [revision] });
    equal(missing.forecasts[0].value, null);
    equal(typeof missing.forecasts[0].reason, 'string');
    rejects('validation', () =>
      econ.forecast({ ...spec, decisions: [{ ...decision, cutoff: 49 }] })
    );
    rejects('invalid_type', () => econ.forecast([]));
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
    equal(result.rows[0].schedule_id, slot.id);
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
    equal(econ.schema.validate('forecast_evaluation_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('forecast_evaluation.schema.json', result).length, 0);
    rejects('validation', () => econ.evaluateForecasts({ ...spec, schedule: [] }));
    rejects('validation', () =>
      econ.evaluateForecasts({
        ...spec,
        forecasts: spec.forecasts.map((point) => ({ ...point, issued: slot.decision })),
      })
    );
    rejects('invalid_type', () => econ.evaluateForecasts([]));
  },

  'named forecast models, reversed losses and exact calendar overlap'(econ) {
    const models = ['peer median', 'AR(1)'];
    const values = [3, 5, 2, 8, 7, 4, 6, 9];
    const schedule = values.map((_, i) => quarterlySlot(i + 1, 2));
    const spec = {
      as_of: 1000,
      models,
      schedule,
      loss: 'squared',
      bootstrap: { seed: 83, replications: 20, block_length: 2 },
      forecasts: values.flatMap((actual, i) =>
        models.map((model, j) => ({
          schedule_id: schedule[i].id,
          issued: schedule[i].cutoff,
          model,
          value: actual + (j ? (i % 4) - 1 : (i % 3) - 1),
        }))
      ),
      actuals: values.map((value, i) => cashRelease(schedule[i], value)),
    };
    const evaluation = econ.evaluateForecasts(spec);
    const group = evaluation.summaries[0];
    vector(group.lag_pairs, [8, 7]);
    equal(Number.isFinite(group.scores['peer median'].calibration.p_value), true);
    const [pair] = group.comparisons;
    equal(pair.first, models[0]);
    equal(pair.second, models[1]);
    equal(pair.adjustment, 'hln');
    close(pair.mean_difference, (5 - 12) / 8);
    const [block] = evaluation.cohorts[0].comparisons;
    close(block.mean_difference, pair.mean_difference);
    equal(Number.isFinite(block.lower) && block.lower <= block.upper, true);
    const reversed = econ.evaluateForecasts({ ...spec, models: [...models].reverse() });
    const [reverse] = reversed.summaries[0].comparisons;
    close(reverse.statistic, -pair.statistic);
    close(reverse.p_value, pair.p_value);
    const gapped = econ.evaluateForecasts({
      ...spec,
      actuals: spec.actuals.filter((_, i) => i !== 3),
    });
    vector(gapped.summaries[0].lag_pairs, [7, 5]);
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
    close(report.updated, 7.6);
    close(report.change, -1.6);
    close(report.assumptions, -1.6);
    close(report.driver_error, 0.2);
    close(report.borrower_error, 0.2);
    close(report.unattributed, 4.8);
    close(report.first_error, 5.2);
    close(report.revision, 1);
    close(report.latest_error, 6.2);
    equal(econ.schema.validate('explanation_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('forecast_explanation.schema.json', report).length, 0);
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
    equal(econ.schema.validate('event_evaluation_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('event_evaluation.schema.json', result).length, 0);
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

  'binary logit probabilities, inference and prediction from a saved fit'(econ) {
    const spec = { names: ['signal'], intercept: true };
    const signal = new Float64Array([0, 0, 0, 0, 1, 1, 1, 1]);
    const fit = econ.logit(signal, [0, 0, 0, 1, 0, 1, 1, 1], spec);
    equal(fit.names.join(','), 'intercept,signal');
    equal(fit.n_obs, 8);
    equal(fit.ridge, 0);
    vector(fit.coefficients, [-Math.log(3), 2 * Math.log(3)]);
    vector(fit.std_errors, [Math.sqrt(4 / 3), Math.sqrt(8 / 3)]);
    vector(fit.probabilities, [0.25, 0.25, 0.25, 0.25, 0.75, 0.75, 0.75, 0.75]);
    close(fit.log_likelihood, 2 * Math.log(0.25) + 6 * Math.log(0.75));
    equal(econ.schema.validate('logit_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('logit_fit.schema.json', fit).length, 0);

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
    vector(constant.coefficients, [Math.log(3)]);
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
    const fit = econ.logit(signal, outcomes, { ...spec, ridge: 1 / Math.log(3) });
    vector(fit.coefficients, [0, Math.log(3)]);
    vector(fit.probabilities, [0.25, 0.25, 0.75, 0.75]);
    close(fit.log_likelihood, 4 * Math.log(0.75));
    equal(fit.std_errors, null);
    equal(econ.schema.validate('logit_fit.schema.json', fit).length, 0);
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
    equal(econ.schema.validate('quantile_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('quantile_fit.schema.json', fit).length, 0);
    equal(econ.schema.validate('quantile_prediction.schema.json', result).length, 0);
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
    const signal = Array.from({ length: 16 }, (_, i) => i % 4);
    const clusters = signal.map((_, i) => Math.floor(i / 4));
    const outcomes = signal.map((v, i) => 1 + 2 * v + [1, -1, -1, 1][v] + (clusters[i] - 1.5) / 5);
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
    equal(econ.schema.validate('robust_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('robust_fit.schema.json', fit).length, 0);
    const forecast = econ.predictRobust(
      JSON.parse(JSON.stringify(fit)),
      new Float64Array([2, -1]),
      ['x']
    );
    equal(forecast instanceof Float64Array, true);
    vector(forecast, [5, -1]);
    const clipped = econ.robust([], [-100, -2, -1, 1, 2, 100], { names: [], intercept: true });
    vector(econ.predictRobust(clipped, [], []), [0]);
    close(clipped.weights[0], (1.345 * clipped.scale) / 100);
    close(clipped.weights[2], 1);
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
    vector(fit.singular_values, [Math.sqrt(10)]);
    vector(fit.eigenvalues, [5]);
    vector(fit.explained_variance, [1]);
    const saved = JSON.parse(JSON.stringify(fit));
    const projected = econ.projectPca(saved, new Float64Array([2, 4, -3, -6]), spec.names);
    vector(projected.flat(), [2 * Math.sqrt(5), -3 * Math.sqrt(5)]);
    vector(econ.reconstructPca(saved, projected).flat(), [2, 4, -3, -6]);
    equal(econ.schema.validate('pca_spec.schema.json', spec).length, 0);
    equal(econ.schema.validate('pca_fit.schema.json', fit).length, 0);
    const scaled = econ.pca([9, 2, 10, 4, 11, 6], {
      names: spec.names,
      standardize: true,
      threshold: 0.95,
    });
    vector(scaled.scales, [1, 2]);
    vector(econ.projectPca(scaled, [[12, 8]], spec.names)[0], [2 * Math.SQRT2]);
    vector(econ.reconstructPca(scaled, [0]).flat(), [10, 4]);
    rejects('validation', () => econ.pca(observations, { ...spec, threshold: 0.8 }));
    rejects('validation', () => econ.pca([[0, 0], [1], [2, 2, 3]], spec));
    rejects('validation', () => econ.projectPca(fit, [[0, 1]], ['rate', 'spread']));
    rejects('validation', () => econ.reconstructPca(fit, [[0, 1]]));
    rejects('invalid_type', () => econ.reconstructPca(fit, [false]));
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
    vector(reordered.coefficients, result.coefficients);
    vector(
      reordered.residuals,
      order.map((i) => result.residuals[i])
    );
    equal(econ.schema.validate('linear_fit.schema.json', result).length, 0);
    equal(econ.schema.validate('linear_spec.schema.json', linearSpec).length, 0);
  },

  'conditional means, interval coverage and coefficient tables'(econ) {
    const fit = econ.linear(x, y, { ...linearSpec, level: 0.9 });
    const prediction = econ.predict(fit, [[0], [1]], ['x']);
    vector(prediction.mean, [2, 3.3]);
    vector(prediction.std_errors, [Math.sqrt(0.044), Math.sqrt(0.0386)]);
    close(prediction.lower[0], fit.lower[0]);
    close(prediction.upper[0], fit.upper[0]);
    equal(prediction.level, 0.9);
    equal(econ.schema.validate('prediction.schema.json', prediction).length, 0);
    vector(econ.predict(fit, new Float64Array([0, 1]), ['x']).mean, prediction.mean);
    const { columns } = econ.coefficientTable(fit);
    equal(
      columns.map((column) => column.name).join(','),
      'term,estimate,std_error,statistic,p_value,lower,upper,level'
    );
    equal(columns[0].data.values.join(','), 'intercept,x');
    vector(columns[1].data.values, [2, 1.3]);
    vector(columns[7].data.values, [0.9, 0.9]);
    rejects('invalid_type', () => econ.coefficientTable(JSON.stringify(fit)));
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
    const weights = [1, 1, 2, 2, 3];
    const wls = (scale) =>
      econ.linear(x, y, {
        ...linearSpec,
        covariance: 'hc3',
        weights: weights.map((w) => scale * w),
      });
    const weighted = wls(1);
    equal(weighted.weighted, true);
    vector(wls(9).coefficients, weighted.coefficients);
    vector(wls(9).covariance.flat(), weighted.covariance.flat());
    const clustered = { ...linearSpec, covariance: 'cr1', clusters: [-2, -2, 5, 5, 8] };
    const fit = econ.linear(x, y, clustered);
    equal(fit.cluster_count, 3);
    equal(fit.reference_df, 2);
    const raw = econ.linear(x, y, { ...clustered, covariance: 'cr0' });
    close(fit.covariance[1][1], 2 * raw.covariance[1][1]);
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
    close(corrected.covariance[0][0], 2 / 3);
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
    close(fe.fit.covariance[0][0], 1 / 36);
    const report = econ.panelDependence(fe, panel);
    equal(report.valid_pairs, 1);
    equal(report.excluded_pairs, 0);
    equal(report.pairs[0].overlap, 3);
    close(report.mean_correlation, 1);
    close(report.cd, Math.sqrt(3));
    close(report.p_value, 0.0832645166635504);
    equal(econ.schema.validate('panel_dependence.schema.json', report).length, 0);
    rejects('validation', () => econ.panelDependence(fe, { ...panel, periods: [1, 2] }));
    rejects('invalid_type', () => econ.panelDependence(fe, null));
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
    const entities = Array.from({ length: 12 }, (_, i) => Math.floor(i / 3));
    const periods = entities.map((_, i) => i % 3);
    const panel = { entities, periods, time_effects: true };
    const z = entities.map((unit, i) => (unit < 2 ? 1 : -1) * (periods[i] - 1));
    const u = entities.map((unit, i) => (unit % 2 === 0 ? 1 : -1) * (periods[i] - 1));
    const d = z.map((v, i) => v + u[i]);
    const response = d.map((v, i) => 3 * v + 2 * u[i]);
    const levels = response.map((v, i) => v + entities[i] + periods[i]);
    const fe = { panel, names: ['treatment'], covariance: 'cr1', level: 0.95 };
    const within = econ.fixedEffects(d, levels, fe);
    close(within.fit.coefficients[0], 4);
    vector(econ.coefficientTable(within.fit).columns[1].data.values, [4]);
    rejects('validation', () => econ.predict(within.fit, [[1]], ['treatment']));
    equal(within.panel.absorbed_rank, 6);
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
    rejects('validation', () => econ.predict(iv.fit, [[1]], ['treatment']));
    close(iv.partial_r_squared, 0.5);
    const ar = econ.andersonRubin([], response, d, z, spec, 3);
    close(ar.statistic, 0);
    close(ar.p_value, 1);
    const panelSpec = { ...spec, panel, intercept: false, covariance: 'cr1' };
    const fit = econ.panelIv([], levels, d, new Float64Array(z), panelSpec);
    close(fit.fit.coefficients[0], 3);
    close(fit.partial_r_squared, 0.5);
    equal(fit.panel.entities, 4);
    rejects('invalid_type', () => econ.andersonRubin([], response, d, z, spec, '3'));
    rejects('validation', () => econ.panelIv([], levels, d, z, spec));
    rejects('validation', () => econ.iv([], response, d, z, panelSpec));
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
    const effects = [0, 2, 4, 6, 0, 0, 10, 12, 0, 0, 0, 0];
    const treated = effects.map((v) => v !== 0);
    const outcomes = effects.map((v, i) => v + entities[i] + periods[i]);
    const fit = econ.did(outcomes, treated, spec);
    vector(
      fit.events.filter((e) => e.event_time >= 0).map((e) => e.effect.estimate),
      [6, 8, 6]
    );
    close(fit.simple.estimate, 6.8);
    equal(fit.controls, 1);
    equal(fit.labels.length, fit.covariance.length);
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
    const scores = Array.from({ length: 36 }, (_, i) => Math.floor(i / 4) - 4);
    const takeup = scores.map((s, i) => Number(i % 4 < (s < 0 ? 1 : 3)));
    const spec = { cutoff: 0, bandwidth: 5, bias_bandwidth: 5, level: 0.95 };
    const sharp = econ.rd(
      scores,
      scores.map((s) => 1 + 2 * s + 5 * Number(s >= 0)),
      null,
      spec
    );
    close(sharp.estimate, 5);
    close(sharp.bias_corrected, 5);
    equal(sharp.n_right, 20);
    const outcome = scores.map((s, i) => 1 + 2 * s + 4 * takeup[i]);
    const fuzzy = econ.rd(scores, outcome, takeup, spec);
    close(fuzzy.outcome_jump, 2);
    close(fuzzy.treatment_jump, 0.5);
    close(fuzzy.estimate, 4);
    rejects('validation', () => econ.rd(scores, outcome, takeup, { ...spec, bandwidth: 1 }));
  },

  'VAR horizon indexing and shock normalization'(econ) {
    const series = [0, 1, 0, 2, 1, 2, 3];
    const spec = { names: ['x'], lags: 1, intercept: true, horizon: 2 };
    const model = econ.var(
      series.map((v) => [v]),
      spec
    );
    equal(model.nobs, 6);
    equal(model.stable, true);
    vector(model.coefficients, [1.25, 0.25]);
    vector(model.forecasts, [2, 1.75]);
    vector(model.fevd, [1, 1]);
    equal(model.irf.length, 3);
    close(model.irf[1], 0.25 * model.irf[0]);
    close(model.forecast_covariance[0], model.covariance[0]);
    for (let i = 0; i < model.nobs; i++) {
      close(model.initial[i] + model.deterministic[i] + model.history[i], series[i + 1]);
    }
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
    vector(fit.ghosh_price_change, [0.1, 0.04]);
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
    equal(selected.nobs, 6);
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
    const fit = econ.bellman(spec);
    vector(fit.values, [4 / 3, 8 / 3]);
    vector(fit.policy, [0, 1]);
    vector(fit.transition, [0, 1, 1, 0]);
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
