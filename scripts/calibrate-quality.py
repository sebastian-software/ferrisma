#!/usr/bin/env python3
"""SSIMULACRA 2 quality-scale calibration for Ferrisma's Recipe API (ADR-0045).

Measures Ferrisma's built-in AVIF, WebP, and JPEG XL encoders across five image
classes (photo, skin, graphics, text, gradients) and three display densities
(1x, 2x, 3x downscaled to displayed size in linear light) using the standalone
`scripts/bench/quality-match` SSIMULACRA 2 harness.

Usage:
    python3 scripts/calibrate-quality.py
    python3 scripts/calibrate-quality.py --export-homepage
"""
from __future__ import annotations

import argparse
import concurrent.futures
import datetime
import json
import math
import os
import platform
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
FERRISMA_BIN = ROOT / "target" / "release" / "ferrisma"
QM_BIN = ROOT / "scripts" / "bench" / "quality-match" / "target" / "release" / "ferrisma-quality-match"

# Empirically chosen SSIMULACRA 2 targets where AVIF, WebP, and JPEG XL
# all operate cleanly across real photography and UI/graphics (ADR-0045 D5):
#   - Low (60): compact web delivery, visibly compressed but usable
#   - Medium (75): balanced web delivery (matches classic WebP ~78 / AVIF ~56)
#   - High (85): excellent, artifacts not noticeable in-place (Cloudinary band)
TARGET_BANDS = {
    "low": 60.0,
    "medium": 75.0,
    "high": 85.0,
}

# Coarse-to-fine sweeps covering SSIMULACRA 2 ~40..96 for each encoder.
AVIF_420_SWEEP = [18, 28, 36, 44, 52, 60, 68, 76, 84, 92]
AVIF_444_SWEEP = [24, 34, 44, 52, 60, 68, 76, 84, 92]
WEBP_SWEEP = [20, 32, 44, 56, 68, 76, 82, 88, 93, 98]
JXL_SWEEP = [2.9, 2.5, 2.1, 1.7, 1.35, 1.0, 0.75, 0.5, 0.3, 0.15]
JPEG_420_SWEEP = [20, 32, 44, 56, 66, 74, 80, 86, 90, 94, 97]
JPEG_444_SWEEP = [24, 36, 48, 60, 70, 78, 84, 88, 92, 95, 98]

DENSITY_AVIF_SWEEP = [14, 22, 30, 38, 46, 54, 62, 72, 82]
DENSITY_WEBP_SWEEP = [12, 22, 34, 46, 58, 70, 80, 90]
DENSITY_JXL_SWEEP = [2.9, 2.5, 2.1, 1.7, 1.35, 1.0, 0.7, 0.45]
DENSITY_JPEG_420_SWEEP = [6, 10, 15, 22, 30, 40, 50, 62, 74, 84, 92, 97]
DENSITY_JPEG_444_SWEEP = [6, 10, 16, 24, 34, 46, 58, 70, 82, 90, 96]


# ---------------------------------------------------------------------------
# Pure-Python deterministic PNG writer & procedural corpus generators
# ---------------------------------------------------------------------------

