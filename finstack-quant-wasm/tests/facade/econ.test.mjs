import { checkIoFiles } from './econ_io.mjs';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { analytics, core, econ } from '../../index.js';
import { investmentCases } from './econ_investment.mjs';
import { econCases } from './econ_cases.mjs';
import { boundedDraws } from './econ_dated.mjs';
import { financeCases } from './econ_finance.mjs';

const { memory } = await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('econ: ZIP and workbook input-output studies', () => checkIoFiles(econ, readFileSync));

test('econ: draw batches respect web memory limits', () => boundedDraws(econ, memory));

for (const [name, check] of Object.entries({ ...econCases, ...financeCases, ...investmentCases })) {
  test(`econ: ${name}`, () => check(econ));
}

test('econ: joint resampling retains row alignment and callback isolation', () => {
  const original = new Float64Array([0, 1, 1, 3, 2, 5, 3, 7, 4, 9]);
  const spec = { names: ['x', 'y'], seed: 42, block_length: 2, replications: 99 };
  const metric = (rows) => {
    const pairs = [
      [0, 1],
      [1, 3],
      [2, 5],
      [3, 7],
      [4, 9],
    ];
    for (const row of rows) assert.deepEqual(Array.from(row), pairs[row[0]]);
    const total = core.neumaierSum(rows.map((row) => row[0]));
    rows[0].fill(NaN);
    return { ['__proto__']: total };
  };
  const result = econ.jointMetricTest(original, metric, {
    ...spec,
    null_values: { ['__proto__']: 3 },
  });
  assert.equal(result.metrics[0].estimate, 10);
  assert.equal(result.spec.null_values['__proto__'], 3);
  assert.deepEqual([...original], [0, 1, 1, 3, 2, 5, 3, 7, 4, 9]);
  const failure = new RangeError('failed joint draw');
  let calls = 0;
  assert.throws(
    () =>
      econ.jointMetricTest(
        original,
        (rows) => {
          if (++calls === 2) throw failure;
          return metric(rows);
        },
        spec
      ),
    (error) => error === failure
  );
  assert.equal(calls, 2);
  assert.throws(() => econ.jointMetricTest(original, async () => 1, spec), {
    kind: 'invalid_type',
  });
  assert.throws(
    () => econ.jointMetricTest(original, (rows) => ({ ...metric(rows), y: undefined }), spec),
    {
      kind: 'invalid_type',
    }
  );
  assert.throws(() => econ.jointMetricTest([[1], [1, 2, 3]], metric, spec), { kind: 'validation' });
  assert.throws(() => econ.jointMetricTest(original, () => ({ [`k${calls++}`]: 1 }), spec), {
    kind: 'validation',
  });
});

test('econ: invalid arguments cannot be coerced to durations or signed tail forecasts', () => {
  const levels = [2, 4, 6, 5, 3, 4, 5, 2];
  assert.throws(() => econ.varianceRatio(levels, [2.5]), { kind: 'invalid_type' });
  assert.throws(() => econ.ouFit(levels, '1'), { kind: 'invalid_type' });
  assert.throws(() => econ.riskBacktest([0.1], [-0.03], [0.05], { confidence: 0.95 }), {
    kind: 'validation',
  });
  assert.throws(
    () =>
      econ.riskReplay([0.1], {
        periods: [1],
        window: 0,
        confidence: 0.95,
        model: { external: [{ issued: 1, period: 1, var: -0.03 }] },
      }),
    { kind: 'validation' }
  );
});

test('econ: bootstrap a metric from analytics against a volatility target', () => {
  const monthly = [0.01, -0.01, 0.03, 0.02, 0.01, 0.02];
  const fit = econ.metricTest(monthly, null, (sample) => analytics.volatility(sample, 12), {
    block_length: 2,
    seed: 42,
    null_value: 0.05,
  });
  assert.ok(Math.abs(fit.estimate - 0.04732863826479693) < 1e-12);
  assert.ok(fit.lower < 0.05 && fit.upper > 0.05);
});

test('econ: a metric can mutate its copy and throw during resampling', () => {
  const observations = new Float64Array([1, 2, 3, 4, 5, 6, 7, 8]);
  const failure = new RangeError('metric undefined on this sample');
  let calls = 0;
  const metric = (sample) => {
    calls += 1;
    assert.ok(sample.every(Number.isFinite));
    sample.fill(NaN);
    if (calls === 2) throw failure;
    return 1;
  };
  assert.throws(
    () => econ.metricTest(observations, null, metric, { seed: 42, block_length: 1 }),
    (error) => error === failure
  );
  assert.equal(calls, 2);
  assert.deepEqual([...observations], [1, 2, 3, 4, 5, 6, 7, 8]);
});

