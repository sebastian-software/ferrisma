# Reproduce the responsive photos

From a Ferrisma checkout, run the following on Apple silicon or x86-64 GNU/Linux with stable Rust 1.99 or later.

```sh
cd homepage/recipe
cargo +stable run --locked --release
```

This standalone consumer uses the crates.io release pinned in Cargo.toml.
The first run writes six files to ../public/recipe. The second drops the
largest width and checks that all four remaining files match. Both assert
one decoder request. The page reads the recorded sizes, request counts and
buffer figures from ../app/recipe-runs.json. Two independent square crops demonstrate focus.

The source is a generated sRGB JPEG. Its adjacent JSON records the model,
prompt and SHA-256. Only assume sRGB for sources of known provenance.
The generator overwrites the demo outputs. To experiment with your own
file, use a scratch copy. Inspect the images and review the manifest when
changing the source, compiler, target, settings or Ferrisma version.
