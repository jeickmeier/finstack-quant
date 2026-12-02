import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { previewPins } from "./preview-pins.mjs";
import { serveExport } from "../tests/browser/static-server.mjs";

// `mise run ui-release-check -- <tarball>`: prove that the registry export, as
// it would deploy, installs for a consumer who has no checkout. The export
// carries the packed WASM tarball and pins it by URL (preview-pins.mjs), so
// nothing here reads the workspace package or npm's copy of it.
const root = fileURLToPath(new URL("../", import.meta.url));
const basePath = "/finstack-quant";
const exportDir = path.resolve(
  process.env.REGISTRY_EXPORT_DIR ??
    path.join(root, "../docs-site/.registry-publish/out"),
);
const tarball = process.argv[2] && path.resolve(process.argv[2]);
if (!tarball || !existsSync(tarball)) {
  console.error(
    "Usage: node scripts/release-check.mjs <finstack-quant-wasm npm tarball>\nBuild one with `mise run wasm-pkg`, then `npm pack --ignore-scripts` in finstack-quant-wasm.",
  );
  process.exit(2);
}
if (!existsSync(path.join(exportDir, "registry-gallery/index.html"))) {
  console.error(
    `No registry export at ${exportDir}; build it with NEXT_PUBLIC_BASE_PATH=${basePath}.`,
  );
  process.exit(1);
}
const run = (args, env = {}) =>
  new Promise((resolve, reject) => {
    const child = spawn(process.execPath, args, {
      cwd: root,
      stdio: "inherit",
      env: { ...process.env, ...env },
    });
    child.once("error", reject);
    child.once("exit", (code) =>
      code === 0
        ? resolve()
        : reject(Error(`${path.basename(args[0])} exited ${code}`)),
    );
  });

const server = await serveExport(exportDir, basePath);
try {
  const { target, items } = await previewPins(exportDir, tarball, server.url);
  console.log(`Serving ${exportDir} at ${server.url}`);
  console.log(`${items} native-backed items install ${target}`);
  // The CLI and MCP paths against the served registry; the reference is the
  // export itself, because its pins differ from the unrewritten build.
  await run([
    "scripts/verify-public.mjs",
    `${server.url}/`,
    path.join(exportDir, "r"),
  ]);
  // A fresh Next application adds the workbench from the served registry,
  // type-checks, builds and prices in a browser.
  await run(["scripts/install-matrix.mjs"], {
    REGISTRY_INSTALL_ITEMS: "pricing-workbench",
    REGISTRY_INSTALL_URL: `${server.url}/r`,
  });
  // The application can only have got the package from the export.
  const fetched = new URL(target).pathname;
  if (!server.requests.includes(fetched))
    throw Error(`The consumer install never requested ${fetched}`);
  console.log(
    "Release check passed: the export serves, and the workbench installs from it without a checkout or npm.",
  );
} finally {
  await server.close();
}
