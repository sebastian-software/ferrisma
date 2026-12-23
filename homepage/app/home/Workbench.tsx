import { type ReactNode, useState } from "ardo/react";
import {
  MonoImageCompare,
  MonoStagePair,
  MonoSubBar,
  MonoWorkbench,
} from "ferramenta-family/monografie";
import diagnostics from "../diagnostics.json";
import { kib, path } from "../ferrisma";
import runs from "../recipe-runs.json";
import { Code } from "./Code";

const recipe = (file: string) => path(`recipe/${file}`);
const specimen = (file: string) => path(`specimens/${file}`);

/* ---------- Linear light ---------- */

const CHART = diagnostics.chart;
const [gray] = CHART.fields;
if (gray === undefined) throw new Error("The linear-light chart has no fields");

const LIGHT = [
  {
    id: "linear",
    label: "Linear light",
    file: "linear-light.png",
    title: "Halved by Ferrisma",
    alt: "Three even fields: light gray, yellow and light gray. The patches blend into them.",
    caption: `Black and white stripes average to gray ${gray.linear[0]}, the light they send out. The patches carry that same average, so only a faint seam gives them away.`,
  },
  {
    id: "encoded",
    label: "Gamma-encoded",
    file: "gamma-encoded.png",
    title: "Averaged as stored",
    alt: "The same three fields, darker. A bright patch stands out in the middle of each one.",
    caption: `Averaging the stored values gives gray ${gray.encoded[0]}. The fields turn dark and muddy while the patches keep their true brightness. Our script calculated this picture for comparison.`,
  },
] as const;

function LinearLight() {
  const [selected, setSelected] = useState<(typeof LIGHT)[number]["id"]>("linear");
  return (
    <div className="fx-stack">
      <MonoSubBar
        label="Averaging"
        options={LIGHT}
        value={selected}
        onChange={setSelected}
        link={{ href: path("guide/color"), label: "Color guide →" }}
      />
      {LIGHT.map((mode) => (
        <MonoStagePair
          key={mode.id}
          hidden={mode.id !== selected}
          leftTitle="One-pixel stripes"
          leftMeta="enlarged detail"
          leftBody={
            <img
              className="fx-specimen fx-pixels"
              src={specimen("stripes-detail.png")}
              alt="Black and white one-pixel stripes around the corner of a light gray patch."
              width={32}
              height={16}
            />
          }
          rightTitle={mode.title}
          rightMeta="720 × 360"
          rightBody={
            <img
              className="fx-specimen"
              src={specimen(mode.file)}
              alt={mode.alt}
              width={720}
              height={360}
            />
          }
          caption={mode.caption}
        />
      ))}
    </div>
  );
}

/* ---------- Focus ---------- */

const CROPS = [
  {
    id: "point",
    label: "Focus on the hiker",
    sample: "focusPoint",
    file: "hiker.webp",
    alt: "The hiker in red is visible above the lake.",
    caption:
      "Two coordinates from 0 to 1 name the subject, so the same point holds at any size. Ferrisma does not detect faces; it can also read a region another tool wrote into the XMP metadata.",
  },
  {
    id: "center",
    label: "Center",
    sample: "focusCenter",
    file: "center.webp",
    alt: "The center crop shows mountains and water but loses the hiker.",
    caption: "The largest square from the middle of the photograph leaves the hiker out.",
  },
] as const;

function FocusCrop() {
  const [selected, setSelected] = useState<(typeof CROPS)[number]["id"]>("point");
  return (
    <div className="fx-stack">
      <MonoSubBar label="Square crop" options={CROPS} value={selected} onChange={setSelected} />
      {CROPS.map((crop) => (
        <MonoStagePair
          key={crop.id}
          hidden={crop.id !== selected}
          leftTitle="Square card"
          leftMeta="Rust"
          leftBody={<Code sample={crop.sample} />}
          rightTitle={crop.file}
          rightMeta="800 × 800"
          rightBody={
            <img
              className="fx-specimen fx-square"
              src={recipe(crop.file)}
              alt={crop.alt}
              width={800}
              height={800}
              loading="lazy"
            />
          }
          caption={crop.caption}
        />
      ))}
    </div>
  );
}

/* ---------- One quality scale ---------- */

const files = runs[0]!.files;
const WIDTHS = [...new Set(files.map(({ width }) => width))].map((width) => ({
  id: String(width),
  label: `${width} px`,
}));

