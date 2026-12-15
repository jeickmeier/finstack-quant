import { readFileSync } from 'node:fs';
import init from 'finstack-quant-wasm';
import { financeResearch } from './finance-research.ts';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });
const fixture = new URL(
  '../../finstack-quant/econ/examples/finance_research.json',
  import.meta.url
);
const study = financeResearch(JSON.parse(readFileSync(fixture, 'utf8')));
process.stdout.write(`${JSON.stringify(study, null, 2)}\n`);
