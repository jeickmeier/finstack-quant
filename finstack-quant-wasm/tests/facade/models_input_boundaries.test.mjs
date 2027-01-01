import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const facade = await import('../../index.js');
await facade.default({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const { models } = facade;

/** The Rust `js_uint` boundary rejection for a count that is not a whole number in range. */
const invalidCount = (name) => (error) => {
  assert.ok(error instanceof TypeError, `expected a TypeError, got ${error}`);
  assert.equal(error.kind, 'invalid_type');
  assert.match(
    error.message,
    new RegExp(`^${name}: (expected a non-negative whole number, got |\\d+ is out of range)`)
  );
  return true;
};

/**
 * A count inside a params object: the JSON writer rejects a non-finite number
 * (`invalid_type`) and the Rust deserializer a negative, fractional or
 * oversized one (`validation`), both naming the argument.
 */
const invalidObjectCount = (label) => (error) => {
  assert.ok(['invalid_type', 'validation'].includes(error.kind), `unexpected kind ${error.kind}`);
  assert.match(error.message, new RegExp(`${label}: `));
  return true;
};

test('forward option APIs validate input domains before intrinsic branches', () => {
  for (const invalid of [NaN, Infinity, -Infinity]) {
    for (const expiry of [0, 1]) {
      assert.throws(() => models.black76Price(invalid, 100, 0.2, expiry, true));
      assert.throws(() => models.black76Greeks(invalid, 100, 0.2, expiry, true));
      assert.throws(() => models.bachelierPrice(invalid, 100, 0.2, expiry, true));
      assert.throws(() => models.bachelierGreeks(invalid, 100, 0.2, expiry, true));
      assert.throws(() => models.blackShiftedPrice(-0.01, -0.01, 0.2, expiry, invalid, true));
      assert.throws(() => models.blackShiftedGreeks(-0.01, -0.01, 0.2, expiry, invalid, true));
    }
  }
  for (const [vol, expiry] of [
    [-0.2, 1],
    [0.2, -1],
  ]) {
    assert.throws(() => models.black76Price(100, 100, vol, expiry, true));
    assert.throws(() => models.black76Greeks(100, 100, vol, expiry, true));
    assert.throws(() => models.bachelierPrice(100, 100, vol, expiry, true));
    assert.throws(() => models.bachelierGreeks(100, 100, vol, expiry, true));
    assert.throws(() => models.blackShiftedPrice(-0.01, -0.01, vol, expiry, 0.02, true));
    assert.throws(() => models.blackShiftedGreeks(-0.01, -0.01, vol, expiry, 0.02, true));
  }
  assert.equal(models.black76Greeks(100, 100, 0.2, 0, true), null);
  assert.equal(models.bachelierGreeks(0.03, 0.03, 0, 1, true), null);
  // One-year ATM unit premium at 1 bp normal volatility. The original
  // cent per USD 500m error bound is 2e-11 in the returned units.
  assert.ok(
    Math.abs(models.bachelierPrice(0.03, 0.03, 0.0001, 1, true) - 0.00003989422804014327) < 2e-11
  );
  assert.equal(models.black76Price(110, 100, 0, 1, true), 10);
  assert.equal(models.bachelierPrice(-0.01, -0.02, 0, 1, true), 0.01);
  assert.ok(Math.abs(models.blackShiftedPrice(-0.01, -0.02, 0, 1, 0.03, true) - 0.01) < 1e-15);
});

test('models reject fractional, non-finite and wrapped counts before the WASM ABI', () => {
  const invalidCounts = [
    NaN,
    Infinity,
    -Infinity,
    -1,
    1.5,
    4294967296,
    4294967297,
    9007199254740992,
  ];
  const model = new models.credit.MertonModel(
    100,
    0.2,
    80,
    0.05,
    0,
    'terminal',
    'geometric_brownian'
  );
  try {
    for (const count of invalidCounts) {
      assert.throws(
        () =>
          models.bsCosPrice(
            {
              spot: 100,
              strike: 100,
              rate: 0.05,
              dividend_yield: 0,
              time_to_expiry: 1,
              option_type: 'call',
              volatility: 0.2,
            },
            { initial_terms: count, initial_l: 10, price_abs_tol: 1e-8 }
          ),
        invalidObjectCount('config')
      );
      assert.throws(
        () =>
          models.vgCosPrice(
            {
              spot: 100,
              strike: 100,
              rate: 0.05,
              dividend_yield: 0,
              time_to_expiry: 1,
              option_type: 'call',
            },
            0.2,
            -0.1,
            0.2,
            { initial_terms: count, initial_l: 10, price_abs_tol: 1e-8 }
          ),
        invalidObjectCount('config')
      );
      assert.throws(
        () =>
          models.mertonJumpCosPrice(
            {
              spot: 100,
              strike: 100,
              rate: 0.05,
              dividend_yield: 0,
              time_to_expiry: 1,
              option_type: 'call',
            },
            0.2,
            -0.1,
            0.1,
            0.1,
            { initial_terms: count, initial_l: 10, price_abs_tol: 1e-8 }
          ),
        invalidObjectCount('config')
      );
      for (const isCall of [true, false]) {
        const price = (settings) =>
          models.monteCarlo.priceHeston(
            {
              spot: 100,
              strike: 100,
              rate: 0.05,
              dividend_yield: 0,
              time_to_expiry: 1,
              option_type: isCall ? 'call' : 'put',
            },
            { v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 },
            settings
          );
        assert.throws(
          () =>
            price({
              num_paths: count,
              seed: '42',
              currency: 'USD',
              antithetic: false,
              use_parallel: false,
              time_grid: { type: 'uniform', expiry: 1, num_steps: 1 },
            }),
          invalidObjectCount('settings')
        );
        assert.throws(
          () =>
            price({
              num_paths: 2,
              seed: '42',
              currency: 'USD',
              antithetic: false,
              use_parallel: false,
              time_grid: { type: 'uniform', expiry: 1, num_steps: count },
            }),
          invalidObjectCount('settings')
        );
      }
      assert.throws(
        () => model.simulatePaths(count, 1, 1, '42', 0, false),
        invalidCount('numPaths')
      );
      assert.throws(
        () => model.simulatePaths(2, count, 1, '42', 0, false),
        invalidCount('numSteps')
      );
      assert.throws(
        () =>
          models.credit.ToggleExerciseModel.equityComparison({
            paths: count,
            steps: 2,
            asset_vol: 0.25,
            risk_free_rate: 0.04,
            horizon: 5,
            seed: '42',
            stream: '7',
            work_budget: 16,
          }),
        invalidObjectCount('params')
      );
      assert.throws(
        () =>
          new models.volatility.SabrCalibrator({
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: count,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
          }),
        invalidObjectCount('controls')
      );
    }
    const { estimate } = models.monteCarlo.priceHeston(
      {
        spot: 100,
        strike: 100,
        rate: 0.05,
        dividend_yield: 0,
        time_to_expiry: 1,
        option_type: 'call',
      },
      { v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 },
      {
        num_paths: 2,
        seed: '42',
        currency: 'USD',
        antithetic: false,
        use_parallel: false,
        time_grid: { type: 'uniform', expiry: 1, num_steps: 1 },
      }
    );
    assert.equal(estimate.num_paths, 2);
    assert.ok(Number.isFinite(Number(estimate.mean.amount)));
    assert.equal(estimate.mean.currency, 'USD');
  } finally {
    model.free();
  }
});

test('stored expiry and hierarchy indices cannot silently select another grid row', () => {
  const surface = new facade.core.FxDeltaVolSurface(
    'FX',
    'EUR/USD',
    [1],
    [0.12],
    [0.01],
    [0.002],
    {}
  );
  const { config, inputs } = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant/factor/tests/data/credit_host_cases.json', import.meta.url),
      'utf8'
    )
  );
  const { CreditCalibrator, decomposeLevels, decomposePeriod } = models.factor.credit;
  const calibrator = new CreditCalibrator(config);
  const model = calibrator.calibrate(inputs);
  const levels = decomposeLevels(model, inputs.as_of_spreads, 0.01, '2025-01-01');
  const end = decomposeLevels(
    model,
    { 'ISSUER-A': 0.0112, 'ISSUER-B': 0.0112 },
    0.01,
    '2025-01-02'
  );
  const deltas = decomposePeriod(levels, end);
  try {
    assert.deepEqual(levels.levelValues(0), { IG: 10 });
    assert.deepEqual(deltas.levelDeltas(0), { IG: 2 });
    for (const index of [0.5, NaN, Infinity, -1, 4294967296]) {
      assert.throws(
        () => models.volatility.getFxDeltaPillarVols(surface, index),
        invalidCount('expiryIndex')
      );
      assert.throws(() => levels.levelValues(index), invalidCount('levelIndex'));
      assert.throws(() => deltas.levelDeltas(index), invalidCount('levelIndex'));
    }
  } finally {
    surface.free();
    levels.free();
    end.free();
    deltas.free();
    model.free();
    calibrator.free();
  }
});

