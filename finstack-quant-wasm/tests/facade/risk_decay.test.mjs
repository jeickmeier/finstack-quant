import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ, features } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const op = 'exponential_decay_weights';
// Offline Decimal, 120 and 240 digits, direct geometric sums of 2**(-age/2e16).
// Both precisions gave these binary64 words for the newest weight at counts 1..32.
// One-period decay rounds to 1. A uniform implementation misses the last word by 2 ULP.
const nearUniform = `
3ff0000000000000 3fe0000000000000 3fd5555555555556 3fd0000000000000
3fc999999999999a 3fc5555555555556 3fc2492492492493 3fc0000000000001
3fbc71c71c71c71e 3fb999999999999b 3fb745d1745d1747 3fb5555555555556
3fb3b13b13b13b15 3fb2492492492493 3fb1111111111112 3fb0000000000001
3fae1e1e1e1e1e20 3fac71c71c71c71f 3faaf286bca1af2b 3fa999999999999c
3fa861861861861b 3fa745d1745d1748 3fa642c8590b2167 3fa5555555555558
3fa47ae147ae147d 3fa3b13b13b13b16 3fa2f684bda12f6b 3fa2492492492495
3fa1a7b9611a7b98 3fa1111111111113 3fa0842108421087 3fa0000000000002
`
  .trim()
  .split(/\s+/);

function assertWord(value, target, ulps) {
  assert.ok(Number.isFinite(value) && value > 0);
  const bits = new DataView(new ArrayBuffer(8));
  bits.setFloat64(0, value);
  const difference = bits.getBigUint64(0) - BigInt(`0x${target}`);
  assert.ok(difference >= -ulps && difference <= ulps, `${value} vs ${target}`);
}

function routes(values, entity, order, window, halfLife) {
  const params = { window, half_life: halfLife };
  const direct = features.transformTimeseries(values, entity, order, op, params);
  const panel = features.transformPanel({
    values,
    entity,
    order,
    operations: [{ name: 'weight', family: 'timeseries', op, params }],
  });
  return [direct, features.panelTransformResultGetColumn(panel, 'weight')];
}

test('decay counts finite rows in each sorted window', () => {
  // With unit half-life the newest weights are 1, 2/3 and 4/7.
  for (const actual of routes(
    [8, 3, 2, null, 1, 6, 0],
    ['A', 'B', 'A', 'A', 'A', 'A', 'B'],
    ['5', '2', '2', '4', '1', '3', '1'],
    3,
    1
  )) {
    assert.deepEqual(actual, [
      0.6666666666666666,
      0.6666666666666666,
      0.6666666666666666,
      null,
      1,
      0.5714285714285714,
      1,
    ]);
  }
});

test('decay remains nonuniform and preserves extreme limits', () => {
  const order = Array.from({ length: 32 }, (_, i) => String(i).padStart(2, '0'));
  assert.equal(nearUniform.length, 32);
  for (const actual of routes(Array(32).fill(0), Array(32).fill('A'), order, 32, 2e16)) {
    assert.equal(actual.length, 32);
    // Allow two rounding steps, retaining the Rust W32 bound of <8e-18.
    nearUniform.forEach((word, i) => assertWord(actual[i], word, i === 31 ? 1n : 2n));
  }
  const gapped = [...Array(16).fill(0), null, ...Array(16).fill(0)];
  for (const actual of routes(gapped, Array(33).fill('A'), [...order, '32'], 33, 2e16)) {
    assert.equal(actual.length, 33);
    assert.equal(actual[16], null);
    assertWord(actual[32], '3fa0000000000002', 1n);
  }
  for (const [halfLife, last] of [
    [1e-300, 1],
    [1e300, 0.5],
  ]) {
    for (const actual of routes([1, null, 0], ['A', 'A', 'A'], ['1', '2', '3'], 3, halfLife)) {
      assert.deepEqual(actual, [1, null, last]);
    }
  }
});

test('decay validates before observations and rejects nonfinite parameter transport', () => {
  for (const [params, message] of [
    [{}, /half_life.*finite/],
    [{ half_life: 0 }, /half_life must be positive/],
    [{ half_life: -1 }, /half_life must be positive/],
    [{ window: 0, half_life: -1 }, /window.*positive/],
    [{ window: 1.5, half_life: 1 }, /window.*integer/],
  ]) {
    assert.throws(() => features.transformTimeseries([], [], [], op, params), {
      name: 'FinstackError',
      kind: 'validation',
      message,
    });
  }
  for (const halfLife of [NaN, Infinity, -Infinity]) {
    assert.throws(() => features.transformTimeseries([], [], [], op, { half_life: halfLife }), {
      name: 'TypeError',
      kind: 'invalid_type',
      message: /params\.half_life is (NaN|-?inf), which JSON cannot represent/,
    });
  }
});

test('Econ decay uses shock magnitude and distinguishes unit roots', () => {
  // Two adjacent transitions determine the slope exactly. Offline Decimal at
  // 120 and 240 digits, solving |phi|**t = 1/2, gave these half-life words.
  for (const [levels, phi, target] of [
    [[0, 1, 1.5], 0.5, '3ff0000000000000'],
    [[0, 1, 0.5], -0.5, '3ff0000000000000'],
    [[0, 1, 1.9999999999999998], 0.9999999999999998, '43262e42fefa39ef'],
    [[0, 1, 2.220446049250313e-16], -0.9999999999999998, '43262e42fefa39ef'],
  ]) {
    const fit = econ.meanReversion(levels);
    assert.equal(fit.phi, phi);
    assertWord(fit.half_life, target, 1n);
  }
  for (const levels of [
    [1, 2, 3],
    [1, 2, 1],
  ])
    assert.equal(econ.meanReversion(levels).half_life, null);
  assert.equal(econ.meanReversion([4, 6, 6]).half_life, 0);
});

