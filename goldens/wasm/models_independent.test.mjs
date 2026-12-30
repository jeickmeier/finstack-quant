/** Goldens for the `models` namespaces: credit, rates, volatility, options and liquidity. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init from '../../finstack-quant-wasm/index.js';
import {
  CASES,
  assertSelected,
  plain,
} from '../../finstack-quant-wasm/tests/facade/models_cases.mjs';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const GOLDENS = {
  ...load('models/models_independent.json'),
  ...load('models/models_credit_independent.json'),
};
const PINS = JSON.parse(
  readFileSync(
    new URL('../../finstack-quant-py/tests/data/models_pins.json', import.meta.url),
    'utf8'
  )
);

test('every models case has an independent reference or a recorded pin', () => {
  const covered = new Set([...Object.keys(GOLDENS), ...Object.keys(PINS)]);
  assert.deepEqual([...covered].sort(), Object.keys(CASES).sort());
});

for (const [name, { source, abs_tol, expected }] of Object.entries(GOLDENS)) {
  test(name, () => {
    assertSelected(plain(CASES[name]()), expected, abs_tol, `${name} (${source})`);
  });
}
