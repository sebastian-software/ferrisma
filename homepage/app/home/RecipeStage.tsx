import { useState } from "ardo/react";
import { MonoStagePair, MonoSubBar } from "ferramenta-family/monografie";
import { blob, kib, path } from "../ferrisma";
import runs from "../recipe-runs.json";
import { Code } from "./Code";

const RECIPES = [
  { id: "0", label: "Three widths", sample: "threeWidths" },
  { id: "1", label: "Two widths", sample: "twoWidths" },
] as const;
type RecipeId = (typeof RECIPES)[number]["id"];

const asset = (file: string) => path(`recipe/${file}`);

/** One saved run: a print per width, with the size of the file in each format. */
function Prints({ run }: { run: (typeof runs)[number] }) {
  const widths = [...new Set(run.files.map(({ width }) => width))];
  return (
    <ul className="fx-prints">
      {widths.map((width) => (
        <li key={width} style={{ flexGrow: width }}>
          <img
            alt={`Mountain lake at ${width} pixels wide`}
            src={asset(`${width}.webp`)}
            width={width}
            height={(width * 9) / 16}
            loading="lazy"
          />
          <strong>{width} px</strong>
          {run.files
            .filter((file) => file.width === width)
            .map(({ format, bytes }) => (
              <a key={format} href={asset(`${width}.${format}`)}>
                {format === "webp" ? "WebP" : "AVIF"} {kib(bytes)}
              </a>
            ))}
        </li>
      ))}
    </ul>
  );
}

/** The recipe beside the files it wrote. Both runs come from homepage/recipe. */
export function RecipeStage() {
  const [selected, setSelected] = useState<RecipeId>("0");
  return (
    <div className="fx-stack mono-wide">
      <MonoSubBar
        label="Recipe"
        options={RECIPES}
        value={selected}
        onChange={setSelected}
        link={{ href: blob("homepage/recipe"), label: "Run this example →" }}
      />
      {RECIPES.map(({ id, sample }) => {
        const run = runs[Number(id)]!;
        return (
          <MonoStagePair
            key={id}
            hidden={id !== selected}
            leftTitle="Your recipe"
            leftMeta="Rust"
            leftBody={<Code sample={sample} />}
            rightTitle={`${run.files.length} files`}
            rightMeta={`${run.requests} decode`}
            rightBody={<Prints run={run} />}
            caption={
              <>
                Saved runs on a <a href={asset("alpine.jpg")}>generated sRGB landscape</a>. Each
                size opens the file itself.
              </>
            }
          />
        );
      })}
    </div>
  );
}
