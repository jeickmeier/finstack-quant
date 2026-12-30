/** Goldens for the `models` namespaces: credit, rates, volatility, options and liquidity. */
import { test } from 'node:test';
import init from '../../finstack-quant-wasm/index.js';
import {
  CASES,
  assertSelected,
  plain,
} from '../../finstack-quant-wasm/tests/facade/models_cases.mjs';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

for (const file of ['models_independent', 'models_credit_independent']) {
  for (const [name, { source, abs_tol, expected }] of Object.entries(load(`models/${file}.json`))) {
    test(name, () => {
      assertSelected(plain(CASES[name]()), expected, abs_tol, `${name} (${source})`);
    });
  }
}
