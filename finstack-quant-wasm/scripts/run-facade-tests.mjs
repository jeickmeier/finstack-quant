import { spawn } from 'node:child_process';
import { existsSync, readdirSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import { stripVTControlCharacters } from 'node:util';
import { byCodeUnit } from './order.mjs';

const PACKAGE_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const TEST_DIRS = [
  path.join(PACKAGE_DIR, 'tests', 'facade'),
  path.join(PACKAGE_DIR, '..', 'goldens', 'wasm'),
];
const METRIC_LINE_RE =
  /^\u2139 (tests|suites|pass|fail|cancelled|skipped|todo|duration_ms) ([0-9.]+)\r?$/;
const SIGNAL_EXIT_CODES = {
  SIGHUP: 129,
  SIGINT: 130,
  SIGTERM: 143,
};
const activeChildren = new Set();
let terminating = false;
let terminationPromise = null;

/**
 * Atomically publish this runner's PID when launched under an orchestrator
 * that needs to track the runner subtree if an intermediate wrapper (`npm`)
 * exits early on process-group signals, and abort immediately if the
 * orchestrator already signaled cancellation during startup.
 */
function recordRunnerPid() {
  const abortFile = process.env.FQ_WASM_ABORT_FILE;
  if (abortFile && existsSync(abortFile)) {
    process.exit(143);
  }
  const pidFile = process.env.FQ_WASM_RUNNER_PID_FILE;
  if (!pidFile) return;
  const tmpFile = `${pidFile}.${process.pid}.tmp`;
  try {
    writeFileSync(tmpFile, `${process.pid}\n`, 'utf8');
    renameSync(tmpFile, pidFile);
  } catch {
    try {
      rmSync(tmpFile, { force: true });
    } catch {
      // Ignore cleanup errors if the parent already removed its temp directory.
    }
    if (abortFile) {
      process.exit(143);
    }
    return;
  }
  if (abortFile && existsSync(abortFile)) {
    try {
      rmSync(pidFile, { force: true });
    } catch {
      // Ignore cleanup errors if the parent already removed its temp directory.
    }
    process.exit(143);
  }
  process.once('exit', () => {
    try {
      rmSync(pidFile, { force: true });
    } catch {
      // Ignore cleanup errors if the parent already removed its temp directory.
    }
  });
}

/**
 * Terminate all live child processes on signal, escalating to `SIGKILL` if any
 * child ignores `SIGTERM`, then exit with `128 + signum`.
 *
 * @param {number} exitCode
 */
function handleTerminationSignal(exitCode) {
  if (terminating) return;
  terminating = true;
  process.exitCode = exitCode;

  const live = [...activeChildren];
  if (live.length === 0) {
    process.exit(exitCode);
  }

  terminationPromise = new Promise((resolveDone) => {
    let remaining = live.length;
    let exited = false;
    let forceKillTimer = null;
    let hardExitTimer = null;

    const done = () => {
      if (exited) return;
      exited = true;
      if (forceKillTimer !== null) clearTimeout(forceKillTimer);
      if (hardExitTimer !== null) clearTimeout(hardExitTimer);
      resolveDone();
      process.exit(exitCode);
    };

    forceKillTimer = setTimeout(() => {
      for (const child of live) {
        if (child.pid && child.exitCode === null && child.signalCode === null) {
          try {
            child.kill('SIGKILL');
          } catch {
            // Child already exited.
          }
        }
      }
      hardExitTimer = setTimeout(done, 500);
    }, 1000);

    for (const child of live) {
      let childDone = false;
      const onChildStopped = () => {
        if (childDone) return;
        childDone = true;
        remaining -= 1;
        if (remaining <= 0) done();
      };

      if (!child.pid || child.exitCode !== null || child.signalCode !== null) {
        onChildStopped();
        continue;
      }
      child.once('exit', onChildStopped);
      child.once('error', onChildStopped);
      try {
        if (!child.kill('SIGTERM')) {
          child.off('exit', onChildStopped);
          child.off('error', onChildStopped);
          onChildStopped();
        }
      } catch {
        child.off('exit', onChildStopped);
        child.off('error', onChildStopped);
        onChildStopped();
      }
    }
  });
}

/**
 * Register signal handlers that forward termination to active shards.
 *
 * @returns {() => void}
 */
function installSignalHandlers() {
  const entries = Object.entries(SIGNAL_EXIT_CODES).map(([signal, exitCode]) => {
    const listener = () => handleTerminationSignal(exitCode);
    process.on(signal, listener);
    return [signal, listener];
  });
  return () => {
    for (const [signal, listener] of entries) {
      process.off(signal, listener);
    }
  };
}

/**
 * Recursively discover every `.test.mjs` file under one test directory.
 *
 * @param {string} dir
 * @param {Array<{ rel: string, size: number }>} found
 * @returns {Array<{ rel: string, size: number }>}
 */
function discoverFacadeTests(dir, found = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const absolute = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      discoverFacadeTests(absolute, found);
    } else if (entry.isFile() && entry.name.endsWith('.test.mjs')) {
      const rel = path.relative(PACKAGE_DIR, absolute).split(path.sep).join('/');
      found.push({ rel, size: statSync(absolute).size });
    }
  }
  return found;
}

