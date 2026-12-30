// The same web assembly and study as tests/browser/latent.worker.mjs.
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { Worker, isMainThread, parentPort } from 'node:worker_threads';
import init, { econ } from '../../index.js';
import { empiricalCases } from './econ_empirical.mjs';
import { checkStructuralWorker } from './econ_monetary.mjs';
import { checkVintages } from './econ_vintages.mjs';

async function replay() {
  const worker = new Worker(new URL(import.meta.url));
  try {
    const [result] = await once(worker, 'message');
    return result;
  } finally {
    await worker.terminate();
  }
}

if (isMainThread) {
  test('econ: worker scheduling preserves monetary paths, particle fits and vintages', async () => {
    const serial = await replay();
    const parallel = await Promise.all([replay(), replay()]);
    for (const actual of parallel) assert.deepEqual(actual, serial);
  });
} else {
  const { memory } = await init({
    module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
  });
  const result = {
    vintages: checkVintages(econ),
    structural: checkStructuralWorker(econ, memory),
  };
  empiricalCases.extendedModels(econ);
  empiricalCases.structuralFactors(econ);
  const spec = econ.schema.get('simulation_smoother_spec.schema.json').examples[0];
  const before = memory.buffer.byteLength;
  assert.throws(
    () =>
      econ.simulationSmoother({
        ...spec,
        sampling: { ...spec.sampling, draws: 100_000_000, retain: true },
      }),
    { kind: 'validation' }
  );
  assert.equal(memory.buffer.byteLength, before);
  parentPort.postMessage(result);
}
