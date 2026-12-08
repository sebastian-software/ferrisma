/*
 * Interactive SSIMULACRA 2 quality calibration explorer & methodology page
 * (ADR-0045 Decisions 5 & 6). All numbers and sample images come from
 * `../calibration-data.generated`, produced by `scripts/calibrate-quality.py`.
 */
import { useState } from "ardo/react";
import type { ArdoMetaFunction } from "ardo/runtime";
import { ArdoCodeBlock } from "ardo/ui";
import {
  MonoAction,
  MonoCaption,
  MonoClosing,
  MonoEngraving,
  MonoPassage,
  MonoSection,
  MonoTerms,
  MonoWide,
} from "ferramenta-family/monografie";

import { CALIBRATION_DATA } from "../calibration-data.generated";
import { REPOSITORY, blob, path } from "../ferrisma";

export const handle = { layout: "bare" };
export const meta: ArdoMetaFunction = () => [
  { title: "Quality calibration — Ferrisma" },
  {
    name: "description",
    content:
      "How Ferrisma calibrates one perceptual quality scale (SSIMULACRA 2) across AVIF, WebP, and JPEG XL and across 1×, 2×, and 3× display densities, with real encoded examples.",
  },
];

type LevelKey = "low" | "medium" | "high" | "lossless";
type FormatKey = "avif" | "webp" | "jxl";

const LEVEL_META: Record<LevelKey, { label: string; target: string; desc: string }> = {
  low: {
    label: "Low",
    target: "SSIMULACRA 2 ≈ 60",
    desc: "Compact web delivery — smallest files, visible compression on close inspection.",
  },
  medium: {
    label: "Medium",
    target: "SSIMULACRA 2 ≈ 75",
    desc: "Balanced web default — strong compression without distracting artifacts.",
  },
  high: {
    label: "High",
    target: "SSIMULACRA 2 ≈ 85",
    desc: "Excellent fidelity — artifacts not noticeable in-place; AVIF switches to 4:4:4.",
  },
  lossless: {
    label: "Lossless",
    target: "SSIMULACRA 2 = 100",
    desc: "Mathematically exact reconstruction of every pixel.",
  },
};

const FORMAT_LABELS: Record<FormatKey, string> = {
  avif: "AVIF",
  webp: "WebP",
  jxl: "JPEG XL",
};

function fmtKb(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  }
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function pctSaved(bytes: number, original: number): string {
  if (original <= 0) return "—";
  const pct = Math.round((1 - bytes / original) * 100);
  return pct >= 0 ? `−${pct}%` : `+${Math.abs(pct)}%`;
}