def write_png_rgb(path: Path, width: int, height: int, rgb: bytes) -> None:
    """Write an 8-bit sRGB PNG without external Python dependencies."""
    assert len(rgb) == width * height * 3

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = bytearray()
    stride = width * 3
    for y in range(height):
        raw.append(0)
        raw.extend(rgb[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    png_bytes = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"sRGB", b"\x00")
        + chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(png_bytes)


def clamp_u8(v: float) -> int:
    if v <= 0.0:
        return 0
    if v >= 255.0:
        return 255
    return int(round(v))


def gen_sky_gradient(width: int, height: int) -> bytes:
    """Smooth twilight sky + studio radial glow (tests quantization banding)."""
    out = bytearray(width * height * 3)
    idx = 0
    for y in range(height):
        ny = y / max(height - 1, 1)
        for x in range(width):
            nx = x / max(width - 1, 1)
            # Multi-stop vertical twilight gradient.
            if ny < 0.55:
                t = ny / 0.55
                r = 18.0 + (78.0 - 18.0) * (t ** 1.3)
                g = 34.0 + (112.0 - 34.0) * (t ** 1.1)
                b = 82.0 + (168.0 - 82.0) * (t ** 0.9)
            else:
                t = (ny - 0.55) / 0.45
                r = 78.0 + (228.0 - 78.0) * (t ** 0.85)
                g = 112.0 + (152.0 - 112.0) * t
                b = 168.0 + (116.0 - 168.0) * (t ** 1.15)
            # Subtle warm sun radial glow + cool corner vignette.
            dx = (nx - 0.68) * 1.4
            dy = (ny - 0.62) * 1.2
            glow = math.exp(-(dx * dx + dy * dy) * 3.8)
            r += 58.0 * glow
            g += 36.0 * glow
            b += 14.0 * glow
            # Gentle horizontal tonal wave across lower third (water reflection).
            if ny > 0.72:
                wt = (ny - 0.72) / 0.28
                wave = math.sin(nx * 24.0 + ny * 90.0) * 4.0 * wt
                r = r * (1.0 - 0.35 * wt) + 28.0 * wt + wave
                g = g * (1.0 - 0.35 * wt) + 40.0 * wt + wave * 0.8
                b = b * (1.0 - 0.25 * wt) + 54.0 * wt + wave * 0.6
            out[idx] = clamp_u8(r)
            out[idx + 1] = clamp_u8(g)
            out[idx + 2] = clamp_u8(b)
            idx += 3
    return bytes(out)


def gen_warm_portrait(width: int, height: int) -> bytes:
    """Warm skin-tone shaded studio portrait study with subtle organic micro-texture."""
    out = bytearray(width * height * 3)
    idx = 0
    for y in range(height):
        ny = (y / max(height - 1, 1)) * 2.0 - 1.0
        for x in range(width):
            nx = (x / max(width - 1, 1)) * 2.0 - 1.0
            # Soft studio backdrop gradient.
            bg_r = 38.0 + 26.0 * (1.0 - abs(nx) * 0.6) * (1.0 - (ny + 1.0) * 0.25)
            bg_g = 42.0 + 24.0 * (1.0 - abs(nx) * 0.6) * (1.0 - (ny + 1.0) * 0.25)
            bg_b = 50.0 + 28.0 * (1.0 - abs(nx) * 0.5) * (1.0 - (ny + 1.0) * 0.25)

            # Elliptical head + shoulders in warm skin tones.
            hx = nx * 1.45
            hy = (ny + 0.08) * 1.15
            head_d = hx * hx + hy * hy
            sx = nx * 0.82
            sy = (ny - 0.95) * 1.1
            shoulder_d = sx * sx + sy * sy

            if head_d < 0.48 or shoulder_d < 0.62:
                # Compute smooth surface normal for Lambertian + subsurface warmth.
                if head_d < 0.48:
                    nz = math.sqrt(max(0.0, 0.48 - head_d)) / math.sqrt(0.48)
                    nx_n, ny_n = hx / 0.7, hy / 0.7
                else:
                    nz = math.sqrt(max(0.0, 0.62 - shoulder_d)) / math.sqrt(0.62)
                    nx_n, ny_n = sx / 0.8, sy / 0.8
                light = max(0.0, -0.35 * nx_n - 0.32 * ny_n + 0.88 * nz)
                rim = max(0.0, 0.75 * nx_n - 0.1 * ny_n + 0.35 * nz) ** 3 * 0.22
                # Subtle organic skin pore texture (deterministic hash-free trig mix).
                tex = (
                    math.sin(x * 0.73 + y * 0.29) * math.cos(x * 0.31 - y * 0.67) * 2.4
                    + math.sin(x * 1.9 + y * 1.7) * 1.1
                )
                # Subtle cheek blush & warm midtones.
                cheek = math.exp(-((hx - 0.22) ** 2 + (hy - 0.08) ** 2) * 14.0) + math.exp(
                    -((hx + 0.22) ** 2 + (hy - 0.08) ** 2) * 14.0
                )
                tone = 0.24 + 0.76 * (light ** 0.85) + rim
                r = (224.0 * tone + 18.0 * cheek) + tex
                g = (172.0 * (tone ** 1.04) - 6.0 * cheek) + tex * 0.8
                b = (142.0 * (tone ** 1.12) - 8.0 * cheek) + tex * 0.6
                # Soft anti-aliased silhouette edge.
                edge = min(head_d / 0.48, shoulder_d / 0.62)
                alpha = max(0.0, min(1.0, (1.0 - edge) * 24.0))
                r = bg_r * (1.0 - alpha) + r * alpha
                g = bg_g * (1.0 - alpha) + g * alpha
                b = bg_b * (1.0 - alpha) + b * alpha
            else:
                r, g, b = bg_r, bg_g, bg_b

            out[idx] = clamp_u8(r)
            out[idx + 1] = clamp_u8(g)
            out[idx + 2] = clamp_u8(b)
            idx += 3
    return bytes(out)


def gen_vector_ui(width: int, height: int) -> bytes:
    """Crisp flat graphics, thin strokes, charts, and saturated edges (tests 4:2:0 bleed)."""
    out = bytearray(width * height * 3)
    # Fill light paper background.
    for i in range(0, len(out), 3):
        out[i] = 247
        out[i + 1] = 246
        out[i + 2] = 242

    def put(x: int, y: int, r: int, g: int, b: int) -> None:
        if 0 <= x < width and 0 <= y < height:
            o = (y * width + x) * 3
            out[o] = r
            out[o + 1] = g
            out[o + 2] = b

    def fill_rect(x0: int, y0: int, w: int, h: int, color: tuple[int, int, int]) -> None:
        r, g, b = color
        for y in range(max(0, y0), min(height, y0 + h)):
            row = y * width * 3
            for x in range(max(0, x0), min(width, x0 + w)):
                o = row + x * 3
                out[o] = r
                out[o + 1] = g
                out[o + 2] = b

    def stroke_rect(x0: int, y0: int, w: int, h: int, t: int, color: tuple[int, int, int]) -> None:
        fill_rect(x0, y0, w, t, color)
        fill_rect(x0, y0 + h - t, w, t, color)
        fill_rect(x0, y0, t, h, color)
        fill_rect(x0 + w - t, y0, t, h, color)

    # Top header bar + saturated status badges.
    fill_rect(0, 0, width, 56, (22, 28, 38))
    fill_rect(24, 16, 120, 24, (226, 62, 54))
    fill_rect(160, 16, 110, 24, (36, 162, 112))
    fill_rect(286, 16, 110, 24, (42, 118, 224))
    fill_rect(412, 16, 110, 24, (238, 174, 34))

    # Left card: crisp bar chart + thin grid lines.
    fill_rect(28, 84, 344, 396, (255, 255, 255))
    stroke_rect(28, 84, 344, 396, 2, (206, 210, 218))
    for gy in range(132, 440, 44):
        fill_rect(52, gy, 296, 1, (224, 228, 234))
    bars = [
        (72, 220, (218, 48, 42)),
        (124, 285, (38, 108, 214)),
        (176, 168, (28, 158, 102)),
        (228, 312, (232, 146, 24)),
        (280, 248, (132, 66, 204)),
    ]
    for bx, bh, color in bars:
        fill_rect(bx, 440 - bh, 34, bh, color)

    # Right top card: concentric circles + diagonal anti-aliased strokes.
    fill_rect(396, 84, 344, 194, (24, 30, 42))
    stroke_rect(396, 84, 344, 194, 2, (74, 88, 112))
    cx, cy = 492, 181
    for y in range(96, 268):
        for x in range(408, 576):
            d = math.hypot(x - cx, y - cy)
            if abs(d - 70.0) < 2.2:
                put(x, y, 242, 72, 64)
            elif abs(d - 50.0) < 2.2:
                put(x, y, 54, 198, 232)
            elif abs(d - 30.0) < 2.2:
                put(x, y, 245, 202, 58)
            elif d < 12.0:
                put(x, y, 245, 247, 250)

    # Diagonal color swatches & thin 1px stripes (harsh chroma test).
    for i in range(14):
        fill_rect(596, 102 + i * 11, 124, 3, (230, 44, 44) if i % 2 == 0 else (48, 178, 240))

    # Right bottom card: fine checkerboard + high-contrast color matrix.
    fill_rect(396, 298, 344, 182, (255, 255, 255))
    stroke_rect(396, 298, 344, 182, 2, (206, 210, 218))
    for cy_i in range(8):
        for cx_i in range(16):
            c = (28, 32, 38) if (cx_i + cy_i) % 2 == 0 else (240, 242, 246)
            fill_rect(414 + cx_i * 10, 316 + cy_i * 10, 10, 10, c)
    swatches = [
        (228, 36, 36),
        (36, 178, 72),
        (32, 92, 224),
        (240, 184, 24),
        (196, 48, 168),
        (24, 186, 198),
    ]
    for idx, col in enumerate(swatches):
        fill_rect(414 + idx * 52, 412, 44, 48, col)

    return bytes(out)


# Clean 5x7 uppercase + digit + punctuation bitmap glyphs for crisp typography test.
FONT_5X7: dict[str, tuple[str, ...]] = {
    "A": ("01110", "10001", "10001", "11111", "10001", "10001", "10001"),
    "B": ("11110", "10001", "10001", "11110", "10001", "10001", "11110"),
    "C": ("01110", "10001", "10000", "10000", "10000", "10001", "01110"),
    "D": ("11100", "10010", "10001", "10001", "10001", "10010", "11100"),
    "E": ("11111", "10000", "10000", "11110", "10000", "10000", "11111"),
    "F": ("11111", "10000", "10000", "11110", "10000", "10000", "10000"),
    "G": ("01110", "10001", "10000", "10111", "10001", "10001", "01110"),
    "H": ("10001", "10001", "10001", "11111", "10001", "10001", "10001"),
    "I": ("01110", "00100", "00100", "00100", "00100", "00100", "01110"),
    "J": ("00111", "00010", "00010", "00010", "10010", "10010", "01100"),
    "K": ("10001", "10010", "10100", "11000", "10100", "10010", "10001"),
    "L": ("10000", "10000", "10000", "10000", "10000", "10000", "11111"),
    "M": ("10001", "11011", "10101", "10101", "10001", "10001", "10001"),
    "N": ("10001", "11001", "10101", "10011", "10001", "10001", "10001"),
    "O": ("01110", "10001", "10001", "10001", "10001", "10001", "01110"),
    "P": ("11110", "10001", "10001", "11110", "10000", "10000", "10000"),
    "Q": ("01110", "10001", "10001", "10001", "10101", "10010", "01101"),
    "R": ("11110", "10001", "10001", "11110", "10100", "10010", "10001"),
    "S": ("01111", "10000", "10000", "01110", "00001", "00001", "11110"),
    "T": ("11111", "00100", "00100", "00100", "00100", "00100", "00100"),
    "U": ("10001", "10001", "10001", "10001", "10001", "10001", "01110"),
    "V": ("10001", "10001", "10001", "10001", "10001", "01010", "00100"),
    "W": ("10001", "10001", "10001", "10101", "10101", "11011", "10001"),
    "X": ("10001", "10001", "01010", "00100", "01010", "10001", "10001"),
    "Y": ("10001", "10001", "01010", "00100", "00100", "00100", "00100"),
    "Z": ("11111", "00001", "00010", "00100", "01000", "10000", "11111"),
    "0": ("01110", "10011", "10101", "10101", "11001", "10001", "01110"),
    "1": ("00100", "01100", "00100", "00100", "00100", "00100", "01110"),
    "2": ("01110", "10001", "00001", "00110", "01000", "10000", "11111"),
    "3": ("11110", "00001", "00001", "01110", "00001", "00001", "11110"),
    "4": ("00010", "00110", "01010", "10010", "11111", "00010", "00010"),
    "5": ("11111", "10000", "11110", "00001", "00001", "10001", "01110"),
    "6": ("01110", "10000", "11110", "10001", "10001", "10001", "01110"),
    "7": ("11111", "00001", "00010", "00100", "01000", "01000", "01000"),
    "8": ("01110", "10001", "10001", "01110", "10001", "10001", "01110"),
    "9": ("01110", "10001", "10001", "01111", "00001", "00001", "01110"),
    ":": ("00000", "00100", "00100", "00000", "00100", "00100", "00000"),
    ".": ("00000", "00000", "00000", "00000", "00000", "01100", "01100"),
    "-": ("00000", "00000", "00000", "11111", "00000", "00000", "00000"),
    "/": ("00001", "00010", "00010", "00100", "01000", "01000", "10000"),
    " ": ("00000", "00000", "00000", "00000", "00000", "00000", "00000"),
}


def gen_typography(width: int, height: int) -> bytes:
    """High-contrast document + dark-mode code typography (tests ringing & chroma bleed)."""
    out = bytearray(width * height * 3)

    def fill_rect(x0: int, y0: int, w: int, h: int, color: tuple[int, int, int]) -> None:
        r, g, b = color
        for y in range(max(0, y0), min(height, y0 + h)):
            row = y * width * 3
            for x in range(max(0, x0), min(width, x0 + w)):
                o = row + x * 3
                out[o] = r
                out[o + 1] = g
                out[o + 2] = b

    def draw_text(x0: int, y0: int, text: str, scale: int, color: tuple[int, int, int]) -> None:
        cx = x0
        for ch in text.upper():
            glyph = FONT_5X7.get(ch, FONT_5X7[" "])
            for gy, row in enumerate(glyph):
                for gx, bit in enumerate(row):
                    if bit == "1":
                        fill_rect(cx + gx * scale, y0 + gy * scale, scale, scale, color)
            cx += 6 * scale

    # Top half: light editorial paper with dark & crimson text.
    fill_rect(0, 0, width, height // 2, (250, 249, 245))
    draw_text(32, 26, "FERRISMA QUALITY SCALE", 4, (20, 24, 30))
    draw_text(32, 70, "SSIMULACRA 2 CALIBRATION SPECIMEN", 2, (198, 38, 34))
    draw_text(32, 102, "ONE SCALE ACROSS AVIF WEBP AND JPEG XL", 2, (46, 54, 66))
    draw_text(32, 134, "SHARP RED TEXT EXPOSES 4:2:0 CHROMA SUBSAMPLING", 2, (204, 32, 32))
    draw_text(32, 166, "FINE 1PX STROKES TEST RINGING AND MOSQUITO NOISE", 2, (34, 40, 48))
    draw_text(32, 198, "0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZ - / : .", 2, (24, 92, 192))
    draw_text(32, 226, "SMALL BODY TEXT AT 1X SCALE: AVIF 65 / WEBP 82 / JXL 0.80", 1, (38, 42, 48))

    # Bottom half: dark terminal panel with cyan, green, amber, and white text.
    y_mid = height // 2
    fill_rect(0, y_mid, width, height - y_mid, (18, 22, 30))
    fill_rect(0, y_mid, width, 2, (62, 74, 94))
    draw_text(32, y_mid + 24, "RECIPE::NEW() - SINGLE DECODE", 3, (238, 242, 248))
    draw_text(32, y_mid + 64, "LAYOUT::CSS(480).DENSITIES([1, 2, 3])", 2, (86, 208, 242))
    draw_text(32, y_mid + 96, "QUALITY::HIGH  TARGET SSIMULACRA2 70", 2, (98, 218, 138))
    draw_text(32, y_mid + 128, "QUALITY::MEDIUM TARGET SSIMULACRA2 50", 2, (244, 196, 78))
    draw_text(32, y_mid + 160, "QUALITY::LOW    TARGET SSIMULACRA2 30", 2, (242, 104, 94))
    draw_text(32, y_mid + 196, "DECODER_REQUESTS=1  BIT-IDENTICAL TO SEPARATE RUNS", 2, (214, 220, 232))
    draw_text(32, y_mid + 226, "1X 2X 3X DISPLAY DENSITY CALIBRATION - ZERO UNSAFE ENGINE", 1, (168, 180, 202))

    return bytes(out)


# ---------------------------------------------------------------------------
# Subprocess helpers
# ---------------------------------------------------------------------------

def run(cmd: list[str]) -> str:
    res = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"command failed ({res.returncode}): {cmd}\nstderr: {res.stderr}")
    return res.stdout


def png_to_lossless_webp(png_path: Path, webp_path: Path) -> None:
    run(["cwebp", "-quiet", "-lossless", "-z", "6", str(png_path), "-o", str(webp_path)])


def webp_to_png(webp_path: Path, png_path: Path) -> None:
    run(["dwebp", "-quiet", str(webp_path), "-o", str(png_path)])


def decode_candidate_to_scorable(
    encoded_path: Path, fmt: str, width: int, height: int, scratch_dir: Path, tag: str
) -> Path:
    """Return a path that `ferrisma-quality-match` can decode natively (.avif, .jpg, or .png)."""
    if fmt in ("avif", "jpeg"):
        return encoded_path
    if fmt == "webp":
        png_path = scratch_dir / f"{tag}.png"
        webp_to_png(encoded_path, png_path)
        return png_path
    if fmt == "jxl":
        # Decode JXL via Ferrisma into 100% lossless WebP, then PNG via dwebp.
        tmp_webp = scratch_dir / f"{tag}.dec.webp"
        png_path = scratch_dir / f"{tag}.png"
        run([
            str(FERRISMA_BIN),
            str(encoded_path),
            str(tmp_webp),
            str(width),
            str(height),
            "--assume-srgb",
            "--webp-lossless",
            "--webp-level=0",
            "--transform-threads=1",
            "--encoder-threads=1",
        ])
        webp_to_png(tmp_webp, png_path)
        tmp_webp.unlink(missing_ok=True)
        return png_path
    raise ValueError(f"unknown format: {fmt}")


def score_file(ref_path: Path, candidate_path: Path) -> float:
    out = run([str(QM_BIN), "score", str(ref_path), str(candidate_path)])
    line = out.strip().splitlines()[-1]
    parts = line.split("\t")
    return float(parts[2])


def build_corpus(work_dir: Path) -> list[dict[str, Any]]:
    """Materialize the 9-image, 5-class calibration corpus at 768x512."""
    corpus_dir = work_dir / "corpus"
    corpus_dir.mkdir(parents=True, exist_ok=True)
    w, h = 768, 512

    entries: list[dict[str, Any]] = []

    def add_entry(cid: str, cls: str, label: str, source_note: str, png_path: Path) -> None:
        webp_path = corpus_dir / f"{cid}.input.webp"
        ref_path = corpus_dir / f"{cid}.ref"
        png_to_lossless_webp(png_path, webp_path)
        run([str(QM_BIN), "ref", str(png_path), str(w), str(h), str(ref_path)])
        entries.append({
            "id": cid,
            "class": cls,
            "label": label,
            "source": source_note,
            "width": w,
            "height": h,
            "png": png_path,
            "input_webp": webp_path,
            "ref": ref_path,
        })

    # 1. Real Kodak photographs from committed libavif upstream test data.
    avif_data = ROOT / "codecs" / "libavif-rs" / "upstream" / "libavif" / "tests" / "data"
    for cid, y4m_name, label in [
        ("kodim03", "kodim03_yuv420_8bpc.y4m", "Kodak 03 (Hats)"),
        ("kodim23", "kodim23_yuv420_8bpc.y4m", "Kodak 23 (Parrots)"),
    ]:
        png_path = corpus_dir / f"{cid}.png"
        run([str(QM_BIN), "topng", str(avif_data / y4m_name), str(png_path)])
        add_entry(cid, "photo", label, f"libavif tests/data/{y4m_name}", png_path)

    # 2. Real Paris street photograph (resized cleanly to 768x512 via linear-light Lanczos3).
    paris_ref = corpus_dir / "paris.tmp.ref"
    paris_png = corpus_dir / "paris.png"
    run([str(QM_BIN), "ref", str(avif_data / "paris_icc_exif_xmp_at_end.png"), str(w), str(h), str(paris_ref)])
    run([str(QM_BIN), "topng", str(paris_ref), str(paris_png)])
    add_entry("paris", "photo", "Paris street", "libavif tests/data/paris_icc_exif_xmp_at_end.png", paris_png)

    # 3. Skin / warm organic textures: real dog photo + procedural studio skin-tone study.
    dog_ref = corpus_dir / "dog.tmp.ref"
    dog_png = corpus_dir / "dog.png"
    run([str(QM_BIN), "ref", str(avif_data / "dog_exif_extended_xmp_icc.jpg"), str(w), str(h), str(dog_ref)])
    run([str(QM_BIN), "topng", str(dog_ref), str(dog_png)])
    add_entry("dog", "skin", "Warm organic texture (Dog)", "libavif tests/data/dog_exif_extended_xmp_icc.jpg", dog_png)

    portrait_png = corpus_dir / "warm-portrait.png"
    write_png_rgb(portrait_png, w, h, gen_warm_portrait(w, h))
    add_entry("warm-portrait", "skin", "Studio skin-tone shading", "deterministic procedural generator", portrait_png)

    # 4. Graphics: Ferrisma editorial 3D instrument (flattened over warm paper #f9f8f5) + crisp procedural UI/vector artwork.
    inst_raw_png = corpus_dir / "instrument.raw.png"
    inst_ref = corpus_dir / "instrument.tmp.ref"
    inst_png = corpus_dir / "instrument.png"
    run([
        "ffmpeg",
        "-y",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        "color=c=0xf9f8f5:s=16x16",
        "-i",
        str(ROOT / "homepage" / "public" / "ferrisma-instrument.webp"),
        "-filter_complex",
        "[0][1]scale2ref[bg][fg];[bg][fg]overlay=shortest=1,format=rgb24",
        "-frames:v",
        "1",
        str(inst_raw_png),
    ])
    run([str(QM_BIN), "ref", str(inst_raw_png), str(w), str(h), str(inst_ref)])
    run([str(QM_BIN), "topng", str(inst_ref), str(inst_png)])
    add_entry("instrument", "graphics", "Ferrisma instrument render", "homepage/public/ferrisma-instrument.webp", inst_png)

    ui_png = corpus_dir / "vector-ui.png"
    write_png_rgb(ui_png, w, h, gen_vector_ui(w, h))
    add_entry("vector-ui", "graphics", "Flat vector UI & charts", "deterministic procedural generator", ui_png)

    # 5. Text: high-contrast light/dark typography specimen.
    text_png = corpus_dir / "typography.png"
    write_png_rgb(text_png, w, h, gen_typography(w, h))
    add_entry("typography", "text", "Light & dark UI typography", "deterministic procedural generator", text_png)

    # 6. Gradients: twilight sky + radial glow + water reflection.
    grad_png = corpus_dir / "sky-gradient.png"
    write_png_rgb(grad_png, w, h, gen_sky_gradient(w, h))
    add_entry("sky-gradient", "gradients", "Twilight sky & studio gradient", "deterministic procedural generator", grad_png)

    return entries


def encode_and_score_task(task: dict[str, Any]) -> dict[str, Any]:
    """Encode one (image, format, knob) point through Ferrisma and score with SSIMULACRA 2."""
    out_path: Path = task["out_path"]
    width: int = task["width"]
    height: int = task["height"]
    fmt: str = task["format"]
    cmd = [
        str(FERRISMA_BIN),
        str(task["input_webp"]),
        str(out_path),
        str(width),
        str(height),
        "--assume-srgb",
        "--transform-threads=1",
        "--encoder-threads=1",
    ] + task["flags"]
    run(cmd)
    nbytes = out_path.stat().st_size
    scorable = decode_candidate_to_scorable(
        out_path, fmt, width, height, task["scratch_dir"], task["tag"]
    )
    if task.get("downscale_to"):
        dw, dh = task["downscale_to"]
        down_ref = task["scratch_dir"] / f"{task['tag']}.down.ref"
        run([str(QM_BIN), "ref", str(scorable), str(dw), str(dh), str(down_ref)])
        s2 = score_file(task["ref"], down_ref)
        down_ref.unlink(missing_ok=True)
    else:
        s2 = score_file(task["ref"], scorable)

    if scorable != out_path:
        scorable.unlink(missing_ok=True)
    out_path.unlink(missing_ok=True)

    return {
        "image": task["image"],
        "class": task["class"],
        "encoder": task["encoder"],
        "format": fmt,
        "knob": task["knob"],
        "density": task.get("density", 1),
        "bytes": nbytes,
        "ssimulacra2": round(s2, 3),
    }


def interpolate_knob_for_target(
    points: list[dict[str, Any]], target: float, lower_is_better: bool
) -> float | None:
    """Interpolate the knob value that hits `target` SSIMULACRA 2 score (None if outside sweep)."""
    ordered = sorted(points, key=lambda p: p["knob"], reverse=lower_is_better)
    for i in range(len(ordered) - 1):
        p0, p1 = ordered[i], ordered[i + 1]
        s0, s1 = p0["ssimulacra2"], p1["ssimulacra2"]
        if s0 <= target <= s1 and s1 > s0:
            t = (target - s0) / (s1 - s0)
            return p0["knob"] + t * (p1["knob"] - p0["knob"])
    return None


def interpolate_bytes_for_target(
    points: list[dict[str, Any]], target: float, lower_is_better: bool
) -> float | None:
    """Interpolate file size in bytes at `target` SSIMULACRA 2 score."""
    ordered = sorted(points, key=lambda p: p["knob"], reverse=lower_is_better)
    for i in range(len(ordered) - 1):
        p0, p1 = ordered[i], ordered[i + 1]
        s0, s1 = p0["ssimulacra2"], p1["ssimulacra2"]
        if s0 <= target <= s1 and s1 > s0:
            t = (target - s0) / (s1 - s0)
            return p0["bytes"] + t * (p1["bytes"] - p0["bytes"])
    return None


def run_1x_calibration(
    corpus: list[dict[str, Any]], work_dir: Path, workers: int, jpeg_only: bool = False
) -> list[dict[str, Any]]:
    scratch = work_dir / "sweep1x"
    scratch.mkdir(parents=True, exist_ok=True)
    tasks: list[dict[str, Any]] = []

    for item in corpus:
        cid = item["id"]
        cls = item["class"]
        w, h = item["width"], item["height"]
        if not jpeg_only:
            for q in AVIF_420_SWEEP:
                tag = f"{cid}_avif420_q{q}"
                tasks.append({
                    "image": cid,
                    "class": cls,
                    "encoder": "avif_420",
                    "format": "avif",
                    "knob": float(q),
                    "width": w,
                    "height": h,
                    "input_webp": item["input_webp"],
                    "ref": item["ref"],
                    "out_path": scratch / f"{tag}.avif",
                    "scratch_dir": scratch,
                    "tag": tag,
                    "flags": [f"--avif-quality={q}", "--avif-speed=6", "--avif-chroma=420"],
                })
            for q in AVIF_444_SWEEP:
                tag = f"{cid}_avif444_q{q}"
                tasks.append({
                    "image": cid,
                    "class": cls,
                    "encoder": "avif_444",
                    "format": "avif",
                    "knob": float(q),
                    "width": w,
                    "height": h,
                    "input_webp": item["input_webp"],
                    "ref": item["ref"],
                    "out_path": scratch / f"{tag}.avif",
                    "scratch_dir": scratch,
                    "tag": tag,
                    "flags": [f"--avif-quality={q}", "--avif-speed=6", "--avif-chroma=444"],
                })
            for q in WEBP_SWEEP:
                tag = f"{cid}_webp_q{q}"
                tasks.append({
                    "image": cid,
                    "class": cls,
                    "encoder": "webp",
                    "format": "webp",
                    "knob": float(q),
                    "width": w,
                    "height": h,
                    "input_webp": item["input_webp"],
                    "ref": item["ref"],
                    "out_path": scratch / f"{tag}.webp",
                    "scratch_dir": scratch,
                    "tag": tag,
                    "flags": [f"--webp-quality={q}", "--webp-method=4"],
                })
            for d in JXL_SWEEP:
                tag = f"{cid}_jxl_d{d:.2f}"
                tasks.append({
                    "image": cid,
                    "class": cls,
                    "encoder": "jxl",
                    "format": "jxl",
                    "knob": float(d),
                    "width": w,
                    "height": h,
                    "input_webp": item["input_webp"],
                    "ref": item["ref"],
                    "out_path": scratch / f"{tag}.jxl",
                    "scratch_dir": scratch,
                    "tag": tag,
                    "flags": [f"--jxl-distance={d:.2f}"],
                })
        for q in JPEG_420_SWEEP:
            tag = f"{cid}_jpeg420_q{q}"
            tasks.append({
                "image": cid,
                "class": cls,
                "encoder": "jpeg_420",
                "format": "jpeg",
                "knob": float(q),
                "width": w,
                "height": h,
                "input_webp": item["input_webp"],
                "ref": item["ref"],
                "out_path": scratch / f"{tag}.jpg",
                "scratch_dir": scratch,
                "tag": tag,
                "flags": [f"--jpeg-quality={q}", "--jpeg-chroma=420"],
            })
        for q in JPEG_444_SWEEP:
            tag = f"{cid}_jpeg444_q{q}"
            tasks.append({
                "image": cid,
                "class": cls,
                "encoder": "jpeg_444",
                "format": "jpeg",
                "knob": float(q),
                "width": w,
                "height": h,
                "input_webp": item["input_webp"],
                "ref": item["ref"],
                "out_path": scratch / f"{tag}.jpg",
                "scratch_dir": scratch,
                "tag": tag,
                "flags": [f"--jpeg-quality={q}", "--jpeg-chroma=444"],
            })

    print(f"Running 1x calibration: {len(tasks)} encodes across {len(corpus)} corpus images ({workers} workers)...")
    results: list[dict[str, Any]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        for res in pool.map(encode_and_score_task, tasks):
            results.append(res)
    return results


def run_density_calibration(
    corpus: list[dict[str, Any]], work_dir: Path, workers: int, jpeg_only: bool = False
) -> list[dict[str, Any]]:
    """Measure 1x (256x170), 2x (512x340), and 3x (768x510) downscaled to 1x displayed size."""
    scratch = work_dir / "density"
    scratch.mkdir(parents=True, exist_ok=True)
    # One strong representative per class + extra photo.
    selected_ids = {"kodim23", "kodim03", "dog", "vector-ui", "typography", "sky-gradient"}
    selected = [item for item in corpus if item["id"] in selected_ids]

    base_w, base_h = 256, 170
    tasks: list[dict[str, Any]] = []

    for item in selected:
        cid = item["id"]
        cls = item["class"]
        ref_1x = scratch / f"{cid}.1x.ref"
        run([str(QM_BIN), "ref", str(item["png"]), str(base_w), str(base_h), str(ref_1x)])

        for density in (1, 2, 3):
            dw, dh = base_w * density, base_h * density
            downscale = None if density == 1 else (base_w, base_h)
            if not jpeg_only:
                for q in DENSITY_AVIF_SWEEP:
                    tag = f"{cid}_{density}x_avif_q{q}"
                    tasks.append({
                        "image": cid,
                        "class": cls,
                        "encoder": "avif_420",
                        "format": "avif",
                        "knob": float(q),
                        "density": density,
                        "width": dw,
                        "height": dh,
                        "downscale_to": downscale,
                        "input_webp": item["input_webp"],
                        "ref": ref_1x,
                        "out_path": scratch / f"{tag}.avif",
                        "scratch_dir": scratch,
                        "tag": tag,
                        "flags": [f"--avif-quality={q}", "--avif-speed=6", "--avif-chroma=420"],
                    })
                for q in DENSITY_WEBP_SWEEP:
                    tag = f"{cid}_{density}x_webp_q{q}"
                    tasks.append({
                        "image": cid,
                        "class": cls,
                        "encoder": "webp",
                        "format": "webp",
                        "knob": float(q),
                        "density": density,
                        "width": dw,
                        "height": dh,
                        "downscale_to": downscale,
                        "input_webp": item["input_webp"],
                        "ref": ref_1x,
                        "out_path": scratch / f"{tag}.webp",
                        "scratch_dir": scratch,
                        "tag": tag,
                        "flags": [f"--webp-quality={q}", "--webp-method=4"],
                    })
                for d in DENSITY_JXL_SWEEP:
                    tag = f"{cid}_{density}x_jxl_d{d:.2f}"
                    tasks.append({
                        "image": cid,
                        "class": cls,
                        "encoder": "jxl",
                        "format": "jxl",
                        "knob": float(d),
                        "density": density,
                        "width": dw,
                        "height": dh,
                        "downscale_to": downscale,
                        "input_webp": item["input_webp"],
                        "ref": ref_1x,
                        "out_path": scratch / f"{tag}.jxl",
                        "scratch_dir": scratch,
                        "tag": tag,
                        "flags": [f"--jxl-distance={d:.2f}"],
                    })
            for q in DENSITY_JPEG_420_SWEEP:
                tag = f"{cid}_{density}x_jpeg420_q{q}"
                tasks.append({
                    "image": cid,
                    "class": cls,
                    "encoder": "jpeg_420",
                    "format": "jpeg",
                    "knob": float(q),
                    "density": density,
                    "width": dw,
                    "height": dh,
                    "downscale_to": downscale,
                    "input_webp": item["input_webp"],
                    "ref": ref_1x,
                    "out_path": scratch / f"{tag}.jpg",
                    "scratch_dir": scratch,
                    "tag": tag,
                    "flags": [f"--jpeg-quality={q}", "--jpeg-chroma=420"],
                })
            for q in DENSITY_JPEG_444_SWEEP:
                tag = f"{cid}_{density}x_jpeg444_q{q}"
                tasks.append({
                    "image": cid,
                    "class": cls,
                    "encoder": "jpeg_444",
                    "format": "jpeg",
                    "knob": float(q),
                    "density": density,
                    "width": dw,
                    "height": dh,
                    "downscale_to": downscale,
                    "input_webp": item["input_webp"],
                    "ref": ref_1x,
                    "out_path": scratch / f"{tag}.jpg",
                    "scratch_dir": scratch,
                    "tag": tag,
                    "flags": [f"--jpeg-quality={q}", "--jpeg-chroma=444"],
                })

    print(f"Running 1x/2x/3x density calibration: {len(tasks)} encodes ({workers} workers)...")
    results: list[dict[str, Any]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        for res in pool.map(encode_and_score_task, tasks):
            results.append(res)
    return results


def summarize_1x(
    results: list[dict[str, Any]], corpus: list[dict[str, Any]], jpeg_only: bool = False
) -> dict[str, Any]:
    encoders = (
        [("jpeg_420", False), ("jpeg_444", False)]
        if jpeg_only
        else [
            ("avif_420", False),
            ("avif_444", False),
            ("webp", False),
            ("jxl", True),
            ("jpeg_420", False),
            ("jpeg_444", False),
        ]
    )
    summary: dict[str, Any] = {}
    for enc, lower_is_better in encoders:
        enc_rows = [r for r in results if r["encoder"] == enc]
        bands: dict[str, Any] = {}
        for band_name, target in TARGET_BANDS.items():
            per_image: dict[str, float] = {}
            per_class: dict[str, list[float]] = {}
            for item in corpus:
                pts = [r for r in enc_rows if r["image"] == item["id"]]
                knob = interpolate_knob_for_target(pts, target, lower_is_better)
                if knob is not None:
                    per_image[item["id"]] = round(knob, 2)
                    per_class.setdefault(item["class"], []).append(knob)
            vals = list(per_image.values())
            class_medians = {
                cls: round(statistics.median(v), 2) for cls, v in sorted(per_class.items())
            }
            bands[band_name] = {
                "target_ssimulacra2": target,
                "median_knob": round(statistics.median(vals), 2) if vals else None,
                "min_knob": round(min(vals), 2) if vals else None,
                "max_knob": round(max(vals), 2) if vals else None,
                "by_class_median": class_medians,
                "by_image": per_image,
            }
        summary[enc] = bands
    return summary


def summarize_density(results: list[dict[str, Any]], jpeg_only: bool = False) -> dict[str, Any]:
    encoders = (
        [("jpeg_420", False), ("jpeg_444", False)]
        if jpeg_only
        else [("avif_420", False), ("webp", False), ("jxl", True), ("jpeg_420", False), ("jpeg_444", False)]
    )
    images = sorted({r["image"] for r in results})
    out: dict[str, Any] = {}
    for enc, lower_is_better in encoders:
        enc_data: dict[str, Any] = {}
        for band_name, target in (("low", 60.0), ("medium", 75.0), ("high", 85.0)):
            densities_summary: dict[str, Any] = {}
            for density in (1, 2, 3):
                knobs = []
                bytes_list = []
                for img in images:
                    pts = [
                        r
                        for r in results
                        if r["encoder"] == enc and r["image"] == img and r["density"] == density
                    ]
                    k = interpolate_knob_for_target(pts, target, lower_is_better)
                    b = interpolate_bytes_for_target(pts, target, lower_is_better)
                    if k is not None:
                        knobs.append(k)
                    if b is not None:
                        bytes_list.append(b)
                densities_summary[f"{density}x"] = {
                    "median_knob": round(statistics.median(knobs), 2) if knobs else None,
                    "median_bytes": round(statistics.median(bytes_list)) if bytes_list else None,
                    "samples": len(knobs),
                }
            # Compute relative byte size of 2x and 3x vs 1x at equal displayed SSIMULACRA 2,
            # and also vs naive constant-1x-knob encoding at 2x/3x.
            b1 = densities_summary["1x"]["median_bytes"]
            k1 = densities_summary["1x"]["median_knob"]
            for d_num, d_key in ((2, "2x"), (3, "3x")):
                bd = densities_summary[d_key]["median_bytes"]
                if b1 and bd:
                    densities_summary[d_key]["vs_1x_ratio"] = round(bd / b1, 3)
                if k1 is not None:
                    naive_bytes = []
                    for img in images:
                        pts = [
                            r
                            for r in results
                            if r["encoder"] == enc and r["image"] == img and r["density"] == d_num
                        ]
                        if pts:
                            nearest = min(pts, key=lambda p: abs(p["knob"] - k1))
                            naive_bytes.append(nearest["bytes"])
                    if naive_bytes:
                        nb = round(statistics.median(naive_bytes))
                        densities_summary[d_key]["naive_median_bytes"] = nb
                        if bd and nb > 0:
                            densities_summary[d_key]["savings_vs_naive_pct"] = round(
                                (1.0 - bd / nb) * 100.0, 1
                            )
            enc_data[band_name] = densities_summary
        out[enc] = enc_data
    return out


def derive_jpeg_table(summary_1x: dict[str, Any], density_summary: dict[str, Any]) -> dict[str, Any]:
    """Derive deterministic JPEG Quality table values from SSIMULACRA 2 measurements."""
    def jpeg_q(band: str, enc: str, fallback: int) -> int:
        v = summary_1x[enc][band]["median_knob"]
        return int(round(v)) if v is not None else fallback

    def dens_jpeg(band: str, enc: str, density: str, fallback: int) -> int:
        v = density_summary[enc][band][density]["median_knob"]
        return int(round(v)) if v is not None else fallback

    low_1x = jpeg_q("low", "jpeg_420", 72)
    med_1x = jpeg_q("medium", "jpeg_420", 82)
    high_1x = jpeg_q("high", "jpeg_444", 90)
    return {
        "low": {
            "1x": low_1x,
            "2x": min(low_1x, dens_jpeg("low", "jpeg_420", "2x", max(20, low_1x - 16))),
            "3x": min(low_1x, dens_jpeg("low", "jpeg_420", "3x", max(16, low_1x - 24))),
            "chroma": "420",
        },
        "medium": {
            "1x": med_1x,
            "2x": min(med_1x, dens_jpeg("medium", "jpeg_420", "2x", max(30, med_1x - 16))),
            "3x": min(med_1x, dens_jpeg("medium", "jpeg_420", "3x", max(24, med_1x - 24))),
            "chroma": "420",
        },
        "high": {
            "1x": high_1x,
            "2x": min(high_1x, dens_jpeg("high", "jpeg_444", "2x", max(40, high_1x - 24))),
            "3x": min(high_1x, dens_jpeg("high", "jpeg_444", "3x", max(30, high_1x - 42))),
            "chroma": "444",
        },
    }


def derive_recommended_table(summary_1x: dict[str, Any], density_summary: dict[str, Any]) -> dict[str, Any]:
    """Derive clean, rounded, deterministic Quality table values from the measurements."""
    def avif_q(band: str, enc: str, fallback: int) -> int:
        v = summary_1x[enc][band]["median_knob"]
        return int(round(v)) if v is not None else fallback

    def webp_q(band: str, fallback: int) -> int:
        v = summary_1x["webp"][band]["median_knob"]
        return int(round(v)) if v is not None else fallback

    def jxl_d(band: str, fallback: float) -> float:
        v = summary_1x["jxl"][band]["median_knob"]
        return round(min(2.90, max(0.10, v)), 2) if v is not None else fallback

    def dens_avif(band: str, density: str, fallback: int) -> int:
        v = density_summary["avif_420"][band][density]["median_knob"]
        return int(round(v)) if v is not None else fallback

    def dens_webp(band: str, density: str, fallback: int) -> int:
        v = density_summary["webp"][band][density]["median_knob"]
        return int(round(v)) if v is not None else fallback

    def dens_jxl(band: str, density: str, fallback: float) -> float:
        v = density_summary["jxl"][band][density]["median_knob"]
        return round(min(2.90, max(0.10, v)), 2) if v is not None else fallback

    avif_low_1x = avif_q("low", "avif_420", 42)
    avif_med_1x = avif_q("medium", "avif_420", 54)
    avif_high_1x = avif_q("high", "avif_444", 72)

    webp_low_1x = webp_q("low", 46)
    webp_med_1x = webp_q("medium", 78)
    webp_high_1x = webp_q("high", 92)

    jxl_low_1x = jxl_d("low", 2.90)
    jxl_med_1x = jxl_d("medium", 2.30)
    jxl_high_1x = jxl_d("high", 1.50)

    return {
        "avif": {
            "low": {
                "1x": avif_low_1x,
                "2x": min(avif_low_1x, dens_avif("low", "2x", max(20, avif_low_1x - 16))),
                "3x": min(avif_low_1x, dens_avif("low", "3x", max(16, avif_low_1x - 22))),
                "chroma": "420",
                "speed": 6,
            },
            "medium": {
                "1x": avif_med_1x,
                "2x": min(avif_med_1x, dens_avif("medium", "2x", max(26, avif_med_1x - 16))),
                "3x": min(avif_med_1x, dens_avif("medium", "3x", max(20, avif_med_1x - 28))),
                "chroma": "420",
                "speed": 6,
            },
            "high": {
                "1x": avif_high_1x,
                "2x": min(avif_high_1x, dens_avif("high", "2x", max(40, avif_high_1x - 18))),
                "3x": min(avif_high_1x, dens_avif("high", "3x", max(32, avif_high_1x - 28))),
                "chroma": "444",
                "speed": 6,
            },
            "lossless": {"1x": 100, "2x": 100, "3x": 100, "chroma": "444", "speed": 6},
        },
        "webp": {
            "low": {
                "1x": webp_low_1x,
                "2x": min(webp_low_1x, max(22, webp_low_1x - 16)),
                "3x": min(webp_low_1x, max(16, webp_low_1x - 24)),
                "method": 4,
            },
            "medium": {
                "1x": webp_med_1x,
                "2x": min(webp_med_1x, dens_webp("medium", "2x", max(34, webp_med_1x - 36))),
                "3x": min(webp_med_1x, dens_webp("medium", "3x", max(20, webp_med_1x - 52))),
                "method": 4,
            },
            "high": {
                "1x": webp_high_1x,
                "2x": min(webp_high_1x, dens_webp("high", "2x", max(60, webp_high_1x - 20))),
                "3x": min(webp_high_1x, dens_webp("high", "3x", max(40, webp_high_1x - 42))),
                "method": 4,
            },
            "lossless": {"level": 6},
        },
        "jxl": {
            "low": {
                "1x": jxl_low_1x,
                "2x": 2.90,
                "3x": 2.90,
            },
            "medium": {
                "1x": jxl_med_1x,
                "2x": max(jxl_med_1x, min(2.90, round(jxl_med_1x + 0.45, 2))),
                "3x": 2.90,
            },
            "high": {
                "1x": jxl_high_1x,
                "2x": max(jxl_high_1x, dens_jxl("high", "2x", min(2.90, round(jxl_high_1x + 0.65, 2)))),
                "3x": max(jxl_high_1x, dens_jxl("high", "3x", min(2.90, round(jxl_high_1x + 1.15, 2)))),
            },
            "lossless": {"effort": 2},
        },
        "jpeg": derive_jpeg_table(summary_1x, density_summary),
    }


def export_homepage_assets(
    corpus: list[dict[str, Any]],
    table: dict[str, Any],
    summary_1x: dict[str, Any],
    density_summary: dict[str, Any],
    results_1x: list[dict[str, Any]],
    work_dir: Path,
) -> None:
    """Export real Ferrisma-encoded visual comparison samples and TypeScript data for the homepage."""
    pub_dir = ROOT / "homepage" / "public" / "calibration"
    if pub_dir.exists():
        shutil.rmtree(pub_dir)
    pub_dir.mkdir(parents=True, exist_ok=True)

    demo_scenes = [
        ("kodim23", "Photo (Kodak Parrots)", "photo", "Feathers, vivid color, and smooth background bokeh."),
        ("vector-ui", "Graphics & UI", "graphics", "Flat vector cards, 1 px strokes, and saturated red/blue badges."),
        ("typography", "Typography", "text", "High-contrast light and dark UI text exposing chroma bleed and ringing."),
        ("sky-gradient", "Gradients", "gradients", "Smooth twilight and radial studio ramps exposing banding."),
    ]
    corpus_by_id = {c["id"]: c for c in corpus}
    demo_w, demo_h = 512, 341
    scratch = work_dir / "homepage_demo"
    scratch.mkdir(parents=True, exist_ok=True)

    scenes_data: list[dict[str, Any]] = []
    for cid, title, cls, note in demo_scenes:
        item = corpus_by_id[cid]
        ref_demo = scratch / f"{cid}.demo.ref"
        orig_png = pub_dir / f"{cid}-original.png"
        run([str(QM_BIN), "ref", str(item["png"]), str(demo_w), str(demo_h), str(ref_demo)])
        run([str(QM_BIN), "topng", str(ref_demo), str(orig_png)])
        orig_bytes = orig_png.stat().st_size

        # Materialize lossless WebP at 512x341 as input for clean comparison.
        orig_webp_in = scratch / f"{cid}.demo.in.webp"
        png_to_lossless_webp(orig_png, orig_webp_in)

        levels_out: dict[str, Any] = {}
        for level in ("low", "medium", "high", "lossless"):
            formats_out: dict[str, Any] = {}

            # AVIF
            avif_cfg = table["avif"][level]
            avif_file = pub_dir / f"{cid}-{level}.avif"
            run([
                str(FERRISMA_BIN),
                str(orig_webp_in),
                str(avif_file),
                str(demo_w),
                str(demo_h),
                "--assume-srgb",
                f"--avif-quality={avif_cfg['1x']}",
                f"--avif-speed={avif_cfg['speed']}",
                f"--avif-chroma={avif_cfg['chroma']}",
                "--transform-threads=1",
                "--encoder-threads=1",
            ])
            avif_s2 = score_file(ref_demo, avif_file)
            formats_out["avif"] = {
                "src": f"/calibration/{avif_file.name}",
                "bytes": avif_file.stat().st_size,
                "ssimulacra2": round(avif_s2, 1),
                "setting": f"q={avif_cfg['1x']} {avif_cfg['chroma']} speed={avif_cfg['speed']}",
            }

            # WebP
            webp_cfg = table["webp"][level]
            webp_file = pub_dir / f"{cid}-{level}.webp"
            if level == "lossless":
                w_flags = ["--webp-lossless", f"--webp-level={webp_cfg['level']}"]
                w_setting = f"lossless level={webp_cfg['level']}"
            else:
                w_flags = [f"--webp-quality={webp_cfg['1x']}", f"--webp-method={webp_cfg['method']}"]
                w_setting = f"q={webp_cfg['1x']} method={webp_cfg['method']}"
            run([
                str(FERRISMA_BIN),
                str(orig_webp_in),
                str(webp_file),
                str(demo_w),
                str(demo_h),
                "--assume-srgb",
                "--transform-threads=1",
                "--encoder-threads=1",
            ] + w_flags)
            webp_dec_png = scratch / f"{cid}-{level}.webp.png"
            webp_to_png(webp_file, webp_dec_png)
            webp_s2 = score_file(ref_demo, webp_dec_png)
            formats_out["webp"] = {
                "src": f"/calibration/{webp_file.name}",
                "bytes": webp_file.stat().st_size,
                "ssimulacra2": round(webp_s2, 1),
                "setting": w_setting,
            }

            # JPEG XL (encode real .jxl to measure exact byte size, and decode via Ferrisma
            # to a lossless PNG preview so every browser displays exact JPEG XL pixels).
            jxl_cfg = table["jxl"][level]
            jxl_file = scratch / f"{cid}-{level}.jxl"
            if level == "lossless":
                j_flags = ["--jxl-lossless"]
                j_setting = "lossless effort=2"
            else:
                j_flags = [f"--jxl-distance={jxl_cfg['1x']:.2f}"]
                j_setting = f"distance={jxl_cfg['1x']:.2f}"
            run([
                str(FERRISMA_BIN),
                str(orig_webp_in),
                str(jxl_file),
                str(demo_w),
                str(demo_h),
                "--assume-srgb",
                "--transform-threads=1",
                "--encoder-threads=1",
            ] + j_flags)
            jxl_preview_png = pub_dir / f"{cid}-{level}-jxl-preview.png"
            dec_tmp_webp = scratch / f"{cid}-{level}.jxl.dec.webp"
            run([
                str(FERRISMA_BIN),
                str(jxl_file),
                str(dec_tmp_webp),
                str(demo_w),
                str(demo_h),
                "--assume-srgb",
                "--webp-lossless",
                "--webp-level=0",
                "--transform-threads=1",
                "--encoder-threads=1",
            ])
            webp_to_png(dec_tmp_webp, jxl_preview_png)
            jxl_s2 = score_file(ref_demo, jxl_preview_png)
            formats_out["jxl"] = {
                "src": f"/calibration/{jxl_preview_png.name}",
                "bytes": jxl_file.stat().st_size,
                "ssimulacra2": round(jxl_s2, 1),
                "setting": j_setting,
                "previewNote": "Decoded from Ferrisma's JPEG XL output to lossless PNG for universal browser display; byte size is the encoded .jxl.",
            }

            levels_out[level] = formats_out

        scenes_data.append({
            "id": cid,
            "title": title,
            "imageClass": cls,
            "note": note,
            "width": demo_w,
            "height": demo_h,
            "originalSrc": f"/calibration/{orig_png.name}",
            "originalBytes": orig_bytes,
            "levels": levels_out,
        })

    # Compute median rate-distortion curves across the 9-image corpus for the chart.
    curves: dict[str, list[dict[str, Any]]] = {}
    for enc in ("avif_420", "avif_444", "webp", "jxl"):
        knobs = sorted({r["knob"] for r in results_1x if r["encoder"] == enc})
        pts = []
        for k in knobs:
            rows = [r for r in results_1x if r["encoder"] == enc and r["knob"] == k]
            pts.append({
                "knob": k,
                "medianBytes": round(statistics.median(r["bytes"] for r in rows)),
                "medianScore": round(statistics.median(r["ssimulacra2"] for r in rows), 1),
                "minScore": round(min(r["ssimulacra2"] for r in rows), 1),
                "maxScore": round(max(r["ssimulacra2"] for r in rows), 1),
            })
        pts.sort(key=lambda p: p["medianBytes"])
        curves[enc] = pts

    # Per-class scores at the calibrated `high` (~70) and `medium` (~50) settings.
    ts_payload = {
        "measuredDate": "2026-12-08",
        "corpusCount": len(corpus),
        "classes": ["photo", "skin", "graphics", "text", "gradients"],
        "recommendedTable": table,
        "summary1x": summary_1x,
        "densitySummary": density_summary,
        "curves": curves,
        "scenes": scenes_data,
    }

    ts_path = ROOT / "homepage" / "app" / "calibration-data.generated.ts"
    ts_content = (
        "/*\n"
        " * Generated by `python3 scripts/calibrate-quality.py --export-homepage`.\n"
        " * Do not hand-edit: re-run the calibration script when an encoder port changes.\n"
        " */\n\n"
        f"export const CALIBRATION_DATA = {json.dumps(ts_payload, indent=2)} as const;\n"
    )
    ts_path.write_text(ts_content, encoding="utf-8")
    print(f"Exported homepage calibration assets to {pub_dir} and {ts_path}")


def write_markdown_report(
    report_path: Path,
    corpus: list[dict[str, Any]],
    summary_1x: dict[str, Any],
    density_summary: dict[str, Any],
    table: dict[str, Any],
) -> None:
    lines = [
        "# SSIMULACRA 2 Quality Calibration (2026-12-08)",
        "",
        "Measured with `scripts/calibrate-quality.py` using Ferrisma's release encoders (`ferrisma --features cli`) and the independent `scripts/bench/quality-match` (`ssimulacra2 0.5.1`) harness, per [ADR-0045](../adr/0045-recipe-api.md) Decisions 5 and 6.",
        "",
        "## Corpus (9 images, 5 classes, 768×512)",
        "",
        "| ID | Class | Description | Source |",
        "| --- | --- | --- | --- |",
    ]
    for item in corpus:
        lines.append(f"| `{item['id']}` | `{item['class']}` | {item['label']} | `{item['source']}` |")

    lines += [
        "",
        "## 1× Calibration Summary (median knob to reach SSIMULACRA 2 target)",
        "",
        "| Band (Target SSIMULACRA 2) | AVIF 4:2:0 (`q`, speed 6) | AVIF 4:4:4 (`q`, speed 6) | WebP (`q`, method 4) | JPEG XL (`distance`) |",
        "| --- | --- | --- | --- | --- |",
    ]
    for band, target in TARGET_BANDS.items():
        def fmt_cell(enc: str) -> str:
            b = summary_1x[enc][band]
            return f"**{b['median_knob']}** (spread {b['min_knob']}–{b['max_knob']})"

        lines.append(
            f"| `{band}` ({target:.0f}) | {fmt_cell('avif_420')} | {fmt_cell('avif_444')} | {fmt_cell('webp')} | {fmt_cell('jxl')} |"
        )

    lines += [
        "",
        "## Per-class median knob at Medium (SSIMULACRA 2 = 75) and High (SSIMULACRA 2 = 85)",
        "",
        "| Class | AVIF 4:2:0 (75 / 85) | AVIF 4:4:4 (75 / 85) | WebP (75 / 85) | JPEG XL (75 / 85) |",
        "| --- | --- | --- | --- | --- |",
    ]
    for cls in ("photo", "skin", "graphics", "text", "gradients"):
        def pair(enc: str) -> str:
            m75 = summary_1x[enc]["medium"]["by_class_median"].get(cls, "-")
            m85 = summary_1x[enc]["high"]["by_class_median"].get(cls, "-")
            return f"{m75} / {m85}"

        lines.append(
            f"| `{cls}` | {pair('avif_420')} | {pair('avif_444')} | {pair('webp')} | {pair('jxl')} |"
        )

    lines += [
        "",
        "## Density Calibration: Quality as Displayed (1× = 256×170, 2× = 512×340, 3× = 768×510)",
        "",
        "Candidates at 2× and 3× are decoded and downscaled back to the 1× displayed size with linear-light Lanczos3 before scoring SSIMULACRA 2 against the 1× reference.",
        "",
        "| Encoder | Band (Target S2) | 1× knob (median B) | 2× knob (median B, vs 1×, savings vs naive 2×) | 3× knob (median B, vs 1×, savings vs naive 3×) |",
        "| --- | --- | --- | --- | --- |",
    ]
    for enc in ("avif_420", "webp", "jxl"):
        for band, tgt in (("low", 60), ("medium", 75), ("high", 85)):
            d = density_summary[enc][band]
            c1 = f"{d['1x']['median_knob']} ({d['1x']['median_bytes']} B)"
            r2 = d["2x"].get("vs_1x_ratio", "-")
            s2 = d["2x"].get("savings_vs_naive_pct", "-")
            r3 = d["3x"].get("vs_1x_ratio", "-")
            s3 = d["3x"].get("savings_vs_naive_pct", "-")
            c2 = f"{d['2x']['median_knob']} ({d['2x']['median_bytes']} B, {r2}×, -{s2}%)"
            c3 = f"{d['3x']['median_knob']} ({d['3x']['median_bytes']} B, {r3}×, -{s3}%)"
            lines.append(f"| `{enc}` | `{band}` ({tgt}) | {c1} | {c2} | {c3} |")

    lines += [
        "",
        "## Calibrated Recipe `Quality` Table",
        "",
        "```json",
        json.dumps(table, indent=2),
        "```",
        "",
    ]
    report_path.write_text("\n".join(lines), encoding="utf-8")


def write_jpeg_markdown_report(
    report_path: Path,
    date_str: str,
    commit_sha: str,
    rustc_version: str,
    corpus: list[dict[str, Any]],
    summary_1x: dict[str, Any],
    density_summary: dict[str, Any],
    jpeg_table: dict[str, Any],
    encode_count: int,
) -> None:
    host = f"{platform.system()} {platform.machine()}"
    lines = [
        f"# SSIMULACRA 2 JPEG Quality Calibration ({date_str})",
        "",
        "Measured with `scripts/calibrate-quality.py --jpeg-only` using Ferrisma's release `ferrisma-jpeg-enc` encoder (`ferrisma --features cli`, Baseline `SOF0`, 2-pass optimal Huffman) and the independent `scripts/bench/quality-match` (`zune-jpeg` decoder + `ssimulacra2 0.5.1`) harness, per [ADR-0045](../adr/0045-recipe-api.md) Decisions 5 and 6 and [ADR-0053](../adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md).",
        "",
        "## Provenance",
        "",
        f"- **Base commit:** `{commit_sha}`",
        f"- **Toolchain:** `{rustc_version}`, release builds of `ferrisma --features cli` and `scripts/bench/quality-match`, scoring with `ssimulacra2 0.5.1`.",
        f"- **Host:** `{host}` (deterministic encoder byte sizes and SSIMULACRA 2 scores; no wall-clock timings claimed).",
        f"- **Raw data:** [`quality-calibration-jpeg-{date_str}.json`](quality-calibration-jpeg-{date_str}.json) ({encode_count} encodes across 9 corpus images in 5 classes, identical corpus and density protocol to [`quality-calibration-2026-12-08.md`](quality-calibration-2026-12-08.md)).",
        "- **Reproduction:**",
        "  ```sh",
        "  cargo build --release -p ferrisma --features cli --bin ferrisma",
        "  cargo build --release --manifest-path scripts/bench/quality-match/Cargo.toml",
        "  python3 scripts/calibrate-quality.py --jpeg-only",
        "  ```",
        "",
        "## Corpus (9 images, 5 classes, 768×512)",
        "",
        "| ID | Class | Description | Source |",
        "| --- | --- | --- | --- |",
    ]
    for item in corpus:
        lines.append(f"| `{item['id']}` | `{item['class']}` | {item['label']} | `{item['source']}` |")

    lines += [
        "",
        "## 1× Calibration Summary (median IJG quality to reach SSIMULACRA 2 target)",
        "",
        "| Band (Target SSIMULACRA 2) | JPEG 4:2:0 (`q`, Baseline) | JPEG 4:4:4 (`q`, Baseline) |",
        "| --- | --- | --- |",
    ]
    for band, target in TARGET_BANDS.items():
        def fmt_cell(enc: str) -> str:
            b = summary_1x[enc][band]
            return f"**{b['median_knob']}** (spread {b['min_knob']}–{b['max_knob']})"

        lines.append(f"| `{band}` ({target:.0f}) | {fmt_cell('jpeg_420')} | {fmt_cell('jpeg_444')} |")

    lines += [
        "",
        "## Per-class median IJG quality at Low (60), Medium (75), and High (85)",
        "",
        "| Class | JPEG 4:2:0 (60 / 75 / 85) | JPEG 4:4:4 (60 / 75 / 85) |",
        "| --- | --- | --- |",
    ]
    for cls in ("photo", "skin", "graphics", "text", "gradients"):
        def triple(enc: str) -> str:
            m60 = summary_1x[enc]["low"]["by_class_median"].get(cls, "-")
            m75 = summary_1x[enc]["medium"]["by_class_median"].get(cls, "-")
            m85 = summary_1x[enc]["high"]["by_class_median"].get(cls, "-")
            return f"{m60} / {m75} / {m85}"

        lines.append(f"| `{cls}` | {triple('jpeg_420')} | {triple('jpeg_444')} |")

    lines += [
        "",
        "## Density Calibration: Quality as Displayed (1× = 256×170, 2× = 512×340, 3× = 768×510)",
        "",
        "Candidates at 2× and 3× are decoded and downscaled back to the 1× displayed size with linear-light Lanczos3 before scoring SSIMULACRA 2 against the 1× reference.",
        "",
        "| Encoder | Band (Target S2) | 1× knob (median B) | 2× knob (median B, vs 1×, savings vs naive 2×) | 3× knob (median B, vs 1×, savings vs naive 3×) |",
        "| --- | --- | --- | --- | --- |",
    ]
    for enc in ("jpeg_420", "jpeg_444"):
        for band, tgt in (("low", 60), ("medium", 75), ("high", 85)):
            d = density_summary[enc][band]
            c1 = f"{d['1x']['median_knob']} ({d['1x']['median_bytes']} B)"
            r2 = d["2x"].get("vs_1x_ratio", "-")
            s2 = d["2x"].get("savings_vs_naive_pct", "-")
            r3 = d["3x"].get("vs_1x_ratio", "-")
            s3 = d["3x"].get("savings_vs_naive_pct", "-")
            c2 = f"{d['2x']['median_knob']} ({d['2x']['median_bytes']} B, {r2}×, -{s2}%)"
            c3 = f"{d['3x']['median_knob']} ({d['3x']['median_bytes']} B, {r3}×, -{s3}%)"
            lines.append(f"| `{enc}` | `{band}` ({tgt}) | {c1} | {c2} | {c3} |")

    lines += [
        "",
        "## Calibrated Recipe `Quality` Table (JPEG)",
        "",
        "```json",
        json.dumps({"jpeg": jpeg_table}, indent=2),
        "```",
        "",
    ]
    report_path.write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--export-homepage",
        action="store_true",
        help="Also export visual sample images and TypeScript data to homepage/",
    )
    parser.add_argument(
        "--jpeg-only",
        action="store_true",
        help="Run only the JPEG (4:2:0 and 4:4:4) calibration and write a dated JPEG report",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=max(1, min(8, os.cpu_count() or 4)),
        help="Parallel worker threads for encodes",
    )
    args = parser.parse_args()

    if not FERRISMA_BIN.exists():
        print(f"error: build release CLI first: cargo build --release --features cli --bin ferrisma", file=sys.stderr)
        return 2
    if not QM_BIN.exists():
        print(
            "error: build quality-match first: cargo build --release --manifest-path scripts/bench/quality-match/Cargo.toml",
            file=sys.stderr,
        )
        return 2

    with tempfile.TemporaryDirectory(prefix="ferrisma-cal-") as tmp:
        work_dir = Path(tmp)
        corpus = build_corpus(work_dir)
        results_1x = run_1x_calibration(corpus, work_dir, args.workers, jpeg_only=args.jpeg_only)
        results_density = run_density_calibration(corpus, work_dir, args.workers, jpeg_only=args.jpeg_only)

        summary_1x = summarize_1x(results_1x, corpus, jpeg_only=args.jpeg_only)
        density_summary = summarize_density(results_density, jpeg_only=args.jpeg_only)

        bench_dir = ROOT / "docs" / "benchmarks"
        bench_dir.mkdir(parents=True, exist_ok=True)

        if args.jpeg_only:
            date_str = datetime.date.today().isoformat()
            commit_sha = run(["git", "-C", str(ROOT), "rev-parse", "--short=8", "HEAD"]).strip()
            rustc_version = run(["rustc", "--version"]).strip()
            jpeg_table = derive_jpeg_table(summary_1x, density_summary)
            json_path = bench_dir / f"quality-calibration-jpeg-{date_str}.json"
            md_path = bench_dir / f"quality-calibration-jpeg-{date_str}.md"
            payload = {
                "schema": 1,
                "date": date_str,
                "base_commit": commit_sha,
                "rustc": rustc_version,
                "metric": "ssimulacra2 0.5.1",
                "corpus": [
                    {k: v for k, v in item.items() if k not in ("png", "input_webp", "ref")}
                    for item in corpus
                ],
                "summary_1x": summary_1x,
                "density_summary": density_summary,
                "recommended_table": {"jpeg": jpeg_table},
                "measurements_1x": results_1x,
                "measurements_density": results_density,
            }
            json_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
            write_jpeg_markdown_report(
                md_path,
                date_str,
                commit_sha,
                rustc_version,
                corpus,
                summary_1x,
                density_summary,
                jpeg_table,
                len(results_1x) + len(results_density),
            )
            print(f"Wrote {json_path} and {md_path}")
            return 0

        table = derive_recommended_table(summary_1x, density_summary)
        json_path = bench_dir / "quality-calibration-2026-12-08.json"
        md_path = bench_dir / "quality-calibration-2026-12-08.md"

        payload = {
            "schema": 1,
            "date": "2026-12-08",
            "metric": "ssimulacra2 0.5.1",
            "corpus": [
                {k: v for k, v in item.items() if k not in ("png", "input_webp", "ref")}
                for item in corpus
            ],
            "summary_1x": summary_1x,
            "density_summary": density_summary,
            "recommended_table": table,
            "measurements_1x": results_1x,
            "measurements_density": results_density,
        }
        json_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
        write_markdown_report(md_path, corpus, summary_1x, density_summary, table)
        print(f"Wrote {json_path} and {md_path}")

        if args.export_homepage:
            export_homepage_assets(corpus, table, summary_1x, density_summary, results_1x, work_dir)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
