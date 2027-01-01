/**
 * Cross-host pin for `models.factor.risk.evaluateRiskBudgetFromDecomposition`.
 *
 * The Python twin is
 * `finstack-quant-py/tests/test_risk_budget_from_decomposition_parity.py`: both
 * hosts read the same pinned decomposition and compare to the same result.
 * `goldens/wasm/factor.test.mjs` checks the same portfolio against independent values.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { facade, plain } from './statements_parity_support.mjs';

const PINNED = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant-py/tests/fixtures/risk_budget_from_decomposition.json',
      import.meta.url
    )
  )
);

const risk = facade.models.factor.risk;

test('the saved decomposition preserves the exact cross-host wire contract', () => {
  const actual = risk.evaluateRiskBudgetFromDecomposition(
    PINNED.decomposition,
    PINNED.targets,
    1.1
  );
  assert.deepEqual(plain(actual), PINNED.result);
});

test('targets must cover every position', () => {
  assert.throws(
    () => risk.evaluateRiskBudgetFromDecomposition(PINNED.decomposition, { A: 1 }, 1.2),
    /target_var_share length/
  );
});
