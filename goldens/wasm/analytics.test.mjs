/** Goldens for the `analytics` namespace. */
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import init, { analytics } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { meta, cases } = load('analytics/performance.json');
const [{ panel, correlation, regression, drawdown, max_drawdown: lowest, monthly }] = cases;
const performance = new analytics.Performance(panel);
after(() => performance.free());

/** Compare two equally long lists of numbers within the fixture's bound. */
function close(actual, expected, label) {
  assert.equal(actual.length, expected.length, label);
  expected.forEach((value, i) =>
    assert.ok(
      Math.abs(actual[i] - value) <= meta.extra.tolerance.absolute,
      `${label} ${i}: ${actual[i]} vs ${value}`
    )
  );
}

test('correlationMatrix matches exact products', () => {
  const result = performance.correlationMatrix();
  assert.equal(result.n_obs, panel.series[0].length);
  assert.deepEqual(result.tickers, panel.ticker_names);
  assert.equal(result.matrix.length, correlation.length);
  correlation.forEach((row, fund) => close(result.matrix[fund], row, `fund ${fund} with fund`));
});

test('multiFactorGreeks matches the exact normal equations', () => {
  const last = panel.series.length - 1;
  const result = performance.multiFactorGreeks(last, panel.series.slice(0, 3), 0);
  assert.equal(result.n_obs, regression.n_obs);
  close(result.betas, regression.betas, 'beta');
  for (const name of ['alpha', 'r_squared', 'adjusted_r_squared', 'residual_vol']) {
    close([result[name]], [regression[name]], name);
  }
});

test('getDrawdownSeries matches its decimal wealth', () => {
  close(performance.getDrawdownSeries()[0], drawdown, 'drawdown on day');
  close(
    [performance.maxDrawdown()[0], analytics.maxDrawdown(panel.series[0])],
    [lowest, lowest],
    'maximum drawdown'
  );
});

test('periodStats matches compounded months', () => {
  const result = performance.periodStats(0, 'monthly');
  for (const [name, expected] of Object.entries(monthly)) {
    close([result[name]], [expected], name);
  }
});