test('tiny AR(1) slope survives an initial level of one', () => {
  // Exact slope 2^-60, so the half-life is 1/60 of an observation.
  const fit = econ.meanReversion([1, 0, -8.673617379884035e-19]);
  assert.equal(fit.phi, 8.673617379884035e-19);
  assert.equal(fit.intercept, -8.673617379884035e-19);
  assert.equal(fit.equilibrium, -8.673617379884035e-19);
  assertWord(fit.half_life, '3f91111111111111', 1n);
});

test('OU decay in quarterly time units', () => {
  // NumPy adjacent-pair polyfit controls from econ/tests/persistence.rs.
  const levels = [10, 12, 13, 17, 15, 19, 22, 21, 24, 22, 20, 23, 17, 19, 15, 16];
  const fit = econ.ouFit(levels, 0.25);
  assert.ok(Math.abs(fit.speed - 1.9245418784583195) < 1e-12);
  assert.ok(Math.abs(fit.half_life - 0.360162170705893) < 1e-12);
  assert.throws(() => econ.ouFit(levels, 0), {
    name: 'FinstackError',
    kind: 'validation',
    message: /positive time step/,
  });
  assert.throws(() => econ.ouFit([18, 6, 12, 9], 1), {
    name: 'FinstackError',
    kind: 'validation',
    message: /0 < phi < 1/,
  });
});

test('feature Sharpe distinguishes period reward from missing risk', () => {
  // Adjacent binary64 endpoints with cash at the first have a two-point
  // sample ratio of 1/sqrt(2), without annualization.
  for (const [cash, above] of [
    [0.01, 0.010000000000000002],
    [1e16, 10000000000000002],
  ]) {
    const result = features.transformTimeseries(
      [cash, above, null],
      ['A', 'A', 'A'],
      ['1', '2', '3'],
      'rolling_sharpe',
      { window: 2, risk_free: cash }
    );
    assert.equal(result.length, 3);
    assert.equal(result[0], null);
    assertWord(result[1], '3fe6a09e667f3bcd', 1n);
    assert.equal(result[2], null);
  }
  const pair = features.transformTimeseries(
    [0, 0.02, 0.05, 0.05],
    ['A', 'A', 'B', 'B'],
    ['1', '2', '1', '2'],
    'rolling_sharpe',
    { window: 2, risk_free: 0.01 }
  );
  assert.deepEqual(pair, [null, 0, null, null]);
});

test('rare non-event retains log loss below unit spacing', () => {
  // Econ's independent 120-digit Decimal mean negative log likelihood.
  const common = {
    decision: '2025-01-01',
    maturity: '2025-01-31',
    segment: 'trade',
    vintage: '2025Q1',
  };
  const result = econ.evaluateEvents({
    as_of: '2025-01-31',
    capacity: 1,
    outcome: 'deterioration',
    rows: [
      { ...common, entity: 'A', probability: 1, policy_flag: false, event_date: '2025-01-11' },
      { ...common, entity: 'B', probability: 1e-17, policy_flag: true },
    ],
  });
  assert.equal(result.overall.observed, 1);
  assert.equal(result.overall.log_loss, 5e-18);
});

test('migration log loss distinguishes subnormal and impossible predictions', () => {
  const score = (probabilities) =>
    econ.evaluateMigration({
      grades: ['A', 'B'],
      horizon: 1,
      as_of: 2,
      rows: [{ issuer: 'alpha', origin: 1, start: 0, probabilities, end: 2, available: 2 }],
    });

  // econ/tests/risk.rs. Exact category Brier score of 3/32 and 120-digit
  // Decimal negative logs of the binary64 probabilities for the observed default.
  const ordinary = score([0.125, 0.125, 0.75]);
  assert.deepEqual(ordinary.scored_rows, [0]);
  assert.deepEqual(ordinary.observed, [
    [0, 0, 1],
    [0, 0, 0],
  ]);
  assert.equal(ordinary.brier, 0.09375);
  assert.equal(ordinary.log_loss, 0.2876820724517809);
  for (const [probabilities, expected, tolerance] of [
    [[1, 0, 1e-320], 736.8272408909739, 1.14e-13],
    [[1.1102230246251565e-16, 0, 0.9999999999999999], 1.1102230246251565e-16, 2.47e-32],
  ]) {
    const fit = score(probabilities);
    assert.deepEqual(fit.expected[0], probabilities);
    assert.equal(fit.impossible, 0);
    assert.ok(Number.isFinite(fit.log_loss));
    assert.ok(Math.abs(fit.log_loss - expected) <= tolerance);
  }
  const impossible = score([1, 0, 0]);
  assert.equal(impossible.impossible, 1);
  assert.equal(impossible.log_loss, null);
  assert.equal(impossible.brier, 2);
  assert.throws(() => score([1, 0, -1e-320]), {
    name: 'FinstackError',
    kind: 'validation',
    message: /expected one valid probability per grade/,
  });
});
