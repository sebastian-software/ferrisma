/*
 * The homepage's facts in one place. Everything the page states about the
 * ports, their originals, the gate and the measurements comes from here, and
 * every entry names the repository document it was copied from. Update the
 * document first, then this file.
 */

import { displayName, family } from "ferramenta-family/registry";
import { RELEASE } from "./foundry.generated";

export const PRODUCT = "ferrisma";
const member = family.find(({ name }) => name === PRODUCT);
if (member === undefined) throw new Error("Ferrisma is missing from the Ferramenta registry");

export const NAME = displayName(member);
export const { repo: REPOSITORY } = member;
/** The released version, from .release-please-manifest.json (scripts/foundry-data.ts). */
export { RELEASE };

/**
 * A path inside the site, below Vite's base. Pages end with a slash, as GitHub
 * Pages serves them (a folder with an `index.html`); files keep their name.
 */
export const path = (route: string) => {
  const [page = "", anchor] = route.split("#");
  const slash = page === "" || page.endsWith("/") || /\.[a-z0-9]+$/i.test(page) ? "" : "/";
  return `${import.meta.env.BASE_URL}${page}${slash}${anchor === undefined ? "" : `#${anchor}`}`;
};
/** A file in the repository on GitHub, at `main`. */
export const blob = (file: string) => `${REPOSITORY}/blob/main/${file}`;

/*
 * The four codec ports. The prose names the originals; today's crate names
 * are kept only here (`crate`), because they are going to change: the ports
 * will be published as `ferrisma-libjpeg-turbo`, `ferrisma-libwebp`,
 * `ferrisma-libjxl` and `ferrisma-libavif` (`plannedCrate`). Switch `crate`
 * over when they are renamed in the repository.
 *
 * Sources: the ports' READMEs (versions; libavif's from
 * codecs/libavif-rs/UPSTREAM.json), libjxl's revision from
 * docs/benchmarks/v1.0-jxl-decode-three-column-2026-11-14.md, libaom's from
 * docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md.
 */
export type Port = {
  format: string;
  original: string;
  /** The pinned upstream release or revision the translation follows. */
  pinned: string;
  /** The reference build's name and version, as the drawings list it. */
  reference: string;
  /** What the original is, in the words of the port's README. */
  originalIs: string;
  /** How the engine reaches the port. */
  bridge: string;
  /** What the engine uses it for today (docs/status.md). */
  role: string;
  crate: string;
  plannedCrate: string;
  docs: string;
};

export const PORTS: Port[] = [
  {
    format: "JPEG",
    original: "libjpeg-turbo",
    pinned: "3.2.1",
    reference: "libjpeg-turbo 3.2.1",
    originalIs: "the SIMD-accelerated descendant of the Independent JPEG Group's libjpeg",
    bridge: "safe scanline API",
    role: "reads JPEG",
    crate: "libjpeg-turbo-rs",
    plannedCrate: "ferrisma-libjpeg-turbo",
    docs: "codecs/jpeg",
  },
  {
    format: "WebP",
    original: "libwebp",
    pinned: "1.6.0",
    reference: "libwebp 1.6.0",
    originalIs: "the WebP reference implementation",
    bridge: "safe decode and encode API",
    role: "reads and writes still WebP",
    crate: "libwebp-rs",
    plannedCrate: "ferrisma-libwebp",
    docs: "codecs/webp",
  },
  {
    format: "JPEG XL",
    original: "libjxl",
    pinned: "a16d32d0",
    reference: "libjxl a16d32d0",
    originalIs: "the JPEG XL reference implementation",
    bridge: "safe decoder and encoder wrappers",
    role: "reads and writes JPEG XL",
    crate: "libjxl-rs",
    plannedCrate: "ferrisma-libjxl",
    docs: "codecs/jpeg-xl",
  },
  {
    format: "AVIF",
    original: "libavif, libaom, dav1d",
    pinned: "1.4.2, 3.15.2, 1.5.4",
    reference: "libavif 1.4.2, libaom 3.15.2, dav1d 1.5.4",
    originalIs:
      "the AVIF library, the AV1 codec it encodes with, and the AV1 decoder it decodes with (libaom stays selectable as the reference decoder)",
    bridge: "safe read and write wrappers",
    role: "reads and writes AVIF",
    crate: "libavif-rs",
    plannedCrate: "ferrisma-libavif",
    docs: "codecs/avif",
  },
];

/*
 * Where each port stands against the gate is not kept here: it is generated
 * at build time from the table "Where each port stands" in
 * docs/quality-gate.md (scripts/gate-state.ts → app/gate-state.generated.ts).
 */

/*
 * Speed against the originals: port time ÷ the original's SIMD build, one
 * thread (column (b)). Above 1 the port is slower.
 *
 * Source: docs/benchmarks/v1.0-three-column-2026-12-09.md, summary table,
 * 12 MP inputs, GitHub-hosted ubuntu-24.04 (x86-64) and macos-15 (ARM64),
 * run 48389718822 on main at fbfa026e.
 */
export type SpeedRow = {
  operation: string;
  x86: string;
  arm: string;
  note?: string;
};

export const SPEED_RECORD = {
  title: "Three-column record of December 9, 2026",
  href: blob("docs/benchmarks/v1.0-three-column-2026-12-09.md"),
};

