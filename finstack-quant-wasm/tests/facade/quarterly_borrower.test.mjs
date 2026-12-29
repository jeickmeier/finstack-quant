import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { econ } from '../../index.js';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';

const fixture = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
const binary = new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url);
await init({ module_or_path: readFileSync(binary) });

const macroNames = ['output', 'cost', 'rate'];

const controls = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/econ/tests/data/quarterly_borrower_inputs.json',
      import.meta.url
    ),
    'utf8'
  )
);

test('nowcast handles sparse monthly outages, error threshold suppression and updates', () => {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  const sep = spec.decisions.find((d) => d.id === '2025-09-30');
  const sparse = econ.nowcast({
    entity: 'macro',
    targets: macroNames,
    releases: spec.releases,
    monthly: spec.nowcast.monthly.filter((r) => r.period !== 8102),
    rules: spec.nowcast.rules,
    calendar: spec.calendar,
    first: sep.origin,
    last: sep.origin,
    period_end: sep.period_end,
    cutoff: sep.cutoff,
    min_history: spec.nowcast.min_history,
    min_errors: spec.nowcast.min_errors,
  });
  assert.equal(sparse.errors, 49);
  assert.ok(Math.abs(sparse.covariance[0] - 2.7729246988785e-4) < 1e-14);

  const suppressed = econ.nowcast({
    entity: 'macro',
    targets: macroNames,
    releases: spec.releases,
    monthly: spec.nowcast.monthly.filter((r) => r.period !== 8102),
    rules: spec.nowcast.rules,
    calendar: spec.calendar,
    first: sep.origin,
    last: sep.origin,
    period_end: sep.period_end,
    cutoff: sep.cutoff,
    min_history: spec.nowcast.min_history,
    min_errors: sparse.errors + 1,
  });
  assert.deepEqual(suppressed.means, sparse.means);
  assert.equal(suppressed.covariance, null);
  assert.ok(suppressed.reason);

  const dec = spec.decisions.find((d) => d.id === '2025-12-30');
  const updated = econ.nowcast({
    entity: 'macro',
    targets: macroNames,
    releases: spec.releases,
    monthly: spec.nowcast.monthly,
    rules: spec.nowcast.rules,
    calendar: spec.calendar,
    first: dec.origin,
    last: dec.origin,
    period_end: dec.period_end,
    cutoff: dec.cutoff,
    previous_cutoff: dec.previous_cutoff,
    min_history: spec.nowcast.min_history,
    min_errors: spec.nowcast.min_errors,
  });
  // December output bridge. OLS on 62 quarterly pairs. Between cutoffs
  // 20395 and 20451 two orders months arrive and the target vintage is unchanged.
  const u = updated.rows.find((row) => row.target === 'output').update;
  assert.ok(Math.abs(u.prior - 0.008635610323463515) < 1e-10);
  assert.ok(Math.abs(u.revision) < 1e-10);
  assert.ok(Math.abs(u.news + 0.022174682521803216) < 1e-10);
  assert.ok(Math.abs(u.refit) < 1e-10);
  assert.ok(Math.abs(u.current + 0.013539072198339702) < 1e-10);
});

test('ardl, predictArdl and simulateArdl preserve base draws across distant scenarios', () => {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  const sep = spec.decisions.find((d) => d.id === '2025-09-30');
  const bridge = econ.nowcast({
    entity: 'macro',
    targets: macroNames,
    releases: spec.releases,
    monthly: spec.nowcast.monthly,
    rules: spec.nowcast.rules,
    calendar: spec.calendar,
    first: sep.origin,
    last: sep.origin,
    period_end: sep.period_end,
    cutoff: sep.cutoff,
    min_history: spec.nowcast.min_history,
    min_errors: spec.nowcast.min_errors,
  });
  const macroHistory = controls.history;
  const cvarSpec = {
    names: macroNames,
    history: macroHistory,
    initial: { mean: bridge.means.map(Number), covariance: bridge.covariance },
    current: sep.origin,
    end: 8103,
    max_lags: spec.max_lags,
    scenarios: spec.scenarios,
  };
  const varFit = econ.conditionalVar(cvarSpec);
  const farFit = econ.conditionalVar({
    ...cvarSpec,
    scenarios: [
      {
        name: 'far',
        restrictions: [
          {
            driver: 'output',
            horizon: 12,
            value: -0.02,
            unit: 'decimal',
            relative: true,
            variance: 0,
          },
        ],
      },
    ],
  });

  const periods = macroHistory.map(([p]) => p);
  const x = macroHistory.map(([, row]) => row);
  const fcfHistory = controls.fcf;
  assert.deepEqual(
    fcfHistory.map(([p]) => p),
    periods
  );
  const y = fcfHistory.map(([, value]) => value);
  const fcfSpec = spec.targets.find((t) => t.name === 'fcf').dynamics;
  const fit = econ.ardl(x, y, periods, fcfSpec);
  const [basePath, downPath] = varFit.paths;
  const preDrivers = macroHistory;
  const { base: baseDrivers, down: downDrivers } = controls;
  // Independent conditional VAR means in decimal units.
  for (const [path, drivers] of [
    [basePath, baseDrivers],
    [downPath, downDrivers],
  ]) {
    assert.equal(path.first, 8102);
    const expected = drivers.slice(-2).flatMap(([, row]) => row);
    assert.equal(path.mean.length, expected.length);
    expected.forEach((target, i) => assert.ok(Math.abs(path.mean[i] - target) < 1e-10));
  }

  const predBase = econ.predictArdl(fit, { history: fcfHistory, drivers: baseDrivers, end: 8103 });
  const predDown = econ.predictArdl(fit, { history: fcfHistory, drivers: downDrivers, end: 8103 });
  assert.deepEqual(predBase.periods, [8102, 8103]);
  // Seasonal OLS on the supplied history, USD. Sub-cent rounding allowance.
  assert.ok(Math.abs(predBase.mean[1] - 6164987.4789035935) < 0.001);
  assert.ok(Math.abs(predDown.mean[1] - 1189106.002685687) < 0.001);

  const simSpec = {
    fit,
    history: fcfHistory,
    drivers: preDrivers,
    path: basePath,
    end: 8103,
    macro_innovations: null,
    simulation: { ...spec.simulation, retain_draws: true },
  };
  const simBase = econ.simulateArdl(simSpec);
  const simFar = econ.simulateArdl({ ...simSpec, path: farFit.paths[0] });
  const simDown = econ.simulateArdl({ ...simSpec, path: downPath });
  assert.equal(simBase.steps[1].distribution.draws.length, 199);
  assert.deepEqual(simFar, simBase);
  // NumPy PCG64 and a symmetric root of the driver correlation matrix, 199 paths.
  assert.ok(Math.abs(simBase.steps[1].p50 - 5416024.524688776) < 0.001);
  assert.ok(Math.abs(simDown.steps[1].p50 + 563156.6442756914) < 0.001);
});

