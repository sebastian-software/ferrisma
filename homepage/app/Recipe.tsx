import { useState } from "ardo/react";
import { ArdoCodeBlock } from "ardo/ui";
import { MonoSegmented, MonoSpread, MonoImageCompare } from "ferramenta-family/monografie";
import { path } from "./ferrisma";
import runs from "./recipe-runs.json";

const asset = (file: string) => path("recipe/" + file);
const formats = [
  { label: "WebP", value: "webp" },
  { label: "AVIF", value: "avif" },
];
const size = (bytes: number) => (bytes / 1024).toFixed(1) + " KiB";

export function Recipe() {
  const [index, setIndex] = useState("0");
  const [format, setFormat] = useState("webp");
  const run = runs[Number(index)]!;
  const files = run.files.filter((file) => file.format === format);
  return (
    <>
      <div className="fx-controls">
        <MonoSegmented
          label="Output widths"
          value={index}
          onChange={setIndex}
          options={runs.map((item, i) => ({
            value: String(i),
            label: item.files.length / 2 + " widths",
          }))}
        />
        <MonoSegmented
          label="Preview format"
          value={format}
          onChange={setFormat}
          options={formats}
        />
      </div>
      <div className="fx-prints">
        {files.map(({ width, bytes }) => (
          <a key={width} href={asset(width + "." + format)} style={{ flexGrow: width }}>
            <img
              alt={`Mountain lake at ${width} pixels wide`}
              src={asset(width + "." + format)}
              width={width}
              height={(width * 9) / 16}
              loading="lazy"
            />
            <span>
              {width} px · {size(bytes)} ↗
            </span>
          </a>
        ))}
      </div>
      <MonoSpread>
        {/* Ardo highlights literal Rust blocks during the static build. */}
        {index === "0" ? (
          <ArdoCodeBlock language="rust" title="Rust · recipe">
            {`let recipe = Recipe::new()
    .variant(Crop::aspect(16, 9))
    .widths([480, 960, 1440])
    .formats([
        OutputFormat::WebP,
        OutputFormat::Avif,
    ])
    .quality(Quality::High)
    .with_profile_policy(
        InputProfilePolicy::AssumeSrgbIfMissing,
    );

let photo = Source::path("alpine.jpg");
let outputs = engine.run(photo, &recipe)?;`}
          </ArdoCodeBlock>
        ) : (
          <ArdoCodeBlock language="rust" title="Rust · recipe">
            {`let recipe = Recipe::new()
    .variant(Crop::aspect(16, 9))
    .widths([480, 960])
    .formats([
        OutputFormat::WebP,
        OutputFormat::Avif,
    ])
    .quality(Quality::High)
    .with_profile_policy(
        InputProfilePolicy::AssumeSrgbIfMissing,
    );

let photo = Source::path("alpine.jpg");
let outputs = engine.run(photo, &recipe)?;`}
          </ArdoCodeBlock>
        )}
        <div>
          <p aria-live="polite">
            <strong>
              {run.files.length} files · {run.requests} decoder request
            </strong>
          </p>
          <p>
            Each width gets both formats. Pick a format to inspect its files, or change the widths
            to see the recipe update.
          </p>
          <p>
            These are precomputed runs on the same{" "}
            <a href={asset("alpine.jpg")}>generated sRGB landscape</a>. Open any print for the full
            file.
          </p>
        </div>
      </MonoSpread>
    </>
  );
}

export function Comparison() {
  const [selected, setSelected] = useState("960");
  const pairs = runs[0]!.files.filter((file) => String(file.width) === selected);
  function side(format: string) {
    const file = pairs.find((item) => item.format === format)!;
    return {
      src: asset(selected + "." + format),
      label: (format === "webp" ? "WebP" : "AVIF") + " · " + size(file.bytes),
    };
  }
  return (
    <>
      <div className="fx-controls">
        <MonoSegmented
          label="Comparison width"
          options={runs[0]!.files
            .filter((file) => file.format === "webp")
            .map(({ width }) => ({ value: String(width), label: width + " px" }))}
          value={selected}
          onChange={setSelected}
        />
      </div>
      <MonoImageCompare
        alt="The same alpine lake encoded as WebP and AVIF"
        width={Number(selected)}
        height={(Number(selected) * 9) / 16}
        left={side("webp")}
        right={side("avif")}
      />
    </>
  );
}
