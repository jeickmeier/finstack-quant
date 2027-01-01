/** Goldens for the `models.factor` namespace. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { models } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { credit, risk } = models.factor;
const reference = load('models/risk_budget.json');
const levels = load('models/credit_levels.json');
const TARGETS = { A: 0.5, B: 0.5 };

const near = (actual, expected, label) =>
  assert.ok(
    Math.abs(actual - expected) <= reference.absolute_tolerance,
    `${label}: ${actual} vs ${expected}`
  );

function assertBudget(actual) {
  assert.equal(actual.has_breach, reference.has_breach);
  near(actual.total_overbudget, reference.total_overbudget, 'total_overbudget');
  assert.equal(actual.positions.length, reference.positions.length);
  for (const [i, expected] of reference.positions.entries()) {
    const row = actual.positions[i];
    assert.equal(row.position_id, expected.position_id);
    assert.equal(row.breach, expected.breach);
    for (const key of ['actual_component_var', 'target_component_var', 'utilization', 'excess']) {
      near(row[key], expected[key], `${expected.position_id}.${key}`);
    }
  }
}

test('risk budget of a two-position normal portfolio', () => {
  const { decomposition } = risk.positionRiskReport({
    position_ids: ['A', 'B'],
    confidence: 0.95,
    horizon_years: 1,
    units: 'returns',
    source: {
      kind: 'parametric',
      weights: [0.6, 0.4],
      covariance: [
        [0.04, 0],
        [0, 0.01],
      ],
    },
  });
  for (const key of ['portfolio_var', 'portfolio_es'])
    near(decomposition[key], reference[key], key);
  for (const row of reference.positions) {
    near(
      risk.positionComponentVar(decomposition, row.position_id),
      row.actual_component_var,
      row.position_id
    );
  }
  for (const threshold of [1.1, 1.2]) {
    assertBudget(risk.evaluateRiskBudgetFromDecomposition(decomposition, TARGETS, threshold));
  }
  const components = ['A', 'B'].map((id) => risk.positionComponentVar(decomposition, id));
  assertBudget(
    risk.evaluateRiskBudget(['A', 'B'], components, [0.5, 0.5], decomposition.portfolio_var, 1.2)
  );
});

const strategies = ['full_sample_repaired', 'ledoit_wolf'];
for (const [expected, strategy] of levels.cases.flatMap((c) => strategies.map((s) => [c, s]))) {
  test(`credit levels ${expected.id} with a ${strategy} covariance`, () => {
    const bound = levels.meta.extra.tolerance.absolute;
    const close = (actual, values, label) => {
      assert.equal(actual.length, values.length, label);
      values.forEach((value, i) =>
        assert.ok(Math.abs(actual[i] - value) <= bound, `${label} ${i}: ${actual[i]} vs ${value}`)
      );
    };

    const calibrator = new credit.CreditCalibrator({
      ...expected.config,
      covariance_strategy: strategy,
    });
    const handle = calibrator.calibrate(expected.inputs);
    const model = JSON.parse(handle.toJson());
    const { inputs } = expected;
    const split = credit.decomposeLevels(
      handle,
      inputs.as_of_spreads,
      inputs.generic_factor.values.at(-1),
      inputs.as_of
    );
    const snapshot = JSON.parse(split.toJson());
    split.free();
    handle.free();
    calibrator.free();

    const { covariance } = model.config;
    assert.deepEqual(
      covariance.factor_ids,
      expected.factors.map(({ id }) => id)
    );
    close(covariance.data, expected.covariance[strategy], 'covariance');
    if (strategy === 'ledoit_wolf') {
      const { shrinkage_intensity: intensity } = model.diagnostics.covariance;
      close([intensity], [expected.shrinkage_intensity], 'shrinkage intensity');
    }

    const buckets = (byLevel) =>
      byLevel.flatMap(({ values }) =>
        Object.keys(values)
          .sort()
          .map((key) => values[key])
      );
    const anchors = expected.factors.map(({ anchor }) => anchor);
    const { pc, by_level: byLevel } = model.anchor_state;
    close([pc, ...buckets(byLevel)], anchors, 'anchor');
    close([snapshot.generic, ...buckets(snapshot.by_level)], anchors, 'decomposed level');
    for (const { id, history } of expected.factors) {
      close(model.factor_histories.values[id], history, id);
    }

    assert.deepEqual(model.diagnostics.mode_counts, expected.diagnostics.mode_counts);
    assert.deepEqual(
      model.diagnostics.r_squared_histogram ?? null,
      expected.diagnostics.r_squared_histogram
    );

    assert.equal(model.issuer_betas.length, expected.issuers.length);
    for (const [i, issuer] of expected.issuers.entries()) {
      const row = model.issuer_betas[i];
      assert.equal(row.issuer_id, issuer.id);
      close([row.betas.pc, ...row.betas.levels], issuer.betas, `${issuer.id} beta`);
      close(
        [row.adder_at_anchor, row.adder_vol_annualized],
        [issuer.adder, issuer.volatility],
        `${issuer.id} anchor adder and volatility`
      );
      const { betas, folded, tags, ...rest } = snapshot.issuers[issuer.id];
      close([snapshot.adder[issuer.id]], [issuer.adder], `${issuer.id} adder`);
      close([betas.pc, ...betas.levels], issuer.betas, `${issuer.id} snapshot beta`);
      assert.deepEqual(folded, [false, false, false]);
      assert.deepEqual(tags, inputs.issuer_tags.tags[issuer.id]);
      assert.equal(rest.proxy_source ?? null, null);
      assert.equal(rest.spread_duration ?? null, null);
      const fits = [row.fit_quality, ...row.level_fit_quality].filter(Boolean);
      close(
        fits.flatMap((fit) => [fit.r_squared, fit.residual_std]),
        issuer.quality.flatMap((fit) => [fit.r_squared, fit.residual_std]),
        `${issuer.id} fit quality`
      );
    }
  });
}

test('canonical credit replay matches NumPy', () => {
  const { replay: expected } = load('models/credit_factor.json');
  const raw = readFileSync(
    new URL(
      '../../finstack-quant/factor/tests/data/canonical/credit_factor_model.json',
      import.meta.url
    ),
    'utf8'
  );
  const model = credit.CreditFactorModel.fromJson(raw);
  const forecast = new credit.FactorCovarianceForecast(model);
  const compare = (actual, target, bound) => {
    assert.equal(actual.length, target.length);
    target.forEach((value, i) =>
      assert.ok(Math.abs(actual[i] - value) <= bound, `entry ${i}: ${actual[i]} vs ${value}`)
    );
  };
  try {
    const payload = JSON.parse(model.toJson());
    assert.ok(payload.source.calibrated_v1);
    assert.deepEqual(model.issuerIds(), expected.issuer_ids);
    assert.deepEqual(model.factorIds(), expected.factor_ids);
    assert.equal(payload.issuer_betas.length, expected.betas.length);
    payload.issuer_betas.forEach(({ betas }, i) =>
      compare([betas.pc, ...betas.levels], expected.betas[i], expected.beta_abs)
    );
    const { pc, by_level: byLevel } = payload.anchor_state;
    const anchors = byLevel.flatMap(({ values }) =>
      Object.keys(values)
        .sort()
        .map((key) => values[key])
    );
    compare([pc, ...anchors], expected.anchors_bp, expected.anchor_abs_bp);
    compare(forecast.covarianceAt(0.25).data, expected.quarter_bp2, expected.covariance_abs_bp2);
    payload.factor_histories.values['credit::generic'][0] = 0.5;
    assert.throws(
      () => credit.CreditFactorModel.fromJson(JSON.stringify(payload)),
      /disagrees with its recorded calibration/
    );
  } finally {
    forecast.free();
    model.free();
  }
});
