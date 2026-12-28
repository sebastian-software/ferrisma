/// <reference path="../client.d.ts" />
import "./webp-settings-types.mjs";
import image from "./photo.jpg?responsive";
import { renderResponsive } from "ferrisma/responsive";
import { responsiveImages } from "ferrisma/vite";

const width: number = image.width;
const srcset: string = image.sources[0].srcset;
responsiveImages({
  formats: ["webp", "jpeg"],
  forImage: (file) => (file.endsWith(".jpg") ? { ratio: [3, 2] } : {}),
});
async function checkResult(source: Uint8Array): Promise<string[]> {
  const rendered = await renderResponsive(source, { widths: [width] });
  const peak: number | undefined = rendered.variants[0].report?.peak_managed_bytes;
  return rendered.variants[0].discarded;
}
