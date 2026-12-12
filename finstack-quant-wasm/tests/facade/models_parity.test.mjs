/**
 * Cross-host goldens for the `models` namespaces (parity slice P5).
 *
 * Each case computes one result through the WASM facade and compares it with
 * `finstack-quant-py/tests/data/models_parity_golden.json`. The pytest
 * `finstack-quant-py/tests/test_models_wasm_parity.py` computes the same cases
 * through the Python binding against the same file, so both hosts are pinned to
 * one set of Rust results. The file is regenerated from Python (see the pytest).
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const repoFile = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8');
const GOLDEN = JSON.parse(repoFile('finstack-quant-py/tests/data/models_parity_golden.json'));
const CANONICAL_MODEL = repoFile(
  'finstack-quant/factor/tests/data/canonical/credit_factor_model.json'
);

// Monte Carlo and iterative results go through libm on each target; everything
// else is closed form. See INVARIANTS.md section 2.1.
const REL_TOL = 1e-9;
const ABS_TOL = 1e-12;

const { correlation, credit, liquidity, monteCarlo, volatility } = models;

test('joint probabilities are exposed by the validated Bernoulli distribution', () => {
  assert.equal('jointProbabilities' in correlation, false);
  const pair = new correlation.CorrelatedBernoulli(0.5, 0.5, 0);
  assert.deepEqual(Array.from(pair.jointProbabilities()), [0.25, 0.25, 0.25, 0.25]);
});

const factorCredit = models.factor.credit;
const factorRisk = models.factor.risk;
const { dtsm, hullWhite } = models.rates;

const MERTON = [100.0, 0.25, 80.0, 0.05];
const PATH_GRID = {
  time_grid: { type: 'uniform', expiry: 1.0, num_steps: 4 },
  num_paths: 3,
  seed: '42',
};
const ROUGH_BERGOMI = {
  type: 'rough_bergomi',
  r: 0.03,
  q: 0.01,
  hurst: { h: 0.1 },
  eta: 1.2,
  rho: -0.7,
  xi: { interpolation: 'linear', times: [0.0, 1.0], values: [0.04, 0.05] },
};
// One `PathSimulationSpec` per process family; the same objects are in
// `test_models_wasm_parity.py`, and each case compares the whole `PathSummary`.
const PATH_SPECS = {
  gbm: {
    process: { type: 'gbm', r: 0.05, q: 0.0, sigma: 0.2 },
    initial_state: [100.0],
    ...PATH_GRID,
  },
  local_vol: {
    process: {
      type: 'local_vol',
      r: 0.04,
      q: 0.01,
      surface: {
        expiries: [0.25, 1.0],
        strikes: [80.0, 100.0, 120.0],
        kind: 'explicit',
        local_vols: [0.3, 0.22, 0.18, 0.26, 0.2, 0.17],
      },
    },
    initial_state: [100.0],
    ...PATH_GRID,
  },
  heston: {
    process: {
      type: 'heston',
      r: 0.04,
      q: 0.01,
      kappa: 2.0,
      theta: 0.05,
      vol_of_vol: 0.3,
      rho: -0.7,
      v0: 0.03,
    },
    initial_state: [100.0],
    antithetic: true,
    ...PATH_GRID,
  },
  hull_white_1f: {
    process: {
      type: 'hull_white_1f',
      kappa: 0.8,
      volatility: { times: [0.0], values: [0.01] },
      theta_curve: [0.05],
      theta_times: [0.0],
    },
    initial_state: [0.02],
    ...PATH_GRID,
  },
  multi_gbm: {
    process: {
      type: 'multi_gbm',
      assets: [
        { r: 0.04, q: 0.01, sigma: 0.25 },
        { r: 0.04, q: 0.03, sigma: 0.15 },
      ],
      correlation: [1.0, 0.6, 0.6, 1.0],
    },
    scheme: 'milstein',
    initial_state: [100.0, 50.0],
    ...PATH_GRID,
  },
  cir_plus_plus: {
    process: {
      type: 'cir_plus_plus',
      params: { kappa: 0.5, theta: 0.04, sigma: 0.1 },
      shift_curve: [0.01, 0.02],
      shift_times: [0.0, 0.5],
    },
    initial_state: [0.04],
    time_grid: { type: 'times', times: [0.0, 0.25, 0.5, 1.0] },
    num_paths: 3,
    seed: '42',
  },
  rough_bergomi: {
    process: ROUGH_BERGOMI,
    initial_state: [100.0],
    antithetic: true,
    ...PATH_GRID,
  },
  rough_bergomi_cholesky: {
    process: ROUGH_BERGOMI,
    initial_state: [100.0],
    fbm: { type: 'cholesky' },
    ...PATH_GRID,
  },
};
test('Heston paths derive opening variance from the variance dynamics', () => {
  const spec = PATH_SPECS.heston;
  const opening = [spec.initial_state[0], spec.process.v0];
  assert.deepEqual(monteCarlo.simulatePaths(spec).values.slice(0, 2), opening);
  assert.throws(
    () => monteCarlo.simulatePaths({ ...spec, initial_state: opening }),
    /one initial_state value/
  );
  const { vol_of_vol, ...rest } = spec.process;
  assert.throws(() =>
    monteCarlo.simulatePaths({ ...spec, process: { ...rest, sigma_v: vol_of_vol } })
  );
});

const GBM = [100.0, 100.0, 0.05, 0.0, 0.2, 1.0];
/** `GBM` as the `OptionMarketParams` object of the closed-form and Monte Carlo pricers. */
const gbmGrid = { type: 'uniform', expiry: 1, num_steps: 252 };
const asianSettings = {
  time_grid: { ...gbmGrid, num_steps: 12 },
  averaging: 'arithmetic',
  fixings: Array.from({ length: 12 }, (_, i) => ({ step: i + 1, multiplier: 1 })),
  history: [],
};
const gbmMarket = (optionType) => {
  const [spot, strike, rate, dividendYield, volatility, timeToExpiry] = GBM;
  return {
    spot,
    strike,
    rate,
    dividend_yield: dividendYield,
    volatility,
    time_to_expiry: timeToExpiry,
    option_type: optionType,
  };
};
/** `GBM` as the `GbmEuropeanFdSpec` of the finite-difference Greeks. */
const gbmFdSpec = (optionType, numPaths, seed) => {
  const [spot, strike, rate, divYield, vol, expiry] = GBM;
  return {
    spot,
    strike,
    rate,
    dividend_yield: divYield,
    volatility: vol,
    time_to_expiry: expiry,
    option_type: optionType,
    num_paths: numPaths,
    seed,
  };
};
const STATE = {
  hazard_rate: 0.05,
  distance_to_default: null,
  leverage: 0.8,
  accreted_notional: 100.0,
  coupon_due: 2.0,
  asset_value: null,
};
const GRADES = [
  { label: 'A', upper_pd: 0.01, central_pd: 0.005 },
  { label: 'B', upper_pd: 0.1, central_pd: 0.04 },
  { label: 'C', upper_pd: 1.0, central_pd: 0.3 },
];
const TRANSITIONS = [
  [0.9, 0.08, 0.02],
  [0.1, 0.8, 0.1],
  [0.0, 0.0, 1.0],
];
const GENERATOR = [
  [-0.1, 0.08, 0.02],
  [0.1, -0.2, 0.1],
  [0.0, 0.0, 0.0],
];
const claim = (
  id,
  seniority,
  priority,
  principal,
  accrued,
  penalties,
  collateral_value,
  collateral_haircut
) => ({
  id,
  seniority,
  priority,
  principal,
  accrued,
  penalties,
  collateral_value,
  collateral_haircut,
});
const CLAIMS = [
  claim('secured', 'senior_secured', 1, 100.0, 5.0, 0.0, 60.0, 0.25),
  claim('unsecured', 'senior_unsecured', 2, 80.0, 0.0, 0.0, null, 0.0),
  claim('junior', 'subordinated', 3, 50.0, 0.0, 1.0, null, 0.0),
];
const WORKOUT = {
  collateral: [{ collateral_type: 'real_estate', book_value: 800_000.0, haircut: 0.3 }],
  costs: { direct_cost_rate: 0.05, indirect_cost_rate: 0.03 },
  workout_years: 2.0,
  discount_rate: 0.05,
};
const ALTMAN_Z = {
  working_capital_to_total_assets: 0.1,
  retained_earnings_to_total_assets: 0.2,
  ebit_to_total_assets: 0.15,
  market_equity_to_total_liabilities: 1.5,
  sales_to_total_assets: 1.1,
};
const ALTMAN_Z_PRIME = {
  working_capital_to_total_assets: 0.1,
  retained_earnings_to_total_assets: 0.2,
  ebit_to_total_assets: 0.15,
  book_equity_to_total_liabilities: 0.9,
  sales_to_total_assets: 1.1,
};
const ALTMAN_Z_DOUBLE_PRIME = {
  working_capital_to_total_assets: 0.1,
  retained_earnings_to_total_assets: 0.2,
  ebit_to_total_assets: 0.15,
  book_equity_to_total_liabilities: 0.9,
};
const OHLSON = {
  log_total_assets_adjusted: 5.0,
  total_liabilities_to_total_assets: 0.6,
  working_capital_to_total_assets: 0.1,
  current_liabilities_to_current_assets: 0.8,
  liabilities_exceed_assets: 0.0,
  net_income_to_total_assets: 0.05,
  funds_from_operations_to_total_liabilities: 0.2,
  negative_net_income_two_years: 0.0,
  net_income_change: 0.1,
};
const ZMIJEWSKI = {
  net_income_to_total_assets: 0.05,
  total_liabilities_to_total_assets: 0.6,
  current_assets_to_current_liabilities: 1.5,
};
const EXPOSURES = [
  { id: 'A', notional: 100.0, default_probability: 0.02, lgd: 0.6, factor_loadings: [0.4] },
  { id: 'B', notional: 150.0, default_probability: 0.05, lgd: 0.5, factor_loadings: [0.5] },
  { id: 'C', notional: 80.0, default_probability: 0.1, lgd: 0.7, factor_loadings: [0.3] },
];
const PNLS = [
  [1.0, -2.0, 0.5, -4.0, 2.0, -1.0, 0.2, -3.0, 1.5, -0.5],
  [-0.5, -1.0, 1.0, -2.5, 0.3, 0.8, -0.7, -1.5, 0.4, 0.1],
];
const PROFILE = {
  instrument_id: 'ACME',
  mid: 100.0,
  bid: 99.95,
  ask: 100.05,
  avg_daily_volume: 1_000_000.0,
  spread_volatility: 0.0002,
  spread_volatility_kind: 'relative',
};
const TRADE = {
  quantity: 50_000.0,
  horizon_days: 5.0,
  daily_volatility: 0.02,
  profile: PROFILE,
  reference_price: null,
};
const TENORS = [1.0, 2.0, 5.0, 10.0];
const YIELDS = [
  [0.03, 0.032, 0.036, 0.04],
  [0.031, 0.033, 0.036, 0.041],
  [0.029, 0.031, 0.035, 0.039],
  [0.032, 0.034, 0.038, 0.041],
  [0.033, 0.034, 0.037, 0.042],
  [0.031, 0.032, 0.036, 0.04],
  [0.03, 0.033, 0.037, 0.041],
  [0.034, 0.035, 0.039, 0.043],
];
const CHANGES = YIELDS.slice(1).map((row, i) => row.map((value, j) => value - YIELDS[i][j]));
const STRIKES = [80.0, 90.0, 100.0, 110.0, 120.0];
const EXPIRIES = [0.5, 1.0];
const VOLS = [
  [0.28, 0.24, 0.2, 0.21, 0.23],
  [0.27, 0.235, 0.21, 0.215, 0.23],
];
const SVI = { a: 0.04, b: 0.4, rho: -0.4, m: 0.0, sigma: 0.2 };
// Implied skew, flat in expiry by cash strike, and one forward per expiry.
const LV_SMILE = [0.24, 0.22, 0.2, 0.19, 0.185];
const LV_IMPLIED = {
  id: 'SKEW',
  expiries: [0.25, 0.5, 1.0, 2.0],
  secondary_values: STRIKES,
  vols_row_major: [...LV_SMILE, ...LV_SMILE, ...LV_SMILE, ...LV_SMILE],
  secondary_axis: 'strike',
  interpolation_mode: 'vol',
  quote_type: 'black_lognormal',
};
const LV_FORWARDS = [100.5, 101.0, 102.0, 104.0];
const CAP_PERIODS = [
  [0.25, 0.25, 0.5, 0.5, 0.25],
  [0.5, 0.5, 0.75, 0.75, 0.25],
  [0.75, 0.75, 1.0, 1.0, 0.25],
];

