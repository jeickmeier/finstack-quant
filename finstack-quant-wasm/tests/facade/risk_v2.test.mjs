import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { analytics } from '../../index.js';
import {
  checkPanel,
  checkSeries,
  dates,
  fixture,
  history,
  manifest,
  matchesRisk,
  number,
  panelSpec,
  wordValue,
} from './_rolling_helpers.mjs';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function sheet(name) {
  const result = JSON.parse(fixture(`${name}_v2.json`));
  assert.equal(result.version, 2);
  const ids = result.cases.map((c) => c.id);
  assert.deepEqual(ids, manifest[`${name}_ids`]);
  assert.equal(ids.length, new Set(ids).size);
  assert.ok(ids.length > 0);
  for (const id of ids) assert.match(id, /^[A-Za-z0-9_-]+$/);
  return result;
}
function decode(word) {
  return ['inf', '-inf', 'nan'].includes(word) ? number(word) : wordValue(word);
}
function expand(runs) {
  return runs.flatMap((run) => {
    assert.equal(run.length, 2);
    const [word, n] = run;
    assert.ok(Number.isSafeInteger(n) && n > 0);
    return Array(n).fill(wordValue(word));
  });
}
function verifyPanel(spec, verify) {
  const panel = new analytics.Performance(spec);
  let wire;
  try {
    verify(panel, false);
    wire = panel.toJson();
  } finally {
    panel.free();
  }
  const restored = analytics.Performance.fromJson(wire);
  try {
    verify(restored, true);
  } finally {
    restored.free();
  }
}

const risk = sheet('risk');
assert.equal(risk.opening, '1900-01-01');
assert.equal(risk.cases.length, 129);
assert.equal(manifest.shape.risk_spans.length, risk.cases.length);
assert.deepEqual(manifest.shape.risk_tickers, ['X']);
for (const [index, c] of risk.cases.entries()) {
  test(`public risk and restore / ${c.id}`, () => {
    const xs = expand(c.returns);
    const cash = wordValue(c.cash),
      factor = wordValue(c.factor);
    const grid = dates(risk.opening, xs.length);
    assert.ok(Number.isSafeInteger(c.width) && c.width > 0);
    const closing = grid.slice(c.width);
    const direct = c.frequency === 'direct';
    assert.deepEqual(manifest.shape.risk_spans[index], [
      c.id,
      xs.length,
      direct ? null : closing[0],
      direct ? null : closing.at(-1),
    ]);
    const calls = [];
    function check(op, call, expected) {
      const label = `${c.id} ${op}`;
      calls.push(op);
      if (expected.length === 1 && expected[0] === 'error') {
        const reason =
          c.periodic !== 'error'
            ? /sample projection outside the finite nonzero binary64 range/
            : c.id === 'growth_overflow'
              ? /period cash calculation is not representable/
              : /period cash lost its positive-growth or nonzero identity/;
        assert.throws(call, { name: 'FinstackError', kind: 'computation', message: reason }, label);
      } else {
        const result = call();
        let values;
        if (op.startsWith('direct_')) {
          assert.equal(typeof result, 'number', label);
          values = [result];
        } else if (op.startsWith('rolling_')) {
          assert.deepEqual(result.dates, closing, label);
          assert.equal(result.value_column, op.slice('rolling_'.length), label);
          assert.ok(result.values instanceof Float64Array, label);
          values = result.values;
        } else if (op === 'excess') {
          assert.equal(result.length, 1, label);
          assert.ok(result[0] instanceof Float64Array, label);
          values = result[0];
        } else {
          assert.ok(result instanceof Float64Array, label);
          values = result;
        }
        assert.equal(values.length, expected.length, label);
        for (const [i, x] of values.entries()) {
          if (op === 'excess') assert.equal(x, expected[i], `${label} ${i}`);
          else {
            const target = decode(expected[i]);
            assert.ok(matchesRisk(x, target), `${label} ${i} ${x} vs ${target}`);
          }
        }
      }
    }
    check('direct_sharpe', () => analytics.sharpe(xs, cash, factor), [c.sharpe]);
    check('direct_volatility', () => analytics.volatility(xs, factor), [c.volatility]);
    assert.deepEqual(calls, manifest.operations.risk_all);
    if (direct) return;

    const rf = new Float64Array(xs.length).fill(cash);
    const excess = c.periodic === 'error' ? ['error'] : expand(c.excess);
    if (c.periodic !== 'error') assert.equal(excess.length, xs.length);
    verifyPanel(
      { kind: 'returns', frequency: c.frequency, ticker_names: ['X'], series: [xs], dates: grid },
      (panel) => {
        calls.length = 0;
        assert.deepEqual(panel.getTickerNames(), ['X']);
        assert.deepEqual(panel.getReturnsForTicker(0), Float64Array.from(xs));
        check('excess', () => panel.excessReturns(rf), excess);
        check('sharpe', () => panel.sharpe(cash), [c.sharpe]);
        check('volatility', () => panel.volatility(true), [c.volatility]);
        check('period_volatility', () => panel.volatility(false), [c.period_volatility]);
        check('rolling_sharpe', () => panel.rollingSharpe(0, c.width, cash), c.rolling_sharpe);
        check(
          'rolling_volatility',
          () => panel.rollingVolatility(0, c.width),
          c.rolling_volatility
        );
        assert.deepEqual(calls, manifest.operations.risk_panel);
      }
    );
  });
}

