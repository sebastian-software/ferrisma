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
  crop?: Crop;
  ratio?: readonly [number, number];
  core?: { x: number; y: number; size: number };
  frame?: { x: number; y: number; width: number; height: number };
  margin?: number;
}
export interface Rendition {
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
