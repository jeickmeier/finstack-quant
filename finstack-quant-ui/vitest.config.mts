import { defineConfig, configDefaults } from "vitest/config";
import { fileURLToPath } from "node:url";
import { availableParallelism } from "node:os";
import tsconfig from "./tsconfig.json" with { type: "json" };
import { budget } from "./tests/shared/budget.ts";

const alias = Object.entries(tsconfig.compilerOptions.paths).map(
  ([key, [target]]) => ({
    find: key.endsWith("/*") ? key.slice(0, -2) : key,
    replacement: fileURLToPath(
      new URL(`./${target.replace(/\/\*$/, "")}`, import.meta.url),
    ),
  }),
);

const cpus = availableParallelism();
const maxWorkers = process.env.CI
  ? Math.max(1, Math.min(4, Math.floor(cpus / 2)))
  : Math.max(1, Math.min(cpus, 8));

export default defineConfig({
  // Standalone `ui-test` scales with `availableParallelism()` up to a memory-safe cap;
  // hosted CI caps workers further, and `scripts/check.mjs` passes `--maxWorkers`
  // when running Vitest concurrently with other gate branches.
  // Keep `pool: "forks"`: Node 24 V8 hits `ThreadIsolation::UnregisterWasmAllocation`
  // SIGTRAP (exit 133) and ~2x RSS when many `worker_threads` repeatedly load/GC WASM.
  test: {
    pool: "forks",
    maxWorkers,
    testTimeout: budget(5000),
    hookTimeout: budget(10000),
    setupFiles: ["./tests/shared/setup.ts"],
    globalSetup: ["./tests/shared/worker/build.ts"],
    exclude: [...configDefaults.exclude, "tests/e2e/**"],
  },
  resolve: { alias },
});
