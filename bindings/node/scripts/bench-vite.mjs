// Opt-in production-build benchmark for the three high-resolution JPEGs in
// vite-scheduling.md. Use a release worker and an otherwise idle machine.
import assert from "node:assert/strict";
import { subscribe } from "node:diagnostics_channel";
import { readFileSync } from "node:fs";
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { build, createServer } from "vite";
import { renderResponsive } from "ferrisma/responsive";
import { responsiveImages } from "ferrisma/vite";

const masters = process.argv.slice(2);
assert.equal(masters.length, 3, "Pass mountain, deer and dog JPEGs in that order");
const widths = [480, 1200, 2400];
const options = { widths, formats: ["webp"] };
const sizes = [
  [6000, 4000],
  [6000, 4000],
  [3024, 4032],
];
const temp = await mkdtemp(join(tmpdir(), "ferrisma-vite-"));
const root = join(temp, "site");
const entry = join(root, "entry.js");
const config = { root, configFile: false, logLevel: "silent" };
const reference = [];

// Approximate the combined RSS of this process and its direct children.
// Samples can miss brief peaks and shared pages can count more than once.
const children = new Set();
subscribe("child_process", ({ process: child }) => {
  child.once("spawn", () => children.add(child.pid));
  child.once("exit", () => children.delete(child.pid));
});

function sampleRss() {
  if (process.platform !== "linux") return null;
  let bytes = process.memoryUsage.rss();
  for (const pid of children) {
    try {
      const status = readFileSync(`/proc/${pid}/status`, "utf8");
      bytes += Number(status.match(/^VmRSS:\s+(\d+)/m)?.[1] ?? 0) * 1024;
    } catch (error) {
      if (error.code !== "ENOENT" && error.code !== "ESRCH") throw error;
    }
  }
  return bytes;
}

async function check(images, dev) {
  assert.equal(images.length, masters.length);
  for (const [i, image] of images.entries()) {
    const urls = image.srcset.split(", ");
    assert.equal(urls.length, widths.length);
    for (const [j, item] of urls.entries()) {
      const [url, width] = item.split(" ");
      assert.equal(width, widths[j] + "w");
      assert.ok(url.startsWith(dev ? "data:image/webp;base64," : "/site/"));
      const actual = dev
        ? Buffer.from(url.split(",")[1], "base64")
        : await readFile(join(root, "dist", url.slice("/site/".length)));
      assert.ok(actual.equals(reference[i][j].data), `Mismatched master ${i} variant ${j}`);
    }
  }
}

async function pair(round, concurrency) {
  const cacheDir = await mkdtemp(join(temp, "cache-"));
  const plugin = () =>
    responsiveImages({
      ...options,
      cacheDir,
      concurrency,
      memoryBudgetBytes: concurrency * 1024 ** 3,
    });
  for (const cache of ["cold", "warm"]) {
    let peak = sampleRss();
    const timer = setInterval(() => {
      if (peak !== null) peak = Math.max(peak, sampleRss());
    }, 20);
    const start = performance.now();
    try {
      await build({
        ...config,
        base: "/site/",
        plugins: [plugin()],
        build: { lib: { entry, formats: ["es"], fileName: () => "bundle.mjs" } },
      });
    } finally {
      clearInterval(timer);
    }
    const ms = performance.now() - start;
    const url = pathToFileURL(join(root, "dist", "bundle.mjs"));
    url.search = `?${round}-${concurrency}-${cache}`;
    await check((await import(url.href)).default, false);
    console.log(JSON.stringify({ round, concurrency, cache, ms, peakRssBytes: peak }));
  }
  // Inspect hits through the adapter. Vite deliberately hides cache metadata.
  for (let i = 0; i < masters.length; i++) {
    const result = await renderResponsive(await readFile(masters[i]), { ...options, cacheDir });
    assert.ok(result.variants.every((v, j) => v.cached && v.data.equals(reference[i][j].data)));
  }
  if (round === 0) {
    const server = await createServer({
      ...config,
      plugins: [plugin()],
      server: { middlewareMode: true, hmr: false },
      optimizeDeps: { noDiscovery: true },
    });
    try {
      await check((await server.ssrLoadModule("/entry.js")).default, true);
    } finally {
      await server.close();
    }
  }
  await rm(cacheDir, { recursive: true, force: true });
}

try {
  delete process.env.FERRISMA_CACHE_DIR;
  await mkdir(root);
  const imports = [];
  for (const [i, master] of masters.entries()) {
    await copyFile(master, join(root, i + ".jpg"));
    imports.push(`import i${i} from "./${i}.jpg?responsive";`);
    const { variants, crop } = await renderResponsive(await readFile(master), options);
    assert.deepEqual([crop.width, crop.height], sizes[i]);
    assert.deepEqual(
      variants.map((v) => v.width),
      widths,
    );
    reference.push(variants);
  }
  await writeFile(entry, [...imports, "export default [i0, i1, i2];"].join("\n"));
  console.log(
    JSON.stringify({
      encodedBytes: reference.flat().reduce((sum, v) => sum + v.data.length, 0),
      maxVariantManagedBytes: Math.max(...reference.flat().map((v) => v.report.peak_managed_bytes)),
    }),
  );
  // Round zero warms the toolchain. Each measured round rotates the order.
  for (const [round, order] of [
    [1, 2, 3],
    [1, 2, 3],
    [2, 3, 1],
    [3, 1, 2],
  ].entries())
    for (const concurrency of order) await pair(round, concurrency);
} finally {
  await rm(temp, { recursive: true, force: true });
}
