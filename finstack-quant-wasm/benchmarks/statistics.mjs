// Public facade calls on the same independent worksheets as TestStatisticsTransport.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, { features, portfolio } from '../index.js';
import { measureCheckedBatches } from './ccm-measure.mjs';

const { memory } = await init({
  module_or_path: readFileSync(new URL('../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const worksheet = (path) =>
  JSON.parse(readFileSync(new URL(`../../finstack-quant/${path}`, import.meta.url), 'utf8'));
const rows = [];
function measure(id, operation, validate, bytes) {
  const initial = memory.buffer.byteLength;
  const result = measureCheckedBatches({
    operation,
    validate,
    snapshot: () => null,
    batchSize: 1,
    samples: 10,
    warmupSamples: 2,
  });
  rows.push({
    id,
    input_json_bytes: bytes,
    initial_linear_bytes: initial,
    final_linear_bytes: memory.buffer.byteLength,
    process_peak_rss_kib: process.resourceUsage().maxRSS,
    milliseconds: result.samples,
  });
}

for (const [name, expected] of Object.entries(
  worksheet('portfolio/tests/fixtures/allocation_cases.json')
)) {
  const request = expected.request;
  const check = (result) => {
    assert.deepEqual(result.source, request);
    const entries = result.allocations;
    assert.deepEqual(
      entries.map((a) => a.capital),
      expected.capital
    );
    expected.weights.forEach((value, i) => {
      assert.ok(Math.abs(entries[i].weight - value) <= expected.weight_tolerance);
    });
    if (expected.volatility)
      assert.deepEqual(
        entries.map((a) => a.volatility),
        expected.volatility
      );
    if ('sweeps' in expected) assert.equal(result.diagnostics.risk_budget.sweeps, expected.sweeps);
    if (expected.residuals) {
      assert.deepEqual(
        entries.map((a) => a.risk_contribution_residual),
        expected.residuals
      );
      assert.equal(result.diagnostics.risk_budget.max_relative_error, expected.max_relative_error);
    }
  };
  measure(
    `solve/${name}`,
    () => portfolio.allocateWeights(request),
    check,
    Buffer.byteLength(JSON.stringify(request))
  );
  const wire = JSON.stringify(portfolio.allocateWeights(request));
  measure(
    `restore/${name}`,
    () => portfolio.validateWeightAllocationResult(wire),
    check,
    Buffer.byteLength(wire)
  );
}

const panel = worksheet('features/tests/data/panel_transport.json');
for (const days of [252, 504]) {
  const repeat = (column) => Array(days).fill(column).flat();
  const spec = {
    values: repeat(panel.values),
    time_key: Array.from({ length: days }, (_, i) => panel.values.map(() => String(i))).flat(),
    operations: panel.operations,
  };
  const rank = repeat(panel.rank);
  const weights = repeat(panel.weights);
  measure(
    `rank_panel/${days}`,
    () => features.transformPanel(spec),
    ({ columns }) => {
      assert.deepEqual(
        columns.map((c) => c.name),
        ['rank', 'weights']
      );
      assert.deepEqual(columns[0].values, rank);
      assert.equal(columns[1].values.length, weights.length);
      weights.forEach((target, i) => {
        const actual = columns[1].values[i];
        if (target === null || target === 0) assert.equal(actual, target);
        else assert.ok(Math.abs(actual - target) <= 2e-15 * Math.abs(target));
      });
    },
    Buffer.byteLength(JSON.stringify(spec))
  );
}
process.stdout.write(JSON.stringify({ node: process.version, rows }));
