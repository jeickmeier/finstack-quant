/** Kish smoothing and Huber fits against SciPy, statsmodels and R. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { curve_fit } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

function check(actual, { value, tolerance }) {
  assert.equal(typeof actual, 'number');
  assert.equal(tolerance.type, 'abs');
  assert.ok(Math.abs(actual - value) <= tolerance.value, `${actual} vs ${value}`);
}

test('Kish smoothing and Huber scales after zero, one and five updates', () => {
  const { cases } = load('curve_fit/robust_scale.json');
  assert.deepEqual(
    cases.map(({ id }) => id),
    ['kish_smoothing', 'lower_mad_0', 'lower_mad_1', 'lower_mad_5']
  );
  for (const { id, inputs, expected } of cases) {
    const model = curve_fit.fit(inputs.spec, inputs.data);
    try {
      const { cohorts } = model.getDiagnostics();
      assert.equal(cohorts.length, 1);
      const [summary] = cohorts;
      assert.deepEqual(summary.outcome, { status: 'converged' });
      assert.equal(summary.weight_sum, expected.weight_sum);
      check(summary.effective_sample_size, expected.effective_sample_size);
      for (const key of ['scale', 'threshold']) {
        if (id === 'kish_smoothing') {
          assert.equal(summary[key], null);
          assert.equal(expected[key], null);
        } else {
          check(summary[key], expected[key]);
        }
      }
      const predictions = model.predict(inputs.data);
      assert.equal(predictions.length, 12);
      assert.equal(expected.predictions.length, 12);
      predictions.forEach((value, i) => check(value, expected.predictions[i]));
    } finally {
      model.free();
    }
  }
});