for (const name of ['w60_252', 'price_10000']) {
  test(`both converted columns and every dated result / ${name}`, () => {
    const c = history(name);
    verifyPanel(panelSpec(c), (p) => {
      assert.deepEqual(p.getTickerNames(), c.labels);
      for (const [i, xs] of (c.price_returns ?? c.series).entries()) {
        assert.deepEqual(p.getReturnsForTicker(i), Float64Array.from(xs));
      }
      checkPanel(p, c);
      checkSeries(p.rollingSharpe(0, c.width, c.cash), c, 'sharpe');
      checkSeries(p.rollingVolatility(0, c.width), c, 'volatility');
    });
  });
}

const derived = sheet('derived');
assert.equal(derived.opening, '2020-01-01');
assert.equal(derived.frequency, 'daily');
assert.equal(derived.cases.length, 6);
assert.deepEqual(manifest.shape.derived_tickers, ['X', 'BENCH']);
assert.equal(manifest.shape.derived_benchmark, 1);
for (const c of derived.cases) {
  test(`derived cash consumers and factor responses / ${c.id}`, () => {
    const xs = c.returns.map(wordValue),
      benchmark = c.benchmark.map(wordValue);
    const grid = dates(derived.opening, xs.length);
    const factors = [benchmark],
      cash = wordValue(c.cash);
    const spec = {
      kind: 'returns',
      frequency: derived.frequency,
      ticker_names: ['X', 'BENCH'],
      benchmark_ticker: 'BENCH',
      series: [xs, benchmark],
      dates: grid,
    };
    function compare(actual, target, key) {
      const y = decode(target);
      assert.equal(typeof actual, 'number', key);
      if (Number.isFinite(y))
        assert.ok(Math.abs(actual - y) < 1e-12, `${c.id} ${key} ${actual} vs ${y}`);
      else assert.equal(actual, y, key);
    }
    function coefficients(result, target) {
      assert.equal(result.n_obs, xs.length);
      assert.equal(result.betas.length, 1);
      compare(result.betas[0], c.beta, 'factor beta');
      compare(result.alpha, target, 'factor alpha');
    }
    coefficients(analytics.multiFactorGreeks(xs, factors, 252, 'total', cash), c.total_alpha);
    coefficients(analytics.multiFactorGreeks(xs, factors, 252, 'excess'), c.excess_alpha);
    verifyPanel(spec, (p) => {
      assert.deepEqual(p.getReturnsForTicker(0), Float64Array.from(xs));
      assert.deepEqual(p.getReturnsForTicker(1), Float64Array.from(benchmark));
      for (const [name, actual] of [
        ['modified_sharpe', p.modifiedSharpe(cash, wordValue(c.confidence))],
        ['treynor', p.treynor(cash)],
        ['m_squared', p.mSquared(cash)],
      ]) {
        assert.ok(actual instanceof Float64Array);
        assert.equal(actual.length, 2);
        compare(actual[0], c[name], name);
      }
      const greeks = p.greeks(cash);
      assert.equal(greeks.length, 2);
      assert.equal(greeks[0].n_obs, xs.length);
      for (const name of ['alpha', 'beta', 'r_squared', 'adjusted_r_squared'])
        compare(greeks[0][name], c[name], name);
      const rolling = p.rollingGreeks(0, c.width, cash);
      assert.deepEqual(rolling.dates, grid.slice(c.width));
      assert.deepEqual(rolling.dates, manifest.shape.derived_closes[c.id]);
      for (const key of ['alphas', 'betas']) {
        assert.ok(rolling[key] instanceof Float64Array);
        assert.equal(rolling[key].length, rolling.dates.length);
        assert.equal(rolling[key].length, c[key].length);
        c[key].forEach((target, i) => compare(rolling[key][i], target, `${key} ${i}`));
      }
      coefficients(p.multiFactorGreeks(0, factors, cash), c.total_alpha);
    });
  });
}
