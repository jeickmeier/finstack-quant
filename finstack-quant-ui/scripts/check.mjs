import { spawn } from "node:child_process";
import { availableParallelism, totalmem } from "node:os";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

// `npm run check`: the registry gate. The checks only read the package, so
// independent ones run concurrently within a CPU/RAM concurrency budget:
// the quick static checks in order, the native fixture check, the type check
// and the Vitest suite. Each branch's output prints when it finishes; every
// branch runs to completion so one run reports every failure.
const root = fileURLToPath(new URL("..", import.meta.url));
const node = (script, ...args) => [process.execPath, script, ...args];
const bin = (name, ...args) => [`node_modules/.bin/${name}`, ...args];

function budgetConcurrency() {
  const cpus = availableParallelism();
  const ramGiB = totalmem() / 1024 ** 3;
  const ci = Boolean(process.env.CI);
  // Hosted CI (4 vCPU / 7 GiB RAM) and small hosts run at most two branches
  // concurrently so Vitest, fixtures, gen.mjs and tsc do not thrash CPU or swap.
  if (ci || cpus <= 4 || ramGiB < 12) {
    const half = Math.max(1, Math.floor(cpus / 2));
    const maxBranches = cpus <= 1 ? 1 : 2;
    const cap = ci ? 2 : 4;
    const workers = Math.max(1, Math.min(cap, half));
    return {
      maxBranches,
      vitestWorkers: workers,
      fixtureWorkers: workers,
      genWorkers: workers,
    };
  }
  // Larger local workstations have enough cores and RAM for all four branches.
  const usable = Math.min(cpus, Math.max(2, Math.floor(ramGiB / 2)));
  const pool = Math.max(2, usable - 1); // 1 core reserved for tsc
  const vitestWorkers = Math.max(2, Math.min(8, Math.ceil(pool * 0.5)));
  const fixtureWorkers = Math.max(2, Math.min(6, Math.floor(pool * 0.3)));
  const genWorkers = Math.max(
    1,
    Math.min(4, Math.max(1, pool - vitestWorkers - fixtureWorkers)),
  );
  return { maxBranches: 4, vitestWorkers, fixtureWorkers, genWorkers };
}

const budget = budgetConcurrency();
const childEnv = {
  ...process.env,
  FQ_UI_FIXTURE_WORKERS: String(budget.fixtureWorkers),
  FQ_UI_GEN_WORKERS: String(budget.genWorkers),
};

const branches = [
  [
    "vitest",
    [bin("vitest", "run", "--maxWorkers", String(budget.vitestWorkers))],
  ],
  ["fixtures", [node("scripts/run-fixtures.mjs", "--check")]],
  [
    "static",
    [
      node("scripts/run-generators.mjs", "--check"),
      bin(
        "prettier",
        "--check",
        "--cache",
        "--cache-location",
        "node_modules/.cache/prettier/.prettiercache",
        "--cache-strategy",
        "content",
        ".",
      ),
      node("scripts/check-tokens.mjs"),
      node("scripts/check-no-arithmetic.mjs"),
      node("scripts/check-registry.mjs"),
      node("scripts/check-worker.mjs"),
    ],
  ],
  ["typecheck", [bin("tsc", "--noEmit")]],
];

/** Run one command, buffering its output; resolves to its exit status. */
function run([command, ...args], output) {
  return new Promise((resolve) => {
    output.push(Buffer.from(`$ ${[command, ...args].join(" ")}\n`));
    const child = spawn(command, args, {
      cwd: root,
      env: childEnv,
      stdio: ["ignore", "pipe", "pipe"],
    });
    child.stdout.on("data", (chunk) => output.push(chunk));
    child.stderr.on("data", (chunk) => output.push(chunk));
    child.once("error", (error) => {
      output.push(Buffer.from(`${error.message}\n`));
      resolve(1);
    });
    child.once("close", (code) => resolve(code ?? 1));
  });
}

const failed = [];
const queue = [...branches];

async function runNextBranch() {
  while (queue.length > 0) {
    const [name, commands] = queue.shift();
    const started = performance.now();
    const output = [];
    let status = 0;
    for (const command of commands) {
      status = await run(command, output);
      if (status !== 0) break;
    }
    const seconds = ((performance.now() - started) / 1000).toFixed(2);
    process.stdout.write(`── ${name} (${seconds}s)\n${Buffer.concat(output)}`);
    if (status !== 0) {
      console.error(`── ${name} failed (exit ${status}).`);
      failed.push(name);
    }
  }
}

await Promise.all(
  Array.from({ length: Math.min(budget.maxBranches, branches.length) }, () =>
    runNextBranch(),
  ),
);
if (failed.length) process.exit(1);
