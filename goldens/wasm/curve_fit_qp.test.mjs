/** Public constrained fits against SciPy, OSQP and LAPACK. See qp_reference.py. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { curve_fit } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const floats = (name, values) => ({ name, data: { type: 'float64', values } });
for (const { id, inputs, expected } of load('curve_fit/qp_reference.json').cases) {
  test(`curve fit quadratic program ${id}`, () => {
    const table = {
      row_count: inputs.x.length,
      columns: ['x', 'y', 'w'].map((key) => floats(key, inputs[key])),
    };
    if (id === 'infeasible_floor' || id === 'infeasible_reverse') {
      assert.equal(expected.status, 'primal infeasible');
      assert.throws(
        () => curve_fit.fit(inputs.spec, table),
        (error) =>
          error.kind === 'validation' &&
          error.message.includes('cannot all hold') &&
          error.message.includes(`constraint '${expected.constraint}'`) &&
          error.message.includes(expected.point)
      );
      return;
    }
    const model = curve_fit.fit(inputs.spec, table);
    try {
      const diagnostics = model.getDiagnostics();
      const [summary] = diagnostics.cohorts;
      assert.deepEqual(summary.outcome, { status: 'converged' });
      const actual = model.predict({
        row_count: inputs.probe.length,
        columns: [floats('x', inputs.probe)],
      });
      assert.equal(expected.tolerance.type, 'abs');
      assert.equal(actual.length, expected.values.length);
      actual.forEach((got, i) => {
        assert.ok(Math.abs(got - expected.values[i]) <= expected.tolerance.value, `${id}: ${got}`);
      });
      assert.equal(diagnostics.constraints.length, 1);
      assert.deepEqual(
        diagnostics.constraints[0].rows.map((row) => row.binding),
        expected.binding
      );
      if (id === 'near_pivot') {
        assert.ok(Math.abs(summary.min_pivot - expected.min_pivot) <= 4e-15);
      }
    } finally {
      model.free();
    }
  });
}
