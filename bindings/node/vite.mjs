import { open, realpath, stat } from "node:fs/promises";
import { isAbsolute, relative, sep } from "node:path";
import { renderResponsive } from "./responsive.mjs";

function inside(root, file) {
  const name = relative(root, file);
  return name !== ".." && !name.startsWith(".." + sep) && !isAbsolute(name);
}

// Each worker has a 512 MiB managed raster limit. Reserve another 512 MiB
// for the master, encoded bytes, JSON and base64 copies. This is an admission
// policy per plugin instance. Codec scratch and process RSS can exceed it.
const reservation = 1024 ** 3;
function renderQueue({ concurrency = 1, memoryBudgetBytes = 2 * reservation }) {
  if (!Number.isSafeInteger(concurrency) || concurrency < 1 || concurrency > 16)
    throw new RangeError("Expected integer concurrency from 1 to 16");
  if (!Number.isSafeInteger(memoryBudgetBytes) || memoryBudgetBytes < reservation)
    throw new RangeError("Expected memoryBudgetBytes to be a safe integer of at least 1 GiB");

  let available = Math.min(concurrency, Math.floor(memoryBudgetBytes / reservation));
  const waiting = [];
  return async (render) => {
    if (available > 0) available--;
    else await new Promise((resolve) => waiting.push(resolve));
    try {
      return await render();
    } finally {
      // Hand the slot directly to the oldest waiter, even after a failure.
      const next = waiting.shift();
      if (next) next();
      else available++;
    }
  };
}

// A master can grow between stat and read. Read at most one extra byte to
// detect a size change without buffering an unbounded replacement file.
async function readMaster(file, size) {
  const handle = await open(file, "r");
  try {
    const bytes = Buffer.alloc(size + 1);
    let offset = 0;
    while (offset < bytes.length) {
      const { bytesRead } = await handle.read(bytes, offset, bytes.length - offset, null);
      if (!bytesRead) break;
      offset += bytesRead;
    }
    if (offset !== size) throw new Error("Responsive master changed size during import");
    return bytes.subarray(0, size);
  } finally {
    await handle.close();
  }
}

/** Pick the import's local master, keep dev output in memory and let Vite own asset URLs. */
export function responsiveImages(options = {}) {
  let config;
  const schedule = renderQueue(options);
  return {
    name: "ferrisma:responsive",
    enforce: "pre",
    configResolved(resolved) {
      config = resolved;
    },
    async load(id) {
      const query = id.indexOf("?");
      if (query < 0 || !new URLSearchParams(id.slice(query + 1)).has("responsive")) return;
      const path = id.slice(0, query);
      if (!/\.(?:jpe?g|webp|png)$/i.test(path)) throw new Error("Expected a local raster image");
      return schedule(async () => {
        const file = await realpath(path);
        const root = await realpath(config.root);
        const publicDir =
          config.publicDir &&
          (await realpath(config.publicDir).catch((error) => {
            if (error.code !== "ENOENT") throw error;
          }));
        if (!inside(root, file) || (publicDir && inside(publicDir, file)))
          throw new Error("Responsive masters must live inside the project and outside public/");
        const info = await stat(file);
        if (!info.isFile() || info.size > 32 * 1024 * 1024)
          throw new Error("Expected an image file up to 32 MiB");
        this.addWatchFile(file);
        const settings = {
          ...options,
          ...options.forImage?.(relative(root, file).split(sep).join("/")),
          binary: options.binary,
          cacheDir: options.cacheDir,
        };
        const { sizes = "100vw" } = settings;
        const { variants } = await renderResponsive(await readMaster(file, info.size), settings);
        // The adapter owns the default. Preserve caller preference for multiple formats.
        const formats = settings.formats ?? [variants[0].format];
        const discarded = [...new Set(variants.flatMap((variant) => variant.discarded))];
        const urls = variants.map(({ format, data }) => {
          if (config.command === "serve")
            return JSON.stringify(`data:image/${format};base64,${data.toString("base64")}`);
          const ref = this.emitFile({ type: "asset", name: `responsive.${format}`, source: data });
          return `import.meta.ROLLUP_FILE_URL_${ref}`;
        });
        const entries = variants.map(({ width, height, format }, index) => ({
          index,
          width,
          height,
          format,
        }));
        // Keep alt text at each use. Never embed source paths, cache state or the master.
        return `const urls = [${urls.join(",")}];
        const sizes = ${JSON.stringify(sizes)};
        const entries = ${JSON.stringify(entries)}.sort((a,b) => a.width - b.width);
        const sources = ${JSON.stringify(formats)}.map(format => {
          const group = entries.filter(entry => entry.format === format);
          const srcset = group.map(item => urls[item.index] + " " + item.width + "w").join(", ");
          return { type: "image/" + format, srcset, sizes };
        });
        const fallback = entries.filter(item => "image/" + item.format === sources.at(-1).type).at(-1);
        export default { sources, sizes, discarded: ${JSON.stringify(discarded)}, srcset: sources.at(-1).srcset, src: urls[fallback.index],
          width: fallback.width, height: fallback.height };`;
      });
    },
  };
}
