import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const column = (table, name) => table.columns.find((c) => c.name === name).data.values;

const path = (name, mean) => ({
  name,
  names: ['output', 'rate'],
  first: 12,
  mean,
  covariance: [],
  lags: 1,
  spectral_radius: 0.5,
  coefficients: [],
  innovation_covariance: [],
  innovations: [],
  n_obs: 0,
  restrictions: [],
  fixed_parameters: true,
});

test('econ: conditionalVarTable unstacks quarter-major driver means', () => {
  const table = econ.conditionalVarTable({
    paths: [path('base', [0.01, 0.04, 0.02, 0.05]), path('downside', [-0.01, 0.06, -0.02, 0.07])],
    warnings: [],
  });
  assert.deepEqual(
    table.columns.map((c) => c.name),
    ['path', 'period', 'output', 'rate']
  );
  assert.deepEqual(column(table, 'path'), ['base', 'base', 'downside', 'downside']);
  assert.deepEqual(column(table, 'output'), [0.01, 0.02, -0.01, -0.02]);
  assert.deepEqual(column(table, 'rate'), [0.04, 0.05, 0.06, 0.07]);
});

test('econ: forecast tables give errors and scores against the first release', () => {
  const evaluation = econ.evaluateForecasts({
    as_of: 290,
    models: ['challenger', 'management'],
    schedule: [
      {
        id: 'q3',
        issuer: 'A',
        target: 'revenue',
        unit: 'USDm',
        origin: 2,
        origin_end: 180,
        period: 3,
        period_end: 270,
        decision: 180,
        cutoff: 179,
        slot: 'review',
        scenario: 'base',
        cohort: 'industrial',
      },
    ],
    forecasts: [
      { schedule_id: 'q3', model: 'management', issued: 179, value: 110 },
      { schedule_id: 'q3', model: 'challenger', issued: 178, value: 101 },
    ],
    actuals: [
      { id: 'initial', issuer: 'A', target: 'revenue', period: 3, available: 280, value: 100 },
    ],
  });
  // Errors are forecast minus actual: 101 - 100 and 110 - 100.
  const errors = econ.forecastErrorsTable(evaluation);
  assert.deepEqual(column(errors, 'model'), ['challenger', 'management']);
  assert.deepEqual(column(errors, 'schedule'), ['q3', 'q3']);
  assert.deepEqual(column(errors, 'issued'), [178, 179]);
  assert.deepEqual(column(errors, 'prediction'), [101, 110]);
  assert.deepEqual(column(errors, 'actual'), ['initial', 'initial']);
  assert.deepEqual(column(errors, 'actual_available'), [280, 280]);
  assert.deepEqual(column(errors, 'actual_value'), [100, 100]);
  assert.deepEqual(column(errors, 'error'), [1, 10]);
  assert.deepEqual(column(econ.forecastScoresTable(evaluation), 'mae'), [1, 10]);
});

test('econ: varianceRatioTable keeps the requested horizon order', () => {
  const table = econ.varianceRatioTable({
    n_obs: 50,
    tests: [
      { horizon: 4, ratio: 0.5, statistic: -2, p_value: 0.04, adjusted_p_value: 0.08 },
      { horizon: 2, ratio: 0.75, statistic: -1, p_value: 0.3, adjusted_p_value: 0.3 },
    ],
  });
  assert.deepEqual(column(table, 'horizon'), [4, 2]);
  assert.deepEqual(column(table, 'adjusted_p_value'), [0.08, 0.3]);
});

test('econ: encompassingTable projects adjusted_p_value verbatim across groups', () => {
  const sample = { first_row: 0, rows: [], excluded: 0, tested_depth: null };
  const table = econ.encompassingTable({
    groups: [
      {
        sample,
        tests: [
          {
            baseline: 'a',
            challenger: 'other',
            intercept: null,
            slope: null,
            std_error: null,
            p_value: 0.04,
            adjusted_p_value: 0.17,
            unavailable: null,
          },
          {
            baseline: 'b',
            challenger: 'other',
            intercept: null,
            slope: null,
            std_error: null,
            p_value: null,
            adjusted_p_value: null,
            unavailable: 'no variance',
          },
        ],
      },
      {
        sample,
        tests: [
          {
            baseline: 'c',
            challenger: 'other',
            intercept: null,
            slope: null,
            std_error: null,
            p_value: 0.01,
            adjusted_p_value: 0.09,
            unavailable: null,
          },
        ],
      },
    ],
  });
  assert.deepEqual(column(table, 'group'), [0, 0, 1]);
  assert.deepEqual(column(table, 'p_value'), [0.04, null, 0.01]);
  assert.deepEqual(column(table, 'adjusted_p_value'), [0.17, null, 0.09]);
});

test('equilibriumTable unstacks period-major simulated levels', () => {
  const fit = econ.schema.get('equilibrium_fit.schema.json').examples[0];
  const table = econ.equilibriumTable({
    ...fit,
    variables: ['a', 'b'],
    periods: 2,
    simulation: [100, 60, 97, 58],
  });
  assert.deepEqual(column(table, 'a'), [100, 97]);
  assert.deepEqual(column(table, 'b'), [60, 58]);
});

test('trialStdDev is zero for scaled copies of one trial', () => {
  const rows = [
    [0.02, 0.04],
    [-0.01, -0.02],
    [0.03, 0.06],
    [0, 0],
    [0.01, 0.02],
  ];
  assert.equal(econ.trialStdDev(rows), 0);
  assert.throws(() => econ.trialStdDev([[0.01], [0.02], [0.03], [0.04]]));
});

