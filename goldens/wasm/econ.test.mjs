/** Goldens for the `econ` facade against R references. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import init, { econ } from '../../finstack-quant-wasm/index.js';
import { runVintageForecast } from '../../finstack-quant-wasm/examples/vintage-forecast.mjs';
import { load, wasmModule } from './goldens.mjs';
import { checkVintageForecast } from './vintage_forecast.mjs';

await init({ module_or_path: wasmModule() });

const choices = load('econ/choice.json').cases;
assert.equal(choices.length, 6);

test('econ: censored reports keep latent slopes and observed means separate', () => {
  const { censored } = load('econ/limited.json').cases[0];
  assert.equal(censored.length, 10);
  const close = (value, target) =>
    assert.ok(Number.isFinite(value) && Math.abs(value - target) < 2e-5, `${value} vs ${target}`);
  for (const { spec, ll, fitted, beta } of censored) {
    const report = econ.report({ model: { kind: 'censored', spec, response: 'volume' } });
    close(report.log_likelihood, ll);
    assert.equal(report.fitted.length, fitted.length);
    assert.equal(report.coefficients.length, beta.length);
    fitted.forEach((value, i) => close(report.fitted[i], value));
    beta.forEach((value, i) => close(report.coefficients[i].estimate, value));
    const chart = econ.exhibit({
      title: 'Observed volume',
      source: 'Limited outcomes',
      x_label: 'Observation',
      x_unit: 'index',
      data: { censored: { fit: econ.censored(spec), unit: 'contracts' } },
    });
    const observed = chart.panels[0].series[0];
    assert.equal(observed.unit, 'contracts');
    assert.equal(observed.y.length, fitted.length);
    fitted.forEach((value, i) => close(observed.y[i], value));
  }
});

for (const expected of choices) {
  const { spec } = expected;
  test(`econ: R choice package reference for ${spec.model} at ${JSON.stringify(spec.effects)}`, () => {
    const tolerance = spec.model.startsWith('binary') ? 2e-7 : 2e-5;
    const close = (value, target) =>
      assert.ok(Math.abs(value - target) <= tolerance, `${value} vs ${target}`);
    const fit = econ.choice(spec);
    assert.equal(fit.model, spec.model);
    assert.deepEqual(fit.categories, spec.categories);
    assert.deepEqual(fit.names, spec.names);
    assert.deepEqual(fit.effects, spec.effects);
    assert.deepEqual(fit.classification, expected.classification);
    assert.equal(fit.coefficients.length, expected.coefficients.length);
    expected.coefficients.forEach((b, i) => close(fit.coefficients[i], b));
    close(fit.log_likelihood, expected.log_likelihood);
    const report = econ.report({ model: { kind: 'choice', spec, response: 'selection' } });
    close(report.log_likelihood, expected.log_likelihood);
    assert.equal(report.coefficients.length, expected.coefficients.length);
    expected.coefficients.forEach((b, i) => close(report.coefficients[i].estimate, b));
    assert.equal(fit.probabilities.length, expected.probabilities.length);
    const chart = econ.exhibit({
      title: 'Fitted probabilities',
      source: 'Choice model',
      x_label: 'Observation',
      x_unit: 'index',
      panels: 'overlay',
      data: { choice: fit },
    });
    const series = chart.panels[0].series;
    assert.deepEqual(
      series.map((item) => item.variable),
      spec.categories
    );
    expected.probabilities.forEach((row, i) => {
      assert.equal(fit.probabilities[i].length, row.length);
      row.forEach((prob, j) => {
        close(fit.probabilities[i][j], prob);
        close(series[j].y[i], prob);
      });
    });
    assert.equal(fit.marginal_effects.length, expected.marginal_effects.length);
    expected.marginal_effects.forEach((slope, i) => close(fit.marginal_effects[i][0], slope));
    expected.effect_std_errors?.forEach((se, i) => close(fit.effect_std_errors[i][0], se));
    if (expected.diagnostic) {
      assert.equal(fit.diagnostic.test, expected.diagnostic.name);
      assert.equal(fit.diagnostic.df, expected.diagnostic.df);
      close(fit.diagnostic.statistic, expected.diagnostic.statistic);
      close(fit.diagnostic.p_value, expected.diagnostic.probability);
    } else {
      assert.equal(fit.diagnostic, null);
    }
  });
}

function closeComparison(actual, expected) {
  assert.ok(
    Number.isFinite(actual) && Math.abs(actual - expected) < 2e-12,
    `${actual} vs ${expected}`
  );
}

for (const [index, reference] of load('econ/comparisons.json').cases.entries()) {
  test(`econ: compareGroups matches R case ${index} (${reference.spec.method})`, () => {
    const fit = econ.compareGroups(reference.spec);
    assert.equal(fit.method, reference.spec.method);
    assert.equal(fit.law, reference.law);
    assert.deepEqual(fit.ties, reference.ties);
    assert.equal(fit.excluded, reference.excluded);
    assert.equal(fit.continuity_correction, reference.continuity_correction);
    closeComparison(fit.statistic, reference.statistic);
    closeComparison(fit.p_value, reference.p_value);
    for (const key of ['df', 'denominator_df']) {
      if (reference[key] === null) assert.equal(fit[key], null);
      else closeComparison(fit[key], reference[key]);
    }
    if (reference.interval !== null) {
      assert.equal(fit.interval.length, 2);
      closeComparison(fit.interval[0], reference.interval[0]);
      closeComparison(fit.interval[1], reference.interval[1]);
    }
  });
}

test('monthly forecast vintages use the public Econ facade without holdout leakage', () => {
  const fixture = load('econ/vintages.json');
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

function closeAll(actual, expected, tolerance) {
  assert.equal(actual.length, expected.length);
  for (const [i, value] of actual.entries()) {
    assert.ok(Math.abs(value - expected[i]) <= tolerance, `${i}: ${value} vs ${expected[i]}`);
  }
}

test('econ: the quarterly borrower nowcast and guided path match NumPy least squares', () => {
  const { cases } = load('econ/quarterly_borrower.json');
  assert.equal(cases.length, 1);
  const [{ nowcast, conditional_var: path, expected }] = cases;
  const bridge = econ.nowcast(nowcast);
  assert.equal(bridge.errors, expected.errors);
  closeAll(bridge.means, expected.bridge_mean, 1e-12);
  closeAll(bridge.covariance, expected.bridge_covariance, 1e-14);
  const fit = econ.conditionalVar({
    ...path,
    initial: { mean: bridge.means, covariance: bridge.covariance },
  });
  assert.deepEqual(fit.warnings, []);
  assert.deepEqual(
    fit.paths.map(({ name }) => name),
    ['base', 'downside']
  );
  const [base, downside] = fit.paths;
  assert.equal(base.lags, expected.lags);
  closeAll(base.innovations, expected.innovations, 1e-12);
  closeAll(base.mean, expected.base_mean, 1e-12);
  closeAll(downside.mean, expected.downside_mean, 1e-12);
});