test('RFL tail dependence reports the calibrated unit-loading mass', () => {
  const spec = models.correlation.CopulaSpec.randomFactorLoading(0.2);
  const copula = spec.build();
  try {
    assert.equal(copula.tailDependence(0), 0);
    assert.equal(copula.tailDependence(1), 1);
    const interior = copula.tailDependence(0.3);
    // Independent 128-point Gauss-Legendre solve for the clipped normal
    // loading with second moment 0.3. The result is the probability at one.
    assert.ok(Math.abs(interior - 0.007235215584842179) < 1e-12);
  } finally {
    copula.free();
    spec.free();
  }
});

test('credit model JSON cannot bypass recovery and hazard validation', () => {
  const validation = (error) => {
    assert.equal(error.kind, 'validation');
    return true;
  };
  const { DynamicRecoverySpec, EndogenousHazardSpec } = models.credit;
  const constant = DynamicRecoverySpec.constant(0.4);
  const powerLaw = EndogenousHazardSpec.powerLaw(0.1, 1.5, 2);
  try {
    const recovery = JSON.parse(constant.toJson());
    assert.equal(DynamicRecoverySpec.fromJson(recovery).recoveryAtNotional(100), 0.4);
    for (const invalid of [-0.1, 1.5]) {
      assert.throws(
        () => DynamicRecoverySpec.fromJson({ ...recovery, base_recovery: invalid }),
        validation
      );
    }
    const hazard = JSON.parse(powerLaw.toJson());
    assert.ok(EndogenousHazardSpec.fromJson(hazard).hazardAtLeverage(2) > 0);
    hazard.leverage_hazard_map = { tabular: { leverage_points: [], hazard_points: [] } };
    assert.throws(() => EndogenousHazardSpec.fromJson(hazard), validation);
  } finally {
    powerLaw.free();
    constant.free();
  }
});

