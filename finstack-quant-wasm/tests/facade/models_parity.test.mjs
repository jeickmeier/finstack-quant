/**
 * Cross-host goldens for the `models` namespaces (parity slice P5).
 *
 * Each case computes one result through the WASM facade and compares it with
 * `finstack-quant-py/tests/data/models_parity_golden.json`. The pytest
 * `finstack-quant-py/tests/test_models_wasm_parity.py` computes the same cases
 * through the Python binding against the same file, so both hosts are pinned to
 * one read-only Rust baseline for host agreement. The independent controls
 * below test the financial quantities separately.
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
const INPUTS = JSON.parse(repoFile('finstack-quant-py/tests/data/models_parity_inputs.json'));
const GOLDEN = JSON.parse(repoFile('finstack-quant-py/tests/data/models_parity_golden.json'));
const REFERENCES = {
  ...JSON.parse(repoFile('finstack-quant-py/tests/data/models_credit_independent.json')),
  ...JSON.parse(repoFile('finstack-quant-py/tests/data/models_independent.json')),
};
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
  fixings: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map((step) => ({ step, multiplier: 1 })),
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
// Match the Python parity fixture's explicit flat-carry forwards and settlement.
const asianRequest = (optionType, averaging, schedule) => ({
  ...INPUTS.asian,
  option_type: optionType,
  averaging,
  projected_fixings: INPUTS[schedule],
});
/** `GBM` as the `GbmEuropeanFdSpec` of the finite-difference Greeks. */
const gbmFdSpec = (optionType) => ({
  ...gbmMarket(optionType),
  num_paths: 2000,
  use_parallel: false,
  antithetic: true,
  bump_fraction: 0.01,
  currency: 'USD',
  seed: '42',
});
const STATE = { type: 'feature', variable: 'leverage', basis: 'debt / assets', value: 0.8 };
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
const usd = (amount) => ({ amount, currency: 'USD' });
// A term loan with a pledged plant and a guarantee, notes at the holding company
// and an intercompany loan. The same structure is in `test_models_wasm_parity.py`.
const RECOVERY_STRUCTURE = {
  entities: [
    { id: 'HoldCo', assets: usd('10') },
    { id: 'OpCo', assets: usd('60'), administrative_cost: usd('5'), owner: 'HoldCo' },
  ],
  pools: [{ id: 'plant', entity: 'OpCo', value: usd('50'), haircut: 0.2 }],
  claims: [
    {
      id: 'term loan',
      amount: usd('100'),
      liens: [{ pool: 'plant', rank: 1 }],
      obligors: [
        { entity: 'OpCo', rank: 1 },
        { entity: 'HoldCo', rank: 1, cap: usd('50') },
      ],
    },
    { id: 'notes', amount: usd('50'), obligors: [{ entity: 'HoldCo', rank: 1 }] },
  ],
  intercompany: [
    { id: 'upstream', lender: 'HoldCo', borrower: 'OpCo', amount: usd('40'), rank: 1 },
  ],
};
const LME_STEPS = [
  { kind: 'drop_down', from: 'OpCo', to: 'UnSub', assets: usd('10'), pools: ['plant'] },
  {
    kind: 'uptier',
    exchanges: [
      { claim: 'term loan', participation: 0.6, exchange_rate: 0.9, new_claim: 'first-out' },
    ],
  },
  {
    kind: 'double_dip',
    claim: 'new notes',
    amount: usd('20'),
    finance_entity: 'Finance',
    owner: 'HoldCo',
    borrower: 'OpCo',
    loan_rank: 1,
    guarantors: [{ entity: 'OpCo', rank: 1 }],
    cash_kept: usd('20'),
  },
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
  observation_days: 20,
  bid: 99.95,
  ask: 100.05,
  avg_daily_volume: 1_000_000.0,
  spread_volatility: { kind: 'relative', value: 0.0002 },
};
const TRADE = {
  quantity: 50_000.0,
  horizon_days: 5.0,
  daily_volatility: 0.02,
  reference_price: 100,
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
// Fixed successive yield changes in decimal units, all four tenors.
const CHANGES = [
  [0.001, 0.001, 0, 0.001],
  [-0.002, -0.002, -0.001, -0.002],
  [0.003, 0.003, 0.003, 0.002],
  [0.001, 0, -0.001, 0.001],
  [-0.002, -0.002, -0.001, -0.002],
  [-0.001, 0.001, 0.001, 0.001],
  [0.004, 0.002, 0.002, 0.002],
];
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
const discountCurve = (knots) =>
  new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-15',
    knots: knots.flat(),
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
    credit.ToggleExerciseModel.equityComparison({
      paths: 8,
      steps: 2,
      horizon: 1,
      asset_vol: 0,
      risk_free_rate: 0.03,
      seed: '42',
      stream: '7',
      work_budget: 16,
    }).shouldPik({
      type: 'equity_comparison',
      asset_value: 125,
      debt: 100,
      cash_outflow: 2,
      pik_addition: 2,
    }),
  ],
  rating_factors: () => [
    credit.RatingFactorTable.fromRegistryId('moodys_standard').getFactor('B2'),
    credit.RatingFactorTable.defaultCalibration().getFactor('Baa3'),
    credit.RatingFactorTable.defaultCalibration().defaultFactor,
  ],
  'liability_management.exchange_offer': () => {
    const usd = (amount) => ({ amount, currency: 'USD' });
    return credit.liabilityManagement.analyzeExchangeOffer({
      position_id: 'loan-42',
      valuation_date: '2026-03-31',
      exchange_type: 'discount',
      holdout_pv: usd('60'),
      replacement_claims_pv: usd('75'),
      tender_cash_pv: usd('2'),
      equity_pv: usd('3'),
      minimum_gain: usd('20'),
      old_par: usd('50'),
    });
  },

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
  entity_recovery: () => credit.entityRecovery.entityRecovery(RECOVERY_STRUCTURE),
  lme_recovery: () => credit.lmeRecovery.lmeRecovery(RECOVERY_STRUCTURE, LME_STEPS),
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
    correlation.choleskyCorrelation([1.0, 0.5, 0.5, 1.0], 2, 0.0),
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

  'factor.forecast_years': () => {
    const model = factorCredit.CreditFactorModel.fromJson(CANONICAL_MODEL);
    const forecast = new factorCredit.FactorCovarianceForecast(model);
    return [forecast.covarianceAt(0.25).data[0], forecast.idiosyncraticVol('ISSUER-A', 0.25)];
  },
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
        confidence: 0.95,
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
  ],

  'liquidity.inputs_and_risk': () => [
    liquidity.liquidityProfile(PROFILE),
    liquidity.tradeParams(TRADE),
    liquidity.liquidityProfileSpread(PROFILE),
    liquidity.liquidityProfileRelativeSpread(PROFILE),
    liquidity.liquidityProfileHalfSpread(PROFILE),
    liquidity.daysToLiquidate(-1, 0, 0.1),
    liquidity.daysToLiquidate(1, 100, 0.5),
    liquidity.liquidityTier(2, [2, 5, 20, 60]),
    liquidity.lvarBangia(-1000, -100000, 0.02),
    liquidity.lvarBangia(0, 100, 0.02),
    new liquidity.KyleLambdaModel(1e-7).estimateCost({
      quantity: 0,
      horizon_days: 1,
      daily_volatility: 0,
      reference_price: 1,
    }),
    liquidity.rollEffectiveSpread([0.01, -0.01]),
    liquidity.kyleVolumeProxy([0.01, -0.02], [100, 200], 50),
    liquidity.amihudIlliquidity([0.01, -0.02], [100, 200]),
  ],
  'liquidity.almgren_chriss': () => {
    const almgren = new liquidity.AlmgrenChrissModel(1e-7, 1e-6, 1.0);
    return [
      almgren.estimateCost(TRADE),
      almgren.optimalTrajectory(TRADE, 5, 1e-6),
      [
        liquidity.liquidityProfileMid(PROFILE),
        liquidity.liquidityProfileRelativeSpreadVolatility(PROFILE),
      ],
    ];
  },
  'liquidity.kyle': () => {
    const kyle = new liquidity.KyleLambdaModel(1e-7);
    return [kyle.lambda, kyle.estimateCost(TRADE), kyle.uniformTrajectory(TRADE, 4)];
  },

  'monte_carlo.european': () => {
    const european = new monteCarlo.EuropeanPricer(2000, 42, false);
    return [
      money(european.priceGbm(gbmMarket('call'), gbmGrid).estimate),
      money(european.priceGbm(gbmMarket('put'), { ...gbmGrid, num_steps: 16 }, 'EUR').estimate),
    ];
  },
  'monte_carlo.gbm_capture': () => {
    const european = new monteCarlo.EuropeanPricer(10, 42, false);
    const result = european.priceGbm(gbmMarket('call'), { ...gbmGrid, num_steps: 3 }, 'USD', {
      mode: 'sample',
      count: 3,
      seed: '17',
      payoffs: true,
    });
    european.free();
    return result.capture;
  },
  'monte_carlo.asian': () => {
    const asian = new monteCarlo.PathDependentPricer(2000, 42, false);
    return [
      money(asian.priceAsian(gbmMarket('call'), asianSettings).estimate),
      money(asian.priceAsian(gbmMarket('put'), asianSettings).estimate),
    ];
  },
  'monte_carlo.lrm_greeks': () => {
    const asian = new monteCarlo.PathDependentPricer(2000, 42, false);
    return [
      asian.priceWithLrmGreeks(gbmMarket('call'), asianSettings),
      asian.priceWithLrmGreeks(gbmMarket('put'), asianSettings, 'EUR'),
    ];
  },
  'monte_carlo.lsmc': () => {
    const lsmc = new monteCarlo.LsmcPricer({
      time_grid: { type: 'uniform', expiry: 1.0, num_steps: 20 },
      exercise_at_start: true,
      training_paths: 2000,
      num_paths: 2000,
      seed: '42',
      antithetic: true,
      use_parallel: false,
      basis_degree: 2,
      rank_tolerance: 1e-10,
      max_iterations: 100,
      currency: 'USD',
    });
    const diagnostics = lsmc.priceAmericanUnbiased(gbmMarket('put'), 4000).exercise_boundary;
    assert.ok(diagnostics.length > 0);
    assert.ok(diagnostics.every((point) => point.exercised_paths <= point.itm_paths));
    assert.deepEqual(
      lsmc.priceAmericanUnbiased(gbmMarket('put'), 6000).exercise_boundary,
      diagnostics
    );
    return [
      money(lsmc.priceAmerican(gbmMarket('put')).estimate),
      money(lsmc.priceAmerican(gbmMarket('call')).estimate),
      money(lsmc.priceAmericanUnbiased(gbmMarket('put'), 4000).estimate),
      money(lsmc.priceAmericanUnbiased(gbmMarket('call'), 4000).estimate),
      lsmc.trainingPaths,
      lsmc.basisDegree,
    ];
  },
  'monte_carlo.finite_diff': () => [
    monteCarlo.finiteDiffDelta(gbmFdSpec('call')),
    monteCarlo.finiteDiffGamma(gbmFdSpec('put')),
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
    const { estimate } = new monteCarlo.EuropeanPricer(2000, 42, false).priceGbm(
      gbmMarket('call'),
      gbmGrid
    );
    return monteCarlo.relativeStderr(estimate);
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
    new hullWhite.HullWhiteParams(0.05, 0.01).bondVol(0.0, 1.0, 5.0),
    hullWhite.hw1fZcbOptionPrice(0.95, 0.8, 0.84, 0.02, true),
    hullWhite.hw1fCapletForwardRateNormalVol(0.05, 0.01, 1.0, 0.25),
    hullWhite.hw1fCapFloorPrice(
      new hullWhite.HullWhiteParams(0.05, 0.01),
      CAP_PERIODS,
      0.03,
      true,
      discountCurve(INPUTS.discount),
      discountCurve(INPUTS.discount)
    ),
    hullWhite.hw1fCapFloorPrice(
      new hullWhite.HullWhiteParams(0.05, 0.01),
      CAP_PERIODS,
      0.03,
      false,
      discountCurve(INPUTS.discount),
      discountCurve(INPUTS.projection)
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
      dtsm.YieldPca.fitYieldChanges(CHANGES, TENORS).truncated(2).eigenvalues,
      list(dtsm.YieldPca.fitYieldChanges(CHANGES, TENORS).scenario([1.0, 0.0])),
      list(dtsm.YieldPca.fitYieldChanges(CHANGES, TENORS).cumulativeVariance),
    ];
  },

  'volatility.local_vol': () => {
    const localVol = volatility.localVolFromImpliedVol(
      core.VolSurface.fromJson(LV_IMPLIED),
      LV_FORWARDS,
      'flat'
    );
    return [
      localVol,
      volatility.localVolValue(localVol, 0.75, 95.0),
      volatility.localVolValue(localVol, 5.0, 60.0),
      volatility.localVolFromImpliedVolSmoothed(
        core.VolSurface.fromJson(LV_IMPLIED),
        LV_FORWARDS,
        10.0,
        'flat'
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
      {
        forward_prices: [100, 100],
        total_variance_abs_tol: 1e-10,
        check_butterfly: true,
        check_local_vol_density: true,
      }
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
        INPUTS.fx_forwards,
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
    models.blackShiftedGreeks(-0.002, 0.001, 0.3, 2.0, 0.03, true).vega,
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
    models.asianOptionPrice(asianRequest('call', 'arithmetic', 'monthly')),
    models.asianOptionPrice(asianRequest('put', 'geometric', 'monthly')),
    models.asianOptionPrice(asianRequest('call', 'arithmetic', 'terminal')),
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
    volatility.convertAtmVolatility(0.2, 'lognormal', 'normal', 0.03, 2.0, 1e-12, 1e-9),
    volatility.convertAtmVolatility(0.006, 'normal', 'lognormal', 0.03, 2.0, 1e-12, 1e-9),
    volatility.convertAtmVolatility(
      0.2,
      { shifted_lognormal: { shift: 0.02 } },
      'normal',
      0.03,
      2.0,
      1e-12,
      1e-9
    ),
  ],
  'volatility.calibrate_svi': () =>
    volatility.calibrateSvi(STRIKES, INPUTS.svi_quotes, 100.0, 1.0, 0.001),
};

/** Reduce a result to JSON data (typed arrays become arrays). */
const plain = (value) =>
  JSON.parse(
    JSON.stringify(value, (_key, item) => (ArrayBuffer.isView(item) ? Array.from(item) : item))
  );

const DECIMAL_AMOUNT_RE = /^-?\d+(?:\.\d+)?$/;

function moneyAmountNumber(actual, where) {
  assert.equal(typeof actual, 'string', where);
  assert.match(actual, DECIMAL_AMOUNT_RE, where);
  const parsed = Number(actual);
  assert.ok(Number.isFinite(parsed), where);
  return parsed;
}

function assertClose(actual, expected, where) {
  if (typeof expected === 'number') {
    const actualNum = where.endsWith('.amount') ? moneyAmountNumber(actual, where) : actual;
    assert.equal(typeof actualNum, 'number', where);
    const tolerance = Math.max(
      ABS_TOL,
      REL_TOL * Math.max(Math.abs(actualNum), Math.abs(expected))
    );
    assert.ok(Math.abs(actualNum - expected) <= tolerance, `${where}: ${actualNum} vs ${expected}`);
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

// Reference rows select independently verified quantities. The full parity
// checks below also cover host representation, shape and all other fields.
function assertIndependent(actual, expected, absTol, where) {
  if (typeof expected === 'number') {
    const actualNum = where.endsWith('.amount') ? moneyAmountNumber(actual, where) : actual;
    assert.equal(typeof actualNum, 'number', where);
    assert.ok(Number.isFinite(actualNum), where);
    assert.ok(Math.abs(actualNum - expected) <= absTol, `${where}: ${actualNum} vs ${expected}`);
  } else if (expected !== null && typeof expected === 'object') {
    for (const [key, value] of Object.entries(expected)) {
      assertIndependent(actual[key], value, absTol, `${where}.${key}`);
    }
  } else {
    assert.equal(actual, expected, where);
  }
}

for (const [name, { source, abs_tol, expected }] of Object.entries(REFERENCES)) {
  test(`WASM matches independent reference: ${name}`, () => {
    assertIndependent(plain(CASES[name]()), expected, abs_tol, `${name} (${source})`);
  });
}

test('yield panels and explicit changes agree with the NumPy sample covariance spectrum', () => {
  const values = CASES['dtsm.yield_pca']();
  const eigenvalues = [
    1.3220159284670893e-5, 1.0124073945523095e-6, 5.490099768013224e-7, 2.7947153499281792e-8,
  ];
  assertClose(
    values[0],
    [0.8926795658459447, 0.0683619141016029, 0.0370714132245266, 0.0018871068279257806],
    'variance shares'
  );
  assertClose(values[1], eigenvalues, 'yield panel');
  assertClose(values[5], eigenvalues.slice(0, 2), 'yield changes');
});

test('every facade case has an independent reference and a cross-host parity row', () => {
  assert.deepEqual(Object.keys(REFERENCES).sort(), Object.keys(CASES).sort());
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

test('credit input factories reject nonfinite data', () => {
  const config = { num_paths: 100, seed: '42', confidence: 0.99, copula: { type: 'gaussian' } };
  const factories = [
    [correlation.creditExposure, EXPOSURES[0], 'notional'],
    [correlation.portfolioLossConfig, config, 'confidence'],
    [credit.pd.masterScaleGrade, GRADES[0], 'upper_pd'],
    [credit.scoring.altmanZScoreInput, ALTMAN_Z, 'ebit_to_total_assets'],
    [credit.scoring.altmanZPrimeInput, ALTMAN_Z_PRIME, 'sales_to_total_assets'],
    [
      credit.scoring.altmanZDoublePrimeInput,
      ALTMAN_Z_DOUBLE_PRIME,
      'book_equity_to_total_liabilities',
    ],
    [credit.scoring.ohlsonOScoreInput, OHLSON, 'log_total_assets_adjusted'],
    [credit.scoring.zmijewskiInput, ZMIJEWSKI, 'net_income_to_total_assets'],
  ];
  for (const [make, fields, key] of factories) {
    assert.deepEqual(make(fields), fields);
    assert.deepEqual(make(JSON.stringify(fields)), fields);
    for (const bad of [NaN, Infinity, -Infinity]) {
      assert.throws(
        () => make({ ...fields, [key]: bad }),
        (e) => e.kind === 'invalid_type'
      );
    }
  }
  assert.throws(
    () => correlation.creditExposure({ ...EXPOSURES[0], factor_loadings: [0.1, NaN] }),
    (e) => e.kind === 'invalid_type'
  );
});
