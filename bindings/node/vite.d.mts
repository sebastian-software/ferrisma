import type { Plugin } from "vite";
import type { ResponsiveOptions } from "./responsive.mjs";

export interface ViteImageOptions extends ResponsiveOptions {
  /** Maximum simultaneous master imports per plugin instance, 1–16. Defaults to 1. */
  concurrency?: number;
  /** Admission budget in bytes. Reserves 1 GiB per active import. Defaults to 2 GiB. */
  memoryBudgetBytes?: number;
  sizes?: string;
  forImage?(file: string): Omit<ResponsiveOptions, "binary" | "cacheDir"> & { sizes?: string };
}
export function responsiveImages(options?: ViteImageOptions): Plugin;
