import { cp, mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const packageName = "finstack-quant-wasm";

/**
 * Make a registry export installable without npm: copy the packed WASM tarball
 * into `<export>/pkg/` and point every item's `finstack-quant-wasm@<version>`
 * pin at that file under `siteUrl`. The committed registry keeps the npm pin;
 * only the export carries URLs. Running it again for another `siteUrl`
 * rewrites the same entries, so one export serves a local check and a deploy.
 */
export async function previewPins(exportDir, tarball, siteUrl) {
  const name = path.basename(tarball);
  if (!name.startsWith(`${packageName}-`) || !name.endsWith(".tgz"))
    throw Error(`Not a ${packageName} npm tarball: ${tarball}`);
  const version = name.slice(packageName.length + 1, -".tgz".length);
  await mkdir(path.join(exportDir, "pkg"), { recursive: true });
  await cp(tarball, path.join(exportDir, "pkg", name));
  const target = `${siteUrl.replace(/\/$/, "")}/pkg/${name}`;
  const pinned = (dependency) =>
    dependency.startsWith(`${packageName}@`) ||
    dependency.endsWith(`/pkg/${name}`);
  const repin = (item, file) =>
    (item.dependencies ?? []).reduce((count, dependency, index) => {
      if (!pinned(dependency)) return count;
      if (
        dependency.startsWith(`${packageName}@`) &&
        dependency !== `${packageName}@${version}`
      )
        throw Error(
          `${file} pins ${dependency}, but the tarball is ${version}; regenerate the registry for that version`,
        );
      item.dependencies[index] = target;
      return count + 1;
    }, 0);
  const directory = path.join(exportDir, "r");
  let items = 0,
    indexed = 0;
  for (const file of (await readdir(directory)).sort()) {
    if (!file.endsWith(".json")) continue;
    const location = path.join(directory, file);
    const document = JSON.parse(await readFile(location, "utf8"));
    const count =
      file === "registry.json"
        ? document.items.reduce((sum, item) => sum + repin(item, file), 0)
        : repin(document, file);
    if (!count) continue;
    if (file === "registry.json") indexed = count;
    else items += count;
    await writeFile(location, `${JSON.stringify(document, null, 2)}\n`);
  }
  if (!items || items !== indexed)
    throw Error(
      `Preview pins rewrote ${items} item files but ${indexed} index entries`,
    );
  return { target, items };
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  const [exportDir, tarball, siteUrl] = process.argv.slice(2);
  if (!exportDir || !tarball || !siteUrl) {
    console.error(
      "Usage: node scripts/preview-pins.mjs <export-dir> <tarball> <site-url>",
    );
    process.exit(2);
  }
  const { target, items } = await previewPins(
    path.resolve(exportDir),
    path.resolve(tarball),
    siteUrl,
  );
  console.log(`${items} items now install ${target}`);
}
