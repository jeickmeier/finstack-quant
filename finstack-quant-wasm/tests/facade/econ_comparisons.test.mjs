import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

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
