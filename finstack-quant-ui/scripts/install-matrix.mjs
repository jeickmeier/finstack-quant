import { spawn } from "node:child_process";
import { createWriteStream } from "node:fs";
import {
  cp,
  mkdir,
  mkdtemp,
  readFile,
  realpath,
  rm,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { createHash } from "node:crypto";
import { readdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { loadRegistry } from "shadcn/registry";
import { chromium } from "playwright";
import {
  checkGraph,
  dependencyName,
  lazyCatalogueTargets,
  visualTypes,
  workerRoles,
} from "./check-registry.mjs";
import { serveLocalRegistry } from "./local-registry.mjs";
import { byCodeUnit } from "./order.mjs";
import { serveExport } from "../tests/browser/static-server.mjs";
import { verifyItem } from "../tests/install/browser.mjs";
import { visualHarness } from "../tests/install/harness.mjs";
import { sourceString } from "./source-string.mjs";
const root = fileURLToPath(new URL("../", import.meta.url)),
  repo = path.resolve(root, "..");
const { overrides = {} } = JSON.parse(
  await readFile(path.join(root, "package.json"), "utf8"),
);
const registry = await loadRegistry({ cwd: root }),
  graph = checkGraph(registry.items);
const roles = await workerRoles(root, registry.items, graph);
// Packages any registry item declares; a consumer may load one only when its closure declares it.
const registryPackages = new Set(
  registry.items.flatMap((item) =>
    (item.dependencies ?? []).map(dependencyName),
  ),
);
// The fresh consumer's own runtime packages, beside the closure's declared ones.
const scaffold = {
  next: "16.4.6",
  react: "19.2.8",
  "react-dom": "19.2.8",
  "@base-ui/react": "1.8.0",
};
const requested = process.env.REGISTRY_INSTALL_ITEMS?.split(",");
if (requested && process.env.REGISTRY_INSTALL_COMPLETE === "1")
  throw Error("The complete ui-install gate cannot use a subset");
const concurrency = Number(process.env.REGISTRY_INSTALL_CONCURRENCY ?? 1);
if (!Number.isInteger(concurrency) || concurrency < 1 || concurrency > 8)
  throw Error("Install concurrency must be an integer from 1 to 8");
// REGISTRY_INSTALL_SHARD=i/n runs every n-th item starting at the i-th, so CI can split the catalogue.
const shard = process.env.REGISTRY_INSTALL_SHARD?.match(
  /^([1-9]\d*)\/([1-9]\d*)$/,
);
if (process.env.REGISTRY_INSTALL_SHARD && (!shard || +shard[1] > +shard[2]))
  throw Error("REGISTRY_INSTALL_SHARD must be i/n with 1 <= i <= n");
if (requested?.some((name) => !graph.byName.has(name)))
  throw Error("Unknown matrix item");
const items = registry.items.filter(
  (item, index) =>
    (!requested || requested.includes(item.name)) &&
    (!shard || index % +shard[2] === +shard[1] - 1),
);
const evidence =
  process.env.REGISTRY_INSTALL_EVIDENCE ??
  (await mkdtemp(path.join(tmpdir(), "finstack-install-evidence-")));
await mkdir(evidence, { recursive: true });
console.log(`Independent install evidence: ${evidence}`);
const npmCache = await mkdtemp(path.join(tmpdir(), "finstack-npm-cache-"));
// REGISTRY_INSTALL_URL installs from an already served registry exactly as it
// is published: its items carry their own WASM pin, so nothing is preinstalled
// from the workspace package.
const servedRegistry = process.env.REGISTRY_INSTALL_URL?.replace(/\/$/, "");
const transport = servedRegistry
    ? { url: servedRegistry, wasm: undefined, close: async () => {} }
    : await serveLocalRegistry(root),
  browser = await chromium.launch({ headless: true }),
  results = [];
const run = (args, cwd, log) =>
  new Promise((resolve, reject) => {
    const output = createWriteStream(log, { flags: "a" });
    const child = spawn(args[0], args.slice(1), {
      cwd,
      env: {
        ...process.env,
        NEXT_TELEMETRY_DISABLED: "1",
        npm_config_ignore_scripts: "true",
        npm_config_install_links: "true",
        npm_config_save_exact: "true",
        npm_config_cache: npmCache,
      },
      stdio: ["ignore", "pipe", "pipe"],
      timeout: 600000,
    });
    child.stdout.pipe(output, { end: false });
    child.stderr.pipe(output, { end: false });
    child.once("error", (error) => {
      output.end();
      reject(error);
    });
    child.once("close", (code) => {
      output.end();
      code === 0
        ? resolve()
        : reject(Error(`${args[0]} ${args[1]} exited ${code}; see ${log}`));
    });
  });
const json = (file, value) =>
  writeFile(file, JSON.stringify(value, null, 2) + "\n");
// A passing item is a pure function of its inputs, so a recorded pass is reused
// until an installed file, the installer, the toolchain or the WASM package changes.
// REGISTRY_INSTALL_CACHE=0 reruns everything; subset and publishing runs never use it.
const cacheFile = path.join(root, "test-results/install-cache.json");
const cacheOn =
  process.env.REGISTRY_INSTALL_CACHE !== "0" &&
  process.env.REGISTRY_INSTALL_COMPLETE === "1" &&
  process.env.REGISTRY_INSTALL_PUBLISHING !== "1";
let cache = { entries: {} };
if (cacheOn)
  try {
    cache = JSON.parse(await readFile(cacheFile, "utf8"));
  } catch {}
const digest = (...parts) => {
  const hash = createHash("sha256");
  for (const part of parts) hash.update(part).update("\0");
  return hash.digest("hex");
};
const installerKey = async () =>
  digest(
    process.version,
    process.platform,
    JSON.stringify(scaffold),
    JSON.stringify(overrides),
    ...(await Promise.all(
      [
        "scripts/install-matrix.mjs",
        "scripts/local-registry.mjs",
        "scripts/check-registry.mjs",
        "tests/install/harness.mjs",
        "tests/install/browser.mjs",
        "tests/browser/static-server.mjs",
        "package-lock.json",
        "site/postcss.config.mjs",
        "site/src/components/registry-gallery/data.json",
      ].map((file) => readFile(path.join(root, file)).catch(() => "")),
    )),
  );
let wasmKeyPromise;
const wasmKey = () =>
  (wasmKeyPromise ??= (async () => {
    const dir = path.join(repo, "finstack-quant-wasm/pkg");
    const names = (await readdir(dir)).sort(byCodeUnit);
    return digest(
      ...(await Promise.all(
        names.map(
          async (name) =>
            name + (await readFile(path.join(dir, name)).catch(() => "")),
        ),
      )),
    );
  })());
const baseKey = await (cacheOn ? installerKey() : "");
async function itemKey(item, closure, needsWasm) {
  const harness = visualTypes.has(item.type)
    ? await visualHarness(repo, item, graph)
    : {};
  return digest(
    baseKey,
    needsWasm ? await wasmKey() : "",
    JSON.stringify(closure.map((name) => graph.byName.get(name))),
    JSON.stringify(harness),
    ...(await Promise.all(
      closure
        .flatMap((name) => graph.byName.get(name).files ?? [])
        .map((file) => readFile(path.resolve(root, file.path))),
    )),
  );
}
let cacheWrite = Promise.resolve();
const remember = (name, key, result) => {
  cache.entries[name] = { key, result };
  cacheWrite = cacheWrite.then(() => json(cacheFile, cache).catch(() => {}));
};
const layout =
  'import "./globals.css";export default function Layout({children}:{children:React.ReactNode}){return <html lang="en" data-theme="light" data-density="compact"><body>{children}</body></html>}';
// Scaffolding, `npm install` and `shadcn init` do not depend on the item, so each
// is done once per WASM variant and every item starts from a copy-on-write clone.
const templates = new Map();
const templateDirs = [];
const template = (needsWasm) => {
  if (!templates.has(needsWasm))
    templates.set(needsWasm, buildTemplate(needsWasm));
  return templates.get(needsWasm);
};
const clone = (from, to) =>
  run(
    process.platform === "darwin"
      ? ["cp", "-cR", `${from}/.`, to]
      : ["cp", "-a", "--reflink=auto", `${from}/.`, to],
    tmpdir(),
    path.join(evidence, "clone.log"),
  );
async function buildTemplate(needsWasm) {
  const consumer = await mkdtemp(path.join(tmpdir(), "finstack-template-"));
  templateDirs.push(consumer);
  const log = path.join(
    evidence,
    needsWasm ? "template-wasm.log" : "template.log",
  );
  await mkdir(path.join(consumer, "app"));
  await json(path.join(consumer, "package.json"), {
    name: "installed-template",
    private: true,
    type: "module",
    overrides,
    dependencies: {
      ...scaffold,
      ...(needsWasm && transport.wasm
        ? { "finstack-quant-wasm": `file:${transport.wasm}` }
        : {}),
    },
    devDependencies: {
      typescript: "5.9.3",
      "@types/node": "24.10.1",
      "@types/react": "19.2.14",
      "@types/react-dom": "19.2.3",
      tailwindcss: "4.3.3",
      "@tailwindcss/postcss": "4.3.3",
    },
  });
  await json(path.join(consumer, "tsconfig.json"), {
    compilerOptions: {
      target: "ES2022",
      lib: ["dom", "dom.iterable", "esnext"],
      allowJs: true,
      skipLibCheck: true,
      strict: true,
      noEmit: true,
      esModuleInterop: true,
      module: "esnext",
      moduleResolution: "bundler",
      resolveJsonModule: true,
      isolatedModules: true,
      jsx: "react-jsx",
      paths: { "@/*": ["./*"] },
    },
    include: ["**/*.ts", "**/*.tsx"],
    exclude: ["node_modules", "out"],
  });
  await writeFile(
    path.join(consumer, "app/globals.css"),
    '@import "tailwindcss";\n',
  );
  await writeFile(
    path.join(consumer, "app/page.tsx"),
    "export default function Page(){return <main>Initializing Base UI</main>}",
  );
  await writeFile(path.join(consumer, "app/layout.tsx"), layout);
  await writeFile(
    path.join(consumer, "next.config.mjs"),
    'export default {output:"export",trailingSlash:true,productionBrowserSourceMaps:true,basePath:process.env.NEXT_PUBLIC_BASE_PATH||"",turbopack:{root:import.meta.dirname}};\n',
  );
  await cp(
    path.join(root, "site/postcss.config.mjs"),
    path.join(consumer, "postcss.config.mjs"),
  );
  await run(
    ["npm", "install", "--ignore-scripts", "--install-links"],
    consumer,
    log,
  );
  const cli = path.join(root, "node_modules/shadcn/dist/index.js");
  await run(
    [
      process.execPath,
      cli,
      "init",
      "--base",
      "base",
      "--preset",
      "nova",
      "--yes",
      "--no-monorepo",
      "--no-rtl",
      "--no-pointer",
      "--cwd",
      consumer,
    ],
    consumer,
    log,
  );
  const config = JSON.parse(
    await readFile(path.join(consumer, "components.json"), "utf8"),
  );
  config.registries = { "@finstack": `${transport.url}/{name}.json` };
  await json(path.join(consumer, "components.json"), config);
  return consumer;
}
let reportWrite = Promise.resolve();
async function writeReport() {
  const report = {
    scope: requested || shard ? "subset" : "complete catalogue",
    concurrency,
    catalogueCount: registry.items.length,
    requestedCount: items.length,
    completedCount: results.length,
    results: [...results].sort(
      (a, b) =>
        items.findIndex((item) => item.name === a.name) -
        items.findIndex((item) => item.name === b.name),
    ),
  };
  reportWrite = reportWrite.then(() =>
    json(path.join(evidence, "results.json"), report),
  );
  await reportWrite;
}
async function installItem(index, item) {
  const log = path.join(evidence, `${item.name}.log`),
    started = Date.now(),
    closure = [...graph.closures.get(item.name)];
  const files = closure.flatMap((name) => graph.byName.get(name).files ?? []);
  const needsWasm = closure
    .flatMap((name) => graph.byName.get(name).dependencies ?? [])
    .some((name) => name.startsWith("finstack-quant-wasm@"));
  const key = cacheOn ? await itemKey(item, closure, needsWasm) : undefined;
  const hit = cacheOn ? cache.entries[item.name] : undefined;
  if (hit && hit.key === key) {
    console.log(`[${index + 1}/${items.length}] ${item.name}: cached pass`);
    results.push({ ...hit.result, cached: true, durationMs: 0 });
    return;
  }
  const consumer = await mkdtemp(
    path.join(tmpdir(), `finstack-item-${item.name}-`),
  );
  let server, context, harness;
  console.log(
    `[${index + 1}/${items.length}] ${item.name}: fresh scaffold and one-item CLI install`,
  );
  try {
    await clone(await template(needsWasm), consumer);
    const manifest = JSON.parse(
      await readFile(path.join(consumer, "package.json"), "utf8"),
    );
    manifest.name = `installed-${item.name}`;
    await json(path.join(consumer, "package.json"), manifest);
    const cli = path.join(root, "node_modules/shadcn/dist/index.js");
    await run(
      [
        process.execPath,
        cli,
        "add",
        `@finstack/${item.name}`,
        "--yes",
        "--overwrite",
        "--cwd",
        consumer,
      ],
      consumer,
      log,
    );
    const targets = [];
    for (const file of files) {
      const target = file.target.replace(/^~\//, "");
      const content = await readFile(path.join(consumer, target));
      targets.push({
        target,
        owner: graph.owners.get(file.target),
        sha256: createHash("sha256").update(content).digest("hex"),
      });
    }
    if (
      needsWasm &&
      !(
        await realpath(path.join(consumer, "node_modules/finstack-quant-wasm"))
      ).startsWith((await realpath(consumer)) + path.sep)
    )
      throw Error("WASM dependency must be copied, not a workspace symlink");
    await writeFile(
      path.join(consumer, "app/globals.css"),
      '@import "tailwindcss";\n' +
        (closure.includes("finstack-theme")
          ? '@import "../styles/finstack/theme.css";\n'
          : ""),
    );
    await writeFile(path.join(consumer, "app/layout.tsx"), layout);
    const visual = visualTypes.has(item.type);
    if (visual) {
      harness = await visualHarness(repo, item, graph);
      await writeFile(path.join(consumer, "app/harness.tsx"), harness.source);
      for (const [name, text] of Object.entries(harness.extra)) {
        await mkdir(path.dirname(path.join(consumer, "app", name)), {
          recursive: true,
        });
        await writeFile(path.join(consumer, "app", name), text);
      }
      await cp(
        path.join(root, "site/src/components/registry-gallery/data.json"),
        path.join(consumer, "app/data.json"),
      );
      const native = roles.get(item.name) === "host";
      await writeFile(
        path.join(consumer, "app/page.tsx"),
        `"use client";import {InstalledItem} from "./harness";${native ? 'import {FinstackQueryProvider} from "@/hooks/shared/use-finstack/use-finstack";' : ""}export default function Page(){return <main className="finstack-surface" style={{padding:24,width:960}} data-installed-item={${sourceString(item.name)}}><h1>{${sourceString(item.name)}}</h1>${native ? "<FinstackQueryProvider>" : ""}<InstalledItem/>${native ? "</FinstackQueryProvider>" : ""}</main>}`,
      );
    } else {
      const modules = (item.files ?? [])
        .map(({ target }) =>
          target.startsWith("~/") ? target.slice(2) : target,
        )
        .filter(
          (target) =>
            /\.(?:[cm]?js|tsx?|json)$/.test(target) &&
            !target.endsWith(".d.ts") &&
            !target.endsWith(".worker.ts"),
        )
        .map((target) => {
          const extension = path.extname(target);
          return extension === ".ts" || extension === ".tsx"
            ? target.slice(0, -extension.length)
            : target;
        });
      await writeFile(
        path.join(consumer, "app/page.tsx"),
        `"use client";import {useEffect,useState} from "react";export default function Page(){const [status,setStatus]=useState("Loading");useEffect(()=>{Promise.all([${modules.map((target) => `import(${sourceString("@/" + target)})`).join(",")}]).then(()=>setStatus("Ready"),error=>setStatus(String(error)))},[]);return <main data-installed-item={${sourceString(item.name)}}><h1>{${sourceString(item.name)}}</h1><output aria-label="Import state">{status}</output></main>}`,
      );
    }
    console.log(
      `[${index + 1}/${items.length}] ${item.name}: type-check and production build`,
    );
    await run(
      [
        process.execPath,
        path.join(consumer, "node_modules/typescript/bin/tsc"),
        "--noEmit",
      ],
      consumer,
      log,
    );
    // A hook or library with no page, WASM or lazy-catalogue role has nothing a
    // bundle or browser adds: the page above imports every module it installs, so
    // the type-check already proves its closure resolves.
    if (
      !visual &&
      !needsWasm &&
      !lazyCatalogueTargets(graph, item.name).length &&
      !files.some((file) => file.target.endsWith(".worker.ts"))
    ) {
      const result = {
        name: item.name,
        verdict: "pass",
        mode: "typecheck",
        durationMs: Date.now() - started,
        closure,
        targets,
        checks: [],
      };
      results.push(result);
      if (key) remember(item.name, key, result);
      await rm(consumer, { recursive: true, force: true });
      return;
    }
    await run(
      [
        process.execPath,
        path.join(consumer, "node_modules/next/dist/bin/next"),
        "build",
      ],
      consumer,
      log,
    );
    server = await serveExport(path.join(consumer, "out"));
    context = await browser.newContext({
      viewport: { width: 1200, height: 1200 },
    });
    const page = await context.newPage(),
      errors = [],
      requests = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("response", (response) => {
      requests.push(response.url());
      if (response.status() >= 400)
        errors.push(`${response.status()} ${response.url()}`);
    });
    await page.goto(server.url, { waitUntil: "networkidle" });
    await page.locator(`[data-installed-item="${item.name}"]`).waitFor();
    if (!visual)
      await page
        .getByLabel("Import state")
        .filter({ hasText: "Ready" })
        .waitFor();
    if (visual) {
      await page.waitForFunction(
        () =>
          ![...document.querySelectorAll('[role="status"]')].some((node) =>
            /Loading|Evaluating|Waiting|Pricing…/.test(node.textContent ?? ""),
          ),
      );
      await page.evaluate(() => document.fonts.ready);
      await page.screenshot({
        path: path.join(evidence, `${item.name}.png`),
        fullPage: true,
      });
    }
    const checks = await verifyItem(page, item, evidence, repo, harness);
    if (
      item.name === "pricing-workbench" &&
      process.env.REGISTRY_INSTALL_PUBLISHING === "1"
    ) {
      const { verifyPublishing } =
        await import("../tests/publishing/browser.mjs");
      checks.push(...(await verifyPublishing(page, evidence, repo)));
    }
    if (errors.length) throw Error(JSON.stringify(errors));
    const alerts = (
      await page.locator('[role="alert"]').allTextContents()
    ).filter((text) => text.trim());
    if (alerts.length)
      throw Error(`Installed harness displayed an error: ${alerts.join("; ")}`);
    const wasmRequests = requests.filter((url) => url.endsWith(".wasm"));
    if (!["host", "self"].includes(roles.get(item.name)) && wasmRequests.length)
      throw Error("Data/presentation-only item initialized WASM");
    // A visual page's first static load is every chunk its exported HTML names, in
    // script tags or in the RSC payload; a lazy chunk is named only inside other
    // chunks. A non-visual page imports only the item's own modules and never calls
    // their loaders, so everything it loads is the item's static load.
    const named = new Set(
      [
        ...(
          await readFile(path.join(consumer, "out/index.html"), "utf8")
        ).matchAll(/\/_next\/static\/[^"'\\\s<>]+\.js\b/g),
      ].map(([src]) => new URL(src, server.url).href),
    );
    const sources = new Set(),
      initial = new Set();
    for (const url of requests.filter((url) =>
      new URL(url).pathname.endsWith(".js"),
    )) {
      try {
        const script = await readFile(
          path.join(consumer, "out", decodeURIComponent(new URL(url).pathname)),
          "utf8",
        );
        const reference = script.match(/\/\/# sourceMappingURL=(\S+)/)?.[1];
        if (!reference) continue;
        const map = JSON.parse(
          await readFile(
            path.join(
              consumer,
              "out",
              decodeURIComponent(new URL(reference, url).pathname),
            ),
            "utf8",
          ),
        );
        for (const source of map.sources ?? []) {
          sources.add(source);
          if (!visual || named.has(url)) initial.add(source);
        }
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
    }
    if (!sources.size)
      throw Error("No production source maps available for runtime inspection");
    const lazy = lazyCatalogueTargets(graph, item.name);
    if (lazy.length && !initial.size)
      throw Error("No source maps for the page's first static load");
    const eager = [...initial].filter((source) =>
      lazy.some((target) => source.includes(target)),
    );
    if (eager.length)
      throw Error(
        `${item.name} eagerly loaded lazy catalogue modules: ${eager.join(", ")}`,
      );
    const declared = new Set([
      ...closure.flatMap((name) =>
        (graph.byName.get(name).dependencies ?? []).map(dependencyName),
      ),
      ...Object.keys(scaffold),
    ]);
    const packages = new Set();
    for (const source of sources) {
      const at = source.lastIndexOf("node_modules/");
      if (at < 0) continue;
      const [scope, name] = source
        .slice(at + "node_modules/".length)
        .split("/");
      const pkg = scope.startsWith("@") ? `${scope}/${name}` : scope;
      if (!registryPackages.has(pkg)) continue;
      if (!declared.has(pkg))
        throw Error(`${item.name} loaded undeclared package ${pkg}`);
      packages.add(pkg);
    }
    const generatedModules = (set) =>
      [...set]
        .filter((source) =>
          /\/generated\/(?:instrument|schemas|examples)\//.test(source),
        )
        .sort(byCodeUnit);
    const passed = {
      name: item.name,
      verdict: "pass",
      durationMs: Date.now() - started,
      closure,
      targets,
      wasmRequests: wasmRequests.length,
      loadedSourceCount: sources.size,
      initialSourceCount: initial.size,
      // Evidence for the eager-load check: generated instrument, schema and
      // example modules in the first static load and in everything loaded.
      generatedModules: {
        initial: generatedModules(initial),
        loaded: generatedModules(sources),
      },
      loadedPackages: [...packages].sort(byCodeUnit),
      checks,
    };
    results.push(passed);
    if (key) remember(item.name, key, passed);
    await context.close();
    context = undefined;
    await server.close();
    server = undefined;
    await rm(consumer, { recursive: true, force: true });
  } catch (error) {
    results.push({
      name: item.name,
      verdict: "fail",
      durationMs: Date.now() - started,
      error: String(error),
      consumer,
      log,
    });
    console.error(`${item.name}: ${error}`);
    if (process.env.REGISTRY_INSTALL_FAIL_FAST === "1") stop = true;
  } finally {
    await context?.close();
    await server?.close();
    await writeReport();
  }
}
let next = 0,
  stop = false;
try {
  await Promise.all(
    Array.from({ length: concurrency }, async () => {
      while (!stop && next < items.length) {
        const index = next++;
        await installItem(index, items[index]);
      }
    }),
  );
} finally {
  await browser.close();
  await transport.close();
  await writeReport();
  await cacheWrite;
  await rm(npmCache, { recursive: true, force: true });
  for (const dir of templateDirs)
    await rm(dir, { recursive: true, force: true });
}
const failures = results.filter((result) => result.verdict !== "pass");
console.log(
  `${results.length - failures.length}/${items.length} isolated items passed. Evidence: ${evidence}`,
);
if (failures.length || results.length !== items.length) process.exitCode = 1;