const schemaExample = (name) => econ.schema.get(`${name}.schema.json`).examples[0];
const columnNames = (table) => table.columns.map((c) => c.name);
const rowCount = (table) => table.columns[0].data.values.length;

test('econ: ardlSimulationTable reads each simulated step', () => {
  const table = econ.ardlSimulationTable({
    steps: [
      {
        period: 13,
        p10: -1,
        p50: 2,
        p90: 5,
        distribution: {
          negative_frequency: 0.25,
          seed: 7,
          replications: 8,
          successful: 8,
          blocks: 4,
          failures: {},
          draws: null,
        },
      },
    ],
    residual_dependence: null,
  });
  assert.deepEqual(columnNames(table), [
    'period',
    'p10',
    'p50',
    'p90',
    'negative_frequency',
    'replications',
    'successful',
  ]);
  assert.equal(rowCount(table), 1);
  assert.deepEqual(column(table, 'period'), [13]);
  assert.deepEqual(column(table, 'p10'), [-1]);
  assert.deepEqual(column(table, 'p50'), [2]);
  assert.deepEqual(column(table, 'p90'), [5]);
  assert.deepEqual(column(table, 'negative_frequency'), [0.25]);
  assert.deepEqual(column(table, 'replications'), [8]);
  assert.deepEqual(column(table, 'successful'), [8]);
});

test('econ: balanceTable lays out balanced flows', () => {
  const table = econ.balanceTable(schemaExample('balance_fit'));
  assert.deepEqual(columnNames(table), [
    'sector',
    'Energy',
    'Industry',
    'row_target',
    'row_residual',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'sector'), ['Energy', 'Industry']);
  assert.deepEqual(column(table, 'Energy'), [1.5, 4.5]);
  assert.deepEqual(column(table, 'Industry'), [0.5, 1.5]);
  assert.deepEqual(column(table, 'row_target'), [2, 6]);
  assert.deepEqual(column(table, 'row_residual'), [0, 0]);
});

test('econ: coefficientTable projects linear fit terms', () => {
  const table = econ.coefficientTable({
    ...schemaExample('linear_fit'),
    names: ['intercept', 'x'],
    coefficients: [2, 1.5],
    std_errors: [0.5, 0.25],
    statistics: [4, 6],
    p_values: [0.01, 0.001],
    lower: [1, 1],
    upper: [3, 2],
    level: 0.95,
  });
  assert.deepEqual(columnNames(table), [
    'term',
    'estimate',
    'std_error',
    'statistic',
    'p_value',
    'lower',
    'upper',
    'level',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'term'), ['intercept', 'x']);
  assert.deepEqual(column(table, 'estimate'), [2, 1.5]);
  assert.deepEqual(column(table, 'std_error'), [0.5, 0.25]);
  assert.deepEqual(column(table, 'statistic'), [4, 6]);
  assert.deepEqual(column(table, 'p_value'), [0.01, 0.001]);
  assert.deepEqual(column(table, 'lower'), [1, 1]);
  assert.deepEqual(column(table, 'upper'), [3, 2]);
  assert.deepEqual(column(table, 'level'), [0.95, 0.95]);
});

test('econ: dccScoresTable averages holdout losses across models', () => {
  const fit = schemaExample('dcc_fit');
  const template = fit.scores[0];
  const score = (qlike, negativeLogScore) => ({
    ...template,
    model: { qlike, negative_log_score: negativeLogScore },
    ewma: { qlike, negative_log_score: negativeLogScore },
    shrinkage: { qlike, negative_log_score: negativeLogScore },
    historical: { qlike, negative_log_score: negativeLogScore },
  });
  const table = econ.dccScoresTable({ ...fit, scores: [score(1, 2), score(3, 4)] });
  assert.deepEqual(columnNames(table), ['model', 'periods', 'qlike', 'negative_log_score']);
  assert.equal(rowCount(table), 4);
  assert.deepEqual(column(table, 'model'), ['model', 'ewma', 'shrinkage', 'historical']);
  assert.deepEqual(column(table, 'periods'), [2, 2, 2, 2]);
  assert.deepEqual(column(table, 'qlike'), [2, 2, 2, 2]);
  assert.deepEqual(column(table, 'negative_log_score'), [3, 3, 3, 3]);
});

test('econ: dynamicFactorTable unstacks monthly release identifiers', () => {
  const table = econ.dynamicFactorTable({
    ...schemaExample('dynamic_factor_fit'),
    names: ['orders', 'output'],
    first_month: 10,
    source_ids: ['o-10', null, 'o-11', 'y-11'],
  });
  assert.deepEqual(columnNames(table), ['month', 'orders', 'output']);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'month'), [10, 11]);
  assert.deepEqual(column(table, 'orders'), ['o-10', 'o-11']);
  assert.deepEqual(column(table, 'output'), [null, 'y-11']);
});

