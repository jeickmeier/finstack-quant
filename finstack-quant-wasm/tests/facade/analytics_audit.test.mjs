import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function dates(n) {
  return Array.from({ length: n + 1 }, (_, i) =>
    new Date(Date.UTC(2024, 0, 1 + i)).toISOString().slice(0, 10)
  );
}

function panel(values, frequency = 'daily') {
  return new analytics.Performance({
    dates: dates(values.length),
    series: [values],
    kind: 'returns',
    ticker_names: ['A'],
    frequency,
    benchmark_ticker: 'A',
  });
}

function close(actual, expected) {
  assert.ok(Math.abs(actual - expected) < 1e-12, `${actual} != ${expected}`);
}

// Worksheet values use decimal returns and 252 trading periods. Compare
// tiny/large estimates relatively so underflow and scale errors fail.
function relative(actual, expected) {
  assert.ok(Math.abs(actual - expected) < 1e-12 * Math.abs(expected), String(actual));
}

test('daily Sharpe preserves small rewards, sample risk and closing dates', () => {
  // 90-digit decimal references on binary64 inputs, annualisation 252.
  for (const [values, expected, tolerance] of [
    [[0.01, -0.01, 1e-20], 5.291502622129181e-18, 2e-32],
    [[-0.01, 0.01, -1e-20], -5.291502622129181e-18, 2e-32],
    [[0.01, -0.01, 0], 0, 0],
    [[0, Number.MIN_VALUE], 11.224972160321824, 4e-14],
    [[0, -Number.MIN_VALUE], -11.224972160321824, 4e-14],
  ]) {
    const perf = new analytics.Performance({
      dates: ['2024-12-31', ...['2025-01-02', '2025-01-03', '2025-01-06'].slice(-values.length)],
      series: [values],
      kind: 'returns',
      ticker_names: ['A'],
      frequency: 'daily',
      benchmark_ticker: 'A',
    });
    const rolling = perf.rollingSharpe(0, values.length, 0);
    assert.deepEqual(rolling.dates, ['2025-01-06']);
    for (const actual of [analytics.sharpe(values, 0, 252), perf.sharpe(0)[0], rolling.values[0]]) {
      assert.ok(Math.abs(actual - expected) <= tolerance, String(actual));
    }
    perf.free();
  }
});

test('annualized risk rounds to eleven subnormal units and zero risk retains its sign', () => {
  for (const values of [
    [0, Number.MIN_VALUE],
    [0, -Number.MIN_VALUE],
  ]) {
    const perf = panel(values);
    assert.equal(analytics.volatility(values, 252), 5.4e-323);
    assert.equal(perf.volatility(true)[0], 5.4e-323);
    assert.equal(perf.rollingVolatility(0, 2).values[0], 5.4e-323);
    perf.free();
  }
  for (const [level, expected] of [
    [0.01, Infinity],
    [-0.01, -Infinity],
    [0, NaN],
  ]) {
    const perf = panel([level, level]);
    assert.equal(perf.rollingSharpe(0, 2, 0).values[0], expected);
    perf.free();
  }
});

test('tail metrics retain exact empirical probability mass', () => {
  const values = [-0.2, ...Array(99).fill(0)];
  close(panel(values).expectedShortfall(0.95)[0], -0.04);
  values[1] = 0.25;
  close(panel(values).cdar(0.95)[0], -0.04);
  close(panel([-0.2, -0.1, 0.1, 0.2]).expectedShortfall(0.625)[0], -0.16666666666666666);
});

test('invalid scalar domains throw while insufficient history stays unavailable', () => {
  assert.throws(() => analytics.maxDrawdown([NaN, -0.2]));
  assert.throws(() => analytics.sortino([NaN, 0.01], 0, 252));
  assert.throws(() => analytics.sharpe([0, 0], NaN, 252));
  assert.ok(Number.isNaN(analytics.sharpe([0.01], 0, 252)));
  assert.ok(Number.isNaN(panel([0.01]).sharpe(0)[0]));
  assert.deepEqual(Array.from(panel([0.01, 0.02]).rollingSharpe(0, 1, 0).values), [NaN, NaN]);
});

test('zero drawdown has undefined zero reward and signed infinite nonzero reward', () => {
  for (const metric of ['calmar', 'martinRatio']) {
    assert.ok(Number.isNaN(panel([0, 0, 0])[metric](0)[0]));
    assert.equal(panel([0.01, 0.01, 0.01])[metric](0)[0], Infinity);
  }
  for (const metric of ['martinRatio', 'burkeRatio', 'painRatio']) {
    assert.throws(() => panel([0.01, 0.01])[metric](NaN));
  }
});

