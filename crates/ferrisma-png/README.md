# ferrisma-png

Ferrisma-owned streaming PNG (ISO/IEC 15948:2025, Third Edition) decoder and encoder, decided in [ADR-0050](../../docs/adr/0050-png-codec-and-input-output.md).

## Scope

- Full PNG container and chunk parser (pre-`IDAT` and post-`IDAT` chunks, strict CRC-32 validation via `crc32fast`, APNG `acTL` refusal, unknown critical vs ancillary classification, PNG 3rd Edition `cICP`/`cLLI`/`mDCV`, `iCCP`, `sRGB`, `gAMA`/`cHRM`, `eXIf`, `tEXt`/`iTXt`/`zTXt` with on-demand XMP extraction).
- Streaming `O(width)` non-interlaced row decoder with mandatory tail CRC and zlib/Adler-32 verification through `IEND`, plus Adam7 interlaced decoding with caller-budgeted full-frame allocation.
- Streaming `O(width)` row-by-row encoder supporting 8-bit and 16-bit RGB/RGBA/Gray/GrayAlpha, `sRGB` and HDR `cICP`+`cLLI`+`mDCV` output, incremental `max_output_bytes` enforcement, `fdeflate` (`Fastest`) and `zlib-rs` (levels `0..=9`) compression, and adaptive or fixed scanline filtering.
- Runtime-dispatched `core::arch` SIMD scanline filters (`NEON` on AArch64; `SSE2`/`SSSE3`/`AVX2` on x86-64 via `ferrisma-simd`), zero inline assembly, bit-identical to the scalar reference.
