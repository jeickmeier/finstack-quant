/** Historical index closes against R. See goldens/data/curve_fit/real_cohorts.md. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { curve_fit } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

function close(actual, value, tolerance) {
  assert.ok(
    typeof actual === 'number' && Math.abs(actual - value) <= tolerance,
    `${actual} vs ${value} at absolute tolerance ${tolerance}`
  );
}

test('real cohorts match R', () => {
  const { cases } = load('curve_fit/real_cohorts.json');
  assert.deepEqual(
    cases.map((c) => c.id),
    [
      'earlier',
      'latest',
      'distant',
      'above_gate',
      'below_gate',
      'freeze_0',
      'freeze_5',
      'freeze_20',
    ]
  );
  for (const { id, inputs, expected } of cases) {
    const fitted = curve_fit.fit(inputs.spec, inputs.data);
    const published = fitted.publish('2027-01-01');
    try {
      assert.equal(published.cohorts.length, 4);
      assert.equal(inputs.grid.length, 18);
      assert.equal(expected.refused, id === 'below_gate');
      if (!expected.refused) assert.equal(expected.curves.length, 4);
      for (const [index, { summary, curve }] of published.cohorts.entries()) {
        const market = inputs.spec.cohort.levels[index];
        assert.equal(summary.cohort, market);
        assert.deepEqual(summary.knots, expected.knots);
        if (inputs.spec.loss.kind === 'squared') {
          close(summary.min_pivot, expected.initial_pivot, 1e-13);
        }
        if (expected.refused) {
          assert.deepEqual(summary.outcome, { status: 'unidentified', check: 'pivot' });
          assert.equal(curve, null);
          continue;
        }
        const reference = expected.curves[index];
        assert.deepEqual(summary.outcome, { status: 'converged' });
        assert.equal(summary.cohort, reference.cohort);
        if (reference.scale === null) assert.equal(summary.scale, null);
        else close(summary.scale, reference.scale, 1e-7);
        assert.deepEqual(
          curve.nodes.map((node) => node.x),
          expected.nodes
        );
        assert.equal(curve.nodes.length, reference.values.length);
        curve.nodes.forEach((node, i) =>
          close(node.value, reference.values[i], expected.tolerance)
        );
        assert.equal(inputs.grid.length, reference.served.length);
        inputs.grid.forEach((x, i) =>
          close(
            published.value({ cohort: market, x, levels: {} }),
            reference.served[i],
            expected.tolerance
          )
        );
      }
    } finally {
      published.free();
      fitted.free();
    }
  }
});
