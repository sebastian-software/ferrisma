/*
 * Interactive SSIMULACRA 2 quality calibration explorer & methodology page
 * (ADR-0045 Decisions 5 & 6). All numbers and sample images come from
 * `../calibration-data.generated`, produced by `scripts/calibrate-quality.py`
 * and `homepage/scripts/build-specimens.py`.
 */
import { type MouseEvent, useState } from "ardo/react";
import type { ArdoMetaFunction } from "ardo/runtime";
import { ArdoCodeBlock, ArdoCompareSlider } from "ardo/ui";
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
import { JPEG_CALIBRATION, REPOSITORY, blob, path } from "../ferrisma";

export const handle = { layout: "bare" };
export const meta: ArdoMetaFunction = () => [
  { title: "Quality calibration — Ferrisma" },
  {
    name: "description",
    content:
      "Compare Ferrisma's calibrated AVIF, WebP, JPEG XL, and JPEG quality modes across five 1200×800 specimens with a zoomable split slider and SSIMULACRA 2 measurements.",
  },
];

type LevelKey = "low" | "medium" | "high" | "lossless";
type FormatKey = "jpeg" | "webp" | "avif" | "jxl";
type PickFormat = "original" | FormatKey;
type CompareMode = "slider" | "tiers" | "formats";
type ZoomLevel = 1 | 2 | 4;

type SideSpec = {
  format: PickFormat;
  level: LevelKey;
};

type Preset = {
  id: string;
  label: string;
  left: SideSpec;
  right: SideSpec;
  zoom: ZoomLevel;
  note: string;
};

const LEVEL_ORDER: LevelKey[] = ["low", "medium", "high", "lossless"];
const FORMAT_ORDER: FormatKey[] = ["jpeg", "webp", "avif", "jxl"];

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
    desc: "Mathematically exact reconstruction (JPEG has no standard web lossless mode; shown at q=98 4:4:4).",
  },
};

const FORMAT_LABELS: Record<PickFormat, string> = {
  original: "Original",
  jpeg: "JPEG",
  webp: "WebP",
  avif: "AVIF",
  jxl: "JPEG XL",
};

const FORMAT_BADGES: Record<FormatKey, string> = {
  jpeg: "Baseline · libjpeg-turbo",
  webp: "Ferrisma · libwebp",
  avif: "Ferrisma · libavif / AOM",
  jxl: "Ferrisma · libjxl",
};

const COMPARE_PRESETS: Preset[] = [
  {
    id: "avif-low-high",
    label: "AVIF Low vs High",
    left: { format: "avif", level: "low" },
    right: { format: "avif", level: "high" },
    zoom: 2,
    note: "Compare Ferrisma's Quality::Low (4:2:0) directly against Quality::High (4:4:4) on the same detail crop.",
  },
  {
    id: "jpeg-vs-avif",
    label: "JPEG vs AVIF (Medium)",
    left: { format: "jpeg", level: "medium" },
    right: { format: "avif", level: "medium" },
    zoom: 2,
    note: "Classical 1992 JPEG baseline versus Ferrisma AVIF at matched Medium perceptual quality (~75 SSIMULACRA 2).",
  },
  {
    id: "webp-vs-avif-high",
    label: "WebP 4:2:0 vs AVIF 4:4:4",
    left: { format: "webp", level: "high" },
    right: { format: "avif", level: "high" },
    zoom: 4,
    note: "Exposes WebP's fixed 4:2:0 chroma subsampling against AVIF's 4:4:4 High tier — especially vivid on UI & red feathers.",
  },
  {
    id: "orig-vs-jpeg-low",
    label: "Original vs JPEG Low",
    left: { format: "original", level: "lossless" },
    right: { format: "jpeg", level: "low" },
    zoom: 2,
    note: "Lossless reference versus classical JPEG Low (q=45): 8×8 DCT blocking, edge ringing, and sky banding.",
  },
  {
    id: "avif-vs-jxl",
    label: "AVIF vs JPEG XL (Medium)",
    left: { format: "avif", level: "medium" },
    right: { format: "jxl", level: "medium" },
    zoom: 2,
    note: "Modern codecs head to head: AV1 intra-frame coding versus JPEG XL's XYB VarDCT.",
  },
];

