import "./webp-settings.mjs";
import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, readdir, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { build, createServer } from "vite";
import { renderResponsive } from "ferrisma/responsive";
import { responsiveImages } from "ferrisma/vite";

const jpeg = await readFile(
  new URL("../../../tests/fixtures/orientation/jpeg-6.jpg", import.meta.url),
);
const crop = { left: 0, top: 0, width: 16, height: 24 };
const options = { widths: [8, 24], crop };

async function fixture(t) {
  const root = await mkdtemp(join(tmpdir(), "ferrisma fixture "));
  t.after(() => rm(root, { recursive: true, force: true }));
  await writeFile(join(root, "photo.jpg"), jpeg);
  await writeFile(
    join(root, "entry.js"),
    'import image from "./photo.jpg?responsive"; export default image;',
  );
  return root;
}

// Protocol double. Real orientation and codec coverage run with FERRISMA_BIN.
async function worker(root, body) {
  const binary = join(root, "mock worker");
  await writeFile(
    binary,
    `#!/usr/bin/env node
    const input = JSON.parse(require("node:fs").readFileSync(0, "utf8"))
    ${body}`,
    { mode: 0o700 },
  );
  return binary;
}

test("rejects ambiguous framing and cache options before invoking the worker", async () => {
  for (const margin of [NaN, Infinity, -Infinity, -0.01, 0.5]) {
    await assert.rejects(renderResponsive(jpeg, { margin }), /finite margin/);
  }
  for (const cacheDir of ["", "./relative"]) {
    await assert.rejects(renderResponsive(jpeg, { cacheDir }), /absolute Ferrisma cache/);
  }
});

test(
  "adapter validates sizes, crop, worker failures and incomplete responses",
  {
    skip: process.platform === "win32",
  },
  async (t) => {
    const root = await fixture(t);
    await assert.rejects(renderResponsive(jpeg, { widths: [0] }), /widths/);
    await assert.rejects(renderResponsive(jpeg, { binary: "./bad" }), /absolute/);
    await assert.rejects(renderResponsive(jpeg, { binary: join(root, "absent") }), /ENOENT/);
    for (const [body, message] of [
      [
        'console.log(JSON.stringify({version:1,crop:input.crop,variants:[{width:8,height:12,cached:false,format:"webp",data:"YQ==",discarded:[],report:{peak_managed_bytes:-1}}]}))',
        /unexpected Ferrisma rendition/,
      ],
      ['console.error("unsupported profile"); process.exit(1)', /unsupported profile/],
      ['console.log("broken")', /Invalid JSON/],
      [
        'console.log(JSON.stringify({version:1,crop:input.crop,variants:[{width:8,height:12,cached:false,format:"webp",data:"YQ==",discarded:[]}]}))',
        /format mismatch/,
      ],
      [
        "console.log(JSON.stringify({version:1,crop:{...input.crop,width:14},variants:[]}))",
        /unexpected crop/,
      ],
      ["console.log(JSON.stringify({version:1,crop:input.crop,variants:[]}))", /Missing/],
    ]) {
      const binary = await worker(root, body);
      await assert.rejects(
        renderResponsive(jpeg, { ...options, formats: ["webp"], binary }),
        message,
      );
    }
  },
);

