import type { Plugin } from "vite";
import type { ResponsiveOptions } from "./responsive.mjs";

export interface ViteImageOptions extends ResponsiveOptions {
  sizes?: string;
  forImage?(file: string): Omit<ResponsiveOptions, "binary" | "cacheDir"> & { sizes?: string };
}
export function responsiveImages(options?: ViteImageOptions): Plugin;
