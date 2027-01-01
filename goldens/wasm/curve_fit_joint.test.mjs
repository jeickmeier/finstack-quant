/** Joint curve fits on datasets::CO2 against mgcv, MASS and LAPACK. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { curve_fit } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const [spline, treatment] = load('curve_fit/joint_reference.json').cases;

function close(actual, expected, budget) {
  assert.equal(typeof actual, 'number');
  assert.ok(
    Math.abs(actual - expected) <= budget,
    `${actual} vs ${expected}, absolute tolerance ${budget}`
  );
}

function predictions(model, probe, expected, budget) {
  const actual = model.predict(probe);
  assert.equal(actual.length, 12);
  assert.equal(expected.length, 12);
  actual.forEach((value, i) => close(value, expected[i], budget));
}

for (const [loss, budget] of [
  ['squared', 1e-10],
  ['huber', 1e-8],
]) {
  test(`joint shared spline against R (${loss})`, () => {
    assert.equal(spline.id, 'shared_spline');
    const { inputs, expected } = spline;
    const reference = expected[loss];
    const model = curve_fit.fit(inputs[loss], inputs.data);
    try {
      const diagnostics = model.getDiagnostics();
      close(diagnostics.shared_degrees_of_freedom, reference.shared_df, budget);
      assert.deepEqual(
        diagnostics.cohorts.map((c) => c.cohort),
        ['Qn', 'Qc', 'Mn', 'Mc']
      );
      diagnostics.cohorts.forEach((cohort, i) => {
        assert.deepEqual(cohort.outcome, { status: 'converged' });
        close(cohort.degrees_of_freedom, reference.df[i], budget);
        if (loss === 'huber') {
          close(cohort.scale, reference.scale[i], 1e-10);
          close(cohort.threshold, reference.threshold[i], 1e-10);
        }
      });
      predictions(model, inputs.probe, reference.predictions, budget);
    } finally {
      model.free();
    }
  });
}

test('shared treatment pivot gates all twelve plants', () => {
  assert.equal(treatment.id, 'shared_treatment');
  const { inputs, expected } = treatment;
  for (const [i, accepted] of [false, false, true, true, true].entries()) {
    const spec = structuredClone(inputs.spec);
    spec.search.values.ridge.scalar = inputs.ridges[i];
    const model = curve_fit.fit(spec, inputs.data);
    try {
      const diagnostics = model.getDiagnostics();
      assert.equal(diagnostics.cohorts.length, 12);
      for (const cohort of diagnostics.cohorts) {
        assert.deepEqual(
          cohort.outcome,
          accepted ? { status: 'converged' } : { status: 'unidentified', check: 'pivot' }
        );
        close(cohort.min_pivot, expected.panel[i].pivot, 1e-13);
      }
      if (accepted) {
        const budget = i === 4 ? 1e-10 : 2e-4;
        close(diagnostics.shared_degrees_of_freedom, expected.shared_df, budget);
        for (const cohort of diagnostics.cohorts) {
          close(cohort.degrees_of_freedom, expected.df, budget);
        }
        predictions(model, inputs.probe, expected.predictions, 1e-10);
      } else {
        assert.equal(diagnostics.shared_degrees_of_freedom, null);
      }
    } finally {
      model.free();
    }
  }
});
