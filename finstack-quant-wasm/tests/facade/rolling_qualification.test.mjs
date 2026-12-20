import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { analytics } from '../../index.js';
import {
  evictionCases,
  seedCases,
  checkPanel,
  checkSeries,
  digest,
  matchesRisk,
  number,
  panelSpec,
  withinRiskLimit,
  wordValue,
} from './_rolling_helpers.mjs';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const cases = evictionCases();
test('exact threshold equality for decimal limits unreachable by binary64 subtraction', () => {
  assert.equal(withinRiskLimit(1n, 10n ** 12n, 10n ** 12n, 1), false);
  assert.equal(withinRiskLimit(3n, 10n ** 11n, 10n ** 14n, 0.001), false);
  assert.equal(withinRiskLimit(4n, 10n ** 15n, 10n ** 32n, 1e-17), false);
  assert.equal(withinRiskLimit(2n, 10n ** 15n, 10n ** 32n, 1e-17, true), true);
});
test('rolling admission uses exact decimal limits, class, sign and every registered boundary', () => {
  const raw = readFileSync(
    new URL('../../../finstack-quant/test-utils/tests/data/risk_comparisons.json', import.meta.url)
  );
  assert.equal(digest(raw), '5da6ad9dcd0afd58637be527c5e067f70592ce0bdd658c5e30b8b56684a798db');
  const vectors = JSON.parse(raw);
  assert.equal(vectors.version, 1);
  assert.deepEqual(Object.values(vectors.thresholds).map(wordValue), [1e-12, 0.01, 1e16]);
  assert.equal(vectors.cases.length, 114);
  assert.equal(new Set(vectors.cases.map((v) => v.id)).size, 114);
  for (const { id, actual, expected, mode, accept } of vectors.cases) {
    assert.ok(['standard', 'w3_tiny'].includes(mode));
    assert.equal(
      matchesRisk(wordValue(actual), wordValue(expected), mode === 'w3_tiny'),
      accept,
      id
    );
  }
  for (const x of [null, undefined, '0', 'nan', false, {}, []]) {
    assert.equal(matchesRisk(x, x), false);
    assert.equal(matchesRisk(x, 0), false);
    assert.equal(matchesRisk(0, x), false);
  }
  for (const x of ['', 'NaN', '-Infinity', '1x', ' 1', '1e999', '0xabcdef', false, null])
    assert.throws(() => number(x), assert.AssertionError);
  for (const x of [null, 1, '0', '7FF0000000000000', '000000000000000g', '00000000000000000'])
    assert.throws(() => wordValue(x), assert.AssertionError);
});
const pair = cases.find((c) => c.name === 'w4_pair');
const alone = cases.find((c) => c.name === 'w4_alone');
const delayed = {
  ...alone,
  name: 'active',
  grid: pair.grid,
  ticker: 1,
  labels: ['BENCH', 'µ-growth'],
  series: [pair.series[0], [null, ...alone.series[0]]],
};
const overlong = { ...pair, name: 'overlong', width: 6, dates: [], sharpe: [], volatility: [] };
for (const c of [...cases, ...seedCases(), delayed, overlong]) {
  test(`complete dated results outlive the rolling panel, ${c.name}`, () => {
    const panel = new analytics.Performance(panelSpec(c));
    let ratio, vol;
    try {
      checkPanel(panel, c);
      ratio = panel.rollingSharpe(c.ticker, c.width, c.cash);
      vol = panel.rollingVolatility(c.ticker, c.width);
      if (c.name === 'w3_tiny')
        assert.ok(matchesRisk(analytics.sharpe(c.series[0], 0, 252), 5.291502622129181e-18, true));
    } finally {
      panel.free();
    }
    assert.ok(ratio.values instanceof Float64Array);
    assert.ok(vol.values instanceof Float64Array);
    checkSeries(ratio, c, 'sharpe');
    checkSeries(vol, c, 'volatility');
  });
}
test('preserve negative zero in f64 observations and ordinary integer indices on restore', () => {
  const panel = new analytics.Performance({ ...panelSpec(pair), series: [[-0, 0, -0, 0, -0]] });
  const wire = JSON.parse(panel.toJson());
  panel.free();
  assert.deepEqual(wire.returns, [[-0, 0, -0, 0, -0]]);
  wire.return_spans[0].start = -0;
  const restored = analytics.Performance.fromJson(wire);
  try {
    const roundTrip = JSON.parse(restored.toJson());
    assert.deepEqual(roundTrip.returns, [[-0, 0, -0, 0, -0]]);
    assert.equal(roundTrip.return_spans[0].start, 0);
  } finally {
    restored.free();
  }
});
test('explicit frequencies and a terminal wipeout on the Rust reference worksheet', () => {
  const sheet = readFileSync(
    new URL('../../../finstack-quant/analytics/tests/data/rolling_frequency.csv', import.meta.url),
    'utf8'
  )
    .trimEnd()
    .split('\n')
    .slice(1);
  assert.equal(sheet.length, 7);
  for (const row of sheet) {
    const [frequency, first, second, r, s, v] = row.split(',');
    const p = new analytics.Performance({
      ...panelSpec(pair),
      frequency,
      dates: ['2024-01-01', first, second],
      series: [[0, number(r)]],
    });
    const ref = {
      name: 'frequency',
      dates: [second],
      sharpe: [number(s)],
      volatility: [number(v)],
    };
    try {
      checkSeries(p.rollingSharpe(0, 2, 0), ref, 'sharpe');
      checkSeries(p.rollingVolatility(0, 2), ref, 'volatility');
    } finally {
      p.free();
    }
  }
});
test('rolling validation order and host type errors', () => {
  const spec = panelSpec(pair);
  const p = new analytics.Performance({ ...spec, frequency: null });
  const valid = new analytics.Performance(spec);
  const rejected = (message) => ({ name: 'FinstackError', kind: 'validation', message });
  try {
    for (const [i, w, message] of [
      [1, 0, /ticker_idx/],
      [0, 0, /rolling window/],
      [0, 6, /frequency/],
    ]) {
      assert.throws(() => p.rollingSharpe(i, w, -1), rejected(message));
      assert.throws(() => p.rollingVolatility(i, w), rejected(message));
    }
    assert.throws(() => valid.rollingSharpe(0, 4), {
      name: 'TypeError',
      kind: 'invalid_type',
      message: /riskFreeRate/,
    });
    assert.throws(() => valid.rollingSharpe(0, 6, -1), rejected(/annual-effective cash/));
    assert.throws(
      () => new analytics.Performance({ ...spec, series: [[0, -1, 0, 0, 0]] }),
      rejected(/wipeout/)
    );
    assert.throws(() => new analytics.Performance({ ...spec, series: [[0, NaN, 0, 0, 0]] }), {
      name: 'TypeError',
      kind: 'invalid_type',
      message: /NaN/,
    });
    assert.throws(
      () =>
        new analytics.Performance({
          ...spec,
          dates: [spec.dates[0], spec.dates[1], ...spec.dates.slice(1, -1)],
        }),
      rejected(/date/)
    );
  } finally {
    p.free();
    valid.free();
  }
});

