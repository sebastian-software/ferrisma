"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");

const ferrisma = require("../index.js");

const REPO_ROOT = path.resolve(__dirname, "..", "..", "..");
const DOG_JPG = path.join(
  REPO_ROOT,
  "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg",
);
const FLOWER_JPG = path.join(
  REPO_ROOT,
  "codecs/libjxl-rs/tests/data/decode-test/flower.png.im_q85_420.jpg",
);

test("capabilities reports compiled codecs and host info", () => {
  const caps = ferrisma.capabilities();
  assert.equal(typeof caps.version, "string");
  assert.equal(caps.jpegRead, true);
  assert.equal(caps.webpWrite, true);
  assert.equal(caps.icc, true);
});

test("inspect reads upright dimensions and ICC presence without decoding pixels", () => {
  const dog = fs.readFileSync(DOG_JPG);
  const meta = ferrisma.inspect(dog);
  assert.equal(meta.storedWidth, 4032);
  assert.equal(meta.storedHeight, 3024);
  assert.equal(meta.width, 3024);
  assert.equal(meta.height, 4032);
  assert.equal(meta.hasIcc, true);

  const flower = fs.readFileSync(FLOWER_JPG);
  const fMeta = ferrisma.inspect(flower);
  assert.equal(fMeta.width, 2268);
  assert.equal(fMeta.height, 1512);
  assert.equal(fMeta.hasIcc, false);
});

test("transcode converts mixed ICC and untagged JPEGs to WebP", async () => {
  const dog = fs.readFileSync(DOG_JPG);
  const out = await ferrisma.transcode(dog, {
    width: 400,
    height: 400,
    fit: "cover",
    format: "webp",
    webpQuality: 80,
    webpMethod: 4,
  });
  assert.equal(out.format, "webp");
  assert.equal(out.width, 400);
  assert.equal(out.height, 400);
  assert.ok(Buffer.isBuffer(out.data));
  assert.equal(out.data.subarray(0, 4).toString("ascii"), "RIFF");
  assert.equal(out.data.subarray(8, 12).toString("ascii"), "WEBP");
});

test("transcodeBatch processes multiple mixed images in one Rust Engine call", async () => {
  const dog = fs.readFileSync(DOG_JPG);
  const flower = fs.readFileSync(FLOWER_JPG);
  const res = await ferrisma.transcodeBatch([dog, flower], {
    width: 400,
    height: 400,
    fit: "cover",
    format: "webp",
  });
  assert.equal(res.failed, 0);
  assert.equal(res.items.length, 2);
  assert.equal(res.items[0].width, 400);
  assert.equal(res.items[1].width, 400);
  assert.ok(res.wallMs > 0);
});

test("runRecipe executes single-decode multi-format fanout", async () => {
  const caps = ferrisma.capabilities();
  const formats = caps.avifWrite ? ["webp", "avif"] : ["webp"];
  const flower = fs.readFileSync(FLOWER_JPG);
  const res = await ferrisma.runRecipe(flower, {
    variants: [
      { aspect: [16, 9], widths: [480, 960], formats },
      { aspect: [4, 3], widths: [320], formats },
    ],
  });
  assert.equal(res.decoderRequests, 1);
  assert.equal(res.targets.length, 3 * formats.length);
  if (caps.avifWrite) {
    assert.equal(res.resizeExecutions, 3);
    assert.equal(res.sharedIntermediateReuses, 3);
  }
});

test("runRecipeBatch fans out multiple images and ESM wrapper re-exports API", async () => {
  const caps = ferrisma.capabilities();
  const formats = caps.avifWrite ? ["webp", "avif"] : ["webp"];
  const dog = fs.readFileSync(DOG_JPG);
  const flower = fs.readFileSync(FLOWER_JPG);
  const batch = await ferrisma.runRecipeBatch([dog, flower], {
    variants: [{ aspect: [16, 9], widths: [480], formats }],
  });
  assert.equal(batch.items.length, 2);
  assert.equal(batch.items[0].decoderRequests, 1);
  assert.equal(batch.items[1].decoderRequests, 1);
  assert.equal(batch.items[0].targets.length, formats.length);
  assert.ok(batch.wallMs > 0);

  const esm = await import("../index.mjs");
  assert.equal(typeof esm.transcodeBatch, "function");
  assert.equal(esm.capabilities().version, caps.version);
});

test("sharpen works end-to-end and rejects invalid f64 options as InvalidArg before inspecting input", async () => {
  const flower = fs.readFileSync(FLOWER_JPG);
  const unsharp = await ferrisma.transcode(flower, {
    width: 400,
    height: 400,
    fit: "inside",
    format: "webp",
    webpQuality: 80,
    webpMethod: 4,
  });
  const sharp = await ferrisma.transcode(flower, {
    width: 400,
    height: 400,
    fit: "inside",
    format: "webp",
    webpQuality: 80,
    webpMethod: 4,
    sharpen: { sigma: 1.0, amount: 0.75, threshold: 0.01 },
  });
  assert.equal(sharp.width, unsharp.width);
  assert.equal(sharp.height, unsharp.height);
  assert.notDeepEqual(sharp.data, unsharp.data);

  // Invalid f64 values that would round back into bounds in f32 (or underflow to 0)
  // must reject with InvalidArg BEFORE input format detection on malformed input.
  const malformed = Buffer.from("not-an-image");
  for (const sharpen of [
    { amount: 5.00000001 },
    { sigma: 0.29999999 },
    { threshold: 1.00000001 },
    { amount: 1e-50 },
    { amount: 0 },
  ]) {
    await assert.rejects(
      () => ferrisma.transcode(malformed, { width: 64, height: 64, format: "webp", sharpen }),
      (err) => err && err.code === "InvalidArg" && /sharpen\./.test(err.message),
    );
    await assert.rejects(
      () =>
        ferrisma.transcodeBatch([malformed], { width: 64, height: 64, format: "webp", sharpen }),
      (err) => err && err.code === "InvalidArg" && /sharpen\./.test(err.message),
    );
    await assert.rejects(
      () =>
        ferrisma.runRecipe(malformed, {
          variants: [{ widths: [64], formats: ["webp"] }],
          sharpen,
        }),
      (err) => err && err.code === "InvalidArg" && /sharpen\./.test(err.message),
    );
    await assert.rejects(
      () =>
        ferrisma.runRecipeBatch([malformed], {
          variants: [{ widths: [64], formats: ["webp"] }],
          sharpen,
        }),
      (err) => err && err.code === "InvalidArg" && /sharpen\./.test(err.message),
    );
  }
});
