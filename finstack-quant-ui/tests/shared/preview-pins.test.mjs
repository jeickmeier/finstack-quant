import { expect, it } from "vitest";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { previewPins } from "../../scripts/preview-pins.mjs";

const json = (file, value) => writeFile(file, JSON.stringify(value));
const read = async (file) => JSON.parse(await readFile(file, "utf8"));

async function exported(version) {
  const directory = await mkdtemp(path.join(tmpdir(), "finstack-preview-"));
  await mkdir(path.join(directory, "r"));
  const host = {
    name: "finstack-host",
    dependencies: ["comlink@4.4.2", `finstack-quant-wasm@${version}`],
  };
  const chart = { name: "finstack-chart", dependencies: ["d3-scale@4.0.2"] };
  await json(path.join(directory, "r/finstack-host.json"), host);
  await json(path.join(directory, "r/finstack-chart.json"), chart);
  await json(path.join(directory, "r/registry.json"), { items: [host, chart] });
  const tarball = path.join(directory, `finstack-quant-wasm-${version}.tgz`);
  await writeFile(tarball, "tarball bytes");
  return { directory, tarball };
}

it("ships the tarball in the export and repins only the native dependency", async () => {
  const { directory, tarball } = await exported("0.11.0-dev.1");
  try {
    const local = await previewPins(
      directory,
      tarball,
      "http://127.0.0.1:4000/finstack-quant",
    );
    const url =
      "http://127.0.0.1:4000/finstack-quant/pkg/finstack-quant-wasm-0.11.0-dev.1.tgz";
    expect(local).toEqual({ target: url, items: 1 });
    expect(
      await readFile(
        path.join(directory, "pkg/finstack-quant-wasm-0.11.0-dev.1.tgz"),
        "utf8",
      ),
    ).toBe("tarball bytes");
    expect(
      (await read(path.join(directory, "r/finstack-host.json"))).dependencies,
    ).toEqual(["comlink@4.4.2", url]);
    expect(
      (await read(path.join(directory, "r/registry.json"))).items.map(
        (item) => item.dependencies,
      ),
    ).toEqual([["comlink@4.4.2", url], ["d3-scale@4.0.2"]]);
    expect(await read(path.join(directory, "r/finstack-chart.json"))).toEqual({
      name: "finstack-chart",
      dependencies: ["d3-scale@4.0.2"],
    });

    // The same export is repinned for the origin it deploys to.
    const deployed = await previewPins(
      directory,
      tarball,
      "https://example.test/finstack-quant/",
    );
    expect(deployed.target).toBe(
      "https://example.test/finstack-quant/pkg/finstack-quant-wasm-0.11.0-dev.1.tgz",
    );
    expect(
      (await read(path.join(directory, "r/finstack-host.json"))).dependencies,
    ).toEqual(["comlink@4.4.2", deployed.target]);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

it("refuses a tarball whose version the registry does not pin", async () => {
  const { directory } = await exported("0.11.0");
  try {
    const other = path.join(directory, "finstack-quant-wasm-0.12.0.tgz");
    await writeFile(other, "tarball bytes");
    await expect(
      previewPins(directory, other, "http://127.0.0.1:4000"),
    ).rejects.toThrow(
      /pins finstack-quant-wasm@0\.11\.0, but the tarball is 0\.12\.0/,
    );
    await expect(
      previewPins(directory, path.join(directory, "wasm.tgz"), "http://x"),
    ).rejects.toThrow(/Not a finstack-quant-wasm npm tarball/);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
