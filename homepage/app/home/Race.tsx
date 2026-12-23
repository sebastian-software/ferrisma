import { useState } from "ardo/react";
import {
  monoGhostButton,
  MonoModal,
  MonoRaceChart,
  MonoSegmented,
} from "ferramenta-family/monografie";
import { path, RACE, RACE_RECORD, SPEED, SPEED_RECORD, SPEED_SUMMARY } from "../ferrisma";

type Dialog = "figures" | "method" | "originals";
const HOW: Record<string, string> = {
  Sharp: "Node library, process included",
  libvips: "vips command line",
};
const number = new Intl.NumberFormat("en-US");

function Figures() {
  return (
    <div className="fx-table-wrap fx-flush">
      <table className="mono-table">
        <thead>
          <tr>
            <th scope="col">Photo</th>
            <th scope="col">Tool</th>
            <th scope="col">Wall time</th>
            <th scope="col">In process</th>
            <th scope="col">Peak memory</th>
            <th scope="col">File size</th>
            <th scope="col">SSIMULACRA 2</th>
          </tr>
        </thead>
        <tbody>
          {RACE.flatMap((photo) =>
            photo.entries.map((entry) => (
              <tr key={photo.id + entry.tool}>
                <th scope="row">
                  {photo.label}, {photo.megapixels} MP
                </th>
                <td>{entry.tool}</td>
                <td>{(entry.wallSeconds * 1000).toFixed(0)} ms</td>
                <td>
                  {entry.inProcessMs === undefined
                    ? "not reported"
                    : `${entry.inProcessMs.toFixed(0)} ms`}
                </td>
                <td>{entry.peakMiB.toFixed(0)} MiB</td>
                <td>{number.format(entry.bytes)} B</td>
                <td>{entry.score.toFixed(2)}</td>
              </tr>
            )),
          )}
        </tbody>
      </table>
    </div>
  );
}

function Method() {
  return (
    <div className="fx-copy">
      <p>
        {RACE_RECORD.versions} on {RACE_RECORD.host}, all cores. Each tool reads the same JPEG,
        resizes it to 1600 pixels wide in linear light and writes AVIF 4:4:4. Every output is
        matched to within 0.5 points of the Ferrisma file’s SSIMULACRA 2 score, then timed: one
        warmup, five runs, median wall time.
      </p>
      <p>
        <strong>The machine was busy.</strong> Other work ran at the same time, so read the ratios
        as an indication until the run is repeated on an idle machine. The record lists the load
        next to every row.
      </p>
      <p>
        <strong>The tools differ.</strong> Ferrisma writes 10-bit AVIF, while the Sharp and libvips
        builds write 8-bit. Each keeps its own encoder effort. Sharp’s wall time includes Node’s
        start-up; the table also gives its time without it. The vips command line writes
        intermediate files to disk. Sharp shrinks photos in a quick first pass when the reduction is
        four times or more, which applies to Elcito and Beach.
      </p>
      <p>
        The record has a fifth lane, a 48-megapixel crop of the beach photo. The chart leaves it out
        because it is not a separate photograph.
      </p>
      <a href={RACE_RECORD.href}>Read the full record&nbsp;→</a>
    </div>
  );
}

function Originals() {
  return (
    <div className="fx-copy">
      <p>
        One thread each, 12-megapixel inputs, on GitHub-hosted machines. Above 1 the Rust port is
        slower than its C or C++ original built with SIMD.
      </p>
      <div className="fx-table-wrap fx-flush">
        <table className="mono-table">
          <thead>
            <tr>
              <th scope="col">Operation</th>
              <th scope="col">Linux x86-64</th>
              <th scope="col">macOS ARM64</th>
            </tr>
          </thead>
          <tbody>
            {SPEED.map((row) => (
              <tr key={row.operation}>
                <th scope="row">{row.operation}</th>
                <td>{row.x86}</td>
                <td>{row.arm}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p>
        Across {SPEED_SUMMARY.cells} measurements on {SPEED_SUMMARY.machines} platforms the range is{" "}
        {SPEED_SUMMARY.min}× to {SPEED_SUMMARY.max}×, and {SPEED_SUMMARY.countAtOrBelow} are at or
        below {SPEED_SUMMARY.atOrBelow}×.
      </p>
      <a href={SPEED_RECORD.href}>Read the full record&nbsp;→</a>
    </div>
  );
}

export function Race() {
  const [selected, setSelected] = useState(RACE[0]!.id);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const photo = RACE.find(({ id }) => id === selected)!;
  const [own, sharp] = photo.entries;
  const close = () => {
    setDialog(null);
  };
  const button = (id: Dialog, label: string) => (
    <button
      type="button"
      className={monoGhostButton}
      onClick={() => {
        setDialog(id);
      }}
    >
      {label}
    </button>
  );
  return (
    <>
      <MonoRaceChart
        title={`${photo.megapixels}-megapixel JPEG to a 1600-pixel AVIF`}
        description={
          <>
            Wall time relative to Ferrisma’s {(own.wallSeconds * 1000).toFixed(0)} ms, at matched
            visual quality. Without process start-up, Sharp takes{" "}
            {(sharp.inProcessMs! / own.inProcessMs!).toFixed(2)}×. Ferrisma peaked at{" "}
            {own.peakMiB.toFixed(0)} MiB of memory, Sharp at {sharp.peakMiB.toFixed(0)} MiB.
          </>
        }
        ariaLabel={`Relative time for the ${photo.label} photo, lower is faster`}
        rows={photo.entries.map((entry) => ({
          id: entry.tool,
          label: entry.tool,
          sub: HOW[entry.tool] ?? "Rust command line",
          value: entry.wallSeconds / own.wallSeconds,
          own: entry === own,
        }))}
        controls={
          <MonoSegmented
            label="Photograph"
            value={selected}
            onChange={setSelected}
            options={RACE.map(({ id, label }) => ({ value: id, label }))}
          />
        }
        actions={
          <>
            {button("figures", "All figures")}
            {button("method", "How this was measured")}
            {button("originals", "Rust ports against C")}
            <a className={monoGhostButton} href={path("vs-sharp")}>
              Batch &amp; feature comparison
            </a>
          </>
        }
        reportLink={<a href={RACE_RECORD.href}>Benchmark record&nbsp;→</a>}
      />
      <MonoModal
        open={dialog === "figures"}
        title="Large photos to AVIF"
        subtitle={`${RACE_RECORD.versions}, on ${RACE_RECORD.host} that was also running other work.`}
        onClose={close}
      >
        <Figures />
      </MonoModal>
      <MonoModal
        open={dialog === "method"}
        title="How this was measured"
        subtitle={RACE_RECORD.title}
        onClose={close}
      >
        <Method />
      </MonoModal>
      <MonoModal
        open={dialog === "originals"}
        title="The Rust ports against their originals"
        subtitle={SPEED_RECORD.title}
        onClose={close}
      >
        <Originals />
      </MonoModal>
    </>
  );
}
