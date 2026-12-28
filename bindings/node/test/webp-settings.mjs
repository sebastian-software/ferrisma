import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { renderResponsive } from "ferrisma/responsive";
import { responsiveImages } from "ferrisma/vite";

const source = new URL("../../../tests/fixtures/decoder-work/paris-420.jpg", import.meta.url);
const jpeg = await readFile(source);
const request = { formats: ["webp"], widths: [100] };

test("reject invalid WebP settings before invoking the worker", async () => {
  for (const webp of [
    null,
    [],
    "preview",
    new Date(),
    { effort: 2 },
    { quality: "76" },
    { method: NaN },
    { quality: Infinity },
    { method: -1 },
    { method: 7 },
    { method: 2.5 },
    { quality: 0 },
    { quality: null },
    { quality: 101 },
    { quality: 76.5 },
  ]) {
    await assert.rejects(renderResponsive(jpeg, { ...request, webp }), /WebP/);
  }
  for (const formats of [undefined, ["avif"], ["jpeg"]]) {
    await assert.rejects(
      renderResponsive(jpeg, { formats, webp: { method: 2 } }),
      /require webp in formats/,
    );
  }
});

test(
  "reuse a published WebP across preview renders and Vite per-image overrides",
  { skip: !process.env.FERRISMA_BIN },
  async (t) => {
    const cacheDir = await mkdtemp(join(tmpdir(), "webp-cache-"));
    t.after(() => rm(cacheDir, { recursive: true, force: true }));
    const render = async (webp) =>
      (await renderResponsive(jpeg, { ...request, cacheDir, webp })).variants[0];
    const published = await render();
    assert.equal(published.cached, false);
    const preview = { method: 2, quality: 76 };
    const draft = await render(preview);
    assert.equal(draft.cached, false);
    assert.notDeepEqual(draft.data, published.data);
    assert.equal((await render(preview)).cached, true);
    const reused = await render({ quality: 75, method: 4 });
    assert.equal(reused.cached, true);
    assert.deepEqual(reused.data, published.data);

    const plugin = responsiveImages({
      ...request,
      cacheDir,
      webp: { method: 4, quality: 75 },
      forImage: () => ({ webp: preview }),
    });
    plugin.configResolved({
      root: fileURLToPath(new URL(".", source)),
      command: "serve",
    });
    const result = await plugin.load.call(
      { addWatchFile() {} },
      fileURLToPath(source) + "?responsive",
    );
    assert.ok(result.includes(draft.data.toString("base64")));
    assert.ok(!result.includes(published.data.toString("base64")));
  },
);
