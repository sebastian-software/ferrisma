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

export interface BatchResult {
  items: TranscodeOutput[];
  wallMs: number;
  failed: number;
  peakManagedBytes: number;
  threads: number;
}

export interface RecipeVariant {
  aspect?: [number, number];
  widths: number[];
  formats: Array<"webp" | "avif" | "jxl">;
}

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
  items: RecipeResult[];
  wallMs: number;
  totalThreads: number;
  parallel: number;
}

export function capabilities(): Capabilities;
export function inspect(input: Buffer, format?: string): ImageMetadata;
export function transcode(input: Buffer, options: TransformOptions): Promise<TranscodeOutput>;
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
export function runRecipeBatch(
  inputs: Buffer[],
  recipe: RecipeOptions,
  threads?: number,
  parallel?: number,
): Promise<RecipeBatchResult>;
