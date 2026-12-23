"use strict";

// Multi-scenario ImageMagick 7 (@imagemagick/magick-wasm) batch comparator
// using Node.js worker_threads for multi-core parallelism. Mirrors
// `examples/batch_bench.rs` across all four canonical workloads with true
// linear-light resizing (ColorSpace.RGB -> FilterType.Lanczos -> ColorSpace.sRGB)
// and single-decode + shared-intermediate clone on `responsive-fanout`.

const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
const { Worker, isMainThread, parentPort, workerData } = require("node:worker_threads");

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

if (!isMainThread) {
  const {
    initializeImageMagick,
    ImageMagick,
    MagickFormat,
    MagickGeometry,
    FilterType,
    ColorSpace,
  } = require("@imagemagick/magick-wasm");

  const { cfg, wasmPath } = workerData;
  const wasmBytes = fs.readFileSync(wasmPath);

  function writeIfNeeded(outPath, data, writeOutputs) {
    if (writeOutputs && outPath) {
      fs.writeFileSync(outPath, data);
    }
  }

  function processItem(entry, writeOutputs) {
    const started = process.hrtime.bigint();
    const inputBytes =
      cfg.io === "disk" ? fs.readFileSync(entry.filePath) : Buffer.from(entry.buffer);
    const dims = [];

    ImageMagick.read(inputBytes, (img) => {
      img.autoOrient();
      const w = img.width;
      const h = img.height;

      if (cfg.scenario === "thumb-webp" || cfg.scenario === "thumb-avif") {
        const rect = centeredCoverCrop(w, h, 400, 400);
        img.crop(new MagickGeometry(rect.left, rect.top, rect.width, rect.height));
        img.resetPage();
        img.colorSpace = ColorSpace.RGB;
        img.filterType = FilterType.Lanczos;
        const g = new MagickGeometry(400, 400);
        g.ignoreAspectRatio = true;
        img.resize(g);
        img.colorSpace = ColorSpace.sRGB;

        const isWebp = cfg.scenario === "thumb-webp";
        const ext = isWebp ? "webp" : "avif";
        const key = `${entry.stem}.${ext}`;
        const outPath = cfg.outputDir ? path.join(cfg.outputDir, key) : "";
        img.quality = isWebp ? cfg.webpQuality : cfg.avifQuality;
        img.write(isWebp ? MagickFormat.WebP : MagickFormat.Avif, (data) => {
          writeIfNeeded(outPath, data, writeOutputs);
          dims.push({ key, width: 400, height: 400, bytes: data.length });
        });
      } else if (cfg.scenario === "resize-webp") {
        let dstW = w;
        let dstH = h;
        if (w > 1200) {
          dstW = 1200;
          dstH = Math.max(1, Math.round((h * 1200) / w));
          img.colorSpace = ColorSpace.RGB;
          img.filterType = FilterType.Lanczos;
          const g = new MagickGeometry(dstW, dstH);
          g.ignoreAspectRatio = true;
          img.resize(g);
          img.colorSpace = ColorSpace.sRGB;
        }
        const key = `${entry.stem}.webp`;
        const outPath = cfg.outputDir ? path.join(cfg.outputDir, key) : "";
        img.quality = cfg.webpQuality;
        img.write(MagickFormat.WebP, (data) => {
          writeIfNeeded(outPath, data, writeOutputs);
          dims.push({ key, width: dstW, height: dstH, bytes: data.length });
        });
      } else if (cfg.scenario === "responsive-fanout") {
        const variants = [
          { tag: "16x9", aw: 16, ah: 9, widths: [480, 960, 1440] },
          { tag: "4x3", aw: 4, ah: 3, widths: [320, 640] },
        ];
        for (const variant of variants) {
          const rect = aspectCropRect(w, h, variant.aw, variant.ah);
          for (const width of variant.widths) {
            const dstH = Math.max(1, Math.round((rect.height * width) / rect.width));
            img.clone((cloned) => {
              cloned.crop(new MagickGeometry(rect.left, rect.top, rect.width, rect.height));
              cloned.resetPage();
              cloned.colorSpace = ColorSpace.RGB;
              cloned.filterType = FilterType.Lanczos;
              const g = new MagickGeometry(width, dstH);
              g.ignoreAspectRatio = true;
              cloned.resize(g);
              cloned.colorSpace = ColorSpace.sRGB;

              const webpKey = `${entry.stem}_${variant.tag}_${width}.webp`;
              const webpPath = cfg.outputDir ? path.join(cfg.outputDir, webpKey) : "";
              cloned.quality = cfg.webpQuality;
              cloned.write(MagickFormat.WebP, (data) => {
                writeIfNeeded(webpPath, data, writeOutputs);
                dims.push({ key: webpKey, width, height: dstH, bytes: data.length });
              });

              const avifKey = `${entry.stem}_${variant.tag}_${width}.avif`;
              const avifPath = cfg.outputDir ? path.join(cfg.outputDir, avifKey) : "";
              cloned.quality = cfg.avifQuality;
              cloned.write(MagickFormat.Avif, (data) => {
                writeIfNeeded(avifPath, data, writeOutputs);
                dims.push({ key: avifKey, width, height: dstH, bytes: data.length });
              });
            });
          }
        }
      } else {
        throw new Error(`unexpected scenario ${cfg.scenario}`);
      }
    });

    const elapsedMs = Number(process.hrtime.bigint() - started) / 1e6;
    return { elapsedMs, dims };
  }

  (async () => {
    await initializeImageMagick(wasmBytes);
    parentPort.postMessage({ type: "ready" });
    parentPort.on("message", (msg) => {
      if (msg.type === "stop") {
        process.exit(0);
      }
      if (msg.type === "job") {
        try {
          const res = processItem(msg.entry, msg.writeOutputs);
          parentPort.postMessage({ type: "done", idx: msg.idx, ok: true, res });
        } catch (err) {
          parentPort.postMessage({
            type: "done",
            idx: msg.idx,
            ok: false,
            error: String(err && err.stack ? err.stack : err),
          });
        }
      }
    });
  })().catch((err) => {
    parentPort.postMessage({ type: "fatal", error: String(err && err.stack ? err.stack : err) });
    process.exit(1);
  });
} else {
  const { initializeImageMagick, ImageMagick } = require("@imagemagick/magick-wasm");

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

  const SUPPORTED_EXTS = new Set([".jpg", ".jpeg", ".webp", ".avif"]);

  async function spawnWorkers(count, cfg, wasmPath) {
    const workers = [];
    for (let i = 0; i < count; i += 1) {
      const w = new Worker(__filename, { workerData: { cfg, wasmPath } });
      await new Promise((resolve, reject) => {
        const onMsg = (msg) => {
          if (msg.type === "ready") {
            w.off("message", onMsg);
            resolve();
          } else if (msg.type === "fatal") {
            w.off("message", onMsg);
            reject(new Error(msg.error));
          }
        };
        w.on("message", onMsg);
        w.once("error", reject);
      });
      workers.push(w);
    }
    return workers;
  }

  async function runPass(workers, entries, writeOutputs, outputDir) {
    if (writeOutputs && outputDir) {
      fs.mkdirSync(outputDir, { recursive: true });
    }
    const results = new Array(entries.length);
    let nextIndex = 0;
    let failed = 0;
    let completed = 0;
    const started = process.hrtime.bigint();

    await new Promise((resolve, reject) => {
      function dispatch(worker) {
        if (nextIndex >= entries.length) return;
        const idx = nextIndex;
        nextIndex += 1;
        worker.postMessage({ type: "job", idx, entry: entries[idx], writeOutputs });
      }

      for (const worker of workers) {
        const onMessage = (msg) => {
          if (msg.type !== "done") return;
          if (msg.ok) {
            results[msg.idx] = msg.res;
          } else {
            failed += 1;
            process.stderr.write(`magick-wasm failed on ${entries[msg.idx].name}: ${msg.error}\n`);
          }
          completed += 1;
          if (completed === entries.length) {
            for (const w of workers) w.removeAllListeners("message");
            resolve();
          } else {
            dispatch(worker);
          }
        };
        worker.on("message", onMessage);
        worker.once("error", reject);
        dispatch(worker);
      }
    });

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
    const cfg = parseArgs(process.argv.slice(2));
    const entryPath = require.resolve("@imagemagick/magick-wasm");
    const distDir = path.dirname(entryPath);
    const pkgPath = path.join(distDir, "..", "package.json");
    const pkgVersion = JSON.parse(fs.readFileSync(pkgPath, "utf8")).version;
    const wasmPath = path.join(distDir, "x86", "magick.wasm");

    await initializeImageMagick(fs.readFileSync(wasmPath));
    const files = fs
      .readdirSync(cfg.inputDir)
      .filter((f) => SUPPORTED_EXTS.has(path.extname(f).toLowerCase()))
      .sort();
    if (files.length === 0) {
      throw new Error(`no supported image files found in ${cfg.inputDir}`);
    }

    const entries = [];
    for (const name of files) {
      const filePath = path.join(cfg.inputDir, name);
      if (!fs.statSync(filePath).isFile()) continue;
      const buffer = fs.readFileSync(filePath);
      let uprightWidth = 0;
      let uprightHeight = 0;
      ImageMagick.read(buffer, (img) => {
        img.autoOrient();
        uprightWidth = img.width;
        uprightHeight = img.height;
      });
      entries.push({
        name,
        stem: path.basename(name, path.extname(name)),
        filePath,
        buffer,
        uprightPixels: uprightWidth * uprightHeight,
      });
    }

    const workerCount = Math.min(cfg.parallel, entries.length);
    const workers = await spawnWorkers(workerCount, cfg, wasmPath);

    try {
      for (let w = 0; w < cfg.warmup; w += 1) {
        await runPass(workers, entries, cfg.io === "disk", cfg.outputDir);
      }
      const passes = [];
      for (let rep = 0; rep < cfg.reps; rep += 1) {
        const isLast = rep + 1 === cfg.reps;
        const writeOutputs = cfg.io === "disk" || (isLast && Boolean(cfg.outputDir));
        passes.push(await runPass(workers, entries, writeOutputs, cfg.outputDir));
      }

      const wallSamples = passes.map((p) => p.wallSecs);
      const medianWallS = median(wallSamples);
      const last = passes[passes.length - 1];
      const totalInputMp =
        entries.reduce((sum, e) => sum + e.uprightPixels, 0) / 1_000_000;
      const allItemMs = passes.flatMap((p) => p.itemDurationsMs);

      const report = {
        tool: "magick-wasm",
        version: pkgVersion,
        mode: "linear",
        scenario: cfg.scenario,
        io: cfg.io,
        parallel: workerCount,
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
    } finally {
      for (const w of workers) {
        w.postMessage({ type: "stop" });
      }
    }
  })().catch((err) => {
    process.stderr.write(`${err.stack || err}\n`);
    process.exitCode = 1;
  });
}
