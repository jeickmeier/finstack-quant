/**
 * Facade tests for the `Performance` array constructors and JSON round trip
 * that mirror Python `from_arrays`, `from_returns_arrays`, `to_json` and
 * `from_json` (parity slice P3).
 *
 * The shared file verifies cross-host representation. Independent NumPy
 * controls use sample standard deviations of decimal returns, 252 trading
 * periods, zero cash and arithmetic means. Relative 1e-12 permits rounding.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { analytics } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARITY = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/analytics_wasm_parity.json', import.meta.url),
    'utf8'
  )
);
const { Performance } = analytics;
const NAMES = PARITY.ticker_names;
const PRICES = PARITY.prices;
const close = (actual, expected, rel, label) =>
  assert.ok(
    Math.abs(actual - expected) <= rel * Math.abs(expected),
    `${label}: ${actual} vs ${expected}`
  );
const pricePanel = () =>
  new Performance({
    dates: PRICES.dates,
    series: PRICES.values,
    kind: 'prices',
    ticker_names: NAMES,
    benchmark_ticker: PRICES.benchmark_ticker,
    frequency: PRICES.frequency,
  });

test('Performance constructor matches the shared Python price fixture', () => {
  const panel = pricePanel();
  const sharpe = Array.from(panel.sharpe(0));
  assert.equal(sharpe.length, 2);
  close(sharpe[0], 13.747646837007904, 1e-12, 'A Sharpe');
  close(sharpe[1], 12.540601335427256, 1e-12, 'B Sharpe');
  sharpe.forEach((value, index) => close(value, PRICES.sharpe[index], 1e-12, `sharpe[${index}]`));
  assert.equal('fromArrays' in Performance, false);
  assert.throws(
    () =>
      new Performance({
        dates: PRICES.dates,
        series: PRICES.values,
        kind: 'prices',
        ticker_names: NAMES,
        benchmark_ticker: 'missing',
      }),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
  panel.free();
});

test('a return panel matches the shared Python return fixture', () => {
  const returns = PARITY.returns;
  const panel = new Performance({
    dates: returns.dates,
    series: returns.values,
    kind: 'returns',
    ticker_names: NAMES,
    frequency: 'daily',
  });
  const volatility = Array.from(panel.volatility(true));
  assert.equal(volatility.length, 2);
  close(volatility[0], 0.1652271164185831, 1e-12, 'A volatility');
  close(volatility[1], 0.168, 1e-12, 'B volatility');
  volatility.forEach((value, index) =>
    close(value, returns.volatility[index], 1e-12, `volatility[${index}]`)
  );
  assert.equal('fromReturns' in Performance, false);
  panel.free();
});

test('Performance.toJson writes the Python to_json document', () => {
  const json = pricePanel().toJson();
  assert.equal(typeof json, 'string');
  assert.deepEqual(JSON.parse(json), PRICES.json);
});

test('Performance.fromJson rebuilds an equivalent panel', () => {
  const panel = pricePanel();
  const rebuilt = Performance.fromJson(panel.toJson());
  assert.equal(rebuilt.toJson(), panel.toJson());
  assert.deepEqual(Array.from(rebuilt.sharpe(0)), Array.from(panel.sharpe(0)));
  const fromObject = Performance.fromJson(PRICES.json);
  assert.deepEqual(Array.from(fromObject.sharpe(0)), Array.from(panel.sharpe(0)));
  assert.throws(
    () => Performance.fromJson('{ not json'),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
});
