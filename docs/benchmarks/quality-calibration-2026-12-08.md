# SSIMULACRA 2 Quality Calibration (2026-12-08)

Measured with `scripts/calibrate-quality.py` using Ferrisma's release encoders (`ferrisma --features cli`) and the independent `scripts/bench/quality-match` (`ssimulacra2 0.5.1`) harness, per [ADR-0045](../adr/0045-recipe-api.md) Decisions 5 and 6.

## Provenance

- **Commit:** recorded in commit `060b508a` (`feat(recipe): calibrate Quality scale with SSIMULACRA 2 across 5 classes and densities`, 2026-12-08), measured against parent tree `f633bac9` with the `scripts/bench/quality-match` decoder additions from `060b508a`.
- **Toolchain:** workspace pinned `rust-toolchain.toml` (`nightly-2026-09-07`, `rustc 1.100.0-nightly (5a2be9f5f 2026-09-06)`), release builds of `ferrisma --features cli` and `scripts/bench/quality-match`, scoring with `ssimulacra2 0.5.1`.
- **Host:** exact host hardware and OS version were not captured in the 2026-12-08 calibration output (the run records deterministic encoder byte sizes and SSIMULACRA 2 scores rather than wall-clock timings).
- **Raw data:** [`quality-calibration-2026-12-08.json`](quality-calibration-2026-12-08.json) (801 encodes across 9 corpus images in 5 classes).
- **Reproduction:** requires `python3`, `cwebp`, `dwebp`, and `ffmpeg` on `PATH` alongside the two release binaries:
  ```sh
  cargo build --release -p ferrisma --features cli --bin ferrisma
  cargo build --release --manifest-path scripts/bench/quality-match/Cargo.toml
  python3 scripts/calibrate-quality.py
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

## 1× Calibration Summary (median knob to reach SSIMULACRA 2 target)

| Band (Target SSIMULACRA 2) | AVIF 4:2:0 (`q`, speed 6) | AVIF 4:4:4 (`q`, speed 6) | WebP (`q`, method 4) | JPEG XL (`distance`) |
| --- | --- | --- | --- | --- |
| `low` (60) | **42.57** (spread 20.9–47.58) | **42.19** (spread 27.4–46.61) | **47.24** (spread 21.43–61.36) | **None** (spread None–None) |
| `medium` (75) | **50.05** (spread 22.46–61.09) | **56.17** (spread 27.82–59.69) | **78.17** (spread 43.93–87.27) | **2.33** (spread 2.19–2.83) |
| `high` (85) | **73.73** (spread 50.01–82.41) | **69.88** (spread 41.29–82.18) | **92.81** (spread 83.78–96.27) | **1.7** (spread 1.15–2.69) |

## Per-class median knob at Medium (SSIMULACRA 2 = 75) and High (SSIMULACRA 2 = 85)

| Class | AVIF 4:2:0 (75 / 85) | AVIF 4:4:4 (75 / 85) | WebP (75 / 85) | JPEG XL (75 / 85) |
| --- | --- | --- | --- | --- |
| `photo` | 59.11 / 82.07 | 57.63 / 81.29 | 83.18 / 92.81 | 2.58 / 1.35 |
| `skin` | 43.87 / 69.26 | 43.76 / 67.65 | 72.82 / 92.49 | 2.19 / 1.15 |
| `graphics` | 45.46 / 74.24 | 48.53 / 55.59 | 58.94 / 83.78 | - / 2.32 |
| `text` | 27.03 / 67.96 | - / 60.77 | 87.27 / - | - / 2.0 |
| `gradients` | 22.46 / 50.01 | - / 49.58 | 51.28 / 96.27 | - / - |

## Density Calibration: Quality as Displayed (1× = 256×170, 2× = 512×340, 3× = 768×510)

Candidates at 2× and 3× are decoded and downscaled back to the 1× displayed size with linear-light Lanczos3 before scoring SSIMULACRA 2 against the 1× reference.

| Encoder | Band (Target S2) | 1× knob (median B) | 2× knob (median B, vs 1×, savings vs naive 2×) | 3× knob (median B, vs 1×, savings vs naive 3×) |
| --- | --- | --- | --- | --- |
| `avif_420` | `low` (60) | 46.78 (3049 B) | 20.59 (4429 B, 1.453×, -47.5%) | None (None B, -×, --%) |
| `avif_420` | `medium` (75) | 58.33 (4965 B) | 37.54 (5476 B, 1.103×, -63.1%) | 21.38 (6017 B, 1.212×, -72.9%) |
| `avif_420` | `high` (85) | 78.1 (8501 B) | 53.08 (10999 B, 1.294×, -59.2%) | 42.27 (12641 B, 1.487×, -66.7%) |
| `webp` | `low` (60) | 44.68 (6597 B) | 67.75 (26141 B, 3.963×, --110.0%) | 20.82 (26330 B, 3.991×, --36.2%) |
| `webp` | `medium` (75) | 74.74 (8694 B) | 34.7 (11652 B, 1.34×, -27.6%) | 26.34 (11958 B, 1.375×, -53.5%) |
| `webp` | `high` (85) | 86.32 (4043 B) | 71.66 (18785 B, 4.646×, -41.3%) | 43.88 (20449 B, 5.058×, -63.5%) |
| `jxl` | `low` (60) | None (None B) | None (None B, -×, --%) | None (None B, -×, --%) |
| `jxl` | `medium` (75) | 2.56 (6546 B) | 2.26 (31533 B, 4.817×, --94.2%) | None (None B, -×, --%) |
| `jxl` | `high` (85) | 1.29 (10300 B) | 0.5 (60503 B, 5.874×, --132.8%) | 2.29 (53247 B, 5.17×, --12.8%) |

## Calibrated Recipe `Quality` Table

```json
{
  "avif": {
    "low": {
      "1x": 43,
      "2x": 21,
      "3x": 21,
      "chroma": "420",
      "speed": 6
    },
    "medium": {
      "1x": 50,
      "2x": 38,
      "3x": 21,
      "chroma": "420",
      "speed": 6
    },
    "high": {
      "1x": 70,
      "2x": 53,
      "3x": 42,
      "chroma": "444",
      "speed": 6
    },
    "lossless": {
      "1x": 100,
      "2x": 100,
      "3x": 100,
      "chroma": "444",
      "speed": 6
    }
  },
  "webp": {
    "low": {
      "1x": 47,
      "2x": 31,
      "3x": 23,
      "method": 4
    },
    "medium": {
      "1x": 78,
      "2x": 35,
      "3x": 26,
      "method": 4
    },
    "high": {
      "1x": 93,
      "2x": 72,
      "3x": 44,
      "method": 4
    },
    "lossless": {
      "level": 6
    }
  },
  "jxl": {
    "low": {
      "1x": 2.9,
      "2x": 2.9,
      "3x": 2.9
    },
    "medium": {
      "1x": 2.33,
      "2x": 2.78,
      "3x": 2.9
    },
    "high": {
      "1x": 1.7,
      "2x": 1.7,
      "3x": 2.29
    },
    "lossless": {
      "effort": 2
    }
  }
}
```
