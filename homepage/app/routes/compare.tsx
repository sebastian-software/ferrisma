/*
 * Ferrisma vs. Sharp & alternatives: when to reach for each tool, interleaved
 * cross-platform batch benchmarks across 5 engines (Ferrisma Rust + Node N-API,
 * Sharp/libvips in linear parity & default gamma modes, @napi-rs/image, a
 * hand-rolled Rust DIY stack, and multi-worker ImageMagick 7 WASM), fairness
 * methodology, and an honest 5-way feature and contract matrix.
 *
 * Every figure comes from a committed record under docs/benchmarks/.
 */
import { useState } from "ardo/react";
import type { ArdoMetaFunction } from "ardo/runtime";
import {
  type ComparisonRow,
  type Contender,
  MonoAction,
  MonoBarChart,
  MonoCaption,
  MonoClosing,
  MonoComparisonTable,
  MonoEngraving,
  MonoMeasured,
  MonoPassage,
  MonoSection,
  MonoSegmented,
  MonoTableView,
  MonoTerms,
  MonoWide,
} from "ferramenta-family/monografie";

import {
  BATCH_SHARP,
  type BatchChartRow,
  type BatchPlatformId,
  type BatchScenarioId,
} from "../batch-sharp";
import { blob, path, RACE_RECORD, RELEASE, REPOSITORY } from "../ferrisma";

export const handle = { layout: "bare" };
export const meta: ArdoMetaFunction = () => [
  { title: "Ferrisma vs. Sharp & alternatives — Batch benchmarks & feature comparison" },
  {
    name: "description",
    content:
      "Interleaved batch and responsive fan-out benchmarks comparing Ferrisma against Sharp (libvips), @napi-rs/image, a DIY Rust stack (image + fast_image_resize), and ImageMagick 7 across Linux x86-64, Linux ARM64, and macOS ARM64.",
  },
];

const CONTENDERS: Contender[] = [
  { id: "ferrisma", label: `Ferrisma ${RELEASE}`, own: true },
  { id: "sharp", label: `Sharp ${BATCH_SHARP.versions.sharp}` },
  { id: "napi", label: `@napi-rs/image ${BATCH_SHARP.versions.napiRsImage ?? "1.16.1"}` },
  { id: "rustdiy", label: "Rust DIY (image + fir)" },
  { id: "magick", label: "ImageMagick 7 (WASM)" },
];