test('econ: predict and report from a persisted native Rust fit', () => {
  const source = new URL(
    '../../../finstack-quant/econ/schemas/econ/1/linear_fit.schema.json',
    import.meta.url
  );
  const [fit] = JSON.parse(readFileSync(source, 'utf8')).examples;
  assert.deepEqual(econ.schema.validate('linear_fit.schema.json', fit).has_errors, false);
  const prediction = econ.predict(fit, [0, 2], ['x']);
  assert.equal(prediction.level, 0.95);
  assert.ok(Math.abs(prediction.mean[1] - 4.6) < 1e-12);
  assert.ok(Math.abs(prediction.std_errors[1] - 0.29393876913398137) < 1e-12);
  // Native schema examples round each endpoint to 12 significant digits.
  assert.ok(Math.abs(prediction.lower[0] - 1.33244443124) < 1e-11);
  assert.deepEqual(econ.coefficientTable(fit).columns[0].data.values, fit.names);
});

test('econ: unresolved estimates raise mapped errors', () => {
  const url = new URL(
    '../../../finstack-quant/econ/tests/data/host_rejections.json',
    import.meta.url
  );
  for (const [name, args] of Object.entries(JSON.parse(readFileSync(url, 'utf8')))) {
    const operation = econ[name];
    const kind = name === 'bellman' ? 'computation' : 'validation';
    assert.throws(() => operation(...args), { kind }, name);
  }
});

test('econ: spread methods reject ragged panels, constant windows and ambiguous thresholds', () => {
  assert.throws(() => econ.pairDistances([[1, 2], [1]], ['a', 'b']), { kind: 'validation' });
  assert.throws(() => econ.basketSpread([[1, 2]], [0, 0]), { kind: 'validation' });
  assert.throws(() => econ.rollingSpreadScores([1, 2, 3], true), { kind: 'invalid_type' });
  assert.throws(() => econ.spreadScores([1, 1], [2]), { kind: 'validation' });
  assert.throws(
    () =>
      econ.constrainedBasket(
        [
          [1, 2],
          [2, 4],
          [3, 5],
          [5, 2],
          [2, 7],
          [6, 8],
        ],
        {
          names: ['a', 'b'],
          grid: [-1, 0, 1],
          gross_units: 3,
          max_net_units: 0,
          max_legs: 2,
          min_std: 0,
        }
      ),
    { kind: 'validation', message: /No feasible/ }
  );
  assert.throws(() => econ.bandPositions([1, 2], 2, 2), { kind: 'validation' });
  assert.deepEqual(econ.basketSpread(new Float64Array([5, 2, 8, 3]), [1, -2]), [1, 2]);
});

test('econ: relative value methods preserve numeric and validation errors', () => {
  assert.throws(() => econ.ouThresholds(0, 1, 1, 0), { kind: 'validation' });
  assert.throws(
    () =>
      econ.vineScores(
        [
          [1, 2],
          [2, 3],
        ],
        ['a', 'b'],
        true
      ),
    { kind: 'invalid_type' }
  );
  assert.throws(
    () =>
      econ.kernelResiduals(
        [
          [1, 2],
          [2, 3],
          [3, 4],
        ],
        ['a', 'b'],
        2,
        1,
        0
      ),
    { kind: 'validation' }
  );
});

test('econ: mixed vine rejects incomplete triangular trees and duplicate candidates', () => {
  const x = [
    [1, 2, 3],
    [2, 4, 3],
    [3, 5, 2],
    [4, 2, 1],
    [1, 3, 4],
  ];
  const names = ['a', 'b', 'c'];
  assert.throws(
    () =>
      econ.mixedVine(x, {
        names,
        training: 4,
        selection: { mode: 'per_edge', families: [['gaussian']] },
      }),
    { kind: 'validation', message: /triangular/ }
  );
  assert.throws(
    () =>
      econ.mixedVine(x, {
        names,
        training: 4,
        selection: { mode: 'automatic', families: ['frank', 'frank'] },
      }),
    { kind: 'validation', message: /distinct/ }
  );
});
