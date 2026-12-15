import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { analytics, econ } from '../../index.js';
import { econCases } from './econ_cases.mjs';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

for (const [name, check] of Object.entries(econCases)) {
  test(`econ: ${name}`, () => check(econ));
}

test('econ: bootstrap a metric from analytics against a volatility target', () => {
  const monthly = [0.01, -0.01, 0.03, 0.02, 0.01, 0.02];
  const fit = econ.metricTest(monthly, null, (sample) => analytics.volatility(sample, 12), {
    block_length: 2,
    seed: 42,
    null_value: 0.05,
  });
  assert.equal(fit.estimate, analytics.volatility(monthly, 12));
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
  assert.deepEqual(econ.schema.validate('linear_fit.schema.json', fit), []);
  const prediction = econ.predict(fit, [0, 2], ['x']);
  assert.equal(prediction.level, 0.95);
  assert.ok(Math.abs(prediction.mean[1] - 4.6) < 1e-12);
  assert.ok(Math.abs(prediction.std_errors[1] ** 2 - 0.0864) < 1e-12);
  // Native schema examples round each endpoint to 12 significant digits.
  assert.ok(Math.abs(prediction.lower[0] - fit.lower[0]) < 1e-11);
  assert.deepEqual(econ.coefficientTable(fit).columns[0].data.values, fit.names);
});

test('econ: unresolved estimates raise mapped errors', () => {
  const url = new URL(
    '../../../finstack-quant/econ/tests/golden/host_rejections.json',
    import.meta.url
  );
  for (const [name, args] of Object.entries(JSON.parse(readFileSync(url, 'utf8')))) {
    const operation = name === 'panel_iv' ? econ.panelIv : econ[name];
    const kind = name === 'bellman' ? 'computation' : 'validation';
    assert.throws(() => operation(...args), { kind }, name);
  }
});