test('combineForecasts computes inverse-MSE weights and empirical mixture quantiles', () => {
  const result = econ.combineForecasts({
    combination: { models: ['m1', 'm2'], method: 'inverse_mse', window: 2 },
    history: [
      { decision: 100, actual: 10, forecasts: [11, 13] },
      { decision: 200, actual: 8, forecasts: [9, 11] },
    ],
    current: [10, 5],
    draws: [
      [-1, 1],
      [3, 5],
    ],
    probabilities: [0.1, 0.5, 0.9],
  });
  assert.ok(Math.abs(result.fit.weights[0] - 0.9) < 1e-12);
  assert.ok(Math.abs(result.fit.weights[1] - 0.1) < 1e-12);
  assert.ok(Math.abs(result.point - 9.5) < 1e-12);
  assert.deepEqual(result.quantiles, [-1, 1, 1]);
  assert.ok(Math.abs(result.negative_frequency - 0.45) < 1e-12);
  for (const flag of [false, true]) {
    assert.throws(
      () =>
        econ.combineForecasts({
          combination: { models: ['m1', 'm2'], method: 'equal', window: 2, distribution: flag },
          history: [],
        }),
      /unknown field `distribution`/
    );
  }
});

test('Juniper borrower forecast keeps scenarios, guidance and published outcomes distinct', () => {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  const report = runQuarterlyBorrower(spec);
  // The Rust and Python tests expect the same counts.
  assert.equal(report.schedule.length, 51);
  assert.equal(report.forecasts.length, 408);
  const issued = {};
  for (const { model, value, reason } of report.forecasts) {
    assert.notEqual(value === null, reason === undefined);
    issued[model] = (issued[model] ?? 0) + (value === null ? 0 : 1);
  }
  assert.deepEqual(issued, {
    management: 39,
    seasonal: 51,
    supplied: 5,
    dynamic: 51,
    arima: 51,
    quantile: 50,
    equal: 39,
    inverse_mse: 7,
  });
  assert.deepEqual(report.first_errors_usd, { management: 6e6, seasonal: 8e6, supplied: 2e6 });
  assert.deepEqual(report.revised_errors_usd, { management: 7e6, seasonal: 9e6, supplied: 3e6 });
  assert.equal(report.guidance_change, -2e6);
  assert.equal(report.prescribed_weights.error.unattributed, 5.2e6);
  assert.equal(report.prescribed_weights.error.revision, 1e6);
  const dynamic = report.fcf_outlook_usd.filter((r) => r.model === 'dynamic' && r.horizon === 1);
  const base = dynamic.find((r) => r.scenario === 'base');
  const stressed = dynamic.find((r) => r.scenario === 'downside');
  // Compact report uses five driver periods and 49 PCG64 paths.
  // Independent NumPy seasonal ARDL, symmetric Gaussian root and four-quarter
  // residual blocks. Dollar tolerances are below one cent, frequencies exact.
  for (const [row, point, p10, p50, p90, negative] of [
    [
      base,
      6164987.4789035935,
      219528.03192863354,
      5621666.131112013,
      11648322.143045975,
      0.10204081632653061,
    ],
    [
      stressed,
      1189106.0026856866,
      -4195971.159487307,
      864983.0050045522,
      6367143.3634106675,
      0.46938775510204084,
    ],
  ]) {
    assert.ok(Math.abs(row.forecast - point) < 0.001);
    assert.ok(Math.abs(row.p10 - p10) < 0.001);
    assert.ok(Math.abs(row.p50 - p50) < 0.001);
    assert.ok(Math.abs(row.p90 - p90) < 0.001);
    assert.equal(row.negative_frequency, negative);
  }
  assert.deepEqual(
    report.q4_fcf_updates.map((r) => r.decision).filter((d) => d >= 20361),
    [20361, 20364, 20396, 20452, 20469]
  );
});
