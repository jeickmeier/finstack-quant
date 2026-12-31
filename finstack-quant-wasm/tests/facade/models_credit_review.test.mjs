import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('high-intensity zero-size structural jumps preserve GBM default probability', () => {
  const credit = models.credit;
  const diffusion = new credit.MertonModel(100, 0.2, 80, 0.05, 0, 'terminal', 'geometric_brownian');
  const barrier = credit.MertonBarrierType.terminal();
  const dynamics = credit.AssetDynamics.jumpDiffusion(746, 0, 0, 1e-16, 1_000_000);
  const jumps = new credit.MertonModel(
    100,
    0.2,
    80,
    0.05,
    0,
    JSON.parse(barrier.toJson()),
    JSON.parse(dynamics.toJson())
  );
  try {
    // One-year terminal lognormal default probability at 20% volatility.
    const expected = 0.10280707440266675;
    assert.ok(Math.abs(diffusion.defaultProbability(1) - expected) < 1e-12);
    assert.ok(Math.abs(jumps.defaultProbability(1) - expected) < 1e-11);
  } finally {
    jumps.free();
    dynamics.free();
    barrier.free();
    diffusion.free();
  }
});

test('conditional LGD keeps a positive logistic tail', () => {
  const spec = models.correlation.RecoverySpec.logisticNormal(0.5, 1.0, 1);
  const recovery = spec.build();
  try {
    assert.ok(Math.abs(recovery.conditionalLgd(40) / 4.248354255291589e-18 - 1) < 1e-14);
  } finally {
    recovery.free();
    spec.free();
  }
});

for (const [mean, lgd] of [
  [0.01, 0.99],
  [0.99, 0.01],
]) {
  test(`zero-volatility recovery preserves location ${mean}`, () => {
    const spec = models.correlation.RecoverySpec.constant(mean);
    const recovery = spec.build();

    assert.equal(spec.expectedRecovery, undefined);
    assert.ok(Math.abs(recovery.expectedRecovery - mean) < 1e-14);
    for (const factor of [-6, 0, 6]) {
      assert.ok(Math.abs(recovery.conditionalRecovery(factor) - mean) < 1e-14);
      assert.ok(Math.abs(recovery.conditionalLgd(factor) - lgd) < 1e-14);
    }

    recovery.free();
    spec.free();
  });
}

test('near-boundary recovery expectation resolves the steep Gaussian curve', () => {
  const spec = models.correlation.RecoverySpec.logisticNormal(0.01, 25.25252525252525, 0.4);
  const recovery = spec.build();
  try {
    assert.ok(Math.abs(recovery.expectedRecovery - 0.4279876161844263) < 1e-10);
  } finally {
    recovery.free();
    spec.free();
  }
});

test('labeled transition matrices preserve probabilities and validate every label order', () => {
  const migration = models.credit.migration;
  const labels = ['A', 'B', 'D'];
  const rows = [
    [0.9, 0.08, 0.02],
    [0.1, 0.8, 0.1],
    [0, 0, 1],
  ];
  const scale = migration.RatingScale.custom(labels, 'D');
  const ordered = migration.TransitionMatrix.fromLabeled(labels, labels, rows, 1, scale.toJson());
  assert.deepEqual(ordered.toRows(), rows);
  assert.deepEqual(ordered.scale.labels(), labels);
  assert.equal(ordered.scale.defaultState(), 2);
  assert.equal(ordered.probability('A', 'B'), 0.08);
  for (const suppliedScale of [scale.toJson(), JSON.parse(scale.toJson())]) {
    const matrix = migration.TransitionMatrix.fromLabeled(
      labels,
      labels,
      rows.flat(),
      1,
      suppliedScale
    );
    assert.deepEqual(matrix.toRows(), rows);
    assert.equal(matrix.probability('A', 'B'), 0.08);
    assert.throws(
      () =>
        migration.TransitionMatrix.fromLabeled(
          ['B', 'A', 'D'],
          ['B', 'A', 'D'],
          rows,
          1,
          suppliedScale
        ),
      /scale mismatch/
    );
  }
  assert.throws(
    () => migration.TransitionMatrix.fromLabeled(labels, ['B', 'A', 'D'], rows, 1, scale.toJson()),
    /scale mismatch/
  );
  assert.throws(
    () =>
      migration.TransitionMatrix.fromLabeled(
        ['A', 'D'],
        ['A', 'D'],
        [
          [0.9, 0.1],
          [0, 1],
        ],
        1,
        scale.toJson()
      ),
    /scale mismatch/
  );
  assert.throws(
    () =>
      migration.TransitionMatrix.fromLabeled(
        ['A', 'A', 'D'],
        ['A', 'A', 'D'],
        rows,
        1,
        scale.toJson()
      ),
    /scale mismatch/
  );
});

