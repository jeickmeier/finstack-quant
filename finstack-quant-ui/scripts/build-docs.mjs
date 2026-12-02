import { rm } from "node:fs/promises";
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { installProbe } from "../tests/browser/install-probe.mjs";

// Export the registry site: the guide pages, the gallery and the built
// registry under /r. `ui-docs-install` puts the registry into the site first.
const site = fileURLToPath(new URL("../site/", import.meta.url));
// The native worker regression probe is a test-only route (install-smoke.mjs);
// it is written for one build and never stays in the tree.
const probing = process.env.REGISTRY_TEST_PROBE === "1";
if (probing) await installProbe(path.join(site, "src"));
try {
  await new Promise((resolve, reject) => {
    const child = spawn(
      process.execPath,
      [path.join(site, "node_modules/next/dist/bin/next"), "build"],
      { cwd: site, stdio: "inherit" },
    );
    child.once("error", reject);
    child.once("exit", (code) =>
      code === 0 ? resolve() : reject(new Error(`next build failed: ${code}`)),
    );
  });
} finally {
  if (probing)
    await rm(path.join(site, "src/app/registry-probe"), {
      recursive: true,
      force: true,
    });
}
console.log(`Registry site export: ${path.join(site, "out")}`);
