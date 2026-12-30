// Quarterly controls from econ/tests/reference/dated_systems.R.
// Run against the web build in both hosts. Warm once, allow at most
// 16 additional WASM pages for eight more equal-size simulation batches.
export function boundedDraws(econ, memory) {
  const spec = econ.schema.get('bubble_spec.schema.json').examples[0];
  const request = { ...spec, seed: Number.MAX_SAFE_INTEGER, replications: 199 };
  econ.bubbleScan(request);
  const start = memory.buffer.byteLength;
  for (let i = 0; i < 8; i++) {
    const fit = econ.bubbleScan(request);
    if (fit.replications !== 199 || fit.seed !== Number.MAX_SAFE_INTEGER)
      throw new Error('Bubble draw count or seed did not round trip');
  }
  if (memory.buffer.byteLength > start + 1_048_576)
    throw new Error('Repeated bubble draws exceeded one MiB of extra linear memory');
  const before = memory.buffer.byteLength;
  try {
    econ.bubbleScan({ ...request, replications: 100_000_000 });
  } catch (error) {
    if (error.kind !== 'validation') throw error;
    if (memory.buffer.byteLength !== before)
      throw new Error('Rejected draw budget grew linear memory', { cause: error });
    return;
  }
  throw new Error('Oversized draw request was accepted');
}

const studies = [
  [
    [
      [1, 2],
      [2, 0],
      [3, -1],
      [2, 1],
      [0, 3],
      [-1, 1],
      [-2, 0],
      [-1, 1],
      [1, -2],
      [3, -1],
      [2, 2],
      [0, 3],
      [1, 2],
      [-1, 1],
      [-3, -1],
      [-2, -3],
      [1, -1],
      [2, 1],
      [3, 3],
      [0, 2],
      [-2, 0],
      [-1, 1],
      [0, -2],
      [2, -1],
    ],
    false,
    1.259595515590526,
    1.6794650275710512,
    1.0,
  ],
  [
    [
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
      [11, 10],
      [10, 11],
      [8, 8],
      [9, 7],
      [12, 11],
      [11, 12],
      [14, 12],
      [15, 14],
      [13, 14],
      [16, 14],
      [16, 17],
      [18, 17],
    ],
    true,
    18.960863116141898,
    18.086037586833292,
    19.0,
  ],
];

export function datedSystems(econ, equal, close, vector) {
  for (const [rows, rankOne, expected, projection, actual] of studies) {
    const names = ['output', 'orders'];
    const search = { names, lags: 2, intercept: true, horizon: 2 };
    const lags = econ.selectLags(rows.flat(), search).bic;
    equal(lags, 2);
    const model = { ...search, lags };
    let prediction, history;
    if (rankOne) {
      const system = {
        names,
        levels: rows,
        case: 'constant',
        lags,
        horizon: 2,
        rank: { fixed: { rank: 1 } },
        normalization: ['output'],
      };
      const result = econ.svec({ system, method: 'gonzalo_ng' });
      history = result.history;
      prediction = result.system.forecasts[1][0];
    } else {
      const x = rows.flat();
      const periods = Array.from({ length: 24 }, (_, i) => i + 76);
      const fit = econ.varAnalysis({ x, model, diagnostic_lags: 3 });
      prediction = fit.fit.forecasts[2];
      history = econ.shocks({
        spec: model,
        source: { estimated: { values: x, periods } },
        method: 'cholesky',
        scales: [],
        events: [],
        bands: [],
        cumulative: false,
      }).history;
      vector(history.periods, periods.slice(2));
    }
    vector(history.reconstructed, rows.slice(2).flat());
    close(prediction, expected);
    const direct = econ.structuralProjection({
      data: rows,
      names,
      lags,
      max_horizon: 1,
      bandwidth: 1,
      level: 0.95,
    });
    vector(
      direct.names.map((name) => names.indexOf(name)),
      [0, 1]
    );
    close(direct.forecasts[1][0], projection);
    const evaluation = {
      as_of: 20285,
      loss: 'squared',
      policy: 'first',
      models: ['system', 'direct'],
      schedule: [
        {
          id: '2025Q2',
          issuer: 'A',
          target: 'output',
          unit: 'index',
          scenario: 'base',
          cohort: 'all',
          slot: 'close',
          origin: 99,
          period: 101,
          origin_end: 20088,
          period_end: 20269,
          decision: 20088,
          cutoff: 20087,
        },
      ],
      actuals: [
        {
          id: 'outturn',
          issuer: 'A',
          target: 'output',
          period: 101,
          available: 20285,
          value: actual,
        },
      ],
      forecasts: [
        { schedule_id: '2025Q2', model: 'system', issued: 20087, value: prediction },
        { schedule_id: '2025Q2', model: 'direct', issued: 20087, value: direct.forecasts[1][0] },
      ],
    };
    equal(econ.forecastAccuracy({ evaluation, season: 4 }).evaluation.matched, 1);
  }
}
