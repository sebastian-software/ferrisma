import { execFile } from "node:child_process";
import { isAbsolute } from "node:path";

const supported = new Set(["avif", "webp", "jpeg"]);
const positive = (v) => Number.isSafeInteger(v) && v > 0;
const fields = ["left", "top", "width", "height"];

// Keep paths and pixel bytes out of argv and out of any shell command.
function invoke(request, binary, cacheDir) {
  // Serialize before spawning so a rejected request cannot leave a worker waiting for stdin.
  const body = JSON.stringify(request);
  return new Promise((resolve, reject) => {
    let writeError;
    const child = execFile(
      binary,
      [],
      {
        windowsHide: true,
        timeout: 120_000,
        maxBuffer: 96 * 1024 * 1024,
        env: cacheDir ? { ...process.env, FERRISMA_CACHE_DIR: cacheDir } : process.env,
      },
      (error, stdout, stderr) => {
        if (writeError && writeError.code !== "EPIPE") {
          reject(writeError);
          return;
        }
        if (error) {
          const detail = stderr.trim().slice(0, 1024) || error.code || error.signal;
          reject(new Error(`ferrisma-responsive failed: ${detail}`, { cause: error }));
          return;
        }
        if (writeError) {
          reject(writeError);
          return;
        }
        try {
          resolve(JSON.parse(stdout));
        } catch {
          reject(new Error("Invalid JSON from ferrisma-responsive"));
        }
      },
    );
    // Settle only in the execFile callback, after the child has exited.
    // Preserve the worker's own diagnostic if it closed stdin early.
    function failed(error) {
      if (writeError) return;
      writeError = error;
      if (error.code !== "EPIPE") child.kill();
    }
    child.stdin?.on("error", failed);
    try {
      child.stdin?.end(body);
    } catch (error) {
      failed(error);
    }
  });
}

function hasSignature(bytes, format) {
  if (format === "jpeg") return bytes[0] === 255 && bytes[1] === 216;
  if (format === "webp")
    return bytes.toString("latin1", 0, 4) === "RIFF" && bytes.toString("latin1", 8, 12) === "WEBP";
  return bytes.toString("latin1", 4, 12) === "ftypavif";
}

const reportFields = [
  "decoder_full_frame_buffers",
  "engine_full_frame_intermediates",
  "orientation_buffer_bytes",
  "encoder_output_frame_bytes",
  "peak_managed_bytes",
  "input_depth",
  "output_depth",
];

function validated(response, request) {
  const { crop, variants } = response ?? {};
  if (
    response?.version !== 1 ||
    !Array.isArray(variants) ||
    !positive(crop?.width) ||
    !positive(crop.height) ||
    ![crop.left, crop.top].every((v) => Number.isSafeInteger(v) && v >= 0) ||
    (request.crop && fields.some((k) => crop[k] !== request.crop[k]))
  )
    throw new Error("Invalid Ferrisma response or unexpected crop");
  const expected = new Set(
    request.formats.flatMap((format) =>
      request.widths.map((width) => format + "/" + Math.min(crop.width, width)),
    ),
  );
  const decoded = variants.map((variant) => {
    const { width, height, format, cached, data, report } = variant;
    if (
      (report != null &&
        !reportFields.every((key) => Number.isSafeInteger(report[key]) && report[key] >= 0)) ||
      !positive(width) ||
      !positive(height) ||
      !supported.has(format) ||
      !expected.delete(format + "/" + width) ||
      height !== Math.max(1, Math.round((width * crop.height) / crop.width)) ||
      !Array.isArray(variant.discarded) ||
      !variant.discarded.every((name) => typeof name === "string") ||
      typeof cached !== "boolean" ||
      typeof data !== "string" ||
      !data
    )
      throw new Error("Invalid or unexpected Ferrisma rendition");
    const bytes = Buffer.from(data, "base64");
    if (bytes.toString("base64") !== data) throw new Error("Invalid Ferrisma base64");
    if (!hasSignature(bytes, format)) throw new Error("Ferrisma output format mismatch");
    return { ...variant, data: bytes };
  });
  if (expected.size) throw new Error("Missing Ferrisma rendition");
  return { ...response, variants: decoded };
}