test('extreme wealth preserves annualized growth and relative drawdowns', () => {
  for (const [grid, values, expected] of [
    [
      Array.from({ length: 21 }, (_, i) => `${2000 + i}-01-01`),
      Array(20).fill(-0.9),
      -0.8998422723804015,
    ],
    [['2020-01-01', '2021-01-01', '2022-01-01'], [1e200, 1e200], 5.326012590769744e199],
  ]) {
    const perf = new analytics.Performance({
      dates: grid,
      series: [values],
      kind: 'returns',
      ticker_names: ['A'],
      frequency: 'annual',
    });
    const result = perf.cagr()[0];
    assert.ok(Number.isFinite(result));
    relative(result, expected);
  }
  for (const values of [Array(20).fill(-0.9), Array(4).fill(1e300)]) {
    const perf = new analytics.Performance({
      dates: dates(values.length),
      series: [values, values],
      kind: 'returns',
      ticker_names: ['BENCH', 'A'],
      benchmark_ticker: 'BENCH',
    });
    const relativeSeries = perf.cumulativeReturnsOutperformance();
    assert.equal(relativeSeries.length, 2);
    for (const series of relativeSeries) {
      assert.equal(series.length, values.length);
      assert.ok(Array.from(series).every((value) => value === 0));
    }
  }
  const perf = panel([1e300, 1e300, -0.5, 0]);
  const paths = perf.getDrawdownSeries();
  assert.equal(paths.length, 1);
  assert.equal(paths[0].length, 4);
  Array.from(paths[0]).forEach((value, i) => close(value, [0, 0, -0.5, -0.5][i]));
  close(perf.maxDrawdown()[0], -0.5);
  close(perf.drawdownDetails(0, 5)[0].max_drawdown, -0.5);
  relative(panel([1e-18, 1e-18]).cumulativeReturns()[0][1], 2e-18);
  const nearWipeout = -0.9999999999999999;
  const mean = panel([nearWipeout, ...Array(7).fill(0)]).geometricMean()[0];
  assert.ok(mean > -1);
  close(mean, -0.9898684409792889);
});

test('lookback returns accept the maximum calendar date', () => {
  const perf = new analytics.Performance({
    dates: ['9999-12-30', '9999-12-31'],
    series: [[100, 110]],
    kind: 'prices',
    ticker_names: ['A'],
  });
  const lookback = perf.lookbackReturns('9999-12-31');
  for (const values of [lookback.mtd, lookback.qtd, lookback.ytd, lookback.fytd])
    close(values[0], 0.1);
});

test('rolling returns preserve tiny windows after a positive outlier leaves', () => {
  const values = [0.1, 1e-18, -1e-18, 1e-18, -1e-18];
  // Three-period gross products round to these decimal returns.
  for (const [window, expected] of [
    [1, [0.1, 1e-18, -1e-18, 1e-18, -1e-18]],
    [3, [0.1, 1e-18, -1e-18]],
  ]) {
    const rolling = panel(values).rollingReturns(0, window);
    assert.deepEqual(rolling.dates, dates(values.length).slice(window));
    assert.equal(rolling.value_column, 'return');
    assert.equal(rolling.values.length, expected.length);
    expected.forEach((value, i) => relative(rolling.values[i], value));
  }
});

test('multi-factor extremes return finite statistics or a JavaScript error', () => {
  // Symmetric OLS design, residual sum of squares 4.8e400 with three degrees of freedom.
  const factors = [[-0.2, -0.1, 0, 0.1, 0.2]];
  const fit = panel([3e200, 1e200, 3e200, 1e200, 3e200]).multiFactorGreeks(0, factors, 0);
  assert.ok(Math.abs(fit.alpha - 5.544e202) < 1e188);
  assert.ok(Math.abs(fit.betas[0]) < 1e188);
  close(fit.r_squared, 0);
  close(fit.adjusted_r_squared, -0.3333333333333333);
  assert.ok(Math.abs(fit.residual_vol - 2.0079840636817815e201) < 1e188);
  for (const [values, factorValues] of [
    [Array(5).fill(1e307), factors],
    [[2e199, 4e199, 6e199, 8e199, 1e200], [[2e-151, 4e-151, 6e-151, 8e-151, 1e-150]]],
  ]) {
    assert.throws(
      () => panel(values).multiFactorGreeks(0, factorValues, 0),
      (error) => {
        assert.equal(error instanceof WebAssembly.RuntimeError, false);
        assert.match(String(error), /finite/);
        return true;
      }
    );
  }
});