test(
  "serve and build AVIF by default with the project base and no original",
  {
    skip: process.platform === "win32" && !process.env.FERRISMA_BIN,
  },
  async (t) => {
    const root = await fixture(t);
    const binary =
      process.env.FERRISMA_BIN ??
      (await worker(
        root,
        `
    if (input.version !== 1 || input.formats.join() !== "avif" || input.image.length !== ${jpeg.toString("base64").length}) process.exit(1);
    const variants = [16,8].map(width => ({
      width, height: width*1.5, cached:false, discarded:[], format:"avif",
      data:Buffer.from("____ftypavif" + width).toString("base64")
    }));
    console.log(JSON.stringify({version:1,crop:input.crop,variants}));`,
      ));
    const config = {
      root,
      base: "/site/",
      configFile: false,
      logLevel: "silent",
      plugins: [
        responsiveImages({
          ...options,
          binary,
          forImage: (name) => {
            assert.ok(["photo.jpg", "second.jpg"].includes(name));
            return { sizes: "50vw" };
          },
        }),
      ],
    };
    const server = await createServer({
      ...config,
      server: { middlewareMode: true, hmr: false },
      optimizeDeps: { noDiscovery: true },
    });
    try {
      const { default: dev } = await server.ssrLoadModule("/entry.js");
      assert.equal(dev.sizes, "50vw");
      assert.match(dev.src, /^data:image\/avif;base64,/);
      assert.deepEqual(dev.sources, [{ type: "image/avif", sizes: "50vw", srcset: dev.srcset }]);
      assert.match(dev.srcset, / 8w, .* 16w$/);
      assert.equal(dev.width, 16);
      assert.ok(Array.isArray(dev.discarded));
      assert.match((await server.transformRequest("/photo.jpg?responsive")).code, /srcset/);
      assert.equal(dev.height, 24);
    } finally {
      await server.close();
    }
    await writeFile(join(root, "second.jpg"), jpeg);
    await writeFile(
      join(root, "entry.js"),
      'import image from "./photo.jpg?responsive"; export default image; export { default as second } from "./second.jpg?responsive";',
    );
    await build({
      ...config,
      build: {
        lib: { entry: join(root, "entry.js"), formats: ["es"], fileName: () => "bundle.mjs" },
      },
    });
    const dir = join(root, "dist");
    const { default: image, second } = await import(pathToFileURL(join(dir, "bundle.mjs")));
    assert.deepEqual(image, second);
    assert.equal(
      (await readdir(dir, { recursive: true })).filter((p) => p.endsWith(".avif")).length,
      2,
    );
    assert.ok(!("cached" in image));
    assert.match(image.src, /^\/site\//);
    assert.match(image.srcset, / 8w, .* 16w$/);
    for (const entry of image.srcset.split(", ")) {
      const bytes = await readFile(join(dir, entry.split(" ")[0].slice("/site/".length)));
      assert.equal(bytes.toString("ascii", 4, 12), "ftypavif");
    }
    assert.equal(
      (await readdir(dir, { recursive: true })).some((p) => p.endsWith(".jpg")),
      false,
    );
  },
);

test(
  "local imports cannot escape the root or copy a master from public",
  {
    skip: process.platform === "win32",
  },
  async (t) => {
    const root = await fixture(t);
    const publicDir = join(root, "public");
    await mkdir(publicDir);
    const plugin = responsiveImages();
    plugin.configResolved({ root, publicDir });
    await writeFile(join(publicDir, "p.jpg"), jpeg);
    await symlink(join(publicDir, "p.jpg"), join(root, "alias.jpg"));
    await assert.rejects(plugin.load(join(root, "alias.jpg?responsive")), /outside public/);
    const other = await fixture(t);
    await assert.rejects(plugin.load(join(other, "photo.jpg?responsive")), /inside the project/);
  },
);

test(
  "the actual worker auto-orients a JPEG and caps widths",
  { skip: !process.env.FERRISMA_BIN },
  async () => {
    const result = await renderResponsive(jpeg, { widths: options.widths });
    assert.deepEqual(result.crop, crop);
    for (const variant of result.variants) {
      assert.equal(variant.format, "avif");
      assert.equal(variant.data.toString("ascii", 4, 12), "ftypavif");
    }
    assert.deepEqual(
      result.variants.map(({ width, height }) => [width, height]),
      [
        [8, 12],
        [16, 24],
      ],
    );
  },
);

test(
  "the worker reuses variants across adapter calls independently of Vite",
  {
    skip: !process.env.FERRISMA_BIN,
  },
  async (t) => {
    const root = await fixture(t);
    const settings = { cacheDir: join(root, "cache"), widths: [8], formats: ["webp", "jpeg"] };
    const cold = await renderResponsive(jpeg, settings);
    const warm = await renderResponsive(jpeg, { ...settings, widths: [8, 24] });
    assert.deepEqual(
      cold.variants.map((v) => v.cached),
      [false, false],
    );
    for (const { width, format, cached, data, report } of warm.variants) {
      assert.equal(cached, width === 8);
      assert.ok(report.peak_managed_bytes > 0);
      if (cached) {
        const original = cold.variants.find((v) => v.format === format);
        assert.deepEqual(data, original.data);
        assert.deepEqual(report, original.report);
      }
    }
  },
);

test("malformed framing is rejected before spawning a worker", async (t) => {
  const childProcess = (await import("node:child_process")).default;
  const { syncBuiltinESMExports } = await import("node:module");
  const spawn = t.mock.method(childProcess, "execFile", () => {
    throw new Error("worker unexpectedly started");
  });
  syncBuiltinESMExports();
  t.after(() => {
    spawn.mock.restore();
    syncBuiltinESMExports();
  });
  const circular = { x: 0.5, y: 0.5 };
  circular.size = circular;
  for (const bad of [
    { core: { x: 1n, y: 0.5, size: 0.25 } },
    { core: circular },
    { core: Infinity },
    { frame: NaN },
    { frame: [0, 0, 1, 1] },
    { crop: Infinity },
    { ratio: NaN },
    { ratio: [1, Infinity] },
    { ratio: [1] },
    { core: { x: 0.2, y: 0.3, size: NaN } },
  ])
    await assert.rejects(renderResponsive(jpeg, bad), /Expected/);
  assert.equal(spawn.mock.callCount(), 0);
});

test("input failures terminate the worker and wait for exit", async (t) => {
  const childProcess = (await import("node:child_process")).default;
  const { syncBuiltinESMExports } = await import("node:module");
  const { EventEmitter } = await import("node:events");
  let exited = 0;
  let killed = 0;
  let synchronous = true;
  const spawn = t.mock.method(childProcess, "execFile", (_bin, _argv, _options, done) => {
    const stdin = new EventEmitter();
    stdin.end = () => {
      const error = new Error("input failed");
      if (synchronous) throw error;
      queueMicrotask(() => stdin.emit("error", error));
    };
    return {
      stdin,
      kill() {
        killed++;
        setImmediate(() => {
          exited++;
          done(new Error("worker terminated"), "", "");
        });
      },
    };
  });
  syncBuiltinESMExports();
  t.after(() => {
    spawn.mock.restore();
    syncBuiltinESMExports();
  });
  for (const n of [1, 2]) {
    synchronous = n === 1;
    await assert.rejects(renderResponsive(jpeg), /input failed/);
    assert.equal(killed, n);
    assert.equal(exited, n);
  }
});
