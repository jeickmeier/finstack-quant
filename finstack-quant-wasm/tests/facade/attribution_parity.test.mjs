/**
 * Facade test for `ReturnContributionResult`, the plain-object twin of the
 * Python `ReturnContributionResult` class (parity slice P3).
 *
 * The wire contract comes from
 * `finstack-quant-py/tests/data/attribution_wasm_parity.json`, which holds the
 * Python output for the same spec and is asserted by
 * `finstack-quant-py/tests/test_attribution_wasm_parity.py`, so the case is a
 * cross-host fixture: both hosts call the same Rust entry point.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { attribution } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const GOLDEN = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/attribution_wasm_parity.json', import.meta.url),
    'utf8'
  )
);

test('attributeReturnContribution returns the Python ReturnContributionResult document', () => {
  const result = attribution.attributeReturnContribution(GOLDEN.spec);
  assert.deepEqual(JSON.parse(JSON.stringify(result)), GOLDEN.result);
  // USD 100 and USD 300 of capital produce +50 and -75 bp respectively.
  // Only allow binary64 representation error in the return fractions.
  assert.equal(result.instrument_contribution.length, 2);
  for (const [i, id, weight, rate, contribution] of [
    [0, 'A', 0.25, 0.02, 0.005],
    [1, 'B', 0.75, -0.01, -0.0075],
  ]) {
    const item = result.instrument_contribution[i];
    assert.equal(item.id, id);
    assert.equal(item.weight, weight);
    assert.equal(item.return, rate);
    assert.ok(Math.abs(item.contribution - contribution) < 1e-15);
  }
  assert.ok(Math.abs(result.portfolio_return + 0.0025) < 1e-15);
  for (const key of Object.keys(result)) {
    assert.ok(GOLDEN.properties.includes(key), `${key} is a ReturnContributionResult property`);
  }
});
