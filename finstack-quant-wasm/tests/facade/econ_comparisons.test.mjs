import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const fixture = new URL(
  '../../../finstack-quant/econ/tests/golden/comparisons.json',
  import.meta.url
);
const { cases } = JSON.parse(readFileSync(fixture, 'utf8'));

function close(actual, expected) {
  assert.ok(
    Number.isFinite(actual) && Math.abs(actual - expected) < 2e-12,
    `${actual} vs ${expected}`
  );
}

for (const [index, reference] of cases.entries()) {
  test(`econ: compareGroups matches R case ${index} (${reference.spec.method})`, () => {
    const fit = econ.compareGroups(reference.spec);
    assert.equal(fit.method, reference.spec.method);
    assert.equal(fit.law, reference.law);
    assert.deepEqual(fit.ties, reference.ties);
    assert.equal(fit.excluded, reference.excluded);
    assert.equal(fit.continuity_correction, reference.continuity_correction);
    close(fit.statistic, reference.statistic);
    close(fit.p_value, reference.p_value);
    for (const key of ['df', 'denominator_df']) {
      if (reference[key] === null) assert.equal(fit[key], null);
      else close(fit[key], reference[key]);
    }
    if (reference.interval !== null) {
      assert.equal(fit.interval.length, 2);
      close(fit.interval[0], reference.interval[0]);
      close(fit.interval[1], reference.interval[1]);
    }
  });
}

test('econ: compareGroups rejects incomplete pairs and all-tied ranks', () => {
  assert.throws(
    () =>
      econ.compareGroups({
        method: 'paired_t',
        groups: [
          [1, 2],
          [1, 2, 3],
        ],
      }),
    {
      kind: 'validation',
    }
  );
  assert.throws(
    () =>
      econ.compareGroups({
        method: 'kendall',
        groups: [
          [1, 1, 1],
          [2, 1, 3],
        ],
      }),
    {
      kind: 'validation',
    }
  );
});
