"use strict";
const { test } = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { verify } = require("./corpus.cjs");

test("corpus verification rejects changed, missing, duplicate and escaping files", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "ferrisma-corpus-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.writeFileSync(path.join(root, "image"), "abc");
  const entry = { id: "test", path: "image", sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", source: "source", license: "license", role: "photo", description: "test" };
  const manifest = path.join(root, "manifest.json");
  const write = (images) => fs.writeFileSync(manifest, JSON.stringify({ schema: 1, images }));
  write([entry]);
  assert.equal(verify(manifest, root).images.length, 1);
  fs.writeFileSync(path.join(root, "image"), "changed");
  assert.throws(() => verify(manifest, root), /SHA-256 mismatch/);
  fs.unlinkSync(path.join(root, "image"));
  assert.throws(() => verify(manifest, root), /ENOENT/);
  write([entry, entry]);
  fs.writeFileSync(path.join(root, "image"), "abc");
  assert.throws(() => verify(manifest, root), /duplicate/);
  write([{ ...entry, path: "../outside" }]);
  assert.throws(() => verify(manifest, root), /outside corpus root/);
});

test("corpus verification separates scene, input, and crop identities and guards derived crop claims", (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "ferrisma-corpus-lanes-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.writeFileSync(path.join(root, "photo.jpg"), "abc");
  const entry = {
    id: "beach",
    scene_id: "scene-beach",
    input_id: "beach-60mp-jpeg",
    path: "photo.jpg",
    sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    source: "source",
    license: "license",
    role: "photo",
    description: "60.2 MP photo",
  };
  const validCropLane = {
    lane_id: "beach-48",
    image_id: "beach",
    scene_id: "scene-beach",
    input_id: "beach-60mp-jpeg",
    crop_id: "center-8000x6000",
    crop_rect: [752, 168, 8000, 6000],
    derived_from_full_input: true,
    independent_input_photo: false,
    proves_partial_decode: false,
  };
  const manifest = path.join(root, "manifest.json");
  const write = (lanes) => fs.writeFileSync(manifest, JSON.stringify({ schema: 1, images: [entry], lanes }));

  write([validCropLane]);
  const res = verify(manifest, root);
  assert.equal(res.lanes.length, 1);
  assert.equal(res.lanes[0].crop_id, "center-8000x6000");

  // Reject claiming a derived crop is an independent photograph
  write([{ ...validCropLane, independent_input_photo: true }]);
  assert.throws(() => verify(manifest, root), /independent_input_photo: false/);

  // Reject claiming a derived crop proves partial decoding
  write([{ ...validCropLane, proves_partial_decode: true }]);
  assert.throws(() => verify(manifest, root), /proves_partial_decode: false/);

  // Reject scene_id mismatch
  write([{ ...validCropLane, scene_id: "other-scene" }]);
  assert.throws(() => verify(manifest, root), /scene_id mismatch/);

  // Reject cropped lane labeled "full"
  write([{ ...validCropLane, crop_id: "full" }]);
  assert.throws(() => verify(manifest, root), /must not use crop_id "full"/);
});
