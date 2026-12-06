import { availableParallelism } from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  isMainThread,
  parentPort,
  Worker,
  workerData,
} from "node:worker_threads";
import { setGenerator } from "./fixture-output.mjs";
import { requireWasm } from "./require-wasm.mjs";

// Regenerates (or, with --check, verifies) every native fixture the tests and
// the gallery pin. A small persistent worker_threads pool loads `pkg-node` once
// per worker thread instead of compiling WASM 40 times across child processes.
// Under --check the order does not matter (every generator reads committed
// files), so DAG edges are bypassed; write mode enforces every generator's
// upstream dependencies and runs gen-gallery last.
const packageRoot = fileURLToPath(new URL("..", import.meta.url));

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

if (!isMainThread && workerData?.finstackUiFixtureWorker === true) {
  const origOut = process.stdout.write.bind(process.stdout);
  const origErr = process.stderr.write.bind(process.stderr);

  parentPort.on("message", async ({ script }) => {
    const chunks = [];
    const capture = (chunk, encoding, callback) => {
      const cb = typeof encoding === "function" ? encoding : callback;
      const enc = typeof encoding === "string" ? encoding : "utf8";
      chunks.push(
        chunk instanceof Uint8Array
          ? Buffer.from(chunk.buffer, chunk.byteOffset, chunk.byteLength)
          : Buffer.from(String(chunk), enc),
      );
      if (typeof cb === "function") cb();
      return true;
    };
    process.stdout.write = capture;
    process.stderr.write = capture;
    setGenerator(script);
    process.exitCode = 0;
    let ok = true;
    let reason = "exit 0";
    try {
      await import(pathToFileURL(path.resolve(packageRoot, script)).href);
      if (process.exitCode && process.exitCode !== 0) {
        ok = false;
        reason = `exit ${process.exitCode}`;
      }
    } catch (error) {
      ok = false;
      reason = error?.message ? `error: ${error.message}` : "exit 1";
      chunks.push(Buffer.from(`${error?.stack ?? String(error)}\n`));
    } finally {
      process.exitCode = 0;
      setGenerator(null);
      process.stdout.write = origOut;
      process.stderr.write = origErr;
    }
    parentPort.postMessage({
      script,
      ok,
      reason,
      output: Buffer.concat(chunks).toString("utf8"),
    });
  });
} else {
  const checking = process.argv.includes("--check");
  requireWasm(["pkg-node"]);

  const results = "tests/valuations/results/generate.mjs";
  const portfolioMargin = "tests/portfolio/margin/generate.mjs";
  const workbench = "tests/portfolio/workbench/generate.mjs";
  const application = "tests/scenarios/application/generate.mjs";
  const curves = "tests/core/curves/generate.mjs";
  const marketBrowser = "tests/core/market-browser/generate.mjs";
  const calibration = "tests/calibration/generate.mjs";
  const statements = "tests/statements/generate.mjs";
  const generators = new Map([
    [results, []],
    ["tests/portfolio/generate.mjs", []],
    [portfolioMargin, []],
    [workbench, [portfolioMargin]],
    ["tests/portfolio/exposures/generate.mjs", [workbench]],
    [application, [results]],
    ["tests/portfolio/attribution/generate.mjs", [workbench, application]],
    ["tests/portfolio/returns/generate.mjs", []],
    ["tests/portfolio/brinson/generate.mjs", []],
    ["tests/scenarios/horizon/generate.mjs", [results]],
    ["tests/scenarios/templates/generate.mjs", [results]],
    ["tests/attribution/generate.mjs", [results, application]],
    ["tests/valuations/cashflows/generate.mjs", [results]],
    ["tests/valuations/details/generate.mjs", [results]],
    ["tests/valuations/loan-yield/generate.mjs", []],
    ["tests/valuations/bond-credit/generate.mjs", []],
    ["tests/valuations/convertible/generate.mjs", []],
    ["tests/valuations/workout-ladder/generate.mjs", []],
    ["tests/valuations/quote-converter/generate.mjs", []],
    [curves, []],
    [calibration, []],
    [marketBrowser, [curves, calibration]],
    ["tests/core/curve-query/generate.mjs", [marketBrowser]],
    ["tests/core/cubes/generate.mjs", []],
    ["tests/valuations/scenario-table/generate.mjs", []],
    [statements, []],
    ["tests/statements/wacc/generate.mjs", []],
    ["tests/statements/normalization/generate.mjs", [statements]],
    ["tests/statements/capital-structure/generate.mjs", []],
    ["tests/statements/relative-value/generate.mjs", []],
    ["tests/statements/export/generate.mjs", [statements]],
    ["tests/covenants/generate.mjs", [statements]],
    ["tests/analytics/generate.mjs", []],
    ["tests/analytics/correlation/generate.mjs", []],
    ["tests/models/credit/generate.mjs", []],
    ["tests/models/risk/generate.mjs", []],
    ["tests/models/options/generate.mjs", []],
    ["tests/models/liability-management/generate.mjs", []],
    ["tests/models/recovery/generate.mjs", []],
    ["tests/margin/generate.mjs", []],
  ]);
  generators.set("scripts/gen-gallery.mjs", [...generators.keys()]);

  const checkPriority = [
    "scripts/gen-gallery.mjs",
    "tests/valuations/scenario-table/generate.mjs",
    statements,
    calibration,
    "tests/analytics/generate.mjs",
  ];
  const orderedEntries = checking
    ? [
        ...checkPriority
          .filter((script) => generators.has(script))
          .map((script) => [script, generators.get(script)]),
        ...[...generators].filter(
          ([script]) => !checkPriority.includes(script),
        ),
      ]
    : [...generators];

  const pending = new Map(
    orderedEntries.map(([script, after]) => [script, checking ? [] : after]),
  );

  const rawWorkers = process.env.FQ_UI_FIXTURE_WORKERS;
  let requested = null;
  if (rawWorkers !== undefined && rawWorkers !== "") {
    if (!/^[1-9]\d*$/.test(rawWorkers)) {
      throw new Error(
        `FQ_UI_FIXTURE_WORKERS must be a positive integer, got ${JSON.stringify(rawWorkers)}`,
      );
    }
    requested = Number.parseInt(rawWorkers, 10);
  }
  const defaultSlots = Math.max(
    1,
    Math.min(availableParallelism(), process.env.CI ? 2 : 4),
  );
  const slots = Math.min(requested ?? defaultSlots, pending.size);

  const finished = new Set();
  const failed = [];
  const execArgv = workerExecArgv();
  const workers = Array.from({ length: slots }, () => {
    const worker = new Worker(new URL(import.meta.url), {
      argv: checking ? ["--check"] : [],
      execArgv,
      workerData: { finstackUiFixtureWorker: true },
      stdout: true,
      stderr: true,
    });
    worker.stdout?.resume();
    worker.stderr?.resume();
    return worker;
  });
  const idle = [...workers];
  const inFlight = new Map();
  const dead = new Set();

  try {
    await new Promise((resolve) => {
      let resolved = false;
      const done = () => {
        if (!resolved) {
          resolved = true;
          resolve();
        }
      };

      const schedule = () => {
        // After a failure, start nothing new and let running generators finish.
        if (!failed.length) {
          while (idle.length > 0) {
            let nextScript = null;
            for (const [script, after] of pending) {
              if (after.every((dependency) => finished.has(dependency))) {
                nextScript = script;
                break;
              }
            }
            if (nextScript === null) break;
            const worker = idle.shift();
            if (dead.has(worker)) continue;
            pending.delete(nextScript);
            inFlight.set(worker, nextScript);
            worker.postMessage({ script: nextScript });
          }
        }
        if (inFlight.size === 0) {
          done();
        }
      };

      const handleCrash = (worker, reason) => {
        if (dead.has(worker)) return;
        dead.add(worker);
        const idleIndex = idle.indexOf(worker);
        if (idleIndex !== -1) idle.splice(idleIndex, 1);
        const script = inFlight.get(worker);
        if (script !== undefined) {
          inFlight.delete(worker);
          console.error(`${script} failed (${reason}).`);
          failed.push(script);
        } else if (!resolved) {
          console.error(`fixture worker exited unexpectedly (${reason}).`);
          failed.push("<worker>");
        }
        schedule();
      };

      for (const worker of workers) {
        worker.on("message", ({ script, ok, output, reason }) => {
          inFlight.delete(worker);
          process.stdout.write(
            `${checking ? "check" : "generate"} ${script}\n${output}`,
          );
          if (ok) {
            finished.add(script);
            if (!dead.has(worker)) idle.push(worker);
          } else {
            console.error(`${script} failed (${reason}).`);
            failed.push(script);
          }
          schedule();
        });
        worker.on("error", (error) =>
          handleCrash(worker, `error: ${error.message}`),
        );
        worker.on("exit", (code) => {
          if (code !== 0) handleCrash(worker, `exit ${code}`);
          else if (!resolved) {
            handleCrash(
              worker,
              inFlight.has(worker) ? "exit 0 before message" : "exit 0",
            );
          }
        });
      }

      schedule();
    });
  } finally {
    await Promise.allSettled(workers.map((worker) => worker.terminate()));
  }

  if (failed.length || finished.size !== generators.size) process.exit(1);
}
