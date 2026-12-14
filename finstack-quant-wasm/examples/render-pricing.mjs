import { readFileSync } from 'node:fs';
import init from 'finstack-quant-wasm';
import { pricingReport } from './pricing-capture.ts';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });
process.stdout.write(pricingReport());
