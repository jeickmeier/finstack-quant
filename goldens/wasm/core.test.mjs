/** Goldens for the `core` namespace. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { core } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

for (const { id, schedule, expected } of load('core/schedule_formula.json').cases) {
  if (schedule === undefined) continue;
  test(`Schedule restores the stored grid or rejects malformed dates: ${id}`, () => {
    for (const input of [schedule, JSON.stringify(schedule)]) {
      if (expected.accepted === true) {
        assert.deepEqual(JSON.parse(core.Schedule.fromJson(input).toJson()), schedule);
      } else {
        assert.equal(expected.error, 'wire');
        assert.throws(
          () => core.Schedule.fromJson(input),
          (err) =>
            err.name === 'FinstackError' &&
            err.kind === 'validation' &&
            err.message.includes(expected.message)
        );
      }
    }
  });
}

for (const { id, inputs, expected } of load('core/realized_variance.json').cases) {
  test(`realizedVarianceOhlc matches the cited formula: ${id}`, () => {
    const { value, tolerance } = expected.annualized_variance;
    assert.equal(tolerance.type, 'abs');
    const actual = core.realizedVarianceOhlc({
      open: inputs.open,
      high: inputs.high,
      low: inputs.low,
      close: inputs.close,
      method: inputs.method,
      annualizationFactor: inputs.annualization_factor,
      previousClose: inputs.previous_close,
    });
    assert.ok(Math.abs(actual - value) <= tolerance.value, `${actual} vs ${value}`);
  });
}
