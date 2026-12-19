/**
 * Runtime contract for the raw `Performance.periodicReturns` panel.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
const init = facade.default;
const { analytics } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

test('periodicReturns exposes ticker-major dated points that reconcile', () => {
  const dates = ['2025-01-29', '2025-01-30', '2025-01-31', '2025-02-03'];
  const returns = [
    [0.01, 0.02, -0.01],
    [0.005, -0.002, 0.015],
  ];
  const perf = new analytics.Performance({
    dates,
    series: returns,
    kind: 'returns',
    ticker_names: ['FUND', 'BENCH'],
    benchmark_ticker: 'BENCH',
    frequency: 'daily',
  });

  assert.equal(typeof perf.periodicReturns, 'function');
  const panel = perf.periodicReturns('monthly');
  assert.equal(panel.length, 2);

  const cumulative = perf.cumulativeReturns();
  // January, February and full-period decimal returns, from monthly gross products.
  const expected = [
    [0.0302, -0.01, 0.019898],
    [0.00299, 0.015, 0.01803485],
  ];
  assert.equal(cumulative.length, 2);
  for (const [tickerIdx, points] of panel.entries()) {
    assert.deepEqual(
      points.map(({ date }) => date),
      ['2025-01-31', '2025-02-03']
    );
    assert.ok(
      points.every(({ date, value }) => typeof date === 'string' && typeof value === 'number')
    );

    const [jan, feb, total] = expected[tickerIdx];
    assert.ok(Math.abs(points[0].value - jan) < 1e-12);
    assert.ok(Math.abs(points[1].value - feb) < 1e-12);
    assert.equal(cumulative[tickerIdx].length, 3);
    assert.ok(Math.abs(cumulative[tickerIdx].at(-1) - total) < 1e-12);
  }
});

test('periodicReturns rejects unsupported frequency tokens', () => {
  const perf = new analytics.Performance({
    dates: ['2025-01-29', '2025-01-30', '2025-01-31'],
    series: [[0.01, 0.02]],
    kind: 'returns',
    ticker_names: ['FUND'],
  });
  assert.throws(() => perf.periodicReturns('hourly'), /unknown period kind 'hourly'/);
});
