import { core as portfolioCore } from '../../index.js';
/**
 * Portfolio-namespace facade runtime contract test.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';
import { createWireCodec } from '../../codec/codec.mjs';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
const init = facade.default;
const { portfolio, analytics, core, models } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

const EXPORTED_KEYS = [
  'FactorModel',
  'InstrumentArtifactCache',
  'Portfolio',
  'PortfolioBuilder',
  'Position',
  'aggregateByBook',
  'aggregateFullCashflows',
  'aggregateMetrics',
  'allocateWeights',
  'applyScenarioAndRevalue',
  'attributePortfolioPnl',
  'attributePortfolioPnlWithReport',
  'attributeScenarioPnl',
  'brinsonFachler',
  'brinsonLinked',
  'buildCreditVolReport',
  'campisiAttribution',
  'campisiCarinoLink',
  'carinoLink',
  'cellReturnsFromCurves',
  'cellReturnsFromReference',
  'collapseToBaseByDateKind',
  'computeFactorSensitivities',
  'computePnlProfiles',
  'constraintExposureLimit',
  'constraintExposureMinimum',
  'constraintLabel',
  'creditAllocation',
  'creditPolicies',
  'csrQuoteDelta',
  'excessReturns',
  'factorBrinsonAttribution',
  'fiAttributionResultReconciliationCheck',
  'girrQuoteDelta',
  'gridAttribution',
  'gridCarinoLink',
  'historicalRiskSource',
  'instrumentExposureProfile',
  'mwrXirr',
  'mwrXirrFromPeriod',
  'netInCurrencyByDate',
  'optimizationStatusIsFeasible',
  'optimizePortfolio',
  'portfolioAttributionExplainText',
  'portfolioAttributionExplainedPctOfTotal',
  'portfolioAttributionPctOfTotal',
  'portfolioAttributionPctOfTotalByBucket',
  'portfolioAttributionReconciliationCheck',
  'portfolioExposureProfile',
  'portfolioFrtbSensitivities',
  'portfolioMargin',
  'portfolioMetricsGetMetric',
  'portfolioMetricsGetPositionMetrics',
  'portfolioMetricsGetTotal',
  'portfolioMetricsRequireTotal',
  'portfolioMetricsSeries',
  'portfolioOptimizationResultBindingConstraints',
  'portfolioOptimizationResultIsFeasible',
  'portfolioOptimizationResultNewPositionTrades',
  'portfolioOptimizationResultToTradeList',
  'portfolioResultNew',
  'portfolioValuationGetEntityValue',
  'portfolioValuationGetPositionValue',
  'primitiveExposures',
  'rebalanceFromSpec',
  'replayPortfolio',
  'scenarioPnl',
  'scenarioPnlTotalReturn',
  'schema',
  'twrrLinked',
  'twrrModifiedDietz',
  'validateCreditVolReport',
  'validateWeightAllocationResult',
  'valuePortfolio',
  'valuePortfolioWithMetrics',
];

/**
 * Assert a computation result is a plain structured object, not an ES2015
 * `Map` and not a JSON string.
 *
 * `JSON.stringify` is the load-bearing check: a `Map` stringifies to `{}`,
 * and its property reads silently yield `undefined`.
 */
function assertStructured(value, label) {
  assert.ok(!(value instanceof Map), `${label} must not be an ES2015 Map`);
  assert.equal(typeof value, 'object', `${label} must be an object, not a JSON string`);
  assert.notEqual(value, null, `${label} must not be null`);
  const text = JSON.stringify(value);
  assert.ok(text.length > 2, `${label} must JSON.stringify to a non-empty payload (got ${text})`);
  return value;
}

test('portfolio namespace exposes exactly the pinned contract surface', () => {
  assert.deepEqual(Object.keys(portfolio).sort(), EXPORTED_KEYS);
  for (const key of EXPORTED_KEYS) {
    // `schema` is the nested JSON Schema namespace; every other key is callable.
    const expected = key === 'schema' ? 'object' : 'function';
    assert.equal(
      typeof portfolio[key],
      expected,
      `portfolio.${key} must be a ${expected} (got ${typeof portfolio[key]})`
    );
  }
});

function creditBook() {
  return portfolio.schema.get('credit_allocation_spec.schema.json').examples[0];
}

test('creditAllocation prices one ticket against cash and exposes the binding limit', () => {
  const spec = creditBook();
  const result = assertStructured(portfolio.creditAllocation(spec), 'credit allocation');
  assert.deepEqual(spec, creditBook());
  assert.deepEqual(
    portfolio.schema.validate('credit_allocation_spec.schema.json', spec).has_errors,
    false
  );
  assert.deepEqual(
    portfolio.schema.validate('credit_allocation.schema.json', result).has_errors,
    false
  );
  assert.equal(result.action, 'buy');
  assert.equal(result.position_id, 'B');
  assert.ok(Math.abs(result.amount - 1_500_000) < 1e-6);
  assert.ok(Math.abs(result.incremental_return - 73_500) < 1e-6);
  assert.deepEqual(result.binding_limits, ['stress_limit']);
  assert.ok(Math.abs(result.before.stress_loss - 800_000) < 1e-6);
  assert.ok(Math.abs(result.after.stress_loss - 950_000) < 1e-6);
  assert.ok(Math.abs(result.after.cash - 90_500_000) < 1e-6);
  assert.ok(Math.abs(result.after.net_return - result.before.net_return - 73_500) < 1e-6);

  spec.limits.stress_limit = 2_000_000;
  const parentLimited = portfolio.creditAllocation(spec);
  assert.deepEqual(parentLimited.binding_limits, ['parent_cap']);
  assert.ok(Math.abs(parentLimited.amount - 2_000_000) < 1e-6);

  spec.positions[1].minimum_ticket = 2_500_000;
  const blocked = portfolio.creditAllocation(spec);
  assert.equal(blocked.action, 'pass');
  assert.equal(blocked.amount, 0);
  assert.ok(blocked.binding_limits.includes('minimum_ticket'));
  assert.deepEqual(blocked.before, blocked.after);
});

test('creditAllocation rejects stale facilities and malformed requests', () => {
  const spec = creditBook();
  spec.positions[1].as_of = '2026-12-13';
  assert.throws(
    () => portfolio.creditAllocation(spec),
    (error) => error.kind === 'validation' && /as_of/.test(error.message)
  );
  assert.throws(
    () => portfolio.creditAllocation({ ...creditBook(), unexpected: 1 }),
    (error) => error.kind === 'validation' && /unknown field/.test(error.message)
  );
  assert.throws(() => portfolio.creditAllocation(JSON.stringify(spec)), TypeError);
});

test('creditPolicies compares the ticket with simple rules', () => {
  const near = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-6, `${actual}`);
  const spec = {
    allocation: creditBook(),
    incumbent: { B: 3_000_000 },
    realized: { A: 0.07, B: -0.4 },
  };
  const result = assertStructured(portfolio.creditPolicies(spec), 'credit policies');
  assert.deepEqual(
    portfolio.schema.validate('credit_policies.schema.json', result).has_errors,
    false
  );
  const names = result.policies.map((row) => row.policy);
  assert.deepEqual(names, ['no_trade', 'equal', 'incumbent', 'recommended']);
  const [noTrade, equal, incumbent, recommended] = result.policies;
  const ticket = portfolio.creditAllocation(creditBook());
  assert.deepEqual(noTrade.book, ticket.before);
  assert.deepEqual(recommended.book, ticket.after);
  near(equal.book.funded, 9_500_000);
  assert.equal(incumbent.feasible, false);
  assert.deepEqual(
    incumbent.breaches.map((breach) => breach.limit),
    ['parent_cap', 'stress_limit']
  );
  // 560k on A less 1.2m on B, less 3k of costs, plus 1.78m on cash.
  near(incumbent.realized_return, 1_137_000);
  near(noTrade.realized_return, 2_400_000);

  const plain = portfolio.creditPolicies({ allocation: creditBook() });
  assert.equal(plain.policies.length, 3);
  assert.equal(plain.policies[0].realized_return, null);
  for (const bad of [{ incumbent: { Z: 1 } }, { incumbent: { B: -1 } }, { unexpected: 1 }]) {
    assert.throws(() => portfolio.creditPolicies({ allocation: creditBook(), ...bad }), {
      kind: 'validation',
    });
  }
  assert.throws(() => portfolio.creditPolicies(JSON.stringify(spec)), TypeError);
});

const allocationCases = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/portfolio/tests/fixtures/allocation_cases.json',
      import.meta.url
    ),
    'utf8'
  )
);

for (const [name, expected] of Object.entries(allocationCases)) {
  test(`allocateWeights preserves the admitted source and matches ${name}`, () => {
    for (const input of [expected.request, JSON.stringify(expected.request)]) {
      const actual = portfolio.allocateWeights(input);
      assert.deepEqual(actual.source, expected.request);
      const restored = portfolio.validateWeightAllocationResult(
        typeof input === 'string' ? JSON.stringify(actual) : actual
      );
      assert.deepEqual(restored, actual);
      assert.deepEqual(
        portfolio.schema.validate('weight_allocation_result.schema.json', actual).has_errors,
        false
      );
      assert.deepEqual(
        actual.allocations.map((row) => row.capital),
        expected.capital
      );
      for (const [index, weight] of expected.weights.entries()) {
        assert.ok(Math.abs(actual.allocations[index].weight - weight) <= expected.weight_tolerance);
      }
      if (expected.volatility) {
        assert.deepEqual(
          actual.allocations.map((row) => row.volatility),
          expected.volatility
        );
      }
      if ('sweeps' in expected) {
        assert.equal(actual.diagnostics.risk_budget.sweeps, expected.sweeps);
      }
      if (expected.residuals) {
        assert.deepEqual(
          actual.allocations.map((row) => row.risk_contribution),
          [0.5, 0.5]
        );
        assert.deepEqual(
          actual.allocations.map((row) => row.risk_contribution_residual),
          expected.residuals
        );
        assert.equal(
          actual.diagnostics.risk_budget.max_relative_error,
          expected.max_relative_error
        );
      }
    }
  });
}

test('allocateWeights rejects stale samples, incomplete axes, oversized rows and unresolved precision', () => {
  const inverse = allocationCases.inverse_subnormal.request;
  const risk = allocationCases.risk_initial.request;
  const missingSource = portfolio.allocateWeights(risk);
  delete missingSource.source;
  assert.ok(
    portfolio.schema.validate('weight_allocation_result.schema.json', missingSource).has_errors
  );
  const invalid = (error) => error.kind === 'validation';
  for (const field of ['sampling', 'cutoff', 'flows', 'fees']) {
    const sample = { ...inverse.sample };
    delete sample[field];
    assert.throws(() => portfolio.allocateWeights({ ...inverse, sample }), invalid);
  }
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...inverse,
        sample: { ...inverse.sample, cutoff: '2025-01-02' },
      }),
    invalid
  );
  for (const field of ['column_ids', 'return_basis', 'cutoff', 'currency']) {
    const covariance = { ...risk.covariance };
    delete covariance[field];
    assert.throws(() => portfolio.allocateWeights({ ...risk, covariance }), invalid);
  }
  for (const bad of [{ column_ids: ['b', 'a'] }, { values: [[1, 0], [0]] }]) {
    assert.throws(
      () => portfolio.allocateWeights({ ...risk, covariance: { ...risk.covariance, ...bad } }),
      invalid
    );
  }
  const wideCov = {
    ...risk,
    covariance: { ...risk.covariance, values: [Array(4096).fill(0)] },
  };
  assert.throws(
    () => portfolio.allocateWeights(JSON.stringify(wideCov)),
    (error) =>
      error.kind === 'validation' &&
      error.code === 'limit_exceeded' &&
      /covariance axis/.test(error.message)
  );
  assert.throws(
    () => portfolio.allocateWeights(wideCov),
    (error) =>
      error.kind === 'validation' &&
      error.code === 'limit_exceeded' &&
      /workspace bytes/.test(error.message)
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...risk,
        risk_budget_controls: { tolerance: 1e-30, max_sweeps: 10 },
      }),
    (error) => error.kind === 'computation' && /did not converge/.test(error.message)
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...allocationCases.equal_large.request,
        strategies: [{ id: 'a' }, { id: 'b' }, { id: 'c' }],
      }),
    (error) => error.kind === 'computation'
  );
});