test('rolling Sortino preserves small returns after a positive outlier leaves', () => {
  // Full-window downside RMS. No downside in the initial all-positive windows.
  for (const [values, expected] of [
    [
      [0.1, 1e-12, -1e-12, 1e-12, -1e-12, 1e-12],
      [916515138991.168, 9.16515138991168, -6.48074069840786, 9.16515138991168],
    ],
    [
      [0.1, 1e-12, 1e-12, -1e-12, 1e-12, -1e-12],
      [Infinity, 9.16515138991168, 9.16515138991168, -6.48074069840786],
    ],
    [
      [0.1, 1e-18, -1e-18, 1e-18, -1e-18, 1e-18],
      [9.16515138991168e17, 9.16515138991168, -6.48074069840786, 9.16515138991168],
    ],
    [
      [0.1, 1e-18, 1e-18, -1e-18, 1e-18, -1e-18],
      [Infinity, 9.16515138991168, 9.16515138991168, -6.48074069840786],
    ],
  ]) {
    const rolling = panel(values).rollingSortino(0, 3, 0);
    assert.deepEqual(rolling.dates, dates(values.length).slice(3));
    assert.equal(rolling.value_column, 'sortino');
    assert.equal(rolling.values.length, values.length - 2);
    expected.forEach((value, i) => {
      if (value === Infinity) assert.equal(rolling.values[i], Infinity);
      else relative(rolling.values[i], value);
    });
  }
});

test('integer arguments reject truncation, wrapping and non-finite values', () => {
  const perf = panel([0.01, -0.02, 0.03]);
  for (const bad of [0.9, -1, NaN, Infinity, 4294967296]) {
    for (const call of [
      () => perf.getReturnsForTicker(bad),
      () => perf.getActiveDatesForTicker(bad),
      () => perf.rollingReturns(0, bad),
      () => perf.rollingSharpe(0, bad, 0),
      () => perf.rollingSortino(0, bad, 0),
      () => perf.rollingVolatility(0, bad),
      () => perf.rollingGreeks(0, bad, 0),
      () => perf.drawdownDetails(0, bad),
      () => perf.sterlingRatio(0, bad),
      () => perf.periodStats(bad, 'daily'),
    ])
      assert.throws(call, (error) => error instanceof TypeError && error.kind === 'invalid_type');
  }
  assert.deepEqual(Array.from(perf.getReturnsForTicker(0)), [0.01, -0.02, 0.03]);
  assert.throws(() => perf.rollingReturns(0, 0), /at least 1/);
});

test('duplicate ticker labels and unrepresentable price returns are rejected', () => {
  assert.throws(
    () =>
      new analytics.Performance({
        dates: dates(2),
        series: [
          [0.01, 0.02],
          [0.03, 0.04],
        ],
        kind: 'returns',
        ticker_names: ['A', 'A'],
      }),
    /duplicate ticker/
  );
  assert.throws(
    () =>
      new analytics.Performance({
        dates: dates(1),
        series: [[1e-300, 1e300]],
        kind: 'prices',
        ticker_names: ['A'],
      }),
    /representable/
  );
});

test('drawdown dates, cash basis, Kelly and undefined factor statistics agree with Rust', () => {
  const perf = new analytics.Performance({
    dates: dates(2),
    series: [[100, 90, 100]],
    kind: 'prices',
    ticker_names: ['A'],
  });
  const episode = perf.drawdownDetails(0, 5)[0];
  assert.equal(episode.duration_days, 2);
  assert.equal(Object.hasOwn(episode, 'truncated_at_start'), false);
  close(panel([0.01, -0.02, 0.03, 0.01], 'monthly').mSquared(0.12)[0], 0.09);
  close(panel([0.02, 0.02, -0.01, 0]).periodStats(0, 'daily').kelly_risk_fraction, 0.5);
  for (const n of [5, 29, 57, 58]) {
    const fit = panel(Array(n).fill(0.01)).multiFactorGreeks(
      0,
      [Array.from({ length: n }, (_, i) => 0.001 * i)],
      0
    );
    assert.ok(Number.isNaN(fit.r_squared));
    assert.ok(Number.isNaN(fit.adjusted_r_squared));
  }
});

