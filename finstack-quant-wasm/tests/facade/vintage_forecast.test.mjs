import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';
import { checkVintageForecast, runVintageForecast } from '../../examples/vintage-forecast.mjs';

const fixture = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant/econ/tests/golden/vintages.json', import.meta.url),
    'utf8'
  )
);

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

test('monthly forecast vintages use the public Econ facade without holdout leakage', () => {
  assert.equal(typeof econ.kalman, 'function');
  assert.equal(typeof econ.selectLags, 'function');
  assert.equal(typeof econ.var, 'function');
  assert.equal(typeof econ.arima, 'function');

  const result = checkVintageForecast(runVintageForecast(fixture), fixture.expected);
  assert.deepEqual(result.releases, fixture.releases);
  assert.equal(result.holdout.month, fixture.months[35]);
  assert.equal(result.holdout.actual, fixture.actual);
  assert.equal(result.nowcasts.length, 3);
  assert.deepEqual(
    result.initial_vintage_models.map(({ model }) => model),
    ['kalman', 'var(1)', 'ar(1)']
  );
  for (const { forecast, error } of result.initial_vintage_models) {
    assert.equal(error, forecast - fixture.actual);
  }
  for (const [i, { mean }] of result.nowcasts.entries()) {
    assert.equal(result.holdout.forecast_errors[i], mean - fixture.actual);
  }
});
