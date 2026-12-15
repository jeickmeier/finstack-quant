// Capture the successful public calls for the companion Python comparison.
// Invalid inputs stay in their host tests since JSON loses NaN and undefined.
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';
import { runQuarterlyBorrower } from '../../examples/quarterly-borrower.mjs';
import { econCases } from './econ_cases.mjs';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });

const calls = [];
const recorded = { ...econ };
for (const [name, operation] of Object.entries(econ)) {
  if (typeof operation !== 'function') continue;
  recorded[name] = (...args) => {
    const result = operation(...args);
    // Later cases may change the same spec to exercise a boundary condition.
    calls.push(structuredClone({ name, args, result }));
    return result;
  };
}
for (const check of Object.values(econCases)) check(recorded);
// Compare all rows, including simulated tails under the conditional macro path.
const borrower = new URL(
  '../../../finstack-quant/econ/examples/quarterly_borrower.json',
  import.meta.url
);
runQuarterlyBorrower(
  JSON.parse(readFileSync(borrower, 'utf8')),
  process.argv.includes('--full'),
  recorded
);
process.stdout.write(
  JSON.stringify(calls, (_, value) => (ArrayBuffer.isView(value) ? Array.from(value) : value))
);
