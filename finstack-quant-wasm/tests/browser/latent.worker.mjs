import init, { econ } from '../../index.js';
import { empiricalCases } from '../facade/econ_empirical.mjs';
import { checkStructuralWorker } from '../facade/econ_monetary.mjs';
import { checkVintages } from '../facade/econ_vintages.mjs';

try {
  const { memory } = await init();
  const start = performance.now();
  const result = {
    vintages: checkVintages(econ),
    structural: checkStructuralWorker(econ, memory),
  };
  empiricalCases.extendedModels(econ);
  empiricalCases.structuralFactors(econ);
  self.postMessage({ result, ms: performance.now() - start, bytes: memory.buffer.byteLength });
} catch (error) {
  self.postMessage({ error: error?.stack ?? String(error) });
}