test('risk budget rejects invalid finite-share and threshold inputs', () => {
  const risk = models.factor.risk;
  assert.throws(() => risk.evaluateRiskBudget(['A', 'B'], [1, 1], [-0.5, 1.5], 2, 1.2));
  for (const invalid of [NaN, Infinity, -Infinity]) {
    assert.throws(() => risk.evaluateRiskBudget(['A'], [1], [1], invalid, 1.2));
    assert.throws(() => risk.evaluateRiskBudget(['A'], [1], [1], 1, invalid));
  }
  assert.throws(() => risk.evaluateRiskBudget(['A'], [1], [1], 1, 0));

  // Both positions consume exactly their unit targets under the signed convention.
  const control = risk.evaluateRiskBudget(['A', 'B'], [-1, -1], [0.5, 0.5], -2, 1.2);
  assert.equal(control.total_overbudget, 0);
  assert.deepEqual(
    control.positions.map((row) => row.utilization),
    [1, 1]
  );
  assert.throws(
    () => risk.evaluateRiskBudget(['A', 'B'], [-1, -1], [-0.5, 1.5], -2, 1.2),
    /risk budget targets/
  );
  for (const invalid of [NaN, Infinity, -Infinity]) {
    assert.throws(() => risk.evaluateRiskBudget(['A'], [invalid], [1], -1, 1.2), /component VaR/);
    assert.throws(() => risk.evaluateRiskBudget(['A'], [-1], [1], invalid, 1.2), /portfolio_var/);
    assert.throws(
      () => risk.evaluateRiskBudget(['A'], [-1], [1], -1, invalid),
      /utilization_threshold/
    );
  }
  assert.throws(() => risk.evaluateRiskBudget(['A'], [-1], [1], -1, 0), /utilization_threshold/);
});

