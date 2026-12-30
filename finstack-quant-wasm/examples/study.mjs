// Exchange one archive request with the installed web package in Node.
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';

const url = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(url)) });
const request = JSON.parse(readFileSync(0, 'utf8'));
process.stdout.write(JSON.stringify(econ.studyArchive(request)));
