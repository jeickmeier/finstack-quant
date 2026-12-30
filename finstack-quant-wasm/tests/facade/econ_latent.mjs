// Same independent controls as the installed Python suite.
export function latentCases(check) {
  return {
    arfima: check(
      'arfima',
      {
        y: [1, 0, 0, 0, 0, 0],
        periods: null,
        p: 0,
        q: 0,
        d: 0.25,
        mean: false,
        method: 'conditional',
        truncation: 5,
        horizon: 2,
        fixed: { ar: [], ma: [], mean: 0, variance: 1 },
      },
      { n_obs: 6, innovations: [1, -0.25, -0.09375, -0.0546875, -0.03759765625, -0.0281982421875] },
      { d: 0.5 }
    ),
    bayesianVar: check(
      'bayesianVar',
      {
        model: { names: ['y'], lags: 1, intercept: false, horizon: 2 },
        x: [1, 1, 0, 0, 1],
        prior: 'diffuse',
        sampler: 'direct',
        seed: 314,
        draws: 8,
        identification: 'cholesky',
      },
      { nobs: 4, accepted: 8 },
      { draws: 0 }
    ),
    bekk: check(
      'bekk',
      {
        names: ['x', 'y'],
        periods: [10, 11],
        innovations: [
          [2, -1],
          [-1, 2],
        ],
        model: 'scalar',
        parameters: {
          factor: [
            [0.5, 0],
            [0, 1],
          ],
          shock: [0.5],
          lag: [0.5],
        },
        initial: [
          [1, 0],
          [0, 2],
        ],
        horizon: 2,
      },
      {
        periods: [10, 11],
        persistence: 0.5,
        covariance: [
          [
            [1, 0],
            [0, 2],
          ],
          [
            [1.5, -0.5],
            [-0.5, 1.75],
          ],
        ],
      },
      { horizon: 0 }
    ),
    components: check(
      'components',
      {
        model: {
          kind: 'level',
          data: {
            y: [0.1, 1.4, -0.2, 2.8, 1.9, 3.2, 4.3, 2.6, 4.1, 4.4, 6.3, 4.2, 5.9, 6.7],
            initial_mean: [0],
            initial_covariance: [1],
            process_variance: [0.5],
            measurement_variance: 1,
            horizon: 2,
          },
        },
      },
      {
        state_names: ['level'],
        parameter_names: ['measurement_variance', 'level_variance'],
        log_likelihood: -24.2305049779559,
        likelihood_terms: 14,
      },
      {
        parameters: [
          {
            name: 'invalid',
            start: -1,
            lower: 0,
            targets: [{ matrix: 'measurement_covariance', index: 0 }],
          },
        ],
      }
    ),
    conditionalVariance: check(
      'conditionalVariance',
      {
        y: [3],
        mean: 0,
        initial_variance: 2,
        omega: 0.2,
        model: { kind: 'garch', alpha: [0.1], beta: [0.7] },
        distribution: { kind: 'normal' },
        horizon: 2,
        news: [0, 3, -3],
      },
      { variance: [2.0], forecasts: [2.5, 2.2], news_impact: [1.6, 2.5, 2.5] },
      { initial_variance: 0 }
    ),
    factorSystem: check(
      'factorSystem',
      {
        model: {
          series: [
            { name: 'a', aggregation: 'monthly' },
            { name: 'b', aggregation: 'monthly' },
          ],
          releases: [
            { id: 'a0', name: 'a', month: 0, available: 0, value: -1.0 },
            { id: 'a1', name: 'a', month: 1, available: 1, value: 2.0 },
            { id: 'a2', name: 'a', month: 2, available: 2, value: 0.0 },
            { id: 'a3', name: 'a', month: 3, available: 3, value: 1.0 },
            { id: 'a4', name: 'a', month: 4, available: 4, value: 2.0 },
            { id: 'a5', name: 'a', month: 5, available: 5, value: -1.0 },
            { id: 'b0', name: 'b', month: 0, available: 0, value: 1.0 },
            { id: 'b1', name: 'b', month: 1, available: 1, value: 3.0 },
            { id: 'b2', name: 'b', month: 2, available: 2, value: 2.0 },
            { id: 'b3', name: 'b', month: 3, available: 3, value: 4.0 },
            { id: 'b4', name: 'b', month: 4, available: 4, value: 2.0 },
            { id: 'b5', name: 'b', month: 5, available: 5, value: 0.0 },
          ],
          first_month: 0,
          last_month: 6,
          cutoff: 5,
          factors: 1,
          max_iterations: 150,
          tolerance: 0.0001,
        },
        method: 'two_step',
        allowed: [[true], [true]],
        autoregressive: [false, false],
        horizon: 2,
        level: 0.9,
      },
      { means: [0.5, 2.0], iterations: 0 },
      { allowed: [[false], [true]] }
    ),
    factorVar: check(
      'factorVar',
      {
        panel: {
          names: ['x', 'y', 'w'],
          values: [
            [1, 5, 0],
            [-1, 0, -5],
            [2, 5, 5],
            [2, 3, 7],
            [-2, -3, -7],
            [3, 8, 7],
            [-1, -2, -3],
            [1, 5, 0],
            [-3, -8, -7],
            [2, 5, 5],
            [0, 0, 0],
            [2, 4, 6],
          ],
          rank: 1,
        },
        observed_names: ['z'],
        observed: [[3], [2], [1], [-1], [1], [2], [0], [3], [-2], [1], [0], [0]],
        lags: 1,
        horizon: 1,
        method: 'two_step',
      },
      { n_obs: 11, panel_names: ['x', 'y', 'w'], crossings: 0 },
      { horizon: 0 }
    ),
    garchMidas: check(
      'garchMidas',
      {
        periods: [2, 3, 4],
        returns: [0.01, 0, -0.02],
        driver: {
          macro: {
            releases: [
              { period: 0, available: 0, value: -1 },
              { period: 1, available: 1, value: 1 },
              { period: 2, available: 3, value: -1 },
            ],
          },
        },
        lags: 2,
        initial_short: 1.5,
        forecast_period: 5,
        parameters: { intercept: -9.210340371976182, loading: 1, shape: 1, alpha: 0.2, beta: 0.5 },
      },
      {
        periods: [2, 3, 4],
        weights: [0.5, 0.5],
        short: [1.5, 1.25, 0.925],
        publication_days: [
          [1, 0],
          [1, 0],
          [3, 1],
        ],
      },
      { initial_short: 0 }
    ),
    generalizedFactors: check(
      'generalizedFactors',
      {
        names: ['a', 'b'],
        values: [
          [-1, -2],
          [0, 0],
          [1, 2],
          [0, 0],
          [-1, -2],
          [0, 0],
          [1, 2],
        ],
        periods: null,
        rank: 1,
        bandwidth: 1,
        standardize: false,
        integrated: false,
        local_window: null,
        band: null,
        static_rank: null,
        rank_test: null,
        horizon: 1,
        history: null,
      },
      { n_obs: 7, common_share: 1.0 },
      { rank: 0 }
    ),
    groupedNews: check(
      'groupedNews',
      {
        vintages: {
          nowcast: {
            model: {
              cutoff: 520,
              factors: 1,
              first_month: 0,
              last_month: 17,
              max_iterations: 200,
              releases: [
                { available: 0, id: 'orders-0', month: 0, name: 'orders', value: 0.0 },
                { available: 0, id: 'survey-0', month: 0, name: 'survey', value: 0.0 },
                { available: 30, id: 'orders-1', month: 1, name: 'orders', value: 2.0 },
                { available: 30, id: 'survey-1', month: 1, name: 'survey', value: 1.0 },
                { available: 60, id: 'orders-2', month: 2, name: 'orders', value: 5.0 },
                { available: 60, id: 'survey-2', month: 2, name: 'survey', value: 4.0 },
                { available: 60, id: 'output-2', month: 2, name: 'output', value: 15.0 },
                { available: 90, id: 'orders-3', month: 3, name: 'orders', value: 2.0 },
                { available: 90, id: 'survey-3', month: 3, name: 'survey', value: 1.0 },
                { available: 120, id: 'orders-4', month: 4, name: 'orders', value: 2.0 },
                { available: 120, id: 'survey-4', month: 4, name: 'survey', value: 2.0 },
                { available: 150, id: 'orders-5', month: 5, name: 'orders', value: 1.0 },
                { available: 150, id: 'survey-5', month: 5, name: 'survey', value: -3.0 },
                { available: 150, id: 'output-5', month: 5, name: 'output', value: 9.0 },
                { available: 180, id: 'orders-6', month: 6, name: 'orders', value: -2.0 },
                { available: 180, id: 'survey-6', month: 6, name: 'survey', value: -6.0 },
                { available: 210, id: 'orders-7', month: 7, name: 'orders', value: 0.0 },
                { available: 210, id: 'survey-7', month: 7, name: 'survey', value: -5.0 },
                { available: 240, id: 'orders-8', month: 8, name: 'orders', value: 2.0 },
                { available: 240, id: 'survey-8', month: 8, name: 'survey', value: 0.0 },
                { available: 240, id: 'output-8', month: 8, name: 'output', value: 13.0 },
                { available: 270, id: 'orders-9', month: 9, name: 'orders', value: 1.0 },
                { available: 270, id: 'survey-9', month: 9, name: 'survey', value: 1.0 },
                { available: 300, id: 'orders-10', month: 10, name: 'orders', value: 4.0 },
                { available: 300, id: 'survey-10', month: 10, name: 'survey', value: 4.0 },
                { available: 330, id: 'orders-11', month: 11, name: 'orders', value: 4.0 },
                { available: 330, id: 'survey-11', month: 11, name: 'survey', value: 1.0 },
                { available: 330, id: 'output-11', month: 11, name: 'output', value: 13.0 },
                { available: 360, id: 'orders-12', month: 12, name: 'orders', value: 1.0 },
                { available: 360, id: 'survey-12', month: 12, name: 'survey', value: 2.0 },
                { available: 390, id: 'orders-13', month: 13, name: 'orders', value: 0.0 },
                { available: 390, id: 'survey-13', month: 13, name: 'survey', value: -3.0 },
                { available: 420, id: 'orders-14', month: 14, name: 'orders', value: 0.0 },
                { available: 420, id: 'survey-14', month: 14, name: 'survey', value: -6.0 },
                { available: 420, id: 'output-14', month: 14, name: 'output', value: 12.0 },
                { available: 450, id: 'orders-15', month: 15, name: 'orders', value: -1.0 },
                { available: 450, id: 'survey-15', month: 15, name: 'survey', value: -5.0 },
                { available: 480, id: 'orders-16', month: 16, name: 'orders', value: 1.0 },
                { available: 480, id: 'survey-16', month: 16, name: 'survey', value: 0.0 },
                { available: 510, id: 'orders-17', month: 17, name: 'orders', value: 3.0 },
                { available: 510, id: 'survey-17', month: 17, name: 'survey', value: 1.0 },
                { available: 505, id: 'revised-orders', month: 12, name: 'orders', value: 1.5 },
              ],
              series: [
                { aggregation: 'monthly', name: 'orders' },
                { aggregation: 'monthly', name: 'survey' },
                { aggregation: 'average', name: 'output' },
              ],
              tolerance: 0.0001,
            },
            month: 17,
            target: 'output',
          },
          previous_cutoff: 500,
        },
        groups: ['signals', 'signals', 'activity'],
      },
      {
        update: {
          prior: 12.182972401499283,
          current: 12.269156045961045,
          refit: -0.02148483355094299,
        },
        groups: [
          {
            name: 'signals',
            ids: ['revised-orders', 'orders-17', 'survey-17'],
            revision: 1.003389673570609e-6,
            news: 0.1076674746230317,
          },
          { name: 'activity', ids: [], news: 0.0, revision: 0.0 },
        ],
        residual: 0.0,
      },
      { groups: [] }
    ),
    linearStates: check(
      'linearStates',
      {
        system: {
          initial_mean: [0],
          initial_covariance: [1],
          transition: [1],
          state_offset: [0],
          process_covariance: [0.25],
          observation: [1],
          observation_offset: [0],
          measurement_covariance: [3],
          horizon: 1,
        },
        y: [4, 0],
        observed: [true, false],
        initialization: 'explicit',
        cross: null,
        observation_path: null,
        regularization: 0,
      },
      {
        states: {
          filtered_mean: [1, 1],
          filtered_covariance: [0.75, 1],
          forecast_covariance: [4.25],
        },
        likelihood_terms: 1,
      },
      { regularization: -1 }
    ),
    markovSwitching: check(
      'markovSwitching',
      {
        y: [0],
        names: [],
        x: [],
        regimes: 2,
        lags: 0,
        switching_variance: false,
        switching_ar: false,
        parameters: {
          coefficients: [[0], [1]],
          ar: [],
          variances: [0.45511961331341866],
          transition: [
            [0.9, 0.1],
            [0.2, 0.8],
          ],
        },
        initial: [0.5, 0.5],
      },
      {
        periods: [0],
        filtered: [[0.75, 0.25]],
        next: [0.725, 0.275],
        log_likelihood: -0.9308061372245149,
      },
      { initial: [0, 0] }
    ),
    memoryTest: check(
      'memoryTest',
      {
        y: [2, -1, 4, 3, 1, -2, 3, 1, 0, 2, -3, -1],
        periods: null,
        method: 'gph',
        bandwidth: 5,
        trim: 1,
        null: 0.0,
      },
      { d: -0.18874734595199774, std_error: 1.2788788584013735, retained: 4 },
      { trim: 5 }
    ),
    mixedVar: check(
      'mixedVar',
      {
        series: [
          { name: 'x', aggregation: 'monthly' },
          { name: 'y', aggregation: 'sum' },
        ],
        releases: [
          { id: 'x1', name: 'x', month: 1, available: 12, value: 0 },
          { id: 'q0', name: 'y', month: 2, available: 21, value: 18 },
        ],
        first_month: 0,
        last_month: 2,
        cutoff: 22,
        initial: [3, 4],
        lags: 1,
        intercept: false,
        horizon: 1,
        parameters: { fixed: { coefficients: [0, 0, 0, 0], covariance: [1, 0.5, 0.5, 1] } },
        draws: 4,
        seed: 17,
        target: { name: 'x', month: 2 },
      },
      {
        nowcast: { value: 4, variance: 0.8571428571428571 },
        monthly: [3, 4, 0, 6, 4, 8, 0, 0],
        mapped: [3, null, 0, null, 4, 18, 0, null],
      },
      { draws: 0 }
    ),
    quantileFactors: check(
      'quantileFactors',
      {
        panel: {
          names: ['x', 'y', 'z'],
          values: [
            [-3, -6, -9],
            [-2, -4, -6],
            [-1, -2, -3],
            [1, 2, 3],
            [2, 4, 6],
            [3, 6, 9],
          ],
          rank: 1,
        },
        quantiles: [0.5],
        solver: { smooth: { kernel: 'gaussian' } },
        iterations: 10,
        tolerance: 1e-6,
        bandwidth: 0.5,
        hac_lags: 0,
      },
      { n_obs: 6, losses: [0.0], crossings: 0 },
      { bandwidth: 0 }
    ),
    riccati: check(
      'riccati',
      {
        system: {
          initial_mean: [0],
          initial_covariance: [1],
          transition: [1],
          state_offset: [0],
          process_covariance: [0.25],
          observation: [1],
          observation_offset: [0],
          measurement_covariance: [3],
          horizon: 0,
        },
        cross: null,
        regularization: 0,
        tolerance: 1e-11,
        max_iterations: 100,
      },
      {
        predicted_covariance: [1],
        filtered_covariance: [0.75],
        gain: [0.25],
        spectral_radius: 0.75,
      },
      { max_iterations: 0 }
    ),
    sarima: check(
      'sarima',
      {
        y: [3, 2, 1, 4],
        orders: [{ p: 1, d: 0, q: 0, seasonal_p: 0, seasonal_d: 0, seasonal_q: 0 }],
        period: 1,
        method: 'exact',
        term: 'none',
        search: 'grid',
        criterion: 'aic',
        horizon: 2,
        level: 0.95,
        fixed: {
          ar: [0.5],
          ma: [],
          seasonal_ar: [],
          seasonal_ma: [],
          regression: [],
          constant: 0,
          variance: 2,
        },
      },
      { n_obs: 4, forecasts: [2, 1], forecast_variance: [2, 2.5] },
      { period: 0 }
    ),
    seasonalAdjustment: check(
      'seasonalAdjustment',
      {
        y: [
          12, 15, 17, 14, 14, 17, 20, 16, 15, 19, 22, 18, 17, 20, 24, 19, 18, 23, 26, 21, 20, 25,
          28, 23,
        ],
        period: 4,
        start_year: 2018,
        start_period: 1,
        method: 'x11',
        transform: 'additive',
        orders: [{ p: 0, d: 0, q: 0, seasonal_p: 0, seasonal_d: 1, seasonal_q: 0 }],
        estimation: 'css',
        term: 'none',
        search: 'grid',
        criterion: 'aic',
        fixed: {
          ar: [],
          ma: [],
          seasonal_ar: [],
          seasonal_ma: [],
          regression: [],
          constant: 0,
          variance: 1,
        },
        interventions: [],
        horizon: 2,
        revise: false,
      },
      { n_obs: 24, method: 'x11', forecasts: [20, 25], backcasts: [17, 14] },
      { period: 5 }
    ),
    seasonalReconstruction: check(
      'seasonalReconstruction',
      { scale: 'additive', trend: [20], seasonal: [4], irregular: [-1] },
      { original: [23], adjusted: [19] },
      { trend: [] }
    ),
    simulationSmoother: check(
      'simulationSmoother',
      {
        model: {
          system: {
            initial_mean: [0],
            initial_covariance: [1],
            transition: [1],
            state_offset: [0],
            process_covariance: [0.1],
            observation: [1],
            observation_offset: [0],
            measurement_covariance: [1],
            horizon: 0,
          },
          y: [2],
          observed: [true],
          initialization: 'explicit',
          regularization: 0,
        },
        sampling: { chains: 2, draws: 8, burn_in: 0, thin: 1, seed: 13, retain: false },
      },
      { periods: 1, states: 1, conditional_mean: [1], conditional_covariance: [0.5] },
      { sampling: { chains: 2, draws: 0, burn_in: 0, thin: 1, seed: 13, retain: false } }
    ),
    smoothTransition: check(
      'smoothTransition',
      {
        y: [
          2, 0.79052, 0.15417, 1.37112, 0.65125, 1.32149, 0.47906, 1.41385, 0.85043, 0.14722,
          -0.27876, -0.43388, 1.57458, 0.68552, 1.27609, 0.49257, 1.39584, 0.79796, 0.11854,
          -0.31178, -0.44134, 1.58536, 0.71169, 1.23456, 0.41002, 1.48313, 0.80208, 0.12233, -0.321,
          -0.4713, 1.58067, 0.69559, 1.26657, 0.47463, 1.42812, 0.81183, 0.11543,
        ],
        driver: [
          0, -2, -1, 1, 0, 1.5, -0.5, 2, 0.5, -1.5, -2, -1, 1, 0, 1.5, -0.5, 2, 0.5, -1.5, -2, -1,
          1, 0, 1.5, -0.5, 2, 0.5, -1.5, -2, -1, 1, 0, 1.5, -0.5, 2, 0.5, -1.5,
        ],
        lags: 1,
        family: 'lstr1',
      },
      { n_obs: 36, lm3: 9.020613581532746 },
      { lags: 0 }
    ),
    staticFactors: check(
      'staticFactors',
      {
        x: [
          [-1, -2],
          [0, 0],
          [1, 2],
        ],
        names: ['a', 'b'],
        standardize: false,
        blocks: [{ columns: [0, 1], cap: 1, method: { fixed: { rank: 1 } } }],
      },
      { rank: 1, singular_values: [3.1622776601683795] },
      { blocks: [] }
    ),
    stochasticVolatility: check(
      'stochasticVolatility',
      {
        y: [0.9, -1.1, 0, 0.5],
        prior: { mean: 0, persistence: 0.8, sigma: 0.25, leverage: 0, widths: [0.5, 0.3, 0.2, 0] },
        horizon: 2,
        sampling: { chains: 2, draws: 8, burn_in: 4, thin: 1, seed: 17, retain: false },
      },
      { periods: 4, horizon: 2, parameters: ['mean', 'persistence', 'sigma', 'leverage'] },
      { y: [] }
    ),
    thresholdTest: check(
      'thresholdTest',
      {
        model: {
          y: [1, 2, 1, 2, 9, 8, 9, 8],
          names: [],
          x: [],
          lags: 0,
          driver: [1, 1, 2, 2, 3, 3, 4, 4],
          delays: [],
          trim: 0.2,
        },
        replications: 99,
        seed: 31,
      },
      { n_obs: 8, sup_lm: 7.84, sup_wald: 392 },
      { replications: 0 }
    ),
    tvpVar: check(
      'tvpVar',
      {
        model: { names: ['growth'], lags: 1, intercept: false, horizon: 2 },
        x: [1, 0, 2, 1, 3, 1, 2],
        training: 4,
        coefficients: null,
        volatility: null,
        response_dates: [4, 6],
        stability: 'terminal',
        seed: 321,
        burn_in: 0,
        thin: 1,
        draws: 4,
        retain_draws: false,
      },
      {
        n_obs: 3,
        training_coefficients: [0.4],
        training_covariance: [1.4],
        forecasts: [0.8, 0.32],
        retained: 4,
      },
      { draws: 0 }
    ),
    vintageBridge: check(
      'vintageBridge',
      {
        series: [
          { aggregation: 'average', name: 'output' },
          { aggregation: 'monthly', name: 'orders' },
          { aggregation: 'monthly', name: 'survey' },
        ],
        releases: [
          { available: 0, id: 'orders-0', month: 0, name: 'orders', value: 0.0 },
          { available: 0, id: 'survey-0', month: 0, name: 'survey', value: 0.0 },
          { available: 30, id: 'orders-1', month: 1, name: 'orders', value: 2.0 },
          { available: 30, id: 'survey-1', month: 1, name: 'survey', value: 1.0 },
          { available: 60, id: 'orders-2', month: 2, name: 'orders', value: 5.0 },
          { available: 60, id: 'survey-2', month: 2, name: 'survey', value: 4.0 },
          { available: 60, id: 'output-2', month: 2, name: 'output', value: 15.0 },
          { available: 90, id: 'orders-3', month: 3, name: 'orders', value: 2.0 },
          { available: 90, id: 'survey-3', month: 3, name: 'survey', value: 1.0 },
          { available: 120, id: 'orders-4', month: 4, name: 'orders', value: 2.0 },
          { available: 120, id: 'survey-4', month: 4, name: 'survey', value: 2.0 },
          { available: 150, id: 'orders-5', month: 5, name: 'orders', value: 1.0 },
          { available: 150, id: 'survey-5', month: 5, name: 'survey', value: -3.0 },
          { available: 150, id: 'output-5', month: 5, name: 'output', value: 9.0 },
          { available: 180, id: 'orders-6', month: 6, name: 'orders', value: -2.0 },
          { available: 180, id: 'survey-6', month: 6, name: 'survey', value: -6.0 },
          { available: 210, id: 'orders-7', month: 7, name: 'orders', value: 0.0 },
          { available: 210, id: 'survey-7', month: 7, name: 'survey', value: -5.0 },
          { available: 240, id: 'orders-8', month: 8, name: 'orders', value: 2.0 },
          { available: 240, id: 'survey-8', month: 8, name: 'survey', value: 0.0 },
          { available: 240, id: 'output-8', month: 8, name: 'output', value: 13.0 },
          { available: 270, id: 'orders-9', month: 9, name: 'orders', value: 1.0 },
          { available: 270, id: 'survey-9', month: 9, name: 'survey', value: 1.0 },
          { available: 300, id: 'orders-10', month: 10, name: 'orders', value: 4.0 },
          { available: 300, id: 'survey-10', month: 10, name: 'survey', value: 4.0 },
          { available: 330, id: 'orders-11', month: 11, name: 'orders', value: 4.0 },
          { available: 330, id: 'survey-11', month: 11, name: 'survey', value: 1.0 },
          { available: 330, id: 'output-11', month: 11, name: 'output', value: 13.0 },
          { available: 360, id: 'orders-12', month: 12, name: 'orders', value: 1.0 },
          { available: 360, id: 'survey-12', month: 12, name: 'survey', value: 2.0 },
          { available: 390, id: 'orders-13', month: 13, name: 'orders', value: 0.0 },
          { available: 390, id: 'survey-13', month: 13, name: 'survey', value: -3.0 },
          { available: 420, id: 'orders-14', month: 14, name: 'orders', value: 0.0 },
          { available: 420, id: 'survey-14', month: 14, name: 'survey', value: -6.0 },
          { available: 420, id: 'output-14', month: 14, name: 'output', value: 12.0 },
          { available: 450, id: 'orders-15', month: 15, name: 'orders', value: -1.0 },
          { available: 450, id: 'survey-15', month: 15, name: 'survey', value: -5.0 },
          { available: 480, id: 'orders-16', month: 16, name: 'orders', value: 1.0 },
          { available: 480, id: 'survey-16', month: 16, name: 'survey', value: 0.0 },
          { available: 510, id: 'orders-17', month: 17, name: 'orders', value: 3.0 },
          { available: 510, id: 'survey-17', month: 17, name: 'survey', value: 1.0 },
          { available: 505, id: 'revised-orders', month: 12, name: 'orders', value: 1.5 },
        ],
        first_month: 0,
        month: 17,
        cutoff: 500,
        lags: [0, 1],
        interpolate: true,
        carry: 1,
        ridge: 1.0,
        min_history: 4,
      },
      {
        names: ['output', 'orders', 'survey'],
        month: 17,
        cutoff: 500,
        value: 11.885856079404467,
        equations: [
          { estimate: 11.384615384615387, carried: [17], training: [2, 5, 8, 11, 14] },
          { estimate: 12.387096774193548, carried: [17], lag: 1 },
        ],
      },
      { ridge: -1.0 }
    ),

    extendedModels(econ) {
      const example = (name) => econ.schema.get(`${name}_spec.schema.json`).examples[0];
      const near = (actual, expected, tol = 1e-8) => {
        if (!Number.isFinite(actual) || Math.abs(actual - expected) > tol)
          throw new Error(`Expected ${expected}, got ${actual}`);
      };
      const selected = econ.sarima({
        y: [
          2, -3, -3, -2, 3, -5, -4, -3, 6, -7, -5, 0, 5, -10, -8, -3, 2, -9, -8, -2, 5, -12, -11,
          -2, 7, -15, -13, -3, 9, -17, -13, -6, 8, -17, -14, -6, 6, -16, -15, -5, 9, -16, -14, -6,
          9, -18, -17, -9, 12, -15, -16, -11, 11, -16, -18, -11, 9, -18, -15, -12, 11, -16, -13, -9,
        ],
        orders: [{ p: 0, d: 2, q: 0, seasonal_p: 0, seasonal_d: 1, seasonal_q: 0 }],
        period: 4,
        method: 'exact',
        term: 'none',
        search: 'grid',
        criterion: 'aic',
        horizon: 2,
        level: 0.95,
        differencing: { bandwidth: 1, simulations: 199, seed: 17 },
      });
      near(selected.order.d, 0, 0);
      near(selected.order.seasonal_d, 1, 0);
      near(selected.variance, 4.016666666666667);
      near(selected.seasonal_test.tests[3].statistic, 0.5400023883499716);
      near(selected.ordinary_tests[0].statistic, 0.24658687405277435);
      const panel = econ.factorSystem({ ...example('factor_system'), transition_lags: 1 });
      near(panel.transition[0][0][0], -0.4861351402637485);
      near(panel.factor_forecasts[0][0], -0.3624799205791202);
      near(panel.factor_forecasts[1][0], 0.176214227033523);
      const threshold = example('threshold_test');
      const path = econ.thresholdTest({
        ...threshold,
        model: {
          ...threshold.model,
          ...{
            names: ['activity'],
            x: [1, 1, 1, 2, 3, 4, 5, 1, 3, 1, 4, 2],
            y: [2.2, 1.7, 1.8, 3.1, 4.2, 4.8, 1.3, 4.5, 2.3, 4.3, 1.9, 3.1],
            driver: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
          },
        },
        forecast: {
          horizon: 3,
          draws: 99,
          seed: 31,
          future_driver: [6, 7, 3],
          future_x: [1.5, 4, 2],
        },
      }).forecast.path;
      [2.460416666666666, 1.86, 2.966666666666666].forEach((v, i) => near(path[i], v));
      const smooth = econ.smoothTransition({
        ...example('smooth_transition'),
        forecast: { horizon: 3, draws: 99, seed: 31, future_driver: [0.5, -2, 1.5] },
      }).forecast.path;
      [0.9961533900309847, 0.2117543490303289, 1.4943492982300119].forEach((v, i) =>
        near(smooth[i], v, 2e-6)
      );
      const spec = example('simulation_smoother');
      const model = { ...spec.model, initialization: { diffuse: { states: [0] } } };
      check(
        'simulationSmoother',
        { ...spec, model },
        { conditional_mean: [2], conditional_covariance: [1] },
        { model: { ...model, observed: [false] } }
      )(econ);
      const seasonal = example('seasonal');
      const fit = econ.seasonalAdjustment({ ...seasonal, x11: { asymmetric: true } });
      near(fit.x11.trend_span, 5, 0);
      near(fit.x11.seasonal_span, 5, 0);
      near(fit.x11.ic_ratio, 0.4746410212921987);
      near(fit.x11.msr, 4.618201231124756);
      near(fit.components.trend[0], 14.19579848459007, 2e-11);
      near(fit.components.adjusted[23], 25.50571386816466, 2e-11);
      // Census log-additive D12 and D13 with independently checked D11.
      const logged = econ.seasonalAdjustment({ ...seasonal, transform: 'log' }).components;
      near(logged.trend[0], 13.7303821373449, 2e-12);
      near(logged.irregular[19], 1.000415050547324, 2e-12);
      near(logged.adjusted[23], 24.17729296390681, 2e-12);
      const seats = econ.seasonalAdjustment({
        ...seasonal,
        ...{
          method: 'seats',
          orders: [{ p: 1, d: 1, q: 1, seasonal_p: 0, seasonal_d: 1, seasonal_q: 1 }],
          fixed: {
            ar: [0.65],
            ma: [-0.5],
            seasonal_ar: [],
            seasonal_ma: [-0.6],
            regression: [],
            constant: 0,
            variance: 1,
          },
        },
      });
      if (seats.method !== 'seats') throw new Error(seats.diagnostic);
      near(seats.components.trend[0], 14.245668553884153, 2e-8);
      near(seats.components.adjusted[23], 24.58544569753317, 2e-8);
    },
    structuralFactors: check(
      'generalizedFactors',
      {
        names: ['a', 'b', 'c', 'd'],
        values: [
          [1, 5, 9, 2],
          [3, 6, 8, 3],
          [2, 2, 6, 1],
          [4, 4, 2, 4],
          [7, 3, 1, 7],
          [8, 1, 3, 9],
          [6, 8, 5, 6],
          [5, 7, 7, 8],
          [9, 5, 6, 4],
          [7, 9, 4, 3],
          [8, 10, 6, 7],
          [12, 7, 1, 8],
        ],
        periods: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        rank: 2,
        bandwidth: 0,
        standardize: true,
        integrated: true,
        local_window: null,
        band: [0.15, 0.25],
        static_rank: 2,
        rank_test: { null_rank: 0, max_rank: 2, bin: 1, critical_value: null, size: 0.05 },
        horizon: 2,
        history: null,
        block_lags: 1,
        cointegration: { names: ['d', 'b', 'a'], lags: 1, regression: 'constant' },
        auto_window: null,
      },
      {
        n_obs: 12,
        bandwidth: 2,
        rank_test: { critical_value: 5.73 },
        cointegration: {
          n_obs: 10,
          eigenvalues: [0.7047425635150736, 0.3783942554704112, 0.043782418350558],
          vectors: [
            [-0.5444818306638995, -0.6111460492876559, 1.0],
            [1.0, -0.2910745203817042, -0.3422785322886077],
            [-0.2327473963828139, 0.5239391810937093, 1.0],
          ],
        },
        block_var: {
          blocks: [
            [0, 1, 2],
            [3, 0, 1],
          ],
          retained_share: 0.7875831140810152,
          spectral_radius: 0.5890446740681721,
        },
      },
      { block_lags: 0 }
    ),
  };
}
