"use strict";

// Multi-scenario Sharp batch comparator for Ferrisma vs. Sharp comparisons
// (docs/benchmarks/batch-sharp-suite.md). Mirrors `examples/batch_bench.rs`
// across four classic batch workloads:
//   - thumb-webp        400x400 cover thumbnails -> WebP
//   - thumb-avif        400x400 cover thumbnails -> AVIF
//   - resize-webp       max 1200px wide inside (withoutEnlargement) -> WebP
//   - responsive-fanout 16:9 [480,960,1440] + 4:3 [320,640] x [WebP, AVIF]
//
// Two comparison tracks:
//   --mode parity   Linear-light Lanczos3 (pipelineColourspace("scrgb")),
//                   fastShrinkOnLoad: false, two-step ICC on ICC-tagged inputs.
//   --mode defaults Idiomatic Sharp defaults (gamma-space resize,
//                   fastShrinkOnLoad: true) - explicitly labeled context only.

const fs = require("node:fs");
const path = require("node:path");

function parseArgs(argv) {
  const cfg = {
    scenario: "",
    inputDir: "",
    outputDir: "",
    io: "memory",
    mode: "parity",
    parallel: 4,
    threads: 0,
    reps: 3,
    warmup: 1,
    webpQuality: 80,
    webpEffort: 4,
    avifQuality: 50,
    avifEffort: 4,
    avifChroma: "420",
    avifBitdepth: 8,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    const next = () => {
      i += 1;
      if (i >= argv.length) {
        throw new Error(`missing value for ${flag}`);
      }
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
      case "--mode":
        cfg.mode = next();
        break;
      case "--parallel":
        cfg.parallel = Number(next());
        break;
      case "--threads":
        cfg.threads = Number(next());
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
      case "--webp-effort":
        cfg.webpEffort = Number(next());
        break;
      case "--avif-quality":
        cfg.avifQuality = Number(next());
        break;
      case "--avif-effort":
        cfg.avifEffort = Number(next());
        break;
      case "--avif-chroma":
        cfg.avifChroma = next();
        break;
      case "--avif-bitdepth":
        cfg.avifBitdepth = Number(next());
        break;
      case "--help":
      case "-h":
        process.stderr.write(
          "usage: node sharp-batch-suite.cjs --scenario <thumb-webp|thumb-avif|resize-webp|responsive-fanout> \\\n" +
            "  --input-dir DIR [--io memory|disk] [--output-dir DIR] [--mode parity|defaults] \\\n" +
            "  [--parallel N] [--threads M] [--reps N] [--warmup W] \\\n" +
            "  [--webp-quality Q] [--webp-effort E] [--avif-quality Q] [--avif-effort E] \\\n" +
            "  [--avif-chroma 420|444] [--avif-bitdepth 8]\n",
        );
        process.exit(0);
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
  if (!cfg.inputDir) {
    throw new Error("--input-dir is required");
  }
  if (cfg.io !== "memory" && cfg.io !== "disk") {
    throw new Error(`invalid --io '${cfg.io}'`);
  }
  if (cfg.io === "disk" && !cfg.outputDir) {
    throw new Error("--output-dir is required when --io disk is set");
  }
  if (cfg.mode !== "parity" && cfg.mode !== "defaults") {
    throw new Error(`invalid --mode '${cfg.mode}'`);
  }
  if (!Number.isInteger(cfg.parallel) || cfg.parallel < 1) {
    throw new Error("--parallel must be an integer >= 1");
  }
  if (!Number.isInteger(cfg.reps) || cfg.reps < 1) {
    throw new Error("--reps must be an integer >= 1");
  }
  return cfg;
}

const cfg = parseArgs(process.argv.slice(2));

// Must be configured before libuv initializes its worker pool and before requiring sharp.
process.env.UV_THREADPOOL_SIZE = String(Math.max(4, cfg.parallel));
const sharp = require("sharp");
sharp.cache(false);
if (cfg.threads > 0) {
  sharp.concurrency(cfg.threads);
}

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

function webpOptions() {
  return {
    quality: cfg.webpQuality,
    effort: cfg.webpEffort,
  };
}

function avifOptions() {
  return {
    quality: cfg.avifQuality,
    effort: cfg.avifEffort,
    chromaSubsampling: cfg.avifChroma === "444" ? "4:4:4" : "4:2:0",
    bitdepth: cfg.avifBitdepth,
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
    const meta = await sharp(buffer, { failOn: "error" }).metadata();
    const swapped = meta.orientation >= 5 && meta.orientation <= 8;
    const uprightWidth = swapped ? meta.height : meta.width;
    const uprightHeight = swapped ? meta.width : meta.height;
    entries.push({
      name,
      stem: path.basename(name, path.extname(name)),
      filePath,
      buffer,
      hasIcc: Boolean(meta.icc && meta.icc.length > 0),
      uprightWidth,
      uprightHeight,
      uprightPixels: uprightWidth * uprightHeight,
    });
  }
  return entries;
}

async function createBasePipeline(inputSource, hasIcc) {
  if (cfg.mode === "parity" && hasIcc) {
    // Two-step ICC conversion avoids Sharp's scrgb+embedded-ICC bug while
    // faithfully applying the embedded ICC profile to sRGB before linear resize.
    const converted = await sharp(inputSource, { failOn: "error" })
      .autoOrient()
      .toColourspace("srgb")
      .raw()
      .toBuffer({ resolveWithObject: true });
    return sharp(converted.data, {
      raw: {
        width: converted.info.width,
        height: converted.info.height,
        channels: converted.info.channels,
      },
    });
  }
  return sharp(inputSource, { failOn: "error" }).autoOrient();
}

function applyResizeAndColor(pipeline, resizeOpts) {
  let img = pipeline;
  if (cfg.mode === "parity") {
    img = img.pipelineColourspace("scrgb");
  }
  img = img.resize({
    ...resizeOpts,
    kernel: sharp.kernel.lanczos3,
    fastShrinkOnLoad: cfg.mode === "defaults",
  });
  if (cfg.mode === "parity") {
    img = img.toColourspace("srgb");
  }
  return img;
}

async function emitOutput(pipeline, outPath, writeOutputs) {
  if (writeOutputs && outPath) {
    const info = await pipeline.toFile(outPath);
    return { width: info.width, height: info.height, bytes: info.size };
  }
  const { data, info } = await pipeline.toBuffer({ resolveWithObject: true });
  return { width: info.width, height: info.height, bytes: data.length };
}

async function processSingleItem(entry, writeOutputs) {
  const started = process.hrtime.bigint();
  const inputSource = cfg.io === "disk" ? entry.filePath : entry.buffer;
  let pipe = await createBasePipeline(inputSource, entry.hasIcc);
  let ext = "webp";
  if (cfg.scenario === "thumb-webp") {
    pipe = applyResizeAndColor(pipe, {
      width: 400,
      height: 400,
      fit: "cover",
      position: "centre",
    }).webp(webpOptions());
    ext = "webp";
  } else if (cfg.scenario === "thumb-avif") {
    pipe = applyResizeAndColor(pipe, {
      width: 400,
      height: 400,
      fit: "cover",
      position: "centre",
    }).avif(avifOptions());
    ext = "avif";
  } else if (cfg.scenario === "resize-webp") {
    pipe = applyResizeAndColor(pipe, {
      width: 1200,
      fit: "inside",
      withoutEnlargement: true,
    }).webp(webpOptions());
    ext = "webp";
  } else {
    throw new Error(`unexpected single scenario ${cfg.scenario}`);
  }
  const key = `${entry.stem}.${ext}`;
  const outPath = cfg.outputDir ? path.join(cfg.outputDir, key) : "";
  const res = await emitOutput(pipe, outPath, writeOutputs);
  const elapsedMs = Number(process.hrtime.bigint() - started) / 1e6;
  return {
    elapsedMs,
    dims: [{ key, width: res.width, height: res.height, bytes: res.bytes }],
  };
}

async function processFanoutItem(entry, writeOutputs) {
  const started = process.hrtime.bigint();
  const inputSource = cfg.io === "disk" ? entry.filePath : entry.buffer;
  const base = await createBasePipeline(inputSource, entry.hasIcc);
  const variants = [
    { tag: "16x9", aw: 16, ah: 9, widths: [480, 960, 1440] },
    { tag: "4x3", aw: 4, ah: 3, widths: [320, 640] },
  ];

  const tasks = [];
  for (const variant of variants) {
    const rect = aspectCropRect(
      entry.uprightWidth,
      entry.uprightHeight,
      variant.aw,
      variant.ah,
    );
    for (const width of variant.widths) {
      for (const fmt of ["webp", "avif"]) {
        const key = `${entry.stem}_${variant.tag}_${width}.${fmt}`;
        const outPath = cfg.outputDir ? path.join(cfg.outputDir, key) : "";
        let pipe = applyResizeAndColor(base.clone().extract(rect), {
          width,
        });
        pipe = fmt === "webp" ? pipe.webp(webpOptions()) : pipe.avif(avifOptions());
        tasks.push(
          emitOutput(pipe, outPath, writeOutputs).then((res) => ({
            key,
            width: res.width,
            height: res.height,
            bytes: res.bytes,
          })),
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
        process.stderr.write(`sharp failed on ${entries[idx].name}: ${err}\n`);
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
    tool: "sharp",
    version: sharp.versions.sharp,
    versions: sharp.versions,
    mode: cfg.mode,
    scenario: cfg.scenario,
    io: cfg.io,
    parallel: cfg.parallel,
    threads_per_image: sharp.concurrency(),
    uv_threadpool_size: Number(process.env.UV_THREADPOOL_SIZE),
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
