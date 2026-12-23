"use strict";

// Multi-scenario @napi-rs/image batch comparator for Ferrisma comparisons
// (docs/benchmarks/batch-sharp-suite.md). Mirrors `examples/batch_bench.rs`
// and `sharp-batch-suite.cjs` across all four canonical workloads:
//   - thumb-webp        400x400 cover thumbnails -> WebP
//   - thumb-avif        400x400 cover thumbnails -> AVIF
//   - resize-webp       max 1200px wide inside (withoutEnlargement) -> WebP
//   - responsive-fanout 16:9 [480,960,1440] + 4:3 [320,640] x [WebP, AVIF]
//
// Uses @napi-rs/image's fastest SIMD resizer (`fastResize` with Lanczos3).
// Note: @napi-rs/image resizes in gamma-encoded sRGB and does not perform ICC
// color conversion, so it is labeled `gamma` context rather than linear parity.

const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
const {
  Transformer,
  FastResizeFilter,
  ResizeFit,
  ChromaSubsampling,
} = require("@napi-rs/image");

function parseArgs(argv) {
  const cfg = {
    scenario: "",
    inputDir: "",
    outputDir: "",
    io: "memory",
    parallel: os.cpus().length || 4,
    reps: 3,
    warmup: 1,
    webpQuality: 80,
    avifQuality: 60,
    avifSpeed: 6,
    avifChroma: "420",
  };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    const next = () => {
      i += 1;
      if (i >= argv.length) throw new Error(`missing value for ${flag}`);
      return argv[i];
    };
    switch (flag) {
      case "--scenario":
        cfg.scenario = next();
        break;
      case "--input-dir":
        cfg.inputDir = next();
        break;
      case "--output-dir":
        cfg.outputDir = next();
        break;
      case "--io":
        cfg.io = next();
        break;
      case "--parallel":
        cfg.parallel = Number(next());
        break;
      case "--reps":
        cfg.reps = Number(next());
        break;
      case "--warmup":
        cfg.warmup = Number(next());
        break;
      case "--webp-quality":
        cfg.webpQuality = Number(next());
        break;
      case "--avif-quality":
        cfg.avifQuality = Number(next());
        break;
      case "--avif-speed":
        cfg.avifSpeed = Number(next());
        break;
      case "--avif-chroma":
        cfg.avifChroma = next();
        break;
      default:
        throw new Error(`unknown argument '${flag}'`);
    }
  }
  const validScenarios = new Set([
    "thumb-webp",
    "thumb-avif",
    "resize-webp",
    "responsive-fanout",
  ]);
  if (!validScenarios.has(cfg.scenario)) {
    throw new Error(`invalid --scenario '${cfg.scenario}'`);
  }
  if (!cfg.inputDir) throw new Error("--input-dir is required");
  if (cfg.io !== "memory" && cfg.io !== "disk") {
    throw new Error(`invalid --io '${cfg.io}'`);
  }
  if (cfg.io === "disk" && !cfg.outputDir) {
    throw new Error("--output-dir is required when --io disk is set");
  }
  return cfg;
}

const cfg = parseArgs(process.argv.slice(2));
const SUPPORTED_EXTS = new Set([".jpg", ".jpeg", ".webp", ".avif"]);

function aspectCropRect(w, h, aw, ah) {
  const lhs = w * ah;
  const rhs = h * aw;
  let cropW = w;
  let cropH = h;
  if (lhs > rhs) {
    cropW = Math.max(1, Math.min(w, Math.floor((h * aw) / ah)));
  } else if (lhs < rhs) {
    cropH = Math.max(1, Math.min(h, Math.floor((w * ah) / aw)));
  }
  const left = Math.floor((w - cropW) / 2);
  const top = Math.floor((h - cropH) / 2);
  return { left, top, width: cropW, height: cropH };
}

function centeredCoverCrop(w, h, dstW, dstH) {
  const lhs = w * dstH;
  const rhs = h * dstW;
  let cropW = w;
  let cropH = h;
  if (lhs > rhs) {
    cropW = Math.max(1, Math.min(w, Math.round((h * dstW) / dstH)));
  } else if (lhs < rhs) {
    cropH = Math.max(1, Math.min(h, Math.round((w * dstH) / dstW)));
  }
  const left = Math.floor((w - cropW) / 2);
  const top = Math.floor((h - cropH) / 2);
  return { left, top, width: cropW, height: cropH };
}

function percentile(values, p) {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const rank = Math.max(1, Math.ceil((p / 100) * sorted.length));
  return sorted[Math.min(rank - 1, sorted.length - 1)];
}

function median(values) {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[mid]
    : (sorted[mid - 1] + sorted[mid]) / 2;
}

