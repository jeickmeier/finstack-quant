import { spawn } from 'node:child_process';
import { existsSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const PACKAGE_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const TSC_BIN = path.join(PACKAGE_DIR, 'node_modules', 'typescript', 'bin', 'tsc');
const CONFIGS = [
  'tests/typescript/tsconfig.libcheck.json',
  'tests/typescript/tsconfig.esnext-disposable.json',
  'tests/typescript/tsconfig.nodenext.json',
];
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
 * Register signal handlers that forward termination to active `tsc` workers.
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
 * Run `tsc -p <config>` asynchronously and buffer its output for deterministic reporting.
 *
 * @param {string} config
 */
function runTsc(config) {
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
      resolve({
        config,
        code,
        signal,
        stdout: Buffer.concat(stdoutChunks).toString('utf8'),
        stderr: Buffer.concat(stderrChunks).toString('utf8'),
      });
    };

    const env = { ...process.env };
    delete env.FQ_WASM_ABORT_FILE;
    delete env.FQ_WASM_RUNNER_PID_FILE;
    const child = spawn(process.execPath, [TSC_BIN, '-p', config], {
      cwd: PACKAGE_DIR,
      env,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    activeChildren.add(child);
    child.stdout.on('data', (chunk) => stdoutChunks.push(chunk));
    child.stderr.on('data', (chunk) => stderrChunks.push(chunk));
    child.once('exit', () => activeChildren.delete(child));
    child.once('error', (error) => {
      activeChildren.delete(child);
      finish(1, null, `${config}: ${error.message}`);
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
    const results = await Promise.all(CONFIGS.map(runTsc));
    if (terminating) {
      await terminationPromise;
      return;
    }
    let failed = false;

    for (const result of results) {
      if (result.stdout.length > 0) {
        process.stdout.write(result.stdout);
        if (!result.stdout.endsWith('\n')) process.stdout.write('\n');
      }
      if (result.stderr.length > 0) {
        process.stderr.write(result.stderr);
        if (!result.stderr.endsWith('\n')) process.stderr.write('\n');
      }
      if (result.code !== 0 || result.signal !== null) {
        failed = true;
      }
    }

    if (failed) {
      process.exit(1);
    }
  } finally {
    if (!terminating) {
      removeSignalHandlers();
    }
  }
}

await main();