/** The range and the outliers the record states, for the homepage. */
export const SPEED_SUMMARY = {
  cells: 104,
  machines: "five",
  min: "0.80",
  max: "1.44",
  atOrBelow: "1.25",
  countAtOrBelow: 92,
};

export const SPEED: SpeedRow[] = [
  { operation: "JPEG decode", x86: "0.86×", arm: "0.95×" },
  { operation: "WebP lossy decode", x86: "1.25×", arm: "1.25×" },
  { operation: "WebP lossless decode", x86: "1.16×", arm: "1.20×" },
  { operation: "WebP lossless encode", x86: "1.14×", arm: "1.27×" },
  { operation: "WebP lossy encode", x86: "1.09×", arm: "1.32×" },
  { operation: "JPEG XL decode (VarDCT)", x86: "1.22×", arm: "1.44×" },
  { operation: "JPEG XL lossless decode", x86: "1.09×", arm: "1.09×" },
  { operation: "JPEG XL lossless encode", x86: "1.12×", arm: "1.10×" },
  { operation: "JPEG XL lossy encode", x86: "1.23×", arm: "1.05×" },
  { operation: "AVIF decode through libaom", x86: "1.09×", arm: "1.20×" },
  { operation: "AVIF encode, 10-bit", x86: "1.01×", arm: "1.10×" },
];

/*
 * The one quality scale for every output format, from the `Quality` enum.
 *
 * Source: src/recipe/mod.rs (`Quality`), ADR-0045 decision 5.
 */
export const QUALITY_LEVELS = ["Low", "Medium", "High", "Lossless"] as const;

/*
 * What can happen to each part of the input: it is carried into the output,
 * left out and named in the report, or the job is refused with a typed reason.
 *
 * Source: docs/adr/0042-no-silent-loss-refuse-or-report.md.
 */
export const OUTCOMES = ["carried", "named in the report", "refused"] as const;

/*
 * Large photographs against Sharp and libvips: JPEG to a 1600-pixel AVIF 4:4:4
 * on all cores, matched by SSIMULACRA 2 score.
 *
 * Source: docs/benchmarks/quality-corpus-comparison-2026-12-09.md, section 8:
 * Ferrisma 0.2.0, Sharp 0.35.6 and the vips 8.19.0 command line on one Apple
 * M1 Ultra that was running other work. Medians of five runs after a warmup.
 * `inProcess` leaves out process start-up; the vips command line has no such
 * figure. The record's fifth lane, a 48 MP crop of the beach photo, is not an
 * independent photograph and is named in the method instead.
 */
export type RaceEntry = {
  tool: "Ferrisma" | "Sharp" | "libvips";
  wallSeconds: number;
  inProcessMs?: number;
  peakMiB: number;
  bytes: number;
  score: number;
};
export type RacePhoto = {
  id: string;
  label: string;
  megapixels: string;
  entries: [RaceEntry, RaceEntry, RaceEntry];
};

export const RACE_RECORD = {
  title: "Quality-matched record of December 9, 2026",
  href: blob("docs/benchmarks/quality-corpus-comparison-2026-12-09.md"),
  versions: "Ferrisma 0.2.0, Sharp 0.35.6 and libvips 8.19.0",
  host: "one Apple M1 Ultra",
};

const race = (
  tool: RaceEntry["tool"],
  wallSeconds: number,
  inProcessMs: number | undefined,
  peakMiB: number,
  bytes: number,
  score: number,
): RaceEntry => ({ tool, wallSeconds, inProcessMs, peakMiB, bytes, score });

export const RACE: RacePhoto[] = [
  {
    id: "mountain",
    label: "Mountain",
    megapixels: "24.0",
    entries: [
      race("Ferrisma", 0.2345, 222.4, 130.9, 401_599, 85.728),
      race("Sharp", 0.9767, 955.8, 427.7, 475_307, 85.622),
      race("libvips", 1.7703, undefined, 471.6, 475_307, 85.622),
    ],
  },
  {
    id: "deer",
    label: "Deer",
    megapixels: "24.0",
    entries: [
      race("Ferrisma", 0.2091, 193.3, 131.2, 334_245, 86.9),
      race("Sharp", 0.9975, 1053.3, 432.5, 358_158, 86.928),
      race("libvips", 1.7458, undefined, 472.0, 358_158, 86.928),
    ],
  },
  {
    id: "elcito",
    label: "Elcito",
    megapixels: "42.2",
    entries: [
      race("Ferrisma", 0.5772, 566.7, 151.4, 233_706, 84.381),
      race("Sharp", 1.5589, 1422.4, 633.6, 325_570, 84.578),
      race("libvips", 2.5069, undefined, 676.3, 294_757, 83.999),
    ],
  },
  {
    id: "beach",
    label: "Beach",
    megapixels: "60.2",
    entries: [
      race("Ferrisma", 0.1845, 170.8, 146.7, 370_878, 86.514),
      race("Sharp", 1.2599, 1118.8, 700.3, 401_479, 86.423),
      race("libvips", 2.2475, undefined, 860.0, 405_052, 86.697),
    ],
  },
];

export const kib = (bytes: number) => `${(bytes / 1024).toFixed(1)} KiB`;
export const mib = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(1)} MiB`;
