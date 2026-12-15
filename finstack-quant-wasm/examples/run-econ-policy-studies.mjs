import { readFileSync } from 'node:fs';
import init from 'finstack-quant-wasm';

// Node needs the local binary before the TypeScript study can call the facade.
const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });
const { results } = await import('./econ-policy-studies.ts');
process.stdout.write(`${JSON.stringify(results, null, 2)}\n`);
