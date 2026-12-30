/** Location and loading of the shared golden fixtures. */
import { readFileSync } from 'node:fs';

const DATA = new URL('../data/', import.meta.url);

/**
 * Return the parsed JSON fixture at `goldens/data/<relative>`.
 *
 * @param {string} relative
 */
export function load(relative) {
  return JSON.parse(readFileSync(new URL(relative, DATA), 'utf8'));
}

/** Bytes of the built web module, for the facade's `init`. */
export const wasmModule = () =>
  readFileSync(
    new URL('../../finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm', import.meta.url)
  );
