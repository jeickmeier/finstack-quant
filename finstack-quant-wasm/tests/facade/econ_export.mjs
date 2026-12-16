// Capture the successful public calls for the companion Python comparison.
// Invalid inputs stay in their host tests since JSON loses NaN and undefined.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';
import { investmentCases } from './econ_investment.mjs';
import { econCases, mean } from './econ_cases.mjs';
import { financeCases, jointMean, jointScalar } from './econ_finance.mjs';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });

const calls = [];
const recorded = { ...econ };
for (const [name, operation] of Object.entries(econ)) {
  if (typeof operation !== 'function') continue;
  recorded[name] = (...args) => {
    const result = operation(...args);
    // Functions do not survive structuredClone. Replay only the known statistics.
    if (name === 'metricTest') {
      assert.equal(args[2], mean);
      args[2] = 'mean';
    } else if (name === 'jointMetricTest') {
      assert.ok(args[1] === jointMean || args[1] === jointScalar);
      args[1] = args[1] === jointMean ? 'joint_mean' : 'joint_scalar';
    }
    // Later cases may change the same spec to exercise a boundary condition.
    calls.push(structuredClone({ name, args, result }));
    return result;
  };
}
for (const check of Object.values(econCases)) check(recorded);
for (const check of Object.values({ ...financeCases, ...investmentCases })) check(recorded);
const borrower = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
const full = process.argv.includes('--full');
const spec = JSON.parse(readFileSync(borrower, 'utf8'));
runQuarterlyBorrower(spec, full, recorded);

// Additional boundary cases on the promoted kernels: retain_draws invariance under
// a distant horizon restriction and monthly outage / covariance suppression.
const sep = spec.decisions.find((d) => d.id === '2025-09-30');
const macroNames = ['output', 'cost', 'rate'];
const latestMacro = new Map();
for (const r of spec.releases) {
  if (r.entity !== 'macro' || r.period > sep.origin - 1 || r.available > sep.cutoff) continue;
  const col = macroNames.indexOf(r.name);
  if (col < 0) continue;
  const key = `${r.period}:${col}`;
  const prev = latestMacro.get(key);
  if (!prev || r.available > prev.available || (r.available === prev.available && r.id > prev.id)) {
    latestMacro.set(key, r);
  }
}
const macroByPeriod = new Map();
for (const r of latestMacro.values()) {
  const row = macroByPeriod.get(r.period) ?? [null, null, null];
  row[macroNames.indexOf(r.name)] = r.value;
  macroByPeriod.set(r.period, row);
}
const macroHistory = [...macroByPeriod.entries()]
  .sort((a, b) => a[0] - b[0])
  .filter(([, row]) => row.every((v) => v !== null));

const bridge = recorded.nowcast({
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
const cvarSpec = {
  names: macroNames,
  history: macroHistory,
  initial: { mean: bridge.means.map(Number), covariance: bridge.covariance },
  current: sep.origin,
  end: 8103,
  max_lags: spec.max_lags,
  scenarios: [],
};
const baseVar = recorded.conditionalVar(cvarSpec);
const farVar = recorded.conditionalVar({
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

const latestFcf = new Map();
for (const r of spec.releases) {
  if (
    r.entity !== 'Juniper Packaging' ||
    r.name !== 'fcf' ||
    r.period > macroHistory.at(-1)[0] ||
    r.available > sep.cutoff
  ) {
    continue;
  }
  const prev = latestFcf.get(r.period);
  if (!prev || r.available > prev.available || (r.available === prev.available && r.id > prev.id)) {
    latestFcf.set(r.period, r);
  }
}
const periods = macroHistory.map(([p]) => p);
const x = macroHistory.map(([, row]) => row);
const y = periods.map((p) => latestFcf.get(p)?.value ?? null);
const fit = recorded.ardl(x, y, periods, spec.targets.find((t) => t.name === 'fcf').dynamics);
const fcfHistory = periods.filter((p) => latestFcf.has(p)).map((p) => [p, latestFcf.get(p).value]);
const preDrivers = macroHistory.filter(([p]) => p < baseVar.paths[0].first);
const simSpec = {
  fit,
  history: fcfHistory,
  drivers: preDrivers,
  path: baseVar.paths[0],
  end: 8103,
  macro_innovations: null,
  simulation: { ...spec.simulation, retain_draws: true },
};
const baseSim = recorded.simulateArdl(simSpec);
assert.equal(baseSim.steps[1].distribution.draws.length, 199);
assert.deepEqual(recorded.simulateArdl({ ...simSpec, path: farVar.paths[0] }), baseSim);

const sparse = recorded.nowcast({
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
const short = recorded.nowcast({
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
assert.deepEqual(short.means, sparse.means);
assert.equal(short.covariance, null);
assert.ok(short.reason);

process.stdout.write(
  JSON.stringify(calls, (_, value) => (ArrayBuffer.isView(value) ? Array.from(value) : value))
);
