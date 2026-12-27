import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const data = new URL(
  '../../../finstack-quant/features/tests/data/reference_panels.json',
  import.meta.url
);
const reference = JSON.parse(readFileSync(data, 'utf8'));

function run(item) {
  if (item.function === 'combine_columns') {
    return features.combineColumns(item.columns, item.params);
  }
  throw new Error(`no runner for ${item.function}`);
}

for (const item of reference.cases) {
  test(`reference panel ${item.function} ${item.id}`, () => {
    if (item.error) {
      assert.throws(() => run(item), { name: 'FinstackError', kind: item.error });
      return;
    }
    const tolerance = reference.tolerance[item.function];
    const actual = run(item);
    assert.equal(actual.length, item.y.length);
    item.y.forEach((expected, row) => {
      if (expected === null) assert.equal(actual[row], null);
      else {
        const gap = Math.abs(actual[row] - expected);
        assert.ok(gap <= tolerance * Math.max(1, Math.abs(expected)), `row ${row}: ${actual[row]}`);
      }
    });
  });
}
