import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const covariance = {
  names: [],
  x: [[], []],
  y: [0, 2],
  groups: [['9007199254740993', '9007199254740994']],
  intercept: true,
};
const model = {
  parameters: ['location'],
  moments: ['mean'],
  observed: [[1], [2], [6]],
  initial: [1],
  weighting: 'two_step',
};
const simulation = {
  model,
  simulation_length: 3,
  burn_in: 1,
  innovations: [99, 0, 1, 2],
};

test('econ: covariance callback can reenter and only receives copies', () => {
  const result = econ.customCovariance(covariance, (context) => {
    assert.deepEqual(context.names, ['intercept']);
    assert.deepEqual(context.scores, [[-0.5], [0.5]]);
    assert.deepEqual(context.weights, [1, 1]);
    assert.deepEqual(context.groups, [['9007199254740993', '9007199254740994']]);
    assert.equal(context.n_obs, 2);
    assert.equal(context.rank, 1);
    assert.equal(context.residual_df, 1);
    const inner = econ.customCovariance(covariance, ({ names }) => ({ names, matrix: [[1]] }));
    assert.deepEqual(inner.std_errors, [1]);
    context.scores[0][0] = 99;
    context.groups[0].length = 0;
    return { names: context.names, matrix: [[0.5]] };
  });
  assert.deepEqual(result.context.scores, [[-0.5], [0.5]]);
  assert.deepEqual(result.context.groups, [['9007199254740993', '9007199254740994']]);
  assert.deepEqual(result.estimate, { names: ['intercept'], matrix: [[0.5]] });
});

test('econ: custom covariance validates both labels and matrix before returning', () => {
  for (const output of [
    { names: ['other'], matrix: [[1]] },
    { names: ['intercept'], matrix: [[1, 0]] },
    { names: ['intercept'], matrix: [[-1]] },
  ]) {
    assert.throws(() => econ.customCovariance(covariance, () => output), { kind: 'validation' });
  }
  assert.throws(
    () => econ.customCovariance(covariance, () => ({ names: ['intercept'], matrix: [[NaN]] })),
    { kind: 'invalid_type' }
  );
});

test('econ: simulated moments replay the entire innovation path through reentrant calls', () => {
  // Additive location experiment in econ/tests/reference/moments.md.
  let calls = 0;
  const fit = econ.smm(simulation, ({ parameters, innovations }) => {
    if (!calls) {
      const inner = econ.nonlinearGmm(model, (p) => [p, p, p]);
      assert.ok(Math.abs(inner.coefficients[0] - 3) < 1e-7);
    }
    calls += 1;
    assert.ok(parameters instanceof Float64Array);
    assert.ok(innovations instanceof Float64Array);
    assert.deepEqual(Array.from(innovations), [99, 0, 1, 2]);
    const rows = Array.from(innovations, (draw) => [parameters[0] + draw]);
    parameters.fill(NaN);
    innovations.fill(NaN);
    return rows;
  });
  assert.ok(calls > 1);
  assert.ok(Math.abs(fit.coefficients[0] - 2) < 1e-7);
  assert.equal(fit.simulation_multiplier, 2);
  assert.ok(Math.abs(fit.covariance[0][0] - 3.111111111111111) < 1e-7);
});

for (const [name, spec] of [
  ['customCovariance', covariance],
  ['nonlinearGmm', model],
  ['smm', simulation],
]) {
  test(`econ: ${name} rejects deferred callbacks and propagates the original failure`, () => {
    const failure = new RangeError('callback stopped');
    let calls = 0;
    assert.throws(
      () =>
        econ[name](spec, () => {
          calls += 1;
          throw failure;
        }),
      (error) => error === failure
    );
    assert.equal(calls, 1);
    assert.throws(() => econ[name](spec, async () => []), { kind: 'invalid_type' });
    assert.throws(() => econ[name](spec, () => Promise.resolve([])), { kind: 'invalid_type' });
    assert.throws(() => econ[name](spec, 0), { kind: 'invalid_type' });
  });
}

test('econ: malformed or nonfinite moment batches fail validation', () => {
  for (const rows of [
    [[1]],
    [
      [1, 2],
      [1, 2],
      [1, 2],
    ],
    [[1], [2], [NaN]],
  ]) {
    assert.throws(() => econ.nonlinearGmm(model, () => rows), { kind: 'validation' });
  }
  for (const rows of [
    [[1], [2], [3]],
    [
      [1, 2],
      [1, 2],
      [1, 2],
      [1, 2],
    ],
    [[1], [2], [3], [Infinity]],
  ]) {
    assert.throws(() => econ.smm(simulation, () => rows), { kind: 'validation' });
  }
});

test('econ: overidentified GMM matches the independent R reference', () => {
  // Fixed observed columns and model loadings, documented in reference/moments.md.
  const fixture = new URL('../../../finstack-quant/econ/tests/data/moments.csv', import.meta.url);
  const [header, ...lines] = readFileSync(fixture, 'utf8').trim().split(/\r?\n/);
  assert.equal(header, 'y,x,z1,z2,yz1,yz2,xz1,xz2');
  const rows = lines.map((line) => line.split(',').map(Number));
  const spec = {
    parameters: ['constant', 'slope'],
    moments: ['constant', 'z1', 'z2'],
    initial: [1.1490191694445444, 0.6325807095818895],
    weighting: 'optimal',
    center: true,
    observed: rows.map((r) => [r[0], r[4], r[5]]),
  };
  const fit = econ.nonlinearGmm(spec, ([a, b]) =>
    rows.map(([, x, z1, z2, , , xz1, xz2]) => [a + b * x, a * z1 + b * xz1, a * z2 + b * xz2])
  );
  assert.equal(fit.test.df, 1);
  for (const [actual, expected] of [
    [fit.coefficients[0], 1.1475061072304333],
    [fit.coefficients[1], 0.6358179540873119],
    [fit.covariance[1][1], 0.006970459204981667],
    [fit.test.hansen_j, 0.04845180237409213],
    [fit.test.p_value, 0.825779489324426],
  ])
    assert.ok(Math.abs(actual - expected) < 1e-7, `${actual} vs ${expected}`);
});