const invalid = (message) => ({ name: 'FinstackError', kind: 'validation', message });
const wrongType = (message) => ({ name: 'TypeError', kind: 'invalid_type', message });
const zeros = {
  kind: 'returns',
  frequency: 'annual',
  ticker_names: ['µ', '007'],
  benchmark_ticker: '007',
  dates: ['2024-01-01', '2024-01-02', '2024-01-03', '2024-01-04', '2024-01-05'],
  series: [
    [-0, -0, 0, 0],
    [null, -0, 0, null],
  ],
};
test('annual cash grid, both zero signs, staggered spans and owned results', () => {
  const p = new analytics.Performance(zeros);
  let excess, aligned, vol, ratio;
  try {
    assert.deepEqual(p.getActiveDates(), zeros.dates.slice(1));
    assert.deepEqual(p.getTickerNames(), ['µ', '007']);
    assert.equal(p.getTickerIndex('007'), 1);
    assert.equal(p.getTickerIndex('µ'), 0);
    assert.throws(() => p.getTickerIndex('missing'), {
      name: 'FinstackError',
      kind: 'not_found',
      message: /missing/,
    });
    assert.deepEqual(p.getReturnsForTicker(0), Float64Array.of(-0, -0, 0, 0));
    assert.deepEqual(p.getReturnsForTicker(1), Float64Array.of(-0, 0));
    const wire = JSON.parse(p.toJson());
    assert.deepEqual(wire.return_spans, [
      { start: 0, end: 4 },
      { start: 1, end: 3 },
    ]);
    assert.equal(wire.benchmark_idx, 1);
    const rf = Float64Array.of(NaN, 0, -0, 0, -0, Infinity).subarray(1, 5);
    excess = p.excessReturns(rf);
    aligned = p.excessReturns([-0.125, 0.125, -0.25, 0.25]);
    vol = p.volatility(true);
    ratio = p.rollingSharpe(1, 2, 0);
    assert.deepEqual(p.sharpe(0), Float64Array.of(NaN, NaN));
    assert.deepEqual(p.sharpe(0.125), Float64Array.of(-Infinity, -Infinity));
    assert.deepEqual(p.sharpe(-0.125), Float64Array.of(Infinity, Infinity));
    assert.throws(
      () => analytics.Performance.fromJson({ ...wire, returns: [[0], [0]] }),
      invalid(/row 0.*return span/)
    );
    assert.throws(() => analytics.Performance.fromJson('{'), invalid(/json:/));
  } finally {
    p.free();
  }
  assert.deepEqual(excess, [Float64Array.of(-0, 0, 0, 0), Float64Array.of(0, 0)]);
  assert.deepEqual(aligned, [
    Float64Array.of(0.125, -0.125, 0.25, -0.25),
    Float64Array.of(-0.125, 0.25),
  ]);
  assert.deepEqual(vol, Float64Array.of(0, 0));
  assert.deepEqual(ratio, {
    value_column: 'sharpe',
    dates: ['2024-01-04'],
    values: Float64Array.of(NaN),
  });
});