test('canonical recovery samples use both factors and conditional means integrate obligor variation', () => {
  const spec = models.correlation.RecoverySpec.logisticNormal(0.4, 1.0416666666666667, 0.4);
  const model = spec.build();
  try {
    assert.equal(model.sampleRecovery(0, 0), 0.4);
    assert.equal(model.hasIdiosyncraticDispersion, true);
    assert.ok(Math.abs(model.expectedRecovery - 0.41793410996246017) < 1e-11);
    // Offline 96-node Gauss-Hermite conditional integration and logistic
    // sample values for a 40% location, 25% dispersion and 40% correlation.
    assert.ok(Math.abs(model.conditionalRecovery(0) - 0.41579596812139963) < 1e-12);
    for (const [z, e, expected] of [
      [-2, 1, 0.4294500774294832],
      [0, -1, 0.20421293782795824],
      [2, -0.5, 0.4876316712460496],
    ]) {
      assert.ok(Math.abs(model.sampleRecovery(z, e) - expected) < 1e-14);
    }
    for (const bad of [NaN, Infinity, -Infinity]) {
      assert.throws(() => model.conditionalRecovery(bad));
      assert.throws(() => model.sampleRecovery(0, bad));
    }
  } finally {
    model.free();
    spec.free();
  }
});

test('inactive jumps preserve seeded GBM paths while active drift overflow fails', () => {
  const { credit } = models;
  const gbm = new credit.MertonModel(100, 0.2, 80, 0.05, 0, 'terminal', 'geometric_brownian');
  for (const [intensity, mark] of [
    [0, 1000],
    [1e100, 0],
    [1, 1000],
  ]) {
    const dynamics = credit.AssetDynamics.jumpDiffusion(intensity, mark, 0, 1e-16, 1_000_000);
    const jump = new credit.MertonModel(
      100,
      0.2,
      80,
      0.05,
      0,
      'terminal',
      JSON.parse(dynamics.toJson())
    );
    if (intensity === 1) {
      const invalid = (e) => e.kind === 'validation';
      assert.throws(() => jump.defaultProbability(1), invalid);
      assert.throws(() => jump.distanceToDefault(1), invalid);
      assert.throws(() => jump.simulatePaths(4, 8, 1, 42, 0, true), invalid);
    } else {
      assert.equal(jump.defaultProbability(1), gbm.defaultProbability(1));
      for (const paired of [false, true]) {
        const actual = jump.simulatePaths(4, 8, 1, 42, 0, paired);
        const expected = gbm.simulatePaths(4, 8, 1, 42, 0, paired);
        assert.equal(actual.toJson(), expected.toJson());
        actual.free();
        expected.free();
      }
    }
    jump.free();
    dynamics.free();
  }
  gbm.free();
});

test('jump cutoff reports omitted probability', () => {
  const dynamics = models.credit.AssetDynamics.jumpDiffusion(1, -0.2, 0.1, 0.1, 20);
  const model = new models.credit.MertonModel(
    100,
    0.2,
    80,
    0.05,
    0,
    'terminal',
    JSON.parse(dynamics.toJson())
  );
  try {
    // Offline 80-digit Decimal log of the Poisson(1) mass above count two.
    const [count, tail] = model.jumpTruncation(1);
    assert.equal(count, 3);
    assert.ok(Math.abs(tail + 2.5219682600314) < 1e-13);
    assert.equal(model.jumpTruncation(0), null);
  } finally {
    model.free();
    dynamics.free();
  }
});