const list = (values) => Array.from(values);
const merton = () => new credit.MertonModel(...MERTON);
const scale = () => credit.migration.RatingScale.custom(['A', 'B', 'D']);
const generator = () => new credit.migration.GeneratorMatrix(scale(), GENERATOR);
const masterScale = () => new credit.pd.MasterScale(GRADES);
const panel = () => new dtsm.YieldPanel(TENORS, YIELDS);
const money = (estimate) => [Number(estimate.mean.amount), estimate.stderr];
/**
 * Parse every `Money` wire amount (a decimal string) into a number. The two
 * hosts link different `exp`/`ln` implementations, so simulated amounts can
 * differ in the last digit; as numbers they get the shared tolerance.
 */
const numericAmounts = (value) => {
  if (Array.isArray(value)) return value.map(numericAmounts);
  if (value === null || typeof value !== 'object') return value;
  const keys = Object.keys(value).sort();
  if (keys.length === 2 && keys[0] === 'amount' && keys[1] === 'currency')
    return { amount: Number(value.amount), currency: value.currency };
  return Object.fromEntries(
    Object.entries(value).map(([key, item]) => [key, numericAmounts(item)])
  );
};
const json = (handle) => JSON.parse(handle.toJson());
const cube = () =>
  new core.VolCube(
    'CUBE',
    [1, 2],
    [5],
    [
      { alpha: 0.02, beta: 0.5, rho: -0.2, nu: 0.4 },
      { alpha: 0.03, beta: 0.5, rho: -0.1, nu: 0.3 },
    ],
    [0.03, 0.035]
  );