test('numeric arrays and typed views preserve offset, width and adjacent raw observations', () => {
  const xs = alone.series[0];
  for (const input of [
    xs,
    Float64Array.of(NaN, ...xs, Infinity).subarray(1, 5),
    Float32Array.from(xs),
  ]) {
    assert.ok(matchesRisk(analytics.sharpe(input, 0, 252), alone.sharpe[0]));
    assert.ok(matchesRisk(analytics.volatility(input, 252), alone.volatility[0]));
  }
  const view = Float64Array.of(NaN, -0, 0, 5e-324, 1e-323, Infinity).subarray(1, 5);
  const p = new analytics.Performance({ ...zeros, series: [view, new Int32Array(4)] });
  try {
    assert.deepEqual(p.getReturnsForTicker(0), Float64Array.of(-0, 0, 5e-324, 1e-323));
    assert.deepEqual(p.getReturnsForTicker(1), new Float64Array(4));
  } finally {
    p.free();
  }
  for (const input of [
    Array(4),
    [undefined, 0, 0, 0],
    [null, 0, 0, 0],
    ['1', 0, 0, 0],
    [true, 0, 0, 0],
    new BigInt64Array(4),
  ]) {
    assert.throws(() => analytics.sharpe(input, 0, 252), wrongType(/returns\[0\]/));
    assert.throws(() => analytics.volatility(input, 252), wrongType(/returns\[0\]/));
  }
  for (const input of [Array(4), [undefined, 0, 0, 0], new BigInt64Array(4)])
    assert.throws(
      () => new analytics.Performance({ ...zeros, series: [input, zeros.series[1]] }),
      wrongType(/series\[0\]\[0\]/)
    );
  for (const x of ['1', true])
    assert.throws(
      () => new analytics.Performance({ ...zeros, series: [[x, 0, 0, 0], zeros.series[1]] }),
      invalid(/invalid type.*expected f64/)
    );
  for (const x of [NaN, Infinity, -Infinity]) {
    const input = [x, 0, 0, 0];
    assert.throws(() => analytics.volatility(input, 1), invalid(/return 0 must be finite/));
    assert.throws(() => analytics.sharpe(input, 0, 1), invalid(/return 0 must be finite/));
    assert.throws(
      () => new analytics.Performance({ ...zeros, series: [input, zeros.series[1]] }),
      wrongType(/series\[0\]\[0\].*JSON/)
    );
  }
});

test('wasm32 integer conversion precedes Rust rolling validation', () => {
  const p = new analytics.Performance(zeros);
  try {
    for (const call of [(i, w) => p.rollingVolatility(i, w), (i, w) => p.rollingSharpe(i, w, 0)]) {
      for (const x of [-1, 1.25, true, 2 ** 32, 2 ** 53 - 1, 2 ** 53]) {
        assert.throws(() => call(x, 1), wrongType(/tickerIdx/));
        assert.throws(() => call(0, x), wrongType(/window/));
      }
      assert.throws(() => call(2 ** 32 - 1, 0), invalid(/ticker_idx 4294967295/));
      assert.throws(() => call(-0, -0), invalid(/rolling window/));
      const empty = call(-0, 2 ** 32 - 1);
      assert.deepEqual(empty.dates, []);
      assert.deepEqual(empty.values, new Float64Array());
    }
  } finally {
    p.free();
  }
});

