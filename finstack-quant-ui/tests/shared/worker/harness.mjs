import { readFileSync } from "node:fs";
import { Worker } from "node:worker_threads";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { inject } from "vitest";
import { wrap, releaseProxy } from "comlink";
import nodeEndpoint from "comlink/dist/esm/node-adapter.mjs";

const root = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../..",
);
const defaultFacadePath = path.resolve(root, "../finstack-quant-wasm/index.js");
const defaultWasmPath = path.resolve(
  root,
  "../finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm",
);

/** Compiled `WebAssembly.Module` instances keyed by resolved `.wasm` path. */
const wasmModules = new Map();

function getWasmModule(wasmPath) {
  const cached = wasmModules.get(wasmPath);
  if (cached) return cached;
  if (wasmPath === defaultWasmPath) {
    try {
      const provided = inject("wasmModule");
      if (provided instanceof WebAssembly.Module) {
        wasmModules.set(wasmPath, provided);
        return provided;
      }
    } catch {
      // Outside Vitest threads globalSetup (e.g. mocked `inject` or `--pool=forks`),
      // compile once per process/thread below.
    }
  }
  const compiled = new WebAssembly.Module(readFileSync(wasmPath));
  wasmModules.set(wasmPath, compiled);
  return compiled;
}

function workerExecArgv() {
  const filtered = [];
  for (let i = 0; i < process.execArgv.length; i += 1) {
    const arg = process.execArgv[i];
    if (arg === "--input-type") {
      i += 1;
      continue;
    }
    if (arg.startsWith("--input-type=")) continue;
    filtered.push(arg);
  }
  return filtered;
}

/** Production Comlink service in a real worker, over the published facade initialized from a shared WebAssembly.Module. */
export async function startWorker({
  fail = false,
  failMarketSerialization = false,
} = {}) {
  const wasmPath = defaultWasmPath;
  const worker = new Worker(inject("workerBundle"), {
    execArgv: workerExecArgv(),
    workerData: {
      fail,
      failMarketSerialization,
      facadePath: defaultFacadePath,
      wasmPath,
      wasmModule: fail ? undefined : getWasmModule(wasmPath),
    },
  });
  const proxy = wrap(nodeEndpoint(worker));
  try {
    const initialized = await Promise.race([
      proxy.initialize(),
      new Promise((_, reject) => worker.once("error", reject)),
    ]);
    if (!initialized.ok && !fail) throw new Error(initialized.error.message);
    return { proxy, worker, close };
  } catch (error) {
    await close();
    throw error;
  }
  async function close() {
    proxy[releaseProxy]();
    await worker.terminate();
  }
}
