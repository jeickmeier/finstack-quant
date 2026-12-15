import init from '../../index.js';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';

self.addEventListener('message', async ({ data }) => {
  try {
    const { memory } = await init();
    const started = performance.now();
    const report = runQuarterlyBorrower(data.spec, data.full);
    self.postMessage({
      status: 'passed',
      result: {
        elapsed_ms: performance.now() - started,
        wasm_linear_memory_bytes: memory.buffer.byteLength,
        ...report,
      },
    });
  } catch (error) {
    self.postMessage({ status: 'failed', error: error?.stack ?? String(error) });
  }
});
