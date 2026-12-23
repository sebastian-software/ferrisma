import { HIGHLIGHTED } from "../foundry.generated";
import type { SampleName } from "../samples";

/** A Rust sample, highlighted at build time by scripts/foundry-data.ts. */
export function Code({ sample }: { sample: SampleName }) {
  return (
    <pre className="fx-code" tabIndex={0}>
      <code dangerouslySetInnerHTML={{ __html: HIGHLIGHTED[sample] }} />
    </pre>
  );
}
