import assert from "node:assert/strict";
import { readFileSync, statSync } from "node:fs";
import { test } from "node:test";
import { SAMPLES } from "../app/samples.ts";

type Target = { width: number; format: string; bytes: number };
type Run = { requests: number; files: Target[] };
const runs: Run[] = JSON.parse(
  readFileSync(new URL("../app/recipe-runs.json", import.meta.url), "utf8"),
);

test("the recipe records one decoder request and matches every downloadable file", () => {
  assert.deepEqual(
    runs.map((run) => run.files.length),
    [6, 4],
  );
  for (const [index, run] of runs.entries()) {
    assert.equal(run.requests, 1);
    const expected = new Set(
      [480, 960, 1440].slice(0, 3 - index).flatMap((width) => [width + ".webp", width + ".avif"]),
    );
    for (const file of run.files) {
      const name = file.width + "." + file.format;
      assert.ok(expected.delete(name), name);
      assert.equal(statSync(new URL("../public/recipe/" + name, import.meta.url)).size, file.bytes);
    }
    assert.equal(expected.size, 0);
  }
});

test("the highlighted widths match the recorded runs", () => {
  const widths = [SAMPLES.threeWidths, SAMPLES.twoWidths].flatMap((sample) =>
    [...sample.matchAll(/\.widths\(\[([\d, ]+)\]\)/g)].map((match) => match[1]),
  );
  assert.deepEqual(
    widths,
    runs.map((run) =>
      run.files
        .filter((file) => file.format === "webp")
        .map((file) => file.width)
        .join(", "),
    ),
  );
});
