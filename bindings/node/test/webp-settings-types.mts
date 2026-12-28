import { renderResponsive } from "ferrisma/responsive";
import { responsiveImages } from "ferrisma/vite";

responsiveImages({
  formats: ["webp"],
  webp: { method: 4, quality: 75 },
  forImage: () => ({ webp: { method: 2, quality: 76 } }),
});

function checkWebp(source: Uint8Array) {
  renderResponsive(source, { formats: ["webp"], webp: { method: 0 } });
  // @ts-expect-error Methods are integers between 0 and 6.
  renderResponsive(source, { formats: ["webp"], webp: { method: 7 } });
  // @ts-expect-error Quality is numeric.
  renderResponsive(source, { formats: ["webp"], webp: { quality: "preview" } });
}
