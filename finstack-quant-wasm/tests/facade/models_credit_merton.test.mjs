/**
 * Merton structural-credit facade tests for `models.credit`.
 *
 * Covers the typed handles (`MertonModel`, the PIK specifications and the
 * toggle rule), the measure split (risk-neutral versus KMV/EDF), the three
 * spread conventions, and the day-count argument on the hazard-curve export.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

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
const { models, valuations } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

const credit = models.credit;
const { core } = facade;
const model = new credit.MertonModel(100.0, 0.25, 80.0, 0.05, 0, 'terminal', 'geometric_brownian');

test('models owns all reusable model namespaces exclusively', () => {
  assert.ok(models.monteCarlo);
  assert.ok(models.credit);
  assert.ok(models.correlation);
  assert.ok(models.factor.credit);
  assert.equal('monte_carlo' in facade, false);
  assert.equal('factor_model' in facade, false);
  assert.equal('credit' in valuations, false);
  assert.equal('correlation' in valuations, false);
  assert.equal('bsPrice' in valuations, false);
});

test('the JSON-string Merton surface is gone: MertonModel is a typed handle', () => {
  for (const removed of [
    'mertonModelJson',
    'mertonDefaultProbability',
    'mertonToHazardCurveJson',
    'mertonSimulatePathsJson',
    'dynamicRecoveryAtNotional',
    'creditStateJson',
    'toggleExerciseThresholdJson',
  ]) {
    assert.equal(removed in credit, false, removed);
  }
  assert.equal(model.assetValue, 100.0);
  assert.equal(model.assetVol, 0.25);
  assert.equal(model.debtBarrier, 80.0);
  assert.equal(model.riskFreeRate, 0.05);
  assert.equal(model.payoutRate, 0.0);
  assert.equal(model.barrierType.toJson(), '"terminal"');
  assert.equal(model.dynamics.toJson(), '"geometric_brownian"');
  const copy = credit.MertonModel.fromJson(model.toJson());
  assert.equal(copy.defaultProbability(1.0), model.defaultProbability(1.0));
  assert.deepEqual(Array.from(model.defaultProbabilities([1.0, 5.0])), [
    model.defaultProbability(1.0),
    model.defaultProbability(5.0),
  ]);
});

test('physical-measure default probability sits below the risk-neutral one', () => {
  // Independent Gaussian terminal law. One-year log leverage on 100/80,
  // 25% asset volatility, continuous drift 5% or 12%, zero payout.
  const riskNeutralDd = model.distanceToDefault(1.0);
  assert.ok(Math.abs(riskNeutralDd - 0.967574205256839) < 1e-12);
  assert.ok(Math.abs(model.defaultProbability(1.0) - 0.16662853244597006) < 1e-12);
  assert.ok(Math.abs(model.distanceToDefaultWithDrift(0.12, 1.0) - 1.247574205256839) < 1e-12);
  assert.ok(Math.abs(model.defaultProbabilityWithDrift(0.12, 1.0) - 0.10609351484881084) < 1e-12);
  assert.ok(Math.abs(model.distanceToDefaultWithDrift(0.05, 1.0) - riskNeutralDd) < 1e-12);
  assert.ok(model.distanceToDefaultWithDrift(0.12, 1.0) > riskNeutralDd);
  assert.ok(model.defaultProbabilityWithDrift(0.12, 1.0) < model.defaultProbability(1.0));
});

test('kmv default point is short-term debt plus half of long-term debt', () => {
  assert.equal(credit.MertonModel.kmvDefaultPoint(40.0, 60.0), 70.0);
  assert.throws(() => credit.MertonModel.kmvDefaultPoint(-1.0, 60.0));
});

test('the three spread conventions are ordered as their assumptions imply', () => {
  const zeroCoupon = model.impliedSpread(5.0, 0.4);
  const endogenous = model.debtSpread(5.0);
  const parSpread = model.cdsProxySpread(5.0, 0.4, 20, 'terminal_proxy');
  // Terminal loss with 40% recovery, QuantLib equity complement and
  // O'Kane quarterly ACT/360 premiums with midpoint default and half accrual.
  assert.ok(Math.abs(zeroCoupon - 0.03756480008763062) < 1e-12);
  assert.ok(Math.abs(endogenous - 0.01593333462937546) < 1e-12);
  assert.ok(Math.abs(parSpread - 0.04600256428865312) < 1e-12);
  assert.ok(endogenous > 0 && endogenous < zeroCoupon);
  assert.ok(parSpread > zeroCoupon);
});

test('zero-coupon spread conventions retain near-par losses', () => {
  const nearPar = new credit.MertonModel(
    7.538324933661922,
    0.2,
    1.0,
    0.0,
    0,
    'terminal',
    'geometric_brownian'
  );
  // Credit record 04; independent 95-digit Decimal put and PD references.
  assert.ok(Math.abs(nearPar.debtSpread(1.0) - 1.466402797233999e-25) < 1e-37);
  assert.ok(Math.abs(nearPar.impliedSpread(1.0, 0.4) - 4.571911814496338e-24) < 2e-36);
});

test('CDS calibration recovers asset volatility from an independent par quote', () => {
  const quoteBp = 460.02564288653116;
  const [calibrated, residual] = credit.MertonModel.fromCdsProxySpread({
    quote_bp: quoteBp,
    quote_tolerance_bp: 1e-8,
    debt_barrier: 80.0,
    asset_value: 100.0,
    recovery: 0.4,
    risk_free_rate: 0.05,
    payout_rate: 0.0,
    maturity: 5.0,
    intervals: 20,
    bracket: [0.15, 0.4],
    vol_tolerance: 1e-13,
    max_iterations: 100,
  });
  assert.ok(Math.abs(residual) <= 1e-8);
  assert.ok(Math.abs(calibrated.assetVol - 0.25) < 1e-6);
});

test('CreditGrades retains its origin atom and uses independent maturity recovery', () => {
  const grades = credit.MertonModel.creditGrades(25.0, 0.5, 80.0, 0.04, 0.3, 0.4);
  // Credit record 04 inputs; 65-digit Decimal Gaussian and maturity payoff
  // references, with absolute tolerances for binary64 rounding.
  for (const pd of grades.defaultProbabilities([0, 1e-320])) {
    assert.ok(Math.abs(pd - 0.03615177491919228) < 1e-15);
  }
  assert.ok(Math.abs(grades.impliedSpread(1, 0.6) - 0.04083060683242615) < 1e-15);
  const originError = (e) => e.kind === 'validation' && /origin default mass/.test(e.message);
  assert.throws(() => grades.cdsProxySpread(1, 0.6, 4, 'unconditional'), originError);
  assert.throws(
    () =>
      grades.toHazardCurve('CG', '2026-03-01', [1], 0.6, 'act_365f', {
        survival_basis: 'unconditional',
      }),
    originError
  );
  const [curve, origin] = grades.toHazardCurve('CG', '2026-03-01', [1], 0.6, 'act_365f', {
    survival_basis: 'alive_conditional',
  });
  // CREDIT-04 independent Finger worksheet, ten places.
  assert.ok(Math.abs(origin - 0.0361517749) < 5.1e-11);
  assert.ok(Math.abs(curve.sp(1) - 0.9337355272) < 5.1e-11);
});

test('target-pd calibration honours the payout rate', () => {
  const withoutPayout = credit.MertonModel.fromTargetPd(100.0, 0.25, 0.05, 0.0, 0.05, 1.0, {
    measure: 'risk_neutral',
    log_tail_tolerance: 1e-11,
  })[0];
  const withPayout = credit.MertonModel.fromTargetPd(100.0, 0.25, 0.05, 0.03, 0.05, 1.0, {
    measure: 'risk_neutral',
    log_tail_tolerance: 1e-11,
  })[0];
  assert.ok(withPayout.debtBarrier < withoutPayout.debtBarrier);
  assert.ok(Math.abs(withPayout.defaultProbability(1.0) - 0.05) < 1e-4);
});

test('equity calibration and the CreditGrades and explicit-dynamics factories build models', () => {
  // QuantLib 1.43 BlackCalculator equity and delta-implied equity volatility.
  const equity = 25.412511998314315;
  const equityVol = 0.8738875255852858;
  const [price, vol] = model.impliedEquity(1.0);
  assert.ok(Math.abs(price - equity) < 1e-12);
  assert.ok(Math.abs(vol - equityVol) < 1e-12);
  const calibrated = credit.MertonModel.fromEquity(equity, equityVol, 80.0, 0.05, 0.0, 1.0, {
    max_iterations: 100,
    value_rel_tol: 1e-11,
    vol_rel_tol: 1e-11,
  })[0];
  assert.ok(Math.abs(calibrated.assetValue - 100.0) < 1e-6);
  assert.ok(Math.abs(calibrated.assetVol - 0.25) < 1e-6);
  const grades = credit.MertonModel.creditGrades(40.0, 0.4, 60.0, 0.03, 0.3, 0.5);
  assert.equal(JSON.parse(grades.dynamics.toJson()).credit_grades.mean_recovery, 0.5);
  const firstPassage = new credit.MertonModel(
    100.0,
    0.25,
    80.0,
    0.05,
    0.01,
    JSON.parse(credit.MertonBarrierType.firstPassage(0.02).toJson()),
    JSON.parse(credit.AssetDynamics.geometricBrownian().toJson())
  );
  assert.ok(firstPassage.defaultProbability(1.0) > model.defaultProbability(1.0));
  assert.throws(
    () =>
      new credit.MertonModel(
        100.0,
        0.25,
        80.0,
        0.05,
        0.0,
        JSON.parse(credit.MertonBarrierType.firstPassage(0.0).toJson()),
        JSON.parse(credit.AssetDynamics.jumpDiffusion(0.5, -0.05, 0.1, 1e-16, 1_000_000).toJson())
      ),
    (e) => e.kind === 'validation'
  );
  assert.equal(
    credit.AssetDynamics.fromJson(credit.AssetDynamics.creditGrades(0.3, 0.5).toJson()).toJson(),
    '{"credit_grades":{"barrier_uncertainty":0.3,"mean_recovery":0.5}}'
  );
  assert.equal(
    credit.MertonBarrierType.fromJson('"terminal"').toJson(),
    credit.MertonBarrierType.terminal().toJson()
  );
});

test('hazard-curve export returns a core.HazardCurve with the requested day count', () => {
  const [curve] = model.toHazardCurve('ACME-HZD', '2024-01-15', [1.0, 3.0, 5.0], 0.4, 'act_360', {
    survival_basis: 'terminal_proxy',
  });
  assert.ok(curve instanceof core.HazardCurve);
  assert.equal(curve.id, 'ACME-HZD');
  assert.equal(JSON.parse(curve.toJson()).day_count, 'act_360');
  assert.ok(Math.abs(curve.sp(5.0) - 0.7146009264872785) < 1e-9);
  assert.ok(Math.abs(model.defaultProbability(5.0) - 0.28539907351272154) < 1e-12);
  assert.throws(
    () =>
      model.toHazardCurve('ACME-HZD', '2024-01-15', [1.0], 0.4, 'nope', {
        survival_basis: 'terminal_proxy',
      }),
    (e) => e.kind === 'validation'
  );
});

// Same cases as finstack-quant-py/tests/test_models_credit_rust_owned.py.
const SEEDED_FIRST_PATH = [
  100.0, 104.47500656048219, 97.35290598039487, 96.15907125715671, 94.90238477603307,
];

test('Merton path simulation is seeded in Rust (PCG64), like Python', () => {
  const paths = model.simulatePaths(2, 4, 1.0, 7, 0, true);
  assert.equal(paths.numPaths, 2);
  assert.equal(paths.numSteps, 4);
  assert.equal(paths.valuesPerPath, 5);
  assert.equal(paths.times.length, 5);
  const firstPath = paths.path(0);
  for (let i = 0; i < 5; i += 1) {
    assert.ok(Math.abs(firstPath[i] / SEEDED_FIRST_PATH[i] - 1) < 1e-12, `step ${i}`);
  }
  assert.equal(paths.get(0, 1), firstPath[1]);
  assert.equal(paths.get(5, 0), undefined);
  assert.equal(paths.path(5), undefined);
  assert.deepEqual(paths.toNested()[0], Array.from(firstPath));
  assert.equal(paths.assetValues.length, 10);
  const replay = model.simulatePaths(2, 1, 1, '18446744073709551615', '9007199254740993', true);
  assert.equal(replay.seed, '18446744073709551615');
  assert.equal(replay.stream, '9007199254740993');
  assert.equal(replay.antithetic, true);
  replay.free();
  assert.throws(
    () => model.simulatePaths(3, 1, 1, 7, 0, true),
    (e) => e.kind === 'validation'
  );
  const copy = credit.SimulatedPaths.fromJson(paths.toJson());
  assert.deepEqual(Array.from(copy.assetValues), Array.from(paths.assetValues));
});

test('toggle label errors carry the Rust list of accepted labels', () => {
  assert.throws(
    () => credit.ToggleExerciseModel.threshold('bogus', 1.0, 'above'),
    (e) =>
      e.kind === 'validation' &&
      e.message.endsWith(
        'unknown variant `bogus`, expected one of `hazard_rate`, `distance_to_default`, `leverage`'
      )
  );
  assert.throws(
    () => credit.ToggleExerciseModel.threshold('leverage', 1.0, 'sideways'),
    (e) =>
      e.kind === 'validation' &&
      e.message.endsWith('unknown variant `sideways`, expected `above` or `below`')
  );
});

const state = (value) =>
  credit.creditState({ type: 'feature', variable: 'leverage', basis: 'debt / assets', value });
const actions = (asset_value, pik_addition) =>
  credit.creditState({
    type: 'equity_comparison',
    asset_value,
    debt: 100,
    cash_outflow: 5,
    pik_addition,
  });
const controls = {
  paths: 8,
  steps: 2,
  horizon: 1,
  risk_free_rate: 0,
  asset_vol: 0,
  seed: '18446744073709551615',
  stream: '9007199254740993',
  work_budget: 16,
};

test('Merton grids reject indistinguishable knots and nested workspace overflow', () => {
  assert.throws(() => model.simulatePaths(1, 4, 1.5e-323, 1, 0, false), /time grid/);
  assert.throws(
    () =>
      credit.ToggleExerciseModel.equityComparison({
        ...controls,
        paths: 1,
        steps: 32_000_000,
        work_budget: 32_000_000,
      }),
    /storage/
  );
});

test('toggle rules decide PIK from a credit state (F138: the state has a consumer)', () => {
  const threshold = credit.ToggleExerciseModel.threshold('leverage', 0.7, 'above');
  assert.equal(threshold.kind, 'threshold');
  assert.deepEqual(threshold.params, {
    state_variable: 'leverage',
    threshold: 0.7,
    direction: 'above',
  });
  assert.equal(threshold.shouldPik(state(0.8), 0.5), true);
  assert.equal(threshold.shouldPik(state(0.6), 0.5), false);
  assert.equal(threshold.shouldPik(JSON.stringify(state(0.8)), 0.5), true);

  const stochastic = credit.ToggleExerciseModel.stochastic('leverage', -2.0, 4.0);
  assert.equal(stochastic.kind, 'stochastic');
  // logistic(-2 + 4 * 0.8) = logistic(1.2) = 0.7685...
  assert.equal(stochastic.shouldPik(state(0.8), 0.5), true);
  assert.equal(stochastic.shouldPik(state(0.8), 0.9), false);

  assert.equal(
    credit.ToggleExerciseModel.fromJson(threshold.toJson()).toJson(),
    threshold.toJson()
  );
  assert.throws(() => threshold.shouldPik({ ...state(0.8), value: NaN }, 0.5), TypeError);
  assert.throws(() => credit.creditState({ ...state(0.8), basis: '' }));
  assert.throws(() => state(-1));
  assert.throws(() => credit.creditState({ ...state(0.8), unknown: 5 }));
  assert.throws(() => stochastic.shouldPik(actions(105, 5), 0.5));
  for (const draw of [undefined, -1, 1, NaN]) {
    assert.throws(() => stochastic.shouldPik(state(0.8), draw));
  }
  assert.equal(
    credit.ToggleExerciseModel.stochastic('leverage', -1000, 0).shouldPik(state(0.8), 0),
    true
  );
});

test('paired comparison uses actual amounts, includes origin and elects cash on a tie', () => {
  const rule = credit.ToggleExerciseModel.equityComparison(controls);
  assert.equal(rule.kind, 'equity_comparison');
  // The last asset level is the first binary64 number above the debt barrier.
  for (const [assets, breached] of [
    [104, true],
    [105, true],
    [105.00000000000001, false],
  ]) {
    const result = rule.compareEquity(actions(assets, 5));
    assert.equal(result.cash_breached, breached);
    assert.equal(result.pik_breached, breached);
    assert.equal(result.mean_difference, 0);
    assert.equal(result.should_pik, false);
  }
  const result = rule.compareEquity(actions(104, 3));
  assert.ok(result.cash_breached && !result.pik_breached);
  assert.ok(Math.abs(result.mean_difference - 1) < 1e-12);
  assert.ok(result.should_pik && rule.shouldPik(actions(104, 3)));
  assert.deepEqual(result.controls, controls);
  assert.deepEqual(
    credit.ToggleExerciseModel.fromJson(rule.toJson()).compareEquity(actions(104, 3)),
    result
  );
  assert.throws(() => rule.shouldPik(actions(104, 3), 0.5));
  assert.throws(
    () => credit.ToggleExerciseModel.equityComparison({ ...controls, asset_vol: NaN }),
    TypeError
  );
});

test('credit spec factories reject NaN instead of writing null', () => {
  for (const call of [
    () => credit.ToggleExerciseModel.threshold('leverage', NaN, 'above'),
    () => credit.ToggleExerciseModel.stochastic('leverage', NaN, 1),
    () => credit.EndogenousHazardSpec.powerLaw(0.05, 1.5, NaN),
  ]) {
    assert.throws(call, (e) => e.kind === 'validation');
  }
});

test('every dynamic-recovery factory is bound and validates (F149)', () => {
  const R = credit.DynamicRecoverySpec;
  assert.equal(R.constant(0.4).kind, 'constant');
  assert.equal(R.constant(0.4).recoveryAtNotional(120), 0.4);
  const inverse = R.inverseLinear(0.4, 100);
  assert.equal(inverse.kind, 'inverse_linear');
  assert.ok(Math.abs(inverse.recoveryAtNotional(200) - 0.2) < 1e-15);
  assert.equal(inverse.baseRecovery, 0.4);
  assert.equal(inverse.baseNotional, 100);
  assert.equal(R.constant(0.4).baseNotional, undefined);
  assert.throws(() => inverse.recoveryAtNotional(-1));
  assert.throws(() => inverse.recoveryAtNotional(Number.NaN));
  assert.equal(inverse.model, 'inverse_linear');
  const power = R.inversePower(0.4, 100, 0.5);
  assert.deepEqual(power.model, { inverse_power: { exponent: 0.5 } });
  assert.ok(Math.abs(power.recoveryAtNotional(400) - 0.2) < 1e-15);
  assert.equal(R.flooredInverse(0.4, 100, 0.25).recoveryAtNotional(400), 0.25);
  assert.equal(R.linearDecline(0.4, 100, 0.1, 0.05).kind, 'linear_decline');
  assert.throws(
    () => R.constant(1.5),
    (e) => e.kind === 'validation'
  );
  for (const json of [
    '{"base_recovery":1.5,"base_notional":-10,"model":"constant"}',
    '{"base_recovery":-0.5,"base_notional":100,"model":"inverse_linear"}',
  ]) {
    assert.throws(
      () => R.fromJson(json),
      (e) => e.kind === 'validation'
    );
  }
  assert.equal(R.fromJson(power.toJson()).toJson(), power.toJson());
});

test('every endogenous-hazard factory is bound and validates (F149)', () => {
  const H = credit.EndogenousHazardSpec;
  const power = H.powerLaw(0.1, 1.5, 2.5);
  assert.equal(power.kind, 'power_law');
  assert.equal(power.baseHazardRate, 0.1);
  assert.equal(power.baseLeverage, 1.5);
  assert.ok(Math.abs(power.hazardAtLeverage(1.5) - 0.1) < 1e-15);
  assert.equal(power.hazardAfterPikAccrual(120, 80), 0.1);
  const exponential = H.exponential(0.1, 1.5, 2.0);
  assert.equal(exponential.kind, 'exponential');
  assert.ok(Math.abs(exponential.hazardAtLeverage(2.0) - 0.27182818284590454) < 1e-15);
  const tabular = H.tabular([1.0, 2.0], [0.05, 0.15]);
  assert.equal(tabular.kind, 'tabular');
  assert.equal(tabular.baseHazardRate, undefined);
  assert.equal(tabular.baseLeverage, undefined);
  assert.ok(Math.abs(tabular.hazardAtLeverage(1.5) - 0.1) < 1e-15);
  assert.deepEqual(tabular.leverageHazardMap, {
    tabular: { leverage_points: [1.0, 2.0], hazard_points: [0.05, 0.15] },
  });

  assert.throws(
    () => H.tabular([], []),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () =>
      H.fromJson(
        '{"base_hazard_rate":0.05,"base_leverage":1.5,"leverage_hazard_map":{"tabular":{"leverage_points":[],"hazard_points":[]}}}'
      ),
    (e) => e.kind === 'validation'
  );
});

test('hazard evaluation preserves high knots and checks the post-PIK ratio', () => {
  const H = credit.EndogenousHazardSpec;
  // Credit record 05: high intensity and 50-to-60 PIK accretion with assets of 100.
  const high = H.tabular([0, 1, 2], [0.03, 1e8, 0.05]);
  assert.equal(high.hazardAtLeverage(1), 1e8);
  const spec = H.powerLaw(0.03, 0.5, 2);
  assert.ok(Math.abs(spec.hazardAfterPikAccrual(60, 100) - 0.0432) < 1e-16);
  assert.throws(
    () => spec.hazardAfterPikAccrual(60, 0),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => high.hazardAtLeverage(-1),
    (e) => e.kind === 'validation'
  );
});

test('rating-factor tables come from the Rust registry', () => {
  const table = credit.RatingFactorTable.fromJson(
    readFileSync(
      new URL('../../../finstack-quant/models/tests/data/rating_factors.json', import.meta.url),
      'utf8'
    )
  );
  assert.equal(table.snapshotId, 'example_factors');
  assert.equal(typeof table.methodology, 'string');
  assert.equal(table.getFactor('B2'), 2720);
  assert.equal(table.ratingFromWarf(485), 'BBB-');
  assert.equal(credit.RatingFactorTable.fromJson(table.toJson()).getFactor('B2'), 2720);
  assert.throws(
    () => table.getFactor('NR'),
    (e) => e.kind === 'not_found'
  );
  assert.throws(
    () => table.getFactor('not-a-rating'),
    (e) => e.kind === 'validation'
  );
  assert.throws(
    () => table.getFactor(7),
    (e) => e instanceof TypeError
  );
});

test('equity comparison validates both object and text inputs on load', () => {
  const model = credit.ToggleExerciseModel.equityComparison(controls);
  try {
    for (const [field, value] of [
      ['paths', 0],
      ['steps', 0],
      ['asset_vol', -0.1],
      ['horizon', 0],
      ['work_budget', 15],
      ['seed', 1],
      ['stream', '18446744073709551616'],
      ['equity_discount_rate', 1],
    ]) {
      const wire = JSON.parse(model.toJson());
      wire.equity_comparison[field] = value;
      for (const input of [wire, JSON.stringify(wire)]) {
        assert.throws(
          () => credit.ToggleExerciseModel.fromJson(input),
          (e) => e.kind === 'validation'
        );
      }
    }
  } finally {
    model.free();
  }
});

test('relative recovery sensitivity and single-point hazard match Rust', () => {
  const spec = credit.DynamicRecoverySpec.linearDecline(0.4, 100, 0.5, 0.1);
  assert.ok(Math.abs(spec.recoveryAtNotional(120) - 0.36) < 1e-15);
  const hazard = credit.EndogenousHazardSpec.tabular([2], [0.01]);
  for (const leverage of [0, 2, 8]) assert.equal(hazard.hazardAtLeverage(leverage), 0.01);
  const paths = model.simulatePaths(2, 4, 1, 7, 0, true);
  const malformed = JSON.parse(paths.toJson());
  malformed.times.pop();
  assert.throws(
    () => credit.SimulatedPaths.fromJson(malformed),
    (e) => e.kind === 'validation'
  );
});
test('Black–Cox default precludes terminal-equity inversion', () => {
  const barrier = credit.MertonBarrierType.firstPassage(0);
  const model = new credit.MertonModel(
    100,
    0.2,
    100,
    0,
    0,
    JSON.parse(barrier.toJson()),
    'geometric_brownian'
  );
  try {
    assert.equal(model.defaultProbability(1), 1);
    assert.throws(() => model.impliedEquity(1), { kind: 'validation' });
  } finally {
    model.free();
    barrier.free();
  }
});

test('physical PD inversion retains the pricing rate and exposes repricing diagnostics', () => {
  // CREDIT-04 independent terminal GBM inversion and risk-neutral reprice.
  const [firm, diagnostics] = credit.MertonModel.fromTargetPd(100, 0.25, 0.04, 0.01, 0.05, 1, {
    measure: { physical: { asset_drift: 0.08 } },
    log_tail_tolerance: 1e-11,
  });
  assert.deepEqual(diagnostics.measure, { physical: { asset_drift: 0.08 } });
  assert.ok(diagnostics.log_tail_error <= 1e-11);
  assert.equal(firm.riskFreeRate, 0.04);
  assert.ok(Math.abs(firm.debtBarrier - 68.90348651299924) < 1e-10);
  assert.ok(Math.abs(firm.defaultProbability(1) - 0.06879130125194344) < 1e-12);
  assert.ok(Math.abs(firm.defaultProbabilityWithDrift(0.08, 1) - 0.05) < 1e-12);
  assert.throws(
    () =>
      credit.MertonModel.fromEquity(50, 0.4, 50, 0.03, 0, 1, {
        max_iterations: 3,
        value_rel_tol: 1e-10,
        vol_rel_tol: 1e-10,
      }),
    (e) => e.kind === 'computation' && /exhausted 3 iterations/.test(e.message)
  );
  firm.free();
});
