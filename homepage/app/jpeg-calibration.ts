/*
 * Calibrated JPEG output (`ferrisma-jpeg-enc`, ADR-0053 & ADR-0045).
 *
 * Source: docs/benchmarks/quality-calibration-jpeg-2026-12-22.md (612 encodes
 * across the same 9-image, 5-class corpus and 1x/2x/3x density protocol as the
 * 2026-12-08 AVIF/WebP/JXL calibration).
 */
export const JPEG_CALIBRATION = {
  measuredDate: "2026-12-22",
  recordPath: "docs/benchmarks/quality-calibration-jpeg-2026-12-22.md",
  summary1x: {
    jpeg_420: {
      low: { median_knob: 42.62, min_knob: 22.57, max_knob: 72.49 },
      medium: { median_knob: 71.13, min_knob: 59.27, max_knob: 92.37 },
      high: { median_knob: 88.94, min_knob: 80.23, max_knob: 91.96 },
    },
    jpeg_444: {
      low: { median_knob: 36.91, min_knob: 25.82, max_knob: 45.81 },
      medium: { median_knob: 67.03, min_knob: 53.98, max_knob: 73.61 },
      high: { median_knob: 86.52, min_knob: 75.37, max_knob: 88.67 },
    },
  },
  density: {
    jpeg_420: {
      medium: {
        "1x": { median_knob: 74.61, median_bytes: 10_835 },
        "2x": {
          median_knob: 32.78,
          median_bytes: 13_756,
          vs_1x_ratio: 1.27,
          savings_vs_naive_pct: 46.4,
        },
        "3x": {
          median_knob: 24.18,
          median_bytes: 21_650,
          vs_1x_ratio: 1.998,
          savings_vs_naive_pct: 53.2,
        },
      },
      high: {
        "1x": { median_knob: 91.9, median_bytes: 17_292 },
        "2x": {
          median_knob: 63.15,
          median_bytes: 21_106,
          vs_1x_ratio: 1.221,
          savings_vs_naive_pct: 56.1,
        },
        "3x": {
          median_knob: 41.36,
          median_bytes: 27_113,
          vs_1x_ratio: 1.568,
          savings_vs_naive_pct: 70.8,
        },
      },
    },
    jpeg_444: {
      high: {
        "1x": { median_knob: 85.67, median_bytes: 17_462 },
        "2x": {
          median_knob: 51.82,
          median_bytes: 20_838,
          vs_1x_ratio: 1.193,
          savings_vs_naive_pct: 44.8,
        },
        "3x": {
          median_knob: 34.06,
          median_bytes: 30_094,
          vs_1x_ratio: 1.723,
          savings_vs_naive_pct: 57.1,
        },
      },
    },
  },
  recommendedTable: {
    low: { "1x": 43, "2x": 18, "3x": 13, chroma: "420" },
    medium: { "1x": 71, "2x": 33, "3x": 24, chroma: "420" },
    high: { "1x": 87, "2x": 52, "3x": 34, chroma: "444" },
  },
} as const;
