# JPEG XL files that test linear rows (2026-12-23)

Inputs for the linear-row path of ADR-0021 (amendment of 2026-12-23), 64x48
pixels each. They are synthetic, and written by this repository's own encoder
port, not by the original `cjxl`: they are decoder inputs, not byte references.

- `extended-d16.jxl`: XYB, 16-bit header, `f32` input with highlights of up to
  2.5 (sRGB-encoded) and colors outside the sRGB gamut, so that the decoder
  emits samples beyond `[0, 1]`.
- `low-alpha-d12.jxl`: XYB with straight alpha, 12-bit header; two thirds of
  the 8x8 blocks have alpha codes 0 to 15 of 4095, the others are opaque.
- `hidden-add.jxl`: three full-canvas XYB layers of an 8-bit image, of which
  only the last is visible: `REPLACE`, `ADD` (hidden) and `REPLACE`. libjxl
  cannot decode it to linear samples.

```sh
cargo test -p ferrisma-jxl-decoder --lib write_linear_fixtures -- --ignored
```

writes them again (`write_linear_fixtures` in
`crates/ferrisma-jxl-decoder/src/lib.rs`).

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `extended-d16.jxl` | 3,442 | `9f74044d3b2ebc619df5968c4a39b9ec19a21c89a526142e9afec6c92e912711` |
| `hidden-add.jxl` | 8,242 | `e662110ef701302cd22082f5ba80ded90395690c57b90c01334d7c76415b0758` |
| `low-alpha-d12.jxl` | 5,497 | `9f28c5afbe51316373cace93160dba9c5caa241304642ba237d69b85fbe46247` |