/**
 * Parse the requested shard count, validating `FQ_WASM_FACADE_SHARDS` strictly.
 *
 * @param {number} fileCount
 * @returns {number}
 */
function resolveShardCount(fileCount) {
  const raw = process.env.FQ_WASM_FACADE_SHARDS;
  if (raw !== undefined && raw !== '') {
    if (!/^[1-9]\d*$/.test(raw)) {
      throw new Error(
        `FQ_WASM_FACADE_SHARDS must be a positive integer, got ${JSON.stringify(raw)}`
      );
    }
    return Math.min(fileCount, Number.parseInt(raw, 10));
  }
  const defaultShards = Math.max(1, Math.min(availableParallelism(), 8));
  return Math.min(fileCount, defaultShards);
}

/**
 * Partition test files across `shardCount` shards using longest-processing-time
 * (byte-size) balancing and deterministic code-unit ordering inside each shard.
 *
 * @param {Array<{ rel: string, size: number }>} files
 * @param {number} shardCount
 * @returns {Array<{ index: number, files: string[] }>}
 */
function buildShards(files, shardCount) {
  const ordered = [...files].sort((a, b) => b.size - a.size || byCodeUnit(a.rel, b.rel));
  const shards = Array.from({ length: shardCount }, (_, index) => ({
    index,
    weight: 0,
    files: [],
  }));
  for (const file of ordered) {
    let lightest = shards[0];
    for (let i = 1; i < shards.length; i += 1) {
      if (shards[i].weight < lightest.weight) lightest = shards[i];
    }
    lightest.files.push(file.rel);
    lightest.weight += file.size;
  }
  return shards.map(({ index, files: shardFiles }) => ({
    index,
    files: shardFiles.sort(byCodeUnit),
  }));
}

/**
 * Strip per-shard Node test-runner footer metrics while accumulating their totals.
 *
 * @param {string} text
 * @returns {{ filtered: string, metrics: Record<string, number>, sawMetrics: boolean }}
 */
function extractMetrics(text) {
  const metrics = {
    tests: 0,
    suites: 0,
    pass: 0,
    fail: 0,
    cancelled: 0,
    skipped: 0,
    todo: 0,
  };
  let sawMetrics = false;
  const kept = [];
  for (const line of text.split('\n')) {
    const match = METRIC_LINE_RE.exec(stripVTControlCharacters(line));
    if (match) {
      sawMetrics = true;
      const key = match[1];
      if (key !== 'duration_ms') {
        metrics[key] += Number.parseInt(match[2], 10);
      }
      continue;
    }
    kept.push(line);
  }
  return { filtered: kept.join('\n'), metrics, sawMetrics };
}

/**
 * Run one shard inside a single Node process (`--test-isolation=none`) so V8
 * compiles the dev `.wasm` binary once per shard instead of once per file.
 *
 * @param {{ index: number, files: string[] }} shard
 */
