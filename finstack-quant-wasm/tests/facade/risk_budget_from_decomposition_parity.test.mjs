/**
 * Cross-host golden for `models.factor.risk.evaluateRiskBudgetFromDecomposition`.
 *
 * The Python twin is
 * `finstack-quant-py/tests/test_risk_budget_from_decomposition_parity.py`: both
 * hosts read the same pinned decomposition and compare to the same result.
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

function assertBudget(actual) {
  const ref = PINNED.reference;
  assert.equal(actual.has_breach, ref.has_breach);
  assert.ok(Math.abs(actual.total_overbudget - ref.total_overbudget) <= ref.absolute_tolerance);
  assert.equal(actual.positions.length, ref.positions.length);
  for (const [i, expected] of ref.positions.entries()) {
    const row = actual.positions[i];
    assert.equal(row.position_id, expected.position_id);
    assert.equal(row.breach, expected.breach);
    for (const key of ['actual_component_var', 'target_component_var', 'utilization', 'excess']) {
      assert.ok(
        Math.abs(row[key] - expected[key]) <= ref.absolute_tolerance,
        `${expected.position_id}.${key}`
      );
    }
  }
}

test('the saved decomposition preserves the exact cross-host wire contract', () => {
  const actual = risk.evaluateRiskBudgetFromDecomposition(
    PINNED.decomposition,
    PINNED.targets,
    1.1
  );
  assertBudget(actual);
  assert.deepEqual(plain(actual), PINNED.result);
});

test('both budget entry points agree with the independent Gaussian allocation', () => {
  const ref = PINNED.reference;
  const { decomposition } = risk.positionRiskReport({
    position_ids: ['A', 'B'],
    confidence: 0.95,
    source: {
      kind: 'parametric',
      weights: [0.6, 0.4],
      covariance: [
        [0.04, 0],
        [0, 0.01],
      ],
    },
  });
  for (const key of ['portfolio_var', 'portfolio_es']) {
    assert.ok(Math.abs(decomposition[key] - ref[key]) <= ref.absolute_tolerance, key);
  }
  for (const row of ref.positions) {
    const value = risk.positionComponentVar(decomposition, row.position_id);
    assert.ok(Math.abs(value - row.actual_component_var) <= ref.absolute_tolerance);
  }
  assertBudget(risk.evaluateRiskBudgetFromDecomposition(decomposition, PINNED.targets, 1.2));
  assertBudget(
    risk.evaluateRiskBudget(
      ['A', 'B'],
      [-0.1872534196352007, -0.0208059355150223],
      PINNED.targets,
      -0.20805935515022303,
      1.2
    )
  );
  assert.throws(
    () => risk.evaluateRiskBudgetFromDecomposition(decomposition, [1], 1.2),
    /target_var_share length/
  );
});
