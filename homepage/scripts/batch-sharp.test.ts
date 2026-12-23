import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { BATCH_SHARP } from "../app/batch-sharp.ts";
import { JPEG_CALIBRATION } from "../app/jpeg-calibration.ts";

const readRepo = (relPath: string) =>
  readFileSync(new URL(`../../${relPath}`, import.meta.url), "utf8");

test("JPEG_CALIBRATION matches docs/benchmarks/quality-calibration-jpeg-2026-12-22.json", () => {
  const json = JSON.parse(readRepo("docs/benchmarks/quality-calibration-jpeg-2026-12-22.json"));
  for (const enc of ["jpeg_420", "jpeg_444"] as const) {
    for (const band of ["low", "medium", "high"] as const) {
      assert.equal(
        JPEG_CALIBRATION.summary1x[enc][band].median_knob,
        json.summary_1x[enc][band].median_knob,
      );
      assert.equal(
        JPEG_CALIBRATION.summary1x[enc][band].min_knob,
        json.summary_1x[enc][band].min_knob,
      );
      assert.equal(
        JPEG_CALIBRATION.summary1x[enc][band].max_knob,
        json.summary_1x[enc][band].max_knob,
      );
    }
  }
  assert.deepEqual(JPEG_CALIBRATION.recommendedTable, json.recommended_table.jpeg);
});

test("BATCH_SHARP traces to its committed benchmark record with zero failures or dimension mismatches", () => {
  const record = readRepo(BATCH_SHARP.recordPath);
  assert.ok(record.includes(BATCH_SHARP.runId), "record must cite the CI run ID");
  assert.ok(record.includes(BATCH_SHARP.commit), "record must cite the commit SHA");
  assert.equal(BATCH_SHARP.platforms.length, 3);
  assert.equal(BATCH_SHARP.scenarios.length, 4);

  for (const platform of BATCH_SHARP.platforms) {
    assert.ok(record.includes(platform.runner), `record must include runner ${platform.runner}`);
    for (const scenario of BATCH_SHARP.scenarios) {
      const run = platform.scenarios[scenario.id];
      assert.equal(run.chartRows.length, 7, `${platform.id}/${scenario.id} needs 7 chart rows`);
      assert.deepEqual(
        run.chartRows.map((r) => r.id),
        [
          "ferrisma-rust",
          "ferrisma-node",
          "sharp-parity",
          "sharp-defaults",
          "rust-diy",
          "napi-rs-image",
          "magick-wasm",
        ],
      );
      assert.equal(run.chartRows[0]?.ratio, 1);
      const minFerrismaWall = Math.min(
        ...run.allRows.filter((r) => r.tool === "ferrisma").map((r) => r.wallSeconds),
      );
      assert.equal(run.chartRows[0]?.wallSeconds, minFerrismaWall);
      for (const row of run.chartRows) {
        assert.equal(row.failed, 0);
        assert.equal(row.dimMismatches, 0);
        assert.ok(row.wallSeconds > 0);
        assert.ok(row.peakRssMiB > 0);
      }
      for (const row of run.allRows) {
        assert.equal(row.failed, 0);
        assert.equal(row.dimParityOk, true);
      }
    }
  }
});
