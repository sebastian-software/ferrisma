import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { codeLines, readRelease } from "./foundry-data.ts";

const read = (file: string) => readFileSync(new URL(file, import.meta.url), "utf8");

test("the released version comes from the release manifest", () => {
  assert.equal(readRelease('{".": "1.2.3"}'), "1.2.3");
  assert.throws(() => readRelease("{}"), /Unexpected release/);
});

test("highlighted code must carry the theme's colors", () => {
  assert.equal(
    codeLines('<pre><code><span style="color:#fff">x</span></code></pre>'),
    '<span style="color:#fff">x</span>',
  );
  assert.throws(() => codeLines("<pre><code>x</code></pre>"), /no colored code/);
});

test("the recipe crate and the recorded diagnostics name one Ferrisma release", () => {
  const pin = /version = "=([\d.]+)"/.exec(read("../recipe/Cargo.toml"))?.[1];
  const { release, runs, chart } = JSON.parse(read("../app/diagnostics.json"));
  assert.equal(release, pin);
  assert.equal(
    runs.untagged.failure,
    "failure: kind=unsupported-color reason=color-signal-missing",
  );
  assert.equal(runs.untagged.exit, 1);
  assert.deepEqual(chart.fields[0], { linear: [188, 188, 188], encoded: [128, 128, 128] });
});
