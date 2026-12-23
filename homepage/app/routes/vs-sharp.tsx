/*
 * Ferrisma vs. Sharp comparison: when to reach for each tool, interleaved
 * cross-platform batch benchmarks (Rust, Node N-API, and Sharp in both linear
 * parity and default gamma-space modes), fairness methodology, and an honest
 * feature and contract matrix.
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
  { title: "Ferrisma vs. Sharp — Batch benchmarks & feature comparison" },
  {
    name: "description",
    content:
      "When to choose Ferrisma or Sharp (libvips), interleaved batch and responsive fan-out benchmarks across Linux x86-64, Linux ARM64 and macOS ARM64, and an honest feature comparison.",
  },
];

const CONTENDERS: Contender[] = [
  { id: "ferrisma", label: `Ferrisma ${RELEASE}`, own: true },
  { id: "sharp", label: `Sharp ${BATCH_SHARP.versions.sharp} (libvips)` },
];

const FEATURE_ROWS: ComparisonRow[] = [
  {
    label: "Build & runtime dependencies",
    detail: "What a CI runner or server container needs to build and run",
    values: {
      ferrisma: { mark: "yes", note: "Cargo alone; no C/C++ compiler, CMake, NASM, or system libvips" },
      sharp: { mark: "partial", note: "Prebuilt libvips binaries on common targets; C/C++ build elsewhere" },
    },
  },
  {
    label: "Primary ecosystem",
    detail: "First-class API maturity today",
    behind: true,
    values: {
      ferrisma: { mark: "partial", note: "Rust library & CLI; experimental Node.js N-API binding" },
      sharp: { mark: "yes", note: "De-facto Node.js standard with years of ecosystem integration" },
    },
  },
  {
    label: "Still web formats (read & write)",
    detail: "JPEG, PNG, WebP, AVIF, and JPEG XL out of the box",
    values: {
      ferrisma: {
        mark: "yes",
        note: "JPEG, PNG, WebP, 8/10/12-bit AVIF, and JPEG XL built into the workspace",
      },
      sharp: {
        mark: "partial",
        note: "JPEG, PNG, WebP, and 8-bit AVIF prebuilt; JPEG XL and 10-bit AVIF need custom libvips",
      },
    },
  },
  {
    label: "Additional formats & animation",
    detail: "GIF, TIFF, HEIF, SVG, PDF, and multi-frame animation",
    behind: true,
    values: {
      ferrisma: { mark: "no", note: "Still images only; animated inputs are explicitly refused" },
      sharp: { mark: "yes", note: "GIF, TIFF, HEIF, SVG, PDF, and animated WebP/GIF" },
    },
  },
  {
    label: "Default resize color space",
    detail: "How pixels are averaged during downscaling",
    values: {
      ferrisma: { mark: "yes", note: "Linear light (f32 exact sRGB transfer) by default" },
      sharp: {
        mark: "partial",
        note: 'Gamma-encoded sRGB by default; linear via pipelineColourspace("scrgb")',
      },
    },
  },
  {
    label: "Color policy & HDR handling",
    detail: "Untagged files, ICC profiles, CMYK, and BT.2100 PQ/HLG",
    values: {
      ferrisma: {
        mark: "yes",
        note: "Fail-closed by default; opt-in ICC (moxcms), HDR preserve, and BT.2408 tone mapping",
      },
      sharp: {
        mark: "partial",
        note: "Permissive defaults; ICC via LittleCMS (scrgb + embedded ICC needs a two-step workaround)",
      },
    },
  },
  {
    label: "Multi-output responsive recipes",
    detail: "Generating multiple crops, widths, and formats from one upload",
    values: {
      ferrisma: {
        mark: "yes",
        note: "Declarative Recipe API: one decode, shared resized intermediates, density-aware quality",
      },
      sharp: { mark: "partial", note: "Manual .clone() fan-out per output variant" },
    },
  },
  {
    label: "Perceptual quality scale",
    detail: "One quality level across AVIF, WebP, JPEG XL, and JPEG",
    values: {
      ferrisma: {
        mark: "yes",
        note: "Low / Medium / High / Lossless calibrated to SSIMULACRA 2 (1×, 2×, 3×)",
      },
      sharp: { mark: "no", note: "Separate format-specific numeric knobs" },
    },
  },
  {
    label: "Geometry, compositing & filters",
    detail: "Transformations beyond resize and format conversion",
    behind: true,
    values: {
      ferrisma: {
        mark: "partial",
        note: "Crop, focus/XMP metadata, rotate/flip/flop, extend, flatten, composite, unsharp mask",
      },
      sharp: {
        mark: "yes",
        note: "All of those plus blur, median, convolution, modulate/tint, SVG/text, tile pyramids",
      },
    },
  },
  {
    label: "Conversion report & memory budget",
    detail: "Observability and predictable per-job memory bounds",
    values: {
      ferrisma: {
        mark: "yes",
        note: "Structured ProcessingReport (discarded items, buffers, timings) + MemoryBudget",
      },
      sharp: {
        mark: "partial",
        note: "Metadata inspection and global libvips cache/concurrency controls",
      },
    },
  },
  {
    label: "API stability",
    detail: "Semantic-versioning guarantees today",
    behind: true,
    values: {
      ferrisma: { mark: "partial", note: `Pre-1.0 preview (${RELEASE}); public API can still evolve` },
      sharp: { mark: "yes", note: "Mature 0.35.x production standard with broad deployment history" },
    },
  },
];

function chooseScale(rows: readonly BatchChartRow[]): { scale: number; ticks: number[] } {
  const max = Math.max(...rows.map((r) => r.ratio));
  if (max <= 2) return { scale: 2, ticks: [0, 0.5, 1, 1.5, 2] };
  if (max <= 3.5) return { scale: 4, ticks: [0, 1, 2, 3, 4] };
  if (max <= 6) return { scale: 6, ticks: [0, 1, 2, 4, 6] };
  return { scale: 8, ticks: [0, 1, 2, 4, 6, 8] };
}

function BatchExplorer() {
  const [scenarioId, setScenarioId] = useState<BatchScenarioId>("responsive-fanout");
  const [platformId, setPlatformId] = useState<BatchPlatformId>("linux-arm64");

  const scenarioMeta = BATCH_SHARP.scenarios.find((s) => s.id === scenarioId)!;
  const platform = BATCH_SHARP.platforms.find((p) => p.id === platformId)!;
  const run = platform.scenarios[scenarioId];
  const { scale, ticks } = chooseScale(run.chartRows);
  const ferrismaRow = run.chartRows[0]!;
  const sharpParityRow = run.chartRows.find((r) => r.id === "sharp-parity")!;
  const sharpDefaultsRow = run.chartRows.find((r) => r.id === "sharp-defaults")!;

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
            Sharp linear parity took {sharpParityRow.wallSeconds.toFixed(2)} s (
            {sharpParityRow.ratio.toFixed(2)}×, {sharpParityRow.peakRssMiB.toFixed(0)} MiB RSS);
            Sharp defaults took {sharpDefaultsRow.wallSeconds.toFixed(2)} s (
            {sharpDefaultsRow.ratio.toFixed(2)}×, {sharpDefaultsRow.peakRssMiB.toFixed(0)} MiB RSS).
            Lower is faster.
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
            revision={`Ferrisma ${BATCH_SHARP.versions.ferrisma} (${BATCH_SHARP.commit}) vs. Sharp ${BATCH_SHARP.versions.sharp} (libvips ${BATCH_SHARP.versions.libvips})`}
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
          <MonoTableView summary="Show every measured configuration for this scenario and platform">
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

export default function VsSharp() {
  return (
    <div className="fx-home fx-explainer">
      <section className="mono-opening fx-explainer-opening" aria-labelledby="fx-vs-title">
        <p className="mono-kicker">Ferrisma · Comparison</p>
        <h1 id="fx-vs-title">
          Ferrisma and Sharp
          <span className="mono-second">
            When to reach for each, and how they measure across batch workloads
          </span>
        </h1>
        <p className="mono-standfirst">
          Sharp, powered by libvips, is the mature workhorse for image processing in Node.js.
          Ferrisma takes a different bet: an all-Rust pipeline with owned codecs, strict color
          contracts, linear-light resizing by default, and single-decode multi-output recipes.
        </p>
        <nav className="fx-contents" aria-label="On this page">
          <a href="#when">When to choose which</a>
          <a href="#batch">Batch benchmarks</a>
          <a href="#fairness">Fairness &amp; caveats</a>
          <a href="#features">Feature matrix</a>
          <a href="#single-photo">Single-photo AVIF race</a>
        </nav>
      </section>

      <MonoEngraving seed={17} />

      <MonoSection
        id="when"
        title="When Ferrisma, and when Sharp."
        standfirst="Different toolchains and different defaults fit different jobs. Start with the trade-offs before looking at a single chart."
      >
        <div className="fx-ledger">
          <div>
            <h3>Reach for Ferrisma when…</h3>
            <ul>
              <li>
                You build in Rust—or want a single self-contained binary with{" "}
                <strong>zero C/C++ compilers, CMake, NASM, or system libvips</strong> dependencies.
              </li>
              <li>
                Your pipeline fans each uploaded photograph out to multiple crops, responsive
                widths, and formats (<code>Recipe</code> decodes once and reuses shared resized
                intermediates).
              </li>
              <li>
                You want <strong>linear-light resizing by default</strong>, fail-closed color
                policies (untagged, ICC, HDR, CMYK), and a structured <code>ProcessingReport</code>{" "}
                naming everything left out.
              </li>
              <li>
                Memory ceilings and AVIF or multi-output throughput matter on constrained workers
                and containers.
              </li>
            </ul>
          </div>
          <div>
            <h3>Reach for Sharp (libvips) when…</h3>
            <ul>
              <li>
                You need formats beyond still JPEG, PNG, WebP, AVIF, and JPEG XL—including{" "}
                <strong>GIF, TIFF, HEIF, SVG, PDF, or animated WebP/GIF</strong>.
              </li>
              <li>
                You need general image editing and filtering (blur, median, convolution kernels,
                modulate/tint, SVG/text overlays, or Deep Zoom tile pyramids).
              </li>
              <li>
                You want a battle-tested Node.js production library today. Ferrisma is pre-1.0, and
                its Node.js N-API binding is experimental.
              </li>
              <li>
                Gamma-encoded resizing with JPEG <code>fastShrinkOnLoad</code> is acceptable and
                your main workload is single-output WebP or JPEG bulk resizing.
              </li>
            </ul>
          </div>
        </div>
      </MonoSection>

      <MonoEngraving seed={18} />

      <MonoSection
        id="batch"
        title="Batch and responsive fan-out throughput."
        standfirst="Four real-world workloads run interleaved on the same GitHub Actions runners across Linux x86-64, Linux ARM64, and macOS ARM64."
      >
        <MonoWide>
          <BatchExplorer />
        </MonoWide>
        <MonoPassage
          note={{
            side: "right",
            term: "Interleaved runs",
            children:
              "GitHub runners vary across days, so every round alternates Ferrisma Rust, Ferrisma Node, and Sharp in forward and reverse order inside the same job.",
          }}
        >
          <p>
            The gap depends strongly on the workload. On <strong>responsive fan-out</strong> (four
            24–60 MP photographs expanded into 40 WebP and AVIF files), Ferrisma's{" "}
            <code>Recipe</code> engine decodes each input once and reuses 20 resized intermediates
            across formats—finishing several times sooner than Sharp at a fraction of the peak RSS.
            On <strong>AVIF thumbnails</strong>, Ferrisma leads on both wall time and memory; note
            however that each tool keeps its own AVIF encoder effort, and Sharp's{" "}
            <code>effort=4</code> emits smaller AVIF files in that scenario.
          </p>
          <p>
            On <strong>WebP thumbnails</strong>, Ferrisma leads Sharp's linear-light parity track on
            all three platforms at roughly a fifth to an eighth of the peak RSS. On{" "}
            <strong>1200 px bulk WebP resizing</strong>, linear-light parity wall times are close—and
            Sharp's default gamma-space track runs faster on x86-64 and macOS by skipping linear
            color conversion and enabling JPEG <code>fastShrinkOnLoad</code>. Across Linux runners,
            Ferrisma's experimental Node.js N-API binding tracks native Rust closely.
          </p>
        </MonoPassage>
      </MonoSection>

      <MonoEngraving seed={19} />

      <MonoSection
        id="fairness"
        title="Why we show two Sharp tracks—and what to watch for."
        standfirst="Comparing a linear-light pipeline against a gamma-space default compares different pictures. Both tracks stay visible so nothing is hidden."
      >
        <MonoTerms
          columns={2}
          prose
          className="fx-terms"
          items={[
            {
              term: "Sharp (linear parity)",
              description:
                'Configures Sharp with autoOrient(), pipelineColourspace("scrgb"), Lanczos3, fastShrinkOnLoad: false, and a two-step ICC conversion on ICC-tagged inputs to avoid Sharp\'s scrgb + embedded-ICC black-output bug without dropping profiles.',
            },
            {
              term: "Sharp (defaults)",
              description:
                "Sharp's idiomatic out-of-the-box settings: gamma-encoded sRGB resize and JPEG fastShrinkOnLoad. Faster on WebP resizes, but high-contrast detail darkens (up to 36 SSIMULACRA 2 points lower on kodim03 in our M2 study).",
            },
            {
              term: "AVIF encoder effort & file size",
              description:
                "The batch suite keeps each tool's default AVIF speed/effort (Ferrisma q=60/speed 6 vs. Sharp q=50/effort 4). Sharp produces smaller AVIF bytes in thumb-avif and responsive-fanout while spending more CPU time—every output size is listed in the table above.",
            },
            {
              term: "Dimension parity verified",
              description:
                "Every timed run checks that Ferrisma Rust, Ferrisma Node, and Sharp emit identical pixel dimensions for every single image and fan-out target, with zero failed items.",
            },
          ]}
        />
        <p className="fx-section-link">
          <a href={blob("docs/benchmarks/batch-sharp-suite.md")}>Batch suite methodology</a>
          <a href={blob(BATCH_SHARP.recordPath)}>
            Full {BATCH_SHARP.measuredDate} batch record
          </a>
          <a href={blob("docs/benchmarks/M2-sharp-comparison.md")}>
            Gamma vs. scRGB study (M2)
          </a>
        </p>
      </MonoSection>

      <MonoEngraving seed={20} />

      <MonoSection
        id="features"
        title="Feature and contract comparison."
        standfirst="Where Ferrisma is stricter or self-contained, and where Sharp covers far more ground."
      >
        <MonoWide>
          <MonoComparisonTable
            caption="Capabilities and defaults of Ferrisma and Sharp (libvips). Rows where Sharp currently covers more are marked neutrally."
            subject="Area"
            contenders={CONTENDERS}
            rows={FEATURE_ROWS}
          />
        </MonoWide>
        <MonoCaption>
          Ferrisma's supported inputs, refusals, and Cargo feature tiers are verified against real
          fixtures in the <a href={path("guide/supported-matrix")}>supported matrix</a>. Sharp
          capabilities reflect Sharp {BATCH_SHARP.versions.sharp} with its standard prebuilt libvips{" "}
          {BATCH_SHARP.versions.libvips} binaries.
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
            <a href={blob(BATCH_SHARP.recordPath)}>Batch benchmark record</a>
            <a href={REPOSITORY}>GitHub repository</a>
          </>
        }
      />
    </div>
  );
}
