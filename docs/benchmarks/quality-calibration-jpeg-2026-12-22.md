# SSIMULACRA 2 JPEG Quality Calibration (2026-12-22)

Measured with `scripts/calibrate-quality.py --jpeg-only` using Ferrisma's release `ferrisma-jpeg-enc` encoder (`ferrisma --features cli`, Baseline `SOF0`, 2-pass optimal Huffman) and the independent `scripts/bench/quality-match` (`zune-jpeg` decoder + `ssimulacra2 0.5.1`) harness, per [ADR-0045](../adr/0045-recipe-api.md) Decisions 5 and 6 and [ADR-0053](../adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md).

## Provenance

- **Base commit:** `3caef9d2`
- **Toolchain:** `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`, release builds of `ferrisma --features cli` and `scripts/bench/quality-match`, scoring with `ssimulacra2 0.5.1`.
- **Host:** `Darwin arm64` (deterministic encoder byte sizes and SSIMULACRA 2 scores; no wall-clock timings claimed).
- **Raw data:** [`quality-calibration-jpeg-2026-12-22.json`](quality-calibration-jpeg-2026-12-22.json) (612 encodes across 9 corpus images in 5 classes, identical corpus and density protocol to [`quality-calibration-2026-12-08.md`](quality-calibration-2026-12-08.md)).
- **Reproduction:**
  ```sh
  cargo build --release -p ferrisma --features cli --bin ferrisma
  cargo build --release --manifest-path scripts/bench/quality-match/Cargo.toml
  python3 scripts/calibrate-quality.py --jpeg-only
  ```

## Corpus (9 images, 5 classes, 768×512)

| ID | Class | Description | Source |
| --- | --- | --- | --- |
| `kodim03` | `photo` | Kodak 03 (Hats) | `libavif tests/data/kodim03_yuv420_8bpc.y4m` |
| `kodim23` | `photo` | Kodak 23 (Parrots) | `libavif tests/data/kodim23_yuv420_8bpc.y4m` |
| `paris` | `photo` | Paris street | `libavif tests/data/paris_icc_exif_xmp_at_end.png` |
| `dog` | `skin` | Warm organic texture (Dog) | `libavif tests/data/dog_exif_extended_xmp_icc.jpg` |
| `warm-portrait` | `skin` | Studio skin-tone shading | `deterministic procedural generator` |
| `instrument` | `graphics` | Ferrisma instrument render | `homepage/public/ferrisma-instrument.webp` |
| `vector-ui` | `graphics` | Flat vector UI & charts | `deterministic procedural generator` |
| `typography` | `text` | Light & dark UI typography | `deterministic procedural generator` |
| `sky-gradient` | `gradients` | Twilight sky & studio gradient | `deterministic procedural generator` |

## 1× Calibration Summary (median IJG quality to reach SSIMULACRA 2 target)

| Band (Target SSIMULACRA 2) | JPEG 4:2:0 (`q`, Baseline) | JPEG 4:4:4 (`q`, Baseline) |
| --- | --- | --- |
| `low` (60) | **42.62** (spread 22.57–72.49) | **36.91** (spread 25.82–45.81) |
| `medium` (75) | **71.13** (spread 59.27–92.37) | **67.03** (spread 53.98–73.61) |
| `high` (85) | **88.94** (spread 80.23–91.96) | **86.52** (spread 75.37–88.67) |

## Per-class median IJG quality at Low (60), Medium (75), and High (85)

| Class | JPEG 4:2:0 (60 / 75 / 85) | JPEG 4:4:4 (60 / 75 / 85) |
| --- | --- | --- |
| `photo` | 42.62 / 71.13 / 88.94 | 37.21 / 65.33 / 84.56 |
| `skin` | 40.75 / 73.67 / 90.32 | 35.69 / 68.81 / 86.85 |
| `graphics` | 32.74 / 75.04 / 90.27 | 25.82 / 60.65 / 86.86 |
| `text` | 72.49 / 92.37 / - | 45.81 / 73.61 / 88.67 |
| `gradients` | 43.83 / 65.52 / 84.23 | 42.89 / 64.45 / 81.99 |

## Density Calibration: Quality as Displayed (1× = 256×170, 2× = 512×340, 3× = 768×510)

Candidates at 2× and 3× are decoded and downscaled back to the 1× displayed size with linear-light Lanczos3 before scoring SSIMULACRA 2 against the 1× reference.

| Encoder | Band (Target S2) | 1× knob (median B) | 2× knob (median B, vs 1×, savings vs naive 2×) | 3× knob (median B, vs 1×, savings vs naive 3×) |
| --- | --- | --- | --- | --- |
| `jpeg_420` | `low` (60) | 40.71 (8285 B) | 18.23 (11297 B, 1.364×, -32.7%) | 12.86 (15055 B, 1.817×, -45.2%) |
| `jpeg_420` | `medium` (75) | 74.61 (10835 B) | 32.78 (13756 B, 1.27×, -46.4%) | 24.18 (21650 B, 1.998×, -53.2%) |
| `jpeg_420` | `high` (85) | 91.9 (17292 B) | 63.15 (21106 B, 1.221×, -56.1%) | 41.36 (27113 B, 1.568×, -70.8%) |
| `jpeg_444` | `low` (60) | 31.64 (8533 B) | 15.84 (12142 B, 1.423×, -35.4%) | 11.8 (16311 B, 1.912×, -45.7%) |
| `jpeg_444` | `medium` (75) | 66.73 (12150 B) | 26.39 (16170 B, 1.331×, -45.1%) | 18.83 (21668 B, 1.783×, -56.8%) |
| `jpeg_444` | `high` (85) | 85.67 (17462 B) | 51.82 (20838 B, 1.193×, -44.8%) | 34.06 (30094 B, 1.723×, -57.1%) |

## Calibrated Recipe `Quality` Table (JPEG)

```json
{
  "jpeg": {
    "low": {
      "1x": 43,
      "2x": 18,
      "3x": 13,
      "chroma": "420"
    },
    "medium": {
      "1x": 71,
      "2x": 33,
      "3x": 24,
      "chroma": "420"
    },
    "high": {
      "1x": 87,
      "2x": 52,
      "3x": 34,
      "chroma": "444"
    }
  }
}
```
