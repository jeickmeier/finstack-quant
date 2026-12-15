import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';
import { econCases } from './econ_cases.mjs';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

for (const [name, check] of Object.entries(econCases)) {
  test(`econ: ${name}`, () => check(econ));
}

test('econ: predict and report from a persisted native Rust fit', () => {
  const source = new URL(
    '../../../finstack-quant/econ/schemas/econ/1/linear_fit.schema.json',
    import.meta.url
  );
  const [fit] = JSON.parse(readFileSync(source, 'utf8')).examples;
  assert.deepEqual(econ.schema.validate('linear_fit.schema.json', fit), []);
  const prediction = econ.predict(fit, [0, 2], ['x']);
  assert.equal(prediction.level, 0.95);
  assert.ok(Math.abs(prediction.mean[1] - 4.6) < 1e-12);
  assert.ok(Math.abs(prediction.std_errors[1] ** 2 - 0.0864) < 1e-12);
  // Native schema examples round each endpoint to 12 significant digits.
  assert.ok(Math.abs(prediction.lower[0] - fit.lower[0]) < 1e-11);
  assert.deepEqual(econ.coefficientTable(fit).columns[0].data.values, fit.names);
});
