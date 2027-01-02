/**
 * Facade tests for the scenarios free-function twins of the Python
 * `OperationSpec`, scenario enum, `RateBindingSpec`, `ScenarioSpec` and
 * `HorizonResult` members (parity slice P3).
 *
 * Expected values come from `finstack-quant-py/tests/data/scenarios_wasm_parity.json`,
 * which holds the Python outputs for the same inputs and is asserted by
 * `finstack-quant-py/tests/test_scenarios_wasm_parity.py`, so each case is a
 * cross-host fixture: both hosts call the same Rust entry point.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { scenarios } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARALLEL_HORIZON = {
  method: 'parallel',
  execution_policy: 'parallel',
  full_cross_attribution: false,
  residual_abs: 1,
  residual_fraction: 0.001,
};

const PARITY = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/scenarios_wasm_parity.json', import.meta.url),
    'utf8'
  )
);
const camel = (name) => name.replace(/_([a-z])/g, (_, letter) => letter.toUpperCase());
const pascal = (name) => camel(`_${name}`);
// Python reports "Validation error: <text>"; the WASM message carries <text>.
const core = (message) => message.replace(/^Validation error: /, '');
const validation = (text) => (error) =>
  error.kind === 'validation' && error.message.includes(core(text));

// Python `OperationSpec.<variant>(...)` constructors only build the wire
// object, so their WASM twin is that TypeScript literal (`literal` in the
// parity ledger). The fixture `expected` value is the Python-built literal;
// WASM must accept it unchanged. `parallel_bp_many` and `time_roll_forward`
// do work in Rust and keep WASM functions.
const COMPUTING_CONSTRUCTORS = {
  parallel_bp_many: 'parallelBpMany',
  time_roll_forward: 'operationSpecTimeRollForward',
};

for (const [index, { py, args, expected }] of PARITY.constructors.entries()) {
  const name = COMPUTING_CONSTRUCTORS[py];
  if (name !== undefined) {
    test(`${name} matches Python ${py} (case ${index})`, () => {
      const built = scenarios[name](...args);
      assert.deepEqual(built, expected);
      for (const operation of [built].flat()) {
        assert.equal(scenarios.operationSpecValidate(operation), undefined);
      }
    });
    continue;
  }
  test(`Python OperationSpec.${py} literal is a valid WASM operation (case ${index})`, () => {
    assert.equal(scenarios[`operationSpec${pascal(py)}`], undefined);
    assert.equal(scenarios.operationSpecValidate(expected), undefined);
    assert.equal(scenarios.operationSpecValidate(JSON.stringify(expected)), undefined);
  });
}

test('only the computing OperationSpec members have WASM functions', () => {
  const functions = Object.keys(scenarios)
    .filter((key) => key.startsWith('operationSpec'))
    .sort();
  assert.deepEqual(functions, [
    'operationSpecMutatesInstruments',
    'operationSpecRequiresInstruments',
    'operationSpecTimeRollForward',
    'operationSpecValidate',
  ]);
  const covered = new Set(PARITY.constructors.map(({ py }) => py));
  assert.equal(covered.size, 29);
});

test('computing constructors reject wrong types and unknown labels', () => {
  assert.deepEqual(scenarios.parallelBpMany('discount', [], 1), []);
  assert.throws(
    () => scenarios.parallelBpMany('bogus', ['USD-OIS'], 1),
    (error) => error.kind === 'validation' && /bogus/.test(error.message)
  );
  assert.throws(() => scenarios.parallelBpMany('discount', 'USD-OIS', 1), TypeError);
  assert.throws(
    () =>
      scenarios.operationSpecTimeRollForward('1M', true, 'weekly', {
        fixings: 'project',
        volatility: 'preserve',
        carry: false,
        hazard_rolls: [],
      }),
    (error) => error.kind === 'validation'
  );
  assert.throws(() => scenarios.operationSpecTimeRollForward('1M', 'yes'), TypeError);
});

test('operationSpecValidate rejects malformed literals', () => {
  assert.throws(
    () =>
      scenarios.operationSpecValidate({
        kind: 'market_fx_pct',
        policy: 'cashflow_date',
        base: 'EUR',
        quote: 'ZZZ',
        pct: 5,
      }),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () =>
      scenarios.operationSpecValidate({
        kind: 'curve_node_bp',
        curve_kind: 'discount',
        curve_id: 'USD-OIS',
        nodes: [['2Y', 1]],
        match_mode: 'nearest',
      }),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () =>
      scenarios.operationSpecValidate({
        kind: 'instrument_price_pct_by_type',
        instrument_types: ['not_an_instrument'],
        pct: 1,
      }),
    (error) => error.kind === 'validation' && /not_an_instrument/.test(error.message)
  );
});

test('operationSpecRequiresInstruments / MutatesInstruments match Python', () => {
  for (const { expected, requires_instruments, mutates_instruments } of PARITY.constructors) {
    if (Array.isArray(expected)) continue;
    assert.equal(scenarios.operationSpecRequiresInstruments(expected), requires_instruments);
    assert.equal(scenarios.operationSpecMutatesInstruments(expected), mutates_instruments);
    assert.equal(
      scenarios.operationSpecMutatesInstruments(JSON.stringify(expected)),
      mutates_instruments
    );
  }
  assert.throws(
    () => scenarios.operationSpecRequiresInstruments({ kind: 'no_such_operation' }),
    (error) => error.kind === 'validation'
  );
});

test('operationSpecValidate rejects what Python OperationSpec.validate rejects', () => {
  for (const { operation, error } of PARITY.invalid_operations) {
    assert.equal(error.exception, 'ValueError');
    assert.throws(() => scenarios.operationSpecValidate(operation), validation(error.message));
    assert.throws(
      () => scenarios.operationSpecRequiresInstruments(JSON.stringify(operation)),
      validation(error.message)
    );
    assert.throws(
      () => scenarios.operationSpecMutatesInstruments(operation),
      validation(error.message)
    );
  }
});

test('scenario enum literals are the Python wire values', () => {
  // Python `CurveKind.par_cds()` and friends have no WASM function: the
  // TypeScript literal of the generated type is the twin, and it is the value
  // operation literals and rate bindings carry.
  const enums = PARITY.enums;
  for (const [type, variants] of Object.entries(enums)) {
    const prefix = type[0].toLowerCase() + type.slice(1);
    for (const variant of Object.keys(variants)) {
      assert.equal(scenarios[`${prefix}${pascal(variant)}`], undefined, `${type}.${variant}`);
    }
  }
  assert.equal(enums.CurveKind.par_cds, 'par_cds');
  assert.deepEqual(enums.Compounding.quarterly, { periodic: 4 });
  for (const curveKind of Object.values(enums.CurveKind)) {
    const operation = { kind: 'curve_parallel_bp', curve_kind: curveKind, curve_id: 'ACME', bp: 1 };
    if (curveKind === enums.CurveKind.commodity) {
      assert.throws(
        () => scenarios.operationSpecValidate(operation),
        /commodity_curve_parallel_pct/
      );
      assert.throws(
        () => scenarios.parallelBpMany(curveKind, ['ACME'], 1),
        /commodity_curve_parallel_pct/
      );
      assert.equal(
        scenarios.operationSpecValidate({
          kind: 'commodity_curve_parallel_pct',
          curve_id: 'ACME',
          pct: 1,
        }),
        undefined
      );
    } else if (curveKind === enums.CurveKind.par_cds) {
      assert.throws(
        () => scenarios.operationSpecValidate(operation),
        /par_cds curve bumps require discount_curve_id/
      );
      assert.equal(
        scenarios.operationSpecValidate({ ...operation, discount_curve_id: 'USD-OIS' }),
        undefined
      );
    } else {
      assert.equal(scenarios.operationSpecValidate(operation), undefined);
    }
  }
  for (const rollMode of Object.values(enums.TimeRollMode)) {
    assert.equal(
      scenarios.operationSpecTimeRollForward(
        rollMode === 'exact_date' ? '2025-03-31' : '1M',
        false,
        rollMode,
        { fixings: 'project', volatility: 'preserve', carry: false, hazard_rolls: [] }
      ).roll_mode,
      rollMode
    );
  }
  for (const matchMode of Object.values(enums.TenorMatchMode)) {
    const operation = {
      kind: 'vol_index_node_pts',
      curve_id: 'VIX',
      nodes: [['1M', 1]],
      match_mode: matchMode,
    };
    assert.equal(scenarios.operationSpecValidate(operation), undefined);
  }
  for (const compounding of Object.values(enums.Compounding)) {
    const binding = {
      node_id: 'rate',
      source: { kind: 'discount', curve_id: 'USD-OIS' },
      start: '2025-01-01',
      end: '2026-01-01',
      day_count: 'act_365f',
      compounding,
    };
    assert.equal(scenarios.rateBindingSpecValidate(binding), undefined);
    assert.equal(scenarios.operationSpecValidate({ kind: 'rate_binding', binding }), undefined);
  }
});

test('rateBindingSpecValidate matches Python RateBindingSpec.validate', () => {
  const [{ args }] = PARITY.constructors.filter(({ py }) => py === 'rate_binding');
  assert.equal(scenarios.rateBindingSpecValidate(args[0]), undefined);
  assert.equal(scenarios.rateBindingSpecValidate(JSON.stringify(args[0])), undefined);
  for (const { binding, error } of PARITY.invalid_bindings) {
    assert.equal(error.exception, 'ValueError');
    assert.throws(() => scenarios.rateBindingSpecValidate(binding), validation(error.message));
  }
  assert.throws(
    () => scenarios.rateBindingSpecValidate({ ...args[0], extra: 1 }),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => scenarios.rateBindingSpecValidate({ ...args[0], tenor: 'zz' }),
    (error) => error.kind === 'validation'
  );
});

test('scenarioSpec predicates match Python', () => {
  const { cases } = PARITY.scenario_spec;
  for (const { spec, requires_instruments, mutates_instruments } of cases) {
    assert.equal(scenarios.scenarioSpecRequiresInstruments(spec), requires_instruments, spec.id);
    assert.equal(scenarios.scenarioSpecMutatesInstruments(spec), mutates_instruments, spec.id);
    assert.equal(
      scenarios.scenarioSpecRequiresInstruments(JSON.stringify(spec)),
      requires_instruments
    );
  }
  assert.throws(
    () => scenarios.scenarioSpecRequiresInstruments({ id: '', operations: [] }),
    (error) => error.kind === 'validation' && /Scenario ID cannot be empty/.test(error.message)
  );
});

test('horizonResultExplainText and horizonResultFactorContribution match Python', () => {
  const { as_of, market, instrument, scenario, explain, factor_contribution, bad_factor_error } =
    PARITY.horizon;
  const report = scenarios.computeHorizonReturn(
    instrument,
    market,
    as_of,
    scenario,
    PARALLEL_HORIZON
  );
  assert.equal(report.explain, explain);
  assert.equal(scenarios.horizonResultExplainText(report), explain);
  const { summary, ...result } = report;
  delete result.explain;
  delete result.attributionBuckets;
  assert.equal(scenarios.horizonResultExplainText(result), explain);
  assert.equal(scenarios.horizonResultExplainText(JSON.stringify(result)), explain);
  // Hagan-West deposit worksheet below. The carry and 25 bp discount
  // shock are the only contributions for this fixed-rate instrument.
  const contributions = {
    carry: 0.003420348888884206,
    rates_curves: -0.00103038192093563,
    credit_curves: 0,
    inflation_curves: 0,
    correlations: 0,
    fx: 0,
    volatility: 0,
    market_scalars: 0,
    model_parameters: 0,
  };
  assert.deepEqual(Object.keys(factor_contribution).sort(), Object.keys(contributions).sort());
  for (const [factor, expected] of Object.entries(contributions)) {
    const actual = scenarios.horizonResultFactorContribution(report, factor);
    // A missing factor contribution must not coerce to a numeric zero.
    assert.equal(typeof actual, 'number', factor);
    assert.equal(typeof summary.factor_contributions[factor], 'number', factor);
    assert.ok(Math.abs(actual - expected) < 1e-12, `${factor}: ${actual} vs ${expected}`);
    assert.ok(Math.abs(summary.factor_contributions[factor] - expected) < 1e-12, factor);
    assert.ok(Math.abs(actual - factor_contribution[factor]) < 1e-12, factor);
  }
  assert.equal(bad_factor_error.exception, 'ValueError');
  assert.throws(
    () => scenarios.horizonResultFactorContribution(report, 'nope'),
    (error) => error.kind === 'validation' && error.message === bad_factor_error.message
  );
  assert.throws(
    () => scenarios.horizonResultExplainText({ horizon_days: 3 }),
    (error) => error.kind === 'validation'
  );
});

test('horizon return accessors evaluate raw results and reject inconsistent evidence', () => {
  const { as_of, market, instrument, scenario } = PARITY.horizon;
  const { summary, ...result } = scenarios.computeHorizonReturn(
    instrument,
    market,
    as_of,
    scenario,
    PARALLEL_HORIZON
  );
  delete result.explain;
  delete result.attributionBuckets;
  // Offline Hagan-West first segment, 31 days of carry on 0.98/0.96
  // six-month/one-year discounts and +25 bp over the remaining 150 days.
  // Annualize geometrically over 365 days. Allow only interpolation noise.
  assert.ok(Math.abs(summary.total_return - 0.002389966967948576) < 1e-12);
  assert.ok(Math.abs(summary.annualized_return - 0.028505070795280307) < 1e-12);
  assert.ok(
    Math.abs(
      scenarios.horizonResultTotalReturn({ ...result, summary: {} }) - 0.002389966967948576
    ) < 1e-12
  );
  assert.ok(
    Math.abs(
      scenarios.horizonResultAnnualizedReturn(JSON.stringify(result)) - 0.028505070795280307
    ) < 1e-12
  );
  // The original 31-day roll and attribution dates are still present.
  assert.throws(
    () => scenarios.horizonResultAnnualizedReturn({ ...result, horizon_days: 0 }),
    validation('inconsistent horizon dates or attribution elections')
  );

  const falseOpening = {
    ...result,
    initial_value: { ...result.initial_value, amount: '0' },
  };
  for (const accessor of [
    scenarios.horizonResultTotalReturn,
    scenarios.horizonResultAnnualizedReturn,
    (report) => scenarios.horizonResultFactorContribution(report, 'carry'),
  ]) {
    assert.throws(
      () => accessor(falseOpening),
      validation('horizon holder marks and cash do not reconcile')
    );
  }
});

test('a matured deposit has no opening capital or normalized contributions', () => {
  const { market, instrument } = PARITY.horizon;
  // The 15 July deposit has settled. With no shocks or roll both marks and
  // P&L are zero, and the return denominator is unavailable.
  const result = scenarios.computeHorizonReturn(
    instrument,
    market,
    '2025-08-15',
    { id: 'matured', operations: [] },
    PARALLEL_HORIZON
  );
  assert.deepEqual(result.initial_value, { amount: '0', currency: 'USD' });
  assert.deepEqual(result.terminal_value, { amount: '0', currency: 'USD' });
  assert.deepEqual(result.attribution.total_pnl, { amount: '0', currency: 'USD' });
  assert.equal(result.summary.total_return, null);
  assert.equal(result.summary.annualized_return, null);
  assert.equal(result.summary.factor_contributions.carry, null);
  assert.equal(result.summary.cross_factor_contribution, null);
  assert.equal(result.summary.residual_contribution, null);
  assert.equal(result.summary.fx_translation_contribution, null);
  assert.equal(result.summary.fx_translation_active, false);
  assert.equal(scenarios.horizonResultTotalReturn(result), null);
  assert.equal(scenarios.horizonResultAnnualizedReturn(result), null);
  assert.equal(scenarios.horizonResultFactorContribution(result, 'carry'), null);
});

test('applicationReportWarningCount counts every warning', () => {
  const { as_of, market, instrument, scenario } = PARITY.horizon;
  const { scenario_report: report } = scenarios.computeHorizonReturn(
    instrument,
    market,
    as_of,
    scenario,
    PARALLEL_HORIZON
  );
  assert.equal(scenarios.applicationReportWarningCount(report), report.warnings.length);
  // Both requested tenors lie beyond USD-OIS's final two-year knot.
  const { report: twoWarnings } = scenarios.applyScenario(
    {
      id: 'extrapolated',
      operations: [
        {
          kind: 'curve_node_bp',
          curve_kind: 'discount',
          curve_id: 'USD-OIS',
          nodes: [
            ['3Y', 10],
            ['4Y', 20],
          ],
          match_mode: 'interpolate',
        },
      ],
    },
    market,
    as_of
  );
  assert.deepEqual(
    twoWarnings.warnings.map((warning) => warning.kind),
    ['tenor_extrapolated', 'tenor_extrapolated']
  );
  assert.equal(scenarios.applicationReportWarningCount(JSON.stringify(twoWarnings)), 2);
  for (const warnings of [[], [...twoWarnings.warnings].reverse()]) {
    assert.throws(
      () => scenarios.applicationReportWarningCount({ ...twoWarnings, warnings }),
      /action/
    );
  }
});

test('annual compounding uses only periodic one on the wire', () => {
  const binding = {
    node_id: 'rate',
    source: { kind: 'discount', curve_id: 'USD-OIS' },
    start: '2025-01-01',
    end: '2026-01-01',
    day_count: 'act_365f',
    compounding: { periodic: 1 },
  };
  assert.equal(scenarios.rateBindingSpecValidate(binding), undefined);
  assert.throws(() => scenarios.rateBindingSpecValidate({ ...binding, compounding: 'annual' }));
});

test('a captured application verifies its market and build before replay', () => {
  // Fixed c2 preimage and exact USD 110 mark documented in report/envelope/snapshot.rs.
  const market = {
    ...PARITY.horizon.market,
    prices: { SPX: { price: { amount: '100', currency: 'USD' } } },
  };
  const scenario = {
    id: 'replay',
    operations: [{ kind: 'equity_price_pct', ids: ['SPX'], pct: 10 }],
  };
  assert.equal(
    scenarios.scenarioSpecSpecificationIdText(scenario),
    'sha256:5893189ed7a449a2ba2fa319fc5233816bb1e77ed94c0959165e47485be3df41'
  );
  const applied = scenarios.applyScenario(
    scenario,
    market,
    '2025-01-15',
    undefined,
    undefined,
    undefined,
    { replay_build_id: 'release-a' }
  );
  const saved = scenarios.parseApplicationResult(JSON.stringify(applied));
  const replayed = scenarios.applicationResultReplay(saved, 'release-a');
  assert.deepEqual(replayed.market.prices.SPX.price, { amount: '110', currency: 'USD' });
  assert.throws(() => scenarios.applicationResultReplay(saved, 'release-b'), /build/);
  saved.replay.market.prices.SPX.price.amount = '101';
  assert.throws(() => scenarios.parseApplicationResult(saved), /opening inputs/);
});
