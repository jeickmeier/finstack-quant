/** Small but distinct comparisons. See Rust distinct_rows.rs for the hand derivation. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { curve_fit } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const inputs = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant/curve_fit/tests/data/distinct_rows.json', import.meta.url),
    'utf8'
  )
);

for (const [index, feasibility, slack] of [
  [0, 1e-9, 4.094947017729282e-9],
  [1, 1e-9, 4.094947017729282e-9],
  [2, 1e-9, 4.094947017729282e-9],
  [3, 1e-13, 2.440892098500626e-12],
]) {
  const comparison = inputs.comparisons[index];
  test(`distinct curve observations hold their gap (${comparison.name})`, () => {
    const spec = structuredClone(inputs.spec);
    spec.constraints = [comparison];
    spec.control.feasibility_tolerance = feasibility;
    const model = curve_fit.fit(spec, inputs.data);
    try {
      const { constraints } = model.getDiagnostics();
      assert.equal(constraints.length, 1);
      const { rows } = constraints[0];
      assert.equal(rows.length, 1);
      assert.equal(rows[0].binding, false);
      assert.equal(rows[0].multiplier, 0);
      assert.ok(Math.abs(rows[0].slack - slack) <= 1e-19);
      const values = model.predict(inputs.probe);
      assert.equal(values.length, 2);
      assert.ok(Math.abs(values[0] - 5000) <= 1e-9);
      assert.ok(Math.abs(values[1] - 35000) <= 1e-9);
    } finally {
      model.free();
    }
  });
}