function fmtKb(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  }
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function pctDiff(target: number, base: number): string {
  if (base <= 0) return "—";
  const pct = Math.round(((target - base) / base) * 100);
  if (pct === 0) return "0%";
  return pct < 0 ? `−${Math.abs(pct)}%` : `+${pct}%`;
}

function pctSaved(bytes: number, original: number): string {
  return pctDiff(bytes, original);
}

type SceneItem = (typeof CALIBRATION_DATA.scenes)[number];

function resolveSide(scene: SceneItem, side: SideSpec) {
  if (side.format === "original") {
    return {
      label: "Original (lossless)",
      shortLabel: "Original",
      src: scene.originalSrc,
      bytes: scene.originalBytes,
      ssimulacra2: 100.0,
      setting: `Lossless sRGB reference (${scene.width}×${scene.height})`,
      isBaseline: false,
    };
  }
  const entry = scene.levels[side.level][side.format];
  return {
    label: `${FORMAT_LABELS[side.format]} · ${LEVEL_META[side.level].label}`,
    shortLabel: `${FORMAT_LABELS[side.format]} ${LEVEL_META[side.level].label}`,
    src: entry.src,
    bytes: entry.bytes,
    ssimulacra2: entry.ssimulacra2,
    setting: entry.setting,
    isBaseline: side.format === "jpeg",
  };
}