test('beta confidence intervals use the actual sample degrees of freedom', () => {
  const benchmark = [
    -0.02, -0.019, -0.018, -0.017, -0.016, -0.015, -0.014, -0.013, -0.012, -0.011, -0.01, -0.009,
    -0.008, -0.007, -0.006, -0.005, -0.004, -0.003, -0.002, -0.001, 0.0, 0.001, 0.002, 0.003, 0.004,
    0.005, 0.006, 0.007, 0.008, 0.009, 0.01, 0.011, 0.012, 0.013, 0.014, 0.015, 0.016, 0.017, 0.018,
    0.019, 0.02, 0.021,
  ];
  const fund = [
    -0.026, -0.0281, -0.0232, -0.0253, -0.0204, -0.0225, -0.0176, -0.0197, -0.0148, -0.0169, -0.012,
    -0.0141, -0.0092, -0.0113, -0.0064, -0.0085, -0.0036, -0.0057, -0.0008, -0.0029, 0.002, -0.0001,
    0.0048, 0.0027, 0.0076, 0.0055, 0.0104, 0.0083, 0.0132, 0.0111, 0.016, 0.0139, 0.0188, 0.0167,
    0.0216, 0.0195, 0.0244, 0.0223, 0.0272, 0.0251, 0.03, 0.0279,
  ];
  const perf = new analytics.Performance({
    dates: dates(42),
    series: [fund, benchmark],
    kind: 'returns',
    ticker_names: ['FUND', 'BENCH'],
    benchmark_ticker: 'BENCH',
  });
  const result = perf.beta()[0];
  // Independent least squares with intercept. Student 97.5% critical value
  // 2.0210753903062733 at 40 df. Endpoint tolerance allows quantile rounding.
  close(result.beta, 1.3940442427680084);
  close(result.std_err, 0.022808813684495863);
  assert.ok(Math.abs(result.ci_lower - 1.3479459107481928) < 2e-11);
  assert.ok(Math.abs(result.ci_upper - 1.440142574787824) < 2e-11);
  perf.free();
});

test('constrained and multi-factor regressions preserve zero loadings under extreme scaling', () => {
  const fSubnormal = analytics.constrainedLeastSquares(
    [1, 1e-320, 1, 2e-320, 1, 3e-320],
    2,
    [1e-320, 4e-320, 2e-320],
    [1, 0, 0]
  );
  assert.equal(fSubnormal[0], 0);
  close(fSubnormal[1], 1);

  const fLarge = analytics.constrainedLeastSquares(
    [1e308, 1, 1e308, 2, 1e308, 3],
    2,
    [0.01, 0.04, 0.02],
    [1, 0, 0]
  );
  assert.equal(fLarge[0], 0);
  close(fLarge[1], 0.01);

  const fit = analytics.multiFactorGreeks(
    [2e-320, 1e-320, 2e-320, 5e-320],
    [[1e-320, 2e-320, 3e-320, 4e-320]],
    1,
    'excess'
  );
  assert.equal(fit.alpha, 0);
  close(fit.betas[0], 1);
  close(fit.r_squared, 0.5555555555555556);

  assert.throws(
    () =>
      analytics.constrainedLeastSquares(
        [1e-305, 0, 1e-305, 0, 0, 1e308],
        2,
        [1e-305, 3e-305, 1e-320],
        [1, 0, 0]
      ),
    /underflowed/
  );
});

test('opposing returns leave a loss of 2^-110 before and after restoration', () => {
  const perf = panel([-2.7755575615628914e-17, 2.7755575615628914e-17, 0]);
  const restored = analytics.Performance.fromJson(perf.toJson());
  for (const source of [perf, restored]) {
    assert.deepEqual(
      Array.from(source.getDrawdownSeries()[0]),
      [-2.7755575615628914e-17, -7.703719777548943e-34, -7.703719777548943e-34]
    );
    assert.equal(source.drawdownDetails(0, 1)[0].end, null);
    source.free();
  }
});

test('a price back at its peak ends the drawdown, also after a JSON round trip', () => {
  const prices = [100, 96, 100, 90, 100, 86, 100, 105];
  const panel = new analytics.Performance({
    dates: prices.map((_, day) => `2024-01-0${day + 1}`),
    series: [prices],
    kind: 'prices',
    ticker_names: ['A'],
    frequency: 'daily',
  });
  const restored = analytics.Performance.fromJson(panel.toJson());
  for (const source of [panel, restored]) {
    assert.deepEqual(Array.from(source.getDrawdownSeries()[0]), [-0.04, 0, -0.1, 0, -0.14, 0, 0]);
    assert.deepEqual(source.maxDrawdownDuration(), [2]);
  }
  const state = JSON.parse(panel.toJson());
  assert.deepEqual(state.prices, [prices]);
  state.prices[0][1] = 97;
  assert.throws(
    () => analytics.Performance.fromJson(JSON.stringify(state)),
    (error) => error.name === 'FinstackError' && /do not reproduce/.test(error.message)
  );
  panel.free();
  restored.free();
});
