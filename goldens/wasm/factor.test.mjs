/** Goldens for the `models.factor` namespace. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { models } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { risk } = models.factor;
const reference = load('models/risk_budget.json');
const TARGETS = [0.5, 0.5];

const near = (actual, expected, label) =>
  assert.ok(
    Math.abs(actual - expected) <= reference.absolute_tolerance,
    `${label}: ${actual} vs ${expected}`
  );

function assertBudget(actual) {
  assert.equal(actual.has_breach, reference.has_breach);
  near(actual.total_overbudget, reference.total_overbudget, 'total_overbudget');
  assert.equal(actual.positions.length, reference.positions.length);
  for (const [i, expected] of reference.positions.entries()) {
    const row = actual.positions[i];
    assert.equal(row.position_id, expected.position_id);
    assert.equal(row.breach, expected.breach);
    for (const key of ['actual_component_var', 'target_component_var', 'utilization', 'excess']) {
      near(row[key], expected[key], `${expected.position_id}.${key}`);
    }
  }
}

test('risk budget of a two-position normal portfolio', () => {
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
  for (const key of ['portfolio_var', 'portfolio_es'])
    near(decomposition[key], reference[key], key);
  for (const row of reference.positions) {
    near(
      risk.positionComponentVar(decomposition, row.position_id),
      row.actual_component_var,
      row.position_id
    );
  }
  for (const threshold of [1.1, 1.2]) {
    assertBudget(risk.evaluateRiskBudgetFromDecomposition(decomposition, TARGETS, threshold));
  }
  const components = reference.positions.map((row) => row.actual_component_var);
  assertBudget(
    risk.evaluateRiskBudget(['A', 'B'], components, TARGETS, reference.portfolio_var, 1.2)
  );
});
