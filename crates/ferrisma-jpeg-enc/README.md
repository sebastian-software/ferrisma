# ferrisma-jpeg-enc

Ferrisma-owned pure-Rust ITU-T.81 / JFIF 1.01 still JPEG encoder, decided in [ADR-0053](../../docs/adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md).

## Scope

- Clean-room pure-Rust 8-bit lossy JPEG encoder (`MIT OR Apache-2.0`, sole runtime dependency `ferrisma-simd`, zero inline assembly).
- MCU-strip intake (`8` rows for `4:4:4`/`4:2:2`, `16` rows for `4:2:0`) converting directly into quantized `i16` DCT blocks without materializing a full-frame RGB/RGBA pixel buffer.
- `Baseline` (`SOF0`, default for maximum legacy compatibility) and `Progressive` (`SOF2`, 10-scan universal script) output modes, both using 2-pass optimal 16-bit-limited canonical Huffman coding (ITU-T.81 Annex K.2).
- `Yuv420`, `Yuv422`, and `Yuv444` chroma subsampling with zero-bias centered box filtering and edge replication.
- Explicit alpha refusal on RGBA intake when any pixel has `a < 255` (no silent compositing).
- `APP0` JFIF 1.01, `APP1` EXIF (`Exif\0\0`) and XMP (`http://ns.adobe.com/xap/1.0/\0`), chunked `APP2` ICC (`ICC_PROFILE\0`), and incremental `max_output_bytes` enforcement.
- Runtime-dispatched `core::arch` SIMD (`NEON` on AArch64; `SSE2`/`AVX2` on x86-64 via `ferrisma-simd`), bit-identical to the scalar reference.
