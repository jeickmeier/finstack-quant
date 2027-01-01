/**
 * Behaviour of the `models` handles and functions bound in parity slice P5
 * that a numeric comparison does not show: JSON round trips, error kinds, strict
 * input conversion, builder ownership and optional-argument defaults.
 *
 * The numeric results are pinned across hosts by `models_parity.test.mjs`.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { attribution, core, models, portfolio } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('Student-t rejects degrees of freedom outside its qualified range', () => {
  for (const df of [2, 100_000_001, Number.NaN]) {
    assert.throws(() => models.correlation.CopulaSpec.studentT(df), /degrees of freedom/i);
  }
});

const repoFile = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8');
const factorFixture = repoFile('finstack-quant/models/tests/data/rating_factors.json');
const mcReferences = JSON.parse(
  repoFile('finstack-quant-py/tests/data/monte_carlo_references.json')
);
const { correlation, credit, liquidity, monteCarlo, volatility } = models;
const factorCredit = models.factor.credit;
const factorRisk = models.factor.risk;
const { dtsm, hullWhite } = models.rates;

const kind = (expected) => (e) => e instanceof Error && e.kind === expected;
const invalidType = (e) => e instanceof TypeError && e.kind === 'invalid_type';
const scale = () => credit.migration.RatingScale.custom(['A', 'B', 'D'], 'D');
const generator = () =>
  new credit.migration.GeneratorMatrix(scale(), [-0.1, 0.08, 0.02, 0.1, -0.2, 0.1, 0, 0, 0]);

test('every serde handle round-trips its canonical JSON', () => {
  const handles = [
    [
      credit.MertonModel,
      new credit.MertonModel(100, 0.25, 80, 0.05, 0, 'terminal', 'geometric_brownian'),
    ],
    [credit.MertonBarrierType, credit.MertonBarrierType.firstPassage(0.02)],
    [credit.AssetDynamics, credit.AssetDynamics.jumpDiffusion(0.5, -0.05, 0.1, 1e-16, 1_000_000)],
    [credit.DynamicRecoverySpec, credit.DynamicRecoverySpec.linearDecline(0.4, 100, 0.1, 0.05)],
    [credit.EndogenousHazardSpec, credit.EndogenousHazardSpec.exponential(0.1, 1.5, 2)],
    [credit.ToggleExerciseModel, credit.ToggleExerciseModel.stochastic('leverage', -2, 4)],
    [credit.RatingFactorTable, credit.RatingFactorTable.fromJson(factorFixture)],
    [credit.lgd.BetaRecovery, new credit.lgd.BetaRecovery(0.4, 0.2)],
    [credit.lgd.WorkoutCosts, new credit.lgd.WorkoutCosts(0.05, 0.03)],
    [credit.lgd.DownturnLgd, credit.lgd.DownturnLgd.stressed(0.15, 0.3, 0.999)],
    [credit.lgd.EadCalculator, new credit.lgd.EadCalculator(600, 400, 0.75)],
    [
      credit.pd.MasterScale,
      credit.pd.MasterScale.fromJson(repoFile('finstack-quant/models/tests/data/pd_scale.json')),
    ],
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
  const batch = simulator.simulate(0, 20, '7', 0, 10000);
  assert.equal(batch.length, 20);
  assert.equal(batch.paths.length, 20);
  const copy = credit.migration.RatingPaths.fromJson(batch.toJson());
  // NumPy PCG64 seed 7, stream 0, 52-bit open midpoint holding times. Four
  // of twenty paths default, including the first after 2.303054923313 years.
  assert.equal(copy.defaultFrequency, 0.2);
  assert.equal(batch.defaultFrequency, 0.2);
  const path = credit.migration.RatingPath.fromJson(batch.paths[0].toJson());
  assert.equal(path.stateAt(0), 0);
  assert.equal(path.labelAt(0), 'A');
  assert.equal(path.horizon, 5);
  assert.equal(path.scale.nStates, 3);
  assert.equal(path.nTransitions(), 1);
  assert.deepEqual(path.transitions()[0], [0, 0]);
  assert.equal(path.transitions()[1][1], 2);
  assert.equal(path.defaulted(), true);
  assert.ok(Math.abs(path.defaultTime() - 2.3030549233130095) < 1e-12);
  assert.throws(() => path.stateAt(-1), kind('validation'));
  assert.throws(() => path.labelAt(5.01), kind('validation'));
  assert.equal(simulator.horizon, 5);
  assert.equal(simulator.generator.nStates, 3);
  // Equal seeds give equal paths; the seed may be a number or a decimal string.
  assert.equal(simulator.simulate(0, 20, 7, 0, 10000).toJson(), batch.toJson());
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
  assert.throws(() => credit.migration.RatingScale.custom(['A'], null), kind('validation'));
  assert.throws(() => credit.migration.RatingScale.custom('A,B'), invalidType);
  const zero = new credit.migration.MigrationSimulator(generator(), 0);
  assert.deepEqual(zero.simulate(0, 1, 7, 1, 1).paths[0].transitions(), [[0, 0]]);
  assert.throws(() => new credit.migration.MigrationSimulator(generator(), -1), kind('validation'));
  assert.throws(
    () =>
      new credit.migration.MigrationSimulator(generator(), 5).simulatedTransitionMatrix(
        0,
        7,
        0,
        10000
      ),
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
  const fitted = credit.migration.GeneratorMatrix.fromTransitionMatrix(
    matrix,
    'diagonal_adjustment',
    1e-6,
    1e-6
  );
  assert.ok(fitted.residual < 1e-6);
  assert.ok(fitted.removedMass >= 0);
  assert.equal(fitted.scale.nStates, 3);
});

test('the workout builder is consumed by each call and validates collateral', () => {
  const builder = credit.lgd.WorkoutLgd.builder();
  const next = builder.workoutYears(2);
  assert.throws(() => builder.discountRate(0.05), /null pointer|moved|freed|destroyed/i);
  const workout = next
    .costs(new credit.lgd.WorkoutCosts(0.05, 0.03))
    .discountRate(0.05)
    .collateral({ id: 2, collateral_type: 'cash', book_value: 10, haircut: 0 })
    .build();
  assert.equal(workout.workoutYears, 2);
  assert.equal(workout.discountRate, 0.05);
  assert.deepEqual(workout.collateral, [
    { id: 2, collateral_type: 'cash', book_value: 10, haircut: 0 },
  ]);
  assert.ok(workout.costs.totalRate >= 0);
  assert.throws(
    () =>
      credit.lgd.WorkoutLgd.builder().collateral({
        id: 1,
        collateral_type: 'cash',
        book_value: 10,
        haircut: 1.5,
      }),
    kind('validation')
  );
  assert.throws(
    () =>
      credit.lgd.WorkoutLgd.builder().collateral({
        id: 1,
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
  assert.deepEqual(Array.from(concentrated.sampleSeeded(4, 173, 0)), [0.5, 0.5, 0.5, 0.5]);
  // Same cancelling Gamma augmentations as the core and Python fixtures.
  const unresolved = new credit.lgd.BetaRecovery(0.5425347572686392, 0.49818750930106787);
  assert.throws(() => unresolved.sampleSeeded(4, 42, 0), kind('computation'));
  // Beta(2,3) inverse of the integrated polynomial density, computed offline.
  assert.equal(beta.quantile(0), 0);
  assert.equal(beta.quantile(1), 1);
  assert.ok(Math.abs(beta.quantile(0.1) - 0.14255931671003072) <= 1e-12);
  assert.throws(() => beta.quantile(2), kind('validation'));
  const arcsine = new credit.lgd.BetaRecovery(0.5, 0.3535533905932738);
  assert.throws(() => arcsine.quantile(0.999999), kind('computation'));
  assert.throws(() => beta.sampleSeeded(1.5, 7, 0), invalidType);
  assert.throws(
    () => credit.lgd.seniorityRecoveryStats('nope', 'illustrative_recovery_a_v1'),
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

  const downturn = credit.lgd.DownturnLgd.addOnAndFloor(0.08, 0.1);
  assert.equal(downturn.method, 'add_on_and_floor');
  assert.deepEqual(downturn.params, { add_on_and_floor: { add_on: 0.08, floor: 0.1 } });
  assert.equal(credit.lgd.DownturnLgd.stressed(0.15, 0.3, 0.999).method, 'stressed_approximation');
  assert.throws(() => credit.lgd.DownturnLgd.stressed(0.2, 0.4, 0.49), kind('validation'));
  assert.throws(
    () =>
      credit.lgd.DownturnLgd.fromJson({ method: { add_on_and_floor: { add_on: -1, floor: 0.1 } } }),
    kind('validation')
  );

  const max = new credit.lgd.EadCalculator(Number.MAX_VALUE, Number.MAX_VALUE, 1);
  assert.equal(max.utilization, 0.5);
  assert.throws(() => max.totalCommitment, kind('validation'));
  assert.throws(() => max.ead, kind('validation'));
  const empty = new credit.lgd.EadCalculator(0, 0, 0);
  assert.equal(empty.utilization, undefined);
  assert.equal(empty.ead, 0);
  assert.throws(() => empty.leqFromObservedEad(-1), kind('validation'));
  max.free();
  empty.free();
  assert.equal(new credit.lgd.EadCalculator(600, 0, 0.75).leqFromObservedEad(600), undefined);
  assert.throws(() => new credit.lgd.EadCalculator(600, 400, 1.5), kind('validation'));
  assert.throws(() => new credit.lgd.EadCalculator(-1, 0, 0.5), kind('validation'));

  const scaleHandle = credit.pd.MasterScale.fromJson(
    repoFile('finstack-quant/models/tests/data/pd_scale_b.json')
  );
  assert.equal(scaleHandle.grades.length, scaleHandle.nGrades);
  assert.equal(typeof scaleHandle.grades[0].label, 'string');
  assert.throws(() => scaleHandle.mapPd(5, 'corporate_1y_default_ttc'), kind('validation'));
  assert.throws(
    () => scaleHandle.mapPds([0.01, -1], 'corporate_1y_default_ttc'),
    kind('validation')
  );
  assert.throws(
    () =>
      new credit.pd.MasterScale(
        JSON.parse(scaleHandle.toJson()).snapshot,
        'corporate_1y_default_ttc',
        []
      ),
    kind('validation')
  );
  assert.throws(() => scaleHandle.mapPd(0.01, 'mismatched_basis'), kind('validation'));
  // Altman scores carry no implied PD, so they cannot be mapped to a grade.
  const altman = {
    working_capital_to_total_assets: 0.1,
    retained_earnings_to_total_assets: 0.2,
    ebit_to_total_assets: 0.15,
    market_equity_to_total_liabilities: 1.5,
    sales_to_total_assets: 1.1,
  };
  const screened = credit.scoring.creditScore({ model: 'altman_z_score', input: altman });
  assert.equal(screened.model_probability, null);
  assert.equal(screened.zone, 'grey');
  assert.equal(Object.hasOwn(screened, 'grade'), false);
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
    () => credit.scoring.creditScore({ model: 'beaver', input: altman }),
    kind('validation')
  );
  assert.throws(() => credit.entityRecovery.entityRecovery({ entities: [] }), kind('validation'));
  assert.throws(() => credit.entityRecovery.entityRecovery(1), invalidType);
  assert.throws(() => credit.lmeRecovery.lmeRecovery({ entities: [] }, []), kind('validation'));
  assert.throws(() => credit.lmeRecovery.lmeRecovery({ entities: [] }, 1), invalidType);
});

// Twin of the Python property `CollateralPiece.liquidation_value`, computed by
// the same Rust method.
test('collateral-piece derived values are computed in Rust', () => {
  const piece = { id: 1, collateral_type: 'real_estate', book_value: 800_000, haircut: 0.25 };
  assert.deepEqual(credit.lgd.collateralPiece(piece), piece);
  assert.deepEqual(credit.lgd.collateralPiece(JSON.stringify(piece)), piece);
  assert.throws(() => credit.lgd.collateralPiece({ ...piece, haircut: 1.1 }), kind('validation'));
  assert.throws(() => credit.lgd.collateralPiece({ ...piece, book_value: -1 }), kind('validation'));
  assert.equal(credit.lgd.collateralPieceLiquidationValue(piece), 600_000);
  assert.throws(
    () => credit.lgd.collateralPieceLiquidationValue({ ...piece, haircut: 1.5 }),
    kind('validation')
  );
  assert.throws(() => credit.lgd.collateralPieceLiquidationValue(null), invalidType);
});

test('correlation handles expose their accessors and reject bad input', () => {
  const pair = new correlation.CorrelatedBernoulli(0.1, 0.2, 0.3);
  assert.equal(pair.getP1(), 0.1);
  assert.equal(pair.getP2(), 0.2);
  assert.equal(pair.getCorrelation(), 0.3);
  assert.equal(correlation.correlationBounds(0, 0.75), null);
  const deterministic = new correlation.CorrelatedBernoulli(0, 0.75, null);
  assert.equal(deterministic.getCorrelation(), null);
  assert.equal(deterministic.getP2GivenX1(), null);
  assert.equal(deterministic.getP1GivenX2(), 0);
  assert.deepEqual([...deterministic.getJoint()], [0, 0, 0.75, 0.25]);
  assert.deepEqual([...deterministic.sample(0)], [0, 1]);
  assert.deepEqual([...deterministic.sample(0.75)], [0, 0]);
  assert.equal('jointProbabilities' in deterministic, false);
  assert.equal('sampleFromUniform' in deterministic, false);
  deterministic.free();
  assert.throws(() => new correlation.CorrelatedBernoulli(0, 0.75), invalidType);
  assert.throws(() => new correlation.CorrelatedBernoulli(0, 0.75, 0), kind('validation'));
  assert.throws(() => new correlation.CorrelatedBernoulli(0.25, 0.75, null), kind('validation'));
  assert.throws(
    () => new correlation.CorrelatedBernoulli(0.25, 0.75, 0.33333333333333337),
    /infeasible/
  );
  assert.throws(() => pair.sample(1), kind('validation'));
  const tiny = new correlation.CorrelatedBernoulli(Number.MIN_VALUE, 0.5, 0);
  assert.equal(tiny.getP11(), 0);
  assert.equal(tiny.getP2GivenX1(), 0.5);
  assert.deepEqual([...tiny.sample(0)], [1, 1]);
  tiny.free();
  for (const [p, independentJoint] of [
    [2.9103830456733704e-11, 8.470329472543003e-22],
    [9.094947017729282e-13, 8.271806125530277e-25],
  ]) {
    const rare = new models.correlation.CorrelatedBernoulli(p, p, 1);
    assert.equal(rare.getP11(), p);
    assert.equal(rare.getP2GivenX1(), 1);
    assert.equal(new models.correlation.CorrelatedBernoulli(p, p, 0).getP11(), independentJoint);
    assert.throws(() => new models.correlation.CorrelatedBernoulli(p, p, -1), /infeasible/);
  }
  assert.ok(Math.abs(pair.getP11() - 0.056) < 1e-15);
  assert.ok(Math.abs(pair.getP10() - 0.044) < 1e-15);
  assert.ok(Math.abs(pair.getP01() - 0.144) < 1e-15);
  assert.ok(Math.abs(pair.getP00() - 0.756) < 1e-15);
  assert.ok(pair.sample(0.5) instanceof Uint8Array);
  assert.throws(() => pair.sample(2), kind('validation'));
  assert.throws(() => new correlation.CorrelatedBernoulli(2, 0.2, 0.3), kind('validation'));

  const spec = correlation.LatentFactorSpec.singleFactor(0.25);
  assert.equal(spec.numFactors, 1);
  assert.deepEqual(spec.build().factorNames.length, 1);
  const two = new correlation.LatentTwoFactor(0.2, 0.25, -0.3);
  assert.equal(two.numFactors, 2);
  assert.equal(two.prepayVol, 0.2);
  assert.equal(two.creditVol, 0.25);
  const paired = correlation.LatentFactorSpec.twoFactor(3, 5, -1).build();
  assert.deepEqual(paired.factorNames, ['Prepayment', 'Credit']);
  assert.deepEqual(Array.from(paired.generateCorrelatedFactors([2, 4])), [-6, 10]);
  assert.equal(paired.systematicVariance([1, 2]), 1);
  const single = new correlation.LatentSingleFactor(0.25);
  assert.equal(single.volatility, 0.25);
  assert.equal(single.numFactors, 1);
  const multi = new correlation.LatentMultiFactor(['A', 'B'], 1e-10, [0.2, 0.3], [1, 0.5, 0.5, 1]);
  assert.equal(multi.numFactors, 2);
  assert.deepEqual(multi.factorNames, ['A', 'B']);
  assert.throws(
    () => new correlation.LatentMultiFactor(['A', 2], 1e-10, [0.2, 0.3], [1, 0.5, 0.5, 1]),
    invalidType
  );
  assert.throws(() => correlation.LatentMultiFactor.uncorrelated('A', 1e-10, [0.2]), invalidType);
  assert.deepEqual(Array.from(multi.volatilities), [0.2, 0.3]);
  assert.throws(() => multi.generateCorrelatedFactors([1]), kind('validation'));
  const scaled = correlation.LatentMultiFactor.uncorrelated(['A', 'B'], 1e-10, [0, 2]);
  assert.deepEqual(Array.from(scaled.generateCorrelatedFactors([1, 1])), [0, 2]);
  for (const bad of [NaN, Infinity]) {
    assert.throws(
      () => scaled.generateCorrelatedFactors(new Float64Array([1, bad])),
      kind('validation')
    );
  }
  assert.throws(
    () => multi.generateCorrelatedFactors([Number.MAX_VALUE, Number.MAX_VALUE]),
    kind('computation')
  );
  assert.throws(() => scaled.generateCorrelatedFactors([1, Number.MAX_VALUE]), kind('computation'));
  assert.throws(
    () => new correlation.LatentMultiFactor(['A', 'B'], 1e-10, [0.2], [1, 0.5, 0.5, 1]),
    kind('validation')
  );
  assert.equal(correlation.choleskyPsd([10000, 0, 0, 1e-8], 2, 0)[1][1], 0.0001);
  assert.equal(correlation.choleskyPsd([10000, 0, 0, 1e-8], 2, 1e-10)[1][1], 0);
  assert.throws(() => correlation.choleskyPsd([1, 2, 2, 1], 2, 0.0), kind('computation'));
  assert.throws(() => correlation.choleskyPsd([1, 0.5, 0.4, 1], 2, 0.0), kind('validation'));

  const exposures = [
    { id: 'A', notional: 100, default_probability: 0.02, lgd: 0.6, factor_loadings: [0.4] },
  ];
  const config = { num_paths: 100, seed: '1', confidence: 0.95, copula: { type: 'gaussian' } };
  const withLoadings = (factor_loadings) =>
    correlation.simulatePortfolioLoss([{ ...exposures[0], factor_loadings }], config);
  const replay = JSON.parse(
    repoFile('finstack-quant-wasm/tests/facade/parity/portfolio_losses.json')
  );
  const assertLosses = (losses, expected) => {
    assert.equal(losses.length, expected.length);
    for (const [index, value] of expected.entries()) {
      assert.ok(Math.abs(losses[index] - value) < 1e-12, `path ${index}`);
    }
  };
  for (const first of [0.49999999999999994, 0.5]) {
    const sample = withLoadings([first, -0.5, 0.5, 0.5]);
    assertLosses(sample.losses, replay.dominant);
    sample.free();
  }
  for (const weights of [
    [0.5000000000000001, -0.5, 0.5, 0.5],
    [Math.SQRT1_2, Math.SQRT1_2],
  ]) {
    assert.throws(() => withLoadings(weights), kind('validation'));
  }
  for (const [confidence, expectedVar, es] of [
    [0.8999999999999999, 0, 99.99999999999991],
    [0.9, 100, 100],
    [0.9000000000000001, 100, 100],
    [0.5, 0, 20],
  ]) {
    const sample = correlation.PortfolioLossResult.fromLosses(
      [100, ...Array(9).fill(0)],
      confidence
    );
    const again = correlation.PortfolioLossResult.fromJson(sample.toJson());
    assert.deepEqual([again.var, again.expectedShortfall], [expectedVar, es]);
    const full = sample.trancheLossStatistics(0, 100, 100);
    assert.deepEqual([full.var_amount, full.expected_shortfall_amount], [expectedVar, es]);
  }
  const params = { ...config, seed: '42' };
  const a = { id: 'A', default_probability: 0.5, notional: 1, factor_loadings: [0] };
  const b = { ...a, id: 'B', notional: 10 };
  const zero = { ...a, id: 'zero', notional: 0 };
  for (const names of [[a, a], [{ ...a, id: ' A' }]]) {
    assert.throws(
      () =>
        correlation.simulatePortfolioLoss(
          names.map((name) => ({ ...name, lgd: 0.6 })),
          params
        ),
      kind('validation')
    );
  }
  const stochastic = correlation.RecoverySpec.logisticNormal(0.5, 1.0, 0).toJson();
  const lossesOf = (names, spec) =>
    Array.from(correlation.simulatePortfolioLoss(names, params, spec).losses);
  const pairLosses = lossesOf([a, b], stochastic);
  assertLosses(pairLosses, replay.pair);
  assert.deepEqual(pairLosses, lossesOf([b, zero, a], stochastic));
  const extreme = correlation.RecoverySpec.logisticNormal(0.99, 50.50505050505046, 0).toJson();
  const tail = lossesOf([{ ...a, default_probability: 1, notional: 1e30 }], extreme);
  assert.ok(Math.abs(tail[2] - 886.499318795863) < 1e-9);
  const sampled = lossesOf([zero, a], stochastic);
  assertLosses(sampled, replay.sampled);
  assertLosses(
    lossesOf(
      [
        { ...zero, lgd: 0.6 },
        { ...a, lgd: 0.6 },
      ],
      null
    ),
    replay.fixed
  );
  // Independent Philox replay, seed 42, A recovery stream, path 1.
  assert.ok(Math.abs(sampled[1] - 0.459173594885269) < 1e-14);
  const result = correlation.simulatePortfolioLoss(exposures, config);
  assertLosses(result.losses, replay.base);
  assert.deepEqual(Object.keys(JSON.parse(result.toJson())).sort(), ['confidence', 'losses']);
  assert.throws(() =>
    correlation.PortfolioLossResult.fromJson('{"losses":[0],"confidence":0.75,"var":0}')
  );
  assert.throws(
    () => correlation.simulatePortfolioLoss(exposures, config, stochastic),
    kind('validation')
  );
  const signed = [{ id: 'A', notional: 100, default_probability: 0.5, factor_loadings: [0, -1] }];
  const recovery = correlation.RecoverySpec.logisticNormal(0.5, 1.0, 1).toJson();
  const losses = correlation.simulatePortfolioLoss(
    signed,
    { ...config, recovery_factor_index: 1 },
    recovery
  ).losses;
  assertLosses(losses, replay.signed);
  assert.throws(
    () => correlation.simulatePortfolioLoss(signed, config, recovery),
    kind('validation')
  );
  assert.equal(correlation.maxPortfolioLossPaths(), 1_000_000);
  // `null` and an omitted recovery are the same call.
  assert.equal(
    correlation.simulatePortfolioLoss(exposures, config, null).toJson(),
    result.toJson()
  );
  assert.throws(
    () =>
      correlation.simulatePortfolioLoss(exposures, {
        ...config,
        num_paths: 1_000_001,
      }),
    kind('validation')
  );
  assert.throws(() => correlation.simulatePortfolioLoss(exposures, 'nope'), kind('validation'));
});

const creditCases = JSON.parse(repoFile('finstack-quant/factor/tests/data/credit_host_cases.json'));

test('credit issuer and bucket labels survive as own dictionary keys', () => {
  const key = '__proto__';
  const { inputs, config } = creditCases;
  const { spreads } = inputs.history_panel;
  const cal = new factorCredit.CreditCalibrator(config);
  const model = cal.calibrate({
    ...inputs,
    history_panel: {
      ...inputs.history_panel,
      spreads: { [key]: spreads['ISSUER-A'], 'ISSUER-B': spreads['ISSUER-B'] },
    },
    issuer_tags: { tags: { [key]: { rating: key }, 'ISSUER-B': { rating: key } } },
    as_of_spreads: { [key]: 0.011, 'ISSUER-B': 0.011 },
    idiosyncratic_overrides: { [key]: 0.001 },
  });
  // At unit loadings and 100 bp generic, the equal-weight rating contribution
  // starts at 10 bp for two 110 bp issuers. The later 120/140 bp pair gives
  // 30 bp of rating spread and opposite -10/+10 bp issuer residuals.
  const first = factorCredit.decomposeLevels(
    model,
    { [key]: 0.011, 'ISSUER-B': 0.011 },
    0.01,
    '2024-04-01'
  );
  const second = factorCredit.decomposeLevels(
    model,
    { [key]: 0.012, 'ISSUER-B': 0.014 },
    0.01,
    '2024-05-01'
  );
  const changes = factorCredit.decomposePeriod(first, second);
  try {
    assert.deepEqual(model.diagnostics.bucket_sizes_per_level, [{ [key]: 2 }]);
    assert.deepEqual(first.levelValues(0), { [key]: 10 });
    assert.deepEqual(second.levelValues(0), { [key]: 30 });
    assert.deepEqual(second.adder(), { [key]: -10, 'ISSUER-B': 10 });
    assert.deepEqual(changes.levelDeltas(0), { [key]: 20 });
    assert.deepEqual(changes.dAdder(), { [key]: -10, 'ISSUER-B': 10 });
  } finally {
    changes.free();
    second.free();
    first.free();
    model.free();
    cal.free();
  }
});

test('credit panel requires an explicit clock, aligned cut and final anchor', () => {
  const { config, inputs } = creditCases;
  for (const key of [
    'policy',
    'panel_frequency',
    'bucket_weighting',
    'vol_model',
    'covariance_strategy',
    'correlation_repair',
  ]) {
    const incomplete = { ...config };
    delete incomplete[key];
    assert.throws(() => new factorCredit.CreditCalibrator(incomplete), new RegExp(key));
  }
  const daily = new factorCredit.CreditCalibrator({ ...config, panel_frequency: 'daily' });
  const cal = new factorCredit.CreditCalibrator(config);
  try {
    assert.throws(() => daily.calibrate(inputs), /daily_calendar/);
    assert.throws(
      () =>
        cal.calibrate({
          ...inputs,
          generic_factor: { ...inputs.generic_factor, observation_cut: 'open' },
        }),
      /observation_cut/
    );
    assert.throws(
      () => cal.calibrate({ ...inputs, as_of_spreads: { 'ISSUER-A': 0.012, 'ISSUER-B': 0.011 } }),
      /final panel observation/
    );
  } finally {
    daily.free();
    cal.free();
  }
});

test('annual credit variance of 252 bp squared becomes 10 over ten business days', () => {
  const cal = new factorCredit.CreditCalibrator(creditCases.config);
  const model = cal.calibrate({
    ...creditCases.inputs,
    idiosyncratic_overrides: { 'ISSUER-A': 0.0015874507866387544 },
  });
  const forecast = new factorCredit.FactorCovarianceForecast(model);
  assert.ok(
    Math.abs(forecast.idiosyncraticVol('ISSUER-A', 0.03968253968253968) - 3.1622776601683795) <
      1e-12
  );
  const state = JSON.parse(model.toJson());
  state.vol_state.idiosyncratic['ISSUER-A'].sample.variance = 999999;
  assert.throws(
    () => factorCredit.CreditFactorModel.fromJson(JSON.stringify(state)),
    kind('validation')
  );
  forecast.free();
  model.free();
  cal.free();
});

test('credit fitting reports application quality and needs explicit unit proxy authority', () => {
  const cal = new factorCredit.CreditCalibrator(creditCases.fit_config);
  assert.equal(cal.config.allow_unit_beta_proxy, false);
  assert.throws(() => cal.calibrate(creditCases.short_inputs), kind('validation'));
  const model = cal.calibrate(creditCases.fit_inputs);
  const state = JSON.parse(model.toJson());
  const row = state.issuer_betas[0];
  assert.deepEqual(row.loadings, [
    { source: 'fitted', aligned_count: 3, raw_slope: 2, applied: 2, reason: null },
  ]);
  assert.equal(row.fit_quality.residual_std, 10);
  assert.ok(Math.abs(row.fit_quality.r_squared - -36.5) < 1e-13);
  assert.equal(row.adder_vol_annualized, 0);
  assert.equal(row.adder_vol_source, 'from_history');
  assert.deepEqual(
    state.source.calibrated_v1.inputs.history_panel,
    creditCases.fit_inputs.history_panel
  );
  state.source.calibrated_v1.calendar_id = 'invalid';
  assert.throws(() => factorCredit.CreditFactorModel.fromJson(state), kind('validation'));
  const authorized = new factorCredit.CreditCalibrator({
    ...creditCases.fit_config,
    allow_unit_beta_proxy: true,
  });
  const proxy = authorized.calibrate(creditCases.short_inputs);
  const decision = JSON.parse(proxy.toJson()).issuer_betas[0].loadings[0];
  assert.equal(decision.source, 'unit_proxy');
  assert.equal(decision.applied, 1);
  assert.equal(decision.aligned_count, 2);
  assert.ok(decision.reason);
  proxy.free();
  authorized.free();
  model.free();
  cal.free();
});

test('credit calibration preserves subnormal annual variances across a JSON round trip', () => {
  const cal = new factorCredit.CreditCalibrator(creditCases.tiny_config);
  const model = cal.calibrate(creditCases.tiny_inputs);
  const restored = factorCredit.CreditFactorModel.fromJson(model.toJson());
  const state = JSON.parse(restored.toJson());
  assert.equal(restored.covariance.data[0], creditCases.tiny_variance);
  assert.equal(state.vol_state.idiosyncratic.A.sample.variance, creditCases.tiny_variance);
  assert.equal(state.issuer_betas[0].adder_vol_source, 'from_history');
  const forecast = new factorCredit.FactorCovarianceForecast(restored);
  assert.ok(
    Math.abs(forecast.idiosyncraticVol('A', 0.25) - creditCases.tiny_quarter_volatility) < 2.73e-176
  );
  forecast.free();
  restored.free();
  model.free();
  cal.free();
});

test('restoring a calibrated credit artifact rejects omitted and null evidence', () => {
  const original = repoFile('finstack-quant/factor/tests/data/canonical/credit_factor_model.json');
  for (const field of [
    'source',
    'inputs',
    'config',
    'input_id',
    'calendar_id',
    'loadings',
    'adder_vol_source',
  ]) {
    const model = JSON.parse(original);
    let target = model.source.calibrated_v1;
    if (field === 'source') target = model;
    if (field === 'loadings' || field === 'adder_vol_source') target = model.issuer_betas[0];
    target[field] = null;
    assert.throws(() => factorCredit.CreditFactorModel.fromJson(model), kind('validation'));
    delete target[field];
    assert.throws(() => factorCredit.CreditFactorModel.fromJson(model), kind('validation'));
  }
});

test('global credit peers exclude overrides and require a separate election', () => {
  const local = new factorCredit.CreditCalibrator(creditCases.peer_config);
  assert.throws(() => local.calibrate(creditCases.peer_inputs), kind('validation'));
  const pooled = new factorCredit.CreditCalibrator({
    ...creditCases.peer_config,
    allow_global_residual_proxy: true,
  });
  assert.throws(
    () =>
      pooled.calibrate({
        ...creditCases.peer_inputs,
        idiosyncratic_overrides: { 'ISSUER-A': 0 },
      }),
    kind('validation')
  );
  const model = pooled.calibrate(creditCases.peer_inputs);
  const row = JSON.parse(model.toJson()).issuer_betas[2];
  assert.equal(row.issuer_id, 'ISSUER-C');
  assert.deepEqual(row.adder_vol_source, {
    global_peer_proxy: { eligible_count: 2, reason: 'singleton' },
  });
  assert.ok(Math.abs(row.adder_vol_annualized - creditCases.global_peer_volatility) < 1e-12);
  model.free();
  pooled.free();
  local.free();
});

test('credit decomposition requires sourced proxies and reports changes in membership', () => {
  const cal = new factorCredit.CreditCalibrator(creditCases.config);
  const model = cal.calibrate(creditCases.inputs);
  const first = factorCredit.decomposeLevels(
    model,
    { 'ISSUER-A': 0.011, 'ISSUER-B': 0.012 },
    0.01,
    '2024-04-01'
  );
  const observations = { 'ISSUER-A': 0.011, 'ISSUER-C': 0.016 };
  assert.throws(
    () => factorCredit.decomposeLevels(model, observations, 0.01, '2024-05-01'),
    kind('not_found')
  );
  assert.throws(
    () =>
      factorCredit.decomposeLevels(model, observations, 0.01, '2024-05-01', {
        'ISSUER-C': { rating: 'IG' },
      }),
    kind('validation')
  );
  const invalid = { 'ISSUER-C': { ...creditCases.proxies['ISSUER-C'], source: '' } };
  assert.throws(
    () => factorCredit.decomposeLevels(model, observations, 0.01, '2024-05-01', invalid),
    kind('validation')
  );
  const second = factorCredit.decomposeLevels(
    model,
    observations,
    0.01,
    '2024-05-01',
    creditCases.proxies
  );
  const restored = factorCredit.LevelsAtDate.fromJson(second.toJson());
  const period = factorCredit.decomposePeriod(first, restored);
  const delta = JSON.parse(period.toJson());
  assert.deepEqual(period.levelDeltas(0), { IG: 20 });
  assert.deepEqual(period.dAdder(), { 'ISSUER-A': -20 });
  assert.deepEqual(delta.entered_issuers, ['ISSUER-C']);
  assert.deepEqual(delta.exited_issuers, ['ISSUER-B']);
  assert.deepEqual(delta.by_level[0].changed_membership, ['IG']);
  period.free();
  restored.free();
  second.free();
  first.free();
  model.free();
  cal.free();
});

test('proxy assignment leaves issuer attribution unavailable without an exact row', () => {
  const fixture = JSON.parse(
    repoFile('finstack-quant/attribution/tests/fixtures/production_convertible_credit.json')
  );
  const instrument = fixture.instrument;
  const spec = instrument.instrument;
  spec.spec.attributes = { meta: { 'credit::issuer_id': 'ISSUER-C', rating: 'IG' } };
  const book = portfolio.Portfolio.fromSpec({
    id: 'CREDIT',
    base_currency: 'USD',
    as_of: fixture.as_of_t0,
    entities: { FUND: { id: 'FUND' } },
    positions: [
      {
        position_id: 'POS-C',
        entity_id: 'FUND',
        instrument_id: 'CONV-CREDIT-ATTR',
        instrument_spec: spec,
        quantity: 1,
        unit: 'units',
      },
    ],
  });
  const market = core.MarketContext.fromJson(fixture.market_t0);
  const cal = new factorCredit.CreditCalibrator(creditCases.config);
  const model = cal.calibrate(creditCases.inputs);
  // Calibration has no pricing step. Give only the pricing engine a 1 bp quote bump.
  assert.throws(() => portfolio.FactorModel.fromConfig(model.config), /missing explicit bump/);
  const pricing = { ...model.config, bump_config: { credit_bp: 1 } };
  assert.equal(pricing.unmatched_policy, 'strict');
  const strict = portfolio.FactorModel.fromConfig(pricing);
  assert.throws(() => strict.assignFactors(book, market), /No factor matched dependency/);
  strict.free();
  // Warn exposes the unmatched rows for diagnostics on this multi-asset book.
  const baseline = portfolio.FactorModel.fromConfig({ ...pricing, unmatched_policy: 'warn' });
  const uncovered = baseline.assignFactors(book, market);
  const creditCurve = { credit_curve: { id: 'USD-CREDIT' } };
  assert.deepEqual(uncovered.assignments[0].mappings, []);
  assert.ok(
    uncovered.unmatched.some((entry) => entry.dependency.credit_curve?.id === 'USD-CREDIT')
  );
  const request = JSON.parse(model.toJson());
  request.config.matching.credit_hierarchical.proxies = creditCases.proxies;
  const authorized = factorCredit.CreditFactorModel.fromJson(request);
  assert.throws(() => portfolio.FactorModel.fromConfig(authorized.config), /missing explicit bump/);
  const pricedProxy = { ...authorized.config, bump_config: { credit_bp: 1 } };
  assert.equal(pricedProxy.unmatched_policy, 'strict');
  const strictProxy = portfolio.FactorModel.fromConfig(pricedProxy);
  assert.throws(() => strictProxy.assignFactors(book, market), /No factor matched dependency/);
  strictProxy.free();
  const withProxy = portfolio.FactorModel.fromConfig({ ...pricedProxy, unmatched_policy: 'warn' });
  const covered = withProxy.assignFactors(book, market);
  assert.deepEqual(covered.assignments[0].mappings, [
    [creditCurve, 'credit::generic', 1],
    [creditCurve, 'credit::level0::Rating::IG', 1],
  ]);
  assert.ok(!covered.unmatched.some((entry) => entry.dependency.credit_curve?.id === 'USD-CREDIT'));
  const snap = factorCredit.decomposeLevels(authorized, { 'ISSUER-C': 0.016 }, 0.01, '2024-05-01');
  assert.deepEqual(snap.levelValues(0), { IG: 60 });
  const result = attribution.attributePnl(instrument, {
    market_t0: fixture.market_t0,
    market_t1: fixture.market_t1,
    as_of_t0: fixture.as_of_t0,
    as_of_t1: fixture.as_of_t1,
    method: 'metrics_based',
    credit_factor_model: request,
    full_cross_attribution: false,
  });
  // Independent CRR convertible reference in attribution_production_audit.test.mjs.
  assert.ok(Math.abs(Number(result.credit_curves_pnl.amount) - -63.47630955138) < 0.01);
  assert.equal(result.credit_factor_detail, undefined);
  assert.ok(
    result.meta.notes.some((note) => note.includes('ISSUER-C') && note.includes('issuer_betas'))
  );
  // A rating-only authorization gives this instrument zero generic loading.
  // Missing authorization must not produce the same zero P&L under Warn.
  const ratingOnly = {
    ...authorized.config,
    bump_config: { credit_bp: 1 },
    unmatched_policy: 'warn',
  };
  ratingOnly.matching.credit_hierarchical.proxies['ISSUER-C'] = {
    source: 'Desk authorization for rating-only exposure',
    tags: { rating: 'IG' },
    betas: { pc: 0, levels: [1] },
    spread_duration: null,
  };
  const zeroBeta = portfolio.FactorModel.fromConfig(ratingOnly);
  const shock = [['credit::generic', 10]];
  const unchanged = zeroBeta.factorStressPnl(book, market, fixture.as_of_t0, shock);
  assert.equal(unchanged.total_pnl, 0);
  assert.deepEqual(unchanged.position_pnl, [['POS-C', 0]]);
  zeroBeta.free();
  assert.throws(
    () => baseline.factorStressPnl(book, market, fixture.as_of_t0, shock),
    /No authorized credit loading.*USD-CREDIT/
  );
  assert.throws(
    () => baseline.factorStress(book, market, fixture.as_of_t0, shock),
    /No authorized credit loading.*USD-CREDIT/
  );
  snap.free();
  withProxy.free();
  authorized.free();
  baseline.free();
  model.free();
  cal.free();
  market.free();
  book.free();
});

test('parametric risk keeps tiny but representable portfolio volatility', () => {
  const { decomposition } = factorRisk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: ['A'],
    confidence: 0.95,
    source: { kind: 'parametric', weights: [1e-200], covariance: [[1]] },
  });
  assert.ok(Math.abs(decomposition.portfolio_var + 1.6448536269514723e-200) < 1e-212);
  assert.ok(Math.abs(decomposition.var_contributions[0].relative_var - 1) < 1e-12);
});

test('factor handles and helpers follow the Rust accessors', () => {
  const cal = new factorCredit.CreditCalibrator(creditCases.config);
  const calibrated = cal.calibrate(creditCases.inputs);
  const model = factorCredit.CreditFactorModel.fromJson(calibrated.toJson());
  calibrated.free();
  cal.free();
  assert.equal(model.factorIds().length, model.nFactors);
  assert.equal(model.issuerIds().length, model.nIssuers);
  assert.equal(model.levelNames().length, model.nLevels);
  assert.equal(model.calibrationWindow.length, 2);
  assert.deepEqual(model.covariance, model.config.covariance);
  assert.equal(typeof model.diagnostics, 'object');
  assert.equal(typeof model.staticCorrelation, 'object');
  const invalidModel = JSON.parse(model.toJson());
  invalidModel.config.matching.credit_hierarchical.horizon_years = 0.25;
  assert.throws(() => factorCredit.CreditFactorModel.fromJson(JSON.stringify(invalidModel)));
  const forecast = new factorCredit.FactorCovarianceForecast(model);
  const covariance = forecast.covarianceAt(1);
  assert.deepEqual(covariance.factor_ids, model.factorIds());
  const issuer = model.issuerIds()[0];
  // Annual generic variance is 12.5 bp² after ridge, issuer volatility is 10 bp.
  for (const [years, variance, volatility] of [
    [0, 0, 0],
    [0.03968253968253968, 0.496031746031746, 1.9920476822239894],
    [0.25, 3.125, 5],
    [2, 25, 14.142135623730951],
  ]) {
    const config = forecast.factorModelAt(years, 'variance');
    assert.equal(config.horizon_years, years);
    assert.equal(config.matching.credit_hierarchical.horizon_years, years);
    assert.ok(Math.abs(config.covariance.data[0] - variance) < 1e-14);
    assert.ok(Math.abs(forecast.covarianceAt(years).data[0] - variance) < 1e-14);
    assert.ok(Math.abs(forecast.idiosyncraticVol(issuer, years) - volatility) < 1e-14);
  }
  for (const invalid of [
    true,
    'one_step',
    '{"years": 1}',
    { years: 1 },
    ['one_step'],
    { toString: () => 'one_step' },
  ]) {
    assert.throws(() => forecast.covarianceAt(invalid), invalidType);
    assert.throws(() => forecast.idiosyncraticVol(issuer, invalid), invalidType);
    assert.throws(() => forecast.factorModelAt(invalid, 'variance'), invalidType);
  }
  for (const invalid of [-1, NaN, Infinity, -Infinity]) {
    assert.throws(() => forecast.covarianceAt(invalid), kind('validation'));
    assert.throws(() => forecast.idiosyncraticVol(issuer, invalid), kind('validation'));
    assert.throws(() => forecast.factorModelAt(invalid, 'variance'), kind('validation'));
  }
  const quarter = forecast.covarianceAt(0.25);
  const origin = { horizon_years: 0.25, covariance_units: ['credit_bp', 'credit_bp'] };
  assert.deepEqual(quarter.origin, origin);
  const restored = JSON.parse(JSON.stringify(quarter));
  assert.deepEqual(restored.origin, origin);
  const basis = {
    ...origin,
    reporting_currency: 'USD',
    sensitivity_units: ['credit_bp', 'credit_bp'],
  };
  const exposure = {
    base_currency: 'USD',
    position_ids: ['P'],
    factor_ids: ['credit::generic', 'credit::level0::Rating::IG'],
    data: [[1, 1]],
  };
  // Unit loadings sum the hand-derived ridge quarter in credit_host_cases.json.
  // 3.125 + 6 + 6 + 12.125 = 27.25 USD².
  const quarterlyRisk = factorRisk.decomposeFactors(exposure, restored, 'variance', basis);
  assert.ok(Math.abs(quarterlyRisk.total_risk - 27.25) <= 1e-12);
  for (const invalid of [
    { ...basis, horizon_years: 1 },
    {
      ...basis,
      sensitivity_units: ['hazard_bp', 'hazard_bp'],
      covariance_units: ['hazard_bp', 'hazard_bp'],
    },
  ]) {
    assert.throws(
      () => factorRisk.decomposeFactors(exposure, restored, 'variance', invalid),
      /covariance origin/
    );
  }
  const atVolatility = forecast.factorModelAt(1, 'volatility');
  assert.equal(atVolatility.risk_measure, 'volatility');
  assert.deepEqual(atVolatility, forecast.factorModelAt(1, '"volatility"'));
  assert.throws(() => forecast.factorModelAt(1, 'nope'), kind('validation'));
  const firstFactor = model.factorIds()[0];
  assert.ok(Math.abs(models.factor.factorVariance(covariance, firstFactor) - 12.5) < 1e-14);
  assert.ok(
    Math.abs(models.factor.factorCovariance(covariance, firstFactor, firstFactor) - 12.5) < 1e-14
  );
  const mixed = { factor_ids: ['index', 'rate'], n: 2, data: [10000, 0.005, 0.005, 1e-8] };
  assert.equal(models.factor.factorCorrelation(mixed, 'index', 'rate'), 0.5);
  const cash = { factor_ids: ['rates', 'cash'], n: 2, data: [0.04, 0, 0, 0] };
  assert.equal(models.factor.factorVariance(cash, 'cash'), 0);
  assert.equal(models.factor.factorCovariance(cash, 'rates', 'cash'), 0);
  assert.equal(models.factor.factorCorrelation(cash, 'rates', 'cash'), undefined);
  assert.equal(models.factor.factorCorrelation(JSON.stringify(cash), 'cash', 'cash'), undefined);
  const orthogonal = { factor_ids: ['rates', 'equity'], n: 2, data: [0.04, 0, 0, 0.09] };
  assert.equal(models.factor.factorCorrelation(orthogonal, 'rates', 'equity'), 0);
  assert.throws(() => models.factor.factorCovarianceMatrix([' '], [[1]]), kind('validation'));
  // The all-ones eigenvector has eigenvalue 1 + 2r = -2^-52.
  const r = -0.5000000000000001;
  assert.throws(
    () =>
      models.factor.factorCovarianceMatrix(
        ['A', 'B', 'C'],
        [
          [1, r, r],
          [r, 1, r],
          [r, r, 1],
        ]
      ),
    kind('validation')
  );
  assert.throws(
    () =>
      models.factor.factorCorrelation(
        { ...mixed, data: [10000, 0.02, 0.02, 1e-8] },
        'index',
        'rate'
      ),
    kind('validation')
  );
  for (const lookup of [
    () => models.factor.factorVariance(covariance, 'unknown'),
    () => models.factor.factorCovariance(mixed, 'unknown', 'rate'),
    () => models.factor.factorCovariance(mixed, 'rate', 'unknown'),
    () => models.factor.factorCorrelation(mixed, 'unknown', 'rate'),
    () => models.factor.factorCorrelation(mixed, 'rate', 'unknown'),
  ])
    assert.throws(lookup, kind('not_found'));
  assert.equal(models.factor.factorCovarianceRows(covariance).length, model.nFactors);
  assert.equal(models.factor.validateFactorModelConfig(model.config), undefined);
  assert.throws(() => models.factor.validateFactorModelConfig({}), kind('validation'));
  const explicit = new factorCredit.CreditCalibrator(creditCases.config);
  assert.equal(explicit.config.policy, 'globally_off');
  explicit.free();
  assert.throws(() => new factorCredit.CreditCalibrator(), invalidType);
  assert.throws(() => forecast.factorModelAt(1), invalidType);

  const { decomposition } = factorRisk.positionRiskReport({
    horizon_years: 1,
    units: 'USD',
    position_ids: ['A', 'B'],
    confidence: 0.95,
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
  const pnls = [Array.from({ length: 40 }, (_, i) => Math.sin(i))];
  assert.throws(() => factorRisk.buildStressAttribution(['A'], pnls));
  assert.equal(factorRisk.buildStressAttribution(['A'], pnls, 0.95).tail_mass, 2);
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

test('GBM retains integrated variance and Asian fixing levels', () => {
  const european = new monteCarlo.EuropeanPricer(512, '42', false, false);
  const grid = { type: 'uniform', expiry: 1, num_steps: 1 };
  const base = {
    spot: 100,
    strike: 100,
    rate: 0,
    dividend_yield: 0,
    volatility: 1,
    time_to_expiry: 1,
    option_type: 'call',
  };
  const { estimate: ordinary } = european.priceGbm(base, grid, 'USD');
  const { estimate: short } = european.priceGbm(
    { ...base, volatility: 1e155, time_to_expiry: 1e-310 },
    { ...grid, expiry: 1e-310 },
    'USD'
  );
  // Independent Philox replay, seed 42, 512 paths at unit total variance.
  assert.ok(Math.abs(Number(ordinary.mean.amount) - 45.932927434944396) < 1e-10);
  assert.ok(Math.abs(Number(short.mean.amount) - 45.932927434944396) < 1e-10);
  const asian = new monteCarlo.PathDependentPricer(2, 42, false, false);
  const flat = { ...base, volatility: 0, spot: 1e16, strike: 1e16 };
  const { estimate: fixed } = asian.priceAsian(
    flat,
    {
      time_grid: grid,
      averaging: 'geometric',
      history: [1e16],
      fixings: [{ step: 1, multiplier: 1 }],
    },
    'USD'
  );
  assert.equal(Number(fixed.mean.amount), 0);
  const { estimate: observed } = asian.priceAsian(
    { ...base, strike: 0.2 },
    {
      time_grid: grid,
      averaging: 'arithmetic',
      history: [1e16, 1, -1e16],
      fixings: [],
    },
    'USD'
  );
  assert.ok(Math.abs(Number(observed.mean.amount) - 0.13333333333333333) < 1e-15);
});

test('Monte Carlo pricers require explicit controls and reject parallel WASM', () => {
  assert.throws(() => new monteCarlo.EuropeanPricer(), invalidType);
  assert.throws(() => new monteCarlo.EuropeanPricer(500, '7', true, false), kind('validation'));
  assert.throws(() => new monteCarlo.PathDependentPricer(), kind('validation'));
  const explicit = new monteCarlo.EuropeanPricer(500, '7', false, false);
  assert.equal(explicit.antithetic, false);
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
  const priced = explicit.priceGbm(market, grid, 'USD');
  assert.deepEqual(priced.replay, { type: 'exact_gbm_european', market });
  assert.deepEqual(monteCarlo.monteCarloResult(priced).replay, priced.replay);
  const { estimate: call } = priced;
  assert.equal(typeof call.mean.currency, 'string');
  assert.equal(call.num_paths, 500);
  assert.equal(explicit.priceGbm(market, grid, 'EUR').estimate.mean.currency, 'EUR');
  assert.throws(() => new monteCarlo.EuropeanPricer(0, 42, false, false), kind('validation'));
  assert.throws(() => new monteCarlo.EuropeanPricer('100', 42, false, false), invalidType);
  assert.throws(() => explicit.priceGbm(market, grid, 'ZZZZ'), kind('validation'));
  assert.throws(() => explicit.priceGbm(market), invalidType);
  assert.throws(
    () => explicit.priceGbm(market, { type: 'times', times: [0, 2] }, 'USD'),
    kind('validation')
  );

  const asian = new monteCarlo.PathDependentPricer(500, 7, false, true);
  assert.equal(asian.antithetic, true);
  assert.equal(asian.numPaths, 500);
  assert.equal(asian.seed, '7');
  assert.equal(asian.sobol, null);
  assert.equal(asian.useParallel, false);
  assert.throws(
    () => new monteCarlo.PathDependentPricer(500, 7, false, false, {}),
    kind('validation')
  );

  const lrmPricer = new monteCarlo.PathDependentPricer(20000, 7, false, false);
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
    fixings: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map((step) => ({ step, multiplier: 1 })),
    history: [],
  };
  const greeks = lrmPricer.priceWithLrmGreeks(gbm, settings, 'USD');
  assert.deepEqual(Object.keys(greeks).sort(), [
    'delta',
    'price',
    'price_distribution',
    'run',
    'vega',
  ]);
  assert.equal(greeks.run.seed, '7');
  assert.equal(greeks.run.times.at(-1), 1);
  assert.equal(greeks.price_distribution.count, greeks.price.num_paths);
  assert.ok(greeks.price_distribution.min <= greeks.price_distribution.median);
  assert.ok(greeks.price_distribution.max >= greeks.price_distribution.median);
  assert.equal(
    greeks.price.mean.amount,
    lrmPricer.priceAsian(gbm, settings, 'USD').estimate.mean.amount
  );
  assert.equal(greeks.delta.num_paths, 20000);
  const expected = mcReferences.asian_lrm;
  assert.ok(Math.abs(Number(greeks.price.mean.amount) - expected.price) < 1e-11);
  assert.ok(Math.abs(greeks.delta.mean - expected.delta) < 1e-11);
  assert.ok(Math.abs(greeks.delta.stderr - expected.delta_stderr) < 1e-11);
  assert.ok(Math.abs(greeks.vega.mean - expected.vega) < 1e-11);
  assert.ok(greeks.vega.stderr > 0);
  assert.deepEqual(JSON.parse(JSON.stringify(greeks)), greeks);
  assert.equal(
    lrmPricer.priceWithLrmGreeks({ ...gbm, option_type: 'put' }, settings, 'EUR').price.mean
      .currency,
    'EUR'
  );
  const streamed = new monteCarlo.PathDependentPricer(100000, 42, false, false).priceWithLrmGreeks(
    gbm,
    {
      ...settings,
      time_grid: { type: 'uniform', expiry: 1, num_steps: 40 },
    },
    'USD'
  );
  assert.equal(streamed.price.num_paths, 100000);
  assert.throws(
    () => lrmPricer.priceWithLrmGreeks({ ...gbm, option_type: true }, settings, 'USD'),
    kind('validation')
  );
  const invalid = { ...gbm, strike: -1 };
  assert.throws(() => explicit.priceGbm(invalid, grid, 'USD'), kind('validation'));
  for (const method of ['priceAsian', 'priceWithLrmGreeks']) {
    assert.throws(() => asian[method](invalid, settings, 'USD'), kind('validation'));
    assert.throws(() => asian[method](gbm, { time_grid: grid }, 'USD'), kind('validation'));
    assert.throws(() => asian[method](gbm, 12, 'USD'), invalidType);
  }
  assert.throws(
    () => new monteCarlo.EuropeanPricer(10_000_001, 42, false, false).priceGbm(gbm, grid, 'USD'),
    kind('validation')
  );
  assert.throws(
    () => explicit.priceGbm(gbm, { type: 'uniform', expiry: 1, num_steps: 1_000_000_000 }, 'USD'),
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
  assert.ok(
    Math.abs(Number(explicit.priceGbm(fixed, grid, 'USD').estimate.mean.amount) - 10) < 1e-10
  );
  const known = 26.96070952851464; // Geometric settlement on 100, 200, 80 at strike 90.
  assert.ok(
    Math.abs(Number(asian.priceAsian(fixed, schedule, 'USD').estimate.mean.amount) - known) < 1e-10
  );
  assert.throws(() => asian.priceWithLrmGreeks(fixed, schedule, 'USD'), kind('validation'));
  const paired = asian.priceWithLrmGreeks(gbm, schedule, 'USD');
  assert.equal(paired.price.num_paths, 500);
  assert.equal(paired.price.num_simulated_paths, 1000);
  // Independent NumPy replay of seed 7 on the irregular fixing grid.
  assert.ok(Math.abs(Number(paired.price.mean.amount) - 19.035808709781033) < 1e-12);
  assert.ok(
    Math.abs(
      Number(asian.priceAsian(gbm, schedule, 'USD').estimate.mean.amount) - 19.035808709781033
    ) < 1e-12
  );

  const controls = {
    time_grid: { type: 'uniform', expiry: 1.0, num_steps: 10 },
    exercise_at_start: true,
    training_paths: 500,
    num_paths: 500,
    seed: '7',
    antithetic: false,
    use_parallel: false,
    basis_degree: 3,
    rank_tolerance: 1e-10,
    max_iterations: 100,
    currency: 'USD',
  };
  const lsmc = new monteCarlo.LsmcPricer(controls);
  assert.equal(lsmc.trainingPaths, 500);
  assert.equal(lsmc.basisDegree, 3);
  assert.equal(lsmc.numPaths, 500);
  assert.equal(lsmc.seed, '7');
  assert.equal(lsmc.antithetic, false);
  assert.equal(lsmc.useParallel, false);
  assert.throws(
    () => new monteCarlo.LsmcPricer({ ...controls, basis_degree: 5 }),
    kind('validation')
  );
  assert.throws(() => new monteCarlo.LsmcPricer({ ...controls, basis: 'laguerre' }));
  assert.throws(() => lsmc.priceAmericanUnbiased(gbm, 499), kind('validation'));
  const held = lsmc.priceAmerican(gbm);
  assert.equal(held.pricing_start, '500');
  assert.equal(held.training_groups, 500);
  assert.deepEqual(held, lsmc.priceAmericanUnbiased(gbm, '500'));
  const request = { mode: 'sample', count: 7, seed: '44', payoffs: true };
  const observedPolicy = lsmc.priceAmerican(gbm, request);
  assert.deepEqual(observedPolicy, lsmc.priceAmericanUnbiased(gbm, '500', request));
  assert.deepEqual(observedPolicy.estimate, held.estimate);
  assert.deepEqual(observedPolicy.exercise_boundary, held.exercise_boundary);
  assert.equal(observedPolicy.capture.paths.num_paths_total, 500);
  assert.equal(observedPolicy.capture.paths.paths.length, 7);
  for (const row of observedPolicy.capture.paths.paths) {
    assert.equal(row.events.at(-1).step + 1, row.times.length);
    assert.equal(row.settlement.currency, 'USD');
    assert.equal(row.payoffs.at(-1), Number(row.settlement.amount));
    assert.equal(row.cashflows[0].step, row.events.at(-1).step);
  }
  const tied = lsmc.priceAmerican(fixed);
  assert.equal(tied.deterministic_step, 10);
  assert.equal(tied.exercised_at_start, false);
  assert.equal(tied.training_groups, 0);
  assert.equal(tied.estimate.num_paths, 0);
  assert.equal(tied.estimate.stderr, null);
  const immediate = { ...gbm, spot: 10, strike: 100, option_type: 'put' };
  const exercised = lsmc.priceAmerican(immediate);
  assert.equal(exercised.exercised_at_start, true);
  assert.equal(Number(exercised.estimate.mean.amount), 90);
  for (const selection of [{ mode: 'all' }, request]) {
    const priced = lsmc.priceAmerican(immediate, selection);
    assert.deepEqual(priced.estimate, exercised.estimate);
    assert.equal(priced.estimate.num_simulated_paths, 0);
    assert.equal(priced.capture.error, null);
    assert.equal(priced.capture.paths, null);
    assert.equal(priced.capture.streamed_paths, 0);
    assert.equal(priced.capture.events.length, 1);
    const [decision] = priced.capture.events;
    assert.equal(decision.time, 0);
    assert.equal(decision.kind, 'exercise');
    assert.equal(decision.exercise, 90);
    assert.ok(Number.isFinite(decision.continuation));
  }
  const spec = {
    process: { type: 'gbm', r: 0.05, q: 0, sigma: 0.2 },
    scheme: 'exact',
    use_parallel: false,
    antithetic: false,
    initial_state: [100],
    time_grid: { type: 'uniform', expiry: 1, num_steps: 4 },
    num_paths: 3,
    seed: '42',
  };
  assert.throws(
    () => monteCarlo.simulatePaths({ ...spec, use_parallel: true }),
    kind('validation')
  );
  const paths = monteCarlo.simulatePaths(spec);
  const pairedPaths = monteCarlo.simulatePaths({
    ...spec,
    antithetic: true,
    seed: '18446744073709551615',
  });
  assert.equal(pairedPaths.replay.seed, '18446744073709551615');
  assert.deepEqual(monteCarlo.simulatePaths(pairedPaths.replay), pairedPaths);
  assert.throws(
    () =>
      monteCarlo.simulatePaths({
        ...spec,
        process: { type: 'multi_brownian', mus: [0], sigmas: [1], correlation: [1] },
      }),
    kind('validation')
  );
  // MC-07, one deterministic half-life at a signed theta level.
  const levels = {
    type: 'hull_white_1f',
    kappa: 0.6931471805599453,
    volatility: { times: [0], values: [0] },
    theta_times: [0],
    theta_curve: [-0.03],
  };
  const rateSpec = {
    ...spec,
    process: levels,
    initial_state: [-0.01],
    time_grid: { type: 'uniform', expiry: 1, num_steps: 1 },
    num_paths: 1,
  };
  const rates = monteCarlo.simulatePaths(rateSpec);
  assert.deepEqual(rates.factor_names, ['short_rate']);
  assert.ok(Math.abs(rates.values[1] + 0.02) < 1e-16);
  assert.throws(() =>
    monteCarlo.simulatePaths({ ...rateSpec, process: { ...levels, theta_times: [1] } })
  );
  assert.throws(() => monteCarlo.simulatePaths({ ...rateSpec, scheme: 'euler' }));
  assert.equal(paths.num_simulated_paths, 3);
  assert.equal(paths.times.length, 5);
  assert.deepEqual(paths.factor_names, ['spot']);
  assert.equal(paths.values.length, 15);
  assert.deepEqual(monteCarlo.simulatePaths(JSON.stringify(spec)), paths);
  assert.throws(() => monteCarlo.simulatePaths(42), invalidType);
  assert.throws(() => monteCarlo.simulatePaths({ ...spec, paths: 3 }), kind('validation'));
  const params = { r: 0.05, q: 0, sigma: 0.2 };
  assert.throws(
    () =>
      monteCarlo.simulatePaths({
        ...spec,
        process: { type: 'gbm_with_dividends', params, dividends: [[0, { cash: 1 }]] },
      }),
    kind('validation')
  );
  assert.throws(
    () =>
      monteCarlo.simulatePaths({
        ...spec,
        process: { type: 'multi_gbm', assets: [params, params] },
        initial_state: [100, 0],
      }),
    kind('validation')
  );
  assert.throws(
    () =>
      monteCarlo.simulatePaths({
        ...spec,
        scheme: 'exact',
        process: { type: 'cir', kappa: 0.5, theta: 0.04, sigma: 0.1 },
        initial_state: [0.03],
      }),
    kind('validation')
  );

  // MC-06 exact post-ex grid and MC-10 frozen fixings.
  const raw = { ...spec, num_paths: 1, time_grid: { type: 'uniform', expiry: 2, num_steps: 2 } };
  const cashPath = monteCarlo.simulatePaths({
    ...raw,
    process: {
      type: 'gbm_with_dividends',
      params: { r: 0, q: 0, sigma: 0 },
      dividends: [
        [1, { cash: 10 }],
        [1.0000000000000002, { cash: 5 }],
      ],
    },
  });
  assert.deepEqual(cashPath.times, [0, 1, 1.0000000000000002, 2]);
  assert.deepEqual(cashPath.values, [100, 90, 85, 85]);
  const lmm = {
    type: 'lmm',
    num_factors: 2,
    initial_forwards: [0.03],
    tenors: [0, 2],
    displacements: [0.01],
    accrual_factors: [2],
    vol_times: [],
    vol_values: [[[0.2, -0.1]]],
  };
  const frozen = { ...raw, scheme: 'lmm_predictor_corrector', initial_state: [], process: lmm };
  assert.deepEqual(monteCarlo.simulatePaths(frozen).values, [0.03, 0.03, 0.03]);
  assert.throws(
    () => monteCarlo.simulatePaths({ ...frozen, initial_state: [0.03] }),
    kind('validation')
  );
  const oneYear = { ...raw, time_grid: { type: 'uniform', expiry: 1, num_steps: 1 } };
  const commodity = {
    type: 'schwartz_smith',
    kappa: 0,
    sigma_x: 0,
    sigma_y: 0,
    rho_xy: 1,
    lambda_x: 0.25,
    mu_y: -0.125,
  };
  const xy = monteCarlo.simulatePaths({
    ...oneYear,
    scheme: 'exact_schwartz_smith',
    process: commodity,
    initial_state: [0.5, 4],
  });
  assert.deepEqual(xy.values, [0.5, 4, 0.25, 3.875]);
  const ou = monteCarlo.simulatePaths({
    ...oneYear,
    process: { type: 'multi_ou', kappas: [3], thetas: [0], sigmas: [0] },
    initial_state: [1],
  });
  // MC-05 deterministic exact OU mean at one year.
  assert.ok(Math.abs(ou.values[1] - 0.049787068367863944) < 1e-15);

  const { estimate: zero } = explicit.priceGbm({ ...market, spot: 1, volatility: 0 }, grid, 'USD');
  assert.equal(monteCarlo.relativeStderr(zero), null);
  assert.equal(zero.sampling.type, 'independent');
  assert.equal(zero.stderr, 0);
  assert.deepEqual(zero.ci_95, [zero.mean, zero.mean]);
  const { estimate: tiny } = explicit.priceGbm(
    { ...market, spot: 1e-11, strike: 1e-11 },
    grid,
    'USD'
  );
  // Independent NumPy Philox replay of this small-notional estimate.
  assert.ok(Math.abs(monteCarlo.relativeStderr(tiny) - 0.07022582118690987) < 1e-12);
  assert.throws(() => monteCarlo.relativeStderr({ ...tiny, std_dev: 0 }), kind('validation'));
  const profile = {
    seed: '18446744073709551615',
    replicates: 3,
    points_per_replicate: 4,
    construction: 'brownian_bridge',
  };
  const qmc = new monteCarlo.PathDependentPricer(
    undefined,
    undefined,
    undefined,
    undefined,
    profile
  );
  assert.deepEqual(qmc.sobol, profile);
  const { estimate: price } = qmc.priceAsian(gbm, settings, 'USD');
  assert.equal(price.num_paths, 3);
  assert.equal(price.num_simulated_paths, 12);
  const capturedQmc = qmc.priceAsian(gbm, settings, 'USD', request);
  assert.deepEqual(capturedQmc.estimate, price);
  assert.equal(capturedQmc.replay.type, 'exact_gbm_asian');
  assert.deepEqual(capturedQmc.replay.fixings, settings.fixings);
  assert.deepEqual(capturedQmc.replay.history, settings.history);
  const badReplay = structuredClone(capturedQmc);
  badReplay.replay.market.time_to_expiry = 2;
  assert.throws(() => monteCarlo.monteCarloResult(badReplay));
  assert.equal(capturedQmc.capture.paths.num_paths_total, 12);
  const expectedGroups = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2];
  const expectedPoints = [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3];
  for (const row of capturedQmc.capture.paths.paths) {
    assert.equal(row.replicate, expectedGroups[row.path_id]);
    assert.equal(row.group, expectedGroups[row.path_id]);
    assert.equal(row.point_index, expectedPoints[row.path_id]);
  }
  const all = () => qmc.priceAsian(gbm, settings, 'USD', { mode: 'all' });
  const full = all();
  const groups = (data) => data.outcomesTable().columns.find((c) => c.name === 'group').data.values;
  assert.deepEqual(groups(full.capture.paths), expectedGroups);
  const exported = [];
  const run = models.capture.withPathChunks((chunk) => exported.push(...groups(chunk)), all);
  assert.equal(run.capture.error, null);
  assert.equal(run.capture.streamed_paths, 12);
  assert.deepEqual(exported, expectedGroups);
  assert.deepEqual(run.estimate, price);
  const invalidGroup = structuredClone(full);
  invalidGroup.capture.paths.paths[2].group = 2;
  assert.throws(() => monteCarlo.monteCarloResult(invalidGroup));
  assert.equal(price.sampling.type, 'sobol');
  assert.deepEqual(price.sampling.profile, profile);
  assert.ok(price.sampling.replicate_std_dev > 0);
  assert.equal(price.sampling.use_parallel, false);
  assert.equal(price.sampling.times.length, 13);
  assert.equal(price.stderr, null);
  assert.equal(price.ci_95, null);
  assert.equal(monteCarlo.relativeStderr(price), null);
  assert.throws(
    () => monteCarlo.relativeStderr({ ...price, median: 3, percentile_75: 2 }),
    kind('validation')
  );
  assert.throws(() => monteCarlo.relativeStderr({ ...price, stderr: 0 }), kind('validation'));
  assert.throws(
    () => new monteCarlo.PathDependentPricer(17, undefined, false, false, profile),
    kind('validation')
  );
  assert.throws(() => qmc.priceWithLrmGreeks(gbm, settings, 'USD'), kind('validation'));
  for (const bad of [{ replicates: 17 }, { points_per_replicate: 3 }, { seed: 0 }]) {
    const invalid = { ...profile, ...bad };
    assert.throws(
      () => new monteCarlo.PathDependentPricer(undefined, undefined, undefined, undefined, invalid),
      kind('validation')
    );
  }
});

test('Hull White restores scale only on the requested output', () => {
  for (const sigma of [1e-200, 1e200]) {
    const params = hullWhite.HullWhiteParams.piecewise(0, [0, 0.5], [sigma, sigma]);
    assert.throws(() => params.stateVariance(1), kind('computation'));
    assert.ok(Math.abs(params.bondVol(0, 1, 2) / sigma - 1) < 1e-13);
    const constant = new hullWhite.HullWhiteParams(0, sigma);
    assert.ok(Math.abs(constant.bondVol(0, 1, 2) / sigma - 1) < 1e-13);
    constant.free();
    params.free();
  }
  const model = new hullWhite.HullWhiteParams(1, 1e150);
  assert.ok(Math.abs(model.stateCovariance(1, 801) / 1.5857408692258134e-48 - 1) < 2e-13);
  model.free();
  assert.equal(hullWhite.hw1fZcbOptionPrice(0.9, 0.81, 0.9, 0, true), 1.3322676295501878e-17);
  const zero = new hullWhite.HullWhiteParams(0, 0);
  for (const period of [
    [0, 1, 2, 2, 1],
    [1, 1, 2, 2, 0],
    [1, 1, 2, 0, 1],
  ]) {
    assert.throws(
      () => hullWhite.hw1fCapletForwardRateNormalVol(zero, period, [1, 1, 1], 1e-14, 1e-12),
      kind('validation')
    );
  }
  assert.throws(() => hullWhite.hw1fConvexityAdjustment(zero, 0, 0, 1, 1, -1), kind('validation'));
  zero.free();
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
  const slow = new hullWhite.HullWhiteParams(1e-10, 0.01);
  assert.ok(Math.abs(slow.bondVol(0, 1e-7, 1.0000001) - 3.16227766e-6) < 1e-15);
  assert.throws(() => slow.bondVol(1, 0.5, 2), kind('validation'));
  const subnormal = new hullWhite.HullWhiteParams(Number.MIN_VALUE, 1);
  assert.equal(subnormal.bondVol(0, 1, 2.5), 1.5);
  const extreme = new hullWhite.HullWhiteParams(0, 30);
  const flat = new core.DiscountCurve({
    id: 'USD-FLAT',
    baseDate: '2025-01-15',
    knots: [0, 1, 3, 1],
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  assert.equal(hullWhite.hw1fCapFloorPrice(extreme, [[1, 1, 2, 3, 1]], 0, false, flat, flat), 1);
  const fixed = new hullWhite.HullWhiteParams(0, 0);
  assert.throws(
    () => hullWhite.hw1fCapFloorPrice(fixed, [[1, 1, 2, 2, 1e-200]], 1e-200, false, flat, flat),
    kind('computation')
  );
  fixed.free();
  extreme.free();
  flat.free();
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
  // Independent discounted lognormal forward-ratio options under Hull-White.
  // NormalDist CDF, Hagan-West interpolation and unit notional for each period.
  assert.ok(Math.abs(cap - 0.0013050701056203117) < 1e-12);
  assert.ok(Math.abs(floor - 0.0010450789341667314) < 1e-12);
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
  assert.ok(Math.abs(projectedCap - 0.010544233087021975) < 1e-12);
  assert.ok(Math.abs(projectedFloor - 4.556594963678489e-7) < 1e-12);
  assert.ok(projectedCap > cap);
  assert.throws(() => hullWhite.hw1fCapFloorPrice(params, periods, 0.03, true, curve));
  assert.throws(() => hullWhite.hw1fCapFloorPrice(params, periods, 0.03, true, curve, null));
  assert.throws(
    () => hullWhite.hw1fCapFloorPrice(params, [[0.25, 0.5]], 0.03, true, curve, curve),
    kind('validation')
  );
  assert.throws(() => hullWhite.hw1fZcbOptionPrice(0.95, 0.8, 0.84, 0.02, 1), invalidType);
  // Unit ATM Black price at tiny standard deviation, offline normal density.
  assert.ok(
    Math.abs(hullWhite.hw1fZcbOptionPrice(1, 1, 1, 1e-16, true) - 3.989422804014327e-17) < 1e-30
  );
  assert.throws(() => hullWhite.hw1fZcbOptionPrice(1, 1, 1, -1, false), kind('validation'));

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
  const unfitted = new dtsm.DieboldLi(0.7308);
  assert.equal(unfitted.factors, undefined);
  assert.equal(unfitted.phi, undefined);
  assert.equal(unfitted.intercept, undefined);
  assert.equal(unfitted.longRunMean, undefined);
  assert.equal(unfitted.qCov, undefined);
  assert.equal(unfitted.tenors.length, 0);
  assert.throws(() => unfitted.forecast(1), kind('validation'));
  assert.throws(() => unfitted.fitVar('indexed'), kind('validation'));
  assert.throws(() => new dtsm.DieboldLi(-1), kind('validation'));
  assert.throws(
    () => dtsm.YieldPca.fitYieldChanges([[0.001, 0.002]], [1.0, 5.0], 'indexed'),
    kind('validation')
  );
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
    'black_lognormal',
    'vol',
    'SABR-TENOR'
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
    () =>
      volatility.materializeCubeTenorSlice(
        cube,
        5,
        [0.04, 0.03],
        'black_lognormal',
        'vol',
        'SABR-TENOR'
      ),
    kind('validation')
  );

  assert.throws(
    () => volatility.sviTotalVariance({ a: 0.04, b: -1, rho: 0, m: 0, sigma: 0.2 }, 0),
    kind('validation')
  );
  const greeks = models.bsGreeks({
    spot: 100,
    strike: 100,
    rate: 0.05,
    dividend_yield: 0,
    volatility: 0.2,
    time_to_expiry: 1,
    option_type: 'call',
  });
  assert.equal(models.bsGreeksIsValid(greeks), true);
  for (const field of ['gamma', 'vega', 'rho_r']) {
    assert.throws(() => models.bsGreeksIsValid({ ...greeks, [field]: -1 }), kind('validation'));
  }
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
  // Only the selected checks contribute to coverage.
  const report = volatility.checkSurface(flat, {
    forward_prices: [100, 100],
    total_variance_abs_tol: 1e-10,
  });
  assert.equal(report.status, 'passed');
  assert.equal(report.vol_surface_id, 'SPX-VOL');
  assert.deepEqual(report.violations, []);
  assert.deepEqual(
    volatility.checkSurface(flat, '{"forward_prices":[100,100],"total_variance_abs_tol":1e-10}'),
    report
  );
  assert.throws(
    () => volatility.checkSurface(flat, { forward_prices: [100, 100] }),
    /select at least one/
  );
  assert.throws(
    () => volatility.checkSurface(flat, { forward_prices: [100], total_variance_abs_tol: 0 }),
    kind('validation')
  );
  assert.throws(
    () => volatility.checkSurface(flat, { forward_prices: [100, 100], total_variance_abs_tol: -1 }),
    kind('validation')
  );

  const spiked = surface([0.2, 0.6, 0.2, 0.2, 0.6, 0.2]);
  const butterfly = volatility.checkSurface(spiked, {
    forward_prices: [100, 100],
    check_butterfly: true,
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
      price_abs_tol: 1e-10,
      total_variance_abs_tol: 1e-10,
    });
  };
  assert.equal(sparse(0.1).status, 'incomplete');
  const failed = sparse(0.5);
  assert.equal(failed.status, 'failed');
  assert.equal(failed.counts_by_type.vertical_spread, 1);
  assert.ok(failed.coverage.some((c) => c.status === 'incomplete'));

  const wide = new core.VolSurface('BLACK', [1], [1, 1e16], [0, 0], {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  });
  const exact = volatility.checkSurface(wide, { forward_prices: [1e16], price_abs_tol: 0.5 });
  assert.equal(exact.counts_by_type.vertical_spread, 1);
  assert.equal(exact.counts_by_type.butterfly, 1);
  assert.equal(exact.coverage[0].evaluated, 5);
  wide.free();
  const limit = Number.MAX_VALUE;
  const signed = new core.VolSurface('NORMAL', [1], [-limit, limit], [0.125, 0.625], {
    secondaryAxis: 'strike',
    quoteType: 'normal',
    interpolationMode: 'vol',
  });
  assert.equal(volatility.getSurfaceVol(signed, 1, 8.988465674311579e307), 0.5);
  signed.free();

  assert.throws(() => volatility.checkSurface(flat, {}), kind('validation'));
  assert.throws(
    () => volatility.checkSurface(flat, { forward_prices: [100, 100], forwards: [100] }),
    kind('validation')
  );
  const normal = surface([0.01, 0.01, 0.01, 0.01, 0.01, 0.01], { quoteType: 'normal' });
  assert.throws(
    () =>
      volatility.checkSurface(normal, {
        forward_prices: [100, 100],
        total_variance_abs_tol: 1e-10,
      }),
    kind('validation')
  );
});

test('LGD replay and uncorrelated factors use checked Rust construction', () => {
  assert.throws(() =>
    credit.lgd.WorkoutCosts.fromJson({ direct_cost_rate: -1, indirect_cost_rate: 0 })
  );
  assert.throws(() => credit.lgd.WorkoutLgd.builder().build(), /missing workout duration/);
  const model = credit.lgd.WorkoutLgd.builder()
    .workoutYears(2)
    .discountRate(0.05)
    .costs(new credit.lgd.WorkoutCosts(0.05, 0.03))
    .build();
  const wire = JSON.parse(model.toJson());
  wire.costs.direct_cost_rate = -1;
  assert.throws(() => credit.lgd.WorkoutLgd.fromJson(wire));
  for (const vols of [[0.2], [0.2, -0.1], [0.2, NaN]]) {
    assert.throws(() => correlation.LatentMultiFactor.uncorrelated(['A', 'B'], 1e-10, vols));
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
    forwards,
    'flat',
    null,
    null
  );
  assert.deepEqual(Object.keys(flat).sort(), [
    'dupire',
    'expiries',
    'kind',
    'local_vols',
    'strikes',
  ]);
  assert.deepEqual(flat.expiries, [0.25, 0.5, 1.0, 2.0]);
  assert.equal(flat.local_vols.length, 20);
  assert.ok(flat.local_vols.every((vol) => Math.abs(vol - 0.2) < 1e-12));
  assert.ok(Math.abs(volatility.localVolValue(flat, 0.7, 93, 'flat') - 0.2) < 1e-12);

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
  assert.ok(Math.abs(volatility.localVolValue(calibrated, 0, 100, 'flat') - 0.2) < 1e-12);
  assert.ok(
    Math.abs(volatility.localVolValue(calibrated, 1, 100, 'flat') - 0.07071067811865475) < 1e-12
  );
  const skewCalibration = volatility.calibrateLocalVol(
    skew,
    100,
    constantForwards,
    [1, 1, 1, 1],
    0.03
  );
  const terminal = (surface, times) => {
    const paths = monteCarlo.simulatePaths({
      process: { type: 'local_vol', boundary: 'flat', r: 0, q: 0, surface },
      scheme: 'log_euler',
      use_parallel: false,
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
  const local = volatility.localVolFromImpliedVol(skew, forwards, 'flat', null, null);
  const value = (surface, strike) => volatility.localVolValue(surface, 1.0, strike, 'flat');
  assert.ok(value(local, 90) > 0.22);
  assert.ok(value(local, 110) < 0.19);
  assert.equal(value(local, 100), local.local_vols[12]);
  assert.deepEqual(
    volatility.localVolFromImpliedVol(
      core.VolSurface.fromJson(skew.toJson()),
      forwards,
      'flat',
      null,
      null
    ),
    local
  );
  assert.equal(
    volatility.localVolValue(JSON.stringify(local), 1.0, 100, 'flat'),
    value(local, 100)
  );
  const smoothed = volatility.localVolFromImpliedVol(skew, forwards, 'flat', null, 10.0);
  assert.ok(value(smoothed, 80) < value(local, 80));
  assert.ok(value(smoothed, 120) > value(local, 120));
  const message = (pattern) => (e) => kind('validation')(e) && pattern.test(e.message);
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, forwards, 'flat', null, 0),
    message(/sigma_strikes/)
  );

  // Bilinear inside the grid, flat outside it.
  const grid = {
    kind: 'explicit',
    expiries: [1, 2],
    strikes: [100, 200],
    local_vols: [0.1, 0.2, 0.3, 0.4],
  };
  assert.ok(Math.abs(volatility.localVolValue(grid, 1.5, 150, 'flat') - 0.25) < 1e-15);
  assert.equal(volatility.localVolValue(grid, 9, 50, 'flat'), 0.3);
  assert.throws(() => volatility.localVolValue(grid, 9, 50, 'strict'), kind('validation'));
  assert.throws(() => volatility.localVolValue(grid, 1, 0, 'flat'), kind('validation'));

  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, [100], 'flat', null, null),
    message(/one forward per expiry/)
  );
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, [100, 100, -1, 100], 'flat', null, null),
    message(/finite and positive/)
  );
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, forwards, 'flat', null, -1),
    message(/sigma_strikes/)
  );
  const calendar = core.VolSurface.fromJson({
    ...impliedWire([Array(5).fill(0.25), Array(5).fill(0.25), Array(5).fill(0.15)]),
    expiries: [0.5, 1.0, 2.0],
  });
  assert.throws(
    () => volatility.localVolFromImpliedVol(calendar, [100, 100, 100], 'flat', null, null),
    message(/calendar arbitrage/)
  );
  const normalWire = { ...impliedWire(Array(4).fill(smile)), quote_type: 'normal' };
  assert.throws(
    () =>
      volatility.localVolFromImpliedVol(
        core.VolSurface.fromJson(normalWire),
        forwards,
        'flat',
        null,
        null
      ),
    kind('validation')
  );
  // The surface argument is a `core.VolSurface` handle; wire objects are
  // loaded with `core.VolSurface.fromJson` first.
  assert.throws(() =>
    volatility.localVolFromImpliedVol(
      impliedWire(Array(4).fill(smile)),
      forwards,
      'flat',
      null,
      null
    )
  );
  assert.throws(() => volatility.localVolFromImpliedVol(42, forwards, 'flat', null, null));
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, 'forwards', 'flat', null, null),
    invalidType
  );
  assert.throws(
    () => volatility.localVolFromImpliedVol(skew, forwards, 'flat', null, '5'),
    invalidType
  );
  assert.throws(() => volatility.localVolValue(grid, '1', 100, 'flat'), invalidType);
  assert.throws(
    () => volatility.localVolValue({ ...grid, local_vols: [0.1] }, 1, 100, 'flat'),
    kind('validation')
  );
  assert.throws(
    () => volatility.localVolValue({ ...grid, extra: 1 }, 1, 100, 'flat'),
    kind('validation')
  );

  // The same object drives the `local_vol` path process.
  const paths = monteCarlo.simulatePaths({
    process: { type: 'local_vol', boundary: 'flat', r: 0.03, q: 0.01, surface: grid },
    scheme: 'log_euler',
    use_parallel: false,
    antithetic: false,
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
        process: { type: 'local_vol', boundary: 'flat', r: 0.03, q: 0.01, surface: grid },
        scheme: 'exact',
        use_parallel: false,
        antithetic: false,
        initial_state: [100],
        time_grid: { type: 'uniform', expiry: 1.0, num_steps: 4 },
        num_paths: 3,
        seed: '5',
      }),
    message(/scheme 'exact' is not available for process 'local_vol'/)
  );
});

test('credit registry methods require exact IDs and an explicit recovery calibration', () => {
  assert.equal(credit.RatingFactorTable.fromJson(factorFixture).getFactor('B'), 2720);
  for (const rejected of [
    'moodys',
    'sp',
    's_p',
    'SP_RECOVERY_HISTORICAL',
    'illustrative_recovery_b_v1 ',
  ]) {
    assert.throws(
      () => credit.lgd.seniorityRecoveryStats('senior_secured', rejected),
      kind('not_found')
    );
  }
  assert.throws(() => credit.lgd.seniorityRecoveryStats('senior_secured'), invalidType);
  assert.throws(
    () => credit.RatingFactorTable.fromJson(factorFixture).getFactor('NR'),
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
    models.bsGreeksMany(market, spots, 115),
    Array.from(spots, (spot) => models.bsGreeks({ ...market, spot, strike: 115 }))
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

// Spot 100 with 4% continuous carry rate and 1% dividend. Independent
// Black premiums and a cash-strike Dupire PDE are documented in the fixture.
const tenors = [0.5, 1];
const strikes = [90, 100, 110];
const quotes = [
  [0.22, 0.2, 0.19],
  [0.23, 0.21, 0.2],
];
const localReference = mcReferences.local_vol;

test('original skew quotes match the six independently discounted Black call premiums', () => {
  for (const [i, expiry] of tenors.entries()) {
    for (const [j, strike] of strikes.entries()) {
      const pv = models.bsPrice({
        spot: 100,
        strike,
        rate: 0.04,
        dividend_yield: 0.01,
        volatility: quotes[i][j],
        time_to_expiry: expiry,
        option_type: 'call',
      });
      assert.ok(Math.abs(pv - localReference.calls[i][j]) < 1e-10);
    }
  }
});

test('changing-forward local volatility matches the independent fitted grid and path distribution', () => {
  const spot = 100,
    rate = 0.04,
    dividend = 0.01;
  const expected = localReference;
  const market = new core.VolSurface('CARRY', tenors, strikes, quotes.flat(), {
    secondaryAxis: 'strike',
    quoteType: 'black_lognormal',
    interpolationMode: 'vol',
  });
  const budget = 0.02;
  // The production calibration checks discounted premiums on both meshes.
  // The facade returns the fitted grid. Check each active bucket through
  // the production lookup as well as through simulation.
  const local = volatility.calibrateLocalVol(
    market,
    spot,
    expected.forwards,
    expected.discounts,
    budget
  );
  assert.equal(local.local_vols.length, expected.nodes.length);
  assert.equal(local.kind, 'calibrated');
  assert.deepEqual(local.expiries, tenors);
  assert.deepEqual(local.strikes, strikes);
  const buckets = [
    [0, 90],
    [0, 100],
    [0, 110],
    [0.5, 90],
    [0.5, 100],
    [0.5, 110],
  ];
  assert.equal(expected.nodes.length, buckets.length);
  for (const [i, [start, strike]] of buckets.entries()) {
    const node = expected.nodes[i];
    assert.ok(Math.abs(local.local_vols[i] - node) < 0.001);
    assert.ok(Math.abs(volatility.localVolValue(local, start, strike, 'flat') - node) < 0.001);
  }
  market.free();
  const paths = monteCarlo.simulatePaths({
    process: { type: 'local_vol', boundary: 'flat', r: rate, q: dividend, surface: local },
    scheme: 'log_euler',
    use_parallel: false,
    initial_state: [spot],
    time_grid: { type: 'uniform', expiry: 1, num_steps: 40 },
    num_paths: 20000,
    seed: '2709',
    antithetic: true,
  });
  const stride = paths.times.length;
  tenors.forEach((t, i) => {
    const step = paths.times.indexOf(t);
    const terminal = paths.values.filter((_, index) => index % stride === step);
    assert.equal(terminal.length, 40000);
    expected.first_pairs[i].forEach((spot, j) => assert.ok(Math.abs(terminal[j] - spot) < 0.1));
  });
});

test('factor overrides and position targets preserve inherited property names', () => {
  const id = '__proto__';
  const factor = models.factor.factorDefinition(id, 'rates', {
    curve_parallel: { curve_ids: ['USD-OIS'], units: 'rate_bp' },
  });
  const config = models.factor.factorModelConfig(
    [factor],
    models.factor.factorCovarianceMatrix([id], [[1]]),
    { mapping_table: [] },
    'variance',
    1,
    { overrides: { [id]: 2 } }
  );
  assert.deepEqual(config.bump_config.overrides, { [id]: 2 });
  const budget = factorRisk.positionRiskBudget({ [id]: 1 }, 1.2);
  assert.deepEqual(budget.targets, { [id]: 1 });
  const source = factorRisk.positionRiskSourceHistorical([Array(10).fill(-2)]);
  const request = factorRisk.positionRiskRequest([id], source, 0.8, 1, 'USD', budget);
  assert.deepEqual(request.budget.targets, { [id]: 1 });
  // Every scenario loses USD 2 and the sole position has the entire budget.
  const report = factorRisk.positionRiskReport(request);
  assert.equal(report.budget.positions[0].position_id, id);
  assert.equal(report.budget.positions[0].actual_component_var, -2);
  assert.equal(report.budget.positions[0].target_component_var, 2);
  assert.equal(report.budget.positions[0].utilization, 1);
});

test('position risk preserves unique identities, finite authoring and explicit controls', () => {
  const matrix = models.factor.factorCovarianceMatrix(
    ['A', 'B'],
    [
      [1, 0],
      [0, 1],
    ]
  );
  assert.equal(matrix.n, 2);
  assert.deepEqual(matrix.data, [1, 0, 0, 1]);
  assert.throws(() =>
    models.factor.factorCovarianceMatrix(
      ['A', 'B'],
      [
        [1, 2],
        [2, 1],
      ]
    )
  );
  assert.throws(() => models.factor.factorCovarianceMatrix(['A'], [[1, 2]]));
  const parametric = factorRisk.positionRiskSourceParametric(
    [1, 2],
    [
      [1, 0],
      [0, 1],
    ]
  );
  assert.equal(parametric.compute_incremental, false);
  const historical = factorRisk.positionRiskSourceHistorical([
    Array(10).fill(-1),
    Array(10).fill(-2),
  ]);
  const budget = factorRisk.positionRiskBudget({ A: 0.5, B: 0.5 }, 1.2);
  for (const source of [parametric, historical]) {
    for (const selected of [undefined, budget]) {
      for (const ids of [
        ['A', 'A'],
        ['A', ''],
        ['A', '  '],
      ]) {
        assert.throws(
          () => factorRisk.positionRiskRequest(ids, source, 0.8, 1, 'USD', selected),
          /position_id/
        );
        const request = {
          horizon_years: 1,
          units: 'USD',
          position_ids: ids,
          source,
          confidence: 0.8,
          budget: selected,
        };
        assert.throws(() => factorRisk.positionRiskReport(JSON.stringify(request)), /position_id/);
      }
    }
  }
  const request = factorRisk.positionRiskRequest(['A', 'B'], parametric, 0.95, 1, 'USD');
  const { decomposition } = factorRisk.positionRiskReport(request);
  decomposition.var_contributions[1].position_id = 'A';
  assert.throws(() => factorRisk.positionComponentVar(decomposition, 'A'), /duplicate position_id/);
  assert.throws(() =>
    factorRisk.positionRiskReport({ ...request, budget: { targets: { A: 1, B: 0 } } })
  );
  assert.throws(() =>
    factorRisk.positionRiskReport({ position_ids: ['A', 'B'], source: parametric })
  );
  for (const invalid of [NaN, Infinity, -Infinity]) {
    assert.throws(() => factorRisk.positionRiskRequest(['A', 'B'], parametric, invalid, 1, 'USD'));
    assert.throws(() => factorRisk.positionRiskBudget({ A: 1, B: 0 }, invalid));
    assert.throws(() => factorRisk.positionRiskSourceHistorical([[invalid]]));
    assert.throws(() => factorRisk.positionRiskSourceParametric([invalid], [[1]]));
    assert.throws(() => factorRisk.positionRiskReport({ ...request, confidence: invalid }));
  }
});

test('stress publishes fractional weights for equal boundary losses', () => {
  const pnl = [
    [-6, -8, 0, -2, ...Array(246).fill(1)],
    [-4, 0, -2, 0, ...Array(246).fill(1)],
  ];
  const result = factorRisk.buildStressAttribution(['A', 'B'], pnl, 0.99);
  assert.equal(result.tail_mass, 2.5);
  assert.equal(result.n_tail_scenarios, 4);
  assert.deepEqual(
    result.tail_scenarios.map((row) => row.weight),
    [1, 1, 0.25, 0.25]
  );
  assert.deepEqual(
    result.position_contributions.map((row) => row.avg_tail_pnl),
    [-5.8, -1.8]
  );
  // The 2.5-scenario tail allocates 5.8 of 7.6 loss units to A.
  for (const [pnls, expectedEs, tolerance] of [
    [
      [
        [-6e-18, -8e-18, 0, -2e-18, ...Array(246).fill(1e-18)],
        [-4e-18, 0, -2e-18, 0, ...Array(246).fill(1e-18)],
      ],
      -7.6e-18,
      1e-30,
    ],
    [
      [
        [-6e307, -8e307, 0, -2e307, ...Array(246).fill(1e307)],
        [-4e307, 0, -2e307, 0, ...Array(246).fill(1e307)],
      ],
      -7.6e307,
      1e295,
    ],
  ]) {
    const { decomposition, stress } = factorRisk.positionRiskReport({
      horizon_years: 1,
      units: 'USD',
      position_ids: ['A', 'B'],
      confidence: 0.99,
      source: { kind: 'historical', pnls },
    });
    assert.ok(Math.abs(decomposition.portfolio_es - expectedEs) < tolerance);
    assert.ok(
      Math.abs(decomposition.var_contributions[0].relative_var - 0.7631578947368421) < 1e-12
    );
    assert.ok(
      Math.abs(stress.position_contributions[0].tail_loss_share - 0.7631578947368421) < 1e-12
    );
  }
});

test('SVI wide geometry keeps finite variance on both wings', () => {
  for (const [rho, expected, vol] of [
    [0.5, 0.9142135623730951, 0.9561451575849219],
    [-0.5, 1.9142135623730951, 1.3835510696656972],
  ]) {
    const params = volatility.sviParamsNew(0, 1e-308, rho, 1e308, 1e308);
    assert.ok(Math.abs(volatility.sviTotalVariance(params, 0) - expected) < 1e-15);
    assert.ok(Math.abs(volatility.sviImpliedVol(params, 0, 1) - vol) < 1e-15);
  }
});

test('checked volatility factories, irregular Dupire slope and common calendar support', () => {
  const local = volatility.localVolSurfaceNew([1], [100], [0.25]);
  assert.equal(local.kind, 'explicit');
  assert.equal(volatility.localVolValue(local, 1, 100, 'flat'), 0.25);
  assert.throws(() => volatility.localVolSurfaceNew([1], [100], []));
  const params = volatility.sviParamsNew(0.04, 0, 0, 0, 0.1);
  assert.equal(volatility.sviTotalVariance(params, 0), 0.04);
  assert.throws(() => volatility.sviParamsNew(-1e-15, 0, 0, 0, 0.1));
  assert.throws(() => volatility.sviParamsNew(0.04, 2, 0, 0, 0.1));
  const narrow = volatility.sviParamsNew(0.04, 0.1, 0, 0, 1e-200);
  assert.ok(Math.abs(volatility.sviDurrlemanG(narrow, 0) / 5e198 - 1) < 1e-14);
  const grid = (expiries, vols) =>
    new core.VolSurface('GRID', expiries, [80, 100, 120], vols, {
      secondaryAxis: 'strike',
      quoteType: 'black_lognormal',
      interpolationMode: 'vol',
    });
  const irregular = grid(
    [1, 2, 5],
    [0.1, 0.1414213562373095, 0.22360679774997896].flatMap((vol) => Array(3).fill(vol))
  );
  const dupire = volatility.localVolFromImpliedVol(
    irregular,
    [100, 100, 100],
    'strict',
    null,
    null
  );
  assert.ok(Math.abs(volatility.localVolValue(dupire, 2, 100, 'flat') - 0.2) < 1e-12);
  const times = [1, 2, 2.1, 5];
  const dip = grid(
    times,
    [0.1414213562373095, 0.1414213562373095, 0.13627702877384937, 0.1341640786499874].flatMap(
      (vol) => Array(3).fill(vol)
    )
  );
  const forwards = Array(4).fill(100);
  assert.throws(
    () => volatility.localVolFromImpliedVol(dip, forwards, 'strict', null, null),
    /expiry 2, strike 80/
  );
  const report = volatility.checkSurface(dip, {
    forward_prices: forwards,
    check_local_vol_density: true,
  });
  assert.equal(report.status, 'failed');
  dip.free();
  const surface = grid([1, 2], [0.2, 0.2, 0.2, 0.3, 0.1, 0.3]);
  for (const [later, status] of [
    [110, 'failed'],
    [150, 'incomplete'],
    [200, 'incomplete'],
  ]) {
    const report = volatility.checkSurface(surface, {
      forward_prices: [100, later],
      total_variance_abs_tol: 0,
    });
    assert.equal(report.status, status);
  }
  irregular.free();
  surface.free();
});

test('paired spot Greeks retain represented nodes and complete group inference', () => {
  const { monteCarlo } = models;
  const spec = {
    spot: 4_503_599_627_370_496,
    strike: 1,
    rate: 0,
    dividend_yield: 0,
    volatility: 0,
    time_to_expiry: 1,
    option_type: 'call',
    currency: 'EUR',
    seed: '18446744073709551615',
    num_paths: 3,
    antithetic: true,
    use_parallel: false,
    bump_fraction: 1.3877787807814457e-16,
  };
  const delta = monteCarlo.finiteDiffDelta(spec);
  const gamma = monteCarlo.finiteDiffGamma(JSON.stringify(spec));
  assert.deepEqual(delta.grid, [0, 1]);
  assert.deepEqual([delta.down_width, delta.up_width], [0.5, 1]);
  assert.deepEqual(delta.ci_95, [1, 1]);
  assert.deepEqual(gamma.ci_95, [0, 0]);
  assert.deepEqual([delta.currency, delta.seed], ['EUR', spec.seed]);
  assert.deepEqual([delta.unit, gamma.unit], ['currency_per_spot', 'currency_per_spot_squared']);
  assert.deepEqual(
    [delta.num_paths, delta.num_simulated_paths, delta.num_valuations, gamma.num_valuations],
    [3, 6, 12, 18]
  );
  const sample = monteCarlo.finiteDiffDelta({
    ...spec,
    spot: 100,
    strike: 100,
    volatility: 0.2,
    rate: 0.05,
    seed: '42',
    bump_fraction: 0.01,
  });
  // NumPy Philox replay, three antithetic groups and Student-t (two degrees of freedom).
  assert.ok(Math.abs(sample.mean - 0.6509428684971716) < 1e-12);
  assert.ok(Math.abs(sample.stderr - 0.10715343408455383) < 1e-12);
  assert.ok(Math.abs(sample.ci_95[0] - 0.18989885283695052) < 1e-8);
  assert.ok(Math.abs(sample.ci_95[1] - 1.1119868841573928) < 1e-8);
  for (const invalid of [
    { option_type: true },
    { num_steps: 100_000_000, num_paths: 1 },
    { num_steps: 1 },
    { num_paths: 1 },
    { strike: 0 },
    { bump_fraction: 1 },
    { spot: 1e9, bump_fraction: 1e-18 },
    { use_parallel: true },
  ]) {
    assert.throws(() => monteCarlo.finiteDiffDelta({ ...spec, ...invalid }), kind('validation'));
  }
  for (const field of [
    'bump_fraction',
    'currency',
    'num_paths',
    'seed',
    'use_parallel',
    'antithetic',
  ]) {
    const incomplete = { ...spec };
    delete incomplete[field];
    assert.throws(() => monteCarlo.finiteDiffGamma(incomplete), kind('validation'));
  }
});
