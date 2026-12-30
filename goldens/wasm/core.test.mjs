/** Goldens for the `core` namespace. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { core } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

for (const { id, inputs, expected } of load('core/realized_variance.json').cases) {
  test(`realizedVarianceOhlc matches the cited formula: ${id}`, () => {
    const { value, tolerance } = expected.annualized_variance;
    assert.equal(tolerance.type, 'abs');
    const actual = core.realizedVarianceOhlc(
      inputs.open,
      inputs.high,
      inputs.low,
      inputs.close,
      inputs.method,
      inputs.annualization_factor,
      inputs.previous_close
    );
    assert.ok(Math.abs(actual - value) <= tolerance.value, `${actual} vs ${value}`);
  });
}
