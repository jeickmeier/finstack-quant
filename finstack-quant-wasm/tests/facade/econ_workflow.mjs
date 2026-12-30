// Shared by Node, the module browser page and the full-result Python replay.
// Fixed small examples use absolute tolerances for binary64 roundoff. The bounded
// regression allows 1e-8 for numerical stationarity at the active constraint.
import { rejects, verify } from './econ_empirical.mjs';

const preparation = {
  rows: [
    { id: 'x3', entity: 'a', period: 3, period_end: 3, available: 3 },
    { id: 'x1', entity: 'a', period: 1, period_end: 1, available: 1 },
    { id: 'x2', entity: 'a', period: 2, period_end: 2, available: 2 },
  ],
  columns: {
    price: { unit: 'USD', values: { integer: new Int32Array([121, 100, 110]) }, code: 7 },
  },
  peers: ['a'],
  as_of: 3,
  data_cutoff: 3,
  origin: 3,
  frequency: 12,
};
const regression = {
  spec: { names: ['x'], intercept: true, covariance: 'hc0', level: 0.95 },
  x: [-2, -1, 0, 1, 2],
  y: [0, 0, 2, 3, 5],
  predict: [3],
};
const wiot = {
  key: 'wiot',
  vintage: '2009',
  file: {
    bytes: new TextEncoder().encode(
      'key,vintage,sector,Agriculture,Manufacturing,final_demand,value_added,output,employment,CO2\n' +
        'wiot,2009,Agriculture,3,1,6,5,10,8,1\n' +
        'wiot,2009,Manufacturing,2,4,4,5,10,6,2\n'
    ),
    sha256: '23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574',
    source: 'Finstack synthetic two-sector example',
    licence: 'Original example',
    permitted_uses: 'Testing and demonstration',
    synthetic: true,
  },
};