test('econ: eventReviewsTable lists overall and grouped review rules', () => {
  const table = econ.eventReviewsTable(schemaExample('event_evaluation'));
  assert.deepEqual(columnNames(table), [
    'dimension',
    'group',
    'rule',
    'reviewed',
    'hits',
    'false_alerts',
    'missed',
    'precision',
    'recall',
    'mean_lead_days',
  ]);
  assert.equal(rowCount(table), 9);
  assert.deepEqual(column(table, 'dimension'), [
    'overall',
    'overall',
    'overall',
    'segment',
    'segment',
    'segment',
    'vintage',
    'vintage',
    'vintage',
  ]);
  assert.deepEqual(column(table, 'group'), [
    'all',
    'all',
    'all',
    'trade',
    'trade',
    'trade',
    '2025Q1',
    '2025Q1',
    '2025Q1',
  ]);
  assert.deepEqual(column(table, 'rule'), [
    'model',
    'policy',
    'overridden',
    'model',
    'policy',
    'overridden',
    'model',
    'policy',
    'overridden',
  ]);
  assert.deepEqual(column(table, 'reviewed'), [1, 1, 1, 1, 1, 1, 1, 1, 1]);
  assert.deepEqual(column(table, 'hits'), [1, 0, 0, 1, 0, 0, 1, 0, 0]);
  assert.deepEqual(column(table, 'false_alerts'), [0, 1, 1, 0, 1, 1, 0, 1, 1]);
  assert.deepEqual(column(table, 'missed'), [0, 1, 1, 0, 1, 1, 0, 1, 1]);
  assert.deepEqual(column(table, 'precision'), [1, 0, 0, 1, 0, 0, 1, 0, 0]);
  assert.deepEqual(column(table, 'recall'), [1, 0, 0, 1, 0, 0, 1, 0, 0]);
  assert.deepEqual(column(table, 'mean_lead_days'), [
    10,
    null,
    null,
    10,
    null,
    null,
    10,
    null,
    null,
  ]);
});

test('econ: eventStudyTable lists announcement coefficients and CAR', () => {
  const table = econ.eventStudyTable({
    events: [
      {
        issuer: 'A',
        session: 51,
        overlaps: false,
        estimation_sessions: [8, 47],
        coefficients: [0.01, 0.85],
        abnormal: [0, 0.004, 0],
        car: 0.004,
        unavailable: null,
      },
      {
        issuer: 'B',
        session: 60,
        overlaps: true,
        estimation_sessions: null,
        coefficients: null,
        abnormal: [],
        car: null,
        unavailable: 'overlap',
      },
    ],
    matched: 1,
    mean_car: 0.004,
    std_error: null,
    lower: null,
    upper: null,
    p_value: null,
    unavailable: 'one event',
    warnings: [],
  });
  assert.deepEqual(columnNames(table), [
    'issuer',
    'session',
    'overlaps',
    'alpha',
    'beta',
    'car',
    'unavailable',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'issuer'), ['A', 'B']);
  assert.deepEqual(column(table, 'session'), [51, 60]);
  assert.deepEqual(column(table, 'overlaps'), [false, true]);
  assert.deepEqual(column(table, 'alpha'), [0.01, null]);
  assert.deepEqual(column(table, 'beta'), [0.85, null]);
  assert.deepEqual(column(table, 'car'), [0.004, null]);
  assert.deepEqual(column(table, 'unavailable'), [null, 'overlap']);
});

test('econ: explainForecastTable stacks update and error breakdowns', () => {
  const table = econ.explainForecastTable({
    target: 'revenue',
    period: 4,
    decision: 10,
    forecast: 9.2,
    contributions: [],
    update: {
      decision: 15,
      forecast: 9.7,
      change: 0.5,
      revisions: 0.1,
      news: 0.2,
      assumptions: 0.3,
      refit: -0.1,
      reweight: 0,
      membership: 0,
    },
    error: {
      first_day: 20,
      first_error: 5.2,
      latest_day: null,
      latest_error: null,
      driver_error: 0.2,
      residual_error: 0.3,
      unattributed: 4.7,
      revision: null,
    },
  });
  assert.deepEqual(columnNames(table), ['section', 'component', 'value']);
  assert.equal(rowCount(table), 13);
  assert.deepEqual(column(table, 'section'), [
    'update',
    'update',
    'update',
    'update',
    'update',
    'update',
    'update',
    'error',
    'error',
    'error',
    'error',
    'error',
    'error',
  ]);
  assert.deepEqual(column(table, 'component'), [
    'change',
    'revisions',
    'news',
    'assumptions',
    'refit',
    'reweight',
    'membership',
    'first_error',
    'latest_error',
    'driver_error',
    'residual_error',
    'unattributed',
    'revision',
  ]);
  assert.deepEqual(column(table, 'value'), [
    0.5,
    0.1,
    0.2,
    0.3,
    -0.1,
    0,
    0,
    5.2,
    null,
    0.2,
    0.3,
    4.7,
    null,
  ]);
});