function avifConfig(threads) {
  return {
    quality: cfg.avifQuality,
    speed: cfg.avifSpeed,
    chromaSubsampling:
      cfg.avifChroma === "444"
        ? ChromaSubsampling.Yuv444
        : ChromaSubsampling.Yuv420,
    threads,
  };
}

async function loadInputs(dir) {
  const files = fs
    .readdirSync(dir)
    .filter((f) => SUPPORTED_EXTS.has(path.extname(f).toLowerCase()))
    .sort();
  if (files.length === 0) {
    throw new Error(`no supported image files found in ${dir}`);
  }
  const entries = [];
  for (const name of files) {
    const filePath = path.join(dir, name);
    const stat = fs.statSync(filePath);
    if (!stat.isFile()) continue;
    const buffer = fs.readFileSync(filePath);
    const meta = await new Transformer(buffer).metadata(true);
    const orient = meta.orientation || 1;
    const swapped = orient >= 5 && orient <= 8;
    const uprightWidth = swapped ? meta.height : meta.width;
    const uprightHeight = swapped ? meta.width : meta.height;
    entries.push({
      name,
      stem: path.basename(name, path.extname(name)),
      filePath,
      buffer,
      uprightWidth,
      uprightHeight,
      uprightPixels: uprightWidth * uprightHeight,
    });
  }
  return entries;
}

function writeIfNeeded(outPath, buf, writeOutputs) {
  if (writeOutputs && outPath) {
    fs.writeFileSync(outPath, buf);
  }
}

async function processSingleItem(entry, writeOutputs) {
  const started = process.hrtime.bigint();
  const buf = cfg.io === "disk" ? fs.readFileSync(entry.filePath) : entry.buffer;
  let t = new Transformer(buf).rotate();
  let dstW = entry.uprightWidth;
  let dstH = entry.uprightHeight;
  let ext = "webp";
  let outBuf;

  if (cfg.scenario === "thumb-webp" || cfg.scenario === "thumb-avif") {
    t = t.fastResize({
      width: 400,
      height: 400,
      filter: FastResizeFilter.Lanczos3,
      fit: ResizeFit.Cover,
    });
    dstW = 400;
    dstH = 400;
    if (cfg.scenario === "thumb-webp") {
      ext = "webp";
      outBuf = await t.webp(cfg.webpQuality);
    } else {
      ext = "avif";
      outBuf = await t.avif(avifConfig(1));
    }
  } else if (cfg.scenario === "resize-webp") {
    if (entry.uprightWidth > 1200) {
      dstW = 1200;
      dstH = Math.max(1, Math.round((entry.uprightHeight * 1200) / entry.uprightWidth));
      t = t.fastResize({
        width: dstW,
        height: dstH,
        filter: FastResizeFilter.Lanczos3,
        fit: ResizeFit.Fill,
      });
    }
    ext = "webp";
    outBuf = await t.webp(cfg.webpQuality);
  } else {
    throw new Error(`unexpected single scenario ${cfg.scenario}`);
  }

  const key = `${entry.stem}.${ext}`;
  const outPath = cfg.outputDir ? path.join(cfg.outputDir, key) : "";
  writeIfNeeded(outPath, outBuf, writeOutputs);
  const elapsedMs = Number(process.hrtime.bigint() - started) / 1e6;
  return {
    elapsedMs,
    dims: [{ key, width: dstW, height: dstH, bytes: outBuf.length }],
  };
}

async function processFanoutItem(entry, writeOutputs) {
  const started = process.hrtime.bigint();
  const buf = cfg.io === "disk" ? fs.readFileSync(entry.filePath) : entry.buffer;
  const w = entry.uprightWidth;
  const h = entry.uprightHeight;

  const variants = [
    { tag: "16x9", aw: 16, ah: 9, widths: [480, 960, 1440] },
    { tag: "4x3", aw: 4, ah: 3, widths: [320, 640] },
  ];

  // @napi-rs/image's Transformer consumes itself on encode and has no .clone()
  // (fromRgbaPixels + crop rejects borrowed buffers in 1.16.1), so each
  // fan-out target runs its own idiomatic Transformer chain.
  const tasks = [];
  for (const variant of variants) {
    const rect = aspectCropRect(w, h, variant.aw, variant.ah);
    for (const width of variant.widths) {
      const dstH = Math.max(1, Math.round((rect.height * width) / rect.width));
      for (const fmt of ["webp", "avif"]) {
        const key = `${entry.stem}_${variant.tag}_${width}.${fmt}`;
        const outPath = cfg.outputDir ? path.join(cfg.outputDir, key) : "";
        const pipe = new Transformer(buf)
          .rotate()
          .fastResize({
            width,
            height: dstH,
            filter: FastResizeFilter.Lanczos3,
            fit: ResizeFit.Cover,
          });
        const p =
          fmt === "webp"
            ? pipe.webp(cfg.webpQuality)
            : pipe.avif(avifConfig(1));
        tasks.push(
          p.then((outBuf) => {
            writeIfNeeded(outPath, outBuf, writeOutputs);
            return { key, width, height: dstH, bytes: outBuf.length };
          }),
        );
      }
    }
  }

  const dims = await Promise.all(tasks);
  const elapsedMs = Number(process.hrtime.bigint() - started) / 1e6;
  return { elapsedMs, dims };
}

