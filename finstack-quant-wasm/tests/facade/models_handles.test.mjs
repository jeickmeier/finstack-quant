/**
 * Behaviour of the `models` handles and functions bound in parity slice P5
 * that a numeric golden does not show: JSON round trips, error kinds, strict
 * input conversion, builder ownership and optional-argument defaults.
 *
 * The numeric results are pinned across hosts by `models_parity.test.mjs`.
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

test('Student-t rejects degrees of freedom outside its qualified range', () => {
  for (const df of [2, 1e8 + 1, Number.NaN]) {
    assert.throws(() => models.correlation.CopulaSpec.studentT(df), /degrees of freedom/i);
  }
});

const repoFile = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8');
const { correlation, credit, liquidity, monteCarlo, volatility } = models;
const factorCredit = models.factor.credit;
const factorRisk = models.factor.risk;
const { dtsm, hullWhite } = models.rates;

const kind = (expected) => (e) => e instanceof Error && e.kind === expected;
const invalidType = (e) => e instanceof TypeError && e.kind === 'invalid_type';
const scale = () => credit.migration.RatingScale.custom(['A', 'B', 'D']);
const generator = () =>
  new credit.migration.GeneratorMatrix(scale(), [-0.1, 0.08, 0.02, 0.1, -0.2, 0.1, 0, 0, 0]);

test('every serde handle round-trips its canonical JSON', () => {
  const handles = [
    [credit.MertonModel, new credit.MertonModel(100, 0.25, 80, 0.05)],
    [credit.MertonBarrierType, credit.MertonBarrierType.firstPassage(0.02)],
    [credit.AssetDynamics, credit.AssetDynamics.jumpDiffusion(0.5, -0.05, 0.1)],
    [credit.DynamicRecoverySpec, credit.DynamicRecoverySpec.linearDecline(0.4, 100, 0.1, 0.05)],
    [credit.EndogenousHazardSpec, credit.EndogenousHazardSpec.exponential(0.1, 1.5, 2)],
    [credit.ToggleExerciseModel, credit.ToggleExerciseModel.stochastic('leverage', -2, 4)],
    [credit.RatingFactorTable, credit.RatingFactorTable.defaultCalibration()],
    [credit.lgd.BetaRecovery, new credit.lgd.BetaRecovery(0.4, 0.2)],
    [credit.lgd.WorkoutCosts, new credit.lgd.WorkoutCosts(0.05, 0.03)],
    [credit.lgd.DownturnLgd, credit.lgd.DownturnLgd.stressed(0.15, 0.3, 0.999)],
    [credit.lgd.EadCalculator, new credit.lgd.EadCalculator(600, 400, 0.75)],
    [credit.pd.MasterScale, credit.pd.MasterScale.defaultCalibration()],
    [credit.migration.RatingScale, scale()],
    [credit.migration.TransitionMatrix, credit.migration.project(generator(), 1)],
    [credit.migration.GeneratorMatrix, generator()],
    [credit.migration.MigrationSimulator, new credit.migration.MigrationSimulator(generator(), 5)],
    [correlation.CopulaSpec, correlation.CopulaSpec.studentT(5)],
    [correlation.RecoverySpec, correlation.RecoverySpec.constant(0.4)],
    [liquidity.AlmgrenChrissModel, new liquidity.AlmgrenChrissModel(1e-7, 1e-6, 1)],
    [liquidity.KyleLambdaModel, new liquidity.KyleLambdaModel(2e-7)],
    [
      dtsm.YieldPanel,
      new dtsm.YieldPanel(
        [1, 5],
        [
          [0.03, 0.04],
          [0.031, 0.041],
        ]
      ),
    ],
    [dtsm.DieboldLi, new dtsm.DieboldLi(0.6)],
    [hullWhite.HullWhiteParams, hullWhite.HullWhiteParams.piecewise(0.05, [0, 1], [0.01, 0.012])],
  ];
  for (const [cls, handle] of handles) {
    const text = handle.toJson();
    assert.equal(typeof text, 'string', cls.name);
    assert.equal(cls.fromJson(text).toJson(), text, `${cls.name} from text`);
    assert.equal(cls.fromJson(JSON.parse(text)).toJson(), text, `${cls.name} from object`);
    assert.throws(() => cls.fromJson(7), invalidType, cls.name);
  }
});

test('simulation batches round-trip and expose their paths', () => {
  const simulator = new credit.migration.MigrationSimulator(generator(), 5);
  const batch = simulator.simulate(0, 20, '7');
  assert.equal(batch.length, 20);
  assert.equal(batch.paths.length, 20);
  const copy = credit.migration.RatingPaths.fromJson(batch.toJson());
  assert.equal(copy.defaultRate, batch.defaultRate);
  const path = credit.migration.RatingPath.fromJson(batch.paths[0].toJson());
  assert.equal(path.stateAt(0), 0);
  assert.equal(path.labelAt(0), 'A');
  assert.equal(path.horizon, 5);
  assert.equal(path.scale.nStates, 3);
  assert.equal(path.nTransitions(), path.transitions().length - 1);
  assert.equal(path.defaulted(), path.defaultTime() !== undefined);
  assert.equal(simulator.horizon, 5);
  assert.equal(simulator.generator.nStates, 3);
  // Equal seeds give equal paths; the seed may be a number or a decimal string.
  assert.equal(simulator.simulate(0, 20, 7).toJson(), batch.toJson());
});

test('migration lookups report the Rust error kind', () => {
  const matrix = credit.migration.project(generator(), 1);
  assert.throws(() => matrix.probability('A', 'ZZ'), kind('not_found'));
  assert.throws(() => matrix.probabilityByIndex(0, 3), kind('validation'));
  assert.throws(() => matrix.probabilityByIndex(-1, 0), invalidType);
  assert.throws(() => generator().exitRate('ZZ'), kind('not_found'));
  assert.throws(() => scale().indexOfRequired('ZZ'), kind('not_found'));
  assert.equal(scale().indexOf('ZZ'), undefined);
  assert.equal(scale().labelOf(9), undefined);
  assert.equal(scale().labelOf(1), 'B');
  assert.equal(credit.migration.RatingScale.custom(['A', 'B', 'D'], 'B').defaultState(), 1);
  assert.throws(() => credit.migration.RatingScale.custom(['A']), kind('validation'));
  assert.throws(() => credit.migration.RatingScale.custom('A,B'), invalidType);
  assert.throws(() => new credit.migration.MigrationSimulator(generator(), 0), kind('validation'));
  assert.throws(
    () => new credit.migration.MigrationSimulator(generator(), 5).empiricalMatrix(0, 7),
    kind('validation')
  );
  // A transition matrix accepts flat row-major data or an array of rows.
  const flat = new credit.migration.TransitionMatrix(
    scale(),
    [0.9, 0.08, 0.02, 0.1, 0.8, 0.1, 0, 0, 1],
    1
  );
  const rows = new credit.migration.TransitionMatrix(scale(), flat.toRows(), 1);
  assert.equal(rows.toJson(), flat.toJson());
  assert.throws(
    () =>
      new credit.migration.TransitionMatrix(
        scale(),
        [
          [0.9, 0.1],
          [0.1, 0.8, 0.1],
          [0, 0, 1],
        ],
        1
      ),
    kind('validation')
  );
  assert.equal(matrix.horizon, 1);
  assert.equal(matrix.nStates, 3);
  assert.equal(matrix.scale.labels().join(), 'A,B,D');
  const fitted = credit.migration.GeneratorMatrix.fromTransitionMatrix(matrix, 1e-6);
  assert.ok(fitted.roundTripError < 1e-6);
  assert.ok(fitted.regularizationL1 >= 0);
  assert.equal(fitted.scale.nStates, 3);
});

test('the workout builder is consumed by each call and validates collateral', () => {
  const builder = credit.lgd.WorkoutLgd.builder();
  const next = builder.workoutYears(2);
  assert.throws(() => builder.discountRate(0.05), /null pointer|moved|freed|destroyed/i);
  const workout = next
    .discountRate(0.05)
    .collateral({ collateral_type: 'cash', book_value: 10, haircut: 0 })
    .build();
  assert.equal(workout.workoutYears, 2);
  assert.equal(workout.discountRate, 0.05);
  assert.deepEqual(workout.collateral, [{ collateral_type: 'cash', book_value: 10, haircut: 0 }]);
  assert.ok(workout.costs.totalRate >= 0);
  assert.throws(
    () =>
      credit.lgd.WorkoutLgd.builder().collateral({
        collateral_type: 'cash',
        book_value: 10,
        haircut: 1.5,
      }),
    kind('validation')
  );
  assert.throws(
    () =>
      credit.lgd.WorkoutLgd.builder().collateral({
        collateral_type: 'gold',
        book_value: 10,
        haircut: 0,
      }),
    kind('validation')
  );
  assert.throws(
    () => credit.lgd.WorkoutLgd.builder().collateralPieces('not json'),
    kind('validation')
  );
  assert.throws(() => workout.evaluate(-1), kind('validation'));
});

test('LGD, EAD and PD handles expose their accessors and reject bad input', () => {
  const beta = new credit.lgd.BetaRecovery(0.4, 0.2);
  assert.equal(beta.mean, 0.4);
  assert.equal(beta.stdDev, 0.2);
  assert.ok(beta.mode === undefined || typeof beta.mode === 'number');
  assert.throws(() => new credit.lgd.BetaRecovery(0.4, 2), kind('validation'));
  assert.throws(() => new credit.lgd.BetaRecovery(0.5, 1e-300), kind('validation'));
  const concentrated = new credit.lgd.BetaRecovery(0.5, 3e-155);
  assert.deepEqual(Array.from(concentrated.sampleSeeded(4, 173)), [0.5, 0.5, 0.5, 0.5]);
  assert.throws(() => beta.quantile(2), kind('validation'));
  assert.throws(() => beta.sampleSeeded(1.5, 7), invalidType);
  assert.throws(
    () => credit.lgd.seniorityRecoveryStats('nope', 'moodys_recovery_1982_2023'),
    kind('validation')
  );
  assert.throws(
    () => credit.lgd.seniorityRecoveryStats('senior_secured', 'nope'),
    kind('not_found')
  );

  const costs = new credit.lgd.WorkoutCosts(0.05, 0.03);
  assert.equal(costs.directCostRate, 0.05);
  assert.equal(costs.indirectCostRate, 0.03);
  assert.ok(Math.abs(costs.totalRate - 0.08) < 1e-15);
  assert.equal(credit.lgd.WorkoutCosts.zero().totalRate, 0);
  assert.throws(() => new credit.lgd.WorkoutCosts(-1, 0), kind('validation'));

  const downturn = credit.lgd.DownturnLgd.regulatoryFloor(0.08, 0.1);
  assert.equal(downturn.method, 'regulatory_floor');
  assert.deepEqual(downturn.params, { regulatory_floor: { add_on: 0.08, floor: 0.1 } });
  assert.equal(credit.lgd.DownturnLgd.stressed(0.15, 0.3, 0.999).method, 'stressed_approximation');
  assert.throws(() => credit.lgd.DownturnLgd.fromRegistryId('nope'), kind('not_found'));
  assert.throws(
    () =>
      credit.lgd.DownturnLgd.fromJson({ method: { regulatory_floor: { add_on: -1, floor: 0.1 } } }),
    kind('validation')
  );

  assert.equal(new credit.lgd.EadCalculator(600, 0, 0.75).leqFromObservedEad(600), undefined);
  assert.throws(() => new credit.lgd.EadCalculator(600, 400, 1.5), kind('validation'));
  assert.throws(() => new credit.lgd.EadCalculator(-1, 0, 0.5), kind('validation'));

  const scaleHandle = credit.pd.MasterScale.fromRegistryId('moodys_assumptions');
  assert.equal(scaleHandle.grades.length, scaleHandle.nGrades);
  assert.equal(typeof scaleHandle.grades[0].label, 'string');
  assert.throws(() => scaleHandle.mapPd(5), kind('validation'));
  assert.throws(() => scaleHandle.mapPds([0.01, -1]), kind('validation'));
  assert.throws(() => new credit.pd.MasterScale([]), kind('validation'));
  assert.throws(() => credit.pd.MasterScale.fromRegistryId('nope'), kind('not_found'));
  // Altman scores carry no implied PD, so they cannot be mapped to a grade.
  const altman = {
    working_capital_to_total_assets: 0.1,
    retained_earnings_to_total_assets: 0.2,
    ebit_to_total_assets: 0.15,
    market_equity_to_total_liabilities: 1.5,
    sales_to_total_assets: 1.1,
  };
  assert.throws(
    () => scaleHandle.mapScore(credit.scoring.altmanZScore(altman)),
    kind('validation')
  );
  assert.equal(
    credit.scoring.creditScoreReport({ model: 'altman_z_score', input: altman }).grade,
    null
  );
  assert.throws(() => credit.pd.pitToTtc(1.5, 0.15, 0), kind('validation'));
  assert.throws(() => credit.pd.centralTendency([]), kind('validation'));
  assert.throws(() => credit.scoring.altmanZScore({ ...altman, extra: 1 }), kind('validation'));
  const missing = { ...altman };
  delete missing.sales_to_total_assets;
  assert.throws(() => credit.scoring.altmanZScore(missing), kind('validation'));
  assert.throws(
    () =>
      credit.scoring.ohlsonOScore({
        log_total_assets_adjusted: 5,
        total_liabilities_to_total_assets: 0.6,
        working_capital_to_total_assets: 0.1,
        current_liabilities_to_current_assets: 0.8,
        liabilities_exceed_assets: 0.5,
        net_income_to_total_assets: 0.05,
        funds_from_operations_to_total_liabilities: 0.2,
        negative_net_income_two_years: 0,
        net_income_change: 0.1,
      }),
    kind('validation')
  );
  assert.throws(
    () => credit.scoring.creditScoreReport({ model: 'beaver', input: altman }),
    kind('validation')
  );
  assert.throws(() => credit.recoveryWaterfall.allocateRecovery(-1, []), kind('validation'));
  assert.throws(
    () => credit.recoveryWaterfall.allocateRecovery(100, [{ id: 'x' }]),
    kind('validation')
  );
});

// Twins of the Python properties `RecoveryClaim.total_claim` and
// `CollateralPiece.liquidation_value`, computed by the same Rust methods.
test('recovery-claim and collateral-piece derived values are computed in Rust', () => {
  const claim = {
    id: 'TL-B',
    seniority: 'senior_secured',
    priority: 1,
    principal: 100,
    accrued: 5,
    penalties: 1,
    collateral_value: null,
    collateral_haircut: 0,
  };
  assert.equal(credit.recoveryWaterfall.recoveryClaimTotalClaim(claim), 106);
  assert.equal(credit.recoveryWaterfall.recoveryClaimTotalClaim(JSON.stringify(claim)), 106);
  assert.throws(
    () => credit.recoveryWaterfall.recoveryClaimTotalClaim({ id: 'x' }),
    kind('validation')
  );
  assert.throws(() => credit.recoveryWaterfall.recoveryClaimTotalClaim(1), invalidType);

  const piece = { collateral_type: 'real_estate', book_value: 800_000, haircut: 0.25 };
  assert.equal(credit.lgd.collateralPieceLiquidationValue(piece), 600_000);
  assert.throws(
    () => credit.lgd.collateralPieceLiquidationValue({ ...piece, haircut: 1.5 }),
    kind('validation')
  );
  assert.throws(() => credit.lgd.collateralPieceLiquidationValue(null), invalidType);
});

test('correlation handles expose their accessors and reject bad input', () => {
  const pair = new correlation.CorrelatedBernoulli(0.1, 0.2, 0.3);
  assert.equal(pair.p1, 0.1);
  assert.equal(pair.p2, 0.2);
  const [low, high] = correlation.correlationBounds(0.2, 0.6);
  for (const [rho, joint] of [
    [low, 0],
    [high, 0.2],
  ]) {
    const endpoint = new correlation.CorrelatedBernoulli(0.2, 0.6, rho);
    assert.equal(endpoint.jointP11, joint);
    endpoint.free();
  }
  for (const p of [2 ** -35, 2 ** -40]) {
    const rare = new models.correlation.CorrelatedBernoulli(p, p, 1);
    assert.equal(rare.jointP11, p);
    assert.equal(rare.conditionalP2GivenX1(), 1);
    assert.equal(new models.correlation.CorrelatedBernoulli(p, p, 0).jointP11, p * p);
    assert.throws(() => new models.correlation.CorrelatedBernoulli(p, p, -1), /infeasible/);
  }
  assert.ok(Math.abs(pair.jointP11 + pair.jointP10 + pair.jointP01 + pair.jointP00 - 1) < 1e-15);
  assert.ok(pair.sampleFromUniform(0.5) instanceof Uint8Array);
  assert.throws(() => pair.sampleFromUniform(2), kind('validation'));
  assert.throws(() => new correlation.CorrelatedBernoulli(2, 0.2, 0.3), kind('validation'));

  const spec = correlation.LatentFactorSpec.singleFactor(0.25, 0.1);
  assert.equal(spec.numFactors, 1);
  assert.deepEqual(spec.build().factorNames.length, 1);
  const two = new correlation.LatentTwoFactor(0.2, 0.25, -0.3);
  assert.equal(two.numFactors, 2);
  assert.equal(two.prepayVol, 0.2);
  assert.equal(two.creditVol, 0.25);
  const single = new correlation.LatentSingleFactor(0.25, 0.1);
  assert.equal(single.meanReversion, 0.1);
  assert.equal(single.numFactors, 1);
  const multi = new correlation.LatentMultiFactor(2, [0.2, 0.3], [1, 0.5, 0.5, 1]);
  assert.equal(multi.numFactors, 2);
  assert.deepEqual(Array.from(multi.volatilities), [0.2, 0.3]);
  assert.throws(() => multi.generateCorrelatedFactors([1]), kind('validation'));
  assert.throws(
    () => new correlation.LatentMultiFactor(2, [0.2], [1, 0.5, 0.5, 1]),
    kind('validation')
  );
  assert.equal(correlation.choleskyCorrelation([10000, 0, 0, 1e-8], 2, 0)[3], 0.0001);
  assert.equal(correlation.choleskyCorrelation([10000, 0, 0, 1e-8], 2, 1e-10)[3], 0);
  assert.throws(() => correlation.choleskyCorrelation([1, 2, 2, 1], 2, 0.0), kind('computation'));
  assert.throws(
    () => correlation.choleskyCorrelation([1, 0.5, 0.4, 1], 2, 0.0),
    kind('validation')
  );

  const exposures = [
    { id: 'A', notional: 100, default_probability: 0.02, lgd: 0.6, factor_loadings: [0.4] },
  ];
  const config = { num_paths: 100, seed: '1', confidence: 0.95, copula: { type: 'gaussian' } };
  const result = correlation.simulatePortfolioLoss(exposures, config);
  assert.equal(result.losses.length, 100);
  const signed = [{ ...exposures[0], default_probability: 0.5, factor_loadings: [0, -1] }];
  const recovery = correlation.RecoverySpec.marketCorrelated(0.5, 0.25, 1).toJson();
  const losses = correlation.simulatePortfolioLoss(
    signed,
    { ...config, recovery_factor_index: 1 },
    recovery
  ).losses;
  assert.ok(Math.max(...losses) > 0 && Math.max(...losses) <= 50);
  assert.throws(
    () => correlation.simulatePortfolioLoss(signed, config, recovery),
    kind('validation')
  );
  // `null` and an omitted recovery are the same call.
  assert.equal(
    correlation.simulatePortfolioLoss(exposures, config, null).toJson(),
    result.toJson()
  );
  assert.throws(
    () =>
      correlation.simulatePortfolioLoss(exposures, {
        ...config,
        num_paths: correlation.maxPortfolioLossPaths() + 1,
      }),
    kind('validation')
  );
  assert.throws(() => correlation.simulatePortfolioLoss(exposures, 'nope'), kind('validation'));
});

test('factor handles and helpers follow the Rust accessors', () => {
  const horizon = factorCredit.VolHorizon.nSteps(3);
  assert.equal(horizon.toString(), '{"n_steps": 3}');
  assert.equal(horizon.yearsValue, undefined);
  assert.equal(factorCredit.VolHorizon.years(0.5).n, undefined);
  assert.equal(factorCredit.VolHorizon.parse(horizon.toString()).n, 3);
  assert.equal(factorCredit.VolHorizon.oneStep().toString(), 'one_step');
  assert.throws(() => factorCredit.VolHorizon.years(-1), kind('validation'));
  assert.throws(() => factorCredit.VolHorizon.parse('soon'), kind('validation'));
  assert.throws(() => factorCredit.VolHorizon.nSteps(1.5), invalidType);

  const model = factorCredit.CreditFactorModel.fromJson(
    repoFile('finstack-quant/factor/tests/data/canonical/credit_factor_model.json')
  );
  assert.equal(model.factorIds().length, model.nFactors);
  assert.equal(model.issuerIds().length, model.nIssuers);
  assert.equal(model.levelNames().length, model.nLevels);
  assert.equal(model.calibrationWindow.length, 2);
  assert.deepEqual(model.covariance, model.config.covariance);
  assert.equal(typeof model.diagnostics, 'object');
  assert.equal(typeof model.staticCorrelation, 'object');
  // The horizon descriptor feeds the forecast methods, and a forecast
  // configuration validates through the free function.
  const forecast = new factorCredit.FactorCovarianceForecast(model);
  const covariance = forecast.covarianceAt(factorCredit.VolHorizon.oneStep().toString());
  assert.deepEqual(covariance.factor_ids, model.factorIds());
  // A horizon handle is read through its public `toString()` and stays
  // usable; the descriptor's JSON object form is accepted as well.
  const twoSteps = factorCredit.VolHorizon.nSteps(2);
  const viaHandle = forecast.covarianceAt(twoSteps);
  assert.deepEqual(forecast.covarianceAt(twoSteps), viaHandle);
  assert.equal(twoSteps.n, 2);
  assert.deepEqual(forecast.covarianceAt('{"n_steps": 2}'), viaHandle);
  assert.deepEqual(forecast.covarianceAt({ n_steps: 2 }), viaHandle);
  assert.throws(() => forecast.covarianceAt({ n_steps: 'two' }), kind('validation'));
  // A unit `RiskMeasure` variant is its bare wire label; the quoted JSON text
  // of the same label is equivalent.
  const oneStep = factorCredit.VolHorizon.oneStep().toString();
  const atVolatility = forecast.factorModelAt(oneStep, 'volatility');
  assert.equal(atVolatility.risk_measure, 'volatility');
  assert.deepEqual(atVolatility, forecast.factorModelAt(oneStep, '"volatility"'));
  assert.throws(() => forecast.factorModelAt(oneStep, 'nope'), kind('validation'));
  const firstFactor = model.factorIds()[0];
  assert.equal(
    models.factor.factorVariance(covariance, firstFactor),
    models.factor.factorCovariance(covariance, firstFactor, firstFactor)
  );
  const mixed = { factor_ids: ['index', 'rate'], n: 2, data: [10000, 0.005, 0.005, 1e-8] };
  assert.equal(models.factor.factorCorrelation(mixed, 'index', 'rate'), 0.5);
  assert.throws(
    () =>
      models.factor.factorCorrelation(
        { ...mixed, data: [10000, 0.02, 0.02, 1e-8] },
        'index',
        'rate'
      ),
    kind('validation')
  );
  assert.equal(models.factor.factorVariance(covariance, 'unknown'), 0);
  assert.equal(models.factor.factorCovarianceRows(covariance).length, model.nFactors);
  assert.equal(models.factor.validateFactorModelConfig(model.config), undefined);
  assert.throws(() => models.factor.validateFactorModelConfig({}), kind('validation'));
  assert.equal(typeof new factorCredit.CreditCalibrator().config.policy, 'string');

  const { decomposition } = factorRisk.positionRiskReport({
    position_ids: ['A', 'B'],
    source: {
      kind: 'parametric',
      weights: [1, 2],
      covariance: [
        [0.04, 0.01],
        [0.01, 0.09],
      ],
    },
  });
  assert.throws(() => factorRisk.positionComponentVar(decomposition, 'missing'), kind('not_found'));
  assert.throws(
    () => factorRisk.buildStressAttribution(['A', 'B'], [[1, 2, 3]], 0.9),
    kind('validation')
  );
  // An omitted confidence is the Rust historical 95% preset.
  const pnls = [Array.from({ length: 40 }, (_, i) => Math.sin(i))];
  assert.deepEqual(
    factorRisk.buildStressAttribution(['A'], pnls),
    factorRisk.buildStressAttribution(['A'], pnls, 0.95)
  );
});

test('liquidity models validate their inputs', () => {
  const almgren = new liquidity.AlmgrenChrissModel(1e-7, 1e-6, 1);
  assert.equal(almgren.gamma, 1e-7);
  assert.equal(almgren.eta, 1e-6);
  assert.equal(almgren.delta, 1);
  assert.throws(() => new liquidity.AlmgrenChrissModel(-1, 1e-6, 1), kind('validation'));
  assert.throws(() => almgren.estimateCost({ quantity: 1 }), kind('validation'));
  assert.throws(() => almgren.estimateCost(7), invalidType);
  assert.throws(() => new liquidity.KyleLambdaModel(-1), kind('validation'));
  assert.equal(new liquidity.KyleLambdaModel(2e-7).lambda, 2e-7);
});

test('Monte Carlo pricers take their defaults from the Rust registry', () => {
  const european = new monteCarlo.EuropeanPricer();
  assert.ok(european.numPaths > 0);
  assert.match(european.seed, /^(?:0|[1-9][0-9]{0,19})$/);
  assert.equal(typeof european.useParallel, 'boolean');
  const explicit = new monteCarlo.EuropeanPricer(500, '7', false);
  assert.equal(explicit.numPaths, 500);
  assert.equal(explicit.seed, '7');
  const grid = { type: 'times', times: [0, 1] };
  const market = {
    spot: 100,
    strike: 100,
    rate: 0.05,
    dividend_yield: 0,
    volatility: 0.2,
    time_to_expiry: 1,
    option_type: 'call',
  };
  const call = explicit.priceGbm(market, grid);
  assert.equal(typeof call.mean.currency, 'string');
  assert.equal(call.num_paths, 500);
  assert.equal(explicit.priceGbm(market, grid, 'EUR').mean.currency, 'EUR');
  assert.throws(() => new monteCarlo.EuropeanPricer(0), kind('validation'));
  assert.throws(() => new monteCarlo.EuropeanPricer('100'), invalidType);
  assert.throws(() => explicit.priceGbm(market, grid, 'ZZZZ'), kind('validation'));
  assert.throws(() => explicit.priceGbm(market), invalidType);
  assert.throws(
    () => explicit.priceGbm(market, { type: 'times', times: [0, 2] }),
    kind('validation')
  );

  const asian = new monteCarlo.PathDependentPricer(500, 7, false, true);
  assert.equal(asian.antithetic, true);
  assert.equal(asian.numPaths, 500);
  assert.equal(asian.seed, '7');
  assert.equal(typeof asian.useSobol, 'boolean');
  assert.equal(typeof asian.useBrownianBridge, 'boolean');
  assert.equal(asian.useParallel, false);
  assert.throws(
    () => new monteCarlo.PathDependentPricer(500, 7, false, false, false, true),
    kind('validation')
  );

  const lrmPricer = new monteCarlo.PathDependentPricer(20000, 7, false);
  const gbm = {
    spot: 100,
    strike: 100,
    rate: 0.04,
    dividend_yield: 0.01,
    volatility: 0.25,
    time_to_expiry: 1,
    option_type: 'call',
  };
  const settings = {
    time_grid: { type: 'uniform', expiry: 1, num_steps: 12 },
    averaging: 'arithmetic',
    fixings: Array.from({ length: 12 }, (_, i) => ({ step: i + 1, multiplier: 1 })),
    history: [],
  };
  const greeks = lrmPricer.priceWithLrmGreeks(gbm, settings);
  assert.deepEqual(Object.keys(greeks).sort(), ['delta', 'price', 'vega']);
  assert.equal(greeks.price.mean.amount, lrmPricer.priceAsian(gbm, settings).mean.amount);
  assert.equal(greeks.delta.num_paths, 20000);
  const bumpDelta =
    (lrmPricer.priceAsian({ ...gbm, spot: 100.5 }, settings).mean.amount -
      lrmPricer.priceAsian({ ...gbm, spot: 99.5 }, settings).mean.amount) /
    1.0;
  assert.ok(Math.abs(greeks.delta.mean - bumpDelta) < 5 * greeks.delta.stderr);
  assert.ok(greeks.vega.stderr > 0);
  assert.deepEqual(JSON.parse(JSON.stringify(greeks)), greeks);
  assert.equal(
    lrmPricer.priceWithLrmGreeks({ ...gbm, option_type: 'put' }, settings, 'EUR').price.mean
      .currency,
    'EUR'
  );
  const streamed = new monteCarlo.PathDependentPricer().priceWithLrmGreeks(gbm, {
    ...settings,
    time_grid: { type: 'uniform', expiry: 1, num_steps: 40 },
  });
  assert.equal(streamed.price.num_paths, 100000);
  assert.throws(
    () => lrmPricer.priceWithLrmGreeks({ ...gbm, option_type: true }, settings),
    kind('validation')
  );
  const invalid = { ...gbm, strike: -1 };
  assert.throws(() => explicit.priceGbm(invalid, grid), kind('validation'));
  for (const method of ['priceAsian', 'priceWithLrmGreeks']) {
    assert.throws(() => asian[method](invalid, settings), kind('validation'));
    assert.throws(() => asian[method](gbm, { time_grid: grid }), kind('validation'));
    assert.throws(() => asian[method](gbm, 12), invalidType);
  }
  assert.throws(
    () => new monteCarlo.EuropeanPricer(10_000_001).priceGbm(gbm, grid),
    kind('validation')
  );
  assert.throws(
    () => explicit.priceGbm(gbm, { type: 'uniform', expiry: 1, num_steps: 1_000_000_000 }),
    kind('validation')
  );
  const fixed = { ...gbm, rate: 0, dividend_yield: 0, volatility: 0, strike: 90 };
  const schedule = {
    time_grid: { type: 'times', times: [0, 0.2, 0.9, 1] },
    averaging: 'geometric',
    fixings: [
      { step: 2, multiplier: 1 },
      { step: 2, multiplier: 2 },
    ],
    history: [80],
  };
  assert.ok(Math.abs(Number(explicit.priceGbm(fixed, grid).mean.amount) - 10) < 1e-10);
  const known = Math.cbrt(100 * 200 * 80) - 90;
  assert.ok(Math.abs(Number(asian.priceAsian(fixed, schedule).mean.amount) - known) < 1e-10);
  assert.throws(() => asian.priceWithLrmGreeks(fixed, schedule), kind('validation'));
  const paired = asian.priceWithLrmGreeks(gbm, schedule);
  assert.equal(paired.price.num_paths, 500);
  assert.equal(paired.price.num_simulated_paths, 1000);
  assert.ok(
    Math.abs(
      Number(paired.price.mean.amount) - Number(asian.priceAsian(gbm, schedule).mean.amount)
    ) < 1e-12
  );

  const lsmc = new monteCarlo.LsmcPricer(500, 7, false, 10, 'polynomial', 3, false);
  assert.equal(lsmc.basis, 'polynomial');
  assert.equal(lsmc.basisDegree, 3);
  assert.equal(lsmc.numPaths, 500);
  assert.equal(lsmc.seed, '7');
  assert.equal(lsmc.antithetic, false);
  assert.equal(lsmc.useParallel, false);
  assert.throws(() => new monteCarlo.LsmcPricer(500, 7, false, 10, 'nope'), kind('validation'));
  assert.throws(
    () =>
      lsmc.priceAmerican(
        {
          spot: 100,
          strike: 100,
          rate: 0.05,
          dividend_yield: 0,
          volatility: 0.2,
          time_to_expiry: 1,
          option_type: 'put',
        },
        undefined,
        undefined,
        'nope'
      ),
    kind('validation')
  );
  const spec = {
    process: { type: 'gbm', r: 0.05, q: 0, sigma: 0.2 },
    initial_state: [100],
    time_grid: { type: 'uniform', expiry: 1, num_steps: 4 },
    num_paths: 3,
    seed: '42',
  };
  const paths = monteCarlo.simulatePaths(spec);
  assert.equal(paths.num_simulated_paths, 3);
  assert.equal(paths.times.length, 5);
  assert.deepEqual(paths.factor_names, ['spot']);
  assert.equal(paths.values.length, 15);
  assert.deepEqual(monteCarlo.simulatePaths(JSON.stringify(spec)), paths);
  assert.throws(() => monteCarlo.simulatePaths(42), invalidType);
  assert.throws(() => monteCarlo.simulatePaths({ ...spec, paths: 3 }), kind('validation'));
  assert.throws(
    () =>
      monteCarlo.simulatePaths({
        ...spec,
        scheme: 'milstein',
        process: { type: 'cir', kappa: 0.5, theta: 0.04, sigma: 0.1 },
        initial_state: [0.03],
      }),
    kind('validation')
  );
  assert.throws(
    () =>
      monteCarlo.finiteDiffDelta({
        spot: 100,
        strike: 100,
        rate: 0.05,
        dividend_yield: 0,
        volatility: 0.2,
        time_to_expiry: 1,
        option_type: true,
      }),
    kind('validation')
  );
  assert.equal(
    monteCarlo.relativeStderr({ ...call, mean: { ...call.mean, amount: '0' } }),
    Infinity
  );
});

test('rates handles expose their accessors and reject bad input', () => {
  const params = new hullWhite.HullWhiteParams(0.05, 0.01);
  assert.equal(params.kappa, 0.05);
  assert.deepEqual(Array.from(params.getValues()), [0.01]);
  assert.equal(params.getTimes().length, 1);
  assert.equal(params.getSigma(10), 0.01);
  assert.throws(() => params.getSigma(-1), kind('validation'));
  assert.throws(() => params.stateCovariance(1, -1), kind('validation'));
  assert.throws(() => new hullWhite.HullWhiteParams(-1, 0.01), kind('validation'));
  assert.throws(
    () => hullWhite.HullWhiteParams.piecewise(0.05, [0], [0.01, 0.02]),
    kind('validation')
  );
  // Both curve roles are explicit; the same handle gives single-curve pricing.
  const curve = new core.DiscountCurve({
    id: 'USD-OIS',
    baseDate: '2025-01-15',
    knots: [0, 1, 1, 0.97, 2, 0.94],
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const periods = [
    [0.25, 0.25, 0.5, 0.5, 0.25],
    [0.5, 0.5, 0.75, 0.75, 0.25],
  ];
  const cap = hullWhite.hw1fCapFloorPrice(params, periods, 0.03, true, curve, curve);
  const floor = hullWhite.hw1fCapFloorPrice(params, periods, 0.03, false, curve, curve);
  const parity = periods.reduce(
    (sum, [, start, end, pay, accrual]) =>
      sum + curve.df(pay) * (curve.df(start) / curve.df(end) - 1 - accrual * 0.03),
    0
  );
  assert.ok(Math.abs(cap - floor - parity) < 1e-12);
  const projection = new core.DiscountCurve({
    id: 'USD-FWD',
    baseDate: '2025-01-15',
    knots: [0, 1, 1, 0.95, 2, 0.9],
    interp: 'monotone_convex',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  const projectedCap = hullWhite.hw1fCapFloorPrice(params, periods, 0.03, true, curve, projection);
  const projectedFloor = hullWhite.hw1fCapFloorPrice(
    params,
    periods,
    0.03,
    false,
    curve,
    projection
  );
  const projectedParity = periods.reduce(
    (sum, [, start, end, pay, accrual]) =>
      sum + curve.df(pay) * (projection.df(start) / projection.df(end) - 1 - accrual * 0.03),
    0
  );
  assert.ok(Math.abs(projectedCap - projectedFloor - projectedParity) < 1e-12);
  assert.ok(projectedCap > cap);
  assert.throws(() => hullWhite.hw1fCapFloorPrice(params, periods, 0.03, true, curve));
  assert.throws(() => hullWhite.hw1fCapFloorPrice(params, periods, 0.03, true, curve, null));
  assert.throws(
    () => hullWhite.hw1fCapFloorPrice(params, [[0.25, 0.5]], 0.03, true, curve, curve),
    kind('validation')
  );
  assert.throws(() => hullWhite.hw1fZcbOptionPrice(0.95, 0.8, 0.84, 0.02, 1), invalidType);

  const panel = new dtsm.YieldPanel(
    [1, 5],
    [
      [0.03, 0.04],
      [0.031, 0.041],
    ],
    ['2025-01-31', '2025-02-28']
  );
  assert.deepEqual(panel.dates, ['2025-01-31', '2025-02-28']);
  assert.deepEqual(Array.from(panel.tenors), [1, 5]);
  assert.deepEqual(panel.yields, [
    [0.03, 0.04],
    [0.031, 0.041],
  ]);
  const undated = [
    [0.03, 0.04],
    [0.031, 0.041],
  ];
  assert.equal(new dtsm.YieldPanel([1, 5], undated).dates, undefined);
  assert.throws(() => new dtsm.YieldPanel([1, 5], [[0.03, 0.04]]), kind('validation'));
  assert.throws(() => new dtsm.YieldPanel([1, 5], [[0.03], [0.04]]), kind('validation'));
  assert.throws(() => new dtsm.YieldPanel([1, 5], undated, ['soon', 'later']), kind('validation'));
  const unfitted = new dtsm.DieboldLi();
  assert.equal(unfitted.factors, undefined);
  assert.equal(unfitted.phi, undefined);
  assert.equal(unfitted.intercept, undefined);
  assert.equal(unfitted.longRunMean, undefined);
  assert.equal(unfitted.qCov, undefined);
  assert.equal(unfitted.tenors.length, 0);
  assert.throws(() => unfitted.forecast(1), kind('validation'));
  assert.throws(() => unfitted.fitVar(), kind('validation'));
  assert.throws(() => new dtsm.DieboldLi(-1), kind('validation'));
  assert.throws(() => dtsm.YieldPca.fitYieldChanges([[0.001, 0.002]]), kind('validation'));
});

test('volatility helpers take a VolSurface in its canonical wire form', () => {
  const cube = new core.VolCube(
    'CUBE',
    [1, 2],
    [5],
    [
      { alpha: 0.02, beta: 0.5, rho: -0.2, nu: 0.4 },
      { alpha: 0.03, beta: 0.5, rho: -0.1, nu: 0.3 },
    ],
    [0.03, 0.035]
  );
  // Materialized surfaces are `core.VolSurface` handles, the type the
  // surface evaluators take.
  const surface = volatility.materializeCubeTenorSlice(
    cube,
    5,
    [0.02, 0.03, 0.04],
    'lognormal',
    'vol'
  );
  assert.ok(surface instanceof core.VolSurface);
  assert.deepEqual(Array.from(surface.expiries), [1, 2]);
  assert.deepEqual(Array.from(surface.secondaryValues), [0.02, 0.03, 0.04]);
  assert.equal(surface.vols.length, 6);
  assert.equal(
    volatility.getSurfaceVol(surface, 1, 0.03),
    volatility.getSurfaceVol(core.VolSurface.fromJson(surface.toJson()), 1, 0.03)
  );
  assert.equal(volatility.getSurfaceVol(surface, 1, 0.03), surface.vols[1]);
  assert.throws(() => volatility.getSurfaceVol(surface, 9, 0.03), kind('validation'));
  assert.equal(
    volatility.getSurfaceVolClamped(surface, 9, 0.03),
    volatility.getSurfaceVol(surface, 2, 0.03)
  );
  assert.throws(() => volatility.getSurfaceVol({ id: 'x' }, 1, 0.03));
  assert.throws(
    () => volatility.materializeCubeTenorSlice(cube, 5, [0.04, 0.03], 'lognormal', 'vol'),
    kind('validation')
  );

  assert.throws(
    () => volatility.sviTotalVariance({ a: 0.04, b: -1, rho: 0, m: 0, sigma: 0.2 }, 0),
    kind('validation')
  );
  assert.equal(
    models.bsGreeksIsValid({
      ...models.bsGreeks({
        spot: 100,
        strike: 100,
        rate: 0.05,
        dividend_yield: 0,
        volatility: 0.2,
        time_to_expiry: 1,
        option_type: 'call',
      }),
      gamma: -1,
    }),
    false
  );
});

test('checkSurface runs the Rust arbitrage suite on a VolSurface handle', () => {
  const surface = (vols, options) =>
    new core.VolSurface('SPX-VOL', [1, 2], [90, 100, 110], vols, {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
      ...options,
    });
  const flat = surface([0.2, 0.2, 0.2, 0.2, 0.2, 0.2]);
  // Omitted config fields take the Rust `ArbitrageCheckConfig` defaults.
  const report = volatility.checkSurface(flat, { forward_prices: [100, 100] });
  assert.equal(report.status, 'passed');
  assert.equal(report.vol_surface_id, 'SPX-VOL');
  assert.deepEqual(report.violations, []);
  assert.deepEqual(volatility.checkSurface(flat, '{"forward_prices":[100,100]}'), report);
  assert.deepEqual(
    volatility.checkSurface(flat, { forward_prices: [100, 100], tolerance: 1e-10 }),
    report
  );
  assert.throws(() => volatility.checkSurface(flat, { forward_prices: [100] }), kind('validation'));
  assert.throws(
    () => volatility.checkSurface(flat, { forward_prices: [100, 100], tolerance: -1 }),
    kind('validation')
  );

  const spiked = surface([0.2, 0.6, 0.2, 0.2, 0.6, 0.2]);
  const butterfly = volatility.checkSurface(spiked, {
    forward_prices: [100, 100],
    check_calendar_spread: false,
    check_local_vol_density: false,
  });
  assert.equal(butterfly.status, 'failed');
  assert.deepEqual(Object.keys(butterfly.counts_by_type), ['butterfly']);

  const sparse = (highStrikeVol) => {
    const quotes = new core.VolSurface('SPREAD', [1], [100, 110], [0.1, highStrikeVol], {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
    });
    return volatility.checkSurface(quotes, {
      forward_prices: [100],
      check_call_price_spreads: true,
    });
  };
  assert.equal(sparse(0.1).status, 'incomplete');
  const failed = sparse(0.5);
  assert.equal(failed.status, 'failed');
  assert.equal(failed.counts_by_type.vertical_spread, 1);
  assert.ok(failed.coverage.some((c) => c.status === 'incomplete'));

  assert.throws(() => volatility.checkSurface(flat, {}), kind('validation'));
  assert.throws(
    () => volatility.checkSurface(flat, { forward_prices: [100, 100], forwards: [100] }),
    kind('validation')
  );
  const normal = surface([0.01, 0.01, 0.01, 0.01, 0.01, 0.01], { quoteType: 'normal' });
  assert.throws(
    () => volatility.checkSurface(normal, { forward_prices: [100, 100] }),
    kind('validation')
  );
});

test('LGD replay and uncorrelated factors use checked Rust construction', () => {
  assert.throws(() =>
    credit.lgd.WorkoutCosts.fromJson({ direct_cost_rate: -1, indirect_cost_rate: 0 })
  );
  const model = credit.lgd.WorkoutLgd.builder().build();
  const wire = JSON.parse(model.toJson());
  wire.costs.direct_cost_rate = -1;
  assert.throws(() => credit.lgd.WorkoutLgd.fromJson(wire));
  for (const vols of [[0.2], [0.2, -0.1], [0.2, NaN]]) {
    assert.throws(() => correlation.LatentMultiFactor.uncorrelated(2, vols));
  }
});

test('local volatility is a plain object with free-function twins', () => {
  const smile = [0.24, 0.22, 0.2, 0.19, 0.185];
  const impliedWire = (rows) => ({
    id: 'IMPLIED',
    expiries: [0.25, 0.5, 1.0, 2.0],
    secondary_values: [80, 90, 100, 110, 120],
    vols_row_major: rows.flat(),
    secondary_axis: 'strike',
    interpolation_mode: 'vol',
    quote_type: 'black_lognormal',
  });
  const implied = (rows) => core.VolSurface.fromJson(impliedWire(rows));
  const forwards = [100.5, 101.0, 102.0, 104.0];

  // A flat implied volatility is its own local volatility, under any forwards.
  const flat = volatility.localVolFromImpliedVol(
    implied(Array(4).fill(Array(5).fill(0.2))),
    forwards
  );
  assert.deepEqual(Object.keys(flat).sort(), ['expiries', 'kind', 'local_vols', 'strikes']);
  assert.deepEqual(flat.expiries, [0.25, 0.5, 1.0, 2.0]);
  assert.equal(flat.local_vols.length, 20);
  assert.ok(flat.local_vols.every((vol) => Math.abs(vol - 0.2) < 1e-12));
  assert.ok(Math.abs(volatility.localVolValue(flat, 0.7, 93) - 0.2) < 1e-12);

  const skew = implied(Array(4).fill(smile));
  const term = implied([0.2, 0.2, 0.2, 0.15].map((vol) => Array(5).fill(vol)));
  const constantForwards = [100, 100, 100, 100];
  const calibrated = volatility.calibrateLocalVol(
    term,
    100,
    constantForwards,
    [1, 0.99, 0.98, 0.95],
    1e-10
  );
  assert.equal(calibrated.kind, 'calibrated');
  assert.ok(Math.abs(volatility.localVolValue(calibrated, 0, 100) - 0.2) < 1e-12);
  assert.ok(Math.abs(volatility.localVolValue(calibrated, 1, 100) - Math.sqrt(0.005)) < 1e-12);
  const skewCalibration = volatility.calibrateLocalVol(
    skew,
    100,
    constantForwards,
    [1, 1, 1, 1],
    0.03
  );
  const terminal = (surface, times) => {
    const paths = monteCarlo.simulatePaths({
      process: { type: 'local_vol', r: 0, q: 0, surface },
      initial_state: [100],
      time_grid: { type: 'times', times },
      num_paths: 4,
      seed: '813',
      antithetic: true,
    });
    assert.deepEqual(paths.times, times);
    return paths.values.filter((_, i) => (i + 1) % times.length === 0);
  };
  assert.deepEqual(
    terminal(skewCalibration, [0, 2]),
    terminal(skewCalibration, [0, 0.25, 0.5, 1, 2])
  );
  assert.throws(() => terminal(flat, [0, 2]), kind('validation'));
  const local = volatility.localVolFromImpliedVol(skew, forwards);
  const value = (surface, strike) => volatility.localVolValue(surface, 1.0, strike);
  assert.ok(value(local, 90) - value(local, 110) > 0.22 - 0.19);
  assert.equal(value(local, 100), local.local_vols[2 * 5 + 2]);
  assert.deepEqual(
    volatility.localVolFromImpliedVol(core.VolSurface.fromJson(skew.toJson()), forwards),
    local
  );
  assert.equal(volatility.localVolValue(JSON.stringify(local), 1.0, 100), value(local, 100));
  const smoothed = volatility.localVolFromImpliedVolSmoothed(skew, forwards, 10.0);
  assert.ok(value(smoothed, 80) - value(smoothed, 120) < value(local, 80) - value(local, 120));
  assert.deepEqual(volatility.localVolFromImpliedVolSmoothed(skew, forwards, 0), local);

  // Bilinear inside the grid, flat outside it.
  const grid = {
    kind: 'explicit',
    expiries: [1, 2],
    strikes: [100, 200],
    local_vols: [0.1, 0.2, 0.3, 0.4],
  };
  assert.ok(Math.abs(volatility.localVolValue(grid, 1.5, 150) - 0.25) < 1e-15);
  assert.equal(volatility.localVolValue(grid, 9, 50), 0.3);

  const message = (pattern) => (e) => kind('validation')(e) && pattern.test(e.message);
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, [100]),
    message(/one forward per expiry/)
  );
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, [100, 100, -1, 100]),
    message(/finite and positive/)
  );
  assert.throws(
    () => volatility.localVolFromImpliedVolSmoothed(skew, forwards, -1),
    message(/sigma_strikes/)
  );
  const calendar = core.VolSurface.fromJson({
    ...impliedWire([Array(5).fill(0.25), Array(5).fill(0.25), Array(5).fill(0.15)]),
    expiries: [0.5, 1.0, 2.0],
  });
  assert.throws(
    () => volatility.localVolFromImpliedVol(calendar, [100, 100, 100]),
    message(/calendar arbitrage/)
  );
  const normalWire = { ...impliedWire(Array(4).fill(smile)), quote_type: 'normal' };
  assert.throws(
    () => volatility.localVolFromImpliedVol(core.VolSurface.fromJson(normalWire), forwards),
    kind('validation')
  );
  // The surface argument is a `core.VolSurface` handle; wire objects are
  // loaded with `core.VolSurface.fromJson` first.
  assert.throws(() =>
    volatility.localVolFromImpliedVol(impliedWire(Array(4).fill(smile)), forwards)
  );
  assert.throws(() => volatility.localVolFromImpliedVol(42, forwards));
  assert.throws(() => volatility.localVolFromImpliedVol(skew, 'forwards'), invalidType);
  assert.throws(() => volatility.localVolFromImpliedVolSmoothed(skew, forwards, '5'), invalidType);
  assert.throws(() => volatility.localVolValue(grid, '1', 100), invalidType);
  assert.throws(
    () => volatility.localVolValue({ ...grid, local_vols: [0.1] }, 1, 100),
    kind('validation')
  );
  assert.throws(() => volatility.localVolValue({ ...grid, extra: 1 }, 1, 100), kind('validation'));

  // The same object drives the `local_vol` path process.
  const paths = monteCarlo.simulatePaths({
    process: { type: 'local_vol', r: 0.03, q: 0.01, surface: grid },
    initial_state: [100],
    time_grid: { type: 'uniform', expiry: 1.0, num_steps: 4 },
    num_paths: 3,
    seed: '5',
  });
  assert.deepEqual(paths.factor_names, ['spot']);
  assert.ok(paths.values.every((spot) => spot > 0));
  assert.throws(
    () =>
      monteCarlo.simulatePaths({
        process: { type: 'local_vol', r: 0.03, q: 0.01, surface: grid },
        scheme: 'milstein',
        initial_state: [100],
        time_grid: { type: 'uniform', expiry: 1.0, num_steps: 4 },
        num_paths: 3,
        seed: '5',
      }),
    message(/scheme 'milstein' is not available for process 'local_vol'/)
  );
});

test('credit registry methods require exact IDs and an explicit recovery calibration', () => {
  assert.equal(credit.RatingFactorTable.fromRegistryId('moodys_standard').getFactor('B'), 2720);
  for (const rejected of [
    'moodys',
    'sp',
    's_p',
    'SP_RECOVERY_HISTORICAL',
    'sp_recovery_historical ',
  ]) {
    assert.throws(
      () => credit.lgd.seniorityRecoveryStats('senior_secured', rejected),
      kind('not_found')
    );
  }
  assert.throws(() => credit.lgd.seniorityRecoveryStats('senior_secured'), invalidType);
  assert.throws(
    () => credit.RatingFactorTable.fromRegistryId('moodys_idealized_default_rates_2024_09'),
    kind('not_found')
  );
});

test('BS batch pricing aligns spot and strike coordinates and broadcasts a scalar', () => {
  const market = {
    spot: 100,
    strike: 90,
    rate: 0.025,
    volatility: 0.21,
    time_to_expiry: 1.3,
    dividend_yield: 0.015,
    option_type: 'put',
  };
  const spots = new Float64Array([71, 118, 135]);
  const strikes = [80, 98, 121];
  assert.deepEqual(
    Array.from(models.bsPriceMany(market, spots, strikes)),
    strikes.map((strike, i) => models.bsPrice({ ...market, spot: spots[i], strike }))
  );
  assert.deepEqual(
    models.bsGreeksMany(market, spots, 115, 360),
    Array.from(spots, (spot) => models.bsGreeks({ ...market, spot, strike: 115 }, 360))
  );
  assert.throws(() => models.bsPriceMany(market, spots, strikes.slice(0, 2)), /equal lengths/);
  assert.throws(() => models.bsGreeksMany(market, spots, strikes.slice(0, 2)), /equal lengths/);
  for (const zero of ['time_to_expiry', 'volatility']) {
    const boundary = { ...market, [zero]: 0 };
    assert.deepEqual(models.bsGreeksMany(boundary, null, strikes), [null, null, null]);
    assert.deepEqual(
      Array.from(models.bsPriceMany(boundary, null, strikes)),
      strikes.map((strike) => models.bsPrice({ ...boundary, strike }))
    );
  }
});

test('changing-forward calibrated skew reprices every discounted market call', () => {
  const spot = 100,
    rate = 0.04,
    dividend = 0.01;
  const tenors = [0.5, 1],
    strikes = [90, 100, 110];
  const quotes = [
    [0.22, 0.2, 0.19],
    [0.23, 0.21, 0.2],
  ];
  const forwards = tenors.map((t) => spot * Math.exp((rate - dividend) * t));
  const discounts = tenors.map((t) => Math.exp(-rate * t));
  const market = new core.VolSurface('CARRY', tenors, strikes, quotes.flat(), {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  });
  const budget = 0.02;
  const local = volatility.calibrateLocalVol(market, spot, forwards, discounts, budget);
  market.free();
  const paths = monteCarlo.simulatePaths({
    process: { type: 'local_vol', r: rate, q: dividend, surface: local },
    initial_state: [spot],
    time_grid: { type: 'uniform', expiry: 1, num_steps: 40 },
    num_paths: 20000,
    seed: '2709',
    antithetic: true,
  });
  const stride = paths.times.length;
  tenors.forEach((t, i) => {
    const step = paths.times.indexOf(t);
    strikes.forEach((strike, j) => {
      const pv = models.bsPrice({
        spot,
        strike,
        rate,
        dividend_yield: dividend,
        volatility: quotes[i][j],
        time_to_expiry: t,
        option_type: 'call',
      });
      let mean = 0,
        squaredDeviation = 0;
      for (let k = 0; k < paths.num_paths; k++) {
        const index = 2 * k * stride + step;
        const payoff =
          discounts[i] *
          0.5 *
          (Math.max(paths.values[index] - strike, 0) +
            Math.max(paths.values[index + stride] - strike, 0));
        const delta = payoff - mean;
        mean += delta / (k + 1);
        squaredDeviation += delta * (payoff - mean);
      }
      const stderr = Math.sqrt(squaredDeviation / ((paths.num_paths - 1) * paths.num_paths));
      assert.ok(
        Math.abs(mean - pv) <= budget + 5 * stderr,
        JSON.stringify({ t, strike, mean, pv, stderr })
      );
    });
  });
});