test('factor, confidence, history, annual cash, frequency and grid precedence', () => {
  const p = new analytics.Performance(zeros);
  const absent = new analytics.Performance({ ...zeros, frequency: null });
  try {
    for (const x of [0, -1, NaN, Infinity, -Infinity]) {
      assert.throws(() => analytics.volatility([-1, 0], x), invalid(/observation frequency/));
      assert.throws(() => analytics.sharpe([-1, 0], 0, x), invalid(/observation frequency/));
    }
    for (const x of [-1, -2, NaN, Infinity, -Infinity]) {
      assert.throws(() => analytics.sharpe([-1, 0], x, 0), invalid(/annual-effective cash/));
      assert.throws(() => absent.sharpe(x), invalid(/annual-effective cash/));
      assert.throws(() => p.excessReturns([0, 0, 0, x]), invalid(/annual-effective cash/));
      assert.throws(() => p.rollingSharpe(0, 99, x), invalid(/annual-effective cash/));
    }
    for (const x of [undefined, null, true, '1']) {
      assert.throws(() => analytics.volatility([0, 0], x), wrongType(/periodsPerYear/));
      assert.throws(() => analytics.sharpe([0, 0], x, 252), wrongType(/riskFreeRate/));
      assert.throws(() => p.sharpe(x), wrongType(/riskFreeRate/));
    }
    for (const x of [0.5, 1, NaN, Infinity, -Infinity])
      assert.throws(() => p.modifiedSharpe(0, x), invalid(/confidence/));
    const xs = [0, 0.125, 0, -0.125],
      factors = [[0, 0, 0.125, -0.125]];
    assert.throws(
      () => analytics.multiFactorGreeks(xs, factors, 252, 'excess', 0.02),
      invalid(/excess responses do not accept/)
    );
    assert.throws(
      () => analytics.multiFactorGreeks(xs, factors, 252, 'total'),
      invalid(/total responses require/)
    );
    assert.throws(() => p.excessReturns([-1]), invalid(/row 1.*rf.len.*grid length 4/));
    assert.throws(() => absent.excessReturns([-1]), invalid(/explicit observation frequency/));
    assert.throws(() => absent.sharpe(0), invalid(/explicit observation frequency/));
    assert.throws(() => absent.volatility(true), invalid(/explicit observation frequency/));
    assert.throws(() => p.volatility(), wrongType(/annualize/));
    assert.deepEqual(absent.volatility(false), Float64Array.of(0, 0));
  } finally {
    p.free();
    absent.free();
  }
});

test('staggered prices, terminal loss and invalid physical panel locations', () => {
  const prices = {
    ...zeros,
    kind: 'prices',
    series: [
      [null, 2, 1, 1, null],
      [1, 1, 1, 1, 0],
    ],
  };
  const p = new analytics.Performance(prices);
  try {
    assert.deepEqual(p.getReturnsForTicker(0), Float64Array.of(-0.5, 0));
    assert.deepEqual(p.getReturnsForTicker(1), Float64Array.of(0, 0, 0, -1));
    assert.deepEqual(JSON.parse(p.toJson()).return_spans, [
      { start: 1, end: 3 },
      { start: 0, end: 4 },
    ]);
    assert.equal(p.volatility(false)[1], 0.5);
    assert.equal(p.sharpe(0)[1], -0.5);
  } finally {
    p.free();
  }
  for (const x of [-1, 0, null]) {
    assert.throws(
      () => new analytics.Performance({ ...prices, series: [[1, x, 1, 1, 1], prices.series[1]] }),
      invalid(/µ.*row 1.*price/)
    );
  }
  for (const [spec, message] of [
    [{ ...zeros, series: [[0, null, 0, 0], zeros.series[1]] }, /µ.*row 1/],
    [{ ...zeros, series: [Array(4).fill(null), zeros.series[1]] }, /µ.*row 0.*no observations/],
    [{ ...prices, series: [Array(5).fill(null), prices.series[1]] }, /µ.*row 0.*no observations/],
    [{ ...zeros, dates: zeros.dates.toReversed() }, /row 1.*dates not strictly ascending/],
    [{ ...zeros, dates: zeros.dates.slice(1) }, /row 4.*valuation-grid length/],
  ])
    assert.throws(() => new analytics.Performance(spec), invalid(message));
});

