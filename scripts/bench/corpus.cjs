"use strict";

// Check the bytes behind a reviewable corpus inventory. This does not infer
// color, orientation, licensing, or image dimensions from file extensions.
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");

function validateLanes(manifest, byId) {
  if (manifest.lanes === undefined) return [];
  if (!Array.isArray(manifest.lanes)) throw new Error("lanes must be an array");
  const laneIds = new Set();
  const validated = [];
  for (const lane of manifest.lanes) {
    for (const key of ["lane_id", "image_id", "scene_id", "input_id", "crop_id"]) {
      if (typeof lane[key] !== "string" || !lane[key].trim()) {
        throw new Error(`lane missing ${key}`);
      }
    }
    if (laneIds.has(lane.lane_id)) throw new Error(`duplicate lane_id: ${lane.lane_id}`);
    laneIds.add(lane.lane_id);
    const img = byId.get(lane.image_id);
    if (!img) throw new Error(`lane ${lane.lane_id} references unknown image_id: ${lane.image_id}`);
    if (img.scene_id && lane.scene_id !== img.scene_id) {
      throw new Error(`lane ${lane.lane_id} scene_id mismatch`);
    }
    if (img.input_id && lane.input_id !== img.input_id) {
      throw new Error(`lane ${lane.lane_id} input_id mismatch`);
    }
    const hasCrop = lane.crop_rect !== null && lane.crop_rect !== undefined;
    if (hasCrop) {
      if (
        !Array.isArray(lane.crop_rect) ||
        lane.crop_rect.length !== 4 ||
        !lane.crop_rect.every((n) => Number.isInteger(n) && n >= 0) ||
        lane.crop_rect[2] <= 0 ||
        lane.crop_rect[3] <= 0
      ) {
        throw new Error(`lane ${lane.lane_id} has invalid crop_rect`);
      }
      if (lane.crop_id === "full") {
        throw new Error(`cropped lane ${lane.lane_id} must not use crop_id "full"`);
      }
      if (lane.derived_from_full_input !== true) {
        throw new Error(`cropped lane ${lane.lane_id} must set derived_from_full_input: true`);
      }
      if (lane.independent_input_photo !== false) {
        throw new Error(`cropped lane ${lane.lane_id} must set independent_input_photo: false`);
      }
      if (lane.proves_partial_decode !== false) {
        throw new Error(`cropped lane ${lane.lane_id} must set proves_partial_decode: false`);
      }
    } else if (lane.crop_id !== "full") {
      throw new Error(`uncropped lane ${lane.lane_id} must use crop_id "full"`);
    }
    validated.push({
      lane_id: lane.lane_id,
      image_id: lane.image_id,
      scene_id: lane.scene_id,
      input_id: lane.input_id,
      crop_id: lane.crop_id,
      crop_rect: hasCrop ? lane.crop_rect : null,
      derived_from_full_input: Boolean(lane.derived_from_full_input),
      independent_input_photo: Boolean(lane.independent_input_photo),
      proves_partial_decode: Boolean(lane.proves_partial_decode),
    });
  }
  return validated;
}

function verify(manifestPath, root) {
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  if (manifest.schema !== 1 || !Array.isArray(manifest.images) || !manifest.images.length) {
    throw new Error("expected a nonempty schema 1 corpus");
  }
  const ids = new Set();
  const files = new Set();
  const byId = new Map();
  const results = [];
  for (const entry of manifest.images) {
    for (const key of ["id", "path", "sha256", "source", "license", "role", "description"]) {
      if (typeof entry[key] !== "string" || !entry[key].trim()) throw new Error(`missing ${key}`);
    }
    for (const optKey of ["scene_id", "input_id", "color_profile"]) {
      if (entry[optKey] !== undefined && (typeof entry[optKey] !== "string" || !entry[optKey].trim())) {
        throw new Error(`invalid ${optKey}: ${entry.id}`);
      }
    }
    if (ids.has(entry.id) || files.has(entry.path)) throw new Error(`duplicate corpus entry: ${entry.id}`);
    ids.add(entry.id);
    files.add(entry.path);
    byId.set(entry.id, entry);
    if (!/^[a-f0-9]{64}$/.test(entry.sha256)) throw new Error(`invalid SHA-256: ${entry.id}`);
    if (!new Set(["photo", "correctness-only"]).has(entry.role)) throw new Error(`invalid role: ${entry.id}`);
    const file = path.resolve(root, entry.path);
    const relative = path.relative(root, file);
    if (!relative || relative === ".." || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) {
      throw new Error(`path outside corpus root: ${entry.path}`);
    }
    const actual = crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
    if (actual !== entry.sha256) throw new Error(`SHA-256 mismatch: ${entry.id}`);
    results.push({
      id: entry.id,
      ...(entry.scene_id ? { scene_id: entry.scene_id } : {}),
      ...(entry.input_id ? { input_id: entry.input_id } : {}),
      path: entry.path,
      sha256: actual,
    });
  }
  const lanes = validateLanes(manifest, byId);
  return { schema: 1, images: results, ...(lanes.length ? { lanes } : {}) };
}

if (require.main === module) {
  try {
    if (process.argv.length !== 4) throw new Error("usage: node corpus.cjs MANIFEST ROOT");
    process.stdout.write(`${JSON.stringify(verify(process.argv[2], path.resolve(process.argv[3])), null, 2)}\n`);
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  }
}
module.exports = { verify };
