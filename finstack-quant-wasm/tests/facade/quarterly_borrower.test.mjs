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

function visibleMacroRows(releases, maxPeriod, cutoff) {
  const latest = new Map();
  for (const r of releases) {
    if (r.entity !== 'macro' || r.period > maxPeriod || r.available > cutoff) continue;
    const col = macroNames.indexOf(r.name);
    if (col < 0) continue;
    const key = `${r.period}:${col}`;
    const prev = latest.get(key);
    if (
      !prev ||
      r.available > prev.available ||
      (r.available === prev.available && r.id > prev.id)
    ) {
      latest.set(key, r);
    }
  }
  const byPeriod = new Map();
  for (const r of latest.values()) {
    const row = byPeriod.get(r.period) ?? [null, null, null];
    row[macroNames.indexOf(r.name)] = r.value;
    byPeriod.set(r.period, row);
  }
  return [...byPeriod.entries()]
    .sort((a, b) => a[0] - b[0])
    .filter(([, row]) => row.every((v) => v !== null));
}

function visibleSeries(releases, entity, name, maxPeriod, cutoff) {
  const latest = new Map();
  for (const r of releases) {
    if (r.entity !== entity || r.name !== name || r.period > maxPeriod || r.available > cutoff) {
      continue;
    }
    const prev = latest.get(r.period);
    if (
      !prev ||
      r.available > prev.available ||
      (r.available === prev.available && r.id > prev.id)
    ) {
      latest.set(r.period, r);
    }
  }
  return new Map([...latest.entries()].sort((a, b) => a[0] - b[0]).map(([p, r]) => [p, r.value]));
}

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
  const u = updated.rows.find((r) => r.update !== null).update;
  assert.ok(Math.abs(u.revision + u.news + u.refit - (u.current - u.prior)) < 1e-10);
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
  const macroHistory = visibleMacroRows(spec.releases, sep.origin - 1, sep.cutoff);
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
  const fcfMap = visibleSeries(
    spec.releases,
    'Juniper Packaging',
    'fcf',
    periods.at(-1),
    sep.cutoff
  );
  const y = periods.map((p) => fcfMap.get(p) ?? null);
  const fcfSpec = spec.targets.find((t) => t.name === 'fcf').dynamics;
  const fit = econ.ardl(x, y, periods, fcfSpec);
  const fcfHistory = periods.filter((p) => fcfMap.has(p)).map((p) => [p, fcfMap.get(p)]);

  const basePath = varFit.paths[0];
  const k = macroNames.length;
  const preDrivers = macroHistory.filter(([p]) => p < basePath.first);
  const baseDrivers = [
    ...preDrivers,
    ...[0, 1].map((s) => [basePath.first + s, basePath.mean.slice(s * k, (s + 1) * k)]),
  ];
  const downPath = varFit.paths[1];
  const downDrivers = [
    ...preDrivers,
    ...[0, 1].map((s) => [downPath.first + s, downPath.mean.slice(s * k, (s + 1) * k)]),
  ];

  const predBase = econ.predictArdl(fit, { history: fcfHistory, drivers: baseDrivers, end: 8103 });
  const predDown = econ.predictArdl(fit, { history: fcfHistory, drivers: downDrivers, end: 8103 });
  assert.deepEqual(predBase.periods, [8102, 8103]);
  assert.ok(predBase.mean[1] > predDown.mean[1]);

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
  assert.ok(simBase.steps[1].p50 > simDown.steps[1].p50);
});

test('combineForecasts computes inverse-MSE weights and empirical mixture quantiles', () => {
  const result = econ.combineForecasts({
    combination: { models: ['m1', 'm2'], method: 'inverse_mse', window: 2, distribution: true },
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
});

test('Juniper borrower forecast keeps scenarios, guidance and published outcomes distinct', () => {
  const spec = JSON.parse(readFileSync(fixture, 'utf8'));
  const report = runQuarterlyBorrower(spec);
  assert.deepEqual(report.first_errors_usd, { management: 6e6, seasonal: 8e6, supplied: 2e6 });
  assert.deepEqual(report.revised_errors_usd, { management: 7e6, seasonal: 9e6, supplied: 3e6 });
  assert.equal(report.guidance_change, -2e6);
  assert.equal(report.prescribed_weights.error.unattributed, 5.2e6);
  assert.equal(report.prescribed_weights.error.revision, 1e6);
  const dynamic = report.fcf_outlook_usd.filter((r) => r.model === 'dynamic' && r.horizon === 1);
  const base = dynamic.find((r) => r.scenario === 'base');
  const stressed = dynamic.find((r) => r.scenario === 'downside');
  assert.ok(Number.isFinite(base.forecast));
  assert.ok(Number.isFinite(stressed.forecast));
  assert.equal(stressed.change_from_base, stressed.forecast - base.forecast);
  assert.ok(Number.isFinite(base.p10) && base.p10 <= base.p50 && base.p50 <= base.p90);
  assert.ok(base.negative_frequency >= 0 && base.negative_frequency <= 1);
  assert.deepEqual(
    report.q4_fcf_updates.map((r) => r.decision).filter((d) => d >= 20361),
    [20361, 20364, 20396, 20452, 20469]
  );
});
