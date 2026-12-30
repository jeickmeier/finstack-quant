import { latentCases } from './econ_latent.mjs';
import { structuralCases } from './econ_structural.mjs';
// Independent numerical controls and input data are documented by family in
// finstack-quant/econ/tests/reference. The same calls run in Node and the browser.
export const empiricalCallbacks = {
  nonlinearGmm: (p) => [p, p, p],
  smm: ({ parameters: p }) => [p, p, p],
  customCovariance: (context) => ({ names: context.names, matrix: [[0.5]] }),
};

export function verify(actual, expected, path, absoluteTolerance) {
  if (Array.isArray(expected)) {
    if (!Array.isArray(actual) || actual.length !== expected.length)
      throw new Error(`${path} shape mismatch`);
    expected.forEach((value, i) => verify(actual[i], value, `${path}[${i}]`, absoluteTolerance));
  } else if (expected !== null && typeof expected === 'object') {
    for (const [key, value] of Object.entries(expected))
      verify(actual[key], value, `${path}.${key}`, absoluteTolerance);
  } else if (typeof expected === 'number') {
    if (
      !Number.isFinite(actual) ||
      Math.abs(actual - expected) > (absoluteTolerance ?? 1e-8 + 1e-8 * Math.abs(expected))
    ) {
      throw new Error(`${path} expected ${expected}, got ${actual}`);
    }
  } else if (actual !== expected) throw new Error(`${path} expected ${expected}, got ${actual}`);
}

export function rejects(kind, call, pattern) {
  try {
    call();
  } catch (error) {
    if (error.kind !== kind) throw error;
    if (pattern && !pattern.test(error.message)) throw error;
    return;
  }
  throw new Error(`Expected a ${kind} error`);
}

function check(name, spec, expected, invalid, absoluteTolerance) {
  return (econ) => {
    const args = Object.hasOwn(empiricalCallbacks, name) ? [empiricalCallbacks[name]] : [];
    verify(econ[name](spec, ...args), expected, name, absoluteTolerance);
    rejects('validation', () => econ[name]({ ...spec, ...invalid }, ...args));
  };
}

