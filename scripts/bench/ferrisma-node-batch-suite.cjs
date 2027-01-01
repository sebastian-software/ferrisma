"use strict";

// Node.js comparator for Ferrisma (via bindings/node napi-rs addon) matching
// scripts/bench/sharp-batch-suite.cjs and examples/batch_bench.rs 1-to-1.
// Enables apples-to-apples Node-vs-Node comparison against Sharp inside the
// exact same Node.js runtime.

const fs = require("node:fs");
const path = require("node:path");
const ferrisma = require("../../bindings/node/index.js");

function parseArgs(argv) {
  const cfg = {
    scenario: "",
    inputDir: "",
    outputDir: "",
    io: "memory",
    threads: 0,
    fanoutParallel: 1,
    reps: 3,
    warmup: 1,
    webpQuality: 80,
    webpMethod: 4,
    avifQuality: 60,
    avifSpeed: 6,
    avifChroma: "420",
    avifDepth: 8,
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
      case "--threads":
        cfg.threads = Number(next());
        break;
      case "--fanout-parallel":
        cfg.fanoutParallel = Number(next());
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
      case "--webp-method":
        cfg.webpMethod = Number(next());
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
      case "--avif-depth":
        cfg.avifDepth = Number(next());
        break;
      default:
        throw new Error(`unknown argument '${flag}'`);
    }
  }
  if (!cfg.scenario || !cfg.inputDir) {
    throw new Error("--scenario and --input-dir are required");
  }
  return cfg;
}

const SUPPORTED_EXTS = new Set([".jpg", ".jpeg", ".webp", ".avif", ".jxl"]);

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

function loadInputs(dir) {
  const files = fs
    .readdirSync(dir)
    .filter((f) => SUPPORTED_EXTS.has(path.extname(f).toLowerCase()))
    .sort();
  if (files.length === 0) throw new Error(`no supported images in ${dir}`);
  return files.map((name) => {
    const filePath = path.join(dir, name);
    const buffer = fs.readFileSync(filePath);
    const ext = path.extname(name).toLowerCase();
    let uprightPixels = 0;
    if (ext === ".jpg" || ext === ".jpeg" || ext === ".webp") {
      const meta = ferrisma.inspect(buffer);
      uprightPixels = meta.width * meta.height;
    }
    return {
      name,
      stem: path.basename(name, ext),
      filePath,
      buffer,
      uprightPixels,
    };
  });
}

function singleOptions(cfg) {
  const base = {
    webpQuality: cfg.webpQuality,
    webpMethod: cfg.webpMethod,
    avifQuality: cfg.avifQuality,
    avifSpeed: cfg.avifSpeed,
    avifChroma: cfg.avifChroma,
    avifDepth: cfg.avifDepth,
    profilePolicy: "auto",
  };
  if (cfg.scenario === "thumb-webp") {
    return { ...base, width: 400, height: 400, fit: "cover", format: "webp" };
  }
  if (cfg.scenario === "thumb-avif") {
    return { ...base, width: 400, height: 400, fit: "cover", format: "avif" };
  }
  if (cfg.scenario === "resize-webp") {
    return {
      ...base,
      width: 1200,
      fit: "inside",
      withoutEnlargement: true,
      format: "webp",
    };
  }
  throw new Error(`unexpected scenario ${cfg.scenario}`);
}

function fanoutRecipe(cfg) {
  return {
    variants: [
      { aspect: [16, 9], widths: [480, 960, 1440], formats: ["webp", "avif"] },
      { aspect: [4, 3], widths: [320, 640], formats: ["webp", "avif"] },
    ],
    profilePolicy: "auto",
    webpQuality: cfg.webpQuality,
    webpMethod: cfg.webpMethod,
    avifQuality: cfg.avifQuality,
    avifSpeed: cfg.avifSpeed,
    avifChroma: cfg.avifChroma,
    avifDepth: cfg.avifDepth,
  };
}

// A batch resolves even if inputs fail. A run without all outputs is no
// measurement, so stop and name the files.
function requireAllOutputs(res, entries) {
  if (res.failed === 0) return;
  const failures = res.items.flatMap((item, i) =>
    item.error ? [`${entries[i].name}: ${item.error.kind}: ${item.error.message}`] : [],
  );
  throw new Error(`${res.failed} of ${entries.length} inputs failed\n${failures.join("\n")}`);
}