const surfaceVols = (surface) => Array.from(surface.vols);
const discountCurve = (rate) =>
  new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-15',
    knots: [0.0, 0.5, 1.0, 2.0].flatMap((t) => [t, Math.exp(-rate * t)]),
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });

const CASES = {
  'merton.default_probability': () => merton().defaultProbability(1.0),
  'merton.default_probabilities': () => list(merton().defaultProbabilities([1.0, 3.0, 5.0])),
  'merton.distance_to_default': () => [
    merton().distanceToDefault(1.0),
    merton().distanceToDefaultWithDrift(0.08, 1.0),
    merton().defaultProbabilityWithDrift(0.08, 1.0),
  ],
  'merton.spreads': () => [
    merton().impliedSpread(5.0, 0.4),
    merton().debtSpread(5.0),
    merton().cdsParSpread(5.0, 0.4),
  ],
  'merton.implied_equity': () => list(merton().impliedEquity(1.0)),
  'merton.kmv_default_point': () => credit.MertonModel.kmvDefaultPoint(40.0, 60.0),
  'merton.hazard_curve_sp': () =>
    merton().toHazardCurve('ACME', '2025-01-15', [1.0, 3.0, 5.0], 0.4, 'act_365f').sp(5.0),
  'merton.simulate_paths': () => list(merton().simulatePaths(2, 4, 1.0, 7, true).assetValues),
  'merton.from_equity': () => {
    const m = credit.MertonModel.fromEquity(30.0, 0.6, 80.0, 0.05, 0.0, 1.0);
    return [m.assetValue, m.assetVol];
  },
  'merton.from_cds_spread': () =>
    credit.MertonModel.fromCdsSpread(250.0, 0.4, 80.0, 0.05, 5.0, 100.0, 0.0).assetVol,
  'merton.from_target_pd': () =>
    credit.MertonModel.fromTargetPd(100.0, 0.25, 0.05, 0.03, 0.05, 1.0).debtBarrier,
  'merton.credit_grades': () =>
    credit.MertonModel.creditGrades(40.0, 0.4, 60.0, 0.03, 0.3, 0.5).defaultProbability(5.0),
  'merton.new_with_dynamics': () =>
    new credit.MertonModel(
      100.0,
      0.25,
      80.0,
      0.05,
      0.01,
      JSON.parse(credit.MertonBarrierType.firstPassage(0.02).toJson()),
      JSON.parse(credit.AssetDynamics.geometricBrownian().toJson())
    ).defaultProbability(1.0),
  'merton.jump_diffusion': () =>
    new credit.MertonModel(
      100.0,
      0.25,
      80.0,
      0.05,
      0.0,
      JSON.parse(credit.MertonBarrierType.terminal().toJson()),
      JSON.parse(credit.AssetDynamics.jumpDiffusion(0.5, -0.05, 0.1).toJson())
    ).defaultProbability(1.0),
  'dynamic_recovery.recovery_at_notional': () => [
    credit.DynamicRecoverySpec.constant(0.4).recoveryAtNotional(250.0),
    credit.DynamicRecoverySpec.inverseLinear(0.4, 100.0).recoveryAtNotional(250.0),
    credit.DynamicRecoverySpec.inversePower(0.4, 100.0, 0.5).recoveryAtNotional(250.0),
    credit.DynamicRecoverySpec.flooredInverse(0.4, 100.0, 0.25).recoveryAtNotional(250.0),
    credit.DynamicRecoverySpec.linearDecline(0.4, 100.0, 0.1, 0.05).recoveryAtNotional(250.0),
  ],
  'endogenous_hazard.hazard': () => [
    credit.EndogenousHazardSpec.powerLaw(0.1, 1.5, 2.5).hazardAtLeverage(1.8),
    credit.EndogenousHazardSpec.exponential(0.1, 1.5, 2.0).hazardAtLeverage(1.8),
    credit.EndogenousHazardSpec.tabular([1.0, 2.0], [0.05, 0.15]).hazardAtLeverage(1.8),
    credit.EndogenousHazardSpec.powerLaw(0.1, 1.5, 2.5).hazardAfterPikAccrual(120.0, 80.0),
  ],
  'toggle.should_pik': () => [
    credit.ToggleExerciseModel.threshold('leverage', 0.7, 'above').shouldPik(STATE, 0.5),
    credit.ToggleExerciseModel.stochastic('leverage', -2.0, 4.0).shouldPik(STATE, 0.5),
    credit.ToggleExerciseModel.stochastic('leverage', -2.0, 4.0).shouldPik(STATE, 0.9),
    credit.ToggleExerciseModel.optimal(100, 0.2, 0.03, 1.0).shouldPik(STATE, 0.5),
  ],
  rating_factors: () => [
    credit.RatingFactorTable.fromRegistryId('moodys_standard').getFactor('B2'),
    credit.RatingFactorTable.defaultCalibration().getFactor('Baa3'),
    credit.RatingFactorTable.defaultCalibration().defaultFactor,
  ],
  'liability_management.hurdle': () => credit.liabilityManagement.tenderRecommendationHurdle(),

  'lgd.beta_recovery': () => {
    const beta = new credit.lgd.BetaRecovery(0.4, 0.2);
    return [
      beta.alpha,
      beta.betaParam,
      beta.variance,
      beta.meanLgd,
      beta.quantile(0.05),
      new credit.lgd.BetaRecovery(0.4, 0.2).quantile(0.95),
    ];
  },
  'lgd.beta_recovery_samples': () => [
    list(new credit.lgd.BetaRecovery(0.4, 0.2).sampleSeeded(4, 42)),
    list(new credit.lgd.BetaRecovery(0.4, 0.2).sampleSeeded(4, 42)),
  ],
  'lgd.seniority_calibration_ids': () => credit.lgd.seniorityCalibrationIds(),
  'lgd.seniority_recovery_stats': () => [
    credit.lgd.seniorityRecoveryStats('senior_unsecured', 'moodys_recovery_1982_2023').mean,
    credit.lgd.seniorityRecoveryStats('senior_unsecured', 'moodys_recovery_1982_2023').stdDev,
    credit.lgd.seniorityRecoveryStats('senior_secured', 'sp_recovery_historical').mean,
  ],
  'lgd.workout': () => {
    const workout = credit.lgd.WorkoutLgd.builder()
      .collateral({ collateral_type: 'real_estate', book_value: 800_000.0, haircut: 0.3 })
      .collateralPieces([{ collateral_type: 'cash', book_value: 50_000.0, haircut: 0.0 }])
      .workoutYears(2.0)
      .discountRate(0.05)
      .costs(new credit.lgd.WorkoutCosts(0.05, 0.03))
      .build();
    return [
      workout.evaluate(1_000_000.0),
      workout.evaluate(1_000_000.0).net_recovery,
      credit.lgd.WorkoutLgd.fromJson(WORKOUT).evaluate(1_000_000.0),
      credit.lgd.WorkoutCosts.standard().totalRate,
    ];
  },
  'lgd.downturn': () => [
    credit.lgd.DownturnLgd.stressed(0.15, 0.3, 0.999).adjust(0.35),
    credit.lgd.DownturnLgd.regulatoryFloor(0.08, 0.1).adjust(0.35),
    credit.lgd.DownturnLgd.stressed(0.15, 0.3, 0.999).adjust(0.35),
    credit.lgd.DownturnLgd.regulatoryFloor(0.08, 0.1).adjust(0.35),
    credit.lgd.DownturnLgd.defaultCalibration().adjust(0.2),
    credit.lgd.DownturnLgd.fromRegistryId('basel_unsecured').adjust(0.2),
  ],
  'lgd.ead': () => {
    const ead = new credit.lgd.EadCalculator(600.0, 400.0, 0.75);
    return [
      ead.ead,
      ead.utilization,
      ead.totalCommitment,
      ead.leqFromObservedEad(800.0),
      new credit.lgd.EadCalculator(600.0, 400.0, 0.4).ead,
      credit.lgd.EadCalculator.termLoan(500.0).ead,
      credit.lgd.EadCalculator.termLoan(500.0).ead,
      new credit.lgd.EadCalculator(600.0, 400.0, 0.75).ead,
    ];
  },
  'pd.cycle': () => [
    credit.pd.pitToTtc(0.02, 0.15, -1.0),
    credit.pd.ttcToPit(0.02, 0.15, -1.0),
    credit.pd.centralTendency([0.01, 0.02, 0.015]),
  ],
  'pd.master_scale': () => [
    masterScale().mapPd(0.02),
    masterScale()
      .mapPds([0.5, 0.001, 0.05])
      .map((row) => row.grade),
    masterScale().mapScore(credit.scoring.zmijewskiScore(ZMIJEWSKI)).grade,
    credit.pd.MasterScale.defaultCalibration().nGrades,
    credit.pd.MasterScale.fromRegistryId('moodys_assumptions').nGrades,
  ],
  scoring: () => [
    credit.scoring.altmanZScore(ALTMAN_Z),
    credit.scoring.altmanZPrime(ALTMAN_Z_PRIME),
    credit.scoring.altmanZDoublePrime(ALTMAN_Z_DOUBLE_PRIME),
    credit.scoring.altmanEmScore(ALTMAN_Z_DOUBLE_PRIME),
    credit.scoring.ohlsonOScore(OHLSON),
    credit.scoring.zmijewskiScore(ZMIJEWSKI),
    credit.scoring.creditScoreReport({ model: 'zmijewski_score', input: ZMIJEWSKI }),
    credit.scoring.creditScoreReport({ model: 'altman_z_score', input: ALTMAN_Z }),
  ],
  recovery_waterfall: () => credit.recoveryWaterfall.allocateRecovery(120.0, CLAIMS),
  'migration.scale': () => [
    credit.migration.RatingScale.standard().nStates,
    credit.migration.RatingScale.notched().nStates,
    credit.migration.RatingScale.standardWithNr().labels(),
    credit.migration.RatingScale.standard().indexOf('BBB'),
    credit.migration.RatingScale.standard().warf('B'),
    credit.migration.RatingScale.standard().ratingFromWarf(610.0),
    scale().defaultState(),
  ],
  'migration.transition_matrix': () => {
    const matrix = () => new credit.migration.TransitionMatrix(scale(), TRANSITIONS, 1.0);
    return [
      matrix().probability('A', 'D'),
      matrix().probabilityByIndex(1, 2),
      list(matrix().row('B')),
      matrix().compose(matrix()).toRows(),
      list(matrix().defaultProbabilities()),
    ];
  },
  'migration.generator': () => [
    generator().exitRate('A'),
    generator().intensity('A', 'B'),
    credit.migration.project(generator(), 2.0).toRows(),
    credit.migration.GeneratorMatrix.fromTransitionMatrix(
      new credit.migration.TransitionMatrix(scale(), TRANSITIONS, 1.0)
    ).toRows(),
  ],
  'migration.simulate': () => {
    const simulator = new credit.migration.MigrationSimulator(generator(), 5.0);
    const batch = simulator.simulate(0, 50, 7);
    return [
      batch.defaultRate,
      batch.length,
      batch.paths[0].transitions(),
      batch.paths[3].labelAt(5.0),
      simulator.empiricalMatrix(200, 7).toRows(),
    ];
  },

  'correlation.recovery': () => {
    const spec = correlation.RecoverySpec.marketCorrelated(0.4, 0.25, 0.4);
    const model = spec.build();
    const independentSpec = correlation.RecoverySpec.marketCorrelated(0.4, 0.25, 0);
    const independent = independentSpec.build();
    const perfectSpec = correlation.RecoverySpec.marketCorrelated(0.4, 0.25, 1);
    const perfect = perfectSpec.build();
    try {
      return [
        model.expectedRecovery,
        ...[-2, 0, 2].map((z) => model.conditionalRecovery(z)),
        ...[
          [-2, 1],
          [0, 0],
          [2, -0.5],
        ].map(([z, e]) => model.sampleRecovery(z, e)),
        independent.hasIdiosyncraticDispersion,
        perfect.hasIdiosyncraticDispersion,
      ];
    } finally {
      for (const value of [model, spec, independent, independentSpec, perfect, perfectSpec])
        value.free();
    }
  },
  'correlation.bernoulli': () => {
    const pair = new correlation.CorrelatedBernoulli(0.1, 0.2, 0.3);
    return [
      list(pair.jointProbabilities()),
      pair.conditionalP2GivenX1(),
      pair.conditionalP1GivenX2(),
      list(pair.sampleFromUniform(0.5)),
      pair.correlation,
    ];
  },
  'correlation.latent': () => {
    const kind = () => correlation.LatentFactorSpec.twoFactor(0.2, 0.25, -0.3).build();
    return [
      list(kind().correlationMatrix),
      list(kind().volatilities),
      kind().diagonalFactorContribution(1, 0.5),
      correlation.LatentFactorSpec.singleFactor(0.25, 0.1).build().modelName,
      correlation.LatentTwoFactor.rmbsStandard().choleskyL11,
      correlation.LatentTwoFactor.cloStandard().correlation,
      new correlation.LatentTwoFactor(0.2, 0.25, -0.3).choleskyL10,
      new correlation.LatentSingleFactor(0.25, 0.1).volatility,
      list(
        new correlation.LatentMultiFactor(
          2,
          [0.2, 0.3],
          [1.0, 0.5, 0.5, 1.0]
        ).generateCorrelatedFactors([1.0, -1.0])
      ),
      list(correlation.LatentMultiFactor.uncorrelated(2, [0.2, 0.3]).correlationMatrix),
    ];
  },
  'correlation.cholesky_correlation': () =>
    list(correlation.choleskyCorrelation([1.0, 0.5, 0.5, 1.0], 2, 0.0)),
  'correlation.simulate_portfolio_loss': () => {
    const config = {
      num_paths: 2000,
      seed: '42',
      confidence: 0.99,
      copula: json(correlation.CopulaSpec.gaussian()),
    };
    const loss = (result) => [result.expectedLoss, result.var, result.expectedShortfall];
    return [
      loss(correlation.simulatePortfolioLoss(EXPOSURES, config)),
      loss(
        correlation.simulatePortfolioLoss(
          EXPOSURES,
          { ...config, recovery_factor_index: 0 },
          correlation.RecoverySpec.marketCorrelated(0.4, 0.25, 0.4).toJson()
        )
      ),
      correlation.maxPortfolioLossPaths(),
    ];
  },
  'correlation.spec_json': () => [
    json(correlation.CopulaSpec.studentT(5.0)),
    json(correlation.RecoverySpec.marketCorrelated(0.4, 0.25, 0.4)),
  ],

  'factor.vol_horizon': () => [
    factorCredit.VolHorizon.years(0.25).kind,
    factorCredit.VolHorizon.years(0.25).yearsValue,
    factorCredit.VolHorizon.nSteps(5).n,
    factorCredit.VolHorizon.parse('{"n_steps": 3}').kind,
    factorCredit.VolHorizon.oneStep().kind,
  ],
  'factor.covariance_matrix': () => {
    const matrix = { factor_ids: ['rates', 'credit'], n: 2, data: [0.04, 0.01, 0.01, 0.09] };
    return [
      models.factor.factorVariance(matrix, 'rates'),
      models.factor.factorCovariance(matrix, 'rates', 'credit'),
      models.factor.factorCorrelation(matrix, 'rates', 'credit'),
      models.factor.factorCovarianceRows(matrix),
    ];
  },
  'factor.credit_factor_model': () => {
    const model = factorCredit.CreditFactorModel.fromJson(CANONICAL_MODEL);
    return [
      model.asOf,
      model.calibrationWindow,
      model.policy,
      model.panelFrequency,
      model.bucketWeighting,
      model.nLevels,
      model.nIssuers,
      model.nFactors,
      model.levelNames(),
      model.issuerIds(),
      model.factorIds(),
      model.covariance.factor_ids.length,
      model.config.factors.length,
    ];
  },
  'factor.stress_attribution': () => factorRisk.buildStressAttribution(['A', 'B'], PNLS, 0.8),
  'factor.position_component_var': () => [
    factorRisk.positionComponentVar(
      factorRisk.positionRiskReport({
        position_ids: ['A', 'B'],
        source: {
          kind: 'parametric',
          weights: [1.0, 2.0],
          covariance: [
            [0.04, 0.01],
            [0.01, 0.09],
          ],
        },
      }).decomposition,
      'A'
    ),
    factorRisk.defaultUtilizationThreshold(),
  ],

  'liquidity.almgren_chriss': () => {
    const almgren = new liquidity.AlmgrenChrissModel(1e-7, 1e-6, 1.0);
    const calibrated = liquidity.AlmgrenChrissModel.fromProfile(PROFILE, 0.02);
    return [
      almgren.estimateCost(TRADE),
      almgren.optimalTrajectory(TRADE, 5, 1e-6),
      [calibrated.gamma, calibrated.eta, calibrated.delta],
    ];
  },
  'liquidity.kyle': () => {
    const kyle = new liquidity.KyleLambdaModel(1e-7);
    return [kyle.lambda, kyle.estimateCost(TRADE), kyle.uniformTrajectory(TRADE, 4)];
  },

  'monte_carlo.european': () => {
    const european = new monteCarlo.EuropeanPricer(2000, 42, false);
    return [
      money(european.priceGbm(gbmMarket('call'), gbmGrid)),
      money(european.priceGbm(gbmMarket('put'), { ...gbmGrid, num_steps: 16 }, 'EUR')),
    ];
  },
  'monte_carlo.asian': () => {
    const asian = new monteCarlo.PathDependentPricer(2000, 42, false);
    return [
      money(asian.priceAsian(gbmMarket('call'), asianSettings)),
      money(asian.priceAsian(gbmMarket('put'), asianSettings)),
    ];
  },
  'monte_carlo.lrm_greeks': () => {
    const asian = new monteCarlo.PathDependentPricer(2000, 42, false);
    return [
      numericAmounts(asian.priceWithLrmGreeks(gbmMarket('call'), asianSettings)),
      numericAmounts(asian.priceWithLrmGreeks(gbmMarket('put'), asianSettings, 'EUR')),
    ];
  },
  'monte_carlo.lsmc': () => {
    const lsmc = new monteCarlo.LsmcPricer(2000, 42, false, 20);
    const diagnostics = lsmc.priceAmericanUnbiased(gbmMarket('put'), 99).exercise_boundary;
    assert.ok(diagnostics.length > 0);
    assert.ok(diagnostics.every((point) => point.exercised_paths <= point.itm_paths));
    assert.deepEqual(
      lsmc.priceAmericanUnbiased(gbmMarket('put'), 100).exercise_boundary,
      diagnostics
    );
    return [
      money(lsmc.priceAmerican(gbmMarket('put')).estimate),
      money(lsmc.priceAmerican(gbmMarket('call'), 10, undefined, 'polynomial', 2).estimate),
      money(lsmc.priceAmericanUnbiased(gbmMarket('put'), 99).estimate),
      money(lsmc.priceAmericanUnbiased(gbmMarket('call'), 99).estimate),
      lsmc.basis,
      lsmc.basisDegree,
    ];
  },
  'monte_carlo.finite_diff': () => [
    monteCarlo.finiteDiffDelta(gbmFdSpec('call', 2000, '42')).mean,
    monteCarlo.finiteDiffGamma(gbmFdSpec('put', 2000, '42')).mean,
  ],
  ...Object.fromEntries(
    Object.entries(PATH_SPECS).map(([name, spec]) => [
      `monte_carlo.simulate_paths.${name}`,
      () => monteCarlo.simulatePaths(spec),
    ])
  ),
  'heston_params.satisfies_feller': () => [
    models.hestonParamsSatisfiesFeller(
      models.hestonParams({ v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 })
    ),
    models.hestonParamsSatisfiesFeller(
      models.hestonParams({ v0: 0.04, kappa: 0.5, theta: 0.04, vol_of_vol: 0.5, rho: -0.7 })
    ),
  ],
  'monte_carlo.relative_stderr': () => {
    const estimate = new monteCarlo.EuropeanPricer(2000, 42, false).priceGbm(
      gbmMarket('call'),
      gbmGrid
    );
    return [
      monteCarlo.relativeStderr(estimate),
      estimate.stderr / Math.abs(Number(estimate.mean.amount)),
    ];
  },

  'hull_white.params': () => {
    const params = hullWhite.HullWhiteParams.piecewise(0.05, [0.0, 2.5], [0.01, 0.012]);
    return [
      params.getSigma(3.0),
      params.stateVariance(2.0),
      params.stateCovariance(1.0, 2.0),
      params.bondVol(0.0, 1.0, 5.0),
      new hullWhite.HullWhiteParams(0.05, 0.01).stateVariance(2.0),
    ];
  },
  'hull_white.functions': () => [
    hullWhite.hw1fConvexityAdjustment(0.05, 0.01, 1.0, 1.25),
    hullWhite.hwBondVol(0.05, 0.01, 0.0, 1.0, 5.0),
    hullWhite.hw1fZcbOptionPrice(0.95, 0.8, 0.84, 0.02, true),
    hullWhite.hw1fCapletForwardRateNormalVol(0.05, 0.01, 1.0, 0.25),
    hullWhite.hw1fCapFloorPrice(
      new hullWhite.HullWhiteParams(0.05, 0.01),
      CAP_PERIODS,
      0.03,
      true,
      discountCurve(0.03),
      discountCurve(0.03)
    ),
    hullWhite.hw1fCapFloorPrice(
      new hullWhite.HullWhiteParams(0.05, 0.01),
      CAP_PERIODS,
      0.03,
      false,
      discountCurve(0.03),
      discountCurve(0.035)
    ),
  ],
  'dtsm.yield_panel': () => [panel().numDates, panel().numTenors, panel().yieldChanges()],
  'dtsm.diebold_li': () => {
    const model = new dtsm.DieboldLi().fit(panel());
    return [
      model.forecast(1).yields,
      model.loadingMatrix(),
      model.phi,
      list(model.longRunMean),
      model.factors.r_squared_avg,
      new dtsm.DieboldLi().extractFactors(panel()).factors.r_squared_avg,
      model.forecast(2).yields,
    ];
  },
  'dtsm.yield_pca': () => {
    const pca = dtsm.YieldPca.fit(panel());
    return [
      list(pca.varianceExplained),
      list(pca.eigenvalues),
      pca.componentsForThreshold(0.9),
      list(pca.scenario([1.0])),
      list(pca.applyScenario([0.03, 0.032, 0.036, 0.04], [1.0, -0.5])),
      dtsm.YieldPca.fitYieldChanges(CHANGES).truncated(2).eigenvalues,
      list(dtsm.YieldPca.fitYieldChanges(CHANGES).scenario([1.0, 0.0])),
      list(dtsm.YieldPca.fitYieldChanges(CHANGES).cumulativeVariance),
    ];
  },

  'volatility.local_vol': () => {
    const localVol = volatility.localVolFromImpliedVol(
      core.VolSurface.fromJson(LV_IMPLIED),
      LV_FORWARDS
    );
    return [
      localVol,
      volatility.localVolValue(localVol, 0.75, 95.0),
      volatility.localVolValue(localVol, 5.0, 60.0),
      volatility.localVolFromImpliedVolSmoothed(
        core.VolSurface.fromJson(LV_IMPLIED),
        LV_FORWARDS,
        10.0
      ),
    ];
  },
  'volatility.svi': () => [
    volatility.sviTotalVariance(SVI, 0.1),
    volatility.sviDurrlemanG(SVI, 0.1),
    volatility.sviImpliedVol(SVI, 0.1, 1.0),
  ],
  'volatility.arbitrage': () =>
    volatility.checkSurface(
      new core.VolSurface('ARBITRAGE', EXPIRIES, STRIKES, VOLS.flat(), {
        secondaryAxis: 'strike',
        quoteType: 'black_lognormal',
        interpolationMode: 'vol',
      }),
      { forward_prices: [100, 100] }
    ),
  'volatility.cube_slices': () => {
    const strikes = [0.02, 0.03, 0.04];
    const tenorSlice = volatility.materializeCubeTenorSlice(
      cube(),
      5.0,
      strikes,
      'lognormal',
      'vol'
    );
    return [
      surfaceVols(tenorSlice),
      surfaceVols(volatility.materializeCubeTenorSlice(cube(), 5.0, strikes, 'normal', 'vol')),
      surfaceVols(volatility.materializeCubeExpirySlice(cube(), 1.0, strikes, 'lognormal')),
      surfaceVols(volatility.materializeCubeExpirySlice(cube(), 1.0, strikes, 'normal')),
      volatility.getSurfaceVol(tenorSlice, 1.5, 0.025),
      volatility.getSurfaceVolClamped(tenorSlice, 9.0, 0.5),
    ];
  },
  'volatility.cube_expiry_slice': () => {
    const expirySlice = volatility.materializeCubeExpirySlice(
      cube(),
      1.0,
      [0.02, 0.03, 0.04],
      'lognormal'
    );
    const gridSlice = new core.VolCubeExpirySlice(
      'GRID',
      1.0,
      [2.0, 5.0],
      [0.02, 0.03, 0.04],
      [0.3, 0.25, 0.27, 0.28, 0.24, 0.26],
      'black_lognormal'
    );
    return [
      json(expirySlice),
      volatility.getCubeExpirySliceVol(expirySlice, 5.0, 0.025),
      volatility.getCubeExpirySliceVolClamped(expirySlice, 9.0, 0.5),
      volatility.getCubeExpirySliceVol(gridSlice, 3.0, 0.025),
      volatility.getCubeExpirySliceVolClamped(gridSlice, 0.5, 0.01),
      volatility.getCubeExpirySliceVolClamped(gridSlice, 9.0, 0.035),
    ];
  },
  'volatility.fx_delta_surface': () =>
    surfaceVols(
      volatility.materializeFxDeltaSurface(
        new core.FxDeltaVolSurface(
          'EURUSD',
          'EUR/USD',
          [0.5, 1.0],
          [0.1, 0.11],
          [0.01, 0.012],
          [0.002, 0.003],
          {}
        ),
        [1.1 * Math.exp(0.01 * 0.5), 1.1 * Math.exp(0.01 * 1.0)],
        'vol'
      )
    ),
  'volatility.sabr_smile': () => {
    const smile = new volatility.SabrSmile(
      new volatility.SabrParameters(0.2, 1.0, 0.3, -0.2),
      100.0,
      1.5,
      'black_lognormal'
    );
    return [smile.forward, smile.timeToExpiry];
  },
  'models.bs_greeks_is_valid': () =>
    models.bsGreeksIsValid(
      models.bsGreeks({
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: 'call',
      })
    ),

  // Closed-form, COS and SVI kernels (audit finding F128).
  'closed_form.forward_greeks': () => [
    models.black76Greeks(0.03, 0.035, 0.25, 2.0, true),
    models.black76Greeks(0.03, 0.035, 0.25, 2.0, false),
    models.bachelierGreeks(0.03, 0.035, 0.0075, 2.0, true),
    models.bachelierGreeks(-0.002, 0.001, 0.0075, 2.0, false),
    models.blackShiftedVega(-0.002, 0.001, 0.3, 2.0, 0.03),
  ],
  'closed_form.barrier_option_price': () =>
    [
      [120.0, 'up'],
      [85.0, 'down'],
    ].flatMap(([barrier, direction]) =>
      ['in', 'out'].map((knock) =>
        models.barrierOptionPrice(
          {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            dividend_yield: 0.01,
            volatility: 0.2,
            time_to_expiry: 1.0,
            option_type: 'call',
          },
          barrier,
          direction,
          knock
        )
      )
    ),
  'closed_form.asian': () => [
    models.asianOptionPrice(gbmMarket('call'), 12),
    models.asianOptionPrice(gbmMarket('put'), 12, 'geometric'),
    models.asianOptionPrice(gbmMarket('call'), 1, 'arithmetic'),
  ],
  'closed_form.quanto': () => [
    models.quantoOptionPrice(
      {
        spot: 100.0,
        strike: 105.0,
        rate: 0.04,
        dividend_yield: 0.02,
        volatility: 0.25,
        time_to_expiry: 1.5,
        option_type: 'call',
      },
      0.01,
      0.1,
      -0.3
    ),
    models.quantoOptionPrice(
      {
        spot: 100.0,
        strike: 105.0,
        rate: 0.04,
        dividend_yield: 0.02,
        volatility: 0.25,
        time_to_expiry: 1.5,
        option_type: 'put',
      },
      0.01,
      0.1,
      -0.3
    ),
  ],
  'fourier.heston': () => [
    models.hestonPrice(
      {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: 'call',
      },
      { v0: 0.04, kappa: 2.0, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 }
    ),
    models.hestonPrice(
      {
        spot: 100.0,
        strike: 110.0,
        rate: 0.05,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: 'put',
      },
      { v0: 0.04, kappa: 2.0, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 }
    ),
  ],
  'fourier.cos': () => [
    models.vgCosPrice(
      {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: 'call',
      },
      0.2,
      -0.14,
      0.2,
      { initial_terms: 128, initial_l: 10, price_abs_tol: 1e-8 }
    ),
    models.vgCosPrice(
      {
        spot: 100.0,
        strike: 95.0,
        rate: 0.05,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: 'put',
      },
      0.2,
      -0.14,
      0.2,
      { initial_terms: 512, initial_l: 10, price_abs_tol: 1e-8 }
    ),
    models.mertonJumpCosPrice(
      {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: 'call',
      },
      0.2,
      -0.1,
      0.15,
      0.5,
      { initial_terms: 128, initial_l: 10, price_abs_tol: 1e-8 }
    ),
    models.mertonJumpCosPrice(
      {
        spot: 100.0,
        strike: 95.0,
        rate: 0.05,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        option_type: 'put',
      },
      0.2,
      -0.1,
      0.15,
      0.5,
      { initial_terms: 512, initial_l: 10, price_abs_tol: 1e-8 }
    ),
  ],
  'volatility.convert_atm': () => [
    volatility.convertAtmVolatility(0.2, 'lognormal', 'normal', 0.03, 2.0),
    volatility.convertAtmVolatility(0.006, 'normal', 'lognormal', 0.03, 2.0),
    volatility.convertAtmVolatility(
      0.2,
      { shifted_lognormal: { shift: 0.02 } },
      'normal',
      0.03,
      2.0
    ),
  ],
  'volatility.calibrate_svi': () =>
    volatility.calibrateSvi(
      STRIKES,
      STRIKES.map((strike) => volatility.sviImpliedVol(SVI, Math.log(strike / 100.0), 1.0)),
      100.0,
      1.0,
      0.001
    ),
};

