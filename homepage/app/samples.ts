/*
 * The homepage's Rust samples as plain text. scripts/foundry-data.ts highlights
 * them at build time into app/foundry.generated.ts. scripts/recipe.test.ts holds
 * the two recipes to the recorded runs in app/recipe-runs.json, in this order.
 * Both follow homepage/recipe/src/main.rs, which writes the files.
 */
export const SAMPLES = {
  threeWidths: `let recipe = Recipe::new()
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
let outputs = engine.run(photo, &recipe)?;`,
  twoWidths: `let recipe = Recipe::new()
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
let outputs = engine.run(photo, &recipe)?;`,
  focusCenter: `let recipe = Recipe::new()
    .variant(
        Crop::aspect(1, 1)
            .focus(Focus::Center),
    )
    .widths([800])
    .formats([OutputFormat::WebP])
    .quality(Quality::High);`,
  focusPoint: `let recipe = Recipe::new()
    .variant(
        Crop::aspect(1, 1)
            .focus(Focus::Point {
                x: 0.84,
                y: 0.28,
            }),
    )
    .widths([800])
    .formats([OutputFormat::WebP])
    .quality(Quality::High);`,
  quality: `let recipe = Recipe::new()
    .variant(Crop::aspect(16, 9))
    .widths([480, 960, 1440])
    .formats([
        OutputFormat::WebP,
        OutputFormat::Avif,
    ])
    .quality(Quality::High);`,
} as const;

export type SampleName = keyof typeof SAMPLES;
