/** Goldens for the `core` namespace. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { core, models } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

for (const { id, schedule, expected } of load('core/schedule_formula.json').cases) {
  if (schedule === undefined) continue;
  test(`Schedule restores the stored grid or rejects malformed dates: ${id}`, () => {
    for (const input of [schedule, JSON.stringify(schedule)]) {
      if (expected.accepted === true) {
        assert.deepEqual(JSON.parse(core.Schedule.fromJson(input).toJson()), schedule);
      } else {
        assert.equal(expected.error, 'wire');
        assert.throws(
          () => core.Schedule.fromJson(input),
          (err) =>
            err.name === 'FinstackError' &&
            err.kind === 'validation' &&
            err.message.includes(expected.message)
        );
      }
    }
  });
}

for (const { id, inputs, expected } of load('core/realized_variance.json').cases) {
  test(`realizedVarianceOhlc matches the cited formula: ${id}`, () => {
    const { value, tolerance } = expected.annualized_variance;
    assert.equal(tolerance.type, 'abs');
    const actual = core.realizedVarianceOhlc({
      open: inputs.open,
      high: inputs.high,
      low: inputs.low,
      close: inputs.close,
      method: inputs.method,
      annualizationFactor: inputs.annualization_factor,
      previousClose: inputs.previous_close,
    });
    assert.ok(Math.abs(actual - value) <= tolerance.value, `${actual} vs ${value}`);
  });
}

test('choleskyPsd matches NumPy on a rank-deficient matrix', () => {
  const { meta, cases } = load('core/correlation_factor.json');
  const [{ matrix, n, pivot_tolerance, factor }] = cases;
  const actual = models.correlation.choleskyPsd(matrix, n, pivot_tolerance).flat();
  assert.equal(actual.length, factor.length);
  actual.forEach((entry, i) =>
    assert.ok(Math.abs(entry - factor[i]) <= meta.extra.tolerance.absolute, `entry ${i}: ${entry}`)
  );
});

test('nearestCorrelation matches NumPy projections', () => {
  const { meta, cases } = load('core/nearest_correlation.json');
  assert.equal(cases.length, 2);
  for (const { id, matrix, n, options, nearest } of cases) {
    const actual = models.correlation
      .nearestCorrelation(matrix, n, {
        tolerance: options.tolerance,
        maxIterations: options.max_iterations,
        eigenEpsilon: options.eigen_epsilon,
        eigenMaxIterations: options.eigen_max_iterations,
        pivotTolerance: options.pivot_tolerance,
        maxDistance: options.max_distance,
      })
      .flat();
    assert.equal(actual.length, nearest.length);
    actual.forEach((entry, i) =>
      assert.ok(
        Math.abs(entry - nearest[i]) <= meta.extra.tolerance.absolute,
        `${id} entry ${i}: ${entry}`
      )
    );
  }
});

test('InflationCurve.cpi matches its closed form between knots', () => {
  const { meta, cases } = load('core/interpolation.json');
  const { knots, queries } = cases.find(({ curve }) => curve === 'cpi');
  const curve = new core.InflationCurve({
    id: 'US-CPI',
    baseDate: '2025-01-01',
    knots: knots.flat(),
    series: {
      series_id: 'US-CPI-U',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'USD',
      selection: 'first',
    },
    dayCount: 'act_365f',
    interp: 'log_linear',
    extrapolation: 'extend',
  });
  for (const [time, expected] of queries) {
    const actual = curve.cpi(time);
    assert.ok(
      Math.abs(actual - expected) <= meta.extra.tolerance.relative * expected,
      `${time}: ${actual} vs ${expected}`
    );
  }
});
