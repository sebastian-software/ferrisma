#!/usr/bin/env node
/**
 * Renders the pixel-sharp 1200x800 UI & Typography specimen PNG via @resvg/resvg-js.
 *
 * Designed to stress-test 4:2:0 chroma subsampling (saturated colored text on dark
 * and light backgrounds), 1px UI hairlines, anti-aliased curves, and crisp typography.
 */
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";

const require = createRequire(import.meta.url);
const { Resvg } = require(
  resolve(
    import.meta.dirname,
    "../node_modules/.pnpm/@resvg+resvg-js@2.6.2/node_modules/@resvg/resvg-js/index.js",
  ),
);

export function buildUiSpecimenSvg() {
  const bars = [
    { x: 64, h: 176, label: "JPEG", val: "82 KB", color: "#94a3b8" },
    { x: 146, h: 132, label: "WebP", val: "54 KB", color: "#3b82f6" },
    { x: 228, h: 98, label: "JXL", val: "41 KB", color: "#dc2626" },
    { x: 310, h: 82, label: "AVIF", val: "34 KB", color: "#059669" },
    { x: 392, h: 148, label: "4:4:4", val: "61 KB", color: "#d97706" },
    { x: 474, h: 112, label: "Retina", val: "46 KB", color: "#7c3aed" },
  ];

  const barMarkup = bars
    .map(
      (b) => `
      <rect x="${b.x}" y="${418 - b.h}" width="52" height="${b.h}" rx="3" fill="${b.color}"/>
      <text x="${b.x + 26}" y="${396 - b.h}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600" fill="#1e293b">${b.val}</text>
      <text x="${b.x + 26}" y="438" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="500" fill="#475569">${b.label}</text>`,
    )
    .join("");

  return `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800" viewBox="0 0 1200 800">
  <!-- Background paper -->
  <rect width="1200" height="800" fill="#f4f3ef"/>

  <!-- Top dark application header -->
  <rect x="0" y="0" width="1200" height="68" fill="#111827"/>
  <rect x="32" y="20" width="28" height="28" rx="4" fill="#c2410c"/>
  <path d="M40 28 H52 M40 34 H50 M40 40 H46" stroke="#ffffff" stroke-width="2.5" stroke-linecap="square"/>
  <text x="74" y="40" font-family="Georgia, serif" font-size="21" font-weight="700" fill="#f8fafc">Ferrisma Pipeline</text>
  <text x="304" y="39" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" fill="#94a3b8">Overview</text>
  <text x="386" y="39" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="600" fill="#f8fafc">Calibration</text>
  <line x1="386" y1="65" x2="458" y2="65" stroke="#ef4444" stroke-width="3"/>
  <text x="484" y="39" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" fill="#94a3b8">Codecs</text>
  <text x="556" y="39" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" fill="#94a3b8">Reports</text>

  <!-- Saturated status pills in header (4:2:0 chroma-bleed indicators) -->
  <rect x="742" y="19" width="102" height="30" rx="4" fill="#dc2626"/>
  <text x="793" y="39" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12.5" font-weight="700" fill="#ffffff">4:2:0 BLEED</text>
  <rect x="858" y="19" width="98" height="30" rx="4" fill="#059669"/>
  <text x="907" y="39" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12.5" font-weight="700" fill="#ffffff">4:4:4 CRISP</text>
  <rect x="970" y="19" width="94" height="30" rx="4" fill="#2563eb"/>
  <text x="1017" y="39" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12.5" font-weight="700" fill="#ffffff">XYB FULL</text>
  <rect x="1078" y="19" width="90" height="30" rx="4" fill="#d97706"/>
  <text x="1123" y="39" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12.5" font-weight="700" fill="#111827">SSIM2 85</text>

  <!-- Left column: Light analytics card -->
  <rect x="32" y="96" width="540" height="404" rx="6" fill="#ffffff" stroke="#d6d3cd" stroke-width="1.5"/>
  <text x="58" y="132" font-family="Georgia, serif" font-size="22" font-weight="700" fill="#18181b">Perceptual Rate–Distortion</text>
  <text x="58" y="155" font-family="Helvetica Neue, Arial, sans-serif" font-size="13.5" fill="#52525b">Median payload size at SSIMULACRA 2 = 75 (1200×800 sRGB, linear resize)</text>
  <line x1="56" y1="176" x2="548" y2="176" stroke="#e4e4e7" stroke-width="1"/>

  <!-- 1px horizontal grid lines -->
  <line x1="56" y1="226" x2="548" y2="226" stroke="#e5e7eb" stroke-width="1"/>
  <line x1="56" y1="274" x2="548" y2="274" stroke="#e5e7eb" stroke-width="1"/>
  <line x1="56" y1="322" x2="548" y2="322" stroke="#e5e7eb" stroke-width="1"/>
  <line x1="56" y1="370" x2="548" y2="370" stroke="#e5e7eb" stroke-width="1"/>
  <line x1="56" y1="418" x2="548" y2="418" stroke="#94a3b8" stroke-width="1.5"/>

  ${barMarkup}

  <!-- Crisp trend overlay curve -->
  <polyline points="90,236 172,278 254,312 336,328 418,266 500,300" fill="none" stroke="#111827" stroke-width="2" stroke-dasharray="5 3"/>
  <circle cx="90" cy="236" r="4.5" fill="#ffffff" stroke="#111827" stroke-width="2"/>
  <circle cx="172" cy="278" r="4.5" fill="#ffffff" stroke="#111827" stroke-width="2"/>
  <circle cx="254" cy="312" r="4.5" fill="#ffffff" stroke="#111827" stroke-width="2"/>
  <circle cx="336" cy="328" r="4.5" fill="#ffffff" stroke="#dc2626" stroke-width="2.5"/>
  <circle cx="418" cy="266" r="4.5" fill="#ffffff" stroke="#111827" stroke-width="2"/>
  <circle cx="500" cy="300" r="4.5" fill="#ffffff" stroke="#111827" stroke-width="2"/>

  <text x="58" y="476" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" fill="#64748b">Sharp 1px gridlines, saturated bars, and crisp tabular labels expose ringing and blocking.</text>

  <!-- Left bottom: Micro-typography & contrast ladder -->
  <rect x="32" y="520" width="540" height="248" rx="6" fill="#ffffff" stroke="#d6d3cd" stroke-width="1.5"/>
  <text x="58" y="554" font-family="Georgia, serif" font-size="20" font-weight="700" fill="#111827">Crisp Typography &amp; Colored Ink</text>
  <text x="58" y="582" font-family="Helvetica Neue, Arial, sans-serif" font-size="16" font-weight="600" fill="#dc2626">Red 16px headline — chroma subsampling blurs red edges first</text>
  <text x="58" y="608" font-family="Helvetica Neue, Arial, sans-serif" font-size="14" font-weight="500" fill="#2563eb">Blue 14px link text · https://ferrisma.dev/quality-calibration/</text>
  <text x="58" y="633" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" fill="#18181b">The quick brown fox jumps over 1234567890 lazy dogs. Sphinx of black quartz.</text>
  <text x="58" y="656" font-family="Menlo, Monaco, Courier New, monospace" font-size="12.5" fill="#0f766e">Quality::High =&gt; Avif { quality: 65, subsample: 444, speed: 6 }</text>
  <text x="58" y="678" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" fill="#3f3f46">11px micro-caption: Hamburgefonstiv 0123456789 — 8×8 DCT ringing &amp; chroma bleed check</text>

  <!-- Sharp color swatches + 1px hairlines -->
  <rect x="58" y="698" width="110" height="46" rx="3" fill="#dc2626"/>
  <text x="113" y="726" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="700" fill="#ffffff">White on Red</text>
  <rect x="180" y="698" width="110" height="46" rx="3" fill="#1d4ed8"/>
  <text x="235" y="726" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="700" fill="#fef08a">Yellow / Blue</text>
  <rect x="302" y="698" width="110" height="46" rx="3" fill="#047857"/>
  <text x="357" y="726" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="700" fill="#ffffff">Crisp Green</text>
  <rect x="424" y="698" width="124" height="46" rx="3" fill="#0f172a"/>
  <text x="486" y="726" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="700" fill="#ff3b30">Red on Navy</text>

  <!-- Right top: Dark code & syntax panel (extreme 4:2:0 stress test) -->
  <rect x="596" y="96" width="572" height="352" rx="6" fill="#0f172a" stroke="#334155" stroke-width="1.5"/>
  <rect x="596" y="96" width="572" height="40" rx="6" fill="#1e293b"/>
  <rect x="596" y="128" width="572" height="8" fill="#1e293b"/>
  <circle cx="620" cy="116" r="5.5" fill="#ef4444"/>
  <circle cx="638" cy="116" r="5.5" fill="#f59e0b"/>
  <circle cx="656" cy="116" r="5.5" fill="#10b981"/>
  <text x="680" y="121" font-family="Menlo, Monaco, Courier New, monospace" font-size="13" fill="#cbd5e1">src/recipe/quality.rs — Dark UI &amp; Red/Cyan Syntax</text>

  <text x="622" y="168" font-family="Menlo, Monaco, Courier New, monospace" font-size="13.5"><tspan fill="#ff453a">error[E0420]</tspan><tspan fill="#f8fafc">: 4:2:0 halves red &amp; blue resolution</tspan></text>
  <text x="622" y="196" font-family="Menlo, Monaco, Courier New, monospace" font-size="13.5"><tspan fill="#38bdf8">let</tspan><tspan fill="#e2e8f0"> recipe = </tspan><tspan fill="#fbbf24">Recipe</tspan><tspan fill="#e2e8f0">::new()</tspan></text>
  <text x="644" y="222" font-family="Menlo, Monaco, Courier New, monospace" font-size="13.5"><tspan fill="#e2e8f0">.variant(</tspan><tspan fill="#fbbf24">Crop</tspan><tspan fill="#e2e8f0">::aspect(</tspan><tspan fill="#a78bfa">16</tspan><tspan fill="#e2e8f0">, </tspan><tspan fill="#a78bfa">9</tspan><tspan fill="#e2e8f0">).focus(</tspan><tspan fill="#fbbf24">Focus</tspan><tspan fill="#e2e8f0">::Metadata))</tspan></text>
  <text x="644" y="248" font-family="Menlo, Monaco, Courier New, monospace" font-size="13.5"><tspan fill="#e2e8f0">.layout(</tspan><tspan fill="#fbbf24">Layout</tspan><tspan fill="#e2e8f0">::css(</tspan><tspan fill="#a78bfa">480</tspan><tspan fill="#e2e8f0">).densities([</tspan><tspan fill="#a78bfa">1, 2, 3</tspan><tspan fill="#e2e8f0">]))</tspan></text>
  <text x="644" y="274" font-family="Menlo, Monaco, Courier New, monospace" font-size="13.5"><tspan fill="#e2e8f0">.formats([</tspan><tspan fill="#34d399">Avif</tspan><tspan fill="#e2e8f0">, </tspan><tspan fill="#34d399">WebP</tspan><tspan fill="#e2e8f0">, </tspan><tspan fill="#34d399">JpegXl</tspan><tspan fill="#e2e8f0">])</tspan></text>
  <text x="644" y="300" font-family="Menlo, Monaco, Courier New, monospace" font-size="13.5"><tspan fill="#e2e8f0">.quality(</tspan><tspan fill="#f43f5e">Quality::High</tspan><tspan fill="#e2e8f0">); </tspan><tspan fill="#94a3b8">// switches AVIF to 4:4:4</tspan></text>

  <!-- Crisp colored thin lines on dark background -->
  <line x1="622" y1="330" x2="1140" y2="330" stroke="#ef4444" stroke-width="1"/>
  <line x1="622" y1="336" x2="1140" y2="336" stroke="#22d3ee" stroke-width="1"/>
  <line x1="622" y1="342" x2="1140" y2="342" stroke="#4ade80" stroke-width="1"/>
  <line x1="622" y1="348" x2="1140" y2="348" stroke="#facc15" stroke-width="1"/>

  <text x="622" y="380" font-family="Helvetica Neue, Arial, sans-serif" font-size="15" font-weight="700" fill="#ff3b30">CRITICAL: Red text on #0F172A loses 75% chroma samples in 4:2:0</text>
  <text x="622" y="405" font-family="Helvetica Neue, Arial, sans-serif" font-size="14" font-weight="600" fill="#38bdf8">INFO: Cyan thin strokes and small numbers reveal ringing immediately</text>
  <text x="622" y="428" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" fill="#4ade80">PASS: Compare WebP 4:2:0 vs AVIF 4:4:4 or JPEG XL XYB at 2×–4× zoom</text>

  <!-- Right bottom: Crisp vector geometry, concentric rings & diagonal hairlines -->
  <rect x="596" y="468" width="572" height="300" rx="6" fill="#ffffff" stroke="#d6d3cd" stroke-width="1.5"/>
  <text x="622" y="502" font-family="Georgia, serif" font-size="20" font-weight="700" fill="#18181b">Vector Geometry &amp; Anti-Aliased Edges</text>

  <!-- Concentric rings -->
  <g transform="translate(722, 628)">
    <circle r="94" fill="#0f172a"/>
    <circle r="80" fill="none" stroke="#ef4444" stroke-width="2"/>
    <circle r="66" fill="none" stroke="#38bdf8" stroke-width="1.5"/>
    <circle r="52" fill="none" stroke="#facc15" stroke-width="1.5"/>
    <circle r="38" fill="none" stroke="#4ade80" stroke-width="1.5"/>
    <circle r="24" fill="none" stroke="#ffffff" stroke-width="1"/>
    <line x1="-90" y1="0" x2="90" y2="0" stroke="#94a3b8" stroke-width="1"/>
    <line x1="0" y1="-90" x2="0" y2="90" stroke="#94a3b8" stroke-width="1"/>
    <line x1="-64" y1="-64" x2="64" y2="64" stroke="#f97316" stroke-width="1.5"/>
    <line x1="-64" y1="64" x2="64" y2="-64" stroke="#ec4899" stroke-width="1.5"/>
  </g>

  <!-- Diagonal lines + metric cards -->
  <rect x="844" y="528" width="298" height="92" rx="4" fill="#f8fafc" stroke="#cbd5e1" stroke-width="1"/>
  <text x="860" y="553" font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5" font-weight="700" fill="#64748b">CHROMA SUBSAMPLING</text>
  <text x="860" y="582" font-family="Georgia, serif" font-size="24" font-weight="700" fill="#0f172a">4:2:0 vs 4:4:4</text>
  <text x="860" y="605" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" fill="#dc2626">Inspect the dark code panel above at 2×–4×</text>

  <rect x="844" y="636" width="142" height="104" rx="4" fill="#fef2f2" stroke="#fecaca" stroke-width="1"/>
  <text x="858" y="660" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" font-weight="700" fill="#b91c1c">JPEG / WEBP</text>
  <text x="858" y="692" font-family="Helvetica Neue, Arial, sans-serif" font-size="26" font-weight="700" fill="#991b1b">8-bit</text>
  <text x="858" y="716" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" fill="#7f1d1d">Fixed 4:2:0 lossy</text>

  <rect x="1000" y="636" width="142" height="104" rx="4" fill="#ecfdf5" stroke="#a7f3d0" stroke-width="1"/>
  <text x="1014" y="660" font-family="Helvetica Neue, Arial, sans-serif" font-size="11" font-weight="700" fill="#047857">AVIF / JXL</text>
  <text x="1014" y="692" font-family="Helvetica Neue, Arial, sans-serif" font-size="26" font-weight="700" fill="#065f46">Full</text>
  <text x="1014" y="716" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" fill="#064e3b">4:4:4 &amp; XYB chroma</text>
</svg>`;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const outPath = process.argv[2] ?? "/tmp/ui-typography-1200x800.png";
  const resvg = new Resvg(buildUiSpecimenSvg(), {
    fitTo: { mode: "width", value: 1200 },
    font: { loadSystemFonts: true },
  });
  const png = resvg.render().asPng();
  writeFileSync(outPath, png);
  console.log(`Wrote ${outPath} (${png.length} bytes)`);
}