function RateDistortionChart() {
  const w = 740;
  const h = 360;
  const padL = 56;
  const padR = 24;
  const padT = 22;
  const padB = 46;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;

  const minScore = 40;
  const maxScore = 96;
  const maxKb = 280;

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
    { key: "avif_420", label: "AVIF 4:2:0 (Ferrisma, speed 6)", color: "#1d5fa7" },
    { key: "avif_444", label: "AVIF 4:4:4 (Ferrisma, speed 6)", color: "#2d8a6c", dash: "6 3" },
    { key: "jxl", label: "JPEG XL (Ferrisma, VarDCT)", color: "#9c4221" },
    { key: "webp", label: "WebP (Ferrisma, method 4)", color: "#6b7280", dash: "3 3" },
    { key: "jpeg", label: "JPEG (libjpeg-turbo 4:2:0 baseline)", color: "#b45309", dash: "8 4 2 4" },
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
        aria-label="Median SSIMULACRA 2 score versus encoded file size in kilobytes for AVIF 4:2:0, AVIF 4:4:4, JPEG XL, WebP, and classical JPEG across the five 1200×800 specimens."
      >
        {/* Horizontal grid + target bands */}
        {[45, 50, 60, 70, 75, 80, 85, 90, 95].map((score) => {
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
        {[0, 40, 80, 120, 160, 200, 240, 280].map((kb) => {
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
          Median file size across 5 crisp 1200×800 specimens (kilobytes)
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
            .map(
              (p, i) =>
                `${i === 0 ? "M" : "L"}${xOf(p.medianBytes).toFixed(1)},${yOf(p.medianScore).toFixed(1)}`,
            )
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
        Median rate–distortion curves across all {CALIBRATION_DATA.specimenCount} crisp{" "}
        {CALIBRATION_DATA.specimenDimensions.width}×{CALIBRATION_DATA.specimenDimensions.height}{" "}
        specimens above, encoded with Ferrisma's release AVIF/WebP/JPEG XL encoders plus{" "}
        <code>libjpeg-turbo</code> (progressive 4:2:0 JPEG) and scored with{" "}
        <code>ssimulacra2 0.5.1</code>. Higher and further left is better.
      </MonoCaption>
    </figure>
  );
}

function ZoomableImage({
  src,
  alt,
  width,
  height,
  zoom,
  focusX,
  focusY,
}: {
  src: string;
  alt: string;
  width: number;
  height: number;
  zoom: ZoomLevel;
  focusX: number;
  focusY: number;
}) {
  return (
    <div className="fx-cal-frame">
      <img
        src={src}
        width={width}
        height={height}
        alt={alt}
        className={zoom >= 4 ? "fx-cal-img is-pixelated" : "fx-cal-img"}
        style={
          zoom > 1
            ? {
                transform: `scale(${zoom})`,
                transformOrigin: `${focusX}% ${focusY}%`,
              }
            : undefined
        }
      />
    </div>
  );
}

function InteractiveExplorer() {
  const [sceneIdx, setSceneIdx] = useState(0);
  const [mode, setMode] = useState<CompareMode>("slider");
  const [leftSide, setLeftSide] = useState<SideSpec>({ format: "jpeg", level: "medium" });
  const [rightSide, setRightSide] = useState<SideSpec>({ format: "avif", level: "medium" });
  const [activePreset, setActivePreset] = useState<string>("jpeg-vs-avif");
  const [tierFormat, setTierFormat] = useState<FormatKey>("avif");
  const [gridLevel, setGridLevel] = useState<LevelKey>("medium");
  const [zoom, setZoom] = useState<ZoomLevel>(2);
  const [focusPos, setFocusPos] = useState<{ x: number; y: number }>({
    x: CALIBRATION_DATA.scenes[0].focus.x,
    y: CALIBRATION_DATA.scenes[0].focus.y,
  });

  const scene = CALIBRATION_DATA.scenes[sceneIdx];
  const assetPath = (src: string) => path(src.replace(/^\//, ""));

  const selectScene = (idx: number) => {
    setSceneIdx(idx);
    const next = CALIBRATION_DATA.scenes[idx];
    setFocusPos({ x: next.focus.x, y: next.focus.y });
  };

  const applyPreset = (preset: Preset) => {
    setMode("slider");
    setLeftSide(preset.left);
    setRightSide(preset.right);
    setZoom(preset.zoom);
    setActivePreset(preset.id);
    setFocusPos({ x: scene.focus.x, y: scene.focus.y });
  };

  const updateLeft = (patch: Partial<SideSpec>) => {
    setLeftSide((prev) => ({ ...prev, ...patch }));
    setActivePreset("");
  };

  const updateRight = (patch: Partial<SideSpec>) => {
    setRightSide((prev) => ({ ...prev, ...patch }));
    setActivePreset("");
  };

  const onMinimapClick = (event: MouseEvent<HTMLButtonElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    const x = Math.round(Math.max(5, Math.min(95, ((event.clientX - rect.left) / rect.width) * 100)));
    const y = Math.round(Math.max(5, Math.min(95, ((event.clientY - rect.top) / rect.height) * 100)));
    setFocusPos({ x, y });
  };

  const leftData = resolveSide(scene, leftSide);
  const rightData = resolveSide(scene, rightSide);
  const sizeDeltaPct = pctDiff(rightData.bytes, leftData.bytes);
  const scoreDelta = rightData.ssimulacra2 - leftData.ssimulacra2;
  const scoreDeltaText =
    Math.abs(scoreDelta) < 0.05
      ? "0.0 S2"
      : `${scoreDelta > 0 ? "+" : "−"}${Math.abs(scoreDelta).toFixed(1)} S2`;

  return (
    <div className="fx-cal-explorer">
      {/* 1. Five distinct specimen cards */}
      <div className="fx-cal-scenes" role="group" aria-label="Choose specimen image">
        {CALIBRATION_DATA.scenes.map((s, idx) => (
          <button
            key={s.id}
            type="button"
            className={idx === sceneIdx ? "fx-cal-scene-btn is-active" : "fx-cal-scene-btn"}
            onClick={() => selectScene(idx)}
          >
            <img
              src={assetPath(s.levels.low.jpeg.src)}
              width={120}
              height={80}
              alt=""
              className="fx-cal-scene-thumb"
            />
            <span className="fx-cal-scene-text">
              <strong>{s.title}</strong>
              <small>{s.style}</small>
            </span>
          </button>
        ))}
      </div>

      {/* 2. Mode tabs + zoom & focal controls */}
      <div className="fx-cal-controls">
        <div className="fx-cal-control-row">
          <div className="fx-cal-control-group">
            <span className="fx-cal-label">Compare</span>
            <div className="fx-cal-pills" role="tablist" aria-label="Comparison mode">
              <button
                type="button"
                role="tab"
                aria-selected={mode === "slider"}
                className={mode === "slider" ? "fx-cal-pill is-active" : "fx-cal-pill"}
                onClick={() => setMode("slider")}
              >
                Split slider (A / B)
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={mode === "tiers"}
                className={mode === "tiers" ? "fx-cal-pill is-active" : "fx-cal-pill"}
                onClick={() => setMode("tiers")}
              >
                Quality tiers (Low → Lossless)
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={mode === "formats"}
                className={mode === "formats" ? "fx-cal-pill is-active" : "fx-cal-pill"}
                onClick={() => setMode("formats")}
              >
                All formats side by side
              </button>
            </div>
          </div>

          <div className="fx-cal-control-group">
            <span className="fx-cal-label">Magnifier</span>
            <div className="fx-cal-pills" role="group" aria-label="Zoom magnification">
              {([1, 2, 4] as ZoomLevel[]).map((z) => (
                <button
                  key={z}
                  type="button"
                  className={zoom === z ? "fx-cal-pill is-active" : "fx-cal-pill"}
                  onClick={() => setZoom(z)}
                >
                  {z === 1 ? "Fit 1×" : z === 2 ? "Detail 2×" : "Macro 4×"}
                </button>
              ))}
              {zoom > 1 && (
                <button
                  type="button"
                  className="fx-cal-pill"
                  onClick={() => setFocusPos({ x: scene.focus.x, y: scene.focus.y })}
                  title={`Reset focal point to ${scene.focus.label}`}
                >
                  Focus: {scene.focus.label}
                </button>
              )}
            </div>
          </div>
        </div>

        {/* Mode-specific secondary controls */}
        {mode === "slider" && (
          <>
            <div className="fx-cal-control-group">
              <span className="fx-cal-label">Presets</span>
              <div className="fx-cal-pills" role="group" aria-label="Quick comparison presets">
                {COMPARE_PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className={activePreset === p.id ? "fx-cal-pill is-active" : "fx-cal-pill"}
                    onClick={() => applyPreset(p)}
                  >
                    {p.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="fx-cal-ab-pickers">
              <div className="fx-cal-side-picker">
                <span className="fx-cal-side-tag">← Left (A)</span>
                <div className="fx-cal-pills" role="group" aria-label="Left format">
                  {(["original", ...FORMAT_ORDER] as PickFormat[]).map((fmt) => (
                    <button
                      key={fmt}
                      type="button"
                      className={leftSide.format === fmt ? "fx-cal-pill is-active" : "fx-cal-pill"}
                      onClick={() => updateLeft({ format: fmt })}
                    >
                      {FORMAT_LABELS[fmt]}
                    </button>
                  ))}
                </div>
                {leftSide.format !== "original" && (
                  <div className="fx-cal-pills" role="group" aria-label="Left quality tier">
                    {LEVEL_ORDER.map((lv) => (
                      <button
                        key={lv}
                        type="button"
                        className={
                          leftSide.level === lv ? "fx-cal-pill is-subtle is-active" : "fx-cal-pill is-subtle"
                        }
                        onClick={() => updateLeft({ level: lv })}
                      >
                        {LEVEL_META[lv].label}
                      </button>
                    ))}
                  </div>
                )}
              </div>

              <div className="fx-cal-side-picker">
                <span className="fx-cal-side-tag">Right (B) →</span>
                <div className="fx-cal-pills" role="group" aria-label="Right format">
                  {(["original", ...FORMAT_ORDER] as PickFormat[]).map((fmt) => (
                    <button
                      key={fmt}
                      type="button"
                      className={rightSide.format === fmt ? "fx-cal-pill is-active" : "fx-cal-pill"}
                      onClick={() => updateRight({ format: fmt })}
                    >
                      {FORMAT_LABELS[fmt]}
                    </button>
                  ))}
                </div>
                {rightSide.format !== "original" && (
                  <div className="fx-cal-pills" role="group" aria-label="Right quality tier">
                    {LEVEL_ORDER.map((lv) => (
                      <button
                        key={lv}
                        type="button"
                        className={
                          rightSide.level === lv ? "fx-cal-pill is-subtle is-active" : "fx-cal-pill is-subtle"
                        }
                        onClick={() => updateRight({ level: lv })}
                      >
                        {LEVEL_META[lv].label}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </>
        )}

        {mode === "tiers" && (
          <div className="fx-cal-control-group">
            <span className="fx-cal-label">Format</span>
            <div className="fx-cal-pills" role="group" aria-label="Format to compare across tiers">
              {FORMAT_ORDER.map((fmt) => (
                <button
                  key={fmt}
                  type="button"
                  className={tierFormat === fmt ? "fx-cal-pill is-active" : "fx-cal-pill"}
                  onClick={() => setTierFormat(fmt)}
                >
                  {FORMAT_LABELS[fmt]}
                  {fmt === "jpeg" ? " (baseline)" : ""}
                </button>
              ))}
            </div>
          </div>
        )}

        {mode === "formats" && (
          <div className="fx-cal-control-group">
            <span className="fx-cal-label">Quality tier</span>
            <div className="fx-cal-pills" role="group" aria-label="Quality level across all formats">
              {LEVEL_ORDER.map((lv) => (
                <button
                  key={lv}
                  type="button"
                  className={gridLevel === lv ? "fx-cal-pill is-active" : "fx-cal-pill"}
                  onClick={() => setGridLevel(lv)}
                >
                  {LEVEL_META[lv].label}
                </button>
              ))}
            </div>
          </div>
        )}

        {/* Clickable pan minimap whenever zoomed in */}
        {zoom > 1 && (
          <div className="fx-cal-pan-bar">
            <button
              type="button"
              className="fx-cal-minimap"
              onClick={onMinimapClick}
              aria-label={`Pan ${zoom}× detail viewport on ${scene.title}`}
              title="Click anywhere on the thumbnail to move the zoomed region"
            >
              <img
                src={assetPath(scene.levels.low.jpeg.src)}
                width={108}
                height={72}
                alt=""
              />
              <span
                className="fx-cal-minimap-box"
                style={{
                  width: `${100 / zoom}%`,
                  height: `${100 / zoom}%`,
                  left: `${focusPos.x * (1 - 1 / zoom)}%`,
                  top: `${focusPos.y * (1 - 1 / zoom)}%`,
                }}
              />
            </button>
            <p className="fx-cal-pan-hint">
              <strong>{zoom}× inspection crop</strong> centered at ({focusPos.x}%, {focusPos.y}%).
              Click anywhere on the preview thumbnail to inspect another region — or switch to{" "}
              <em>Macro 4×</em> to inspect pixel-level chroma bleed, blocking, and ringing.
            </p>
          </div>
        )}
      </div>

      <p className="fx-cal-tier-note">
        <strong>{scene.title}:</strong> {scene.note}
      </p>

      {/* 3. Active comparison surface */}
      {mode === "slider" && (
        <div className="fx-cal-slider-wrap">
          <ArdoCompareSlider
            className="fx-cal-slider"
            label={`${scene.title}: ${leftData.label} versus ${rightData.label}`}
            firstLabel={`${leftData.shortLabel} · ${fmtKb(leftData.bytes)} · S2 ${leftData.ssimulacra2.toFixed(1)}`}
            secondLabel={`${rightData.shortLabel} · ${fmtKb(rightData.bytes)} · S2 ${rightData.ssimulacra2.toFixed(1)}`}
            first={
              <ZoomableImage
                src={assetPath(leftData.src)}
                alt={`${scene.title} — ${leftData.label}`}
                width={scene.width}
                height={scene.height}
                zoom={zoom}
                focusX={focusPos.x}
                focusY={focusPos.y}
              />
            }
            second={
              <ZoomableImage
                src={assetPath(rightData.src)}
                alt={`${scene.title} — ${rightData.label}`}
                width={scene.width}
                height={scene.height}
                zoom={zoom}
                focusX={focusPos.x}
                focusY={focusPos.y}
              />
            }
          />

          <div className="fx-cal-delta-bar">
            <div className="fx-cal-delta-side">
              <strong>← {leftData.label}</strong>
              <span>
                {fmtKb(leftData.bytes)} ({pctSaved(leftData.bytes, scene.originalBytes)} vs PNG) ·
                SSIMULACRA 2: <strong>{leftData.ssimulacra2.toFixed(1)}</strong>
              </span>
              <small>{leftData.setting}</small>
            </div>
            <div className="fx-cal-delta-center">
              <span className="fx-cal-delta-pill">Right vs Left: {sizeDeltaPct} size</span>
              <span className="fx-cal-delta-score">{scoreDeltaText}</span>
            </div>
            <div className="fx-cal-delta-side is-right">
              <strong>{rightData.label} →</strong>
              <span>
                {fmtKb(rightData.bytes)} ({pctSaved(rightData.bytes, scene.originalBytes)} vs PNG) ·
                SSIMULACRA 2: <strong>{rightData.ssimulacra2.toFixed(1)}</strong>
              </span>
              <small>{rightData.setting}</small>
            </div>
          </div>
        </div>
      )}

      {mode === "tiers" && (
        <>
          <p className="fx-cal-mode-banner">
            Comparing all four quality modes for{" "}
            <strong>
              {FORMAT_LABELS[tierFormat]} ({FORMAT_BADGES[tierFormat]})
            </strong>{" "}
            at {zoom === 1 ? "full frame" : `${zoom}× zoom`}:
          </p>
          <div className="fx-cal-grid">
            {LEVEL_ORDER.map((lv) => {
              const item = scene.levels[lv][tierFormat];
              return (
                <figure key={lv} className="fx-cal-card">
                  <ZoomableImage
                    src={assetPath(item.src)}
                    alt={`${scene.title} encoded as ${FORMAT_LABELS[tierFormat]} at ${LEVEL_META[lv].label}`}
                    width={scene.width}
                    height={scene.height}
                    zoom={zoom}
                    focusX={focusPos.x}
                    focusY={focusPos.y}
                  />
                  <figcaption className="fx-cal-meta">
                    <strong>
                      {FORMAT_LABELS[tierFormat]} · {LEVEL_META[lv].label}
                    </strong>
                    <span>
                      {fmtKb(item.bytes)} ({pctSaved(item.bytes, scene.originalBytes)} vs PNG)
                    </span>
                    <span>SSIMULACRA 2: {item.ssimulacra2.toFixed(1)}</span>
                    <small>{item.setting}</small>
                  </figcaption>
                </figure>
              );
            })}
          </div>
        </>
      )}

      {mode === "formats" && (
        <>
          <p className="fx-cal-mode-banner">
            <strong>
              {LEVEL_META[gridLevel].label} ({LEVEL_META[gridLevel].target}):
            </strong>{" "}
            {LEVEL_META[gridLevel].desc}
          </p>
          <div className="fx-cal-grid is-formats">
            <figure className="fx-cal-card">
              <ZoomableImage
                src={assetPath(scene.originalSrc)}
                alt={`${scene.title} lossless original`}
                width={scene.width}
                height={scene.height}
                zoom={zoom}
                focusX={focusPos.x}
                focusY={focusPos.y}
              />
              <figcaption className="fx-cal-meta">
                <strong>Original (lossless)</strong>
                <span>{fmtKb(scene.originalBytes)} PNG</span>
                <span>Reference · 100.0</span>
                <small>
                  {scene.width}×{scene.height} sRGB lossless reference
                </small>
              </figcaption>
            </figure>

            {FORMAT_ORDER.map((fmt) => {
              const item = scene.levels[gridLevel][fmt];
              const jpegBytes = scene.levels[gridLevel].jpeg.bytes;
              return (
                <figure
                  key={fmt}
                  className={fmt === "jpeg" ? "fx-cal-card is-baseline" : "fx-cal-card"}
                >
                  <ZoomableImage
                    src={assetPath(item.src)}
                    alt={`${scene.title} encoded as ${FORMAT_LABELS[fmt]} at ${LEVEL_META[gridLevel].label}`}
                    width={scene.width}
                    height={scene.height}
                    zoom={zoom}
                    focusX={focusPos.x}
                    focusY={focusPos.y}
                  />
                  <figcaption className="fx-cal-meta">
                    <strong>
                      {FORMAT_LABELS[fmt]}
                      {fmt === "jpeg" ? " (baseline)" : ""}
                    </strong>
                    <span>
                      {fmtKb(item.bytes)}
                      {fmt === "jpeg"
                        ? ` (${pctSaved(item.bytes, scene.originalBytes)} vs PNG)`
                        : ` (${pctDiff(item.bytes, jpegBytes)} vs JPEG)`}
                    </span>
                    <span>SSIMULACRA 2: {item.ssimulacra2.toFixed(1)}</span>
                    <small>{item.setting}</small>
                  </figcaption>
                </figure>
              );
            })}
          </div>
        </>
      )}

      <MonoCaption>
        AVIF and WebP outputs are served directly as encoded by Ferrisma ({scene.width}×
        {scene.height}). Classical JPEG is encoded with <code>libjpeg-turbo</code> as a baseline
        (Ferrisma reads JPEG and writes AVIF, WebP, and JPEG XL). JPEG XL previews are decoded from
        Ferrisma's <code>.jxl</code> output to bit-identical lossless WebP so every browser renders
        exact JPEG XL pixels while displaying the measured <code>.jxl</code> byte size.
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
            Calibrating AVIF, WebP, JPEG XL, and JPEG against SSIMULACRA 2 and display density
          </span>
        </h1>
        <p className="mono-standfirst">
          Raw encoder numbers cannot be compared across codecs: WebP 75, AVIF 60, JPEG 71, and JPEG
          XL distance 1.0 live on unrelated scales. Ferrisma measures all four lossy encoders on
          one perceptual metric so one <code>Quality</code> level yields consistent visual fidelity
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
        title="Compare modes, formats, and classical JPEG side by side."
        standfirst="Five crisp 1200×800 specimens across distinct visual styles: drag the split slider, zoom to 2× or 4× on any detail, compare all four Ferrisma quality modes, or measure AVIF, WebP, and JPEG XL against classical JPEG."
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
        title="Rate–distortion against classical JPEG."
        standfirst="Measured median SSIMULACRA 2 versus file size across all five 1200×800 specimens — from 1992 JPEG to WebP, AVIF, and JPEG XL."
      >
        <MonoWide>
          <RateDistortionChart />
        </MonoWide>
        <div className="fx-table-wrap">
          <table className="fx-speed">
            <caption>
              Median encoder setting needed to reach each SSIMULACRA 2 target across the 9-image
              corpus (min–max spread across images that crossed the threshold in the sweep). JPEG
              columns measure Ferrisma's own <code>ferrisma-jpeg-enc</code> Baseline encoder (
              {JPEG_CALIBRATION.measuredDate}); the five visual explorer specimens above retain{" "}
              <code>libjpeg-turbo</code> progressive 4:2:0 as their classical baseline.
            </caption>
            <thead>
              <tr>
                <th>Band (SSIMULACRA 2)</th>
                <th>AVIF 4:2:0</th>
                <th>AVIF 4:4:4</th>
                <th>WebP</th>
                <th>JPEG XL</th>
                <th>JPEG 4:2:0</th>
                <th>JPEG 4:4:4</th>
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
                const jpegCell = (enc: keyof typeof JPEG_CALIBRATION.summary1x) => {
                  const row = JPEG_CALIBRATION.summary1x[enc][band];
                  return `${row.median_knob} (${row.min_knob}–${row.max_knob})`;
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
                    <td>{jpegCell("jpeg_420")}</td>
                    <td>{jpegCell("jpeg_444")}</td>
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
              {(
                [
                  {
                    key: "jpeg-420-medium",
                    label: "JPEG 4:2:0 · Medium",
                    target: LEVEL_META.medium.target,
                    row: JPEG_CALIBRATION.density.jpeg_420.medium,
                  },
                  {
                    key: "jpeg-444-high",
                    label: "JPEG 4:4:4 · High",
                    target: LEVEL_META.high.target,
                    row: JPEG_CALIBRATION.density.jpeg_444.high,
                  },
                ] as const
              ).map(({ key, label, target, row }) => {
                const fmtJpegCell = (d: {
                  median_knob: number;
                  median_bytes: number;
                  vs_1x_ratio?: number;
                  savings_vs_naive_pct?: number;
                }) => {
                  const extra =
                    d.vs_1x_ratio !== undefined && d.savings_vs_naive_pct !== undefined
                      ? ` (${d.vs_1x_ratio.toFixed(2)}× vs 1×, −${d.savings_vs_naive_pct.toFixed(1)}% vs naive)`
                      : "";
                  return `q=${Math.round(d.median_knob)} · ${fmtKb(d.median_bytes)}${extra}`;
                };
                return (
                  <tr key={key}>
                    <th>
                      {label}
                      <small>{target}</small>
                    </th>
                    <td>{fmtJpegCell(row["1x"])}</td>
                    <td>{fmtJpegCell(row["2x"])}</td>
                    <td>{fmtJpegCell(row["3x"])}</td>
                  </tr>
                );
              })}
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
              Committed mapping compiled into <code>src/recipe/mod.rs</code> (AVIF, WebP, and JPEG
              XL measured {CALIBRATION_DATA.measuredDate}; JPEG measured{" "}
              {JPEG_CALIBRATION.measuredDate}).
            </caption>
            <thead>
              <tr>
                <th>Quality</th>
                <th>AVIF (1× / 2× / 3×)</th>
                <th>WebP (1× / 2× / 3×)</th>
                <th>JPEG XL (1× / 2× / 3×)</th>
                <th>JPEG (1× / 2× / 3×)</th>
              </tr>
            </thead>
            <tbody>
              {(["low", "medium", "high"] as const).map((band) => {
                const j = JPEG_CALIBRATION.recommendedTable[band];
                return (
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
                    <td>
                      q={j["1x"]} / {j["2x"]} / {j["3x"]} ({j.chroma}, Baseline)
                    </td>
                  </tr>
                );
              })}
              <tr>
                <th>
                  <code>Quality::Lossless</code>
                  <small>SSIMULACRA 2 = 100</small>
                </th>
                <td>q=100 (4:4:4, speed 6)</td>
                <td>VP8L lossless (level {t.webp.lossless.level})</td>
                <td>Modular lossless (effort {t.jxl.lossless.effort})</td>
                <td data-gap="">Refused (no standard web lossless JPEG)</td>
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
            AVIF/WebP/JXL calibration report (2026-12-08)
          </a>
          <a href={JPEG_CALIBRATION.recordHref}>
            JPEG calibration report (2026-12-22)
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