function RateDistortionChart() {
  const w = 720;
  const h = 340;
  const padL = 56;
  const padR = 24;
  const padT = 22;
  const padB = 46;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;

  const minScore = 40;
  const maxScore = 98;
  const maxKb = 120;

  const xOf = (bytes: number) => {
    const kb = Math.min(maxKb, bytes / 1024);
    return padL + (kb / maxKb) * plotW;
  };
  const yOf = (score: number) => {
    const clamped = Math.max(minScore, Math.min(maxScore, score));
    return padT + ((maxScore - clamped) / (maxScore - minScore)) * plotH;
  };

  const series: {
    key: keyof typeof CALIBRATION_DATA.curves;
    label: string;
    color: string;
    dash?: string;
  }[] = [
    { key: "avif_420", label: "AVIF 4:2:0 (speed 6)", color: "#1d5fa7" },
    { key: "avif_444", label: "AVIF 4:4:4 (speed 6)", color: "#2d8a6c", dash: "6 3" },
    { key: "jxl", label: "JPEG XL (VarDCT)", color: "#9c4221" },
    { key: "webp", label: "WebP (method 4)", color: "#6b7280", dash: "2 3" },
  ];

  const targets = [
    { score: 85, label: "High (85)" },
    { score: 75, label: "Medium (75)" },
    { score: 60, label: "Low (60)" },
  ];

  return (
    <figure className="fx-cal-chart-wrap">
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="fx-cal-chart"
        role="img"
        aria-label="Median SSIMULACRA 2 score versus encoded file size in kilobytes for AVIF 4:2:0, AVIF 4:4:4, JPEG XL, and WebP across the nine-image calibration corpus."
      >
        {/* Horizontal grid + target bands */}
        {[50, 60, 70, 75, 80, 85, 90, 95].map((score) => {
          const y = yOf(score);
          const target = targets.find((t) => t.score === score);
          return (
            <g key={score}>
              <line
                x1={padL}
                x2={w - padR}
                y1={y}
                y2={y}
                stroke={target ? "var(--mono-steel-2, #8b95a5)" : "var(--mono-hair-2, #e2e5ea)"}
                strokeDasharray={target ? "4 4" : undefined}
                strokeWidth={target ? 1.2 : 1}
              />
              <text
                x={padL - 8}
                y={y + 4}
                textAnchor="end"
                fontSize="11"
                fill="var(--mono-ink-3, #5f6672)"
              >
                {score}
              </text>
              {target && (
                <text
                  x={w - padR - 4}
                  y={y - 4}
                  textAnchor="end"
                  fontSize="10"
                  fontWeight="600"
                  fill="var(--mono-ink-2, #38404d)"
                >
                  {target.label}
                </text>
              )}
            </g>
          );
        })}

        {/* Vertical KB ticks */}
        {[0, 20, 40, 60, 80, 100, 120].map((kb) => {
          const x = xOf(kb * 1024);
          return (
            <g key={kb}>
              <line
                x1={x}
                x2={x}
                y1={padT}
                y2={h - padB}
                stroke="var(--mono-hair-2, #e8eaee)"
                strokeWidth={1}
              />
              <text
                x={x}
                y={h - padB + 18}
                textAnchor="middle"
                fontSize="11"
                fill="var(--mono-ink-3, #5f6672)"
              >
                {kb} KB
              </text>
            </g>
          );
        })}

        {/* Axis labels */}
        <text
          x={padL + plotW / 2}
          y={h - 6}
          textAnchor="middle"
          fontSize="11.5"
          fill="var(--mono-ink-2, #38404d)"
        >
          Median file size at 768×512 (kilobytes, capped at 120 KB)
        </text>
        <text
          x={14}
          y={padT + plotH / 2}
          textAnchor="middle"
          fontSize="11.5"
          fill="var(--mono-ink-2, #38404d)"
          transform={`rotate(-90 14 ${padT + plotH / 2})`}
        >
          Median SSIMULACRA 2
        </text>

        {/* Curves */}
        {series.map(({ key, color, dash }) => {
          const pts = CALIBRATION_DATA.curves[key].filter((p) => p.medianBytes <= maxKb * 1024);
          if (pts.length === 0) return null;
          const d = pts
            .map((p, i) => `${i === 0 ? "M" : "L"}${xOf(p.medianBytes).toFixed(1)},${yOf(p.medianScore).toFixed(1)}`)
            .join(" ");
          return (
            <g key={key}>
              <path
                d={d}
                fill="none"
                stroke={color}
                strokeWidth={2.2}
                strokeDasharray={dash}
              />
              {pts.map((p) => (
                <circle
                  key={`${key}-${p.knob}`}
                  cx={xOf(p.medianBytes)}
                  cy={yOf(p.medianScore)}
                  r={3.2}
                  fill={color}
                >
                  <title>{`${key} knob=${p.knob}: ${fmtKb(p.medianBytes)}, SSIMULACRA 2 ${p.medianScore}`}</title>
                </circle>
              ))}
            </g>
          );
        })}
      </svg>
      <div className="fx-cal-legend">
        {series.map(({ key, label, color }) => (
          <span key={key} className="fx-cal-legend-item">
            <span className="fx-cal-swatch" style={{ backgroundColor: color }} />
            {label}
          </span>
        ))}
      </div>
      <MonoCaption>
        Median rate–distortion curves across all {CALIBRATION_DATA.corpusCount} corpus images
        (768×512, 5 classes), encoded by Ferrisma and scored with <code>ssimulacra2 0.5.1</code>.
        Higher and further left is better.
      </MonoCaption>
    </figure>
  );
}

