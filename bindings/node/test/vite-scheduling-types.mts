import { responsiveImages, type ViteImageOptions } from "ferrisma/vite";

const options: ViteImageOptions = {
  concurrency: 2,
  memoryBudgetBytes: 2 * 1024 ** 3,
  widths: [480, 1200],
};
responsiveImages(options);
// @ts-expect-error Worker counts must be numbers.
responsiveImages({ concurrency: "auto" });
// @ts-expect-error Admission budgets are byte counts.
responsiveImages({ memoryBudgetBytes: "2GiB" });