test('Cheyette consumes decimal rate amplitudes supplied by the caller', () => {
  const process = {
    type: 'cheyette_rough',
    kappa: 0.03,
    sigma_base: { interpolation: 'linear', amplitudes: [[0, 0.005]] },
    hurst: { h: 0.1 },
    eta: 1.2,
    rho: -0.3,
    phi_times: [0],
    phi_values: [0.02],
  };
  const spec = {
    process,
    scheme: 'cheyette_rough_frozen_amplitude',
    use_parallel: false,
    antithetic: false,
    initial_state: [0, 0],
    time_grid: { type: 'uniform', expiry: 1, num_steps: 2 },
    num_paths: 1,
    seed: '7',
  };
  const summary = models.monteCarlo.simulatePaths(spec);
  // Independent Philox replay with exact frozen OU integrals and a newest-cell
  // RL draw. Allow elementary-function rounding for decimal rates.
  const expected = [
    0, 0, 0.0042520634729055155, 1.2314361021454926e-5, 0.004452863875280785, 5.299281127558516e-5,
  ];
  assert.equal(summary.values.length, expected.length);
  expected.forEach((value, i) => assert.ok(Math.abs(summary.values[i] - value) < 1e-16));
  const variance = { interpolation: 'linear', times: [0], values: [0.04] };
  assert.throws(() =>
    models.monteCarlo.simulatePaths({ ...spec, process: { ...process, sigma_base: variance } })
  );
});

test('rough Heston uses the opening model variance and conditional spot correction', () => {
  const spec = {
    process: {
      type: 'rough_heston',
      r: 0.05,
      q: 0.02,
      hurst: { h: 0.1 },
      kappa: 2,
      theta: 0.04,
      v0: 0.04,
      vol_of_vol: 0.3,
      rho: -0.7,
    },
    scheme: 'rough_heston_hybrid',
    use_parallel: false,
    antithetic: false,
    initial_state: [100],
    time_grid: { type: 'uniform', expiry: 0.02, num_steps: 2 },
    num_paths: 1,
    seed: '42',
  };
  // Independent Philox replay with gamma weights and conditional QE exponential
  // moments. Allow two cells of binary64 rounding in the spot update.
  const expected = [
    100, 0.04, 98.28435814479646, 0.04273439750481906, 99.07367968174916, 0.012924464499506226,
  ];
  const summary = models.monteCarlo.simulatePaths(spec);
  assert.equal(summary.values.length, expected.length);
  expected.forEach((value, i) => assert.ok(Math.abs(summary.values[i] - value) < 1e-12));
  assert.throws(
    () => models.monteCarlo.simulatePaths({ ...spec, initial_state: [100, 0.04] }),
    /one initial_state value/
  );
});
