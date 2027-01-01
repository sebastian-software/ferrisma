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

// A good image next to inputs that fail at each step: format detection, header
// inspection for the "auto" profile policy, and decoding.
function mixedBatch() {
  const flower = fs.readFileSync(FLOWER_JPG);
  return [
    Buffer.from("not-an-image"),
    flower,
    Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00]),
    flower.subarray(0, 4096),
    flower,
  ];
}
const GOOD = [1, 4];

async function rejection(promise) {
  return promise.then(
    () => assert.fail("expected a rejection"),
    (err) => err,
  );
}

// Each failed input has to give what the single call gives, and nothing that
// looks like an output.
async function assertMixedResult(res, inputs, single) {
  assert.equal(res.items.length, inputs.length);
  assert.equal(res.failed, inputs.length - GOOD.length);
  for (const [index, item] of res.items.entries()) {
    if (GOOD.includes(index)) {
      assert.ok(!("error" in item), `item ${index}`);
      continue;
    }
    assert.deepEqual(Object.keys(item), ["error"], `item ${index}`);
    const expected = await rejection(single(inputs[index]));
    assert.equal(item.error.code, expected.code);
    assert.equal(item.error.message, expected.message);
  }
  assert.deepEqual(
    res.items.map((item) => item.error?.kind),
    ["unsupported-input", undefined, "malformed-input", "malformed-input", undefined],
  );
  assert.equal(res.items[0].error.code, "InvalidArg");
  assert.equal(res.items[2].error.code, "GenericFailure");
}

test("transcodeBatch returns failed inputs in place and keeps the other outputs", async () => {
  const inputs = mixedBatch();
  const options = { width: 64, height: 64, fit: "cover", format: "webp" };
  const single = await ferrisma.transcode(inputs[1], options);
  for (const threads of [1, 3]) {
    const res = await ferrisma.transcodeBatch(inputs, options, threads);
    await assertMixedResult(res, inputs, (input) => ferrisma.transcode(input, options));
    for (const index of GOOD) assert.deepEqual(res.items[index].data, single.data);
    assert.ok(res.peakManagedBytes > 0);
  }

  const none = await ferrisma.transcodeBatch([inputs[0], inputs[2]], options);
  assert.equal(none.failed, 2);
  assert.ok(none.items.every((item) => item.error));
  assert.deepEqual((await ferrisma.transcodeBatch([], options)).items, []);
});

test("runRecipeBatch returns failed inputs in place with every scheduler", async () => {
  const inputs = mixedBatch();
  const formats = ferrisma.capabilities().avifWrite ? ["webp", "avif"] : ["webp"];
  const recipe = { variants: [{ widths: [64], formats }] };
  const single = await ferrisma.runRecipe(inputs[1], recipe);
  // 0: one shared engine, 1: one worker, 3: several workers.
  for (const parallel of [0, 1, 3]) {
    const res = await ferrisma.runRecipeBatch(inputs, recipe, 2, parallel);
    assert.equal(res.parallel, parallel);
    await assertMixedResult(res, inputs, (input) => ferrisma.runRecipe(input, recipe));
    for (const index of GOOD) assert.deepEqual(res.items[index].targets, single.targets);
  }
});

test("wrong options reject a batch before any input is read", async () => {
  const inputs = [Buffer.from("not-an-image")];
  for (const [options, message] of [
    [{ inputFormat: "bmp" }, /unsupported input format 'bmp'/],
    [{ profilePolicy: "guess" }, /invalid profilePolicy 'guess'/],
  ]) {
    for (const call of [
      () => ferrisma.transcodeBatch(inputs, { format: "webp", ...options }),
      () =>
        ferrisma.runRecipeBatch(inputs, {
          variants: [{ widths: [64], formats: ["webp"] }],
          ...options,
        }),
    ]) {
      const err = await rejection(call());
      assert.equal(err.code, "InvalidArg");
      assert.match(err.message, message);
    }
  }
});

test("recipes reject encoder settings out of range like transcode does", async () => {
  const flower = fs.readFileSync(FLOWER_JPG);
  // Each value is in range after wrapping to 8 bits: 4, 44, 6 and 8.
  for (const [name, value, format] of [
    ["webpMethod", 260, "webp"],
    ["avifQuality", 300, "avif"],
    ["avifSpeed", 262, "avif"],
    ["avifDepth", 264, "avif"],
  ]) {
    const recipe = { variants: [{ widths: [64], formats: ["webp"] }], [name]: value };
    for (const call of [
      () => ferrisma.transcode(flower, { width: 64, format, [name]: value }),
      () => ferrisma.runRecipe(flower, recipe),
      () => ferrisma.runRecipeBatch([flower], recipe),
    ]) {
      const err = await rejection(call());
      assert.equal(err.code, "InvalidArg", name);
      assert.equal(err.message, `${name} out of range`);
    }
  }
});

test("recipes with a single output format work and match the mixed recipe", async (t) => {
  const caps = ferrisma.capabilities();
  const formats = ["webp", "avif", "jxl"].filter((format) => caps[`${format}Write`]);
  const flower = fs.readFileSync(FLOWER_JPG);
  const recipe = (names) => ({ variants: [{ widths: [64], formats: names }] });

  for (const format of formats) {
    // Leaving out the other formats must not change the encoder settings.
    const expected = async () => {
      const mixed = await ferrisma.runRecipe(flower, recipe(formats));
      return mixed.targets.filter((target) => target.format === format);
    };
    await t.test(`runRecipe: ${format}`, async () => {
      const single = await ferrisma.runRecipe(flower, recipe([format]));
      assert.equal(single.targets.length, 1);
      assert.deepEqual(single.targets, await expected());
    });
    await t.test(`runRecipeBatch: ${format}`, async () => {
      const targets = await expected();
      for (const parallel of [0, 1, 2]) {
        const batch = await ferrisma.runRecipeBatch([flower, flower], recipe([format]), 2, parallel);
        assert.equal(batch.failed, 0, batch.items[0].error?.message);
        for (const item of batch.items) assert.deepEqual(item.targets, targets);
      }
    });
  }
});

// ADR-0042: an option without effect is refused, not ignored.
test("recipes refuse encoder options for a format that no variant emits", async () => {
  const caps = ferrisma.capabilities();
  const flower = fs.readFileSync(FLOWER_JPG);
  for (const [format, options] of [
    ["jxl", { webpQuality: 80 }],
    ["jxl", { webpMethod: 4 }],
    ["webp", { avifQuality: 60 }],
    ["webp", { avifSpeed: 6 }],
    ["webp", { avifChroma: "420" }],
    ["webp", { avifDepth: 8 }],
  ]) {
    if (!caps[`${format}Write`]) continue;
    const recipe = { variants: [{ widths: [64], formats: [format] }], ...options };
    const err = await rejection(ferrisma.runRecipe(flower, recipe));
    assert.match(err.message, /encoder override is set, but no recipe variant emits/);
    const batch = await ferrisma.runRecipeBatch([flower], recipe);
    assert.equal(batch.failed, 1);
    assert.equal(batch.items[0].error.kind, "invalid-options");
    assert.equal(batch.items[0].error.message, err.message);
  }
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