/** Reduce a result to JSON data (typed arrays become arrays). */
const plain = (value) =>
  JSON.parse(
    JSON.stringify(value, (_key, item) => (ArrayBuffer.isView(item) ? Array.from(item) : item))
  );

function assertClose(actual, expected, where) {
  if (typeof expected === 'number') {
    assert.equal(typeof actual, 'number', where);
    const tolerance = Math.max(ABS_TOL, REL_TOL * Math.max(Math.abs(actual), Math.abs(expected)));
    assert.ok(Math.abs(actual - expected) <= tolerance, `${where}: ${actual} vs ${expected}`);
  } else if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual), where);
    assert.equal(actual.length, expected.length, where);
    expected.forEach((item, index) => assertClose(actual[index], item, `${where}[${index}]`));
  } else if (expected !== null && typeof expected === 'object') {
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), where);
    for (const key of Object.keys(expected))
      assertClose(actual[key], expected[key], `${where}.${key}`);
  } else {
    assert.equal(actual, expected, where);
  }
}

test('the golden file lists exactly the facade cases', () => {
  assert.deepEqual(Object.keys(CASES).sort(), Object.keys(GOLDEN).sort());
});

for (const [name, compute] of Object.entries(CASES)) {
  test(`WASM matches the cross-host golden: ${name}`, () => {
    assertClose(plain(compute()), GOLDEN[name], name);
  });
}