const FEATURE_ROWS: ComparisonRow[] = [
  {
    label: "Build & runtime toolchain",
    detail: "What a CI runner or container needs to build and deploy",
    values: {
      ferrisma: { mark: "yes", note: "Cargo alone; zero C/C++, CMake, NASM, or system libs" },
      sharp: { mark: "partial", note: "Prebuilt libvips on common targets; C/C++ elsewhere" },
      napi: { mark: "yes", note: "Prebuilt N-API binaries (C libwebp + rav1e baked in)" },
      rustdiy: { mark: "partial", note: "Cargo + C compiler (libwebp-sys) + NASM (rav1e x86)" },
      magick: { mark: "yes", note: "Portable WASM bundle; no host native libraries" },
    },
  },
  {
    label: "Primary ecosystem",
    detail: "First-class API maturity today",
    behind: true,
    values: {
      ferrisma: { mark: "partial", note: "Rust & CLI; experimental Node N-API binding" },
      sharp: { mark: "yes", note: "De-facto Node.js standard" },
      napi: { mark: "yes", note: "Node.js N-API + browser/WASI" },
      rustdiy: { mark: "yes", note: "Standard Rust crate ecosystem (you own the glue)" },
      magick: { mark: "yes", note: "Node.js + browser via WASM (ImageMagick 7)" },
    },
  },
  {
    label: "Still web formats (R/W)",
    detail: "JPEG, PNG, WebP, AVIF, and JPEG XL",
    values: {
      ferrisma: { mark: "yes", note: "JPEG, PNG, WebP, 8/10/12-bit AVIF, JPEG XL" },
      sharp: { mark: "partial", note: "JPEG, PNG, WebP, 8-bit AVIF (JXL/10-bit custom)" },
      napi: { mark: "partial", note: "JPEG, PNG, WebP, AVIF (rav1e); no JPEG XL" },
      rustdiy: { mark: "partial", note: "Via 4–6 separate crates (no unified JXL/AVIF)" },
      magick: { mark: "partial", note: "JPEG, PNG, WebP, AVIF (libheif/aom)" },
    },
  },
  {
    label: "Extra formats & animation",
    detail: "GIF, TIFF, HEIF, SVG, PDF, multi-frame animation",
    behind: true,
    values: {
      ferrisma: { mark: "no", note: "Still images only; animation explicitly refused" },
      sharp: { mark: "yes", note: "GIF, TIFF, HEIF, SVG, PDF, animated WebP/GIF" },
      napi: { mark: "partial", note: "SVG rasterize, TIFF, BMP, OS HEIC; no PDF" },
      rustdiy: { mark: "partial", note: "GIF/TIFF/BMP via image crate; no SVG/PDF" },
      magick: { mark: "yes", note: "Broadest legacy format and animation support" },
    },
  },
  {
    label: "Default resize color space",
    detail: "Linear light vs. gamma-encoded sRGB",
    values: {
      ferrisma: { mark: "yes", note: "Linear light (f32 exact sRGB) by default" },
      sharp: { mark: "partial", note: 'Gamma default; linear via pipelineColourspace("scrgb")' },
      napi: { mark: "no", note: "Gamma-encoded sRGB only" },
      rustdiy: { mark: "partial", note: "Gamma default; linear via manual sRGB LUT mapper" },
      magick: { mark: "partial", note: "sRGB default; linear via ColorSpace.RGB" },
    },
  },
  {
    label: "Color policy & ICC / HDR",
    detail: "Untagged files, ICC profiles, CMYK, BT.2100 PQ/HLG",
    values: {
      ferrisma: {
        mark: "yes",
        note: "Fail-closed; opt-in ICC (moxcms), HDR preserve & BT.2408 tone map",
      },
      sharp: { mark: "partial", note: "Permissive; ICC via LittleCMS (scrgb needs 2-step)" },
      napi: { mark: "no", note: "Drops ICC profiles; no HDR tone mapping" },
      rustdiy: { mark: "partial", note: "Manual wiring via moxcms; easy to drop silently" },
      magick: { mark: "partial", note: "Manual ICC profile loading; HDRI internal Q16" },
    },
  },
  {
    label: "Single-decode multi-output",
    detail: "Responsive srcset fan-out from one photo",
    values: {
      ferrisma: { mark: "yes", note: "Recipe API: 1 decode + shared resized intermediates" },
      sharp: { mark: "partial", note: "Manual .clone() fan-out" },
      napi: { mark: "no", note: "Transformer consumes itself; re-decodes per output" },
      rustdiy: { mark: "partial", note: "Hand-rolled intermediate reuse" },
      magick: { mark: "partial", note: "Manual .clone() inside read callback" },
    },
  },
  {
    label: "Calibrated perceptual quality",
    detail: "One Quality enum aligned across formats and 1×/2×/3×",
    values: {
      ferrisma: { mark: "yes", note: "Low / Medium / High / Lossless (SSIMULACRA 2)" },
      sharp: { mark: "no", note: "Per-format numeric knobs" },
      napi: { mark: "no", note: "Per-format numeric knobs" },
      rustdiy: { mark: "no", note: "Unaligned crate scales (webp f32, ravif 1–100)" },
      magick: { mark: "no", note: "Single ImageMagick quality knob" },
    },
  },
  {
    label: "Structured report & budget",
    detail: "Discarded metadata report and per-job memory budget",
    values: {
      ferrisma: { mark: "yes", note: "ProcessingReport + MemoryBudget" },
      sharp: { mark: "partial", note: "Global libvips cache/concurrency controls" },
      napi: { mark: "no", note: "No memory budget or discarded-item report" },
      rustdiy: { mark: "no", note: "Manual tracking; ravif spikes RSS under fan-out" },
      magick: { mark: "partial", note: "Resource limits; no discarded-item report" },
    },
  },
  {
    label: "API stability",
    detail: "Production maturity today",
    behind: true,
    values: {
      ferrisma: { mark: "partial", note: `Pre-1.0 preview (${RELEASE})` },
      sharp: { mark: "yes", note: "Mature 0.35.x production standard" },
      napi: { mark: "yes", note: "1.x releases with wide adoption" },
      rustdiy: { mark: "partial", note: "Depends on 5+ independent crate release cycles" },
      magick: { mark: "partial", note: "0.0.x npm wrapper over mature ImageMagick 7" },
    },
  },
];

