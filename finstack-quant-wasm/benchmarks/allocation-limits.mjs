// One process, same equal-sleeve workload as the Python allocation_limits probe.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, { portfolio } from '../index.js';

const { memory } = await init({
  module_or_path: readFileSync(new URL('../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
const request = {
  scheme: 'equal',
  total_capital: '120000',
  capital_decimal_places: 0,
  strategies: Array.from({ length: 120000 }, (_, i) => ({ id: `s${i}` })),
};
const readings = [];
let restoredInput;
for (const stage of ['solve', 'restore', 'reject']) {
  if (stage === 'reject')
    for (let i = 120000; i < 125001; i++) request.strategies.push({ id: `s${i}` });
  const wire = stage === 'restore' ? restoredInput : JSON.stringify(request);
  const call =
    stage === 'restore' ? portfolio.validateWeightAllocationResult : portfolio.allocateWeights;
  const initial = memory.buffer.byteLength;
  const start = process.hrtime.bigint();
  let result;
  if (stage === 'reject')
    assert.throws(() => call(wire), { kind: 'validation', message: /allocation workspace bytes/ });
  else result = call(wire);
  readings.push({
    stage,
    input_bytes: Buffer.byteLength(wire),
    ns: Number(process.hrtime.bigint() - start),
    peak_rss_bytes: process.resourceUsage().maxRSS * 1024,
    initial_linear_bytes: initial,
    final_linear_bytes: memory.buffer.byteLength,
  });
  if (stage !== 'reject') {
    assert.deepEqual(result.source, request);
    assert.equal(result.allocations.length, 120000);
    for (const [i, row] of result.allocations.entries()) {
      assert.equal(row.id, request.strategies[i].id);
      assert.equal(row.weight, 8.333333333333334e-6);
      assert.equal(row.capital, '1');
    }
    if (stage === 'solve') restoredInput = JSON.stringify(result);
  }
}
process.stdout.write(JSON.stringify(readings));
