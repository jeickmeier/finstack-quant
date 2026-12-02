import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { previewPins } from "./preview-pins.mjs";
import { serveExport } from "../tests/browser/static-server.mjs";

// `mise run ui-release-check -- <tarball>`: build the registry site as it
// deploys and prove it installs for a consumer who has no checkout. The export
// carries the packed WASM tarball and pins it by URL (preview-pins.mjs), so
// nothing here reads the workspace package or npm's copy of it. On success the
// export in site/out is left pinned for the public address, ready to deploy.
const root = fileURLToPath(new URL("../", import.meta.url));
// The registry's public address; its path is the base path the site is built for.
const homepage = new URL(
  JSON.parse(await readFile(path.join(root, "registry.json"), "utf8")).homepage,
);
const basePath = homepage.pathname.replace(/\/$/, "");
const exportDir = path.join(root, "site/out");
const tarball = process.argv[2] && path.resolve(process.argv[2]);
if (!tarball || !existsSync(tarball)) {
  console.error(
    "Usage: node scripts/release-check.mjs <finstack-quant-wasm npm tarball>\nBuild one with `mise run wasm-pkg`, then `npm pack --ignore-scripts` in finstack-quant-wasm.",
  );
  process.exit(2);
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

await run(["scripts/build-docs.mjs"], { NEXT_PUBLIC_BASE_PATH: basePath });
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
} finally {
  await server.close();
}
const deployed = await previewPins(exportDir, tarball, homepage.href);
console.log(
  `Release check passed: the workbench installs from the served export without a checkout or npm.\n${exportDir} is pinned for ${deployed.target}`,
);
