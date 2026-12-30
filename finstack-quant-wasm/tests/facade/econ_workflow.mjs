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
      { coefficients: [1, 0], objective: 6, gradient: [-4, 0], projected_gradient: [0, 0] },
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
    // Independent NumPy PCG64 control in golden/generators.md, including the burn-in draw.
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
