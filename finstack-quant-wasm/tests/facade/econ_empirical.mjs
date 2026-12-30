// Independent numerical controls and input data are documented by family in
// finstack-quant/econ/tests/golden. The same calls run in Node and the browser.
export const empiricalCallbacks = {
  nonlinearGmm: (p) => [p, p, p],
  smm: ({ parameters: p }) => [p, p, p],
  customCovariance: (context) => ({ names: context.names, matrix: [[0.5]] }),
};

function verify(actual, expected, path) {
  if (Array.isArray(expected)) {
    if (!Array.isArray(actual) || actual.length !== expected.length)
      throw new Error(`${path} shape mismatch`);
    expected.forEach((value, i) => verify(actual[i], value, `${path}[${i}]`));
  } else if (expected !== null && typeof expected === 'object') {
    for (const [key, value] of Object.entries(expected))
      verify(actual[key], value, `${path}.${key}`);
  } else if (typeof expected === 'number') {
    if (
      !Number.isFinite(actual) ||
      Math.abs(actual - expected) > 1e-8 + 1e-8 * Math.abs(expected)
    ) {
      throw new Error(`${path} expected ${expected}, got ${actual}`);
    }
  } else if (actual !== expected) throw new Error(`${path} expected ${expected}, got ${actual}`);
}

function check(name, spec, expected, invalid) {
  return (econ) => {
    const args = Object.hasOwn(empiricalCallbacks, name) ? [empiricalCallbacks[name]] : [];
    verify(econ[name](spec, ...args), expected, name);
    try {
      econ[name]({ ...spec, ...invalid }, ...args);
    } catch (error) {
      if (error.kind !== 'validation') throw error;
      return;
    }
    throw new Error(`${name} accepted invalid input`);
  };
}

export const empiricalCases = {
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