export const empiricalCases = {
  ...latentCases(check),
  ...structuralCases(check),
  arSpectrum: check(
    'arSpectrum',
    {
      y: [1.0, 1.0, 0.0, 1.0, 0.5],
      periods: null,
      order: 1,
      intercept: false,
      frequency: [0.0, 0.5],
    },
    { n_obs: 4, ar: [0.5], variance: 0.375 },
    { order: 0 }
  ),
  ardlBounds: check(
    'ardlBounds',
    {
      names: ['x'],
      y: [1, 2, 5, 2, 3, 6, 7, 7, 11, 10],
      x: [[1], [4], [2], [3], [7], [6], [5], [10], [9], [8]],
      orders: [{ p: 1, q: [1] }],
      case: 'constant',
      criterion: 'bic',
      horizon: 3,
      alpha: 0.05,
      reference: { kind: 'critical', f: [4.94, 5.73], t: [-2.86, -3.22] },
    },
    { n_obs: 9, long_run: [1.1209689517368582] },
    { known_i2: true }
  ),
  baxterKing: check(
    'baxterKing',
    { y: [1, 2, 3, 5, 8, 4, 2, 7], periods: null, low: 2, high: 4, order: 1 },
    {
      periods: [1, 2, 3, 4, 5, 6],
      weights: [-0.2727699620612635, 0.545539924122527, -0.2727699620612635],
    },
    { high: 2 }
  ),
  beveridgeNelson: check(
    'beveridgeNelson',
    {
      y: [1, 2, 3, 5, 8, 4, 2, 7],
      periods: null,
      p: 1,
      q: 0,
      intercept: true,
      method: 'css',
      fixed: null,
    },
    {
      periods: [2, 3, 4, 5, 6, 7],
      drift: 0.737704918032787,
      cycle: [
        0.03762429454447727, 0.18106691749529694, 0.32450954044611663, -0.6795888202096211,
        -0.39270357430798175, 0.611394786347756,
      ],
    },
    { p: 8 }
  ),
  boostedHp: check(
    'boostedHp',
    { y: [1, 2, 3, 5, 8, 4, 2, 7], periods: null, lambda: 1, max_iterations: 2, stopping: 'bic' },
    { scores: [3.033095187352822, 3.068201477011005], fit: { iterations: 1 } },
    { lambda: 0 }
  ),
  bubbleScan: check(
    'bubbleScan',
    {
      y: [0, 2, -1, 3, 2, 5, 3, 7, 11, 19, 32, 53, 89],
      first: 2001,
      min_window: 6,
      duration: 2,
      replications: 39,
      seed: 421,
      calibration: 'wild_normal',
    },
    { sadf: 11.99184425361454, gsadf: 26.90552294084268, n_obs: 13 },
    { min_window: 2 }
  ),
  burgSpectrum: check(
    'burgSpectrum',
    {
      y: [-2, 0, 2, 1, -1, -2, 1, 0, 2, 1, -1, 0],
      periods: null,
      order: 4,
      aic: true,
      frequency: [0.0, 0.25, 0.5],
    },
    { order: 3, variance: 0.9726908879758042 },
    { order: 0 }
  ),
  calendarSample: check(
    'calendarSample',
    {
      frequency: 4,
      origin: 2,
      sample: {
        as_of: 32,
        data_cutoff: 30,
        lag: 1,
        lead: 1,
        names: ['sales'],
        peers: ['A'],
        rows: [
          {
            available: 32,
            entity: 'A',
            id: 'r2',
            period: 2,
            period_end: 30,
            revision: 1,
            values: [12.0],
          },
          {
            available: 16,
            entity: 'A',
            id: 'r1',
            period: 1,
            period_end: 15,
            revision: 1,
            values: [10.0],
          },
        ],
        units: ['USD'],
      },
    },
    { origin: 2, lag: [{ endpoints: 1, retained: 1, gaps: 0, missing: 0 }] },
    { frequency: 0 }
  ),
  cointegratingRegression: check(
    'cointegratingRegression',
    {
      data: {
        y: [3, 8, 8, 10, 10, 19, 18, 12, 21, 28, 19, 22, 30, 30, 33, 35],
        x: [[2], [4], [3], [5], [6], [9], [8], [7], [10], [13], [11], [12], [15], [14], [16], [18]],
      },
      method: 'dols',
      regression: 'constant',
      lags: 0,
      leads: 0,
      bandwidth: 1,
      kernel: 'bartlett',
    },
    { slopes: [1.9781164854730364], n_obs: 15 },
    { leads: 30 }
  ),
  correlatedComponents: check(
    'correlatedComponents',
    {
      y: [1, 2, 3, 5, 8, 4, 2, 7],
      periods: null,
      drift: 0,
      ar: [0.5, 0],
      trend_sd: 1,
      cycle_sd: 1,
      correlation: -0.5,
      initial_mean: [0, 0, 0],
      initial_covariance: [1, 0, 0, 0, 1, 0, 0, 0, 1],
    },
    { periods: [0, 1, 2, 3, 4, 5, 6, 7], log_likelihood: -31.78844679932318 },
    { correlation: 1.1 }
  ),
  filterResponse: check(
    'filterResponse',
    { filter: { hp_cycle: { lambda: 1.0 } }, frequency: [0.0, 0.25, 0.5] },
    { gain: [0.0, 0.8, 0.9411764705882353] },
    { frequency: [0.75] }
  ),
  forecastAccuracy: check(
    'forecastAccuracy',
    {
      evaluation: {
        actuals: [
          {
            available: 40,
            id: 'first',
            issuer: 'issuer',
            period: 3,
            target: 'revenue',
            value: 100.0,
          },
          {
            available: 60,
            id: 'revision',
            issuer: 'issuer',
            period: 3,
            target: 'revenue',
            value: 999.0,
          },
        ],
        as_of: 50,
        bootstrap: null,
        forecasts: [
          {
            base_id: null,
            base_period: null,
            crossed: false,
            issued: 19,
            lower: null,
            model: 'management',
            p10: null,
            p50: null,
            p90: null,
            reason: null,
            schedule_id: 'review',
            steps: null,
            upper: null,
            value: 110.0,
          },
          {
            base_id: null,
            base_period: null,
            crossed: false,
            issued: 19,
            lower: null,
            model: 'seasonal',
            p10: null,
            p50: null,
            p90: null,
            reason: null,
            schedule_id: 'review',
            steps: null,
            upper: null,
            value: 96.0,
          },
          {
            base_id: null,
            base_period: null,
            crossed: false,
            issued: 19,
            lower: 99.0,
            model: 'challenger',
            p10: 99.0,
            p50: 101.0,
            p90: 103.0,
            reason: null,
            schedule_id: 'review',
            steps: null,
            upper: 103.0,
            value: 101.0,
          },
        ],
        loss: 'absolute',
        models: ['challenger', 'management', 'seasonal'],
        policy: 'latest',
        schedule: [
          {
            cohort: 'peers',
            cutoff: 19,
            decision: 20,
            id: 'review',
            issuer: 'issuer',
            origin: 2,
            origin_end: 20,
            period: 3,
            period_end: 30,
            scenario: 'base',
            slot: 'quarter_end',
            target: 'revenue',
            unit: 'USD',
          },
        ],
      },
      season: 1,
      nested: [['management', 'challenger']],
    },
    { evaluation: { matched: 1, excluded: 0 }, season: 1 },
    { season: 0 }
  ),
  fourierFilter: check(
    'fourierFilter',
    { y: [2.0, 3.0, 2.0, 1.0], periods: [1, 2, 3, 4], low: 0.25, high: 0.25 },
    { bins: [1], component: [0.0, 1.0, 0.0, -1.0], remainder: [2.0, 2.0, 2.0, 2.0] },
    { low: 0.4 }
  ),
  fundamentalness: check(
    'fundamentalness',
    {
      innovations: [[1], [-1], [1], [-1], [1], [-1], [1], [-1]],
      bandwidth: 2,
      lags: 0,
      factors: null,
    },
    { n_obs: 8 },
    { bandwidth: 1 }
  ),
  hamilton: check(
    'hamilton',
    { y: [1, 2, 3, 5, 8, 4, 2, 7], periods: null, horizon: 2, lags: 1 },
    {
      periods: [2, 3, 4, 5, 6, 7],
      lost_start: 2,
      coefficients: [6.097297297297302, -0.3297297297297302],
    },
    { horizon: 0 }
  ),
  identify: check(
    'identify',
    {
      spec: { names: ['output', 'rate'], lags: 1, intercept: false, horizon: 1 },
      coefficients: [0.4, 0.2, 0, 0.5],
      covariance: [4, 2, 2, 2],
      method: 'cholesky',
    },
    { impact: [2, 0, 1, 1], responses: [2, 0, 1, 1, 1, 0.2, 0.5, 0.5], attempts: 1 },
    { covariance: [1, 2, 2, 1] }
  ),
  longRunCovariance: check(
    'longRunCovariance',
    {
      names: ['score'],
      scores: [1.0, 1.0, 0.0, 1.0, 0.5],
      periods: null,
      demean: false,
      prewhiten: true,
      bandwidth: 0,
      kernel: 'bartlett',
      divisor: 'rows',
    },
    { n_obs: 4, denominator: 4.0, covariance: [[1.5]] },
    { bandwidth: 4 }
  ),
  midas: check(
    'midas',
    {
      periods: [
        { period: 1, anchor: 2, y: 3, available: 3 },
        { period: 2, anchor: 4, y: 2, available: 5 },
        { period: 3, anchor: 6, y: 7, available: 7 },
        { period: 4, anchor: 8, y: 5, available: 9 },
        { period: 5, anchor: 10, y: 6, available: 11 },
        { period: 6, anchor: 12, y: 1, available: 13 },
        { period: 7, anchor: 14 },
      ],
      drivers: [
        {
          name: 'x',
          lags: 2,
          weight: 'unrestricted',
          releases: [
            { period: 1, available: 1, value: 1 },
            { period: 2, available: 2, value: 3 },
            { period: 3, available: 3, value: 2 },
            { period: 4, available: 4, value: 4 },
            { period: 5, available: 5, value: 3 },
            { period: 6, available: 6, value: 8 },
            { period: 7, available: 7, value: 4 },
            { period: 8, available: 8, value: 5 },
            { period: 9, available: 9, value: 2 },
            { period: 10, available: 10, value: 7 },
            { period: 11, available: 11, value: 6 },
            { period: 12, available: 12, value: 3 },
            { period: 13, available: 13, value: 8 },
            { period: 14, available: 14, value: 4 },
          ],
        },
      ],
      ar: 0,
      cutoff: 14,
    },
    { n_obs: 6, forecasts: [2.06122448979592] },
    { cutoff: 0 }
  ),
  panelCausality: check(
    'panelCausality',
    {
      panel: {
        names: ['a', 'b'],
        entities: [
          1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
          4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
          7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
        ],
        periods: [
          1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9,
          10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8,
          9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
        ],
        values: [
          [-5, 0],
          [-1, 5],
          [4, -3],
          [-5, 3],
          [0, 4],
          [5, 2],
          [3, 4],
          [6, 4],
          [-3, -4],
          [0, 6],
          [-3, 0],
          [-3, -5],
          [-5, 1],
          [-1, 2],
          [-5, 6],
          [-4, 3],
          [-3, 0],
          [-2, 6],
          [-2, 4],
          [-1, 6],
          [-1, 3],
          [6, -1],
          [-4, -4],
          [3, -1],
          [-4, 6],
          [-3, 3],
          [6, 0],
          [5, -1],
          [0, 4],
          [6, 5],
          [5, 1],
          [5, 2],
          [-4, 0],
          [0, 7],
          [6, 5],
          [7, -2],
          [1, -3],
          [-3, 5],
          [4, 2],
          [7, -1],
          [-2, 0],
          [-2, 0],
          [4, 1],
          [2, 2],
          [-5, -3],
          [6, -2],
          [-4, 6],
          [6, 1],
          [0, -3],
          [-1, -4],
          [-4, 0],
          [4, 4],
          [1, -5],
          [-4, 6],
          [4, -2],
          [6, 1],
          [5, -5],
          [2, 1],
          [-1, 1],
          [6, -4],
          [4, 5],
          [1, -2],
          [-2, 4],
          [-3, 7],
          [-2, -5],
          [2, 2],
          [-1, 2],
          [3, 5],
          [-2, -2],
          [5, -4],
          [0, 6],
          [3, -1],
          [-2, -2],
          [2, 2],
          [-1, -1],
          [-4, 0],
          [3, -4],
          [-3, -5],
          [-3, 2],
          [7, 7],
        ],
      },
      lags: 1,
      cause: 'a',
      response: 'b',
    },
    { entities: [1, 2, 3, 4, 5, 6, 7, 8] },
    { lags: 0 }
  ),
  panelCointegration: check(
    'panelCointegration',
    {
      units: [
        {
          y: [3, 8, 8, 10, 10, 19, 18, 12, 21, 28, 19, 22, 30, 30, 33, 35],
          x: [
            [2],
            [4],
            [3],
            [5],
            [6],
            [9],
            [8],
            [7],
            [10],
            [13],
            [11],
            [12],
            [15],
            [14],
            [16],
            [18],
          ],
        },
        {
          y: [5, 12, 11, 15, 16, 28, 26, 19, 31, 41, 30, 34, 45, 44, 49, 53],
          x: [
            [2],
            [4],
            [3],
            [5],
            [6],
            [9],
            [8],
            [7],
            [10],
            [13],
            [11],
            [12],
            [15],
            [14],
            [16],
            [18],
          ],
        },
      ],
      method: { mean_group: 'dols' },
      regression: 'constant',
      lags: 0,
      leads: 0,
      bandwidth: 1,
      kernel: 'bartlett',
    },
    { slopes: [2.4781164854730364], n_units: 2 },
    { lags: 40 }
  ),
  panelRoots: check(
    'panelRoots',
    {
      names: ['a', 'b', 'c', 'd'],
      periods: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
      levels: [
        [1, 3, 2, 4, 7, 8, 6, 5, 9, 7, 8, 12],
        [5, 6, 2, 4, 3, 1, 8, 7, 5, 9, 10, 7],
        [9, 8, 6, 2, 1, 3, 5, 7, 6, 4, 6, 1],
        [2, 3, 1, 4, 7, 9, 6, 8, 4, 3, 7, 8],
      ],
      method: 'ips',
      regression: 'constant',
      lags: 0,
      factors: 0,
      replications: 39,
      seed: 123,
    },
    { statistic: -1.67634374112425, n_obs: 11, names: ['a', 'b', 'c', 'd'] },
    { periods: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13] }
  ),
  panelVar: check(
    'panelVar',
    {
      panel: {
        names: ['a', 'b'],
        entities: [
          1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
          4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
          7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
        ],
        periods: [
          1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9,
          10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8,
          9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
        ],
        values: [
          [-5, 0],
          [-1, 5],
          [4, -3],
          [-5, 3],
          [0, 4],
          [5, 2],
          [3, 4],
          [6, 4],
          [-3, -4],
          [0, 6],
          [-3, 0],
          [-3, -5],
          [-5, 1],
          [-1, 2],
          [-5, 6],
          [-4, 3],
          [-3, 0],
          [-2, 6],
          [-2, 4],
          [-1, 6],
          [-1, 3],
          [6, -1],
          [-4, -4],
          [3, -1],
          [-4, 6],
          [-3, 3],
          [6, 0],
          [5, -1],
          [0, 4],
          [6, 5],
          [5, 1],
          [5, 2],
          [-4, 0],
          [0, 7],
          [6, 5],
          [7, -2],
          [1, -3],
          [-3, 5],
          [4, 2],
          [7, -1],
          [-2, 0],
          [-2, 0],
          [4, 1],
          [2, 2],
          [-5, -3],
          [6, -2],
          [-4, 6],
          [6, 1],
          [0, -3],
          [-1, -4],
          [-4, 0],
          [4, 4],
          [1, -5],
          [-4, 6],
          [4, -2],
          [6, 1],
          [5, -5],
          [2, 1],
          [-1, 1],
          [6, -4],
          [4, 5],
          [1, -2],
          [-2, 4],
          [-3, 7],
          [-2, -5],
          [2, 2],
          [-1, 2],
          [3, 5],
          [-2, -2],
          [5, -4],
          [0, 6],
          [3, -1],
          [-2, -2],
          [2, 2],
          [-1, -1],
          [-4, 0],
          [3, -4],
          [-3, -5],
          [-3, 2],
          [7, 7],
        ],
      },
      transform: 'fd',
      system: true,
      collapse: true,
      two_step: true,
      windmeijer: true,
      models: [{ lags: 1, min_lag: 2, max_lag: 3 }],
      selection: 'bic',
      horizon: 3,
      bootstrap: [],
    },
    { n_obs: 64, selected: 0 },
    { horizon: 0 }
  ),
  periodogramTest: check(
    'periodogramTest',
    { y: [1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0], periods: null },
    { fisher_g: 0.5, fisher_p_value: 0.75, cumulative: [0.5, 0.5, 1.0], bartlett_d: 0.5 },
    { y: [1.0, 1.0, 1.0, 1.0, 1.0] }
  ),
  projections: check(
    'projections',
    {
      rows: [
        { period: 0, outcome: 2, shock: 0 },
        { period: 1, outcome: 4, shock: 1 },
        { period: 2, outcome: 3, shock: 0 },
        { period: 3, outcome: 5, shock: 1 },
        { period: 4, outcome: 4, shock: 0 },
        { period: 5, outcome: 7, shock: 1 },
      ],
      horizons: [0, 1],
      lags: 0,
      cumulative: false,
      level: 0.95,
      inference: 'white',
      method: 'linear',
    },
    {
      responses: [
        { horizon: 0, effects: [2.333333333333333], rows: [0, 1, 2, 3, 4, 5] },
        { horizon: 1, effects: [-1.8333333333333333], rows: [0, 1, 2, 3, 4] },
      ],
    },
    { horizons: [0, 0] }
  ),
  quantileVar: check(
    'quantileVar',
    {
      names: ['a', 'b'],
      values: [
        [-5, 0],
        [-1, 5],
        [4, -3],
        [-5, 3],
        [0, 4],
        [5, 2],
        [3, 4],
        [6, 4],
        [-3, -4],
        [0, 6],
      ],
      lags: 1,
      quantiles: [0.5],
      horizon: 3,
    },
    { n_obs: 9 },
    { quantiles: [0.75, 0.25] }
  ),
  residualCointegration: check(
    'residualCointegration',
    {
      data: {
        y: [3, 8, 8, 10, 10, 19, 18, 12, 21, 28, 19, 22, 30, 30, 33, 35],
        x: [[2], [4], [3], [5], [6], [9], [8], [7], [10], [13], [11], [12], [15], [14], [16], [18]],
      },
      test: 'engle_granger',
      regression: 'constant',
      lags: 0,
      bandwidth: 0,
      kernel: 'bartlett',
    },
    { statistics: [-3.959161714976153], slopes: [2.022475856014047] },
    { lags: 40 }
  ),
  separate: check(
    'separate',
    {
      names: ['x', 'y'],
      innovations: [-1, -2, -1, 0, -1, 0, -1, 2, 1, -2, 1, 0, 1, 0, 1, 2],
      method: 'jade',
      starts: 1,
      covariance: null,
    },
    {
      n_obs: 8,
      names: ['x', 'y'],
      impact: [
        [1, 0],
        [0, 1.4142135623730951],
      ],
    },
    { starts: 0 }
  ),
  shockTests: check(
    'shockTests',
    {
      names: ['a', 'b'],
      shocks: [-1, -2, -1, 0, -1, 0, -1, 2, 1, -2, 1, 0, 1, 0, 1, 2],
      permutations: 31,
      seed: 97,
      level: 0.05,
    },
    { n_obs: 8, gaussian_count: 2 },
    { permutations: 0 }
  ),
  shocks: check(
    'shocks',
    {
      spec: { names: ['output', 'prices'], lags: 1, intercept: false, horizon: 2 },
      source: {
        fixed: {
          coefficients: [0.4, 0.2, 0, 0.5],
          covariance: [4, 2, 2, 2],
          history: { initial: [1, 2], periods: [10, 11], innovations: [2, 1, 0, 1] },
        },
      },
      method: 'cholesky',
    },
    {
      responses: [2, 0, 1, 1, 1, 0.2, 0.5, 0.5, 0.5, 0.18, 0.25, 0.25],
      fevd: [1, 0, 0.5, 0.5, 0.9920634920634921, 0.007936507936507936, 0.5, 0.5],
      history: { periods: [10, 11], observations: [2.8, 2, 1.52, 2], shocks: [1, 0, 0, 1] },
    },
    { scales: [{ shock: 1, response: 0, target: 1 }] }
  ),
  stability: check(
    'stability',
    {
      data: {
        names: [],
        x: [[], [], [], [], [], [], [], [], [], [], [], [], [], [], [], [], [], []],
        y: [1, 2, 1, 2, 1, 2, 11, 12, 11, 12, 11, 12, 4, 5, 4, 5, 4, 5],
        periods: [
          100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117,
        ],
        available: [
          200, 201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212, 213, 214, 215, 216, 217,
        ],
        as_of: 217,
        min_segment: 4,
        max_breaks: 2,
        alpha: 0.05,
        replications: 49,
        seed: 8,
      },
      known_period: 106,
      confidence_breaks: 2,
    },
    {
      fit: { n_obs: 18, break_periods: [106, 112], sup_f: 17.84818481848183 },
      chow: { split: 6, statistic: 17.84818481848183 },
      cusum_squared: { statistic: 0.2983389923832247 },
      recursive_cusum: { statistic: 1.1304291672080886 },
      confidence_breaks: 2,
    },
    { confidence_breaks: 3 }
  ),
  structuralProjection: check(
    'structuralProjection',
    {
      data: [[1], [3], [2], [4], [3], [5], [2], [7], [1]],
      names: ['output'],
      lags: 1,
      max_horizon: 0,
      bandwidth: 0,
      level: 0.95,
    },
    { names: ['output'], forecasts: [[4.855072463768114]] },
    { lags: 0 }
  ),
  summarizeShocks: check(
    'summarizeShocks',
    {
      draws: [
        {
          responses: [
            [1, 2],
            [2, 1],
          ],
          log_density: [0, -1],
        },
        {
          responses: [
            [3, 4],
            [4, 3],
          ],
          log_density: [-2, -3],
        },
      ],
      level: 0.5,
    },
    { mean_lower: [2, 2], mean_upper: [3, 3], mode: [1, 2], hpd_lower: [1, 1], hpd_upper: [2, 2] },
    { level: 1.0 }
  ),
  svarma: check(
    'svarma',
    {
      y: [[1], [0], [-1], [0], [1], [0], [-1], [0]],
      ar: [],
      ma: [[[0.5]]],
      impact: [[1]],
      method: { kind: 'filter' },
      degrees_of_freedom: 6,
      root_tolerance: 1e-6,
      max_regimes: 2,
      trim: 1,
    },
    { n_obs: 6, regime_count: 2 },
    { max_regimes: 1 }
  ),
  svec: check(
    'svec',
    {
      system: {
        levels: [
          [1, 3],
          [3, 2],
          [2, 4],
          [2, 2],
          [5, 3],
          [7, 6],
          [6, 7],
          [8, 7],
          [6, 6],
          [5, 4],
          [7, 5],
          [9, 8],
        ],
        names: ['y', 'x'],
        lags: 2,
        case: 'constant',
        rank: { fixed: { rank: 1 } },
        normalization: ['y'],
        horizon: 2,
      },
      method: 'gonzalo_ng',
    },
    {
      permanent: 1,
      long_run: [
        [0.9300241688482257, 0],
        [0.6839047733916458, 0],
      ],
    },
    { method: { custom: { zeros: [], seed: 42 } } }
  ),
  transfer: check(
    'transfer',
    { numerator: [1.0], ar: [0.5], variance: 1.0, frequency: [0.0, 0.5] },
    { frequency: [0.0, 0.5], gain: [2.0, 0.6666666666666666], density: [4.0, 0.4444444444444444] },
    { frequency: [0.6] }
  ),
  unitRoot: check(
    'unitRoot',
    {
      y: [2, 1, 3, 2, 4, 5, 3, 4, 2, 5, 4, 7],
      method: 'phillips_perron',
      regression: 'constant',
      lags: 0,
      bandwidth: 2,
      simulations: 39,
      seed: 107,
      level: 0.05,
    },
    {
      n_obs: 11,
      first_period: 1,
      last_period: 11,
      lags: 0,
      bandwidth: 2,
      tests: [
        { name: 'z_tau', tail: 'left', statistic: -1.6822140550780356 },
        { name: 'z_rho', tail: 'left', statistic: -7.463144886868937 },
      ],
    },
    { bandwidth: 12 }
  ),
  varAnalysis: check(
    'varAnalysis',
    {
      x: [1, 1, 0, 0, 1],
      model: { names: ['y'], lags: 1, intercept: false, horizon: 2 },
      diagnostic_lags: 2,
      conditions: { restrictions: [{ weights: [1, 0], lower: 2, upper: 2 }] },
    },
    { residual_df: 3, corrected_covariance: [0.5] },
    { diagnostic_lags: 1 }
  ),
  varianceShifts: check(
    'varianceShifts',
    {
      names: ['x', 'y'],
      innovations: [-1, -2, -1, 2, 1, -2, 1, 2, -2, -1, -2, 1, 2, -1, 2, 1],
      method: { external: { regimes: [0, 0, 0, 0, 1, 1, 1, 1] } },
      tolerance: 1e-6,
    },
    {
      n_obs: 8,
      identified: true,
      profiles: [
        [0.4, 1.6],
        [1.6, 0.4],
      ],
    },
    { tolerance: 0 }
  ),
  varianceTests: check(
    'varianceTests',
    {
      y: [1, 3, 2, 5, 4, 8, 2, 6, 7, 4, 9],
      first: 20,
      horizons: [2, 3],
      replications: 39,
      seed: 901,
      wild: 'normal',
    },
    { n_obs: 11, chow_denning: 2.219403205490038, robust_chow_denning: 2.196201300311212 },
    { horizons: [2, 2] }
  ),
  vecmSystem: check(
    'vecmSystem',
    {
      levels: [
        [1, 3],
        [3, 2],
        [2, 4],
        [2, 2],
        [5, 3],
        [7, 6],
        [6, 7],
        [8, 7],
        [6, 6],
        [5, 4],
        [7, 5],
        [9, 8],
      ],
      names: ['y', 'x'],
      lags: 2,
      case: 'constant',
      rank: { fixed: { rank: 1 } },
      normalization: ['y'],
      horizon: 2,
    },
    { rank: 1, n_obs: 10, eigenvalues: [0.5495771546514379, 0.0684363498443089] },
    { lags: 0 }
  ),
  adoption: check(
    'adoption',
    {
      panel: { entities: [1, 1, 2, 2, 3, 3, 4, 4], periods: [1, 2, 1, 2, 1, 2, 1, 2], level: 0.95 },
      outcomes: [1, 5, 1, 5, 1, 2, 1, 2],
      treated: [false, true, false, true, false, false, false, false],
      method: 'group_time',
      horizons: [0],
    },
    { pooled: 3, supported: [0] },
    { horizons: [-1] }
  ),
  andersonRubinSet: check(
    'andersonRubinSet',
    {
      y: [-4, -2, 0, 2, 4, 6, 8, 10],
      controls: [],
      treatment: [-3, -3, -1, -1, 1, 1, 3, 3],
      instruments: [-1, -1, -1, -1, 1, 1, 1, 1],
      model: {
        controls: [],
        treatment: 'd',
        instruments: ['z'],
        intercept: true,
        level: 0.95,
        covariance: 'classical',
        panel: null,
      },
      grid: [0, 2, 4],
    },
    {
      accepted: [false, true, false],
      components: [{ lower: 2, upper: 2, lower_truncated: false, upper_truncated: false }],
    },
    { grid: [1, 1] }
  ),
  attention: check(
    'attention',
    {
      choices: ['a', 'b'],
      prior: [0.5, 0.5],
      values: [
        [1.0986122886681098, 0],
        [0, 1.0986122886681098],
      ],
      price: 1,
      capacity: null,
      omit: null,
    },
    { policy: { unconditional: [0.5, 0.5], active: ['a', 'b'] } },
    { price: -1 }
  ),
  attentionLogit: check(
    'attentionLogit',
    {
      names: ['match'],
      initial: [1.0],
      price: 1,
      environments: [
        {
          choices: ['a', 'b'],
          prior: [0.5, 0.5],
          x: [
            [[1], [0]],
            [[0], [1]],
          ],
          counts: [
            [3, 1],
            [1, 3],
          ],
        },
        {
          choices: ['b', 'a'],
          prior: [0.5, 0.5],
          x: [
            [[0], [1]],
            [[1], [0]],
          ],
          counts: [
            [1, 3],
            [3, 1],
          ],
        },
      ],
    },
    { coefficients: [1.0986122886681098] },
    { price: 0 }
  ),
  autocovariances: check(
    'autocovariances',
    { values: [1.0, 2.0, 3.0], max_lag: 1, standardized: true },
    { values: [1.0, 0.0], mean: 2.0 },
    { max_lag: 3 }
  ),
  bacon: check(
    'bacon',
    {
      panel: { entities: [1, 1, 2, 2, 3, 3, 4, 4], periods: [1, 2, 1, 2, 1, 2, 1, 2], level: 0.95 },
      outcomes: [1, 5, 1, 5, 1, 2, 1, 2],
      treated: [false, true, false, true, false, false, false, false],
    },
    { effect: 3, negative_weight: 0 },
    { treated: [true, true, false, true, false, false, false, false] }
  ),
  binscatter: check(
    'binscatter',
    { x: [0, 1, 2, 3], y: [1, 3, 5, 7], bins: 2 },
    { x: [0.5, 2.5], y: [2, 6], counts: [2, 2] },
    { bins: 0 }
  ),
  censored: check(
    'censored',
    {
      y: [-2, -1, 0, 1, 2],
      x: [[], [], [], [], []],
      names: [],
      lower: -2,
      upper: 2,
      model: 'normal',
    },
    { left_censored: 1, right_censored: 1, coefficients: [0.0] },
    { lower: 2 }
  ),
  choice: check(
    'choice',
    {
      model: 'binary_logit',
      names: [],
      categories: ['no', 'yes'],
      x: [[], [], [], []],
      y: [0, 1, 1, 1],
    },
    {
      coefficients: [1.0986122886681098],
      confusion: [
        [0, 1],
        [0, 3],
      ],
    },
    { y: [0, 0, 0, 0] }
  ),
  compareGroups: check(
    'compareGroups',
    {
      method: 'welch_t',
      groups: [
        [1, 2, 4, 5, 8],
        [2, 4, 6, 9, 13],
      ],
    },
    {
      group_sizes: [5, 5],
      estimate: -2.8,
      statistic: -1.22318567932545,
      p_value: 0.262158101985294,
    },
    { groups: [[1, 2, 4, 5, 8]] }
  ),
  countRegression: check(
    'countRegression',
    {
      y: [0, 1, 2, 5],
      x: [[], [], [], []],
      names: [],
      model: 'poisson',
      offset: null,
      exposure: [2, 2, 2, 2],
    },
    { coefficients: [0.0], fitted: [2, 2, 2, 2] },
    { y: [1.5, 1, 2, 5] }
  ),
  customCovariance: check(
    'customCovariance',
    {
      names: [],
      intercept: true,
      x: [[], []],
      y: [0, 2],
      groups: [['9007199254740993', '9007199254740994']],
    },
    {
      coefficients: [1.0],
      estimate: { names: ['intercept'], matrix: [[0.5]] },
      context: {
        residual_df: 1,
        scores: [[-0.5], [0.5]],
        groups: [['9007199254740993', '9007199254740994']],
      },
    },
    { weights: [0, 1] }
  ),
  density: check(
    'density',
    { x: [0, 0], grid: [0], kernel: 'gaussian', bandwidth: { fixed: 1 } },
    { n_obs: 2, density: [0.3989422804014327] },
    { bandwidth: { fixed: 0 } }
  ),
  densityJump: check(
    'densityJump',
    {
      score: [-5, -4, -3, -2, -1, 0, 1, 2, 3, 4],
      cutoff: 0,
      degree: 1,
      kernel: 'uniform',
      bandwidth: 5,
    },
    { left: 0.1, right: 0.1, jump: 0 },
    { bandwidth: 0 }
  ),
  discontinuity: check(
    'discontinuity',
    {
      score: [-5, -4, -3, -2, -1, 0, 1, 2, 3, 4],
      y: [-9, -7, -5, -3, -1, 6, 8, 10, 12, 14],
      cutoff: 0,
      degree: 2,
      kernel: 'uniform',
      level: 0.95,
      bandwidth: 5,
      bias_bandwidth: 5,
    },
    { degree: 2, fit: { estimate: 5, bias_corrected: 5 } },
    { degree: 0 }
  ),
  goodnessOfFit: check(
    'goodnessOfFit',
    {
      sample: [0.1, 0.5, 1, 2, 3],
      test: 'kolmogorov_smirnov',
      distribution: 'exponential',
      parameters: [1],
      simulations: 19,
      seed: 5,
    },
    { n_obs: 5, statistic: 0.2646647167633873, fitted: false },
    { parameters: [-1] }
  ),
  heckman: check(
    'heckman',
    {
      y: [1, 2, 3, null, 1, 2, 3, null, null, null],
      x: [[], [], [], [], [], [], [], [], [], []],
      names: [],
      selection: [[0], [0], [0], [0], [1], [1], [1], [1], [1], [1]],
      selection_names: ['z'],
      method: 'two_step',
    },
    { selected: 6, coefficients: [2.0] },
    { y: [1, 2, 3, 4, 1, 2, 3, 4, 5, 6] }
  ),
  kClass: check(
    'kClass',
    {
      y: [-4, -2, 0, 2, 4, 6, 8, 10],
      controls: [],
      treatments: [-3, -3, -1, -1, 1, 1, 3, 3],
      instruments: [-1, -1, -1, -1, 1, 1, 1, 1],
      control_names: [],
      treatment_names: ['d'],
      instrument_names: ['z'],
      intercept: true,
      method: { fixed: { kappa: 1 } },
      covariance: 'classical',
      clusters: null,
    },
    { coefficients: [3, 2], kappa: 1, first_stage_rank: 1, cragg_donald: 24 },
    { method: { fuller: { alpha: 0 } } }
  ),
  localSmooth: check(
    'localSmooth',
    {
      x: [0, 1, 2, 3],
      y: [1, 3, 5, 7],
      grid: [0, 3],
      method: { polynomial: { degree: 1, kernel: 'uniform', bandwidths: [3] } },
    },
    { fitted: [1, 7], support: [4, 4] },
    { grid: [] }
  ),
  modelSearch: check(
    'modelSearch',
    {
      x: [
        [-1, -1],
        [-1, 1],
        [1, -1],
        [1, 1],
        [-1, -1],
        [-1, 1],
        [1, -1],
        [1, 1],
      ],
      y: [6.5, 7.5, 10.5, 11.5, 8.5, 9.5, 12.5, 13.5],
      linear: { names: ['x', 'z'], intercept: true, covariance: 'classical', level: 0.95 },
      method: 'best_subset',
      forced: ['x'],
    },
    { fit: { names: ['intercept', 'x'], coefficients: [10, 2], rss: 10 }, vif: [1], forced: ['x'] },
    { forced: ['absent'] }
  ),
  nonlinearGmm: check(
    'nonlinearGmm',
    {
      parameters: ['location'],
      moments: ['mean'],
      initial: [2.0],
      observed: [[1.0], [2.0], [6.0]],
      weighting: 'identity',
    },
    { coefficients: [3.0], nobs: 3, test: null },
    { initial: [] }
  ),
  normality: check(
    'normality',
    { rows: [[-5], [-4], [-3], [-2], [-1], [0], [1], [2], [3], [4], [5]] },
    { n_obs: 11, joint: { statistic: 0.6821833333333333 } },
    { rows: [[1]] }
  ),
  panelArdl: check(
    'panelArdl',
    {
      names: ['x'],
      rows: [
        { entity: 1, period: 1, y: 1, x: [1] },
        { entity: 1, period: 2, y: 2, x: [4] },
        { entity: 1, period: 3, y: 5, x: [2] },
        { entity: 1, period: 4, y: 2, x: [3] },
        { entity: 1, period: 5, y: 3, x: [7] },
        { entity: 1, period: 6, y: 6, x: [6] },
        { entity: 1, period: 7, y: 7, x: [5] },
        { entity: 1, period: 8, y: 7, x: [10] },
        { entity: 1, period: 9, y: 11, x: [9] },
        { entity: 1, period: 10, y: 10, x: [8] },
        { entity: 2, period: 1, y: 2, x: [1] },
        { entity: 2, period: 2, y: 6, x: [4] },
        { entity: 2, period: 3, y: 5, x: [2] },
        { entity: 2, period: 4, y: 4, x: [3] },
        { entity: 2, period: 5, y: 8, x: [7] },
        { entity: 2, period: 6, y: 12, x: [6] },
        { entity: 2, period: 7, y: 11, x: [5] },
        { entity: 2, period: 8, y: 14, x: [10] },
        { entity: 2, period: 9, y: 18, x: [9] },
        { entity: 2, period: 10, y: 17, x: [8] },
        { entity: 3, period: 1, y: 2, x: [1] },
        { entity: 3, period: 2, y: 1, x: [4] },
        { entity: 3, period: 3, y: 0, x: [2] },
        { entity: 3, period: 4, y: 2, x: [3] },
        { entity: 3, period: 5, y: 4, x: [7] },
        { entity: 3, period: 6, y: 4, x: [6] },
        { entity: 3, period: 7, y: 6, x: [5] },
        { entity: 3, period: 8, y: 7, x: [10] },
        { entity: 3, period: 9, y: 6, x: [9] },
        { entity: 3, period: 10, y: 4, x: [8] },
      ],
      method: 'mg',
      trend: 'constant',
      order: { p: 1, q: 1 },
    },
    { long_run: [1.2798997775502625], converged: true },
    { order: { p: 0, q: 1 } }
  ),
  panelChoice: check(
    'panelChoice',
    {
      names: ['x'],
      x: [[0], [1], [0], [1], [0], [1], [0], [1], [0], [1]],
      y: [0, 1, 0, 1, 0, 1, 1, 0, 0, 0],
      entities: [1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
      periods: [0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
      model: 'conditional',
      link: 'logit',
      quadrature: null,
    },
    { dropped_entities: [5], names: ['x'] },
    { link: 'probit' }
  ),
  panelErrors: check(
    'panelErrors',
    {
      x: [1, 3, 4, 2, 3, 7, 4, 7, 8],
      y: [1, 4, 3, 3, 6, 7, 8, 12, 14],
      names: ['x'],
      panel: {
        entities: [1, 1, 1, 2, 2, 2, 3, 3, 3],
        periods: [1, 2, 4, 1, 2, 4, 1, 2, 4],
        time_effects: false,
      },
      intercept: true,
      within: false,
      ar: 'none',
      covariance: { driscoll_kraay: { bandwidth: 1, kernel: 'bartlett' } },
    },
    { coefficients: [-0.2962962962962963, 1.5555555555555556], lag_counts: [3, 1] },
    { within: true }
  ),
  panelIv: check(
    'panelIv',
    {
      x: [1, 3, 4, 2, 3, 7, 4, 7, 8],
      y: [1, 4, 3, 3, 6, 7, 8, 12, 14],
      z: [1, 2, 3, 1, 3, 7, 2, 5, 9],
      names: ['x'],
      instruments: ['z'],
      endogenous: ['x'],
      invariant: [],
      panel: {
        entities: [1, 1, 1, 2, 2, 2, 3, 3, 3],
        periods: [1, 2, 4, 1, 2, 4, 1, 2, 4],
        time_effects: false,
      },
      intercept: false,
      method: 'first_difference',
      variance_ratio: null,
    },
    { coefficients: [1.6153846153846154], rows: [1, 4, 7], pair_counts: [1, 1, 1] },
    { invariant: ['x'] }
  ),
  panelTest: check(
    'panelTest',
    {
      data: {
        names: ['x'],
        x: [[1], [2], [3], [1], [2], [3], [1], [2], [3]],
        y: [1, 3, 4, 2, 5, 6, 0, 1, 4],
        entities: [
          -2147483648, -2147483648, -2147483648, 2, 2, 2, 2147483647, 2147483647, 2147483647,
        ],
        periods: [1, 2, 4, 1, 2, 4, 1, 2, 4],
      },
      method: 'fixed_f',
    },
    { statistic: 14.84848484848484, df: 2, denominator_df: 5 },
    { method: 'wooldridge_ar' }
  ),
  penaltyPath: check(
    'penaltyPath',
    {
      data: {
        splits: {
          rows: [
            { entity: 'a', period: 0, through: 0, available: 0 },
            { entity: 'b', period: 0, through: 0, available: 0 },
            { entity: 'c', period: 0, through: 0, available: 0 },
            { entity: 'd', period: 0, through: 0, available: 0 },
            { entity: 'e', period: 0, through: 0, available: 0 },
            { entity: 'f', period: 0, through: 0, available: 0 },
            { entity: 'g', period: 0, through: 0, available: 0 },
            { entity: 'h', period: 0, through: 0, available: 0 },
          ],
          origins: [],
          as_of: 0,
        },
        names: ['x', 'z'],
        x: [
          [-1, -1],
          [-1, 1],
          [1, -1],
          [1, 1],
          [-1, -1],
          [-1, 1],
          [1, -1],
          [1, 1],
        ],
        y: [6.5, 7.5, 10.5, 11.5, 8.5, 9.5, 12.5, 13.5],
        alpha: 1,
        lambdas: [1, 0.25],
      },
      adaptive: { lambda: 1, gamma: 1, floor: 0.01 },
      fold_ids: [2, 2, 2, 2, 7, 7, 7, 7],
      post_ols: true,
    },
    {
      fit: { selected: 1, model: { coefficients: [1.75, 0], intercept: 10 } },
      fold_labels: [2, 7],
      adaptive_weights: [1, 4],
      post_ols: { coefficients: [10, 2] },
    },
    { fold_ids: [1] }
  ),
  quantileInference: check(
    'quantileInference',
    {
      x: [],
      y: [0, 1, 3, 5, 100],
      names: [],
      intercept: true,
      quantiles: [0.5],
      solver: { kind: 'interior_point' },
      inference: { kind: 'powell', bandwidth: 2.0 },
    },
    { coefficients: [[3.0]], objectives: [52.0] },
    { quantiles: [0.0] }
  ),
  regressionDiagnostic: check(
    'regressionDiagnostic',
    { test: 'durbin_watson', y: [1, -1, 1, -1] },
    { n_obs: 4, statistic: 3.0 },
    { y: [] }
  ),
  resistant: check(
    'resistant',
    {
      x: [],
      y: [-4, -3, -2, -1, 1, 2, 3, 4],
      names: [],
      intercept: true,
      method: { kind: 'bisquare' },
      tolerance: 1e-8,
      max_iterations: 100,
    },
    { coefficients: [0.0], n_obs: 8 },
    { tolerance: 0 }
  ),
  sandwich: check(
    'sandwich',
    {
      regression: {
        x: [[1], [2], [3], [4], [5], [6], [7], [8]],
        y: [1, 4, 3, 8, 9, 8, 10, 13],
        names: ['x'],
        intercept: true,
      },
      conley: {
        coordinates: [
          [1, 0],
          [2, 0],
          [3, 0],
          [4, 0],
          [5, 0],
          [6, 0],
          [7, 0],
          [8, 0],
        ],
        metric: 'euclidean',
        bartlett: true,
        cutoff: 2,
      },
    },
    {
      covariance: [
        [0.1829521987366378, -0.02639660775024301],
        [-0.02639660775024301, 0.008605897716229364],
      ],
      clipped: 0,
    },
    { adjust: true }
  ),
  smm: check(
    'smm',
    {
      model: {
        parameters: ['location'],
        moments: ['mean'],
        initial: [2.0],
        observed: [[1.0], [2.0], [6.0]],
        weighting: 'identity',
      },
      simulation_length: 3,
      burn_in: 0,
      innovations: [0.0, 0.0, 0.0],
    },
    { coefficients: [3.0], simulation_multiplier: 2.0 },
    { simulation_length: 0 }
  ),
  spline: check(
    'spline',
    {
      x: [0, 1, 2, 3, 4, 5],
      y: [1, 3, 5, 7, 9, 11],
      grid: [0, 2.5, 5],
      degree: 2,
      knots: [2.5],
      penalty: 'none',
    },
    { fitted: [1, 6, 11] },
    { knots: [0] }
  ),
  staticPanel: check(
    'staticPanel',
    {
      data: {
        names: ['x'],
        x: [[1], [2], [3], [1], [2], [3], [1], [2], [3]],
        y: [1, 3, 4, 2, 5, 6, 0, 1, 4],
        entities: [
          -2147483648, -2147483648, -2147483648, 2, 2, 2, 2147483647, 2147483647, 2147483647,
        ],
        periods: [1, 2, 4, 1, 2, 4, 1, 2, 4],
      },
      method: 'first_difference',
      level: 0.95,
    },
    {
      fit: { coefficients: [2.0], n_obs: 3 },
      source_rows: [
        [0, 1],
        [3, 4],
        [6, 7],
      ],
    },
    { level: 0 }
  ),
  systemGmm: check(
    'systemGmm',
    {
      panel: {
        entities: [
          1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6,
          7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 10, 10, 10, 10, 10, 11, 11, 11, 11, 11, 12,
          12, 12, 12, 12,
        ],
        periods: [
          1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5,
          1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5, 1, 2, 3, 4, 5,
        ],
        y: [
          2, 3, 7, 5, 8, 4, 7, 9, 6, 1, 9, 4, 1, 8, 5, 3, 3, 0, 1, 4, 1, 5, 2, 3, 2, 7, 1, 4, 9, 8,
          2, 5, 2, 3, 8, 1, 9, 7, 8, 2, 5, 7, 3, 8, 0, 3, 4, 2, 6, 8, 0, 2, 3, 5, 1, 9, 3, 5, 0, 7,
        ],
        names: [],
        x: [],
        min_lag: 2,
        max_lag: 4,
        two_step: true,
      },
      system: true,
      collapse: false,
      components: null,
      windmeijer: true,
    },
    { estimate: { df: 8, coefficients: [0.2765367918608591], hansen_j: 5.753748678287686 } },
    { components: 0 }
  ),
  systems: check(
    'systems',
    {
      rows: ['a', 'b', 'c', 'd'],
      equations: [
        { name: 'demand', names: ['mean'], x: [[1], [1], [1], [1]], y: [1, 2, 3, 4] },
        { name: 'supply', names: ['mean'], x: [[1], [1], [1], [1]], y: [2, 4, 1, 3] },
      ],
    },
    { coefficients: [2.5, 2.5], iterations: 1 },
    { rows: ['a', 'b', 'b', 'd'] }
  ),
};