function QualityScale() {
  const [selected, setSelected] = useState("960");
  const width = Number(selected);
  const side = (format: string, name: string) => {
    const file = files.find((item) => item.width === width && item.format === format)!;
    return { src: recipe(`${width}.${format}`), label: `${name} · ${kib(file.bytes)}` };
  };
  return (
    <div className="fx-stack">
      <MonoSubBar
        label="Width"
        options={WIDTHS}
        value={selected}
        onChange={setSelected}
        link={{ href: path("quality-calibration"), label: "Compare five more scenes →" }}
      />
      <MonoStagePair
        leftTitle="One level for both formats"
        leftMeta="Quality::High"
        leftBody={<Code sample="quality" />}
        rightTitle="Drag the divider"
        rightMeta="WebP | AVIF"
        rightBody={
          <MonoImageCompare
            alt="The same alpine lake encoded as WebP and AVIF"
            width={width}
            height={(width * 9) / 16}
            left={side("webp", "WebP")}
            right={side("avif", "AVIF")}
          />
        }
        caption="Low, Medium and High aim at SSIMULACRA 2 scores of about 60, 75 and 85. A committed calibration maps each level to the encoder’s own settings; the exact score depends on the photo."
      />
    </div>
  );
}

/* ---------- Color diagnostics ---------- */

type Run = { command: string; error?: string; failure?: string; report?: Record<string, string> };

/** A recorded CLI run: the refusal in full, or the report fields that matter here. */
function Terminal({ run, fields = [] }: { run: Run; fields?: readonly string[] }) {
  return (
    <pre className="fx-terminal" tabIndex={0}>
      <code>
        <b>$ {run.command}</b>
        {run.error !== undefined && `\n\n${run.error}\n`}
        {run.failure !== undefined && <em>{run.failure}</em>}
        {run.report !== undefined && "\n"}
        {fields.map((field) => {
          const value = run.report?.[field];
          if (value === undefined) throw new Error(`The recorded run has no field ${field}`);
          return (
            <span key={field}>
              {`\n${field}=`}
              <em>{value}</em>
            </span>
          );
        })}
      </code>
    </pre>
  );
}

const { untagged, assumed, profile, converted, hdr, tonemapped, cmyk } = diagnostics.runs;
const COLOR: readonly {
  id: string;
  label: string;
  refused: Run;
  answer: string;
  meta: string;
  body: ReactNode;
  caption: string;
}[] = [
  {
    id: "untagged",
    label: "No color tag",
    refused: untagged,
    answer: "You vouch for sRGB",
    meta: "exit 0",
    body: (
      <Terminal
        run={assumed}
        fields={["color_signal", "discarded", "decoder_requests", "output_bytes"]}
      />
    ),
    caption:
      "An untagged upload is never treated as sRGB on its own. When you allow it, the report records the assumption.",
  },
  {
    id: "profile",
    label: "Camera profile",
    refused: profile,
    answer: "You allow the conversion",
    meta: "exit 0",
    body: (
      <Terminal
        run={converted}
        fields={["color_signal", "discarded", "metadata_preserved", "orientation_buffer_bytes"]}
      />
    ),
    caption:
      "A phone photo with an ICC profile, EXIF and XMP. Ferrisma converts the color, applies the orientation and names the metadata it left out.",
  },
  {
    id: "hdr",
    label: "HDR",
    refused: hdr,
    answer: "You choose tone mapping",
    meta: "exit 0",
    body: (
      <Terminal
        run={tonemapped}
        fields={["hdr_tone_mapping", "input_depth", "depth", "discarded"]}
      />
    ),
    caption:
      "HDR stays out of an SDR file until you pick a policy. The report then names the lost range and precision.",
  },
  {
    id: "cmyk",
    label: "CMYK",
    refused: cmyk,
    answer: "Convert it first",
    meta: "no override",
    body: (
      <p className="fx-answer">
        Ferrisma has no CMYK conversion, so no flag makes this file pass. Convert it to RGB in a
        tool that knows the print profile, then run the job again.
      </p>
    ),
    caption: "The typed reason lets a service tell an unsupported file from a damaged one.",
  },
];

function ColorDiagnostics() {
  const [selected, setSelected] = useState("untagged");
  return (
    <div className="fx-stack">
      <MonoSubBar
        label="Input"
        options={COLOR}
        value={selected}
        onChange={setSelected}
        link={{ href: path("guide/supported-matrix"), label: "Supported inputs →" }}
      />
      {COLOR.map((item) => (
        <MonoStagePair
          key={item.id}
          hidden={item.id !== selected}
          leftTitle="Default policy"
          leftMeta="exit 1"
          leftBody={<Terminal run={item.refused} />}
          rightTitle={item.answer}
          rightMeta={item.meta}
          rightBody={item.body}
          caption={item.caption}
        />
      ))}
    </div>
  );
}

export function Workbench() {
  return (
    <MonoWorkbench
      label="Try the pipeline"
      tabs={[
        {
          id: "linear-light",
          label: "Linear light",
          meta: "Resize",
          content: <LinearLight />,
        },
        { id: "focus", label: "Focus crop", meta: "Art direction", content: <FocusCrop /> },
        { id: "quality", label: "Quality scale", meta: "WebP | AVIF", content: <QualityScale /> },
        { id: "color", label: "Color diagnostics", meta: "CLI", content: <ColorDiagnostics /> },
      ]}
    />
  );
}
