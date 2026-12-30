// Run from Quant's workspace root with an existing web build.
// Read the four rows emitted by the companion Julia check on standard input.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, { econ } from '../../../../../finstack-quant-wasm/index.js';
await init({ module_or_path: readFileSync('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm') });

const grid = [0, 0.5, 1];
const spec = {
  states: ['empty', 'half', 'full'],
  actions: ['hold', 'half', 'all'],
  feasible: Array(9).fill(true),
  transitions: grid.flatMap(() => grid.flatMap((a) => grid.map((next) => Number(next === 1 - a)))),
  discount: 0.5,
  tolerance: 1e-12,
  max_iterations: 100,
};

function difference(actual, expected, tolerance = 2e-12) {
  assert.equal(actual.length, expected.length);
  const error = Math.max(...actual.map((x, i) => Math.abs(x - expected[i])));
  assert.ok(error <= tolerance, 'absolute difference ' + error);
  return error;
}

const rows = readFileSync(0, 'utf8')
  .split(/\r?\n/)
  .filter((s) => s.startsWith('VFI,'));
assert.equal(rows.length, 4, 'expected four Julia checks');
console.log(
  'Node',
  process.version,
  'web package',
  JSON.parse(readFileSync('finstack-quant-wasm/package.json')).version
);

for (const [name, benefit, penalty, target, policy] of [
  ['inventory', 2, 2, [4 / 3, 2, 8 / 3], [0, 1, 2]],
  ['reserve', 4, 1, [3, 4.5, 6], [0, 0, 0]],
]) {
  const rewards = grid.flatMap((x) => grid.map((a) => benefit * x - penalty * Math.abs(x - a)));
  const reference = rows.filter((row) => row.split(',')[1] === name);
  assert.deepEqual(
    reference.map((row) => Number(row.split(',')[2])),
    [0, 5]
  );
  for (const method of ['value_iteration', 'policy_iteration']) {
    const fit = econ.bellman({ ...spec, rewards, method });
    assert.deepEqual(fit.policy, policy);
    assert.deepEqual(
      fit.transition,
      policy.flatMap((i) => grid.map((t) => Number(t === 1 - grid[i])))
    );
    assert.ok(fit.residual <= spec.tolerance);
    difference(fit.values, target);
    console.log(
      name,
      method,
      'updates',
      fit.iterations,
      'values',
      fit.values,
      'policy',
      fit.policy
    );
    for (const row of reference) {
      const [, , howard, iterations, ...output] = row.split(',');
      const numbers = output.map(Number);
      // Both hosts must be within 2e-12 of the analytic value. Their
      // rounding and iteration errors can be on opposite sides of it.
      difference(numbers.slice(0, 3), target);
      const valueError = difference(fit.values, numbers.slice(0, 3), 4e-12);
      const choiceError = difference(
        fit.policy.map((i) => grid[i]),
        numbers.slice(3)
      );
      console.log(
        'Julia Howard steps',
        howard,
        'updates',
        iterations,
        'max_abs(values)',
        valueError,
        'max_abs(choices)',
        choiceError
      );
    }
  }
}