function runShard(shard) {
  return new Promise((resolve) => {
    const stdoutChunks = [];
    const stderrChunks = [];
    let settled = false;
    const finish = (code, signal, errorMessage) => {
      if (settled) return;
      settled = true;
      if (errorMessage) {
        stderrChunks.push(Buffer.from(`${errorMessage}\n`));
      }
      const stdout = Buffer.concat(stdoutChunks).toString('utf8');
      const stderr = Buffer.concat(stderrChunks).toString('utf8');
      const { filtered, metrics, sawMetrics } = extractMetrics(stdout);
      resolve({
        index: shard.index,
        code,
        signal,
        filteredStdout: filtered,
        stderr,
        metrics,
        sawMetrics,
      });
    };

    const env = { ...process.env, NO_COLOR: '1', NODE_DISABLE_COLORS: '1' };
    delete env.FORCE_COLOR;
    delete env.FQ_WASM_ABORT_FILE;
    delete env.FQ_WASM_RUNNER_PID_FILE;
    const child = spawn(
      process.execPath,
      [
        '--test',
        '--test-isolation=none',
        '--test-concurrency=1',
        '--test-timeout=60000',
        ...shard.files,
      ],
      {
        cwd: PACKAGE_DIR,
        env,
        stdio: ['ignore', 'pipe', 'pipe'],
      }
    );
    activeChildren.add(child);
    child.stdout.on('data', (chunk) => stdoutChunks.push(chunk));
    child.stderr.on('data', (chunk) => stderrChunks.push(chunk));
    child.once('exit', () => activeChildren.delete(child));
    child.once('error', (error) => {
      activeChildren.delete(child);
      finish(1, null, `shard ${shard.index}: ${error.message}`);
    });
    child.once('close', (code, signal) => {
      activeChildren.delete(child);
      finish(code, signal, null);
    });
  });
}

async function main() {
  recordRunnerPid();
  const removeSignalHandlers = installSignalHandlers();
  try {
    const startedAt = performance.now();
    const discovered = [];
    for (const dir of TEST_DIRS) {
      const found = discoverFacadeTests(dir);
      if (found.length === 0) {
        console.error(`No facade test files found under ${dir}`);
        process.exit(1);
      }
      discovered.push(...found);
    }

    const shardCount = resolveShardCount(discovered.length);
    const shards = buildShards(discovered, shardCount);
    const results = await Promise.all(shards.map(runShard));
    if (terminating) {
      await terminationPromise;
      return;
    }
    results.sort((a, b) => a.index - b.index);

    const totals = {
      tests: 0,
      suites: 0,
      pass: 0,
      fail: 0,
      cancelled: 0,
      skipped: 0,
      todo: 0,
    };
    let hadFailure = false;

    for (const result of results) {
      if (result.filteredStdout.length > 0) {
        process.stdout.write(result.filteredStdout);
        if (!result.filteredStdout.endsWith('\n')) process.stdout.write('\n');
      }
      if (result.stderr.length > 0) {
        process.stderr.write(result.stderr);
        if (!result.stderr.endsWith('\n')) process.stderr.write('\n');
      }
      for (const key of Object.keys(totals)) {
        totals[key] += result.metrics[key];
      }
      const exitedBadly = result.code !== 0 || result.signal !== null;
      if (!result.sawMetrics) {
        process.stderr.write(
          `Shard ${result.index} exited without emitting test summary metrics\n`
        );
      }
      if (exitedBadly || !result.sawMetrics) {
        hadFailure = true;
        if (result.metrics.fail === 0 && result.metrics.cancelled === 0) {
          totals.fail += 1;
        }
      }
    }

    const durationMs = performance.now() - startedAt;
    process.stdout.write(
      [
        `\u2139 tests ${totals.tests}`,
        `\u2139 suites ${totals.suites}`,
        `\u2139 pass ${totals.pass}`,
        `\u2139 fail ${totals.fail}`,
        `\u2139 cancelled ${totals.cancelled}`,
        `\u2139 skipped ${totals.skipped}`,
        `\u2139 todo ${totals.todo}`,
        `\u2139 duration_ms ${durationMs.toFixed(6)}`,
        '',
      ].join('\n')
    );

    if (hadFailure || totals.fail > 0 || totals.cancelled > 0) {
      process.exit(1);
    }
  } finally {
    if (!terminating) {
      removeSignalHandlers();
    }
  }
}

await main();
