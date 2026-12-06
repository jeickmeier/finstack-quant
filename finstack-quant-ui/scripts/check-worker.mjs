import { fileURLToPath } from "node:url";
import { checkWorkerCompose } from "./check-worker-compose.mjs";
import { checkCoverage, createWorkerProgram } from "./coverage.mjs";

// Run both worker AST checks (compose taint analysis + facade coverage ledger)
// over one shared `ts.Program` rooted at `registry/shared/file/finstack.worker.ts`.
const root = fileURLToPath(new URL("../", import.meta.url));
const { entry, program } = createWorkerProgram(root);

let failed = false;

const composeErrors = await checkWorkerCompose(root, program);
if (composeErrors.length > 0) {
  console.error(composeErrors.join("\n"));
  failed = true;
} else {
  console.log("Checked the worker services for decisions on native results.");
}

try {
  await checkCoverage(root, { checking: true, program, entry });
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  failed = true;
}

if (failed) process.exit(1);