function chooseScale(rows: readonly BatchChartRow[]): { scale: number; ticks: number[] } {
  const max = Math.max(...rows.map((r) => r.ratio));
  if (max <= 2) return { scale: 2, ticks: [0, 0.5, 1, 1.5, 2] };
  if (max <= 4) return { scale: 4, ticks: [0, 1, 2, 3, 4] };
  if (max <= 6) return { scale: 6, ticks: [0, 1, 2, 4, 6] };
  if (max <= 8) return { scale: 8, ticks: [0, 1, 2, 4, 6, 8] };
  return { scale: 10, ticks: [0, 1, 2, 4, 6, 8, 10] };
}

function BatchExplorer() {
  const [scenarioId, setScenarioId] = useState<BatchScenarioId>("responsive-fanout");
  const [platformId, setPlatformId] = useState<BatchPlatformId>("linux-x64");

  const scenarioMeta = BATCH_SHARP.scenarios.find((s) => s.id === scenarioId)!;
  const platform = BATCH_SHARP.platforms.find((p) => p.id === platformId)!;
  const run = platform.scenarios[scenarioId];
  const { scale, ticks } = chooseScale(run.chartRows);
  const ferrismaRow = run.chartRows[0]!;
  const sharpParityRow = run.chartRows.find((r) => r.id === "sharp-parity")!;
  const napiRow = run.chartRows.find((r) => r.id === "napi-rs-image");
  const rustDiyRow = run.chartRows.find((r) => r.id === "rust-diy");

  const describeRow = (barRow: { id: string }, cut: boolean) => {
    const entry = run.chartRows.find((r) => r.id === barRow.id);
    if (entry === undefined) return null;
    const rate =
      scenarioId === "responsive-fanout"
        ? `${entry.outputsPerSec.toFixed(1)} outputs/s (${entry.imagesPerSec.toFixed(1)} img/s)`
        : `${entry.imagesPerSec.toFixed(1)} img/s`;
    return (
      <>
        <strong>{entry.label}</strong> · {entry.configLabel}
        <br />
        Wall: {entry.wallSeconds.toFixed(2)} s ({entry.ratio.toFixed(2)}×
        {cut ? ", bar truncated at edge" : ""}) · {rate}
        <br />
        Item p50/p95: {entry.p50Ms.toFixed(1)} / {entry.p95Ms.toFixed(1)} ms · Peak RSS:{" "}
        {entry.peakRssMiB.toFixed(1)} MiB · Output: {entry.outputMiB.toFixed(2)} MiB
      </>
    );
  };

  const throughputLabel = scenarioId === "responsive-fanout" ? "Outputs/s" : "Images/s";

  return (
    <>
      <MonoBarChart
        title={`${scenarioMeta.label} on ${platform.label}`}
        description={
          <>
            {scenarioMeta.description} Relative median wall time vs. Ferrisma Rust (
            {ferrismaRow.wallSeconds.toFixed(2)} s, {ferrismaRow.peakRssMiB.toFixed(0)} MiB RSS).
            Sharp linear parity: {sharpParityRow.ratio.toFixed(2)}× (
            {sharpParityRow.peakRssMiB.toFixed(0)} MiB RSS)
            {rustDiyRow !== undefined
              ? `; Rust DIY: ${rustDiyRow.ratio.toFixed(2)}× (${rustDiyRow.peakRssMiB.toFixed(0)} MiB RSS)`
              : ""}
            {napiRow !== undefined
              ? `; @napi-rs/image (gamma): ${napiRow.ratio.toFixed(2)}× (${napiRow.peakRssMiB.toFixed(0)} MiB RSS)`
              : ""}
            . Lower is faster.
          </>
        }
        label={`Relative wall time for ${scenarioMeta.label} on ${platform.label}, lower is faster`}
        toggles={
          <>
            <MonoSegmented
              label="Batch scenario"
              value={scenarioId}
              onChange={(v) => {
                setScenarioId(v as BatchScenarioId);
              }}
              options={BATCH_SHARP.scenarios.map((s) => ({ value: s.id, label: s.label }))}
            />
            <MonoSegmented
              label="Runner platform"
              value={platformId}
              onChange={(v) => {
                setPlatformId(v as BatchPlatformId);
              }}
              options={BATCH_SHARP.platforms.map((p) => ({ value: p.id, label: p.label }))}
            />
          </>
        }
        rows={run.chartRows.map((entry) => ({
          id: entry.id,
          label: entry.label,
          sub: entry.sub,
          value: entry.ratio,
          own: entry.own,
        }))}
        scale={scale}
        ticks={ticks}
        describe={describeRow}
        conditions={
          <MonoMeasured
            on={BATCH_SHARP.measuredDate}
            machine={`${platform.runner} (${platform.arch}, ${platform.cpus} logical CPUs)`}
            revision={`Ferrisma ${BATCH_SHARP.versions.ferrisma} (${BATCH_SHARP.commit}), Sharp ${BATCH_SHARP.versions.sharp}, @napi-rs/image ${BATCH_SHARP.versions.napiRsImage ?? "1.16.1"}, Rust DIY ${BATCH_SHARP.versions.rustDiy ?? "image-0.25+fir-5.1"}, magick-wasm ${BATCH_SHARP.versions.magickWasm ?? "0.0.47"}`}
            more={[
              {
                label: "Workload",
                value: `${run.images} inputs (${run.totalInputMp.toFixed(1)} MP) → ${run.outputs} outputs`,
              },
              {
                label: "Protocol",
                value: `Interleaved, ${BATCH_SHARP.io} I/O, ${BATCH_SHARP.reps} reps + ${BATCH_SHARP.warmup} warmup`,
              },
              ...(run.fanoutStats !== null
                ? [
                    {
                      label: "Recipe reuse",
                      value: `${run.fanoutStats.decoderRequests} decodes, ${run.fanoutStats.resizeExecutions} resizes, ${run.fanoutStats.sharedIntermediateReuses} shared reuses`,
                    },
                  ]
                : []),
              {
                label: "Corpus",
                value: BATCH_SHARP.corpus,
              },
            ]}
          >
            <a href={blob(BATCH_SHARP.recordPath)}>Full benchmark record&nbsp;→</a>{" "}
            <a href={BATCH_SHARP.runUrl}>CI run #{BATCH_SHARP.runId}&nbsp;→</a>
          </MonoMeasured>
        }
        after={
          <MonoTableView summary="Show every measured configuration (wall time, throughput, latency, output size, Peak RSS)">
            <div className="fx-table-wrap fx-flush">
              <table className="mono-table fx-speed">
                <thead>
                  <tr>
                    <th scope="col">Configuration</th>
                    <th scope="col">Track</th>
                    <th scope="col" className="mono-num">
                      Median wall
                    </th>
                    <th scope="col" className="mono-num">
                      {throughputLabel}
                    </th>
                    <th scope="col" className="mono-num">
                      p50 / p95
                    </th>
                    <th scope="col" className="mono-num">
                      Output
                    </th>
                    <th scope="col" className="mono-num">
                      Peak RSS
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {run.allRows.map((row) => (
                    <tr key={`${row.config}-${row.mode}`}>
                      <th scope="row">{row.config}</th>
                      <td>{row.mode}</td>
                      <td className="mono-num">
                        {row.wallSeconds.toFixed(3)} s ({row.ratio.toFixed(2)}×)
                      </td>
                      <td className="mono-num">
                        {(scenarioId === "responsive-fanout"
                          ? row.outputsPerSec
                          : row.imagesPerSec
                        ).toFixed(1)}
                      </td>
                      <td className="mono-num">
                        {row.p50Ms.toFixed(1)} / {row.p95Ms.toFixed(1)} ms
                      </td>
                      <td className="mono-num">{row.outputMiB.toFixed(2)} MiB</td>
                      <td className="mono-num">{row.peakRssMiB.toFixed(1)} MiB</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </MonoTableView>
        }
      />
    </>
  );
}

export default function Compare() {
  return (
    <div className="fx-home fx-explainer">
      <section className="mono-opening fx-explainer-opening" aria-labelledby="fx-vs-title">
        <p className="mono-kicker">Ferrisma · Comparison</p>
        <h1 id="fx-vs-title">
          Ferrisma vs. Sharp &amp; alternatives
          <span className="mono-second">
            Measured against Sharp (libvips), @napi-rs/image, a DIY Rust stack, and ImageMagick 7
          </span>
        </h1>
        <p className="mono-standfirst">
          Sharp (libvips) is the mature Node.js incumbent, <code>@napi-rs/image</code> is its most
          popular Rust N-API challenger, hand-rolling <code>image</code> +{" "}
          <code>fast_image_resize</code> is the usual Rust alternative, and ImageMagick 7 remains
          the Swiss-Army knife. Here is where each one shines—and where Ferrisma pulls ahead.
        </p>
        <nav className="fx-contents" aria-label="On this page">
          <a href="#when">When to choose which</a>
          <a href="#batch">5-engine benchmarks</a>
          <a href="#fairness">Fairness &amp; caveats</a>
          <a href="#features">Feature matrix</a>
          <a href="#single-photo">Single-photo AVIF race</a>
        </nav>
      </section>

      <MonoEngraving seed={17} />

      <MonoSection
        id="when"
        title="When Ferrisma, and when an alternative."
        standfirst="Different toolchains and different defaults fit different jobs. Start with the trade-offs before looking at a single chart."
      >
        <div className="fx-ledger">
          <div>
            <h3>Reach for Ferrisma when…</h3>
            <ul>
              <li>
                You build in Rust—or want a single self-contained binary with{" "}
                <strong>zero C/C++ compilers, CMake, NASM, or system libvips</strong> dependencies
                (even the Rust DIY stack needed a C compiler for <code>libwebp-sys</code> and NASM
                for <code>rav1e</code> on x86-64).
              </li>
              <li>
                Your pipeline fans each uploaded photo out to multiple crops, responsive widths, and
                formats (<code>Recipe</code> decodes once and reuses shared resized intermediates at
                a fraction of the memory).
              </li>
              <li>
                You want <strong>linear-light resizing by default</strong>, fail-closed color
                policies (untagged, ICC, HDR, CMYK), and a structured <code>ProcessingReport</code>{" "}
                naming everything left out.
              </li>
              <li>
                Predictable, low peak memory matters—in the 5-engine batch runs below, Ferrisma
                holds the lowest peak RSS in every scenario across all three platforms.
              </li>
            </ul>
          </div>
          <div>
            <h3>Reach for Sharp or another engine when…</h3>
            <ul>
              <li>
                You need formats beyond still JPEG, PNG, WebP, AVIF, and JPEG XL—including{" "}
                <strong>GIF, TIFF, HEIF, SVG, PDF, or animated WebP/GIF</strong> (Sharp /
                ImageMagick).
              </li>
              <li>
                You need general image editing and filtering (blur, median, convolution kernels,
                modulate/tint, SVG/text overlays, or Deep Zoom tile pyramids).
              </li>
              <li>
                You want a battle-tested Node.js production library today: Sharp (<code>0.35.x</code>
                ) and <code>@napi-rs/image</code> (<code>1.x</code>) are mature on npm, whereas
                Ferrisma is pre-1.0 and its Node.js N-API binding is still experimental.
              </li>
              <li>
                Gamma-encoded resizing without ICC conversion is acceptable and your primary load is
                single-output WebP downscaling (<code>@napi-rs/image</code> and Sharp defaults trade
                color accuracy for speed there).
              </li>
            </ul>
          </div>
        </div>
      </MonoSection>

      <MonoEngraving seed={18} />

      <MonoSection
        id="batch"
        title="Five engines, four workloads, three platforms."
        standfirst="Ferrisma (Rust & Node N-API), Sharp (linear parity & defaults), @napi-rs/image, a linear-light Rust DIY stack, and multi-worker ImageMagick 7 run interleaved inside the same CI job."
      >
        <MonoWide>
          <BatchExplorer />
        </MonoWide>
        <MonoPassage
          note={{
            side: "right",
            term: "Memory under fan-out",
            children:
              "On 4× 24–60 MP responsive fan-out, Ferrisma stays at ~450–470 MiB RSS across all three platforms, whereas Sharp parity peaks at 3.1–3.8 GiB and @napi-rs/image spikes to 9.9–10.2 GiB on Linux (and thrashes to 65.6 s on the smaller macOS VM).",
          }}
        >
          <p>
            On <strong>responsive fan-out</strong> (four 24–60 MP photographs expanded into 40 WebP
            and AVIF outputs), Ferrisma's single-decode <code>Recipe</code> engine leads every
            competitor on every platform by <strong>3.2× to 19.3×</strong> while using{" "}
            <strong>3× to 22× less memory</strong>: 3.8×–4.3× ahead of the hand-rolled Rust DIY
            stack (even though Rust DIY also decodes once and reuses intermediates), 4.2×–4.7× ahead
            of Sharp linear parity, 3.2×–4.0× ahead of <code>@napi-rs/image</code> on Linux (19.3×
            on macOS under memory pressure), and 8.8×–11.2× ahead of multi-worker ImageMagick 7.
          </p>
          <p>
            On <strong>AVIF thumbnails</strong>, Ferrisma beats Sharp parity by 3.7×–4.9×, the Rust
            DIY <code>ravif</code> stack by 5.6×–7.1×, and ImageMagick 7 by 3.8×–4.5×.{" "}
            <code>@napi-rs/image</code> is the closest contender on single-output wall time (and
            edges ahead on <strong>1200 px bulk WebP resizing</strong> at 0.79×–0.93× wall time by
            skipping linear-light conversion and ICC transforms), while still requiring{" "}
            <strong>8× to 11× more peak RSS</strong> than Ferrisma Rust (624–887 MiB vs. 56–85 MiB).
            Across Linux runners, Ferrisma's experimental Node.js N-API binding tracks native Rust
            virtually 1:1 (0.98×–1.00× wall time).
          </p>
        </MonoPassage>
      </MonoSection>

      <MonoEngraving seed={19} />

      <MonoSection
        id="fairness"
        title="Fairness tracks and honest caveats."
        standfirst="No engine is handicapped with a strawman setup, and every semantic difference is labeled directly next to the numbers."
      >
        <MonoTerms
          columns={2}
          prose
          className="fx-terms"
          items={[
            {
              term: "Sharp (linear parity vs. defaults)",
              description:
                'Parity enables autoOrient(), pipelineColourspace("scrgb"), Lanczos3, fastShrinkOnLoad: false, and two-step ICC conversion to avoid Sharp\'s scrgb + embedded-ICC black-output bug. Defaults shows Sharp out of the box (gamma resize + fastShrinkOnLoad; up to 36 SSIMULACRA 2 points lower on high-contrast detail in our M2 study).',
            },
            {
              term: "@napi-rs/image (gamma)",
              description:
                "Runs @napi-rs/image's fastest SIMD path (fastResize with Lanczos3, libwebp, and rav1e). It resizes in gamma-encoded sRGB without ICC conversion and has no .clone() or Recipe API, so fan-out runs one Transformer per output.",
            },
            {
              term: "Rust DIY (image + fast_image_resize)",
              description:
                "A clean, idiomatic standalone Rust binary combining image 0.25, avif-decode 3.0, moxcms 0.9, fast_image_resize 5.5 (SIMD Lanczos3 with linear-light sRGB LUT mapper), webp 0.3, ravif 0.11, and rayon—with single decode and shared resized intermediates on fan-out. Note that it still requires a C compiler (libwebp-sys) and NASM (rav1e on x86-64).",
            },
            {
              term: "ImageMagick 7 (magick-wasm)",
              description:
                "Runs the pinned official ImageMagick 7 WASM package across Node.js worker_threads (one worker per logical CPU), using linear-light ColorSpace.RGB Lanczos resizing and single-decode .clone() on fan-out. WASM overhead contributes to its slower wall times relative to native C/Rust.",
            },
            {
              term: "AVIF encoders & output sizes",
              description:
                "Ferrisma and Sharp encode AVIF with libaom (Ferrisma q=60/speed 6 vs. Sharp q=50/effort 4); @napi-rs/image and Rust DIY use rav1e/ravif (q=60/speed 6); magick-wasm uses libheif/aom (q=60). Sharp's effort=4 produces smaller AVIF bytes at higher CPU cost—every total output size is shown in the tables.",
            },
            {
              term: "100% dimension parity verified",
              description:
                "Every engine and every scenario on all three platforms passed automated pixel-dimension verification against Ferrisma (0 failures and 0 mismatches across 200 outputs per platform).",
            },
          ]}
        />
        <p className="fx-section-link">
          <a href={blob("docs/benchmarks/batch-sharp-suite.md")}>Batch suite methodology</a>
          <a href={blob(BATCH_SHARP.recordPath)}>
            Full {BATCH_SHARP.measuredDate} 5-engine record
          </a>
          <a href={blob("scripts/bench/rust-diy-bench/src/main.rs")}>Rust DIY comparator source</a>
          <a href={blob("docs/benchmarks/M2-sharp-comparison.md")}>
            Gamma vs. scRGB study (M2)
          </a>
        </p>
      </MonoSection>

      <MonoEngraving seed={20} />

      <MonoSection
        id="features"
        title="Five-way feature and contract matrix."
        standfirst="Where Ferrisma is stricter or self-contained, and where Sharp, @napi-rs/image, a DIY Rust stack, or ImageMagick cover more ground."
      >
        <MonoWide>
          <MonoComparisonTable
            caption="Capabilities, toolchain requirements, and defaults across Ferrisma and four alternatives. Rows where alternatives cover more are marked neutrally."
            subject="Area"
            contenders={CONTENDERS}
            rows={FEATURE_ROWS}
          />
        </MonoWide>
        <MonoCaption>
          Ferrisma's supported inputs, refusals, and Cargo feature tiers are verified against real
          fixtures in the <a href={path("guide/supported-matrix")}>supported matrix</a>. Sharp
          capabilities reflect Sharp {BATCH_SHARP.versions.sharp} with prebuilt libvips{" "}
          {BATCH_SHARP.versions.libvips}; <code>@napi-rs/image</code> reflects{" "}
          {BATCH_SHARP.versions.napiRsImage ?? "1.16.1"}; ImageMagick reflects{" "}
          <code>@imagemagick/magick-wasm</code> {BATCH_SHARP.versions.magickWasm ?? "0.0.47"}.
        </MonoCaption>
      </MonoSection>

      <MonoEngraving seed={21} />

      <MonoSection
        id="single-photo"
        title="Single-photo quality-matched AVIF race."
        standfirst="For single large photographs matched strictly on SSIMULACRA 2 score, see the interactive race on the homepage."
      >
        <MonoPassage>
          <p>
            Before building the cross-platform batch suite, we also timed Ferrisma 0.2.0, Sharp
            0.35.6, and the standalone <code>vips</code> 8.19.0 command line on four 24–60 MP
            camera originals resized to 1600 px AVIF 4:4:4 in linear light, with every encoder
            bisected to within 0.5 SSIMULACRA 2 points of the same visual quality.
          </p>
          <p>
            That earlier run took place on one Apple M1 Ultra that was also running other work, so
            the homepage race explicitly marks its ratios as indicative and links the full record
            with per-row load averages.
          </p>
        </MonoPassage>
        <p className="fx-section-link">
          <a href={path("#speed")}>Open the interactive homepage race</a>
          <a href={RACE_RECORD.href}>{RACE_RECORD.title}</a>
        </p>
      </MonoSection>

      <MonoClosing
        title="Inspect the measurements, or try a recipe."
        standfirst="Every figure on this page comes from a reproducible benchmark script and a committed record."
        actions={
          <>
            <MonoAction href={path("guide/getting-started")} primary>
              Get started with Ferrisma
            </MonoAction>
            <MonoAction href={path("quality-calibration")}>Quality calibration</MonoAction>
          </>
        }
        links={
          <>
            <a href={path("how-it-is-built")}>How Ferrisma is built</a>
            <a href={blob(BATCH_SHARP.recordPath)}>5-engine benchmark record</a>
            <a href={REPOSITORY}>GitHub repository</a>
          </>
        }
      />
    </div>
  );
}
