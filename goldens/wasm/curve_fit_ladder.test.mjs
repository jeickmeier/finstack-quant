/** CURVE-FIT-009 comparisons with the R programs in ladder_reference.R. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { curve_fit } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

function close(actual, expected, tolerance) {
  assert.ok(Number.isFinite(actual), `invalid numerical result: ${actual}`);
  assert.ok(Number.isFinite(expected), `invalid reference: ${expected}`);
  assert.ok(Math.abs(actual - expected) <= tolerance, `${actual} vs ${expected}`);
}

test('stepped ladder and dense equalities match R', () => {
  const { cases } = load('curve_fit/ladder_reference.json');
  assert.deepEqual(
    cases.map((item) => item.id),
    ['union', 'overlap']
  );
  for (const { id, inputs, expected } of cases) {
    const model = curve_fit.fit(inputs.spec, inputs.data);
    try {
      const diag = model.getDiagnostics();
      assert.equal(diag.cohorts.length, 5);
      for (const cohort of diag.cohorts) {
        assert.deepEqual(cohort.outcome, { status: 'converged' });
        assert.equal(cohort.binding_rows, expected.binding_rows);
      }
      const predictions = model.predict(inputs.data);
      assert.equal(predictions.length, 116);
      assert.equal(predictions.length, expected.predictions.length);
      predictions.forEach((value, i) => close(value, expected.predictions[i], 1e-7));
      assert.equal(diag.constraints.length, expected.constraints.length);
      if (id === 'union') {
        close(diag.constraints[4].rows[0].multiplier, expected.constraints[4].multiplier, 1e-6);
      }
      diag.constraints.forEach((actual, index) => {
        const target = expected.constraints[index];
        assert.deepEqual(actual.outcome, { status: 'enforced' });
        close(actual.max_violation, target.max_violation, 1e-7);
        assert.equal(actual.rows.length, target.x.length);
        assert.equal(actual.rows.length, target.slack.length);
        assert.equal(actual.rows.length, target.binding.length);
        actual.rows.forEach((row, i) => {
          close(row.high_x, target.x[i], 1e-12);
          close(row.low_x, target.x[i], 1e-12);
          close(row.slack, target.slack[i], 1e-7);
          assert.equal(row.binding, target.binding[i]);
        });
      });
    } finally {
      model.free();
    }
  }
});
