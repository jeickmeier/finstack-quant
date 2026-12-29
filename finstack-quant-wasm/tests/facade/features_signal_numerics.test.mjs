import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const data = new URL(
  '../../../finstack-quant/features/tests/data/signal_numerics.json',
  import.meta.url
);
for (const { id, op, x, keys, params, vol, y, error } of JSON.parse(readFileSync(data, 'utf8'))
  .cases) {
  test(`signal numerics ${id}`, () => {
    const labels = keys ?? Array(x.length).fill('t');
    const calculate = () => {
      if (op === 'risk_scaled_weights') return features.riskScaledWeights(x, labels, vol);
      if (op === 'hampel_filter')
        return features.transformTimeseries(
          x,
          labels,
          ['1', '2', '3', '4'].slice(0, x.length),
          op,
          params
        );
      return features.transformCrossSectional(x, labels, op, params);
    };
    if (error) {
      assert.throws(calculate, { name: 'FinstackError', kind: error });
      return;
    }
    const actual = calculate();
    assert.equal(actual.length, y.length);
    y.forEach((expected, i) => {
      if (op === 'robust_zscore' && expected !== null && expected !== 0) {
        assert.ok(Math.abs(actual[i] - expected) <= 2e-15 * Math.abs(expected));
      } else {
        assert.equal(actual[i], expected);
      }
    });
  });
}

test('unresolved center exceeds the exact quotient precision budget', () => {
  // The first 1,466 odd reciprocals have a 65,555-bit reduced denominator.
  const vol = Array.from({ length: 1467 }, (_, i) => 4_503_599_627_370_495 - 2 * i);
  assert.throws(() => features.riskScaledWeights(Array(1467).fill(1), Array(1467).fill('t'), vol), {
    name: 'FinstackError',
    kind: 'validation',
    message: /exact centering exceeds precision budget/,
  });
});
