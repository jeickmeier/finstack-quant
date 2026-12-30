import { checkIoFiles } from './econ_io.mjs';
// Capture the successful public calls for the companion Python comparison.
// Invalid inputs stay in their host tests since JSON loses NaN and undefined.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';
import { investmentCases } from './econ_investment.mjs';
import { empiricalCallbacks } from './econ_empirical.mjs';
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
    if (Object.hasOwn(empiricalCallbacks, name)) {
      assert.equal(args[1], empiricalCallbacks[name]);
      args[1] = name;
    } else if (name === 'metricTest') {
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
await checkIoFiles(recorded, readFileSync);
for (const check of Object.values(econCases)) check(recorded);
for (const check of Object.values({ ...financeCases, ...investmentCases })) check(recorded);
const borrower = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
const full = process.argv.includes('--full');
const spec = JSON.parse(readFileSync(borrower, 'utf8'));
runQuarterlyBorrower(spec, full, recorded);

recorded.trialStdDev([
  [0.01, 0.02],
  [-0.02, 0.01],
  [0.03, -0.01],
  [0.01, 0.04],
]);

// Additional boundary cases on the promoted kernels: retain_draws invariance under
// a distant horizon restriction and monthly outage / covariance suppression.
const sep = spec.decisions.find((d) => d.id === '2025-09-30');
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

const { history: macroHistory, fcf: fcfHistory } = controls;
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

const periods = macroHistory.map(([p]) => p);
const x = macroHistory.map(([, row]) => row);
assert.deepEqual(
  fcfHistory.map(([p]) => p),
  periods
);
const y = fcfHistory.map(([, value]) => value);
const fit = recorded.ardl(x, y, periods, spec.targets.find((t) => t.name === 'fcf').dynamics);
assert.equal(baseVar.paths[0].first, 8102);
const simSpec = {
  fit,
  history: fcfHistory,
  drivers: macroHistory,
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
  min_errors: 50,
});
assert.deepEqual(short.means, sparse.means);
assert.equal(short.covariance, null);
assert.ok(short.reason);

// Reproduce the 24 R-checked forecasts in econ/tests/mixed_frequency.rs.
// The installed Python replay compares every returned monthly and quarterly field.
if (full) {
  const history = {
    series: [{ name: 's', aggregation: 'sum' }],
    releases: [
      { id: 'first', name: 's', month: 41, available: 100, value: 2.1 },
      { id: 'revised', name: 's', month: 41, available: 120, value: -0.2 },
    ],
    first_month: 0,
    last_month: 41,
    initial: [
      -0.5, -0.4, 0, 0.5, 0.8, 0.3, -0.2, -0.7, -0.6, -0.1, 0.35, 0.8, 0.85, 0.4, 0.1, -0.35, -0.85,
      -0.65, -0.1, 0.15, 0.65, 0.7, 0.4, -0.1, -0.6, -0.35, 0.1, 0.55, 0.7, 0.3, 0.25, -0.35, -0.45,
      -0.7, -0.1, 0.05, 0.4, 0.9, 0.35, 0.6,
    ],
    lags: 1,
    intercept: false,
    horizon: 12,
    seed: 74,
    draws: 2048,
    burn_in: 128,
    retain_draws: false,
  };
  const minnesota = {
    own_lag: [0.45],
    scales: [0.5],
    tightness: 0.15,
    decay: 1.0,
    sum_of_coefficients: null,
    co_persistence: null,
    cross: null,
  };
  for (const cross of [null, 0.4]) {
    for (const [cutoff, source] of [
      [90, null],
      [100, 'first'],
      [120, 'revised'],
    ]) {
      for (const month of [44, 47, 50, 53]) {
        const fit = recorded.mixedVar({
          ...history,
          cutoff,
          parameters: { minnesota: { ...minnesota, cross } },
          target: { name: 's', month },
        });
        assert.equal(fit.source_ids[41], source);
        assert.equal(fit.nowcast.target.month, month);
      }
    }
  }
}

process.stdout.write(
  JSON.stringify(calls, (_, value) => (ArrayBuffer.isView(value) ? Array.from(value) : value))
);