test('the last of 3,000 columns fails atomically and accepts a terminal wipeout', () => {
  const labels = Array.from({ length: 3000 }, (_, i) => `T${i}`);
  const panel = (last) =>
    new analytics.Performance({
      ...zeros,
      ticker_names: labels,
      benchmark_ticker: 'T0',
      series: [...Array.from({ length: 2999 }, () => [0, 0, 0, 0]), last],
    });
  assert.throws(() => panel([0, 0, -1, 0]), invalid(/T2999.*row 2.*wipeout/));
  const p = panel([0, 0, 5e-324, 0]);
  try {
    assert.throws(() => p.volatility(true), {
      name: 'FinstackError',
      kind: 'computation',
      message: /sample projection outside/,
    });
    assert.deepEqual(p.sharpe(0), Float64Array.of(...Array(2999).fill(NaN), 0.5));
  } finally {
    p.free();
  }
  const valid = panel([0, 0, 0, -1]);
  try {
    assert.deepEqual(valid.getTickerNames(), labels);
    assert.deepEqual(valid.sharpe(0), Float64Array.of(...Array(2999).fill(NaN), -0.5));
    assert.deepEqual(valid.volatility(true), Float64Array.of(...Array(2999).fill(0), 0.5));
  } finally {
    valid.free();
  }
});

test('ragged closes, paired benchmark alignment and empty active spans after restore', () => {
  const p = new analytics.Performance({
    ...zeros,
    ticker_names: ['µ-growth', '0'],
    benchmark_ticker: '0',
    series: [
      [null, -0, 0.125, null],
      [0, 0.125, null, null],
    ],
  });
  let wire;
  try {
    wire = p.toJson();
  } finally {
    p.free();
  }
  const restored = analytics.Performance.fromJson(wire);
  try {
    assert.deepEqual(restored.getReturnsForTicker(0), Float64Array.of(-0, 0.125));
    assert.deepEqual(restored.getReturnsForTicker(1), Float64Array.of(0, 0.125));
    assert.equal(restored.getBenchmarkIdx(), 1);
    assert.deepEqual(restored.getPairedDates(0, 1), ['2024-01-03']);
    assert.deepEqual(restored.excessReturns([0.125, 0, 0.125, 0.25]), [
      Float64Array.of(-0, 0),
      Float64Array.of(-0.125, 0.125),
    ]);
    assert.throws(() => restored.excessReturns([0, 0, 0, -1]), invalid(/annual-effective cash/));
    const greek = restored.greeks(0)[0];
    assert.deepEqual(greek, {
      n_obs: 1,
      alpha: NaN,
      beta: NaN,
      r_squared: NaN,
      adjusted_r_squared: NaN,
    });
    assert.deepEqual(restored.rollingGreeks(0, 2, 0), {
      dates: [],
      alphas: new Float64Array(),
      betas: new Float64Array(),
    });
    // The annual two-point sample is the annual row of rolling_frequency.csv.
    for (const [i, close] of ['2024-01-04', '2024-01-03'].entries()) {
      const ref = {
        name: 'annual',
        dates: [close],
        sharpe: [0.7071067811865476],
        volatility: [0.08838834764831845],
      };
      checkSeries(restored.rollingSharpe(i, 2, 0), ref, 'sharpe');
      checkSeries(restored.rollingVolatility(i, 2), ref, 'volatility');
    }
  } finally {
    restored.free();
  }
  const document = JSON.parse(wire);
  const empty = analytics.Performance.fromJson({ ...document, start_idx: 3, end_idx: 4 });
  try {
    assert.deepEqual(empty.getActiveDates(), ['2024-01-05']);
    assert.deepEqual(empty.excessReturns([0]), [new Float64Array(), new Float64Array()]);
    assert.deepEqual(empty.sharpe(0), Float64Array.of(NaN, NaN));
    assert.deepEqual(empty.volatility(true), Float64Array.of(NaN, NaN));
    for (const i of [0, 1]) {
      assert.deepEqual(empty.getActiveDatesForTicker(i), []);
      assert.deepEqual(empty.getReturnsForTicker(i), new Float64Array());
      for (const series of [empty.rollingSharpe(i, 1, 0), empty.rollingVolatility(i, 1)]) {
        assert.deepEqual(series.dates, []);
        assert.deepEqual(series.values, new Float64Array());
      }
    }
  } finally {
    empty.free();
  }
  for (const token of ['NaN', '"nan"', 'Infinity', '-Infinity', 'null'])
    assert.throws(
      () => analytics.Performance.fromJson(wire.replace('0.125', token)),
      invalid(/json:/)
    );
  assert.throws(
    () => analytics.Performance.fromJson({ ...document, benchmark_idx: 2 }),
    invalid(/row 2.*benchmark index/)
  );
  assert.throws(
    () =>
      analytics.Performance.fromJson({
        ...document,
        returns: [
          [0, -1.25],
          [0, 0.125],
        ],
      }),
    invalid(/µ-growth.*row 2/)
  );
});