export const workflowCases = {
  'typed releases retain alignment, missing values and restoration anchors'(econ) {
    // In time order prices are 100, 110, 121 USD. Constant growth makes FRED code 7 zero.
    const prepared = econ.prepareSample(preparation);
    verify(
      prepared,
      {
        calendar: { sample: { source_rows: [1, 2, 0], units: ['USD'] } },
        matrix: [[null], [null], [0]],
        balanced: true,
        paths: [
          {
            name: 'price',
            unit: 'USD',
            entity: 'a',
            code: 7,
            anchors: [100, 110],
            first: 3,
            values: [0],
          },
        ],
      },
      'prepared releases',
      1e-11
    );
    const table = econ.preparedTable(prepared);
    verify(table.row_count, 3, 'prepared row count', 0);
    verify(
      table.columns.map((column) => column.name),
      [
        'id',
        'entity',
        'period',
        'period_end',
        'available',
        'revision',
        'source_row',
        'label',
        'price',
      ],
      'release columns',
      0
    );
    verify(table.columns[0].data.values, ['x1', 'x2', 'x3'], 'release identifiers', 0);
    verify(table.columns[6].data.values, [1, 2, 0], 'original rows', 0);
    verify(table.columns[8].data.values, [null, null, 0], 'transformed price', 1e-11);
    verify(
      table.columns[8].metadata,
      { source_name: 'price', source_unit: 'USD', unit: 'decimal growth change', code: 7 },
      'transformation metadata',
      0
    );
    rejects('validation', () => econ.preparedTable({ ...prepared, matrix: [] }));
    verify(
      econ.restoreSample({ paths: prepared.paths }),
      { paths: [{ name: 'price', unit: 'USD', entity: 'a', periods: [3], levels: [121] }] },
      'restored price',
      1e-11
    );
    rejects('validation', () => econ.prepareSample({ ...preparation, frequency: 0 }));
    rejects('validation', () => econ.restoreSample({ paths: [] }));
    // An unchanged 10% growth rate extends the path to USD 133.10 in period four.
    const path = prepared.paths[0];
    verify(
      econ.restoreSample({ paths: [{ ...path, values: [...path.values, 0] }] }).paths,
      [{ periods: [3, 4], levels: [121, 133.1] }],
      'forecast extension',
      1e-11
    );
    rejects('invalid_type', () => econ.preparedTable([]));
    rejects('invalid_type', () =>
      econ.prepareSample({
        ...preparation,
        columns: { price: { unit: 'USD', values: { float: new Float64Array([121, NaN, 110]) } } },
      })
    );
  },

  'scoped regression reporting preserves ordered terms and numerical forecasts'(econ) {
    const { x, y, spec, predict } = regression;
    const fit = econ.linear(x, y, spec);
    const model = { kind: 'linear', fit, x, y, response: 'output', predict };
    const options = {
      level: 0.9,
      terms: ['x', 'intercept'],
      digits: 3,
      replication: true,
      log: true,
    };
    const report = econ.report({ model, options });
    // The five-row linear control has intercept 2 and slope 1.3. Prediction uses x = 3.
    verify(
      report,
      {
        level: 0.9,
        terms: ['x', 'intercept'],
        equations: ['output'],
        rank: 2,
        n_obs: 5,
        residual_df: 3,
        coefficients: [
          { term: 'x', estimate: 1.3 },
          { term: 'intercept', estimate: 2 },
        ],
        predictions: [{ estimate: 5.9 }],
      },
      'coefficient report',
      1e-10
    );
    const coefficients = econ.reportTable(report);
    verify(coefficients.row_count, 2, 'coefficient count', 0);
    verify(
      coefficients.metadata,
      { layout: 'long', source: 'econ.report.coefficients' },
      'coefficient metadata'
    );
    verify(coefficients.columns[1].role, 'dimension', 'term role');
    verify(coefficients.columns[2].role, 'measure', 'coefficient role');
    verify(
      coefficients.columns.map((column) => column.name),
      [
        'equation',
        'term',
        'estimate',
        'std_error',
        'statistic',
        'p_value',
        'lower',
        'upper',
        'level',
        'band',
        'simultaneous',
      ],
      'coefficient columns',
      0
    );
    verify(coefficients.columns[1].data.values, ['x', 'intercept'], 'term order', 0);
    verify(coefficients.columns[2].data.values, [1.3, 2], 'tabulated coefficients', 1e-10);
    const forecasts = econ.reportPredictionTable(report);
    verify(forecasts.row_count, 1, 'prediction count', 0);
    verify(
      forecasts.metadata,
      { layout: 'long', source: 'econ.report.predictions' },
      'forecast metadata'
    );
    verify(forecasts.columns[0].role, 'index', 'step role');
    verify(forecasts.columns[7].role, 'attribute', 'band role');
    verify(
      forecasts.columns.map((column) => column.name),
      [
        'step',
        'equation',
        'estimate',
        'std_error',
        'lower',
        'upper',
        'level',
        'band',
        'simultaneous',
      ],
      'prediction columns',
      0
    );
    verify(forecasts.columns[0].data.values, [1], 'prediction step', 0);
    verify(forecasts.columns[2].data.values, [5.9], 'tabulated forecast', 1e-10);
    verify(forecasts.columns[6].data.values, [0.9], 'prediction coverage', 0);
    verify(forecasts.columns[7].data.values, ['confidence'], 'mean response band', 0);
    const noForecasts = econ.report({ model: { ...model, predict: null } });
    verify(econ.reportPredictionTable(noForecasts).row_count, 0, 'no prediction rows', 0);
    rejects('validation', () => econ.reportTable({ ...report, terms: [] }));
    rejects('validation', () => econ.reportPredictionTable({ ...report, equations: [] }));
    verify(
      econ.report({ model, options, scope: { level: 0.8 } }).level,
      0.8,
      'local report level',
      0
    );
    verify(econ.report({ model }).level, 0.95, 'stored fit level', 0);
    rejects('validation', () => econ.report({ model, options, scope: { level: 1 } }));
  },

  'seasonal random walk reports include accumulating forecast uncertainty'(econ) {
    const spec = {
      y: [1, 2, 3, 4, 2, 3, 4, 5, 3, 4, 5, 6],
      orders: [{ p: 0, d: 0, q: 0, seasonal_p: 0, seasonal_d: 1, seasonal_q: 0 }],
      period: 4,
      method: 'exact',
      term: 'none',
      search: 'grid',
      criterion: 'bic',
      horizon: 5,
      level: 0.95,
      fixed: {
        ar: [],
        ma: [],
        seasonal_ar: [],
        seasonal_ma: [],
        regression: [],
        constant: 0,
        variance: 1,
      },
    };
    const model = { kind: 'sarima', response: 'sales', spec };
    const report = econ.report({ model });
    verify(
      report,
      { level: 0.95, horizon: 5, prediction_band: 'prediction' },
      'seasonal report',
      0
    );
    // The last four observations repeat. The fifth lead contains two independent unit shocks.
    const forecasts = econ.reportPredictionTable(report);
    verify(forecasts.columns[2].data.values, [3, 4, 5, 6, 3], 'seasonal forecast', 1e-10);
    verify(
      forecasts.columns[3].data.values,
      [1, 1, 1, 1, 1.4142135623730951],
      'seasonal errors',
      1e-10
    );
    rejects('validation', () =>
      econ.report({ model: { ...model, spec: { ...spec, horizon: 0 } } })
    );
  },

  'frequency exhibits preserve phase gaps and separate gain from spectral density'(econ) {
    // First differences suppress constants and double a Nyquist input.
    // Golden frequency controls use 2e-12 for complex trigonometric rounding.
    const base = {
      title: 'Response',
      source: 'Linear filters',
      x_label: 'Frequency',
      x_unit: 'cycles per period',
    };
    const fit = econ.transfer({ numerator: [1, -1], ar: [], variance: 2, frequency: [0, 0.5] });
    const response = econ.exhibit({
      ...base,
      variables: ['phase', 'gain', 'density'],
      data: { transfer: { fit, gain_unit: 'ratio', density_unit: 'variance per cycle' } },
    });
    verify(
      response.panels,
      [
        { series: [{ variable: 'phase', unit: 'radians', y: [null, 0] }] },
        { series: [{ variable: 'gain', unit: 'ratio', y: [0, 2] }] },
        { series: [{ variable: 'density', unit: 'variance per cycle', y: [0, 8] }] },
      ],
      'first difference',
      2e-12
    );
    const cycle = econ.filterResponse({
      filter: { hp_cycle: { lambda: 1 } },
      frequency: [0, 0.25, 0.5],
    });
    const chart = econ.exhibit({ ...base, variables: ['gain'], data: { filter_response: cycle } });
    verify(
      chart.panels[0].series[0],
      {
        x: [0, 0.25, 0.5],
        y: [0, 0.8, 0.9411764705882353],
      },
      'HP cycle',
      2e-12
    );
  },

  'asymmetric distributed lags keep signed impact responses and driver labels'(econ) {
    // R signed partial sums from reference/distributed.md, with the negative driver first.
    const spec = econ.schema.get('ardl_bounds_spec.schema.json').examples[0];
    const fit = econ.ardlBounds({ ...spec, asymmetric: ['x'], reference: { kind: 'asymptotic' } });
    const chart = econ.exhibit({
      title: 'Permanent step',
      source: 'Asymmetric lags',
      x_label: 'Horizon',
      x_unit: 'period',
      variables: ['x-', 'x+'],
      data: { ardl_bounds: { fit, units: ['USD per unit', 'USD per unit'] } },
    });
    const [decrease, increase] = chart.panels;
    verify(decrease.series[0].x, [0, 1, 2, 3], 'impact through third lead', 0);
    verify(decrease.series[0].y[0], 0.4724171226263267, 'negative step', 1e-10);
    verify(increase.series[0].y[0], 0.5379948503379468, 'positive step', 1e-10);
  },

  'posterior exhibits keep forecast leads and sampling coordinates distinct'(econ) {
    const bayes = econ.bayesianVar(econ.schema.get('bayesian_var_spec.schema.json').examples[0]);
    const tvp = econ.tvpVar(econ.schema.get('tvp_var_spec.schema.json').examples[0]);
    const base = {
      title: 'Posterior predictions',
      source: 'Scalar VAR',
      x_label: 'Lead',
      x_unit: 'period',
    };
    for (const [kind, fit, name] of [
      ['bayesian_var', bayes, 'y'],
      ['tvp_var', tvp, 'growth'],
    ]) {
      const data = { [kind]: { fit, units: ['decimal'] } };
      const chart = econ.exhibit({ ...base, data });
      verify(
        chart.panels[0].series[0],
        {
          variable: name,
          x: [1, 2],
          unit: 'decimal',
          band: { kind: 'prediction', level: 0.8 },
        },
        kind,
        0
      );
      rejects('validation', () => econ.exhibit({ ...base, data, level: 0.95 }));
    }
    // One TVP chain supplies effective sample sizes only. R-hat requires multiple chains.
    const diagnostics = econ.exhibit({
      ...base,
      x_label: 'Coordinate',
      x_unit: 'index',
      data: { draw_diagnostics: { fit: tvp.predictive, names: ['one step', 'two steps'] } },
    });
    verify(
      diagnostics.panels,
      [
        {
          series: [
            {
              variable: 'ess',
              unit: 'draws',
              x: [0, 1],
              x_labels: ['one step', 'two steps'],
            },
          ],
        },
      ],
      'sampling diagnostics',
      0
    );
  },

  'state exhibits retain monthly ordinals and one-based sampling stages'(econ) {
    const factors = econ.dynamicFactor(
      econ.schema.get('dynamic_factor_spec.schema.json').examples[0]
    );
    const chart = econ.exhibit({
      title: 'Monthly factor',
      source: 'Release panel',
      x_label: 'Month',
      x_unit: 'ordinal',
      data: { dynamic_factor: factors },
    });
    verify(
      chart.panels[0].series,
      [
        { variable: 'factor 1', unit: 'score', group: 'filtered' },
        { variable: 'factor 1', unit: 'score', group: 'smoothed' },
      ],
      'factor conditioning'
    );
    verify(
      chart.panels[0].series[0].x,
      [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17],
      'months',
      0
    );
    // The sole calibration has all parameter mass at each observation date, including the gap.
    const particles = econ.particleFilter(econ.schema.get('particle_spec.schema.json').examples[0]);
    const diagnostics = econ.exhibit({
      title: 'Parameter diversity',
      source: 'One calibration',
      x_label: 'Stage',
      x_unit: 'ordinal',
      groups: ['parameter'],
      data: { particle: { fit: particles, unit: 'decimal' } },
    });
    verify(
      diagnostics.panels[0].series[0],
      {
        variable: 'ess',
        unit: 'particles',
        x: [1, 2, 3],
        y: [1, 1, 1],
      },
      'parameter particles',
      1e-12
    );
  },

  'limited response exhibits use probabilities and observed outcomes'(econ) {
    const base = {
      title: 'Fitted values',
      source: 'Intercept only',
      x_label: 'Row',
      x_unit: 'index',
    };
    // Three of four outcomes are positive. Use the same binary optimizer tolerance as the R fixtures.
    const choice = econ.choice(econ.schema.get('choice_spec.schema.json').examples[0]);
    const selected = econ.exhibit({ ...base, variables: ['yes'], data: { choice } });
    verify(
      selected.panels[0].series[0],
      {
        unit: 'probability',
        x: [0, 1, 2, 3],
        y: [0.75, 0.75, 0.75, 0.75],
      },
      'event frequencies',
      2e-7
    );
    // Symmetric outcomes and censoring limits leave the observed mean at zero.
    const fit = econ.censored(econ.schema.get('censored_spec.schema.json').examples[0]);
    const observed = econ.exhibit({ ...base, data: { censored: { fit, unit: 'USD' } } });
    verify(
      observed.panels[0].series[0],
      {
        unit: 'USD',
        x: [0, 1, 2, 3, 4],
        y: [0, 0, 0, 0, 0],
      },
      'censored mean',
      1e-8
    );
  },

  'Poisson report and exhibit preserve the original exposure scale'(econ) {
    // Eight events over eight exposure units give log rate zero and inverse information 1/8.
    const spec = {
      x: [[], [], [], []],
      y: [0, 1, 2, 5],
      exposure: [2, 2, 2, 2],
      names: [],
      model: 'poisson',
    };
    const report = econ.report({
      model: { kind: 'count', spec, response: 'claims', robust: false },
    });
    verify(
      report,
      { level: 0.9, coefficients: [{ estimate: 0, std_error: 0.3535533905932738 }] },
      'Poisson report',
      1e-10
    );
    const chart = econ.exhibit({
      title: 'Expected claims',
      source: 'Poisson exposure control',
      x_label: 'Policy',
      x_unit: 'index',
      data: { count: econ.countRegression(spec) },
    });
    verify(chart.panels[0].series[0].y, [2, 2, 2, 2], 'fitted counts', 1e-10);
  },

  'quantile reports and exhibits retain the cluster bootstrap endpoints'(econ) {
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
    const model = { kind: 'quantile', fit, response: 'y', predict: [0, 1] };
    const report = econ.report({ model });
    verify(report.equations, ['y [q=0.25]', 'y [q=0.75]'], 'quantile equations', 0);
    const terms = econ.reportTable(report).columns;
    verify(terms[1].data.values, ['intercept', 'x', 'intercept', 'x'], 'quantile terms', 0);
    verify(terms[2].data.values, [1, 3, 3, 12], 'quantile estimates', 1e-10);
    verify(terms[6].data.values, [0, 2, 1.15, 3.45], 'lower percentiles', 1e-10);
    verify(terms[7].data.values, [3, 12, 4, 15], 'upper percentiles', 1e-10);
    const predictions = econ.reportPredictionTable(report).columns;
    verify(predictions[0].data.values, [1, 1, 2, 2], 'prediction step', 0);
    verify(predictions[2].data.values, [1, 3, 4, 15], 'conditional quantiles', 1e-10);
    rejects(
      'validation',
      () => econ.report({ model, scope: { level: 0.95 } }),
      /stored bootstrap percentiles/
    );
    const chart = econ.exhibit({
      title: 'Conditional slopes',
      source: 'Cluster pairs',
      x_label: 'Quantile',
      x_unit: 'probability',
      variables: ['x'],
      level: 0.9,
      data: { quantile: { fit, units: ['USD', 'USD/year'] } },
    });
    verify(
      chart.panels[0].series[0],
      {
        x: [0.25, 0.75],
        y: [3, 12],
        band: { lower: [2, 3.45], upper: [12, 15] },
      },
      'quantile slope intervals',
      1e-10
    );
  },

  'bounded positive root from the optional solver study'(econ) {
    // Keep the absolute root, residual and derivative budgets in tests/structural/model.rs.
    for (const solver of ['newton', 'trust_region']) {
      const fit = econ.steadyState({
        variables: [{ name: 'x', initial: 0.01, lower: 0 }],
        equations: [
          { label: 'production', residual: [{ current: 'x' }, { pow: 2 }, { constant: 4 }, 'sub'] },
        ],
        solver,
      });
      verify(fit.levels, [2], solver, 3e-11);
      verify(fit.residuals, [0], solver, 1e-10);
      verify(fit.current, [4], solver, 6e-11);
    }
  },

  'stationary positive residual identifies the failed equilibrium equation'(econ) {
    // The residual q squared plus one is stationary at zero and strictly positive everywhere.
    for (const solver of ['newton', 'trust_region']) {
      rejects(
        'computation',
        () =>
          econ.steadyState({
            variables: [{ name: 'q', initial: 0 }],
            equations: [
              {
                label: 'clearing',
                residual: [{ current: 'q' }, { current: 'q' }, 'mul', { constant: 1 }, 'add'],
              },
            ],
            solver,
          }),
        /stationary non-root at clearing/
      );
    }
  },

  'active-set regression distinguishes lower and upper multipliers'(econ) {
    // At (0, 1) the gradient (1, -5) is balanced by the two one-sided constraints.
    const spec = {
      x: [
        [1, 0],
        [0, 1],
        [1, 1],
      ],
      y: [-3, 4, 3],
      names: ['floor', 'cap'],
      initial: [0.5, 0.5],
      bounds: [{ lower: 0 }, { upper: 1 }],
      method: 'active_set',
    };
    verify(
      econ.boundedRegression(spec),
      {
        coefficients: [0, 1],
        gradient: [1, -5],
        lower_multipliers: [1, 0],
        upper_multipliers: [0, 5],
        projected_gradient: [0, 0],
        objective: 11,
      },
      'active-set stationarity',
      1e-12
    );
    rejects(
      'computation',
      () => econ.boundedRegression({ ...spec, max_iterations: 1 }),
      /iteration/
    );
  },

  'numerical policies keep identification distinct from regularization'(econ) {
    const spec = {
      matrix: [new Float64Array([4, 0]), new Float64Array([0, 1])],
      rhs: new Float64Array([8, 3]),
      inverse: 'strict',
      cholesky: 'strict',
    };
    verify(
      econ.matrixDiagnostics(spec),
      {
        rank: 2,
        condition: 4,
        solution: [2, 3],
        ridge: 0,
        jitter: 0,
        singular_values: [4, 1],
        inverse: [
          [0.25, 0],
          [0, 1],
        ],
        cholesky: [
          [2, 0],
          [0, 1],
        ],
      },
      'positive diagonal matrix',
      1e-12
    );
    const singular = {
      matrix: [
        [1, 1],
        [1, 1],
      ],
      inverse: 'pseudo',
      cholesky: 'pivoted',
    };
    verify(
      econ.matrixDiagnostics(singular),
      {
        rank: 1,
        condition: null,
        inverse: [
          [0.25, 0.25],
          [0.25, 0.25],
        ],
        cholesky_rank: 1,
      },
      'rank-one matrix',
      1e-12
    );
    rejects('validation', () => econ.matrixDiagnostics({ ...singular, rhs: [8, 3] }));
    // Only the two requested operators receive the unit shift. The input retains rank one.
    verify(
      econ.matrixDiagnostics({
        matrix: [
          [0, 0],
          [0, 3],
        ],
        inverse: { ridge: 1 },
        cholesky: { jitter: 1 },
      }),
      {
        rank: 1,
        condition: null,
        ridge: 1,
        jitter: 1,
        inverse: [
          [1, 0],
          [0, 0.25],
        ],
        cholesky: [
          [1, 0],
          [0, 2],
        ],
      },
      'explicit diagonal shifts',
      1e-12
    );
    rejects('validation', () =>
      econ.matrixDiagnostics({
        ...spec,
        matrix: [
          [1, 1],
          [1, 1],
        ],
      })
    );
    // Orthogonal groups have unconstrained means 3 and 0. The first bound caps beta at 1.
    const regressionSpec = {
      x: [
        [1, 0],
        [0, 1],
        [1, 0],
        [0, 1],
      ],
      y: [2, -1, 4, 1],
      names: ['beta', 'alpha'],
      initial: [0, 0.25],
      bounds: [{ lower: -1, upper: 1 }, {}],
    };
    verify(
      econ.boundedRegression(regressionSpec),
      {
        coefficients: [1, 0],
        objective: 6,
        gradient: [-4, 0],
        projected_gradient: [0, 0],
        lower_multipliers: [0, 0],
        upper_multipliers: [4, 0],
      },
      'bounded regression',
      1e-8
    );
    rejects('validation', () => econ.boundedRegression({ ...regressionSpec, max_iterations: 0 }));
    // The mixed moment equals covariance. A zero-mean Gaussian of variance four has fourth moment 48.
    const normal = {
      law: {
        normal: {
          mean: [0, 0],
          covariance: [
            [4, 1],
            [1, 1],
          ],
        },
      },
      terms: [{ powers: [1, 1] }, { powers: [4, 0] }],
      order: 5,
      tolerance: 1e-10,
    };
    verify(
      econ.expectation(normal),
      { values: [1, 48], order: 7, nodes: 74 },
      'Gaussian moments',
      1e-10
    );
    rejects('validation', () => econ.expectation({ ...normal, order: 3 }));
  },

  'fixed generator innovations keep outcomes and masked cells aligned'(econ) {
    const spec = {
      design: { family: 'cross', parameters: { beta: [1, 0.5], outcome: { kind: 'ols' } } },
      observations: 2,
      burn_in: 0,
      source: {
        kind: 'fixed',
        innovations: [
          [2, 0],
          [-2, 1],
        ],
      },
    };
    // OLS intercept 1, slope 0.5 and supplied errors 0 and 1. Columns are outcome then regressor.
    verify(
      econ.generateSample(spec),
      {
        truth: { beta: [1, 0.5] },
        values: [
          [2, 2],
          [1, -2],
        ],
        innovations: [
          [2, 0],
          [-2, 1],
        ],
      },
      'fixed cross-section',
      1e-12
    );
    verify(
      econ.generateSample({
        ...spec,
        mask: [
          [true, false],
          [false, true],
        ],
      }).values,
      [
        [2, null],
        [null, -2],
      ],
      'masked cross-section',
      1e-12
    );
    rejects('validation', () => econ.generateSample({ ...spec, observations: 0 }));
    // Independent NumPy PCG64 control in reference/generators.md, including the burn-in draw.
    // The decimal seed preserves every bit above the JS safe integer limit.
    const seed = '18446744073709551615';
    const source = { kind: 'seeded', seed, replicate: 1234567 };
    const seeded = {
      design: { family: 'hac', parameters: { rho: 0.5 } },
      observations: 2,
      burn_in: 1,
      source,
    };
    verify(
      econ.generateSample(seeded),
      {
        seed,
        replicate: 1234567,
        innovations: [[-2.544124294232863], [-0.36245517382735193], [0.10599935216400727]],
      },
      'indexed random stream',
      1e-13
    );
    rejects('validation', () =>
      econ.generateSample({ ...seeded, source: { ...source, seed: '18446744073709551616' } })
    );
  },

  'simulation batches retain indexed streams across partial chunks'(econ) {
    // Same independent NumPy control as the single-stream case above.
    const seed = '18446744073709551615';
    const sample = {
      design: { family: 'hac', parameters: { rho: 0.5 } },
      observations: 2,
      burn_in: 1,
      source: { kind: 'seeded', seed, replicate: 1234567 },
    };
    const spec = { sample, replications: 3, chunk_size: 2 };
    const batch = econ.generateBatch(spec);
    verify(
      batch,
      {
        seed,
        failed: 0,
        outcomes: [
          {
            replicate: 1234567,
            error: null,
            sample: {
              seed,
              innovations: [[-2.544124294232863], [-0.36245517382735193], [0.10599935216400727]],
            },
          },
          { replicate: 1234568, error: null },
          { replicate: 1234569, error: null },
        ],
      },
      'indexed batch',
      1e-13
    );
    verify(econ.generateBatch({ ...spec, chunk_size: 1 }), batch, 'single path chunks', 0);
    verify(econ.generateBatch({ ...spec, chunk_size: 3 }), batch, 'one chunk', 0);
    // Only stream 1234567 overflows in the independent policy-effect control.
    const stress = {
      design: {
        family: 'policy_effects',
        parameters: { effects: [0], std: 1e308, correlation: 0 },
      },
      observations: 1,
      source: sample.source,
    };
    const failed = econ.generateBatch({ ...spec, sample: stress });
    verify(
      failed,
      {
        failed: 1,
        outcomes: [
          { replicate: 1234567, sample: null },
          { replicate: 1234568, sample: { innovations: [[-1.0881197815209869]] } },
          { replicate: 1234569, sample: { innovations: [[1.1188575611885438]] } },
        ],
      },
      'retained failures',
      1e-13
    );
    if (!failed.outcomes[0].error) throw new Error('Missing failed draw diagnostic');
    verify(econ.generateBatch({ ...spec, sample: stress, chunk_size: 1 }), failed, 'failures', 0);
    rejects('validation', () => econ.generateBatch({ ...spec, chunk_size: 0 }));
    rejects('validation', () =>
      econ.generateBatch({
        ...spec,
        sample: { ...sample, source: { ...sample.source, replicate: 4294967295 } },
      })
    );
  },

  'pinned caller-owned WIOT bytes retain attribution and sector order'(econ) {
    const inventory = econ.dataset({});
    verify(inventory.catalogue.length, 13, 'catalogue size', 0);
    verify(inventory.data, null, 'unloaded catalogue', 0);
    verify(
      econ.dataset(wiot),
      {
        catalogue: [{ key: 'wiot' }],
        data: {
          accounts: { fixed_output_change: null, named_demand_shock: null },
          values: [
            [3, 1, 6, 5, 10, 8, 1],
            [2, 4, 4, 5, 10, 6, 2],
          ],
          synthetic: true,
          reference_match: false,
          sha256: '23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574',
        },
      },
      'two-sector CSV',
      0
    );
    rejects('validation', () => econ.dataset({ ...wiot, vintage: '2010' }));
    rejects('validation', () =>
      econ.dataset({ ...wiot, file: { ...wiot.file, bytes: new Uint8Array([65]) } })
    );
  },

  'method references separate unresolved keys and retain publication metadata'(econ) {
    const spec = { method: 'kpss', keys: ['kpss1992', 'missing'], format: 'aea' };
    const bibliography = econ.citations(spec);
    verify(
      bibliography,
      {
        keys: ['kpss1992'],
        unknown: ['missing'],
        entries: [{ key: 'kpss1992', doi: '10.1016/0304-4076(92)90104-Y' }],
      },
      'KPSS reference',
      0
    );
    if (!bibliography.text.includes('Kwiatkowski')) throw new Error('Missing KPSS author');
    rejects('validation', () => econ.citations({}));
    rejects('validation', () => econ.citations({ ...spec, keys: [''] }));
  },

  'study bytes support directory-only inspection, selective replay and verification'(econ) {
    const entries = [{ key: 'ols', input: { regression } }];
    const packed = econ.studyArchive({ pack: { name: 'example', entries } });
    verify(packed, { keys: ['ols'], missing: [] }, 'archive directory', 0);
    const { bytes } = packed;
    verify(econ.studyArchive({ read: { bytes, keys: [] } }).records, [], 'metadata only', 0);
    const read = econ.studyArchive({ read: { bytes, keys: ['ols'] } });
    verify(
      read.records,
      [
        {
          entry: { key: 'ols' },
          result: {
            regression: {
              fit: { coefficients: [2, 1.3] },
              prediction: { mean: [5.9] },
            },
          },
        },
      ],
      'replayed regression',
      1e-10
    );
    verify(
      econ.studyArchive({ verify: { bytes, entries } }),
      { missing: [], differences: [] },
      'replication inputs',
      0
    );
    rejects('validation', () => econ.studyArchive({ pack: { name: 'empty', entries: [] } }));
  },

  'selective replay feeds a series report and a binary probability exhibit'(econ) {
    // AR(1) lag cross product one over sum of squares two. Binary group proportions 1/4 and 3/4.
    const logit = {
      x: [0, 0, 0, 0, 1, 1, 1, 1],
      y: [0, 0, 0, 1, 0, 1, 1, 1],
      spec: { names: ['x'], intercept: true },
      predict: [0, 1],
    };
    const arima = {
      spec: { p: 1, d: 0, q: 0, intercept: false, select_p: false, horizon: 2 },
      y: [1, 1, 0, 0, 1],
    };
    const entries = [
      { key: 'choice', input: { logit } },
      { key: 'forecast', input: { arima } },
    ];
    const { bytes } = econ.studyArchive({
      pack: { name: 'forecast and choice', compress: true, entries },
    });
    const [forecast, choice] = econ.studyArchive({
      read: { bytes, keys: ['forecast', 'choice'] },
    }).records;
    const report = econ.report({
      model: { kind: 'arima', fit: forecast.result.arima, response: 'output' },
    });
    verify(report.level, 0.68, 'ARIMA default level', 0);
    verify(report.coefficients[0].estimate, 0.5, 'lag coefficient', 1e-12);
    verify(report.predictions, [{ estimate: 0.5 }, { estimate: 0.25 }], 'level forecasts', 1e-12);
    verify(choice.result.logit.prediction, [0.25, 0.75], 'binary predictions', 1e-9);
    const chart = econ.exhibit({
      title: 'Fitted participation',
      source: 'Two groups of four',
      x_label: 'Participant',
      x_unit: 'index',
      data: { logit: choice.result.logit.fit },
    });
    verify(
      chart.panels[0].series[0],
      {
        x: [0, 1, 2, 3, 4, 5, 6, 7],
        y: [0.25, 0.25, 0.25, 0.25, 0.75, 0.75, 0.75, 0.75],
      },
      'fitted probabilities',
      1e-9
    );
  },

  'publication panels preserve interval gaps, selected order and plain text'(econ) {
    const spec = {
      title: 'Demand <supply> & policy',
      source: 'Synthetic study, 2026',
      x_label: 'Horizon',
      x_unit: 'quarters',
      data: {
        series: [
          {
            variable: 'Output',
            unit: 'percent',
            shock: 'Demand',
            x: [0, 1, 2, 3],
            y: [-2, -1, null, 0.25],
            band: {
              kind: 'confidence',
              level: 0.9,
              lower: [-3, -2, null, -0.25],
              upper: [-1, 0, null, 0.75],
            },
          },
          {
            variable: 'Prices',
            unit: 'percent',
            shock: 'Demand',
            x: [0, 1, 2, 3],
            y: [1, 0.5, 0.25, 0.125],
            band: {
              kind: 'confidence',
              level: 0.9,
              lower: [0.75, 0.25, 0, 0],
              upper: [1.25, 0.75, 0.5, 0.25],
            },
          },
        ],
      },
      variables: ['Prices', 'Output'],
      shocks: ['Demand'],
      panels: 'variable',
      shared_x: true,
      shared_y: true,
      annotations: [{ variable: 'Output', x: 1, text: 'Policy <A> & B' }],
    };
    verify(
      econ.exhibit(spec),
      {
        title: 'Demand <supply> & policy',
        shared_x: true,
        shared_y: true,
        panels: [
          {
            label: 'Prices',
            unit: 'percent',
            x_range: [0, 3],
            y_range: [-3, 1.25],
            series: [{ variable: 'Prices', y: [1, 0.5, 0.25, 0.125] }],
            annotations: [],
          },
          {
            label: 'Output',
            unit: 'percent',
            x_range: [0, 3],
            y_range: [-3, 1.25],
            series: [
              {
                variable: 'Output',
                y: [-2, -1, null, 0.25],
                band: {
                  kind: 'confidence',
                  level: 0.9,
                  lower: [-3, -2, null, -0.25],
                  upper: [-1, 0, null, 0.75],
                },
              },
            ],
            annotations: [{ variable: 'Output', x: 1, text: 'Policy <A> & B' }],
          },
        ],
      },
      'exhibit coordinates',
      0
    );
    rejects('validation', () => econ.exhibit({ ...spec, variables: ['missing'] }));
  },
};