test('option market construction shares the validated greeks inputs', () => {
  const wire = {
    spot: 101.0,
    strike: 94.0,
    rate: 0.037,
    dividend_yield: 0.011,
    volatility: 0.24,
    time_to_expiry: 0.65,
    option_type: 'put',
  };
  const market = models.optionMarketParams(wire);
  assert.deepEqual(market, wire);
  assert.deepEqual(models.bsGreeks(market), models.bsGreeks(wire));
  const zeroVol = models.optionMarketParams({ ...wire, volatility: 0.0 });
  assert.equal(models.bsGreeks(zeroVol), null);
  assert.deepEqual(models.bsGreeksMany(zeroVol, [95, 105]), [null, null]);
  assert.throws(() => models.optionMarketParams({ ...wire, volatility: Number.NaN }), /volatility/);
});

test('option contract inputs are shared by closed-form and COS pricing', () => {
  const contract = models.optionContractParams({
    spot: 100,
    strike: 85,
    rate: 0.05,
    dividend_yield: 0.02,
    time_to_expiry: 1,
    option_type: 'call',
  });
  const market = models.optionContractParamsWithVolatility(contract, 0.2);
  assert.deepEqual(models.optionMarketParamsContract(market), contract);
  assert.ok(
    Math.abs(
      models.bsCosPrice(market, { initial_terms: 256, initial_l: 10, price_abs_tol: 1e-8 }) -
        models.bsPrice(market)
    ) < 1e-8
  );
  assert.throws(() => models.optionContractParams({ ...contract, strike: 0 }), /strike/);
});

test('direct SVI fit rejects a negative annual volatility error budget', () => {
  assert.throws(
    () =>
      models.volatility.calibrateSvi(
        [80, 90, 100, 110, 120],
        [0.24, 0.22, 0.2, 0.19, 0.185],
        100,
        1,
        -0.01
      ),
    /maximum annual volatility error/
  );
});
