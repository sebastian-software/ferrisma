export interface Capabilities {
  version: string;
  arch: string;
  os: string;
  jpegRead: boolean;
  webpRead: boolean;
  webpWrite: boolean;
  jxlRead: boolean;
  jxlWrite: boolean;
  avifRead: boolean;
  avifWrite: boolean;
  icc: boolean;
}

export interface ImageMetadata {
  storedWidth: number;
  storedHeight: number;
  width: number;
  height: number;
  hasAlpha: boolean;
  hasIcc: boolean;
  hasCicp: boolean;
}

export interface SharpenOptions {
  sigma?: number;
  amount?: number;
  threshold?: number;
}

export interface TransformOptions {
  width?: number;
  height?: number;
  fit?: "inside" | "cover" | "fill";
  withoutEnlargement?: boolean;
  format: "webp" | "avif" | "jxl";
  profilePolicy?: "auto" | "strict" | "assume-srgb" | "rendered-icc";
  webpQuality?: number;
  webpMethod?: number;
  avifQuality?: number;
  avifSpeed?: number;
  avifChroma?: "420" | "444";
  avifDepth?: 8 | 10;
  jxlDistance?: number;
  inputFormat?: "jpeg" | "webp" | "avif" | "jxl";
  sharpen?: SharpenOptions;
  threads?: number;
}

export interface TranscodeOutput {
  data: Buffer;
  format: string;
  width: number;
  height: number;
  durationMs: number;
  peakManagedBytes: number;
}

/** The engine's error kinds, under the names the `ferrisma` command prints. */
export type ErrorKind =
  | "invalid-options"
  | "input-limit-exceeded"
  | "feature-disabled"
  | "malformed-input"
  | "unsupported-input"
  | "unsupported-color"
  | "resource-exhausted"
  | "output-limit-exceeded"
  | "cancelled"
  | "encode-failed"
  | "io"
  | "internal"
  /** A kind of a newer engine that this binding has no name for. */
  | "unknown";

export interface BatchItemError {
  /** The `code` of the error that `transcode` or `runRecipe` rejects with for this input. */
  code: "InvalidArg" | "GenericFailure";
  kind: ErrorKind;
  /** The message of that same error. It is meant for people and can change. */
  message: string;
}

/** Takes the place of the output of an input that failed. */
export interface FailedBatchItem {
  error: BatchItemError;
}

/** Either the output or the error of one input. Check `error` before you use the output. */
export type BatchItem<Output> = (Output & { error?: undefined }) | FailedBatchItem;

export interface BatchResult {
  /** One entry per input, in input order. */
  items: Array<BatchItem<TranscodeOutput>>;
  wallMs: number;
  /** Number of `items` with an `error`. */
  failed: number;
  peakManagedBytes: number;
  threads: number;
}

export interface RecipeVariant {
  aspect?: [number, number];
  widths: number[];
  formats: Array<"webp" | "avif" | "jxl">;
}

/** The engine refuses `webp*` or `avif*` options if no variant has that format. */
export interface RecipeOptions {
  variants: RecipeVariant[];
  profilePolicy?: "auto" | "strict" | "assume-srgb" | "rendered-icc";
  webpQuality?: number;
  webpMethod?: number;
  avifQuality?: number;
  avifSpeed?: number;
  avifChroma?: "420" | "444";
  avifDepth?: 8 | 10;
  inputFormat?: "jpeg" | "webp" | "avif" | "jxl";
  sharpen?: SharpenOptions;
}

export interface RecipeTarget {
  variantIndex: number;
  format: string;
  width: number;
  height: number;
  data: Buffer;
}

export interface RecipeResult {
  targets: RecipeTarget[];
  decoderRequests: number;
  resizeExecutions: number;
  sharedIntermediateReuses: number;
  peakManagedBytes: number;
  durationMs: number;
}

export interface RecipeBatchResult {
  /** One entry per input, in input order. */
  items: Array<BatchItem<RecipeResult>>;
  wallMs: number;
  /** Number of `items` with an `error`. */
  failed: number;
  totalThreads: number;
  parallel: number;
}

export function capabilities(): Capabilities;
export function inspect(input: Buffer, format?: string): ImageMetadata;
export function transcode(input: Buffer, options: TransformOptions): Promise<TranscodeOutput>;
/**
 * Resolves even if inputs fail, so check `failed` or each item's `error`.
 * Rejects if the options are wrong for every input.
 */
export function transcodeBatch(
  inputs: Buffer[],
  options: TransformOptions,
  threads?: number,
): Promise<BatchResult>;
export function runRecipe(
  input: Buffer,
  recipe: RecipeOptions,
  threads?: number,
): Promise<RecipeResult>;
/**
 * Resolves even if inputs fail, so check `failed` or each item's `error`.
 * Rejects if the options are wrong for every input.
 */
export function runRecipeBatch(
  inputs: Buffer[],
  recipe: RecipeOptions,
  threads?: number,
  parallel?: number,
): Promise<RecipeBatchResult>;