async function runPass(cfg, entries, writeOutputs) {
  if (writeOutputs && cfg.outputDir) {
    fs.mkdirSync(cfg.outputDir, { recursive: true });
  }
  const started = process.hrtime.bigint();
  const buffers =
    cfg.io === "disk"
      ? entries.map((e) => fs.readFileSync(e.filePath))
      : entries.map((e) => e.buffer);

  let outputs = 0;
  let outputBytes = 0;
  let peakManagedBytes = 0;
  let decoderRequests = 0;
  let resizeExecutions = 0;
  let sharedIntermediateReuses = 0;
  const itemDurationsMs = [];
  const dims = [];

  if (cfg.scenario === "responsive-fanout") {
    const res = await ferrisma.runRecipeBatch(
      buffers,
      fanoutRecipe(cfg),
      cfg.threads,
      cfg.fanoutParallel,
    );
    requireAllOutputs(res, entries);
    const variantTags = ["16x9", "4x3"];
    for (let i = 0; i < entries.length; i += 1) {
      const item = res.items[i];
      itemDurationsMs.push(item.durationMs);
      peakManagedBytes = Math.max(peakManagedBytes, item.peakManagedBytes);
      decoderRequests += item.decoderRequests;
      resizeExecutions += item.resizeExecutions;
      sharedIntermediateReuses += item.sharedIntermediateReuses;
      for (const t of item.targets) {
        outputs += 1;
        outputBytes += t.data.length;
        const tag = variantTags[t.variantIndex] || `v${t.variantIndex}`;
        const key = `${entries[i].stem}_${tag}_${t.width}.${t.format}`;
        if (writeOutputs && cfg.outputDir) {
          fs.writeFileSync(path.join(cfg.outputDir, key), t.data);
        }
        dims.push({ key, width: t.width, height: t.height, bytes: t.data.length });
      }
    }
  } else {
    const res = await ferrisma.transcodeBatch(buffers, singleOptions(cfg), cfg.threads);
    requireAllOutputs(res, entries);
    peakManagedBytes = res.peakManagedBytes;
    for (let i = 0; i < entries.length; i += 1) {
      const item = res.items[i];
      outputs += 1;
      outputBytes += item.data.length;
      decoderRequests += 1;
      resizeExecutions += 1;
      itemDurationsMs.push(item.durationMs);
      const key = `${entries[i].stem}.${item.format}`;
      if (writeOutputs && cfg.outputDir) {
        fs.writeFileSync(path.join(cfg.outputDir, key), item.data);
      }
      dims.push({ key, width: item.width, height: item.height, bytes: item.data.length });
    }
  }

  const wallSecs = Number(process.hrtime.bigint() - started) / 1e9;
  return {
    wallSecs,
    failed: 0,
    outputs,
    outputBytes,
    peakManagedBytes,
    decoderRequests,
    resizeExecutions,
    sharedIntermediateReuses,
    itemDurationsMs,
    dims,
  };
}

(async () => {
  const cfg = parseArgs(process.argv.slice(2));
  const caps = ferrisma.capabilities();
  const entries = loadInputs(cfg.inputDir);

  for (let w = 0; w < cfg.warmup; w += 1) {
    await runPass(cfg, entries, cfg.io === "disk");
  }

  const passes = [];
  for (let r = 0; r < cfg.reps; r += 1) {
    const writeOutputs = cfg.io === "disk" || (r + 1 === cfg.reps && Boolean(cfg.outputDir));
    passes.push(await runPass(cfg, entries, writeOutputs));
  }

  const wallSamples = passes.map((p) => p.wallSecs);
  const medianWallS = median(wallSamples);
  const last = passes[passes.length - 1];
  const totalInputMp = entries.reduce((sum, e) => sum + e.uprightPixels, 0) / 1_000_000;
  const allItemMs = passes.flatMap((p) => p.itemDurationsMs);

  const report = {
    tool: "ferrisma-node",
    version: caps.version,
    capabilities: caps,
    mode: "parity",
    scenario: cfg.scenario,
    io: cfg.io,
    threads: cfg.threads,
    fanout_parallel: cfg.fanoutParallel,
    warmup: cfg.warmup,
    reps: cfg.reps,
    images: entries.length,
    outputs: last.outputs,
    failed: last.failed,
    total_input_mp: Number(totalInputMp.toFixed(4)),
    output_bytes: last.outputBytes,
    peak_managed_bytes: last.peakManagedBytes,
    decoder_requests: last.decoderRequests,
    resize_executions: last.resizeExecutions,
    shared_intermediate_reuses: last.sharedIntermediateReuses,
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
})().catch((err) => {
  process.stderr.write(`${err.stack || err}\n`);
  process.exitCode = 1;
});