test('allocation pre-deserialization guards reject oversized JS objects before JSON serialization', () => {
  const inverse = allocationCases.inverse_subnormal.request;
  const risk = allocationCases.risk_initial.request;
  const isReturnHistoryLimit = (error) =>
    error.name === 'FinstackError' &&
    error.kind === 'validation' &&
    error.code === 'limit_exceeded' &&
    /return history bytes/.test(error.message);
  const isWorkspaceLimit = (error) =>
    error.name === 'FinstackError' &&
    error.kind === 'validation' &&
    error.code === 'limit_exceeded' &&
    /workspace bytes/.test(error.message);

  // Sparse arrays trigger TypeError ("array holes are not JSON") if json_text runs first;
  // hitting FinstackError/limit_exceeded proves pre-deserialization guards executed.
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...inverse,
        strategies: [{ id: 'a', returns: new Array(32_000_001) }],
      }),
    isReturnHistoryLimit
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...inverse,
        strategies: [
          { id: 'a', returns: new Array(20_000_000) },
          { id: 'b', returns: new Array(12_000_001) },
        ],
      }),
    isReturnHistoryLimit
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...risk,
        covariance: { ...risk.covariance, values: [new Array(4096)] },
      }),
    isWorkspaceLimit
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...risk,
        covariance: { ...risk.covariance, strategy_ids: new Array(4096) },
      }),
    isWorkspaceLimit
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...risk,
        covariance: { ...risk.covariance, values: new Float64Array(4096) },
      }),
    isWorkspaceLimit
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...inverse,
        sample: { ...inverse.sample, dates: new Array(32_000_002) },
      }),
    isReturnHistoryLimit
  );
  assert.throws(
    () =>
      portfolio.allocateWeights({
        ...inverse,
        strategies: [{ id: 'a', returns: new DataView(new ArrayBuffer(16)) }],
      }),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
  assert.throws(
    () =>
      portfolio.validateWeightAllocationResult({
        source: {
          ...inverse,
          strategies: [{ id: 'a', returns: new Array(32_000_001) }],
        },
      }),
    isReturnHistoryLimit
  );

  // SLEEVE_BYTES (4096) caps strategies and allocations at 125_000 pre-iteration / pre-json_text,
  // and sample.dates at 32_000_001 hits the combined 1-sleeve workspace limit.
  {
    let touched = false;
    assert.throws(
      () =>
        portfolio.allocateWeights({
          scheme: 'equal',
          total_capital: '1000',
          capital_decimal_places: 2,
          strategies: new Array(125_001),
          get unrelated() {
            touched = true;
            throw new Error('json_text reached');
          },
        }),
      isWorkspaceLimit
    );
    assert.equal(touched, false);
  }
  {
    let touched = false;
    assert.throws(
      () =>
        portfolio.validateWeightAllocationResult({
          source: {},
          allocations: new Array(125_001),
          get unrelated() {
            touched = true;
            throw new Error('json_text reached');
          },
        }),
      isWorkspaceLimit
    );
    assert.equal(touched, false);
  }
  {
    let touched = false;
    const strategies = new Array(100_000).fill({ id: 's', returns: new Array(100) });
    assert.throws(
      () =>
        portfolio.allocateWeights({
          ...inverse,
          strategies,
          get unrelated() {
            touched = true;
            throw new Error('json_text reached');
          },
        }),
      isWorkspaceLimit
    );
    assert.equal(touched, false);
  }
  {
    let touched = false;
    assert.throws(
      () =>
        portfolio.allocateWeights({
          ...inverse,
          sample: { ...inverse.sample, dates: new Array(32_000_001) },
          get unrelated() {
            touched = true;
            throw new Error('json_text reached');
          },
        }),
      isWorkspaceLimit
    );
    assert.equal(touched, false);
  }

  // Shadowed own `.length` on TypedArrays cannot bypass the intrinsic [[ArrayLength]] guard.
  {
    const shadowedReturns = new Uint8Array(32_000_001);
    Object.defineProperty(shadowedReturns, 'length', { value: 1 });
    let touched = false;
    assert.throws(
      () =>
        portfolio.allocateWeights({
          ...inverse,
          strategies: [{ id: 'a', returns: shadowedReturns }],
          get unrelated() {
            touched = true;
            throw new Error('json_text reached');
          },
        }),
      isReturnHistoryLimit
    );
    assert.equal(touched, false);
  }
  {
    const shadowedCov = new Float64Array(2500);
    Object.defineProperty(shadowedCov, 'length', { value: 1 });
    for (const values of [shadowedCov, [shadowedCov]]) {
      let touched = false;
      assert.throws(
        () =>
          portfolio.allocateWeights({
            ...risk,
            covariance: { ...risk.covariance, values },
            get unrelated() {
              touched = true;
              throw new Error('json_text reached');
            },
          }),
        isWorkspaceLimit
      );
      assert.equal(touched, false);
    }
  }
  {
    const shadowedSleeves = new Uint8Array(125_001);
    Object.defineProperty(shadowedSleeves, 'length', { value: 1 });
    let touched = false;
    assert.throws(
      () =>
        portfolio.validateWeightAllocationResult({
          source: {},
          allocations: shadowedSleeves,
          get unrelated() {
            touched = true;
            throw new Error('json_text reached');
          },
        }),
      isWorkspaceLimit
    );
    assert.equal(touched, false);
  }

  // Cross-realm Arrays fail `instanceof Array` yet pass `Array.isArray`; row loops
  // must still enforce pre-deserialization guards before json_text runs.
  {
    const CrossRealmArray = vm.runInNewContext('Array');
    {
      let touched = false;
      assert.throws(
        () =>
          portfolio.allocateWeights({
            ...inverse,
            strategies: CrossRealmArray.of({ id: 'a', returns: new Uint8Array(32_000_001) }),
            get unrelated() {
              touched = true;
              throw new Error('json_text reached');
            },
          }),
        isReturnHistoryLimit
      );
      assert.equal(touched, false);
    }
    {
      let touched = false;
      assert.throws(
        () =>
          portfolio.allocateWeights({
            ...risk,
            covariance: {
              ...risk.covariance,
              values: CrossRealmArray.of(new Float64Array(4096)),
            },
            get unrelated() {
              touched = true;
              throw new Error('json_text reached');
            },
          }),
        isWorkspaceLimit
      );
      assert.equal(touched, false);
    }
  }
});

test('allocation replay rejects contradictions that pass structural validation', () => {
  const fixed = portfolio.allocateWeights(allocationCases.fixed_ordinary.request);
  fixed.allocations[0].weight = 0.99;
  fixed.allocations[1].weight = 0.01;
  const risk = portfolio.allocateWeights(allocationCases.risk_initial.request);
  risk.diagnostics.risk_budget.max_relative_error = 0;
  const inverse = portfolio.allocateWeights(allocationCases.inverse_subnormal.request);
  inverse.source.strategies[0].returns[1] = 1e-323;
  for (const tampered of [fixed, risk, inverse]) {
    assert.deepEqual(
      portfolio.schema.validate('weight_allocation_result.schema.json', tampered).has_errors,
      false
    );
    assert.throws(
      () => portfolio.validateWeightAllocationResult(tampered),
      (error) => error.kind === 'validation'
    );
  }
});

test('allocateWeights solves CCD risk budgeting, exact 7e28 apportionment, and distinguishes validation vs computation errors', () => {
  const rb = portfolio.allocateWeights({
    scheme: 'risk_budget',
    total_capital: '1000',
    capital_decimal_places: 2,
    strategies: [
      { id: 'a', risk_budget: '0.5' },
      { id: 'b', risk_budget: '0.5' },
    ],
    covariance: {
      strategy_ids: ['a', 'b'],
      column_ids: ['a', 'b'],
      cutoff: '2025-01-03',
      currency: 'USD',
      return_basis: 'simple_total_return',
      values: [
        [1.0, -1.5],
        [-1.5, 4.0],
      ],
      horizon: 'annual',
      source: 'sample',
    },
    risk_budget_controls: { tolerance: 1e-10, max_sweeps: 1000 },
  });
  assert.ok(Math.abs(rb.allocations[0].weight - 0.6666666666666666) <= 1e-12);
  assert.ok(Math.abs(rb.allocations[1].weight - 0.3333333333333333) <= 1e-12);
  assert.equal(rb.allocations[0].capital, '666.67');
  assert.equal(rb.allocations[1].capital, '333.33');
  assert.equal(rb.diagnostics.risk_budget.sweeps, 0);

  const huge = portfolio.allocateWeights({
    scheme: 'equal',
    total_capital: '70000000000000000000000000000',
    capital_decimal_places: 0,
    strategies: [{ id: 'a' }, { id: 'b' }, { id: 'c' }],
  });
  assert.deepEqual(
    huge.allocations.map((row) => row.capital),
    [
      '23333333333333333333333333334',
      '23333333333333333333333333333',
      '23333333333333333333333333333',
    ]
  );

  assert.throws(
    () =>
      portfolio.allocateWeights({
        scheme: 'risk_budget',
        total_capital: '1000',
        capital_decimal_places: 2,
        strategies: [
          { id: 'a', risk_budget: '0.5' },
          { id: 'b', risk_budget: '0.5' },
        ],
        covariance: {
          strategy_ids: ['a', 'b'],
          column_ids: ['a', 'b'],
          cutoff: '2025-01-03',
          currency: 'USD',
          return_basis: 'simple_total_return',
          values: [
            [1.0, 1.0],
            [1.0, 1.0],
          ],
          horizon: 'annual',
          source: 'sample',
        },
        risk_budget_controls: { tolerance: 1e-10, max_sweeps: 1000 },
      }),
    (error) => error.kind === 'validation' && /strictly positive definite/.test(error.message)
  );

  assert.throws(
    () =>
      portfolio.allocateWeights({
        scheme: 'fixed',
        total_capital: '1000',
        capital_decimal_places: 2,
        strategies: [
          { id: 'a', fixed_weight: '0.5000000004' },
          { id: 'b', fixed_weight: '0.5' },
        ],
      }),
    (error) => error.kind === 'validation' && /sum exactly to 1/.test(error.message)
  );

  assert.throws(
    () =>
      portfolio.allocateWeights({
        scheme: 'risk_budget',
        total_capital: '1000',
        capital_decimal_places: 2,
        strategies: [
          { id: 'a', risk_budget: '0.1' },
          { id: 'b', risk_budget: '0.9' },
        ],
        covariance: {
          strategy_ids: ['a', 'b'],
          column_ids: ['a', 'b'],
          cutoff: '2025-01-03',
          currency: 'USD',
          return_basis: 'simple_total_return',
          values: [
            [1.0, -0.999999],
            [-0.999999, 1.0],
          ],
          horizon: 'annual',
          source: 'sample',
        },
        risk_budget_controls: { tolerance: 1e-12, max_sweeps: 2 },
      }),
    (error) => error.kind === 'computation' && /did not converge/.test(error.message)
  );
});

const RATE_BASIS = {
  reporting_currency: 'USD',
  horizon_years: 1.0,
  sensitivity_units: ['rates_bp'],
  covariance_units: ['rates_bp'],
};
const DUAL_BASIS = {
  reporting_currency: 'USD',
  horizon_years: 1.0,
  sensitivity_units: ['rates_bp', 'equity_pct'],
  covariance_units: ['rates_bp', 'equity_pct'],
};
test('models.factor.risk.decomposeFactors consumes the canonical Python monetary matrix wire', () => {
  const sensitivities = {
    base_currency: 'EUR',
    position_ids: ['A', 'B'],
    factor_ids: ['F'],
    data: [[2.0], [3.0]],
  };
  const covariance = JSON.stringify({ factor_ids: ['F'], n: 1, data: [0.04] });
  const result = assertStructured(
    models.factor.risk.decomposeFactors(JSON.stringify(sensitivities), covariance, 'variance', {
      ...RATE_BASIS,
      reporting_currency: 'EUR',
    }),
    'factor decomposition'
  );
  assert.ok(Math.abs(result.total_risk - 1.0) < 1e-12);
  assert.deepEqual(
    result.position_factor_contributions.map((row) => row.position_id),
    ['A', 'B']
  );
  // Exposure 5, covariance 0.04, so q is 0.2. Check each position against its own allocation.
  assert.ok(Math.abs(result.position_factor_contributions[0].risk_contribution - 0.4) < 1e-12);
  assert.ok(Math.abs(result.position_factor_contributions[1].risk_contribution - 0.6) < 1e-12);
  assert.equal(result.measure, 'variance');
  // Unit volatility. Standard-normal 99th percentile and 2.5% conditional lower tail.
  for (const [measure, expected] of [
    ['volatility', 1.0],
    [{ var: { confidence: 0.99 } }, -2.3263478740408408],
    [{ expected_shortfall: { confidence: 0.975 } }, -2.337802792201414],
  ]) {
    const measured = models.factor.risk.decomposeFactors(
      JSON.stringify(sensitivities),
      covariance,
      measure,
      { ...RATE_BASIS, reporting_currency: 'EUR' }
    );
    assert.deepEqual(measured.measure, measure);
    assert.ok(Math.abs(measured.total_risk - expected) < 1e-12);
  }
});

test('original hazard coordinates cannot be relabelled as spreads', () => {
  const matrix = {
    base_currency: 'USD',
    position_ids: ['bond'],
    factor_ids: ['H'],
    sensitivity_units: ['hazard_bp'],
    data: [[-2]],
  };
  const covariance = models.factor.factorCovarianceMatrix(['H'], [[9]]);
  const decompose = models.factor.risk.decomposeFactors;
  const hazard = {
    ...RATE_BASIS,
    sensitivity_units: ['hazard_bp'],
    covariance_units: ['hazard_bp'],
  };
  // A two-dollar delta with three hazard bp of standard deviation has six dollars of volatility.
  assert.equal(decompose(matrix, covariance, 'volatility', hazard).total_risk, 6);
  const spread = {
    ...RATE_BASIS,
    sensitivity_units: ['credit_bp'],
    covariance_units: ['credit_bp'],
  };
  assert.throws(
    () => decompose(JSON.stringify(matrix), covariance, 'volatility', spread),
    /original shock units/
  );
  assert.throws(
    () => decompose({ ...matrix, sensitivity_units: [] }, covariance, 'volatility', hazard),
    /sensitivity_units/
  );
});

test('tail risk factories validate confidence before decomposition', () => {
  const risk = models.factor.risk;
  const es = risk.riskMeasureExpectedShortfall(0.975);
  assert.deepEqual(es, { expected_shortfall: { confidence: 0.975 } });
  assert.deepEqual(risk.riskMeasureVar(0.99), { var: { confidence: 0.99 } });
  assert.throws(() => risk.riskMeasureVar(1.0), /confidence/);
  assert.deepEqual(
    risk.decomposeFactors(SENSITIVITY_WIRE, SENSITIVITY_COVARIANCE, es, DUAL_BASIS).measure,
    es
  );
});

test('models.factor.risk.decomposeFactors rejects malformed matrices and missing reporting currency', () => {
  const valid = { base_currency: 'USD', position_ids: ['P'], factor_ids: ['F'], data: [[2.0]] };
  const covariance = JSON.stringify({ factor_ids: ['F'], n: 1, data: [0.04] });
  for (const data of [[], [[], []], [[]], [[2.0, 3.0]], [2.0], [[null]]]) {
    assert.throws(() =>
      models.factor.risk.decomposeFactors(
        JSON.stringify({ ...valid, data }),
        covariance,
        'variance',
        RATE_BASIS
      )
    );
  }
  for (const extra of [{ n_factors: 1 }, { unexpected: true }, { base_currency: 'BAD' }]) {
    assert.throws(() =>
      models.factor.risk.decomposeFactors(
        JSON.stringify({ ...valid, ...extra }),
        covariance,
        'variance',
        RATE_BASIS
      )
    );
  }
  const missingCurrency = { position_ids: ['P'], factor_ids: ['F'], data: [[2.0]] };
  assert.throws(() =>
    models.factor.risk.decomposeFactors(
      JSON.stringify(missingCurrency),
      covariance,
      'variance',
      RATE_BASIS
    )
  );
});