function InteractiveExplorer() {
  const [sceneIdx, setSceneIdx] = useState(0);
  const [level, setLevel] = useState<LevelKey>("medium");
  const [format, setFormat] = useState<FormatKey | "all">("all");
  const [showOriginal, setShowOriginal] = useState(false);
  const [zoomed, setZoomed] = useState(false);

  const scene = CALIBRATION_DATA.scenes[sceneIdx];
  const levelFormats = scene.levels[level];
  const assetPath = (src: string) => path(src.replace(/^\//, ""));

  return (
    <div className="fx-cal-explorer">
      <div className="fx-cal-controls">
        <div className="fx-cal-control-group">
          <span className="fx-cal-label">Specimen</span>
          <div className="fx-cal-pills" role="group" aria-label="Specimen image">
            {CALIBRATION_DATA.scenes.map((s, idx) => (
              <button
                key={s.id}
                type="button"
                className={idx === sceneIdx ? "fx-cal-pill is-active" : "fx-cal-pill"}
                onClick={() => setSceneIdx(idx)}
              >
                {s.title}
              </button>
            ))}
          </div>
        </div>

        <div className="fx-cal-control-group">
          <span className="fx-cal-label">Quality tier</span>
          <div className="fx-cal-pills" role="group" aria-label="Quality level">
            {(["low", "medium", "high", "lossless"] as LevelKey[]).map((lv) => (
              <button
                key={lv}
                type="button"
                className={lv === level ? "fx-cal-pill is-active" : "fx-cal-pill"}
                onClick={() => setLevel(lv)}
              >
                {LEVEL_META[lv].label}
              </button>
            ))}
          </div>
        </div>

        <div className="fx-cal-control-group">
          <span className="fx-cal-label">View</span>
          <div className="fx-cal-pills" role="group" aria-label="Format view">
            <button
              type="button"
              className={format === "all" ? "fx-cal-pill is-active" : "fx-cal-pill"}
              onClick={() => setFormat("all")}
            >
              All formats
            </button>
            {(["avif", "webp", "jxl"] as FormatKey[]).map((fmt) => (
              <button
                key={fmt}
                type="button"
                className={format === fmt ? "fx-cal-pill is-active" : "fx-cal-pill"}
                onClick={() => setFormat(fmt)}
              >
                {FORMAT_LABELS[fmt]}
              </button>
            ))}
            <button
              type="button"
              className={zoomed ? "fx-cal-pill is-active" : "fx-cal-pill"}
              onClick={() => setZoomed((z) => !z)}
            >
              {zoomed ? "Zoom 2× (on)" : "Zoom 2×"}
            </button>
          </div>
        </div>
      </div>

      <p className="fx-cal-tier-note">
        <strong>
          {LEVEL_META[level].label} ({LEVEL_META[level].target}):
        </strong>{" "}
        {LEVEL_META[level].desc} Specimen: {scene.note}
      </p>

      {format === "all" ? (
        <div className="fx-cal-grid">
          <figure className="fx-cal-card">
            <div className={zoomed ? "fx-cal-frame is-zoomed" : "fx-cal-frame"}>
              <img
                src={assetPath(scene.originalSrc)}
                width={scene.width}
                height={scene.height}
                alt={`${scene.title} lossless original`}
              />
            </div>
            <figcaption className="fx-cal-meta">
              <strong>Original (PNG)</strong>
              <span>{fmtKb(scene.originalBytes)}</span>
              <span>Reference · 100.0</span>
              <small>Uncompressed sRGB reference</small>
            </figcaption>
          </figure>

          {(["avif", "webp", "jxl"] as FormatKey[]).map((fmt) => {
            const item = levelFormats[fmt];
            return (
              <figure key={fmt} className="fx-cal-card">
                <div className={zoomed ? "fx-cal-frame is-zoomed" : "fx-cal-frame"}>
                  <img
                    src={assetPath(item.src)}
                    width={scene.width}
                    height={scene.height}
                    alt={`${scene.title} encoded as ${FORMAT_LABELS[fmt]} at ${LEVEL_META[level].label}`}
                  />
                </div>
                <figcaption className="fx-cal-meta">
                  <strong>{FORMAT_LABELS[fmt]}</strong>
                  <span>
                    {fmtKb(item.bytes)} ({pctSaved(item.bytes, scene.originalBytes)})
                  </span>
                  <span>SSIMULACRA 2: {item.ssimulacra2.toFixed(1)}</span>
                  <small>{item.setting}</small>
                </figcaption>
              </figure>
            );
          })}
        </div>
      ) : (
        <div className="fx-cal-single">
          <div className="fx-cal-single-bar">
            <span>
              Showing:{" "}
              <strong>
                {showOriginal
                  ? "Original PNG reference"
                  : `${FORMAT_LABELS[format]} · ${LEVEL_META[level].label} (${levelFormats[format].setting})`}
              </strong>
            </span>
            <button
              type="button"
              className={showOriginal ? "fx-cal-pill is-active" : "fx-cal-pill"}
              onMouseDown={() => setShowOriginal(true)}
              onMouseUp={() => setShowOriginal(false)}
              onMouseLeave={() => setShowOriginal(false)}
              onClick={() => setShowOriginal((v) => !v)}
            >
              {showOriginal ? "Showing Original (click to toggle)" : "Compare with Original"}
            </button>
          </div>
          <div className={zoomed ? "fx-cal-frame is-zoomed" : "fx-cal-frame"}>
            <img
              src={assetPath(showOriginal ? scene.originalSrc : levelFormats[format].src)}
              width={scene.width}
              height={scene.height}
              alt={`${scene.title} ${showOriginal ? "original" : FORMAT_LABELS[format]}`}
            />
          </div>
          <div className="fx-cal-single-stats">
            <span>
              <strong>Encoded size:</strong> {fmtKb(levelFormats[format].bytes)} (
              {pctSaved(levelFormats[format].bytes, scene.originalBytes)} vs PNG)
            </span>
            <span>
              <strong>SSIMULACRA 2:</strong> {levelFormats[format].ssimulacra2.toFixed(1)}
            </span>
            <span>
              <strong>Settings:</strong> <code>{levelFormats[format].setting}</code>
            </span>
          </div>
        </div>
      )}

      <MonoCaption>
        AVIF and WebP samples are served directly as encoded by Ferrisma. JPEG XL previews are
        decoded from Ferrisma's <code>.jxl</code> output to lossless PNG so every browser renders
        the exact JPEG XL pixels while displaying the measured <code>.jxl</code> file size.
      </MonoCaption>
    </div>
  );
}

export default function QualityCalibrationPage() {
  const { recommendedTable: t, densitySummary, summary1x } = CALIBRATION_DATA;

  return (
    <div className="fx-home">
      <section className="mono-opening fx-explainer-opening" aria-labelledby="fx-cal-title">
        <p className="mono-kicker">Ferrisma · ADR-0045 Quality Calibration</p>
        <h1 id="fx-cal-title">
          One perceptual quality scale
          <span className="mono-second">
            Calibrating AVIF, WebP, and JPEG XL against SSIMULACRA 2 and display density
          </span>
        </h1>
        <p className="mono-standfirst">
          Raw encoder numbers cannot be compared across codecs: WebP 75, AVIF 60, and JPEG XL
          distance 1.0 live on unrelated scales. Ferrisma measures all three encoders on one
          perceptual metric so one <code>Quality</code> level yields consistent visual fidelity
          everywhere.
        </p>
        <nav className="fx-contents" aria-label="On this page">
          <a href="#compare">Visual explorer</a>
          <a href="#method">Methodology</a>
          <a href="#curves">Rate–distortion curves</a>
          <a href="#density">1× / 2× / 3× density</a>
          <a href="#table">Calibrated table</a>
        </nav>
      </section>

      <MonoEngraving seed={12} />

      <MonoSection
        id="compare"
        title="See what each quality level produces."
        standfirst="Real outputs from Ferrisma's built-in AVIF, WebP, and JPEG XL encoders across four image classes, with exact file sizes and measured SSIMULACRA 2 scores."
      >
        <MonoWide>
          <InteractiveExplorer />
        </MonoWide>
      </MonoSection>

      <MonoEngraving seed={13} />

      <MonoSection
        id="method"
        title="Why raw quality numbers mislead—and how we calibrated them."
        standfirst="Every codec ships its own scale, and the offsets between formats shift with image content and target fidelity."
      >
        <MonoPassage
          note={{
            side: "right",
            term: "SSIMULACRA 2",
            children:
              "A perceptual metric in XYB color space that scores visual similarity from negative values up to 100 (lossless). Around 60 is compact web quality, 75 is balanced, 85 is not noticeable in-place, and 90 is visually lossless in a flicker test.",
          }}
        >
          <p>
            Most image pipelines expose a single number per encoder—leaving developers to guess
            which AVIF quality matches WebP 80 or what JPEG XL Butteraugli distance corresponds to
            either. Worse, the offset between codecs is nonlinear: matching WebP on low-bitrate
            thumbnails requires a different AVIF offset than matching high-fidelity photography.
          </p>
          <p>
            Ferrisma replaces guesswork with a committed, reproducible calibration run (
            <a href={blob("scripts/calibrate-quality.py")}>
              <code>scripts/calibrate-quality.py</code>
            </a>
            ). We encode a nine-image corpus spanning five distinct visual classes—
            <strong>photos</strong>, <strong>organic skin tones</strong>,{" "}
            <strong>flat UI graphics</strong>, <strong>light/dark typography</strong>, and{" "}
            <strong>smooth gradients</strong>—through Ferrisma's release encoders and score every
            output with the independent <code>ssimulacra2 0.5.1</code> harness.
          </p>
        </MonoPassage>
        <MonoTerms
          columns={2}
          prose
          className="fx-terms"
          items={[
            {
              term: "Fixed, deterministic table",
              description:
                "Calibration runs offline once and commits the resulting lookup table. The same recipe always emits identical bytes on every platform—no per-image multi-encode search at runtime.",
            },
            {
              term: "Why High uses AVIF 4:4:4",
              description:
                "Chroma subsampling (4:2:0) shrinks photographs cheaply, but smears sharp colored text and thin UI strokes. Quality::High switches AVIF to 4:4:4 so graphics and typography stay crisp.",
            },
            {
              term: "Honest JPEG XL distance floor",
              description:
                "Ferrisma's current VarDCT JPEG XL encoder caps lossy distance below 3.0 (before dot detection). Even at 2.9, JPEG XL still scores ~70+ SSIMULACRA 2 on most images, so Quality::Low sits at that floor.",
            },
            {
              term: "Native controls stay reachable",
              description:
                "When a workload needs exact codec knobs (custom AVIF speed, 10-bit depth, WebP method, or a specific Butteraugli distance), EncoderOverrides supersede the table explicitly.",
            },
          ]}
        />
      </MonoSection>

      <MonoEngraving seed={14} />

      <MonoSection
        id="curves"
        title="Rate–distortion across all five image classes."
        standfirst="Measured median SSIMULACRA 2 versus file size across the nine-image 768×512 corpus."
      >
        <MonoWide>
          <RateDistortionChart />
        </MonoWide>
        <div className="fx-table-wrap">
          <table className="fx-speed">
            <caption>
              Median encoder setting needed to reach each SSIMULACRA 2 target across the corpus
              (min–max spread across images that crossed the threshold in the sweep).
            </caption>
            <thead>
              <tr>
                <th>Band (SSIMULACRA 2)</th>
                <th>AVIF 4:2:0</th>
                <th>AVIF 4:4:4</th>
                <th>WebP</th>
                <th>JPEG XL</th>
              </tr>
            </thead>
            <tbody>
              {(["low", "medium", "high"] as const).map((band) => {
                const cell = (enc: keyof typeof summary1x) => {
                  const row = summary1x[enc][band];
                  return row.median_knob === null
                    ? "above floor"
                    : `${row.median_knob} (${row.min_knob}–${row.max_knob})`;
                };
                return (
                  <tr key={band}>
                    <th>
                      {LEVEL_META[band].label}
                      <small>{LEVEL_META[band].target}</small>
                    </th>
                    <td>{cell("avif_420")}</td>
                    <td>{cell("avif_444")}</td>
                    <td>{cell("webp")}</td>
                    <td>{cell("jxl")}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </MonoSection>

      <MonoEngraving seed={15} />

      <MonoSection
        id="density"
        title="Quality as displayed: 1×, 2×, and 3× screens."
        standfirst="A 2× or 3× Retina asset carries 4× or 9× as many pixels—so each pixel can tolerate stronger compression while reaching the same displayed SSIMULACRA 2 score."
      >
        <MonoPassage
          note={{
            side: "right",
            term: "Compressive images",
            children:
              "When a recipe declares Layout::css(480).densities([1, 2, 3]), Ferrisma knows the 960 px and 1440 px outputs are meant for high-DPI displays rather than giant 1× monitors, and lowers their encoder quality accordingly.",
          }}
        >
          <p>
            To calibrate density scaling honestly, we encode the corpus at 1× (256×170), 2×
            (512×340), and 3× (768×510), decode each output, downscale the 2× and 3× images back to
            the 1× displayed size in linear light with Lanczos3, and measure SSIMULACRA 2 against
            the 1× reference.
          </p>
          <p>
            The empirical finding is clear: lowering encoder quality on 2× and 3× targets cuts
            Retina file sizes dramatically—often <strong>50% to 75% smaller</strong> than reusing
            the 1× quality knob—while preserving the exact same displayed quality. Unlike 2012 JPEG,
            modern AVIF and WebP already compress 1× efficiently enough that 2×/3× files usually
            land around 1.1×–1.5× the 1× file size rather than strictly below it, making
            density-aware compression essential to keep responsive <code>srcset</code> budgets sane.
          </p>
        </MonoPassage>
        <div className="fx-table-wrap">
          <table className="fx-speed">
            <caption>
              Measured density calibration at displayed SSIMULACRA 2 = 75 (Medium) and 85 (High):
              encoder knob, median bytes, ratio vs 1×, and byte savings compared to keeping the 1×
              quality setting on 2×/3×.
            </caption>
            <thead>
              <tr>
                <th>Encoder &amp; band</th>
                <th>1× (256×170)</th>
                <th>2× (512×340)</th>
                <th>3× (768×510)</th>
              </tr>
            </thead>
            <tbody>
              {(["avif_420", "webp"] as const).flatMap((enc) =>
                (["medium", "high"] as const).map((band) => {
                  const row = densitySummary[enc][band];
                  const fmtCell = (d: {
                    median_knob: number | null;
                    median_bytes: number | null;
                    vs_1x_ratio?: number;
                    savings_vs_naive_pct?: number;
                  }) => {
                    if (d.median_knob === null || d.median_bytes === null) return "—";
                    const extra =
                      d.vs_1x_ratio !== undefined && d.savings_vs_naive_pct !== undefined
                        ? ` (${d.vs_1x_ratio.toFixed(2)}× vs 1×, −${d.savings_vs_naive_pct}% vs naive)`
                        : "";
                    return `q=${Math.round(d.median_knob)} · ${fmtKb(d.median_bytes)}${extra}`;
                  };
                  return (
                    <tr key={`${enc}-${band}`}>
                      <th>
                        {enc === "avif_420" ? "AVIF 4:2:0" : "WebP"} · {LEVEL_META[band].label}
                        <small>{LEVEL_META[band].target}</small>
                      </th>
                      <td>{fmtCell(row["1x"])}</td>
                      <td>{fmtCell(row["2x"])}</td>
                      <td>{fmtCell(row["3x"])}</td>
                    </tr>
                  );
                }),
              )}
            </tbody>
          </table>
        </div>
      </MonoSection>

      <MonoEngraving seed={16} />

      <MonoSection
        id="table"
        title="The calibrated Recipe quality table."
        standfirst="These exact measured settings back ferrisma::recipe::Quality in Rust."
      >
        <div className="fx-table-wrap">
          <table className="fx-speed">
            <caption>
              Committed mapping compiled into <code>src/recipe/mod.rs</code> (measured{" "}
              {CALIBRATION_DATA.measuredDate}).
            </caption>
            <thead>
              <tr>
                <th>Quality</th>
                <th>AVIF (1× / 2× / 3×)</th>
                <th>WebP (1× / 2× / 3×)</th>
                <th>JPEG XL (1× / 2× / 3×)</th>
              </tr>
            </thead>
            <tbody>
              {(["low", "medium", "high"] as const).map((band) => (
                <tr key={band}>
                  <th>
                    <code>Quality::{LEVEL_META[band].label}</code>
                    <small>{LEVEL_META[band].target}</small>
                  </th>
                  <td>
                    q={t.avif[band]["1x"]} / {t.avif[band]["2x"]} / {t.avif[band]["3x"]} (
                    {t.avif[band].chroma}, speed {t.avif[band].speed})
                  </td>
                  <td>
                    q={t.webp[band]["1x"]} / {t.webp[band]["2x"]} / {t.webp[band]["3x"]} (method{" "}
                    {t.webp[band].method})
                  </td>
                  <td>
                    d={t.jxl[band]["1x"].toFixed(2)} / {t.jxl[band]["2x"].toFixed(2)} /{" "}
                    {t.jxl[band]["3x"].toFixed(2)}
                  </td>
                </tr>
              ))}
              <tr>
                <th>
                  <code>Quality::Lossless</code>
                  <small>SSIMULACRA 2 = 100</small>
                </th>
                <td>q=100 (4:4:4, speed 6)</td>
                <td>VP8L lossless (level {t.webp.lossless.level})</td>
                <td>Modular lossless (effort {t.jxl.lossless.effort})</td>
              </tr>
            </tbody>
          </table>
        </div>

        <MonoWide>
          <ArdoCodeBlock
            language="rust"
            title="recipe.rs — Using calibrated quality and densities in Rust"
          >
            {`use ferrisma::pipeline::{Engine, InputProfilePolicy, OutputFormat, Threads};
use ferrisma::recipe::{Crop, Focus, Layout, Quality, Recipe, Source};

let recipe = Recipe::new()
    .variant(Crop::aspect(16, 9).focus(Focus::Metadata))
        .layout(Layout::css(480).densities([1, 2, 3]))
        .formats([OutputFormat::Avif, OutputFormat::WebP])
        .quality(Quality::High)
    .with_profile_policy(InputProfilePolicy::AssumeSrgbIfMissing);

let engine = Engine::new(Threads::Automatic)?;
let outputs = engine.run(Source::path("hero.jpg"), &recipe)?;`}
          </ArdoCodeBlock>
        </MonoWide>

        <p className="fx-section-link">
          <a href={path("guide/formats")}>Image formats: lineage, mechanisms, and trade-offs</a>
          <a href={blob("docs/benchmarks/quality-calibration-2026-12-08.md")}>
            Full calibration report (Markdown &amp; JSON)
          </a>
          <a href={blob("docs/adr/0045-recipe-api.md")}>ADR-0045: Recipe API</a>
        </p>
      </MonoSection>

      <MonoClosing
        title="Inspect the formats, or re-run the sweep."
        standfirst="Every curve and specimen above is reproducible from the repository with one command."
        actions={
          <>
            <MonoAction href={path("guide/formats")} primary>
              Understand the image formats
            </MonoAction>
            <MonoAction href={path("guide/getting-started")}>Get started with Ferrisma</MonoAction>
          </>
        }
        links={
          <>
            <a href={blob("scripts/calibrate-quality.py")}>Calibration script</a>
            <a href={path("how-it-is-built")}>How Ferrisma is built</a>
            <a href={REPOSITORY}>GitHub repository</a>
          </>
        }
      />
    </div>
  );
}