async function runPass(entries, writeOutputs) {
  if (writeOutputs && cfg.outputDir) {
    fs.mkdirSync(cfg.outputDir, { recursive: true });
  }
  const results = new Array(entries.length);
  let nextIndex = 0;
  let failed = 0;
  const started = process.hrtime.bigint();

  async function worker() {
    for (;;) {
      const idx = nextIndex;
      nextIndex += 1;
      if (idx >= entries.length) return;
      try {
        results[idx] =
          cfg.scenario === "responsive-fanout"
            ? await processFanoutItem(entries[idx], writeOutputs)
            : await processSingleItem(entries[idx], writeOutputs);
      } catch (err) {
        failed += 1;
        process.stderr.write(`napi-rs-image failed on ${entries[idx].name}: ${err}\n`);
      }
    }
  }

  const workerCount = Math.min(cfg.parallel, entries.length);
  await Promise.all(Array.from({ length: workerCount }, () => worker()));
  const wallSecs = Number(process.hrtime.bigint() - started) / 1e9;

  let outputs = 0;
  let outputBytes = 0;
  const itemDurationsMs = [];
  const dims = [];
  for (const res of results) {
    if (!res) continue;
    itemDurationsMs.push(res.elapsedMs);
    for (const d of res.dims) {
      outputs += 1;
      outputBytes += d.bytes;
      dims.push(d);
    }
  }
  return { wallSecs, failed, outputs, outputBytes, itemDurationsMs, dims };
}

(async () => {
  const pkgPath = require.resolve("@napi-rs/image/package.json");
  const pkgVersion = JSON.parse(fs.readFileSync(pkgPath, "utf8")).version;
  const entries = await loadInputs(cfg.inputDir);

  for (let w = 0; w < cfg.warmup; w += 1) {
    await runPass(entries, cfg.io === "disk");
  }

  const passes = [];
  for (let rep = 0; rep < cfg.reps; rep += 1) {
    const isLast = rep + 1 === cfg.reps;
    const writeOutputs = cfg.io === "disk" || (isLast && Boolean(cfg.outputDir));
    passes.push(await runPass(entries, writeOutputs));
  }

  const wallSamples = passes.map((p) => p.wallSecs);
  const medianWallS = median(wallSamples);
  const last = passes[passes.length - 1];
  const totalInputMp =
    entries.reduce((sum, e) => sum + e.uprightPixels, 0) / 1_000_000;
  const allItemMs = passes.flatMap((p) => p.itemDurationsMs);

  const report = {
    tool: "napi-rs-image",
    version: pkgVersion,
    mode: "gamma",
    scenario: cfg.scenario,
    io: cfg.io,
    parallel: cfg.parallel,
    warmup: cfg.warmup,
    reps: cfg.reps,
    images: entries.length,
    outputs: last.outputs,
    failed: last.failed,
    total_input_mp: Number(totalInputMp.toFixed(4)),
    output_bytes: last.outputBytes,
    wall_samples_s: wallSamples.map((s) => Number(s.toFixed(6))),
    median_wall_s: Number(medianWallS.toFixed(6)),
    images_per_s: Number((entries.length / medianWallS).toFixed(3)),
    outputs_per_s: Number((last.outputs / medianWallS).toFixed(3)),
    input_mp_per_s: Number((totalInputMp / medianWallS).toFixed(3)),
    item_latency_ms: {
      p50: Number(percentile(allItemMs, 50).toFixed(3)),
      p95: Number(percentile(allItemMs, 95).toFixed(3)),
      p99: Number(percentile(allItemMs, 99).toFixed(3)),
      max: Number(percentile(allItemMs, 100).toFixed(3)),
    },
    dimensions: last.dims,
  };

  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
  if (last.failed > 0) {
    process.exitCode = 1;
  }
})().catch((err) => {
  process.stderr.write(`${err.stack || err}\n`);
  process.exitCode = 1;
});