test('models.factor.risk handles cancellation permutations and zero-risk hedged books', () => {
  const ones = [
    [1, 1, 1],
    [1, 1, 1],
    [1, 1, 1],
  ];
  const res = models.factor.risk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: ['P1', 'P2', 'P3'],
    confidence: 0.95,
    source: { kind: 'parametric', weights: [1e16, 1.0, -1e16], covariance: ones },
  });
  assert.ok(Math.abs(res.decomposition.portfolio_var - -1.6448536269514724) < 1e-12);
  assert.ok(Math.abs(res.decomposition.portfolio_es - -2.062712807507425) < 1e-12);

  const hedged = models.factor.risk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: ['A', 'B'],
    confidence: 0.95,
    source: {
      kind: 'parametric',
      weights: [1.0, -1.0],
      covariance: [
        [1.0, 1.0],
        [1.0, 1.0],
      ],
      compute_incremental: true,
    },
  });
  assert.equal(hedged.decomposition.portfolio_var, 0.0);
  assert.equal(hedged.decomposition.var_contributions[0].relative_var, null);
  assert.equal(hedged.decomposition.var_contributions[0].marginal_var, null);
  assert.ok(
    Math.abs(hedged.decomposition.var_contributions[0].incremental_var - 1.6448536269514724) < 1e-12
  );
});

// Runtime arity gate. An extra argument is silently discarded at the JS
// boundary, so pinning Function.length keeps these exports at the arity their
// callers rely on; the declarations come from the same Rust signatures.
test('portfolio Campisi exports keep their declared arity', () => {
  assert.equal(portfolio.campisiAttribution.length, 3);
  assert.equal(portfolio.campisiCarinoLink.length, 1);
  assert.equal(portfolio.fiAttributionResultReconciliationCheck.length, 2);
});

// Same arity gate as above, for the credit excess-return / grid-attribution /
// factor-Brinson surfaces.
test('portfolio credit excess / grid / factor-Brinson exports keep their declared arity', () => {
  assert.equal(portfolio.cellReturnsFromReference.length, 3);
  assert.equal(portfolio.cellReturnsFromCurves.length, 6);
  assert.equal(portfolio.excessReturns.length, 2);
  assert.equal(portfolio.gridAttribution.length, 3);
  assert.equal(portfolio.gridCarinoLink.length, 1);
  assert.equal(portfolio.brinsonFachler.length, 2);
  assert.equal(portfolio.factorBrinsonAttribution.length, 2);
});

test('analytics.constrainedLeastSquares keeps its declared arity', () => {
  assert.equal(analytics.constrainedLeastSquares.length, 4);
});

const campisiSnapshot = (id, sector, weight, totalReturn, coupon, duration = 5) => ({
  id,
  sector,
  weight,
  total_return: totalReturn,
  opening_market_value: { amount: '80', currency: 'USD' },
  annual_coupon: { amount: coupon, currency: 'USD' },
  treasury: {
    sensitivity_basis: 'UST 5Y settlement yield',
    duration,
    opening: { basis: 'UST 5Y settlement yield', rate: 0.03 },
    closing: { basis: 'UST 5Y settlement yield', rate: 0.031 },
  },
  spread: null,
});
const CAMPISI_PORTFOLIO = [
  campisiSnapshot('P-GOVT', 'GOVT', '0.6', 0.016, '4'),
  campisiSnapshot('P-CORP', 'CORP', '0.4', 0.012, '6', 4),
];
const CAMPISI_BENCHMARK = [
  campisiSnapshot('B-GOVT', 'GOVT', '0.5', 0.015, '4'),
  campisiSnapshot('B-CORP', 'CORP', '0.5', 0.011, '5.5', 4.5),
];
const campisiConfig = (start = '2025-01-01', end = '2025-03-15', sectors = ['GOVT', 'CORP']) => ({
  start,
  end,
  sectors,
  currency: 'USD',
  basis: {
    portfolio_series_id: 'portfolio',
    benchmark_series_id: 'benchmark',
    return_policy: 'reinvested',
    valuation: 'dirty-settlement',
    fx: 'native USD',
    fees: 'net',
  },
});

const brinsonConfig = (start = '2025-01-01', end = '2025-04-01') => ({
  start,
  end,
  currency: 'USD',
  basis: {
    portfolio_series_id: 'PORT',
    benchmark_series_id: 'BENCH',
    return_policy: 'total_return',
    valuation: 'dirty settlement',
    fx: 'native USD',
    fees: 'net of fees',
  },
});

const brinsonPeriod = (wpA, wbA, rpA, rbA, rpB, rbB) => [
  {
    sector: 'A',
    portfolio_weight: wpA,
    benchmark_weight: wbA,
    portfolio_return: rpA,
    benchmark_return: rbA,
  },
  {
    sector: 'B',
    portfolio_weight: ((100 - Math.round(Number(wpA) * 100)) / 100).toFixed(2),
    benchmark_weight: ((100 - Math.round(Number(wbA) * 100)) / 100).toFixed(2),
    portfolio_return: rpB,
    benchmark_return: rbB,
  },
];

test('portfolio.brinsonLinked links raw sector periods to the compounded active return', () => {
  assert.equal(portfolio.brinsonLinked.length, 1);
  const periods = [
    {
      config: brinsonConfig('2025-01-01', '2025-04-01'),
      sectors: brinsonPeriod('0.7', '0.5', 0.1, 0.06, 0.04, 0.05),
    },
    {
      config: brinsonConfig('2025-04-01', '2025-07-01'),
      sectors: brinsonPeriod('0.6', '0.5', 0.02, 0.03, -0.01, 0.0),
    },
  ];
  const report = assertStructured(portfolio.brinsonLinked(periods), 'brinsonLinked result');
  const active = report.portfolio_return_compounded - report.benchmark_return_compounded;
  const linked = report.linked_allocation + report.linked_selection + report.linked_interaction;
  assert.ok(Math.abs(linked - active) < 1e-12, `${linked} vs ${active}`);
  assert.equal(report.periods.length, 2);
  assert.deepEqual(
    report.linked_sectors.map((row) => row.sector),
    ['A', 'B']
  );
  // Identical to linking each period's brinsonFachler result.
  assert.deepEqual(
    JSON.parse(JSON.stringify(report)),
    JSON.parse(
      JSON.stringify(
        portfolio.carinoLink(periods.map((p) => portfolio.brinsonFachler(p.sectors, p.config)))
      )
    )
  );
  assert.deepEqual(
    JSON.parse(JSON.stringify(portfolio.brinsonLinked(JSON.stringify(periods)))),
    JSON.parse(JSON.stringify(report))
  );

  const badSectors = brinsonPeriod('0.6', '0.5', 0.02, 0.03, -0.01, 0.0);
  badSectors[0].portfolio_weight = '0.9';
  assert.throws(
    () => portfolio.brinsonLinked([periods[0], { config: periods[1].config, sectors: badSectors }]),
    (error) => error.kind === 'validation' && /period 1/.test(error.message)
  );
  assert.throws(
    () => portfolio.brinsonLinked([]),
    (error) => error.kind === 'validation'
  );
  assert.throws(() =>
    portfolio.brinsonLinked([
      { config: periods[0].config, sectors: [{ ...periods[0].sectors[0], bogus: 1 }] },
    ])
  );
  assert.throws(() => portfolio.brinsonLinked(7), TypeError);
});

test('portfolio.campisiAttribution reconciles the five checked effects', () => {
  const result = assertStructured(
    portfolio.campisiAttribution(CAMPISI_PORTFOLIO, CAMPISI_BENCHMARK, campisiConfig()),
    'campisiAttribution result'
  );
  assert.ok(Math.abs(result.portfolio_components.carry - 0.012) < 1e-12);
  assert.ok(Math.abs(result.portfolio_components.treasury + 0.0046) < 1e-12);
  assert.ok(Math.abs(result.active_return - 0.0014) < 1e-12);
  const reconstructed =
    result.total_allocation +
    result.total_active_carry +
    result.total_active_treasury +
    result.total_active_spread +
    result.total_residual;
  assert.ok(Math.abs(reconstructed - result.active_return) < 1e-12);
  assert.deepEqual(result.source.config.sectors, ['GOVT', 'CORP']);

  const report = assertStructured(
    portfolio.fiAttributionResultReconciliationCheck(result, 1e-10),
    'fiAttributionResultReconciliationCheck result'
  );
  assert.equal(report.is_reconciled, true);
  assert.equal(report.tolerance, 1e-10);
  for (const tolerance of [-1, NaN, Infinity]) {
    assert.throws(() => portfolio.fiAttributionResultReconciliationCheck(result, tolerance));
  }
  const unknown = { ...result, bogus_field: 1 };
  assert.throws(() => portfolio.fiAttributionResultReconciliationCheck(unknown, 1e-10));
  assert.throws(() => portfolio.campisiCarinoLink([unknown]));
});

test('portfolio.campisiAttribution rejects legacy inputs and inexact net weights', () => {
  assert.throws(() => portfolio.campisiAttribution(CAMPISI_PORTFOLIO, CAMPISI_BENCHMARK, {}));
  assert.throws(() =>
    portfolio.campisiAttribution(CAMPISI_PORTFOLIO, CAMPISI_BENCHMARK, {
      ...campisiConfig(),
      period_years: 0.25,
    })
  );
  const short = structuredClone(CAMPISI_PORTFOLIO);
  short[0].weight = '0.599999999999999999999';
  assert.throws(
    () => portfolio.campisiAttribution(short, CAMPISI_BENCHMARK, campisiConfig()),
    /weights must sum to one/
  );
});

test('portfolio.campisiCarinoLink links exact periods of unequal length', () => {
  const jan = portfolio.campisiAttribution(
    CAMPISI_PORTFOLIO,
    CAMPISI_BENCHMARK,
    campisiConfig('2025-01-01', '2025-02-01')
  );
  const feb = portfolio.campisiAttribution(
    CAMPISI_PORTFOLIO,
    CAMPISI_BENCHMARK,
    campisiConfig('2025-02-01', '2025-03-01')
  );
  assert.notEqual(jan.total_active_carry, feb.total_active_carry);
  const linked = assertStructured(
    portfolio.campisiCarinoLink([jan, feb]),
    'campisiCarinoLink result'
  );
  const geometric = linked.portfolio_return_compounded - linked.benchmark_return_compounded;
  const reconstructed =
    linked.linked_allocation +
    linked.linked_active_carry +
    linked.linked_active_treasury +
    linked.linked_active_spread +
    linked.linked_residual;
  assert.ok(Math.abs(reconstructed - geometric) < 1e-10);
  assert.equal(linked.periods.length, 2);
  assert.throws(() => portfolio.campisiCarinoLink([jan, jan]), /contiguous/);
  assert.throws(() => portfolio.campisiCarinoLink([feb, jan]), /contiguous/);
  assert.throws(() => portfolio.campisiCarinoLink([CAMPISI_PORTFOLIO]));
});

test('portfolio.campisiCarinoLink rejects a tampered result independently of tolerance', () => {
  const result = portfolio.campisiAttribution(
    CAMPISI_PORTFOLIO,
    CAMPISI_BENCHMARK,
    campisiConfig()
  );
  const badActive = { ...result, active_return: result.active_return + 0.001 };
  const badSector = structuredClone(result);
  badSector.sectors[0].residual += 0.001;
  badSector.sectors[0].total_active += 0.001;
  for (const value of [badActive, badSector]) {
    assert.throws(() => portfolio.campisiCarinoLink([value]), /source observations/);
    assert.throws(
      () => portfolio.fiAttributionResultReconciliationCheck(value, 1),
      /source observations/
    );
  }
});

test('portfolio.campisiAttribution distinguishes zero net weight from an absent side', () => {
  const core = campisiSnapshot('CORE', 'CORE', '1', 0.015, '4.8');
  const hedge = [
    campisiSnapshot('LONG', 'HEDGE', '0.5', 0.04, '6'),
    campisiSnapshot('SHORT', 'HEDGE', '-0.5', 0.01, '2'),
  ];
  const config = campisiConfig('2025-01-01', '2025-03-15', ['HEDGE', 'CORE']);
  assert.throws(
    () => portfolio.campisiAttribution([core, ...hedge], [core], config),
    /HEDGE.*zero, or numerically near zero/
  );
  const oneSided = [
    { ...core, weight: '0.8' },
    campisiSnapshot('EXTRA', 'HEDGE', '0.2', 0.021, '7'),
  ];
  const result = portfolio.campisiAttribution(oneSided, [core], config);
  assert.deepEqual(
    result.sectors.map((s) => s.sector),
    ['HEDGE', 'CORE']
  );
  assert.equal(result.sectors[0].benchmark_weight, 0);
  assert.equal(result.sectors[0].benchmark_return, null);
  assert.equal(result.sectors[0].benchmark_comparator, 0.015);
});

// Credit excess returns, hierarchical grid attribution, and factor-Brinson
// (Dynkin, Hyman & Vankudre 1998; Carino 1999; Jeet & Partani 2023).

// Lehman Brothers Fixed Income Research (1998), Figure B-1: populated
// duration cells of May 1997 Treasury returns by duration, width 0.5y.
const LEHMAN_B1_REFERENCE = JSON.stringify(
  [
    [0.25, 0.0054],
    [0.75, 0.0059],
    [1.25, 0.0066],
    [1.75, 0.0071],
    [2.25, 0.0073],
    [2.75, 0.0075],
    [3.25, 0.0078],
    [3.75, 0.0078],
    [4.25, 0.008],
    [4.75, 0.0092],
    [5.25, 0.0097],
    [5.75, 0.0103],
    [6.25, 0.0111],
    [6.75, 0.0105],
    [7.25, 0.0105],
    [9.25, 0.011],
    [9.75, 0.0111],
    [10.25, 0.0111],
    [10.75, 0.0115],
    [11.25, 0.0118],
    [11.75, 0.0121],
    [12.25, 0.0116],
  ].map(([duration, total_return]) => ({ duration, total_return }))
);
const lehmanCellConfig = JSON.stringify({ width: 0.5 });

