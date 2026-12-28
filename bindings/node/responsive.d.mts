import type { Buffer } from "node:buffer";

export type Format = "webp" | "jpeg" | "avif";
export interface Crop {
  left: number;
  top: number;
  width: number;
  height: number;
}
export interface ResponsiveOptions {
  binary?: string;
  cacheDir?: string;
  widths?: readonly number[];
  formats?: readonly Format[];
  /** Requires "webp" in formats. Applies to every WebP width only. */
  webp?: {
    /** Lossy method, default 4. */
    method?: 0 | 1 | 2 | 3 | 4 | 5 | 6;
    /** Integer from 1 through 100, default 75. */
    quality?: number;
  };
  crop?: Crop;
  ratio?: readonly [number, number];
  core?: { x: number; y: number; size: number };
  frame?: { x: number; y: number; width: number; height: number };
  margin?: number;
}
export interface ProcessingReport {
  decoder_full_frame_buffers: number;
  engine_full_frame_intermediates: number;
  orientation_buffer_bytes: number;
  encoder_output_frame_bytes: number;
  peak_managed_bytes: number;
  input_depth: number;
  output_depth: number;
}
export interface Rendition {
  /** On a cache hit this describes the original transcode. */
  report?: ProcessingReport | null;
  width: number;
  height: number;
  format: Format;
  cached: boolean;
  discarded: string[];
  data: Buffer;
}
export function renderResponsive(
  source: Uint8Array,
  options?: ResponsiveOptions,
): Promise<{
  version: 1;
  crop: Crop;
  variants: Rendition[];
}>;
