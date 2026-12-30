import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const fixture = new URL('../../../finstack-quant/econ/tests/golden/choice.json', import.meta.url);
const { cases } = JSON.parse(readFileSync(fixture, 'utf8'));
assert.equal(cases.length, 6);

test('econ: censored reports keep latent slopes and observed means separate', () => {
  const { censored } = JSON.parse(readFileSync(new URL('limited.json', fixture), 'utf8')).cases[0];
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

for (const expected of cases) {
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