test('econ: famaMacbethTable lists mean coefficients by delay', () => {
  const fit = schemaExample('fama_macbeth_fit');
  const coefTemplate = fit.delays[0].coefficients[0];
  const coef = (mean, stdError, statistic, pValue, lower, upper, nDates) => ({
    ...coefTemplate,
    mean,
    std_error: stdError,
    statistic,
    p_value: pValue,
    lower,
    upper,
    n_dates: nDates,
  });
  const table = econ.famaMacbethTable({
    ...fit,
    names: ['intercept', 'x'],
    delays: [
      {
        ...fit.delays[0],
        delay: 0,
        coefficients: [
          coef(0.01, 0.005, 2, 0.05, 0, 0.02, 4),
          coef(0.02, null, null, null, null, null, 3),
        ],
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'delay',
    'name',
    'mean',
    'std_error',
    'statistic',
    'p_value',
    'lower',
    'upper',
    'dates',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'delay'), [0, 0]);
  assert.deepEqual(column(table, 'name'), ['intercept', 'x']);
  assert.deepEqual(column(table, 'mean'), [0.01, 0.02]);
  assert.deepEqual(column(table, 'std_error'), [0.005, null]);
  assert.deepEqual(column(table, 'statistic'), [2, null]);
  assert.deepEqual(column(table, 'p_value'), [0.05, null]);
  assert.deepEqual(column(table, 'lower'), [0, null]);
  assert.deepEqual(column(table, 'upper'), [0.02, null]);
  assert.deepEqual(column(table, 'dates'), [4, 3]);
});

test('econ: jointMetricTable projects metrics and simultaneous bounds', () => {
  const table = econ.jointMetricTable({
    ...schemaExample('joint_metric_test'),
    metrics: [
      {
        name: 'alpha',
        estimate: 0.02,
        null_value: 0,
        std_error: 0.01,
        statistic: 2,
        p_value: 0.05,
        adjusted_p_value: 0.1,
        lower: 0,
        upper: 0.04,
        simultaneous_lower: -0.01,
        simultaneous_upper: 0.05,
      },
      {
        name: 'beta',
        estimate: -0.01,
        null_value: 0,
        std_error: 0.02,
        statistic: -0.5,
        p_value: 0.6,
        adjusted_p_value: 0.6,
        lower: null,
        upper: 0.03,
        simultaneous_lower: null,
        simultaneous_upper: 0.04,
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'name',
    'estimate',
    'null_value',
    'std_error',
    'statistic',
    'p_value',
    'adjusted_p_value',
    'lower',
    'upper',
    'simultaneous_lower',
    'simultaneous_upper',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'name'), ['alpha', 'beta']);
  assert.deepEqual(column(table, 'estimate'), [0.02, -0.01]);
  assert.deepEqual(column(table, 'null_value'), [0, 0]);
  assert.deepEqual(column(table, 'std_error'), [0.01, 0.02]);
  assert.deepEqual(column(table, 'statistic'), [2, -0.5]);
  assert.deepEqual(column(table, 'p_value'), [0.05, 0.6]);
  assert.deepEqual(column(table, 'adjusted_p_value'), [0.1, 0.6]);
  assert.deepEqual(column(table, 'lower'), [0, null]);
  assert.deepEqual(column(table, 'upper'), [0.04, 0.03]);
  assert.deepEqual(column(table, 'simultaneous_lower'), [-0.01, null]);
  assert.deepEqual(column(table, 'simultaneous_upper'), [0.05, 0.04]);
});

test('econ: mixedEffectsTable lists issuer effects', () => {
  const table = econ.mixedEffectsTable(schemaExample('mixed_effects_fit'));
  assert.deepEqual(columnNames(table), ['issuer', 'sector', 'count', 'weight', 'offset']);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'issuer'), ['A', 'B']);
  assert.deepEqual(column(table, 'sector'), ['Food', 'Food']);
  assert.deepEqual(column(table, 'count'), [2, 2]);
  assert.deepEqual(column(table, 'weight'), [0.875, 0.875]);
  assert.deepEqual(column(table, 'offset'), [-1.75, 1.75]);
});

test('econ: modelConfidenceSetTable lists elimination steps', () => {
  const sample = { first_row: 0, rows: [], excluded: 0, tested_depth: null };
  const table = econ.modelConfidenceSetTable({
    groups: [
      {
        sample,
        retained: ['a', 'b'],
        unavailable: null,
        tests: [
          { statistic: 3.5, p_value: 0.01, adjusted_p_value: 0.01, eliminated: 'flat' },
          { statistic: 0.9, p_value: 0.4, adjusted_p_value: 0.4, eliminated: null },
        ],
      },
      {
        sample,
        retained: ['a'],
        unavailable: null,
        tests: [{ statistic: 2.5, p_value: 0.03, adjusted_p_value: 0.03, eliminated: 'b' }],
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'group',
    'step',
    'statistic',
    'p_value',
    'adjusted_p_value',
    'eliminated',
  ]);
  assert.equal(rowCount(table), 3);
  assert.deepEqual(column(table, 'group'), [0, 0, 1]);
  assert.deepEqual(column(table, 'step'), [1, 2, 1]);
  assert.deepEqual(column(table, 'statistic'), [3.5, 0.9, 2.5]);
  assert.deepEqual(column(table, 'p_value'), [0.01, 0.4, 0.03]);
  assert.deepEqual(column(table, 'adjusted_p_value'), [0.01, 0.4, 0.03]);
  assert.deepEqual(column(table, 'eliminated'), ['flat', null, 'b']);
});

test('econ: newsTable lists release contributions', () => {
  const table = econ.newsTable({
    prior: 10,
    revision: 0.25,
    news: 0.5,
    refit: -0.1,
    current: 10.65,
    contributions: [
      { id: 'o-2', previous_id: 'o-1', surprise: 0.5, weight: 0.5, impact: 0.25 },
      { id: 's-2', previous_id: null, surprise: 2, weight: 0.25, impact: 0.5 },
    ],
  });
  assert.deepEqual(columnNames(table), ['id', 'previous_id', 'surprise', 'weight', 'impact']);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'id'), ['o-2', 's-2']);
  assert.deepEqual(column(table, 'previous_id'), ['o-1', null]);
  assert.deepEqual(column(table, 'surprise'), [0.5, 2]);
  assert.deepEqual(column(table, 'weight'), [0.5, 0.25]);
  assert.deepEqual(column(table, 'impact'), [0.25, 0.5]);
});

test('econ: nowcastTable projects targets and covariance diagonal', () => {
  const fit = schemaExample('nowcast_fit');
  const eq = fit.rows[0].equations[0];
  const table = econ.nowcastTable({
    ...fit,
    covariance: [0.25, 0, 0, 0],
    rows: [
      {
        period: 8,
        target: 'output',
        observed_id: null,
        value: 3.5,
        reason: null,
        update: null,
        update_reason: null,
        equations: [
          { ...eq, mask: [true, false, false] },
          { ...eq, mask: [true, true, false] },
        ],
      },
      {
        period: 7,
        target: 'output',
        observed_id: 'q-7',
        value: 2.25,
        reason: 'closed',
        update: null,
        update_reason: null,
        equations: [],
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'period',
    'target',
    'value',
    'observed',
    'months_observed',
    'std_error',
    'reason',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'period'), [8, 7]);
  assert.deepEqual(column(table, 'target'), ['output', 'output']);
  assert.deepEqual(column(table, 'value'), [3.5, 2.25]);
  assert.deepEqual(column(table, 'observed'), [false, true]);
  assert.deepEqual(column(table, 'months_observed'), [2, null]);
  assert.deepEqual(column(table, 'std_error'), [0.5, 0]);
  assert.deepEqual(column(table, 'reason'), [null, 'closed']);
});

test('econ: pcaTable lists component loadings', () => {
  const table = econ.pcaTable({
    ...schemaExample('pca_fit'),
    names: ['first', 'second'],
    components: 2,
    loadings: [
      [0.6, -0.8],
      [0.8, 0.6],
    ],
  });
  assert.deepEqual(columnNames(table), ['name', 'pc1', 'pc2']);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'name'), ['first', 'second']);
  assert.deepEqual(column(table, 'pc1'), [0.6, 0.8]);
  assert.deepEqual(column(table, 'pc2'), [-0.8, 0.6]);
});

test('econ: penalizedTable lists penalty path and slopes', () => {
  const fit = schemaExample('penalized_fit');
  const table = econ.penalizedTable({
    ...fit,
    model: { ...fit.model, names: ['x1', 'x2'] },
    selected: 1,
    path: [
      {
        lambda: 1,
        coefficients: [0.5, 0],
        intercept: 2,
        objective: 3,
        validation_mse: null,
        fold_mse: [],
        iterations: 1,
        kkt_error: 0,
      },
      {
        lambda: 0.2,
        coefficients: [1.5, -0.5],
        intercept: 1,
        objective: 1.5,
        validation_mse: 0.25,
        fold_mse: [0.25],
        iterations: 2,
        kkt_error: 0,
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'lambda',
    'selected',
    'validation_mse',
    'objective',
    'intercept',
    'x1',
    'x2',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'lambda'), [1, 0.2]);
  assert.deepEqual(column(table, 'selected'), [false, true]);
  assert.deepEqual(column(table, 'validation_mse'), [null, 0.25]);
  assert.deepEqual(column(table, 'objective'), [3, 1.5]);
  assert.deepEqual(column(table, 'intercept'), [2, 1]);
  assert.deepEqual(column(table, 'x1'), [0.5, 1.5]);
  assert.deepEqual(column(table, 'x2'), [0, -0.5]);
});

test('econ: predictiveTable lists walk-forward forecasts', () => {
  const table = econ.predictiveTable({
    names: ['spread'],
    horizon: 1,
    n_obs: 10,
    rho: 0.9,
    bandwidth: 2,
    coefficients: [0.1],
    covariance: null,
    std_errors: null,
    wald: null,
    p_value: null,
    unavailable: 'test',
    ordinary: [0, 0.1],
    forecasts: [
      { origin: 5, target: 6, training: 4, forecast: 0.02, benchmark: 0.01, actual: 0.03 },
    ],
    out_of_sample_r2: null,
    comparison_unavailable: null,
    directional_accuracy: 1,
  });
  assert.deepEqual(columnNames(table), [
    'origin',
    'target',
    'training',
    'forecast',
    'benchmark',
    'actual',
  ]);
  assert.equal(rowCount(table), 1);
  assert.deepEqual(column(table, 'origin'), [5]);
  assert.deepEqual(column(table, 'target'), [6]);
  assert.deepEqual(column(table, 'training'), [4]);
  assert.deepEqual(column(table, 'forecast'), [0.02]);
  assert.deepEqual(column(table, 'benchmark'), [0.01]);
  assert.deepEqual(column(table, 'actual'), [0.03]);
});

test('econ: logitTable preserves fitted terms, Fisher errors and ridge omissions', () => {
  // Saturated binomial log odds and inverse Fisher errors for two groups of four.
  const x = [0, 0, 0, 0, 1, 1, 1, 1];
  const y = [0, 0, 0, 1, 0, 1, 1, 1];
  const spec = { names: ['signal'], intercept: true };
  const fit = econ.logit(x, y, spec);
  const table = econ.logitTable(fit);
  assert.deepEqual(columnNames(table), ['term', 'estimate', 'std_error']);
  assert.deepEqual(column(table, 'term'), ['intercept', 'signal']);
  const estimates = column(table, 'estimate');
  const errors = column(table, 'std_error');
  assert.ok(Math.abs(estimates[0] - -1.0986122886681098) < 1e-10);
  assert.ok(Math.abs(estimates[1] - 2.1972245773362196) < 1e-10);
  assert.ok(Math.abs(errors[0] - 1.1547005383792515) < 1e-10);
  assert.ok(Math.abs(errors[1] - 1.632993161855452) < 1e-10);
  const penalized = econ.logit(x, y, { ...spec, ridge: 1 });
  assert.deepEqual(column(econ.logitTable(penalized), 'std_error'), [null, null]);
  const constant = econ.logit([], [0, 1, 1, 1], { names: [], intercept: true, ridge: 1 });
  assert.ok(
    Math.abs(column(econ.logitTable(constant), 'std_error')[0] - 1.1547005383792517) < 1e-10
  );
  assert.throws(() => econ.logitTable({ ...fit, std_errors: null }), /inconsistent logit fit/);
  assert.throws(() => econ.logitTable({ ...fit, names: ['signal'] }), /named term/);
});

test('econ: robustTable keeps coefficient order and optional bootstrap summaries', () => {
  // Each cluster has symmetric residuals of ±1 about y = 2 + 3x.
  const x = [0, 0, 1, 1, 0, 0, 1, 1];
  const y = [1, 3, 4, 6, 1, 3, 4, 6];
  const spec = { names: ['x'], intercept: true };
  const plain = econ.robustTable(econ.robust(x, y, spec));
  assert.deepEqual(columnNames(plain), ['term', 'estimate', 'std_error', 'lower', 'upper']);
  assert.deepEqual(column(plain, 'term'), ['intercept', 'x']);
  assert.ok(Math.abs(column(plain, 'estimate')[0] - 2) < 1e-10);
  assert.ok(Math.abs(column(plain, 'estimate')[1] - 3) < 1e-10);
  for (const name of ['std_error', 'lower', 'upper']) {
    assert.deepEqual(column(plain, name), [null, null]);
  }
  const fit = econ.robust(x, y, {
    ...spec,
    bootstrap: { seed: 42, replications: 8, clusters: [1, 1, 1, 1, 2, 2, 2, 2] },
  });
  const table = econ.robustTable(fit);
  for (const error of column(table, 'std_error')) {
    assert.ok(error !== null && Math.abs(error) < 1e-10);
  }
  for (const name of ['lower', 'upper']) {
    const values = column(table, name);
    assert.ok(Math.abs(values[0] - 2) < 1e-10);
    assert.ok(Math.abs(values[1] - 3) < 1e-10);
  }
  assert.throws(
    () => econ.robustTable({ ...fit, uncertainty: { ...fit.uncertainty, lower: [2] } }),
    /rows/
  );
  assert.throws(
    () => econ.robustTable({ ...fit, uncertainty: { ...fit.uncertainty, upper: null } }),
    /present together/
  );
});

test('econ: quantileTable pairs bootstrap standard errors with terms', () => {
  // Independent grouped quantiles and NumPy PCG64 draws in reference/2026-12-30-shared.md.
  const fit = econ.quantile([0, 1, 0, 1, 0, 1, 0, 1, 0, 1], [0, 2, 1, 4, 2, 8, 3, 15, 4, 19], {
    names: ['x'],
    intercept: true,
    quantiles: [0.25, 0.75],
    bootstrap: {
      seed: 11,
      replications: 24,
      level: 0.9,
      clusters: [1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
    },
  });
  assert.deepEqual(fit.uncertainty.successful, Array(24).fill(true));
  const table = econ.quantileTable(fit);
  assert.deepEqual(columnNames(table), [
    'quantile',
    'term',
    'estimate',
    'std_error',
    'lower',
    'upper',
  ]);
  assert.equal(rowCount(table), 4);
  assert.deepEqual(column(table, 'quantile'), [0.25, 0.25, 0.75, 0.75]);
  assert.deepEqual(column(table, 'term'), ['intercept', 'x', 'intercept', 'x']);
  for (const [name, expected] of Object.entries({
    estimate: [1, 3, 3, 12],
    std_error: [1.103354568734741, 3.716151585806969, 0.928611242975073, 4.035844828317966],
    lower: [0, 2, 1.15, 3.45],
    upper: [3, 12, 4, 15],
  })) {
    const values = column(table, name);
    expected.forEach((value, i) => assert.ok(Math.abs(values[i] - value) <= 1e-10, name));
  }
});

test('econ: reversionTable exports one headline row', () => {
  const fit = schemaExample('reversion_report');
  const table = econ.reversionTable({
    ...fit,
    n_obs: 32,
    current: 14,
    evidence: 'inconclusive',
    reversion: { ...fit.reversion, phi: 0.5, half_life: 1 },
    half_life_interval: { ...fit.half_life_interval, lower: 0.6, upper: null },
    hurst: { ...fit.hurst, exponent: 0.3 },
    stationary_std: 3,
    z_score: -1,
    break_detected: false,
    unavailable: null,
  });
  assert.deepEqual(columnNames(table), [
    'n_obs',
    'current',
    'evidence',
    'phi',
    'half_life',
    'half_life_lower',
    'half_life_upper',
    'hurst',
    'stationary_std',
    'z_score',
    'break_detected',
    'unavailable',
  ]);
  assert.equal(rowCount(table), 1);
  assert.deepEqual(column(table, 'n_obs'), [32]);
  assert.deepEqual(column(table, 'current'), [14]);
  assert.deepEqual(column(table, 'evidence'), ['inconclusive']);
  assert.deepEqual(column(table, 'phi'), [0.5]);
  assert.deepEqual(column(table, 'half_life'), [1]);
  assert.deepEqual(column(table, 'half_life_lower'), [0.6]);
  assert.deepEqual(column(table, 'half_life_upper'), [null]);
  assert.deepEqual(column(table, 'hurst'), [0.3]);
  assert.deepEqual(column(table, 'stationary_std'), [3]);
  assert.deepEqual(column(table, 'z_score'), [-1]);
  assert.deepEqual(column(table, 'break_detected'), [false]);
  assert.deepEqual(column(table, 'unavailable'), [null]);
});

test('econ: signalStudyTable lists decay rows by entry delay', () => {
  const fit = schemaExample('signal_study');
  const delayTemplate = fit.delays[0];
  const statTemplate = delayTemplate.ic;
  const stat = (mean, pValue = null, nDates = 3) => ({
    ...statTemplate,
    mean,
    p_value: pValue,
    n_dates: nDates,
  });
  const table = econ.signalStudyTable({
    ...fit,
    delays: [
      {
        ...delayTemplate,
        delay: 0,
        ic: stat(0.5),
        rank_ic: stat(0.4),
        quantiles: [stat(-0.1), stat(0.3)],
        spread: stat(0.4, 0.02, 3),
      },
      {
        ...delayTemplate,
        delay: 1,
        ic: stat(null),
        rank_ic: stat(0.2),
        quantiles: [stat(-0.05), stat(0.15)],
        spread: stat(0.2, null, 2),
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'delay',
    'dates',
    'ic',
    'rank_ic',
    'bottom',
    'top',
    'spread',
    'spread_p_value',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'delay'), [0, 1]);
  assert.deepEqual(column(table, 'dates'), [3, 2]);
  assert.deepEqual(column(table, 'ic'), [0.5, null]);
  assert.deepEqual(column(table, 'rank_ic'), [0.4, 0.2]);
  assert.deepEqual(column(table, 'bottom'), [-0.1, -0.05]);
  assert.deepEqual(column(table, 'top'), [0.3, 0.15]);
  assert.deepEqual(column(table, 'spread'), [0.4, 0.2]);
  assert.deepEqual(column(table, 'spread_p_value'), [0.02, null]);
});

test('econ: signalsTable lists horizons and entry delays', () => {
  const fit = schemaExample('evaluate_signals_fit');
  const horizonTemplate = fit.horizons[0];
  const delayTemplate = horizonTemplate.study.delays[0];
  const statTemplate = delayTemplate.ic;
  const stat = (mean, pValue = null, nDates = 2) => ({
    ...statTemplate,
    mean,
    p_value: pValue,
    n_dates: nDates,
  });
  const table = econ.signalsTable({
    ...fit,
    horizons: [
      {
        ...horizonTemplate,
        horizon: 1,
        study: {
          ...horizonTemplate.study,
          delays: [
            {
              ...delayTemplate,
              delay: 0,
              ic: stat(0.5),
              rank_ic: stat(0.6),
              quantiles: [stat(-0.2), stat(0), stat(0.4)],
              spread: stat(0.6, 0.04, 3),
            },
          ],
        },
      },
      {
        ...horizonTemplate,
        horizon: 4,
        study: {
          ...horizonTemplate.study,
          delays: [
            {
              ...delayTemplate,
              delay: 1,
              ic: stat(null),
              rank_ic: stat(0.2),
              quantiles: [stat(-0.1), stat(0.1)],
              spread: stat(0.2, null, 2),
            },
          ],
        },
      },
    ],
  });
  assert.deepEqual(columnNames(table), [
    'horizon',
    'delay',
    'dates',
    'ic',
    'rank_ic',
    'bottom',
    'top',
    'spread',
    'spread_p_value',
  ]);
  assert.equal(rowCount(table), 2);
  assert.deepEqual(column(table, 'horizon'), [1, 4]);
  assert.deepEqual(column(table, 'delay'), [0, 1]);
  assert.deepEqual(column(table, 'dates'), [3, 2]);
  assert.deepEqual(column(table, 'ic'), [0.5, null]);
  assert.deepEqual(column(table, 'rank_ic'), [0.6, 0.2]);
  assert.deepEqual(column(table, 'bottom'), [-0.2, -0.1]);
  assert.deepEqual(column(table, 'top'), [0.4, 0.1]);
  assert.deepEqual(column(table, 'spread'), [0.6, 0.2]);
  assert.deepEqual(column(table, 'spread_p_value'), [0.04, null]);
});

test('econ: varFevdTable lists each horizon and response', () => {
  const fit = schemaExample('var_fit');
  const names = fit.spec.names.slice(0, 2);
  const table = econ.varFevdTable({
    ...fit,
    spec: { ...fit.spec, names },
    fevd: [1, 0, 0.25, 0.75, 0.9, 0.1, 0.3, 0.7],
  });
  assert.deepEqual(columnNames(table), ['horizon', 'response', ...names]);
  assert.equal(rowCount(table), 4);
  assert.deepEqual(column(table, 'horizon'), [1, 1, 2, 2]);
  assert.deepEqual(column(table, 'response'), [names[0], names[1], names[0], names[1]]);
  assert.deepEqual(column(table, names[0]), [1, 0.25, 0.9, 0.3]);
  assert.deepEqual(column(table, names[1]), [0, 0.75, 0.1, 0.7]);
});

test('econ: vecmTable unstacks horizon-major forecasts', () => {
  const table = econ.vecmTable({
    ...schemaExample('vecm_fit'),
    forecasts: [822, 399, 839, 407, 853, 413],
  });
  assert.deepEqual(columnNames(table), ['step', 'issuer', 'index']);
  assert.equal(rowCount(table), 3);
  assert.deepEqual(column(table, 'step'), [1, 2, 3]);
  assert.deepEqual(column(table, 'issuer'), [822, 839, 853]);
  assert.deepEqual(column(table, 'index'), [399, 407, 413]);
});

test('econ: rollingLinearTable preserves the end_period column', () => {
  const fit = schemaExample('rolling_fit');
  assert.deepEqual(column(econ.rollingLinearTable(fit), 'end_period'), fit.end_periods);
});

test('econ: didTable preserves the event_time column', () => {
  const fit = schemaExample('did_fit');
  assert.deepEqual(
    column(econ.didTable(fit), 'event_time'),
    fit.events.map((event) => event.event_time)
  );
});

test('econ: correlogramTable preserves the acf column', () => {
  const fit = schemaExample('correlogram_fit');
  assert.deepEqual(column(econ.correlogramTable(fit), 'acf'), fit.acf);
});

test('econ: garchTable preserves the variance column', () => {
  const fit = schemaExample('garch_fit');
  assert.deepEqual(column(econ.garchTable(fit), 'variance'), fit.variance);
});

test('econ: regimeTable preserves the filtered_0 column', () => {
  const fit = schemaExample('regime_fit');
  assert.deepEqual(
    column(econ.regimeTable(fit), 'filtered_0'),
    fit.filtered.map((row) => row[0])
  );
});

test('econ: kalmanTable preserves the filtered column', () => {
  const fit = schemaExample('kalman_fit');
  assert.deepEqual(column(econ.kalmanTable(fit), 'filtered'), fit.filtered_mean);
});

test('econ: arimaTable preserves the forecast column', () => {
  const fit = schemaExample('arima_fit');
  assert.deepEqual(column(econ.arimaTable(fit), 'forecast'), fit.forecasts);
});

test('econ: forecastSummaryTable preserves the model column', () => {
  const fit = schemaExample('forecast_evaluation').summaries[0];
  assert.deepEqual(column(econ.forecastSummaryTable(fit), 'model'), Object.keys(fit.scores).sort());
});

test('econ: decomposeTable preserves the change column', () => {
  const fit = schemaExample('decomposition_fit');
  assert.deepEqual(column(econ.decomposeTable(fit), 'change'), fit.change);
});

test('econ: spreadStudyTable preserves the period column', () => {
  const fit = schemaExample('spread_study');
  assert.deepEqual(column(econ.spreadStudyTable(fit), 'period'), fit.spec.periods);
});

test('econ: riskReplayTable preserves the actual column', () => {
  const fit = schemaExample('risk_replay');
  assert.deepEqual(
    column(econ.riskReplayTable(fit), 'actual'),
    fit.forecasts.map((row) => row.actual)
  );
});

test('econ: all 45 table exports reject non-plain-object inputs with invalid_type', () => {
  const tableExports = Object.keys(econ)
    .filter((key) => key.endsWith('Table'))
    .sort();
  assert.equal(tableExports.length, 45);
  for (const name of tableExports) {
    for (const badInput of ['{}', [], new Float64Array([1]), 1]) {
      assert.throws(
        () => econ[name](badInput),
        (error) => error instanceof TypeError && error.kind === 'invalid_type',
        `${name}(${typeof badInput}) must throw TypeError(invalid_type)`
      );
    }
  }
});

test('econ: Slice 15 negative contract checks across adjustPValues, trialStdDev, projectPca, varianceRatio, and did', () => {
  for (const unknown of ['bogus', 'romano_wolf']) {
    assert.throws(
      () => econ.adjustPValues([0.1], unknown),
      (error) => !(error instanceof TypeError) && error.kind === 'validation',
      `adjustPValues(${unknown}) must throw validation, not invalid_type`
    );
  }
  assert.throws(
    () => econ.adjustPValues([0.1], 123),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );

  assert.throws(
    () => econ.trialStdDev([]),
    (error) =>
      !(error instanceof TypeError) &&
      error.kind === 'validation' &&
      !String(error.message).includes('returns[0]')
  );
  // Sparse array with an empty leading slot rejects with label "returns" at
  // finstack-quant-wasm/src/api/econ/research.rs:133-135 before calling numbers(&first, "returns[0]") at line 136.
  const sparseHead = [];
  sparseHead[1] = [0.1, 0.2];
  for (const bad of [new Float64Array([0.1, 0.2, 0.3, 0.4]), [0.1, 0.2, 0.3, 0.4], sparseHead]) {
    assert.throws(
      () => econ.trialStdDev(bad),
      (error) => error instanceof TypeError && error.kind === 'invalid_type'
    );
  }

  assert.throws(
    () => econ.projectPca(schemaExample('pca_fit'), [[], []], []),
    (error) =>
      !(error instanceof TypeError) &&
      error.kind === 'validation' &&
      /PCA names must match training order/.test(String(error.message))
  );

  assert.throws(
    () => econ.varianceRatio([1, 2, 3, 4], [2, 'bad']),
    (error) =>
      error instanceof TypeError &&
      error.kind === 'invalid_type' &&
      String(error.message).includes('horizons[1]')
  );

  assert.throws(
    () => econ.did([1, 2], [false, 'bad'], {}),
    (error) =>
      error instanceof TypeError &&
      error.kind === 'invalid_type' &&
      String(error.message).includes('treated[1]')
  );
});