test('portfolio.cellReturnsFromReference + excessReturns reproduce the Lehman Figure B-2 values', () => {
  const table = assertStructured(
    portfolio.cellReturnsFromReference(LEHMAN_B1_REFERENCE, 'UST', lehmanCellConfig),
    'cellReturnsFromReference result'
  );
  assert.equal(table.base_label, 'UST');
  assert.equal(table.cells[0].label, '0.0-0.5');

  const positions = JSON.stringify([
    { id: 'Colombia', weight: '0.2', duration: 5.16, total_return: 0.0225 },
    { id: 'RiteAid', weight: '0.2', duration: 6.71, total_return: 0.0172 },
    { id: 'NewsAM', weight: '0.2', duration: 9.58, total_return: 0.0182 },
    { id: 'Delta', weight: '0.2', duration: 9.81, total_return: 0.0102 },
    { id: 'Quebec', weight: '0.2', duration: 11.08, total_return: 0.0185 },
  ]);
  const result = assertStructured(
    portfolio.excessReturns(positions, JSON.stringify(table)),
    'excessReturns result'
  );
  assert.ok(Math.abs(result.portfolio_excess_return - 0.00648) < 1e-9);
  assert.equal(result.positions[0].cell, '5.0-5.5');
  assert.ok(
    Math.abs(
      result.portfolio_excess_return -
        (result.portfolio_total_return - result.portfolio_base_return)
    ) < 1e-9
  );
});

test('portfolio.excessReturns fails closed on a duration outside the table range, naming the position', () => {
  const tableJson = JSON.stringify(
    portfolio.cellReturnsFromReference(LEHMAN_B1_REFERENCE, 'UST', lehmanCellConfig)
  );
  const farPosition = JSON.stringify([
    { id: 'X', weight: '1.0', duration: 99.0, total_return: 0.01 },
  ]);
  assert.throws(() => portfolio.excessReturns(farPosition, tableJson), /X/);
});

test('portfolio.excessReturns validates hand-built duration cell tables', () => {
  const positions = JSON.stringify([
    { id: 'P', weight: '1.0', duration: 0.75, total_return: 0.03 },
  ]);
  const overlapping = JSON.stringify({
    base_label: 'CUSTOM',
    cells: [
      { label: 'first', lower: 0.0, upper: 1.0, base_return: 0.01, observed: true },
      { label: 'second', lower: 0.5, upper: 1.5, base_return: 0.02, observed: true },
    ],
  });
  assert.throws(() => portfolio.excessReturns(positions, overlapping), /cell\[1\].*overlaps/);
});

test('portfolio.excessReturns rejects empty and duplicate inbound cell labels', () => {
  const positions = JSON.stringify([
    { id: 'P', weight: '1.0', duration: 0.25, total_return: 0.03 },
  ]);
  const table = (labels) =>
    JSON.stringify({
      base_label: 'CUSTOM',
      cells: [
        { label: labels[0], lower: 0.0, upper: 1.0, base_return: 0.01, observed: true },
        { label: labels[1], lower: 1.0, upper: 2.0, base_return: 0.02, observed: true },
      ],
    });

  assert.throws(
    () => portfolio.excessReturns(positions, table(['', 'long'])),
    /cell\[0\].*non-empty/
  );
  assert.throws(
    () => portfolio.excessReturns(positions, table(['duplicate', 'duplicate'])),
    /cell\[1\].*unique/
  );
});

test('portfolio.cellReturnsFromReference rejects an empty reference universe', () => {
  assert.throws(() => portfolio.cellReturnsFromReference('[]', 'UST', lehmanCellConfig));
});

// FFI-level regression for the Minor-2 finding: a units mistake (e.g. days
// instead of years) producing an astronomically large `duration` must fail
// closed with a clear error, not crash the WASM module with an unrecoverable
// panic ("capacity overflow") while allocating the duration grid.
test('portfolio.cellReturnsFromReference rejects an astronomically large duration, not a panic', () => {
  const reference = JSON.stringify([{ duration: 1e30, total_return: 0.01 }]);
  assert.throws(
    () => portfolio.cellReturnsFromReference(reference, 'UST', JSON.stringify({ width: 1.0 })),
    (error) => /sanity bound/.test(String(error))
  );
});

const flatCurveKnots = (id) =>
  new core.DiscountCurve({
    id,
    baseDate: '2024-01-01',
    knots: [0.0, 1.0, 0.25, 0.99004983, 0.5, 0.98019867, 1.25, 0.95122942, 1.5, 0.94176453],
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });

test('portfolio.cellReturnsFromCurves reproduces the flat-curve pure-carry values', () => {
  const start = flatCurveKnots('UST');
  const end = flatCurveKnots('UST');
  const table = assertStructured(
    portfolio.cellReturnsFromCurves(start, end, 0.25, 2.0, 'UST', JSON.stringify({ width: 1.0 })),
    'cellReturnsFromCurves result'
  );
  assert.equal(table.cells.length, 2);
  for (const cell of table.cells) {
    assert.ok(Math.abs(cell.base_return - 0.01005017) < 1e-6);
    assert.equal(cell.observed, true);
  }
});

