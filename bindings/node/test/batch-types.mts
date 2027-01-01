import {
  transcodeBatch,
  runRecipeBatch,
  type BatchItemError,
  type ErrorKind,
  type RecipeOptions,
  type TranscodeOutput,
} from "ferrisma";

async function checkTranscodeBatch(inputs: Buffer[]): Promise<Buffer[]> {
  const { items, failed } = await transcodeBatch(inputs, { format: "webp" });
  const count: number = failed;
  // @ts-expect-error An item can be a failed input, so it may have no data.
  items[0].data;
  const failures: BatchItemError[] = items.flatMap((item) => (item.error ? [item.error] : []));
  const kinds: ErrorKind[] = failures.map(({ kind }) => kind);
  const outputs: TranscodeOutput[] = items.flatMap((item) => (item.error ? [] : [item]));
  return outputs.map(({ data }) => data);
}

async function checkRecipeBatch(inputs: Buffer[], recipe: RecipeOptions): Promise<number> {
  const { items, failed } = await runRecipeBatch(inputs, recipe);
  // @ts-expect-error An item can be a failed input, so it may have no targets.
  items[0].targets;
  const [first] = items;
  return first.error ? failed : first.targets.length;
}
