import assert from "node:assert/strict";
import childProcess from "node:child_process";
import { EventEmitter, on } from "node:events";
import { writeFileSync } from "node:fs";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { syncBuiltinESMExports } from "node:module";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { test } from "node:test";
import { responsiveImages } from "ferrisma/vite";

const GiB = 1024 ** 3;
test("invalid admission limits fail at plugin construction", () => {
  for (const concurrency of [0, -1, 1.5, 17, Infinity, NaN, "2", null])
    assert.throws(() => responsiveImages({ concurrency }), /concurrency/);
  for (const memoryBudgetBytes of [GiB - 1, 2 * GiB + 0.1, 2 ** 53, Infinity, NaN, "2", null])
    assert.throws(() => responsiveImages({ memoryBudgetBytes }), /memoryBudgetBytes/);
});

// Hold each response until the test releases it, without timing assumptions.
async function fixture(t, options) {
  const root = await mkdtemp(join(tmpdir(), "vite-queue-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  const files = ["a", "b", "c", "d"].map((id) => join(root, id + ".jpg"));
  await Promise.all(files.map((file) => writeFile(file, basename(file))));

  const worker = new EventEmitter();
  const messages = on(worker, "request");
  const exec = t.mock.method(childProcess, "execFile", (_bin, _args, _options, callback) => ({
    stdin: {
      on() {},
      end(json) {
        const input = JSON.parse(json);
        assert.equal(input.concurrency, undefined);
        assert.equal(input.memoryBudgetBytes, undefined);
        const name = Buffer.from(input.image, "base64").toString();
        const data = Buffer.from("____ftypavif" + name).toString("base64");
        const reply = {
          version: 1,
          crop: { left: 0, top: 0, width: 8, height: 8 },
          variants: [{ width: 8, height: 8, format: "avif", cached: false, discarded: [], data }],
        };
        worker.emit("request", {
          name,
          succeed: () => callback(null, JSON.stringify(reply), ""),
          fail: () => callback(new Error("worker error"), "", "worker error"),
        });
      },
    },
  }));
  syncBuiltinESMExports();
  t.after(() => {
    exec.mock.restore();
    syncBuiltinESMExports();
    return messages.return();
  });

  const plugin = responsiveImages({ widths: [8], ...options });
  plugin.configResolved({ root, command: "build" });
  const watched = [];
  const load = (index, emitFile = () => "asset") =>
    plugin.load.call(
      { addWatchFile: (file) => watched.push(basename(file)), emitFile },
      files[index] + "?responsive",
    );
  return { load, watched, files, next: async () => (await messages.next()).value[0] };
}

test("concurrency and budget jointly bound active masters and hand off slots in FIFO order", async (t) => {
  for (const [name, options] of [
    ["count", { concurrency: 2, memoryBudgetBytes: 4 * GiB }],
    ["budget", { concurrency: 4, memoryBudgetBytes: 3 * GiB - 1 }],
    ["default budget", { concurrency: 4 }],
  ]) {
    await t.test(name, async (t) => {
      const { load, watched, files, next } = await fixture(t, options);
      const all = Promise.all([0, 1, 2, 3].map((i) => load(i)));
      const a = await next();
      const b = await next();
      assert.deepEqual([a.name, b.name].sort(), ["a.jpg", "b.jpg"]);
      assert.deepEqual([...watched].sort(), ["a.jpg", "b.jpg"]);
      // Queued pixels must not be read before admission.
      await writeFile(files[2], "replacement.jpg");
      b.succeed();
      const c = await next();
      assert.equal(c.name, "replacement.jpg");
      a.succeed();
      const d = await next();
      assert.equal(d.name, "d.jpg");
      d.succeed();
      c.succeed();
      assert.equal((await all).length, 4);
      assert.deepEqual(watched.slice(2), ["c.jpg", "d.jpg"]);
    });
  }
});

test("serial by default, releases after read, worker and emission failures", async (t) => {
  const { load, watched, files, next } = await fixture(t, {
    forImage(file) {
      if (file === "b.jpg") writeFileSync(files[1], "the file grew");
      return { concurrency: 16, memoryBudgetBytes: 16 * GiB };
    },
  });
  const all = Promise.all([
    assert.rejects(load(0), /worker error/),
    assert.rejects(load(1), /changed size/),
    assert.rejects(
      load(2, () => {
        throw new Error("emit failed");
      }),
      /emit failed/,
    ),
    load(3),
  ]);
  const first = await next();
  assert.deepEqual(watched, ["a.jpg"]);
  first.fail();
  const third = await next();
  assert.equal(third.name, "c.jpg");
  third.succeed();
  const fourth = await next();
  assert.equal(fourth.name, "d.jpg");
  fourth.succeed();
  assert.match((await all)[3], /ROLLUP_FILE_URL_asset/);
  assert.deepEqual(watched, ["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
});