function webpSettings(value, formats) {
  if (value === undefined) return undefined;
  if (!formats.includes("webp")) throw new Error("WebP settings require webp in formats");
  if (
    !value ||
    typeof value !== "object" ||
    ![Object.prototype, null].includes(Object.getPrototypeOf(value)) ||
    Object.keys(value).some((key) => key !== "method" && key !== "quality")
  )
    throw new Error("Expected a WebP settings object with optional method and quality");
  const { method, quality } = value;
  if (method !== undefined && (!Number.isInteger(method) || method < 0 || method > 6))
    throw new Error("Expected an integer WebP method from 0 to 6");
  if (quality !== undefined && (!Number.isInteger(quality) || quality < 1 || quality > 100))
    throw new Error("Expected an integer WebP quality from 1 to 100");
  return { method, quality };
}

// A non-finite value would turn into null on the wire and silently remove
// a framing constraint. Copy only finite coordinates into plain records.
function geometry(name, value, keys) {
  if (value === undefined) return undefined;
  if (
    !value ||
    typeof value !== "object" ||
    Array.isArray(value) ||
    Object.keys(value).some((key) => !keys.includes(key))
  )
    throw new Error("Expected a " + name + " object");
  const record = Object.fromEntries(keys.map((key) => [key, value[key]]));
  if (!Object.values(record).every(Number.isFinite))
    throw new Error("Expected finite " + name + " coordinates");
  return record;
}

/** Run one bounded request. The worker plans the upright crop and owns the cache. */
export async function renderResponsive(source, options = {}) {
  const {
    binary = process.env.FERRISMA_BIN,
    cacheDir,
    widths = [384, 640, 960, 1280, 1920],
    formats = ["avif"],
    webp,
    crop,
    ratio,
    core,
    frame,
    margin,
  } = options;
  if (binary !== undefined && !isAbsolute(binary))
    throw new Error("Expected an absolute Ferrisma binary path");
  if (cacheDir !== undefined && !isAbsolute(cacheDir))
    throw new Error("Expected an absolute Ferrisma cache directory");
  // Non-finite numbers become null in JSON, which the worker treats as an omitted margin.
  if (margin !== undefined && (!Number.isFinite(margin) || margin < 0 || margin >= 0.5))
    throw new Error("Expected a finite margin in [0, 0.5)");
  if (!(source instanceof Uint8Array) || !source.length || source.length > 32 * 1024 * 1024)
    throw new Error("Expected a nonempty image up to 32 MiB");
  if (
    !Array.isArray(widths) ||
    !widths.length ||
    widths.length > 12 ||
    !widths.every(positive) ||
    !Array.isArray(formats) ||
    !formats.length ||
    !formats.every((f) => supported.has(f)) ||
    new Set(formats).size !== formats.length
  )
    throw new Error("Expected positive image widths and distinct supported formats");
  if (
    ratio !== undefined &&
    (!Array.isArray(ratio) || ratio.length !== 2 || !positive(ratio[0]) || !positive(ratio[1]))
  )
    throw new Error("Expected a positive ratio pair");
  const settings = webpSettings(webp, formats);
  const image = Buffer.from(source.buffer, source.byteOffset, source.byteLength).toString("base64");
  const request = {
    version: 1,
    image,
    widths: [...widths],
    formats: [...formats],
    webp: settings,
    crop: geometry("crop", crop, fields),
    ratio: ratio === undefined ? undefined : [ratio[0], ratio[1]],
    core: geometry("core", core, ["x", "y", "size"]),
    frame: geometry("frame", frame, ["x", "y", "width", "height"]),
    margin,
  };
  return validated(await invoke(request, binary ?? "ferrisma-responsive", cacheDir), request);
}