// The mutation-catching argument-order test the task brief calls for:
// distinct start/end curves (4% -> 5%, rising rates) so swapping the two
// `DiscountCurve` arguments is not a no-op, unlike the pure-carry values
// above whose start === end.
test('portfolio.cellReturnsFromCurves distinguishes start and end curves under rising rates', () => {
  const start = new core.DiscountCurve({
    id: 'UST',
    baseDate: '2024-01-01',
    knots: [0.0, 1.0, 0.5, 0.98019867, 1.5, 0.94176453],
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const end = new core.DiscountCurve({
    id: 'UST',
    baseDate: '2024-01-01',
    knots: [0.0, 1.0, 0.25, 0.9875778, 1.25, 0.93941306],
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const table = portfolio.cellReturnsFromCurves(
    start,
    end,
    0.25,
    2.0,
    'UST',
    JSON.stringify({ width: 1.0 })
  );
  assert.ok(Math.abs(table.cells[0].base_return - 0.0075281983) < 1e-8);
  assert.ok(Math.abs(table.cells[1].base_return - -0.00249688) < 1e-8);
});

test('portfolio.cellReturnsFromCurves fails closed when a cell matures inside the holding period', () => {
  const knots = [0.0, 1.0, 0.25, 0.99004983, 0.5, 0.98019867];
  const start = new core.DiscountCurve({
    id: 'UST',
    baseDate: '2024-01-01',
    knots,
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const end = new core.DiscountCurve({
    id: 'UST',
    baseDate: '2024-01-01',
    knots,
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  assert.throws(() =>
    portfolio.cellReturnsFromCurves(start, end, 0.25, 0.5, 'UST', JSON.stringify({ width: 0.25 }))
  );
});

// Hand-derived fixture (finstack-quant/portfolio/src/grid_attribution.rs
// `grid_attribution_matches_hand_derived_values`): r^P=0.0293, r^B=0.0245,
// active=0.0048, curve=0.0021, sector=0.0004, selection=0.0023.
const GRID_CONFIG_1 = JSON.stringify(brinsonConfig('2025-01-01', '2025-04-01'));
const GRID_CONFIG_2 = JSON.stringify(brinsonConfig('2025-04-01', '2025-07-01'));
const gridPos = (cell, sector, weight, total_return) => ({ cell, sector, weight, total_return });
const GRID_PORTFOLIO = JSON.stringify([
  gridPos('0.0-3.0', 'GOVT', '0.2', 0.012),
  gridPos('0.0-3.0', 'CORP', '0.2', 0.025),
  gridPos('3.0-6.0', 'GOVT', '0.3', 0.028),
  gridPos('3.0-6.0', 'CORP', '0.3', 0.045),
]);
const GRID_BENCHMARK = JSON.stringify([
  gridPos('0.0-3.0', 'GOVT', '0.3', 0.01),
  gridPos('0.0-3.0', 'CORP', '0.2', 0.02),
  gridPos('3.0-6.0', 'GOVT', '0.25', 0.03),
  gridPos('3.0-6.0', 'CORP', '0.25', 0.04),
]);

test('portfolio.gridAttribution matches the hand-derived values and reconciles', () => {
  const result = assertStructured(
    portfolio.gridAttribution(GRID_PORTFOLIO, GRID_BENCHMARK, GRID_CONFIG_1),
    'gridAttribution result'
  );
  const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-12, `${a} vs ${b}`);
  close(result.portfolio_return, 0.0293);
  close(result.benchmark_return, 0.0245);
  close(result.active_return, 0.0048);
  close(result.total_curve, 0.0021);
  close(result.total_sector, 0.0004);
  close(result.total_selection, 0.0023);
  close(result.total_curve + result.total_sector + result.total_selection, result.active_return);
});

// Argument-order mutation gate: `portfolio`/`benchmark` are same-typed JSON
// arrays, and the case above has portfolio_return != benchmark_return, so
// swapping them changes every total.
test('portfolio.gridAttribution is not invariant under swapping portfolio and benchmark', () => {
  const swapped = portfolio.gridAttribution(GRID_BENCHMARK, GRID_PORTFOLIO, GRID_CONFIG_1);
  assert.notEqual(swapped.active_return, 0.0048);
  assert.ok(Math.abs(swapped.active_return - -0.0048) < 1e-12);
});

test('portfolio.gridAttribution fails closed on a zero-net-weight bucket, naming cell/sector/side', () => {
  const portfolioPositions = JSON.stringify([
    gridPos('0.0-3.0', 'GOVT', '0.5', 0.01),
    gridPos('0.0-3.0', 'GOVT', '-0.5', 0.02),
    gridPos('0.0-3.0', 'CORP', '1.0', 0.03),
  ]);
  const benchmarkPositions = JSON.stringify([gridPos('0.0-3.0', 'CORP', '1.0', 0.025)]);
  assert.throws(
    () => portfolio.gridAttribution(portfolioPositions, benchmarkPositions, GRID_CONFIG_1),
    (error) =>
      /0\.0-3\.0/.test(String(error)) &&
      /GOVT/.test(String(error)) &&
      /Portfolio/.test(String(error))
  );
});

// FFI-level regression for the whole-branch review's Important-1 finding: an
// exact-equality-only guard would let a benchmark cell netting to `eps`
// (not `0.0`) through, and `weighted_return / weight` would then blow up
// without bound as `eps` shrinks. Re-pins the Rust
// `near_zero_net_weight_bucket_fails_closed_before_rate_blows_up` fixture
// through the WASM facade: `eps = 1e-8` (ratio ~1e-8, far below the 1e-6
// relative bound) must be rejected, naming the cell and the side.
test('portfolio.gridAttribution fails closed on a near-zero (not just exact-zero) net weight', () => {
  const portfolioPositions = JSON.stringify([
    gridPos('X', 'GOVT', '0.5', 0.018),
    gridPos('Y', 'GOVT', '0.5', 0.02),
  ]);
  const benchmarkPositions = JSON.stringify([
    gridPos('X', 'GOVT', '0.5', 0.02),
    gridPos('X', 'CORP', '-0.49999999', 0.01),
    gridPos('Y', 'GOVT', '0.99999999', 0.015),
  ]);
  assert.throws(
    () => portfolio.gridAttribution(portfolioPositions, benchmarkPositions, GRID_CONFIG_1),
    (error) => /bucket 'X'/.test(String(error)) && /Benchmark/.test(String(error))
  );
});

test('portfolio.gridCarinoLink reconstructs the geometrically compounded active return over two periods', () => {
  const period1 = portfolio.gridAttribution(GRID_PORTFOLIO, GRID_BENCHMARK, GRID_CONFIG_1);
  const period2 = portfolio.gridAttribution(GRID_PORTFOLIO, GRID_BENCHMARK, GRID_CONFIG_2);
  const linked = assertStructured(
    portfolio.gridCarinoLink(JSON.stringify([period1, period2])),
    'gridCarinoLink result'
  );
  const close = (a, b, tol) => assert.ok(Math.abs(a - b) < tol, `${a} vs ${b}`);
  close(linked.portfolio_return_compounded, 0.05945849, 1e-8);
  close(linked.benchmark_return_compounded, 0.04960025, 1e-8);
  close(
    linked.active_return_compounded,
    linked.portfolio_return_compounded - linked.benchmark_return_compounded,
    1e-12
  );
  const sum = linked.linked_curve + linked.linked_sector + linked.linked_selection;
  close(sum, linked.portfolio_return_compounded - linked.benchmark_return_compounded, 1e-12);
  assert.equal(linked.periods.length, 2);
});

test('portfolio.gridCarinoLink rejects an empty period array', () => {
  assert.throws(() => portfolio.gridCarinoLink('[]'), /at least one period/);
});

test('portfolio.gridCarinoLink rejects inconsistent result contracts', () => {
  const period = portfolio.gridAttribution(GRID_PORTFOLIO, GRID_BENCHMARK, GRID_CONFIG_1);

  const badActive = { ...period, active_return: period.active_return + 0.001 };
  assert.throws(
    () => portfolio.gridCarinoLink(JSON.stringify([badActive])),
    /disagrees with its source observations/
  );

  const badTotal = { ...period, total_selection: period.total_selection + 0.001 };
  assert.throws(
    () => portfolio.gridCarinoLink(JSON.stringify([badTotal])),
    /disagrees with its source observations/
  );
});

// Jeet & Partani (2023) Exhibits 1-2, binary sector-indicator exposures:
// A -> Healthcare, B -> Energy, C -> Healthcare.
const FACTOR_BRINSON_INPUT = JSON.stringify({
  asset_ids: ['A', 'B', 'C'],
  asset_returns: [0.05, 0.02, 0.01],
  exposures: [0.0, 1.0, 1.0, 0.0, 0.0, 1.0],
  factor_names: ['Energy', 'Healthcare'],
  portfolio_weights: ['1.25', '-0.3', '0.05'],
  benchmark_weights: ['0.6', '0.3', '0.1'],
});
const FACTOR_BRINSON_F_B = [0.02, 0.31 / 7.0];

test('portfolio.factorBrinsonAttribution matches the binary Jeet-Partani values', () => {
  const result = assertStructured(
    portfolio.factorBrinsonAttribution(FACTOR_BRINSON_INPUT, FACTOR_BRINSON_F_B),
    'factorBrinsonAttribution result'
  );
  const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-12, `${a} vs ${b}`);
  close(result.active_return, 0.02);
  close(result.allocation, 0.0145714285714286);
  close(result.selection, 0.0054285714285714);
  close(result.allocation + result.selection, result.active_return);
});

test('portfolio.factorBrinsonAttribution fails closed when factor_returns do not explain the benchmark', () => {
  assert.throws(
    () => portfolio.factorBrinsonAttribution(FACTOR_BRINSON_INPUT, [0.05, 0.01]),
    /constrained_least_squares/
  );
});

// Jeet & Partani (2023) Exhibit 1 hand-derivation:
// f = (0.02 + 0.3*lambda, 0.03 + 0.35*lambda) = (0.0289552239, 0.0404477612).
test('analytics.constrainedLeastSquares matches the binary hand-derived values', () => {
  const f = analytics.constrainedLeastSquares(
    [0.0, 1.0, 1.0, 0.0, 0.0, 1.0],
    2,
    [0.05, 0.02, 0.01],
    [0.6, 0.3, 0.1]
  );
  assert.ok(f instanceof Float64Array);
  assert.equal(f.length, 2);
  assert.ok(Math.abs(f[0] - 0.0289552239) < 1e-9);
  assert.ok(Math.abs(f[1] - 0.0404477612) < 1e-9);
});

test('analytics.constrainedLeastSquares fails closed on orthogonal weights', () => {
  assert.throws(
    () => analytics.constrainedLeastSquares([1.0, -1.0], 1, [0.02, 0.01], [0.5, 0.5]),
    /constraint/i
  );
});

test('analytics.constrainedLeastSquares returns OLS when the constraint already holds', () => {
  const f = analytics.constrainedLeastSquares([1.0, -1.0], 1, [0.02, -0.02], [0.5, 0.5]);
  assert.ok(Math.abs(f[0] - 0.02) < 1e-15);
});

test('analytics.constrainedLeastSquares rejects fractional nFactors before conversion', () => {
  assert.throws(
    () => analytics.constrainedLeastSquares([1.0, -1.0], 1.5, [0.02, -0.02], [0.5, 0.5]),
    /^TypeError: nFactors: expected a non-negative whole number, got 1\.5$/
  );
});

test('analytics.constrainedLeastSquares rejects truncating nFactors before conversion', () => {
  assert.throws(
    () => analytics.constrainedLeastSquares([1.0, -1.0], 2 ** 32 + 1, [0.02, -0.02], [0.5, 0.5]),
    /^TypeError: nFactors: 4294967297 is out of range$/
  );
});

test('analytics.constrainedLeastSquares accepts Float64Array inputs, matching the plain-array result', () => {
  const f = analytics.constrainedLeastSquares(
    Float64Array.from([0.0, 1.0, 1.0, 0.0, 0.0, 1.0]),
    2,
    Float64Array.from([0.05, 0.02, 0.01]),
    Float64Array.from([0.6, 0.3, 0.1])
  );
  assert.ok(Math.abs(f[0] - 0.0289552239) < 1e-9);
  assert.ok(Math.abs(f[1] - 0.0404477612) < 1e-9);
});

// End-to-end workflow: fit f_b with `analytics.constrainedLeastSquares`
// against benchmark weights, then feed it into
// `portfolio.factorBrinsonAttribution` and confirm the completeness
// condition holds (no rejection) on the continuous (non-binary) exposures
// fixture — the workflow the brief's own doc comments describe.
test('constrainedLeastSquares output satisfies factorBrinsonAttribution completeness', () => {
  const exposures = [1.2, -0.8, 0.5, 1.2, -0.7, 0.7];
  const returns = [0.05, 0.02, 0.01];
  const benchmarkWeights = [0.6, 0.3, 0.1];
  const benchmarkWeightsWire = ['0.6', '0.3', '0.1'];
  const fB = analytics.constrainedLeastSquares(exposures, 2, returns, benchmarkWeights);

  const input = JSON.stringify({
    asset_ids: ['A', 'B', 'C'],
    asset_returns: returns,
    exposures,
    factor_names: ['Energy', 'Healthcare'],
    portfolio_weights: ['1.25', '-0.3', '0.05'],
    benchmark_weights: benchmarkWeightsWire,
  });
  const result = portfolio.factorBrinsonAttribution(input, fB);
  assert.ok(Math.abs(result.allocation - 0.00977) < 1e-4);
  assert.ok(Math.abs(result.selection - 0.010231) < 1e-4);
  assert.ok(Math.abs(result.allocation + result.selection - result.active_return) < 1e-12);
});

// Structured-return contract for the remaining portfolio computation results.
//
// Every export below used to hand back a JSON string. The assertions read a
// property directly (an ES2015 Map would yield `undefined`) and round-trip the
// value through `JSON.stringify` (a Map renders as `{}`).

const EMPTY_SPEC = JSON.stringify({
  id: 'facade_portfolio',
  name: 'Facade',
  base_currency: 'USD',
  as_of: '2024-01-15',
  entities: {},
  positions: [],
});
// An empty `MarketContext`. `MarketContextState` denies unknown fields and
// requires every key except `fx`, so the payload has to be spelled out in full.
const EMPTY_MARKET = JSON.stringify({
  schema_version: 1,
  curves: [],
  fx: null,
  surfaces: [],
  prices: {},
  series: [],
  inflation_indices: [],
  dividends: [],
  credit_indices: [],
  fx_delta_vol_surfaces: [],
  vol_cubes: [],
  hierarchy: null,
});

test('Portfolio.fromSpec round-trips objects and JSON through the canonical spec', () => {
  const original = portfolio.Portfolio.fromSpec(JSON.parse(EMPTY_SPEC));
  try {
    const canonical = original.toJson();
    assert.equal(typeof canonical, 'string', 'Portfolio.toJson is a wire surface');
    assert.equal(JSON.parse(canonical).id, 'facade_portfolio');
    const rebuilt = portfolio.Portfolio.fromSpec(canonical);
    try {
      assert.equal(rebuilt.toJson(), canonical);
    } finally {
      rebuilt.free();
    }
  } finally {
    original.free();
  }
});

test('portfolio.valuePortfolio returns a structured valuation', () => {
  const valuation = assertStructured(
    portfolio.valuePortfolio(
      portfolio.Portfolio.fromSpec(EMPTY_SPEC),
      portfolioCore.MarketContext.fromJson(EMPTY_MARKET),
      false
    ),
    'valuePortfolio result'
  );
  // Direct property reads: an ES2015 Map would yield `undefined` for all of
  // these, and `position_values` would not survive JSON.stringify.
  assert.equal(valuation.as_of, '2024-01-15');
  assert.deepEqual(valuation.position_values, {});
  assert.equal(valuation.total_base_currency.currency, 'USD');
  assert.equal(typeof valuation.fx_collapse_policy, 'string');

  const metrics = assertStructured(
    portfolio.aggregateMetrics(JSON.stringify(valuation)),
    'aggregateMetrics result'
  );
  assert.equal(typeof metrics, 'object');
});

test('portfolio.aggregateFullCashflows returns a structured ladder', () => {
  const ladder = assertStructured(
    portfolio.aggregateFullCashflows(
      portfolio.Portfolio.fromSpec(EMPTY_SPEC),
      portfolioCore.MarketContext.fromJson(EMPTY_MARKET),
      '2024-01-15',
      true
    ),
    'aggregateFullCashflows result'
  );
  assert.deepEqual(ladder.events, []);
  assert.deepEqual(ladder.issues, []);

  const handle = portfolio.Portfolio.fromSpec(EMPTY_SPEC);
  const built = assertStructured(
    portfolio.aggregateFullCashflows(
      handle,
      portfolioCore.MarketContext.fromJson(EMPTY_MARKET),
      '2024-01-15',
      true
    ),
    'aggregateFullCashflows result'
  );
  assert.deepEqual(built, ladder);
  handle.free();
});

test('portfolio.replayPortfolio returns a structured replay result', () => {
  const market = JSON.parse(EMPTY_MARKET);
  const snapshots = JSON.stringify([
    { date: '2024-01-15', market },
    { date: '2024-01-16', market },
  ]);
  const config = JSON.stringify({ mode: 'pv_only', attribution_method: 'parallel' });
  const replay = assertStructured(
    portfolio.replayPortfolio(portfolio.Portfolio.fromSpec(EMPTY_SPEC), snapshots, config),
    'replayPortfolio result'
  );
  assert.equal(replay.steps.length, 2);
});

test('portfolio.brinsonFachler and carinoLink return structured attributions', () => {
  const sectors = JSON.stringify([
    {
      sector: 'A',
      portfolio_weight: '0.6',
      benchmark_weight: '0.4',
      portfolio_return: 0.08,
      benchmark_return: 0.06,
    },
    {
      sector: 'B',
      portfolio_weight: '0.4',
      benchmark_weight: '0.6',
      portfolio_return: 0.01,
      benchmark_return: 0.03,
    },
  ]);
  const single1 = assertStructured(
    portfolio.brinsonFachler(sectors, brinsonConfig('2025-01-01', '2025-04-01')),
    'brinsonFachler result'
  );
  const single2 = assertStructured(
    portfolio.brinsonFachler(sectors, brinsonConfig('2025-04-01', '2025-07-01')),
    'brinsonFachler result'
  );
  const reconstructed =
    single1.total_allocation + single1.total_selection + single1.total_interaction;
  assert.ok(Math.abs(reconstructed - single1.total_excess_return) < 1e-12);

  // carinoLink binds Rust `carino_link`: it links precomputed period results
  // (the brinsonFachler output), like campisiCarinoLink and gridCarinoLink.
  const linked = assertStructured(
    portfolio.carinoLink(JSON.stringify([single1, single2])),
    'carinoLink result'
  );
  const geometric = linked.portfolio_return_compounded - linked.benchmark_return_compounded;
  const sum = linked.linked_allocation + linked.linked_selection + linked.linked_interaction;
  assert.ok(Math.abs(sum - geometric) < 1e-10);
  assert.throws(
    () => portfolio.carinoLink(JSON.stringify([JSON.parse(sectors), JSON.parse(sectors)])),
    (error) => error instanceof Error && error.kind === 'validation'
  );
});

test('portfolio.twrrModifiedDietz treats omitted cashflows as none and rejects unknown keys', () => {
  const span = { start: '2024-01-01', end: '2024-01-11' };
  const bare = { ...span, beginning_market_value: 100.0, ending_market_value: 110.0 };
  assert.ok(Math.abs(portfolio.twrrModifiedDietz(JSON.stringify(bare)) - 0.1) < 1e-15);
  assert.equal(portfolio.twrrModifiedDietz(JSON.stringify({ ...bare, cashflows: [] })), 0.1);
  assert.throws(
    () =>
      portfolio.twrrModifiedDietz({
        ...span,
        beginning_market_value: 1,
        ending_market_value: 1e-20,
      }),
    /partial loss/
  );
  assert.equal(
    portfolio.twrrModifiedDietz({ ...span, beginning_market_value: 1, ending_market_value: 0 }),
    -1
  );
  assert.throws(
    () => portfolio.twrrModifiedDietz(JSON.stringify({ ...bare, bogus: 1 })),
    (error) => error.kind === 'validation' && /unknown field `bogus`/.test(error.message)
  );
});

test('portfolio.twrrModifiedDietz weights a dated flow by calendar days', () => {
  // USD 900 on 1 July 2024 keeps 184 of 366 days: 200 / (100 + 900 * 184/366) = 366/1011.
  const period = {
    start: '2024-01-01',
    end: '2025-01-01',
    beginning_market_value: 100,
    ending_market_value: 1200,
    cashflows: [{ date: '2024-07-01', amount: 900 }],
  };
  assert.equal(portfolio.twrrModifiedDietz(period), 0.3620178041543027);
  assert.throws(
    () =>
      portfolio.twrrModifiedDietz({ ...period, cashflows: [{ date: '2024-01-01', amount: 900 }] }),
    (error) => error.kind === 'validation' && /outside the period/.test(error.message)
  );
});

test('portfolio.twrrLinked returns a structured linked return', () => {
  const linked = assertStructured(
    portfolio.twrrLinked(JSON.stringify([0.05, 0.03]), ['2021-01-01', '2022-01-01', '2023-01-01']),
    'twrrLinked result'
  );
  assert.equal(linked.start, '2021-01-01');
  assert.equal(linked.end, '2023-01-01');
  assert.ok(Math.abs(linked.cumulative - 0.0815) < 1e-12);
  assert.ok(Math.abs(linked.annualised - 0.039951921965626254) < 1e-12);
  assert.equal(linked.is_annualised, true);
  assert.equal(linked.terminal_loss, false);
  assert.equal(linked.num_periods, 2);
  const short = portfolio.twrrLinked([0.05, 0.03], ['2023-03-01', '2023-09-01', '2024-02-29']);
  assert.equal(short.is_annualised, false);
  assert.equal(short.annualised, null);
});

test('linked returns preserve status through the bundled wire codec', () => {
  const fixture = new URL(
    '../../../finstack-quant/portfolio/tests/data/linked_return_status.json',
    import.meta.url
  );
  const codec = createWireCodec(facade.schema.get('linked_return.schema.json', 'bundled'));
  for (const { returns, dates, expected } of JSON.parse(readFileSync(fixture, 'utf8'))) {
    const linked = portfolio.twrrLinked(returns, dates);
    for (const actual of [linked, codec.parse(codec.stringify(linked))]) {
      for (const [key, value] of Object.entries(expected)) {
        if (key === 'annualised' && ![null, -1, 1e-17].includes(value)) {
          assert.ok(Math.abs(actual[key] - value) <= 4e-16);
        } else {
          assert.equal(actual[key], value, key);
        }
      }
    }
  }
});

test('portfolio.twrrLinked rejects an invalid date grid', () => {
  assert.throws(() => portfolio.twrrLinked([-1, 0.1], ['2021-01-01', '2021-07-01', '2022-01-01']));
  assert.throws(() =>
    portfolio.twrrLinked([1e308, 1e308], ['2021-01-01', '2021-07-01', '2022-01-01'])
  );
  assert.throws(
    () => portfolio.twrrLinked([Number.MIN_VALUE], ['2021-01-01', '2024-01-01']),
    /underflow/
  );
  assert.throws(
    () => portfolio.twrrLinked([0.05, 0.03], ['2024-01-01', '2025-01-01']),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
  assert.throws(
    () => portfolio.twrrLinked([0.05, 0.03], ['2024-01-01', '2024-01-01', '2025-01-01']),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
});

// Position ids / weights / covariance are all shared by the three
// decomposition entry points. The key sets and values below are asserted
// identically by finstack-quant-py/tests/test_factor_risk_wire.py: both hosts
// return the canonical Rust result types.
const VAR_IDS = ['A', 'B'];
const VAR_WEIGHTS = [0.6, 0.4];
const VAR_COVARIANCE = [
  [0.04, 0.01],
  [0.01, 0.09],
];
const DECOMPOSITION_KEYS = [
  'confidence',
  'es_contributions',
  'euler_residual',
  'method',
  'n_positions',
  'portfolio_es',
  'portfolio_var',
  'raw_portfolio_es',
  'raw_portfolio_var',
  'tail_mass',
  'var_allocation',
  'var_contributions',
];
const VAR_ROW_KEYS = [
  'component_var',
  'incremental_var',
  'marginal_var',
  'position_id',
  'relative_var',
];
const ES_ROW_KEYS = ['component_es', 'marginal_es', 'position_id', 'relative_es'];
// Parametric 95% VaR of the book above (losses negative), pinned in both hosts.
const PARAMETRIC_VAR_95 = -0.30150665010511113;

const parametric = (extra = {}, source = {}) =>
  models.factor.risk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: VAR_IDS,
    confidence: 0.95,
    source: { kind: 'parametric', weights: VAR_WEIGHTS, covariance: VAR_COVARIANCE, ...source },
    ...extra,
  });

test('models.factor.risk.positionRiskReport returns the canonical parametric PositionRiskDecomposition', () => {
  const report = assertStructured(parametric(), 'positionRiskReport result');
  assert.deepEqual(Object.keys(report).sort(), [
    'budget',
    'decomposition',
    'horizon_years',
    'stress',
    'units',
  ]);
  assert.equal(report.budget, null);
  assert.equal(report.stress, null);
  const { decomposition } = report;
  assert.deepEqual(Object.keys(decomposition).sort(), DECOMPOSITION_KEYS);
  assert.deepEqual(Object.keys(decomposition.var_contributions[0]).sort(), VAR_ROW_KEYS);
  assert.deepEqual(Object.keys(decomposition.es_contributions[0]).sort(), ES_ROW_KEYS);
  assert.equal(decomposition.confidence, 0.95);
  assert.equal(decomposition.method, 'parametric');
  assert.equal(decomposition.var_allocation, 'euler');
  assert.equal(decomposition.n_positions, 2);
  assert.ok(Math.abs(decomposition.portfolio_var - PARAMETRIC_VAR_95) < 1e-12);
  assert.equal(decomposition.var_contributions[0].position_id, 'A');
  assert.equal(decomposition.var_contributions[0].incremental_var, null);
  // Both weighted variance contributions are 0.0168, exactly half the book.
  assert.ok(Math.abs(decomposition.var_contributions[0].relative_var - 0.5) < 1e-12);
  assert.ok(Math.abs(decomposition.var_contributions[1].relative_var - 0.5) < 1e-12);

  const explicit = parametric(
    { confidence: 0.99, budget: { targets: { A: 0.5, B: 0.5 }, utilization_threshold: 1.2 } },
    { compute_incremental: true }
  );
  assert.equal(explicit.decomposition.confidence, 0.99);
  assert.equal(typeof explicit.decomposition.var_contributions[0].incremental_var, 'number');
  assert.equal(explicit.budget.positions.length, 2);
});

test('models.factor.risk.positionRiskReport decodes non-finite budget utilization as Infinity', () => {
  const report = parametric({
    budget: { targets: { A: 1.0, B: 0.0 }, utilization_threshold: 1.2 },
  });
  assert.equal(report.budget.positions[1].utilization, Number.POSITIVE_INFINITY);
});

test('historical risk preserves offsetting positions and equally weighted ties', () => {
  const a = [1e16, -9999999999999998, ...Array(38).fill(0)];
  const b = [-1e16, 9999999999999998, ...Array(38).fill(0)];
  const { decomposition } = models.factor.risk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: ['a', 'fee', 'b'],
    confidence: 0.95,
    source: { kind: 'historical', pnls: [a, Array(40).fill(-1), b] },
  });
  assert.equal(decomposition.portfolio_var, -1);
  assert.equal(decomposition.portfolio_es, -1);
  assert.deepEqual(
    decomposition.es_contributions.map((row) => row.component_es),
    [0.05, -1, -0.05]
  );

  // Worst [-100, -50, -10] at mass 2.5 keeps raw_portfolio_var = -10 and raw_portfolio_es = -62.
  const eight = [-100, -50, -10, 0, 0, 0, 0, 0];
  const rawDecomp = models.factor.risk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: ['P'],
    confidence: 0.6875,
    source: { kind: 'historical', pnls: [eight] },
  }).decomposition;
  assert.equal(rawDecomp.raw_portfolio_var, -10);
  assert.ok(Math.abs(rawDecomp.raw_portfolio_es + 62) < 1e-12);
  assert.equal(rawDecomp.tail_mass, 2.5);

  // Models upper positive-loss [0, 0, 10, 20] at 0.75 -> VaR = 10, ES = 20.
  const lossRes = models.correlation.PortfolioLossResult.fromLosses([0, 0, 10, 20], 0.75);
  try {
    assert.equal(lossRes.var, 10);
    assert.equal(lossRes.expectedShortfall, 20);
  } finally {
    lossRes.free();
  }
});

test('models.factor.risk.positionRiskReport returns historical ES rows and stress and takes position-major P&L only', () => {
  // Two observations of mass at 90% confidence require at least 20 rows.
  const scenarios = 20;
  const pnls = [
    Array.from({ length: scenarios }, (_, i) => i - scenarios / 2),
    Array.from({ length: scenarios }, (_, i) => (i - scenarios / 2) / 2),
  ];
  const historical = (rows, confidence) =>
    models.factor.risk.positionRiskReport({
      horizon_years: 1,
      units: 'USD',
      position_ids: VAR_IDS,
      confidence,
      source: { kind: 'historical', pnls: rows },
    });
  const report = assertStructured(historical(pnls, 0.9), 'positionRiskReport result');
  const { decomposition } = report;
  assert.deepEqual(Object.keys(decomposition).sort(), DECOMPOSITION_KEYS);
  assert.equal(decomposition.method, 'historical');
  assert.equal(decomposition.var_allocation, 'es_proportional');
  assert.equal(decomposition.es_contributions.length, 2);
  assert.equal(decomposition.euler_residual, null);
  assert.deepEqual(report.stress, models.factor.risk.buildStressAttribution(VAR_IDS, pnls, 0.9));
  // Two observations of tail mass require at least 40 scenarios at 95%.
  const longer = [
    Array.from({ length: 40 }, (_, i) => i - 20),
    Array.from({ length: 40 }, (_, i) => (i - 20) / 2),
  ];
  assert.throws(() => historical(longer));
  assert.equal(historical(longer, 0.95).decomposition.confidence, 0.95);
  // A scenario-major (20 x 2) matrix is rejected in both hosts.
  const scenarioMajor = pnls[0].map((value, i) => [value, pnls[1][i]]);
  assert.throws(
    () => historical(scenarioMajor, 0.9),
    (error) => error.kind === 'validation' && /must have 2 rows, got 20/.test(error.message)
  );
});

test('models.factor.risk.evaluateRiskBudget returns the canonical RiskBudgetResult', () => {
  assert.throws(
    () => models.factor.risk.evaluateRiskBudget(VAR_IDS, [60.0, 40.0], [0.5, 0.5], 100.0, 1.1),
    /nonpositive/
  );
  // FACTOR-010. Signed losses consume 60 and 40 against equal targets of 50.
  const budget = assertStructured(
    models.factor.risk.evaluateRiskBudget(VAR_IDS, [-60.0, -40.0], [0.5, 0.5], -100.0, 1.1),
    'evaluateRiskBudget result'
  );
  assert.deepEqual(Object.keys(budget).sort(), [
    'has_breach',
    'portfolio_var',
    'positions',
    'total_overbudget',
    'utilization_threshold',
  ]);
  assert.deepEqual(Object.keys(budget.positions[0]).sort(), [
    'actual_component_var',
    'breach',
    'excess',
    'position_id',
    'target_component_var',
    'target_var_share',
    'utilization',
  ]);
  assert.equal(budget.positions[0].position_id, 'A');
  assert.deepEqual(
    budget.positions.map((row) => row.breach),
    [true, false]
  );
  assert.equal(budget.has_breach, true);
  assert.equal(budget.portfolio_var, -100);
  assert.ok(Math.abs(budget.total_overbudget - 10.0) < 1e-12);
  assert.equal(budget.utilization_threshold, 1.1);
});

test('a position risk request rejects an unknown source kind and field', () => {
  assert.throws(
    () => parametric({}, { kind: 'monte_carlo' }),
    (error) => error.kind === 'validation' && /unknown variant/.test(error.message)
  );
  assert.throws(
    () => parametric({ horizon: 10 }),
    (error) => error.kind === 'validation' && /unknown field/.test(error.message)
  );
});

test('factor-risk kernels are absent from the portfolio namespace', () => {
  assert.equal('positionRiskReport' in portfolio, false);
  assert.equal('evaluateRiskBudget' in portfolio, false);
});

// Cross-host fixture, asserted identically by
// finstack-quant-py/tests/test_portfolio_sensitivity_wire.py: the canonical
// sensitivity-matrix wire object, a 2x2 covariance and the resulting risk.
const SENSITIVITY_WIRE = {
  base_currency: 'USD',
  position_ids: ['A', 'B'],
  factor_ids: ['F1', 'F2'],
  data: [
    [1.0, 2.0],
    [3.0, -1.0],
  ],
};
const SENSITIVITY_COVARIANCE = JSON.stringify({
  factor_ids: ['F1', 'F2'],
  n: 2,
  data: [0.04, 0.01, 0.01, 0.09],
});

test('models.factor.risk.decomposeFactors reads the canonical wire and returns the Rust result', () => {
  const variance = assertStructured(
    models.factor.risk.decomposeFactors(
      JSON.stringify(SENSITIVITY_WIRE),
      SENSITIVITY_COVARIANCE,
      'variance',
      DUAL_BASIS
    ),
    'decomposeFactors result'
  );
  // exposures e = [4, 1]; e' S e = 16*0.04 + 2*4*0.01 + 0.09 = 0.81
  assert.ok(Math.abs(variance.total_risk - 0.81) < 1e-12);
  assert.equal(variance.measure, 'variance');
  assert.equal(variance.position_factor_contributions.length, 4);
  assert.deepEqual(variance.position_residual_contributions, []);

  // A plain object is accepted too, and the measure keeps its serde form.
  for (const [measure, expected] of [
    [{ var: { confidence: 0.99 } }, { var: { confidence: 0.99 } }],
    [{ expected_shortfall: { confidence: 0.975 } }, { expected_shortfall: { confidence: 0.975 } }],
    ['volatility', 'volatility'],
  ]) {
    const decomposition = models.factor.risk.decomposeFactors(
      SENSITIVITY_WIRE,
      SENSITIVITY_COVARIANCE,
      measure,
      DUAL_BASIS
    );
    assert.deepEqual(decomposition.measure, expected);
  }

  // A unit variant is its bare wire label, as the declared type says.
  assert.equal(
    models.factor.risk.decomposeFactors(
      SENSITIVITY_WIRE,
      SENSITIVITY_COVARIANCE,
      'volatility',
      DUAL_BASIS
    ).measure,
    'volatility'
  );
  assert.throws(
    () =>
      models.factor.risk.decomposeFactors(
        SENSITIVITY_WIRE,
        SENSITIVITY_COVARIANCE,
        'nope',
        DUAL_BASIS
      ),
    (error) => error.kind === 'validation' && /riskMeasure: unknown variant/.test(error.message)
  );
});

test('models.factor.risk.decomposeFactors rejects malformed sensitivity wire with a validation error', () => {
  const isValidation = (pattern) => (error) =>
    error instanceof Error && error.kind === 'validation' && pattern.test(error.message);
  for (const [wire, pattern] of [
    [{ ...SENSITIVITY_WIRE, data: [[1.0, 2.0]] }, /1 row\(s\) but position_ids declares 2/],
    [{ ...SENSITIVITY_WIRE, data: [[1.0, 2.0], [3.0]] }, /row 1 has 1 element\(s\)/],
    [{ ...SENSITIVITY_WIRE, n_factors: 2 }, /unknown field `n_factors`/],
    [{ ...SENSITIVITY_WIRE, base_currency: 'NOT_A_CCY' }, /NOT_A_CCY/],
    [{ ...SENSITIVITY_WIRE, data: [1.0, 2.0, 3.0, -1.0] }, /invalid type/],
  ]) {
    assert.throws(
      () =>
        models.factor.risk.decomposeFactors(
          JSON.stringify(wire),
          SENSITIVITY_COVARIANCE,
          'variance',
          DUAL_BASIS
        ),
      isValidation(pattern)
    );
  }
});

test('portfolio sensitivity outputs report in the portfolio base currency', () => {
  const book = portfolio.Portfolio.fromSpec(
    JSON.stringify({ ...JSON.parse(EMPTY_SPEC), base_currency: 'EUR' })
  );
  const market = portfolioCore.MarketContext.fromJson(EMPTY_MARKET);
  const result = portfolio.computeFactorSensitivities(book, [], market, '2024-01-15');
  assert.equal(result.base_currency, 'EUR');
  assert.deepEqual(result.position_ids, []);
  assert.deepEqual(result.sensitivity_units, []);
  assert.deepEqual(result.data, []);
  assert.deepEqual(portfolio.computePnlProfiles(book, '[]', market, '2024-01-15'), []);
  const creditHierarchy = [
    {
      id: 'credit::generic',
      factor_type: 'credit',
      market_mapping: { curve_parallel: { curve_ids: [], units: 'rate_bp' } },
    },
  ];
  for (const call of [portfolio.computeFactorSensitivities, portfolio.computePnlProfiles]) {
    assert.throws(
      () => call(book, creditHierarchy, market, '2024-01-15'),
      (error) => error.kind === 'validation' && /credit::generic/.test(error.message)
    );
    const assignment = [{ ...creditHierarchy[0], market_mapping: 'assignment_credit' }];
    assert.throws(
      () => call(book, assignment, market, '2024-01-15', { credit_bp: 1 }),
      (error) => error.kind === 'validation' && /credit::generic/.test(error.message)
    );
  }
  assert.throws(
    () => portfolio.computePnlProfiles(book, [], market, '2024-01-15', undefined, 1.5),
    (error) => error.kind === 'invalid_type' && /nPoints/.test(error.message)
  );
});

test('portfolio.portfolioMargin returns a plain PortfolioMarginResult', () => {
  const book = portfolio.Portfolio.fromSpec(EMPTY_SPEC);
  const market = portfolioCore.MarketContext.fromJson(EMPTY_MARKET);
  try {
    const result = portfolio.portfolioMargin(book, market, '2025-01-15');
    assert.equal(result.as_of, '2025-01-15');
    assert.equal(result.base_currency, 'USD');
    assert.deepEqual(result.netting_sets, []);
    assert.deepEqual(result.by_csa, {});
    assert.equal(result.total_positions, 0);
    assert.equal(result.total_initial_margin.currency, 'USD');
    assert.equal(Number(result.total_initial_margin.amount), 0);
    // A repeated run is identical; an explicit empty balance map is the same as none.
    assert.deepEqual(portfolio.portfolioMargin(book, market, '2025-01-15', {}), result);
    assert.deepEqual(portfolio.portfolioMargin(book, market, '2025-01-15', null), result);
    // Collateral for a CSA the portfolio does not have is rejected, and the
    // date is type-checked rather than coerced.
    assert.throws(
      () =>
        portfolio.portfolioMargin(book, market, '2025-01-15', {
          'NO-SUCH-CSA': { amount: '1', currency: 'USD' },
        }),
      (error) => error.name === 'FinstackError' && error.kind === 'validation'
    );
    assert.throws(
      () => portfolio.portfolioMargin(book, market, 20250115),
      (error) => error instanceof TypeError && error.kind === 'invalid_type'
    );
  } finally {
    market.free();
    book.free();
  }
});

test('typed positions round-trip and append to a copied portfolio', () => {
  const deposit = facade.valuations.instruments.Deposit.example();
  const position = new portfolio.Position('DEP-LOT', deposit.toJson(), -2, null, {
    notional: 'USD',
  });
  const loaded = portfolio.Position.fromJson(position.toJson());
  const empty = portfolio.Portfolio.builder('book', 'USD', '2025-01-01')
    .tag('desk', 'rates')
    .build();
  const built = empty.withPosition(loaded);
  assert.deepEqual(empty.positions, []);
  const [holding] = built.positions;
  assert.equal(holding.positionId, 'DEP-LOT');
  assert.equal(holding.quantity, -2);
  assert.deepEqual(holding.unit, { notional: 'USD' });

  // The held instrument reads back as its envelope: the form the constructor
  // takes and a typed class loads.
  const envelope = holding.instrument;
  assert.equal(envelope.schema, 'finstack_quant.instrument/1');
  assert.equal(envelope.instrument.type, 'deposit');
  assert.notEqual(holding.instrument, envelope, 'each read is a new object');
  const typed = facade.valuations.instruments.Deposit.fromJson(envelope);
  assert.equal(typed.toJson(), deposit.toJson());
  const rebuilt = new portfolio.Position('DEP-LOT', envelope, -2, null, { notional: 'USD' });
  assert.equal(rebuilt.toJson(), position.toJson());
  typed.free();
  rebuilt.free();

  assert.throws(() => built.withPosition(loaded), /Duplicate position ID/i);
  const extra = new portfolio.Position('DEP-LOT-2', deposit.toJson(), 1, null, 'units');
  const expanded = built.toBuilder().position(extra).build();
  assert.deepEqual(expanded.positionIds, ['DEP-LOT', 'DEP-LOT-2']);
  for (const handle of [expanded, extra, holding, built, empty, loaded, position, deposit])
    handle.free();
});

test('a position reads back every instrument type as an envelope that rebuilds it', () => {
  const { schema } = facade.valuations;
  const types = schema.instrumentTypes();
  assert.ok(types.includes('discounted_cash_flow'), 'the type with no typed class is covered');
  for (const type of types) {
    const example = schema.get(`${type}.schema.json`).examples[0];
    const position = new portfolio.Position('P', example, 1);
    const envelope = position.instrument;
    assert.equal(envelope.schema, 'finstack_quant.instrument/1', type);
    assert.equal(envelope.instrument.type, type);
    const rebuilt = new portfolio.Position('P', envelope, 1);
    assert.equal(rebuilt.toJson(), position.toJson(), type);
    rebuilt.free();
    position.free();
  }
});

test('typed inflation-linked bond edits preserve decimal coupons and the source', () => {
  const Type = facade.valuations.instruments.InflationLinkedBond;
  const source = Type.example();
  const coupon = '0.025000000000000000000000001';
  const edited = source.toBuilder().id('TIPS-EDITED').realCoupon(coupon).lag('90D').build();
  const restored = Type.fromJson(edited.toJson());
  try {
    assert.equal(restored.id, 'TIPS-EDITED');
    assert.equal(restored.realCoupon, coupon);
    assert.equal(restored.lag, '90D');
    assert.equal(source.lag, '3M');
    assert.equal(restored.toJson(), edited.toJson());
  } finally {
    source.free();
    edited.free();
    restored.free();
  }
});

test('typed bond futures distinguish live and final settlement marks', () => {
  const instruments = facade.valuations.instruments;
  const initial = instruments.BondFuture.example();
  const terms = instruments.listedFutureTermsWithMarks(
    instruments.listedFutureTermsWithContracts(initial.terms, 2),
    112.75,
    112.5
  );
  const edited = initial.toBuilder().terms(terms).build();
  const market = new core.MarketContext();
  try {
    assert.equal(Number(edited.price(market.toJson(), '2025-09-01').value.amount), 1000);
    assert.equal(Number(edited.price(market.toJson(), '2025-09-23').value.amount), 500);
    assert.equal(initial.terms.contracts, 10);
    assert.equal(edited.terms.contracts, 2);
  } finally {
    market.free();
    edited.free();
    initial.free();
  }
});

test('typed listed option terms preserve contract economics and validate strike inputs', () => {
  const instruments = facade.valuations.instruments;
  const terms = instruments.futureOptionTermsExample();
  assert.deepEqual(instruments.futureOptionTerms(terms), terms);
  assert.throws(() => instruments.futureOptionTerms({ ...terms, strike: -1.0 }), /strike/);
  const initial = instruments.EquityFutureOption.example();
  const edited = initial.toBuilder().id('EQUITY-OPTION-REPRICE').terms(terms).build();
  try {
    assert.notEqual(initial.id, edited.id);
    assert.deepEqual(edited.terms, terms);
  } finally {
    edited.free();
    initial.free();
  }
});

test('ordinary GIRR uses exact tenors and preserves the signed quote change under WASM', () => {
  const date = '2025-01-02';
  const id = 'GBP-SONIA';
  const vertices = ['0.25Y', '0.5Y', '1Y', '2Y', '3Y', '5Y', '10Y', '15Y', '20Y', '30Y'];
  const quotes = vertices.map((vertex, index) => ({
    kind: 'rate_quote',
    type: 'deposit',
    id: vertex,
    index: 'GBP-SONIA-OIS',
    pillar: {
      tenor: {
        count: index < 2 ? 3 * (index + 1) : Number.parseInt(vertex, 10),
        unit: index < 2 ? 'months' : 'years',
      },
    },
    rate: 0.057,
  }));
  const calibration = facade.calibration.calibrate({
    schema: 'finstack_quant.calibration/1',
    plan: {
      id: 'gbp',
      quote_sets: { gbp: vertices },
      steps: [
        {
          id,
          quote_set: 'gbp',
          kind: 'discount',
          curve_id: id,
          currency: 'GBP',
          base_date: date,
          method: 'bootstrap',
          interpolation: 'log_linear',
          extrapolation: 'extend',
          conventions: { curve_day_count: 'act_365f' },
        },
      ],
      settings: {},
    },
    market_data: quotes,
  });
  const market = core.MarketContext.fromJson(calibration.result.final_market);
  const curve = market.getDiscount(id);
  const currency = new core.Currency('GBP');
  const principal = new core.Money(100_000, currency);
  const bond = facade.valuations.instruments.Bond.zeroCoupon(
    'ZC',
    principal,
    date,
    '2026-01-02',
    { periodic: 1 },
    id
  );
  const position = new portfolio.Position('SHORT', bond.toJson(), -2);
  const builder = portfolio.Portfolio.builder('book', 'GBP', date);
  const book = builder.position(position).build();
  const pricing = new core.FinstackConfig();

  try {
    const targets = curve.rateCalibration.execution.fit.bindings.map(
      ({ quote_id, pillar_date }) => ({
        risk_currency: 'GBP',
        risk_curve_id: id,
        vertex: quote_id,
        source: { kind: 'discount', curve_id: id },
        quote: { quote_id, pillar_date },
      })
    );
    const result = portfolio.girrQuoteDelta(book, market, pricing, targets);
    const year = result.quote_risk.find((row) => row.target.vertex === '1Y');
    const expected = -200_000 * (1 / 1.0571 - 1 / 1.057);
    assert.equal(result.as_of, date);
    assert.equal(result.quote_risk.length, vertices.length);
    assert.equal(year.positions[0].position_scale, -2);
    assert.ok(Math.abs(year.positions[0].pnl_base_per_pp - 100 * expected) < 2);
    const risk = facade.margin.FrtbSensitivities.fromJson(result.sensitivities);
    try {
      assert.ok(new facade.margin.FrtbSbaEngine().calculate(risk).total > 0);
    } finally {
      risk.free();
    }
    assert.throws(
      () => portfolio.girrQuoteDelta(book, market, pricing, targets.slice(1)),
      /Missing GIRR delta vertex/
    );
  } finally {
    for (const handle of [pricing, book, position, bond, principal, currency, curve, market])
      handle.free();
  }
});

test('ordinary CSR uses the executed CDS quote and signed book position', () => {
  const asOf = '2024-03-20';
  const discountId = 'USD-OIS';
  const creditId = 'CORP-HAZARD';
  const vertices = ['0.5Y', '1Y', '3Y', '5Y', '10Y'];
  const rateTenors = {
    '0.25Y': [3, 'months'],
    '0.5Y': [6, 'months'],
    '1Y': [1, 'years'],
    '2Y': [2, 'years'],
    '3Y': [3, 'years'],
    '5Y': [5, 'years'],
    '10Y': [10, 'years'],
    '15Y': [15, 'years'],
    '20Y': [20, 'years'],
    '30Y': [30, 'years'],
  };
  const rateQuotes = Object.entries(rateTenors).map(([vertex, [count, unit]]) => ({
    kind: 'rate_quote',
    type: 'deposit',
    id: `usd-${vertex}`,
    index: 'USD-SOFR-OIS',
    pillar: { tenor: { count, unit } },
    rate: 0.04,
  }));

  const fit = (bump5y) => {
    const quotes = vertices.map((vertex, index) => ({
      kind: 'cds_quote',
      type: 'cds_par_spread',
      id: vertex,
      entity: 'CORP',
      convention: { currency: 'USD', doc_clause: 'isda_na' },
      pillar: {
        tenor: {
          count: index === 0 ? 6 : Number.parseInt(vertex, 10),
          unit: index === 0 ? 'months' : 'years',
        },
      },
      spread_bp: [80, 85, 95, 105 + bump5y, 115][index],
      recovery_rate: 0.4,
    }));
    const calibration = facade.calibration.calibrate({
      schema: 'finstack_quant.calibration/1',
      plan: {
        id: 'usd-credit',
        quote_sets: { rates: rateQuotes.map(({ id }) => id), credit: vertices },
        steps: [
          {
            id: discountId,
            quote_set: 'rates',
            kind: 'discount',
            curve_id: discountId,
            currency: 'USD',
            base_date: asOf,
            method: 'bootstrap',
            interpolation: 'log_linear',
            extrapolation: 'extend',
            conventions: { curve_day_count: 'act_365f' },
          },
          {
            id: creditId,
            quote_set: 'credit',
            kind: 'hazard',
            curve_id: creditId,
            currency: 'USD',
            base_date: asOf,
            discount_curve_id: discountId,
            entity: 'CORP',
            seniority: 'senior',
            recovery_rate: 0.4,
            notional: 1,
            method: 'bootstrap',
          },
        ],
        settings: {},
      },
      market_data: [...rateQuotes, ...quotes],
    });
    return core.MarketContext.fromJson(calibration.result.final_market);
  };
  const market = fit(0);
  const shocked = fit(1);
  const curve = market.getHazard(creditId);
  const cds = facade.valuations.instruments.CreditDefaultSwap.example();
  const position = new portfolio.Position('short-cds', cds.toJson(), -2);
  const book = portfolio.Portfolio.builder('credit-book', 'USD', asOf).position(position).build();
  const pricing = new core.FinstackConfig();
  try {
    const source = {
      curve_id: creditId,
      classification: {
        issuer: 'CORP',
        currency: 'USD',
        seniority: 'senior',
        bucket: 5,
        source_id: 'issuer-review',
        as_of: asOf,
      },
      vertices: Object.fromEntries(
        curve.hazardCalibration.spread_risk_inputs.map(({ quote, pillar_date }) => [
          quote.id,
          { quote_id: quote.id, pillar_date },
        ])
      ),
    };
    const result = portfolio.csrQuoteDelta(book, market, pricing, [source]);
    assert.deepEqual(
      result.quote_risk.map(({ vertex }) => vertex),
      vertices
    );
    const row = result.quote_risk[3].positions[0];
    assert.equal(row.position_scale, -2);
    const expected =
      -2 *
      (Number(cds.price(shocked.toJson(), asOf).value.amount) -
        Number(cds.price(market.toJson(), asOf).value.amount));
    assert.ok(Math.abs(expected) > 1);
    assert.ok(Math.abs(row.pnl_base_per_pp - 100 * expected) < 2);
    const rateCurve = market.getDiscount(discountId);
    const girrTargets = rateCurve.rateCalibration.execution.fit.bindings.map(
      ({ quote_id, pillar_date }) => ({
        risk_currency: 'USD',
        risk_curve_id: discountId,
        vertex: quote_id.slice('usd-'.length),
        source: { kind: 'discount', curve_id: discountId },
        quote: { quote_id, pillar_date },
      })
    );
    rateCurve.free();
    const combined = portfolio.portfolioFrtbSensitivities(book, market, pricing, {
      girr_targets: girrTargets,
      csr_sources: [source],
    });
    assert.equal(combined.positions_mapped, 1);
    assert.deepEqual(combined.positions_unmapped, []);
    assert.equal(combined.girr.quote_risk.length, 10);
    assert.deepEqual(combined.csr.quote_risk, result.quote_risk);
    assert.throws(
      () =>
        portfolio.portfolioFrtbSensitivities(book, market, pricing, {
          girr_targets: [],
          csr_sources: [source],
        }),
      /Missing GIRR delta source/
    );
    [source.vertices['3Y'], source.vertices['5Y']] = [source.vertices['5Y'], source.vertices['3Y']];
    assert.throws(
      () => portfolio.csrQuoteDelta(book, market, pricing, [source]),
      /exact 3Y issuer vertex/
    );
  } finally {
    for (const handle of [pricing, book, position, cds, curve, shocked, market]) handle.free();
  }
});

test('dated exposure reprices the signed book and a standalone equity on the same paths', () => {
  const instrument = facade.valuations.instruments.Equity.example();
  const market = new core.MarketContext();
  market.insertPrice('AAPL-SPOT', 100, 'USD');
  const asOf = '2025-01-02';
  const dates = [asOf, '2025-02-01', '2025-04-02'];
  const times = [0, 30 / 365, 90 / 365];
  const position = new portfolio.Position('short', instrument.toJson(), -2);
  const book = portfolio.Portfolio.builder('short-equity', 'USD', asOf).position(position).build();
  const pricing = new core.FinstackConfig();
  const base = {
    netting_set: { kind: 'bilateral', counterparty_id: 'example-bank', csa_id: 'example-csa' },
    netting_source_id: 'admitted-teaching-trades',
    dates,
    factors: [{ kind: 'equity', state: 0, price_id: 'AAPL-SPOT' }],
    simulation: {
      process: { type: 'gbm', r: 0.04, q: 0, sigma: 0 },
      scheme: 'exact',
      use_parallel: false,
      initial_state: [100],
      num_paths: 4,
      antithetic: true,
      seed: '2025',
    },
  };
  try {
    const before = market.toJson();
    const short = portfolio.portfolioExposureProfile(book, market, pricing, {
      ...base,
      position_ids: ['short'],
    });
    assert.equal(short.basis.path_count, 8);
    assert.deepEqual(short.dates, dates);
    // The process runs on the dates as ACT/365F year fractions.
    assert.deepEqual(short.times, times);
    assert.deepEqual(short.epe, [0, 0, 0]);
    assert.equal(short.mtm_values[0], -20_000);
    const standalone = portfolio.instrumentExposureProfile(
      instrument.toJson(),
      'USD',
      market,
      pricing,
      {
        ...base,
        position_ids: ['EQUITY-AAPL'],
      }
    );
    assert.ok(Math.abs(standalone.epe[2] - 10_000 * Math.exp(0.04 * times[2])) < 1e-8);
    assert.ok(Math.abs(short.ene[2] - 2 * standalone.epe[2]) < 1e-8);
    assert.equal(market.toJson(), before);
    assert.throws(
      () =>
        portfolio.portfolioExposureProfile(book, market, pricing, {
          ...base,
          position_ids: ['missing'],
        }),
      /exact position IDs/
    );
  } finally {
    for (const handle of [pricing, book, position, market, instrument]) handle.free();
  }
});

// goldens/wasm/portfolio.test.mjs checks the values of these two deposits.
const ROLLUP_AS_OF = '2025-01-15';
const rollupDeposit = (index, bookId, curveId) => ({
  position_id: `POS-${index}`,
  entity_id: 'FUND',
  instrument_id: `DEP-${index}`,
  book_id: bookId,
  instrument_spec: {
    type: 'deposit',
    spec: {
      id: `DEP-${index}`,
      notional: { amount: String(1_000_000 * (index + 1)), currency: 'USD' },
      start_date: ROLLUP_AS_OF,
      maturity: '2025-07-15',
      day_count: 'act_360',
      business_day_convention: 'modified_following',
      fixed_rate: '0.04',
      discount_curve_id: curveId,
      attributes: {},
    },
  },
  quantity: 1.0,
  unit: 'units',
});
const rollupSpec = () => ({
  id: 'BOOKS',
  as_of: ROLLUP_AS_OF,
  base_currency: 'USD',
  entities: { FUND: { id: 'FUND' } },
  positions: [rollupDeposit(0, 'ROOT', 'USD-OIS'), rollupDeposit(1, 'CHILD', 'USD-SOFR')],
  books: {
    ROOT: { id: 'ROOT', child_book_ids: ['CHILD'], position_ids: ['POS-0'] },
    CHILD: { id: 'CHILD', parent_id: 'ROOT', child_book_ids: [], position_ids: ['POS-1'] },
  },
});
const rollupCurve = (id, rate) =>
  new core.DiscountCurve({
    id,
    baseDate: ROLLUP_AS_OF,
    knots: [0.0, 0.5, 1.0, 2.0].flatMap((t) => [t, Math.exp(-rate * t)]),
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });

test('portfolio.aggregateByBook rolls child books into their parents', () => {
  const book = portfolio.Portfolio.fromSpec(rollupSpec());
  const market = new core.MarketContext();
  const ois = rollupCurve('USD-OIS', 0.04);
  const sofr = rollupCurve('USD-SOFR', 0.05);
  try {
    market.insert(ois);
    market.insert(sofr);
    const valuation = portfolio.valuePortfolio(book, market, undefined, []);
    const totals = assertStructured(portfolio.aggregateByBook(valuation, book), 'aggregateByBook');
    assert.deepEqual(Object.keys(totals), ['ROOT', 'CHILD']);
    assert.equal(totals.ROOT.currency, 'USD');
    assert.deepEqual(totals.CHILD, valuation.position_values['POS-1'].value_base);
    assert.deepEqual(portfolio.aggregateByBook(JSON.stringify(valuation), book), totals);

    const empty = portfolio.Portfolio.fromSpec(JSON.parse(EMPTY_SPEC));
    try {
      const foreign = portfolio.valuePortfolio(empty, market, undefined, []);
      assert.throws(
        () => portfolio.aggregateByBook(foreign, book),
        (error) => /missing book position/.test(String(error))
      );
    } finally {
      empty.free();
    }
  } finally {
    for (const handle of [book, market, ois, sofr]) handle.free();
  }
});

test('factor coordinates, signed hedge and fractional tail identity survive the facade', () => {
  // FACTOR-005. q = (1.2, 0.6), so signed variance components are 2.4 and -0.6.
  const risk = models.factor.risk;
  const matrix = {
    base_currency: 'USD',
    position_ids: ['hedged'],
    factor_ids: ['F1', 'F2'],
    data: [[2, -1]],
  };
  const covariance = models.factor.factorCovarianceMatrix(
    ['F1', 'F2'],
    [
      [1, 0.8],
      [0.8, 1],
    ]
  );
  const result = risk.decomposeFactors(matrix, covariance, 'variance', DUAL_BASIS);
  assert.deepEqual(result.basis, DUAL_BASIS);
  assert.ok(Math.abs(result.systematic_variance - 1.8) < 1e-14);
  assert.ok(Math.abs(result.factor_contributions[0].variance_contribution - 2.4) < 1e-14);
  assert.ok(Math.abs(result.factor_contributions[1].variance_contribution + 0.6) < 1e-14);
  assert.ok(Math.abs(result.factor_contributions[1].variance_derivative - 1.2) < 1e-14);
  for (const invalid of [
    { reporting_currency: 'EUR' },
    { covariance_units: ['equity_pct', 'rates_bp'] },
    { horizon_years: -1 },
    { horizon_years: 0 },
  ]) {
    assert.throws(() =>
      risk.decomposeFactors(matrix, covariance, 'variance', { ...DUAL_BASIS, ...invalid })
    );
  }
  const source = risk.positionRiskSourceHistorical(
    [[-120, -80, -40, -40, 1, 2, 3, 4]],
    ['d', 'c', 'z', 'a', 'e', 'f', 'g', 'h']
  );
  const report = risk.positionRiskReport(
    risk.positionRiskRequest(['A'], source, 0.6875, 0.25, 'EUR')
  );
  assert.equal(report.horizon_years, 0.25);
  assert.equal(report.units, 'EUR');
  assert.equal(report.decomposition.raw_portfolio_es, -88);
  assert.equal(report.stress.confidence, 0.6875);
  assert.equal(report.stress.n_scenarios, 8);
  assert.equal(report.stress.portfolio_tail_mean, -88);
  assert.deepEqual(
    report.stress.tail_scenarios.map((s) => s.scenario_id),
    ['d', 'c', 'a', 'z']
  );
  assert.deepEqual(
    report.stress.tail_scenarios.map((s) => s.weight),
    [1, 1, 0.25, 0.25]
  );
  const gain = risk.buildStressAttribution(['A'], [[1, 2, 3, 4, 5, 6, 7, 8]], 0.75);
  assert.equal(gain.portfolio_tail_mean, 1.5);
  assert.equal(gain.position_contributions[0].tail_loss_share, null);
  const zero = risk.evaluateRiskBudget(['A', 'B'], [0, 0], [1, 0], 0, 0.5);
  assert.ok(Number.isNaN(zero.positions[1].utilization));
  assert.equal(zero.positions[1].breach, false);
});

test('factor definitions require compatible market coordinates', () => {
  const { factorDefinition } = models.factor;
  const mapping = { vol_shift: { vol_surface_ids: ['SPX'] } };
  assert.deepEqual(factorDefinition('implied', 'volatility', mapping).market_mapping, mapping);
  assert.equal(
    factorDefinition('spread', 'credit', 'assignment_credit').market_mapping,
    'assignment_credit'
  );
  for (const invalid of [
    mapping,
    'assignment_credit',
    { curve_parallel: { curve_ids: ['USD-OIS'], units: 'percent' } },
  ]) {
    assert.throws(
      () => factorDefinition('usd_rates', 'rates', invalid),
      (error) => error.kind === 'validation'
    );
  }
});

test('signed budget allocation binds by ID, enforces closure and distinguishes unused zero budgets', () => {
  const risk = models.factor.risk;
  const result = risk.evaluateRiskBudgetFromDecomposition(
    parametric().decomposition,
    { B: 0.75, A: 0.25 },
    1.1
  );
  assert.deepEqual(
    result.positions.map((row) => row.target_var_share),
    [0.25, 0.75]
  );
  assert.throws(() =>
    risk.evaluateRiskBudgetFromDecomposition(parametric().decomposition, { A: 0.25, C: 0.75 }, 1.1)
  );
  assert.throws(() => risk.evaluateRiskBudget(VAR_IDS, [-1, -0.4], [0.5, 0.5], -1.6, 1.1));
  const idle = risk.evaluateRiskBudget(VAR_IDS, [0, -10], [0, 1], -10, 1.1).positions[0];
  assert.ok(Number.isNaN(idle.utilization));
  assert.equal(idle.breach, false);
});

test('factor model configuration accepts its bare policy and measure labels', () => {
  const { factorDefinition, factorModelConfig, factorCovarianceMatrix } = models.factor;
  const factor = factorDefinition('rates', 'rates', {
    curve_parallel: { curve_ids: ['USD-OIS'], units: 'rate_bp' },
  });
  const covariance = factorCovarianceMatrix(['rates'], [[1]]);
  const matching = {
    mapping_table: [{ dependency_filter: {}, attribute_filter: {}, factor_id: 'rates' }],
  };
  for (const policy of ['strict', 'warn']) {
    const config = factorModelConfig(
      [factor],
      covariance,
      matching,
      'variance',
      0.25,
      { rates_bp: 1 },
      policy
    );
    assert.equal(config.unmatched_policy, policy);
    assert.equal(config.horizon_years, 0.25);
    assert.equal(config.risk_measure, 'variance');
  }
});

test('volatility preserves raw variance outside the binary64 exponent range', () => {
  const covariance = models.factor.factorCovarianceMatrix(['F'], [[1]]);
  // Exact powers 2^(-600), 2^600 with unit variance imply variances 2^(-1200), 2^1200.
  for (const [delta, exponent] of [
    [2.409919865102884e-181, -1199],
    [4.149515568880993e180, 1201],
  ]) {
    const result = models.factor.risk.decomposeFactors(
      { base_currency: 'USD', position_ids: ['A'], factor_ids: ['F'], data: [[delta]] },
      covariance,
      'volatility',
      RATE_BASIS
    );
    assert.equal(result.total_risk, delta);
    assert.deepEqual(result.systematic_variance, { significand: 0.5, exponent });
    assert.deepEqual(result.factor_contributions[0].variance_contribution, {
      significand: 0.5,
      exponent,
    });
    assert.deepEqual(result.position_factor_contributions[0].variance_contribution, {
      significand: 0.5,
      exponent,
    });
  }
});
