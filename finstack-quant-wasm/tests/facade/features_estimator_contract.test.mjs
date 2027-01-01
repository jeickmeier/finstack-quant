import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function calculate({ x, keys, order, op, params, other, cross, vol, exposures }) {
  const labels = keys ?? Array(x.length).fill('a');
  const times = order ?? Array(x.length).fill('t');
  if (op === 'risk_scaled_weights') return features.riskScaledWeights(x, labels, vol);
  if (op === 'neutralize') return features.neutralize(x, labels, exposures, params);
  if (other) return features.transformTimeseriesPairwise(x, other, labels, times, op, params);
  if (cross) return features.transformCrossSectional(x, labels, op, params);
  return features.transformTimeseries(x, labels, times, op, params);
}

for (const name of ['estimator_contract.json', 'ewma_contract.json']) {
  const path = new URL(`../../../finstack-quant/features/tests/data/${name}`, import.meta.url);
  for (const item of JSON.parse(readFileSync(path, 'utf8')).cases) {
    test(`estimator ${item.id}`, () => {
      if (item.error) {
        assert.throws(() => calculate(item), {
          name: 'FinstackError',
          kind: 'validation',
          message: new RegExp(item.error),
        });
        return;
      }
      const actual = calculate(item);
      assert.equal(actual.length, item.y.length);
      item.y.forEach((expected, row) => {
        if (expected === null) assert.equal(actual[row], null);
        else {
          assert.equal(typeof actual[row], 'number');
          assert.ok(
            Math.abs(actual[row] - expected) <= (item.rtol ?? 0) * Math.abs(expected),
            `row ${row}: ${actual[row]} vs ${expected}`
          );
        }
      });
    });
  }
}
