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
// Compare all rows, including simulated tails under the conditional macro path.
const borrower = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
const full = process.argv.includes('--full');
const start = calls.length;
runQuarterlyBorrower(JSON.parse(readFileSync(borrower, 'utf8')), full, recorded);
if (full) {
  const {
    args: [input],
    result,
  } = calls[start];
  const decisions = input.decisions.filter((d) => d.id === '2025-09-30');
  const day = decisions[0].decision;
  const prior = Map.groupBy(result.rows, (r) => r.point.schedule_id);
  const archive = result.schedule
    .filter((s) => s.decision < day)
    .map((schedule) => ({
      schedule,
      forecasts: prior.get(schedule.id).map((r) => r.point),
    }));
  const isolated = recorded.forecast({ ...input, decisions, archive });
  assert.deepEqual(
    isolated.rows,
    result.rows.filter((r) => r.decision === day)
  );
}
// The same replay supplies a paired scenario control and the independent
// bridge controls in tests/golden/bridge.R. Record every successful call so
// Python compares the draws, masks and unsupported fields as well.
const spec = JSON.parse(readFileSync(borrower, 'utf8'));
spec.decisions = spec.decisions.filter((d) => d.id === '2025-09-30');
spec.decisions[0].horizons = [1];
spec.targets = spec.targets.filter((t) => t.name === 'fcf');
spec.models = ['dynamic'];
spec.combinations = [];
spec.scenarios = [];
spec.simulation.retain_draws = true;
const base = recorded.forecast(spec);
assert.equal(base.rows[0].distribution.draws.length, 199);
spec.scenarios.push({
  name: 'far',
  restrictions: [
    { driver: 'output', horizon: 12, value: -0.02, unit: 'decimal', relative: true, variance: 0 },
  ],
});
assert.deepEqual(recorded.forecast(spec).rows[0], base.rows[0]);

spec.scenarios = [];
spec.simulation = null;
spec.nowcast.monthly = spec.nowcast.monthly.filter((r) => r.period !== 8102);
const sparse = recorded.forecast(spec).decisions[0].nowcast;
assert.equal(sparse.errors, 49);
assert.ok(Math.abs(sparse.covariance[0] - 2.7729246988785e-4) < 1e-14);
spec.nowcast.min_errors = sparse.errors + 1;
const short = recorded.forecast(spec).decisions[0];
assert.deepEqual(short.nowcast.means, sparse.means);
assert.equal(short.nowcast.covariance, null);
assert.ok(short.nowcast.reason);
assert.deepEqual(short.paths, []);

process.stdout.write(
  JSON.stringify(calls, (_, value) => (ArrayBuffer.isView(value) ? Array.from(value) : value))
);
