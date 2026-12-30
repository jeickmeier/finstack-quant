/** Goldens for the `features` namespace. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { features } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { meta, cases } = load('features/cross_section.json');

/** Compare one output with the fixture. The same names must have no value. */
function close(actual, expected, bound) {
  assert.equal(actual.length, expected.length);
  expected.forEach((value, name) => {
    if (value === null) {
      assert.equal(actual[name] ?? null, null, `name ${name}`);
    } else {
      assert.ok(
        Math.abs(actual[name] - value) <= bound,
        `name ${name}: ${actual[name]} vs ${value}`
      );
    }
  });
}

for (const { id, signals, volatilities, weights, robust_zscore: zscores } of cases) {
  const dates = signals.map(() => id);

  test(`riskScaledWeights matches exact fractions: ${id}`, () => {
    const actual = features.riskScaledWeights(signals, dates, volatilities);
    close(actual, weights, meta.extra.tolerance.weights);
  });

  test(`transformCrossSectional matches exact medians: ${id}`, () => {
    const actual = features.transformCrossSectional(signals, dates, 'robust_zscore');
    close(actual, zscores, meta.extra.tolerance.robust_zscore);
  });
}
