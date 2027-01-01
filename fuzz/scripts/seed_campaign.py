#!/usr/bin/env python3
"""Create deterministic framed seed corpora for the sustained fuzz workflow."""
from hashlib import sha256
from pathlib import Path
import struct
import sys
import zlib

root = Path(__file__).resolve().parents[2]
out = Path(sys.argv[1])

EXTENDED_FRAME_TAG = 0xFF


def read(path):
    return (root / path).read_bytes()


def seed(lane, name, selector, image):
    data = bytes([selector]) + image
    if len(data) > 512 * 1024 + 1:
        raise ValueError(f"{name} exceeds the driver's input cap")
    path = out / lane / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def seed_ext(lane, name, header, image):
    data = bytes(header) + image
    if len(image) > 512 * 1024:
        raise ValueError(f"{name} exceeds the driver's input cap")
    path = out / lane / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def build_minimal_jpeg(width: int, height: int, restart_interval: int) -> bytes:
    """Build a compact valid YUV420 baseline JPEG (>= 262,144 px hits parallel.rs)."""
    mcu_cols = (width + 15) // 16
    mcu_rows = (height + 15) // 16
    total_mcus = mcu_cols * mcu_rows

    buf = bytearray(b"\xff\xd8")
    # DQT table 0: all 16s.
    buf += b"\xff\xdb\x00\x43\x00" + bytes([16] * 64)
    # DHT DC table 0: 1-bit code `0` -> symbol 0 (DC diff = 0).
    buf += b"\xff\xc4\x00\x14\x00\x01" + bytes(15) + b"\x00"
    # DHT AC table 0: 1-bit code `0` -> symbol 0x00 (EOB).
    buf += b"\xff\xc4\x00\x14\x10\x01" + bytes(15) + b"\x00"
    # SOF0: 8-bit, YUV420 (2x2 luma, 1x1 chroma).
    buf += struct.pack(">HHBHHB", 0xFFC0, 17, 8, height, width, 3)
    buf += bytes([1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0])
    if restart_interval > 0:
        buf += struct.pack(">HHH", 0xFFDD, 4, restart_interval)
    # SOS: 3 components, tables 0/0.
    buf += bytes([0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0])

    # Each MCU has 6 blocks; each block is DC=0 (`0`) + AC EOB (`0`) = 2 zero bits -> 12 zero bits/MCU.
    bit_buf = 0
    bit_count = 0
    rst = 0

    def push_zero_bits(count: int) -> None:
        nonlocal bit_buf, bit_count
        bit_buf <<= count
        bit_count += count
        while bit_count >= 8:
            bit_count -= 8
            byte = (bit_buf >> bit_count) & 0xFF
            buf.append(byte)
            if byte == 0xFF:
                buf.append(0x00)
        bit_buf &= (1 << bit_count) - 1

    def flush_ones() -> None:
        nonlocal bit_buf, bit_count
        if bit_count > 0:
            pad = 8 - bit_count
            byte = ((bit_buf << pad) | ((1 << pad) - 1)) & 0xFF
            buf.append(byte)
            if byte == 0xFF:
                buf.append(0x00)
            bit_buf = 0
            bit_count = 0

    for mcu in range(total_mcus):
        push_zero_bits(12)
        if restart_interval > 0 and mcu + 1 < total_mcus and (mcu + 1) % restart_interval == 0:
            flush_ones()
            buf.append(0xFF)
            buf.append(0xD0 + (rst & 7))
            rst = (rst + 1) & 7

    flush_ones()
    buf += b"\xff\xd9"
    return bytes(buf)


fixtures = [
    ("jpeg", "tests/fixtures/sample.jpg", 0),
    ("jxl", "tests/fixtures/sample.jxl", 1),
    ("avif", "tests/fixtures/orientation/avif-1.avif", 2),
    ("webp", "tests/fixtures/webp/reference-lossy.webp", 3),
]
for name, path, selector in fixtures:
    for output, flag in [("avif", 0), ("webp", 4)]:
        seed("transcode", f"{name}-to-{output}", selector | flag, read(path))

# A range of containers and rejection paths, not assertions of decoder support.
for name in ["poc_b_506387278.avif", "color_grid_alpha_grid_shared_tiles.avif", "paris_icc_exif_xmp.avif"]:
    seed("transcode", name, 2 | 0x18, read("codecs/libavif-rs/upstream/libavif/tests/data/" + name))
seed("transcode", "avif-alpha", 2,
     read("codecs/libavif-rs/upstream/libavif/tests/data/abc_color_irot_alpha_irot.avif"))
# The former `transcode_own_avif` lane (merged into `transcode` on
# 2026-11-15) had byte-identical copies of the AVIF-output seeds above.
# Retained regressions from earlier campaigns (inputs without their selector).
hostile_jxl = read("tests/fixtures/hostile/jxl-unknown-colour-space.jxl")
seed("transcode", "jxl-unknown-colour-space", 5, hostile_jxl)
# Smoke run 43690971661: a TOC section declaring 1 GiB (selector 1, as found).
oversized_toc = read("tests/fixtures/hostile/jxl-oversized-toc-section.jxl")
seed("transcode", "jxl-oversized-toc-section", 1, oversized_toc)
# Issue #485: crafted AVIF pixel-limit bypass shapes (oversized alpha ispe,
# oversized alpha AV1 sequence header, and AV1 frame_size_override_flag) under
# both default Dav1d and opt-in Libaom (issue #499).
for name in [
    "avif-oversized-alpha-ispe",
    "avif-oversized-alpha-seqhdr",
    "avif-frame-size-override",
]:
    image = read(f"tests/fixtures/hostile/{name}.avif")
    seed("transcode", name, 2, image)
    seed_ext("transcode", f"{name}-libaom", [EXTENDED_FRAME_TAG, 2, 3 | 8, 0], image)
# Issue #488: crafted JPEG XL oversized regular/reference frames, zero-duration
# layer flood, and skinny-allocator-cap bomb (both default and multi-threaded).
for name in [
    "jxl-oversized-regular-frame",
    "jxl-oversized-reference-frame",
    "jxl-zero-duration-layer-flood",
    "jxl-skinny-allocator-cap",
]:
    image = read(f"tests/fixtures/hostile/{name}.jxl")
    seed("transcode", name, 1 | 4, image)
    seed_ext("transcode", f"{name}-mt", [EXTENDED_FRAME_TAG, 1 | 4, 3, 0], image)
# The JPEG XL orientations, formerly of the `transcode_own_jxl` lane, which
# differed from `transcode` only by its JPEG XL reader (merged 2026-11-15;
# its other seeds were byte-identical to these lanes' own).
for orientation in range(1, 9):
    seed("transcode", f"jxl-orientation-{orientation}", 1, read(f"tests/fixtures/orientation/jxl-{orientation}.jxl"))

# Issue #499: extended-framing seeds (`[0xFF, c0, c1, c2] + image`) exercising
# multi-threaded decode/transform/encode, Libaom, native YUV, HDR, JpegHalf,
# crops, inspect, and Engine::run recipes.
avif_sample = read("tests/fixtures/orientation/avif-1.avif")
jpeg_dri_640x512 = build_minimal_jpeg(640, 512, 40)
jpeg_nodri_640x512 = build_minimal_jpeg(640, 512, 0)
jxl_multigroup = read("tests/fixtures/jxl-lossless/rgb-300x260.jxl")
jxl_wide_alpha = read("tests/fixtures/jxl-lossless/rgba-2049x40.jxl")

# AvifDecoder::Libaom + 4 transform threads + 2 encoder threads.
seed_ext("transcode", "opt-avif-libaom-mt", [EXTENDED_FRAME_TAG, 2 | (3 << 6), 3 | 4 | 8, 0], avif_sample)
# NativeYuvPolicy::GammaDomainStrict crop-only passthrough (even origin, 1:1 output).
seed_ext("transcode", "opt-avif-native-yuv-crop", [EXTENDED_FRAME_TAG, 2, 1 | (2 << 6), (1 << 1) | 8], avif_sample)
# NativeYuvPolicy::GammaDomainStrict 10-bit 4:2:0+alpha crop passthrough (depth=10 FollowInput encodes; depth=8 rejects mismatch).
seed_ext("transcode", "avif-native-yuv-420-10bit-crop", [EXTENDED_FRAME_TAG, 2, 1 | (2 << 6), (1 << 1) | 8],
         read("tests/fixtures/avif-deep/d10-420-alpha-q60.avif"))
# NativeYuvPolicy::GammaDomainStrict 10-bit 4:4:4 planar resize (bit 5 selects Yuv444).
seed_ext("transcode", "avif-native-yuv-444-10bit-resize", [EXTENDED_FRAME_TAG, 2 | 0x20 | (3 << 6), 2 | (2 << 6), 0],
         read("tests/fixtures/avif-deep/d10-444-q60.avif"))
# NativeYuvPolicy::GammaDomainStrict planar resize + Libaom.
seed_ext("transcode", "opt-avif-native-yuv-resize-libaom", [EXTENDED_FRAME_TAG, 2 | (3 << 6), 2 | 8 | (2 << 6), 0], avif_sample)
# NativeYuvPolicy::GammaDomainOrFallback + odd-origin 4:2:0 crop.
seed_ext("transcode", "opt-avif-native-yuv-fallback-odd", [EXTENDED_FRAME_TAG, 2, 1 | (1 << 6), (3 << 1) | 8],
         read("tests/fixtures/avif-deep/d10-420-alpha-q60.avif"))
# HDR ToneMapToSdr (BT.2408 and Reinhard) to WebP, and Preserve to 10-bit AVIF.
seed_ext("transcode", "opt-hdr-tonemap-avif-hlg", [EXTENDED_FRAME_TAG, 2 | 4 | (3 << 6), 3 | (1 << 4), 0],
         read("tests/fixtures/avif-color/cicp-hlg.avif"))
seed_ext("transcode", "opt-hdr-tonemap-reinhard-jxl-pq", [EXTENDED_FRAME_TAG, 1 | 4 | (3 << 6), 2 | (3 << 4), 0],
         read("tests/fixtures/jxl-color/lossless-pq.jxl"))
seed_ext("transcode", "hdr-preserve-avif-pq", [EXTENDED_FRAME_TAG, 2 | (3 << 6), 3 | (2 << 4), 0],
         read("tests/fixtures/avif-color/cicp-pq-identity.avif"))
# DecodeScaling::JpegHalf + 4 threads on even-sized sequential JPEGs.
seed_ext("transcode", "opt-jpeg-half-640x512", [EXTENDED_FRAME_TAG, 0 | 4 | (3 << 6), 3, 1 | (1 << 4)], jpeg_nodri_640x512)
# Multi-threaded parallel JPEG strip paths (DRI + non-DRI, >= 262,144 pixels) + inspect.
seed_ext("transcode", "mt-jpeg-dri-640x512", [EXTENDED_FRAME_TAG, 0 | 4 | (3 << 6), 3, 1 << 4], jpeg_dri_640x512)
seed_ext("transcode", "mt-jpeg-nodri-640x512", [EXTENDED_FRAME_TAG, 0 | 4 | (3 << 6), 3, 1 << 4], jpeg_nodri_640x512)
seed_ext("transcode", "mt-jpeg-oriented-inspect", [EXTENDED_FRAME_TAG, 0 | 4 | (3 << 6), 3, 1 << 4],
         read("tests/fixtures/orientation/jpeg-6.jpg"))
# Multi-threaded multi-group JXL (concurrent unsafe region callback + full-frame).
seed_ext("transcode", "mt-jxl-multigroup-crop", [EXTENDED_FRAME_TAG, 1 | 4 | (3 << 6), 3, 2 << 1], jxl_multigroup)
seed_ext("transcode", "mt-jxl-multigroup-alpha", [EXTENDED_FRAME_TAG, 1 | 4 | (3 << 6), 3, 2 << 6], jxl_wide_alpha)
# Engine::run recipe seeds (multi-threaded, multi-variant + Focus::Metadata).
seed_ext("transcode", "recipe-valid-jpeg", [EXTENDED_FRAME_TAG, 0, 3, (2 << 4)], read("tests/fixtures/orientation/jpeg-6.jpg"))
seed_ext("transcode", "recipe-valid-jxl", [EXTENDED_FRAME_TAG, 1, 3, (3 << 4) | (3 << 6)], jxl_multigroup)
seed_ext("transcode", "recipe-valid-avif", [EXTENDED_FRAME_TAG, 2, 3 | 8, (2 << 4)], avif_sample)
seed_ext("transcode", "recipe-valid-webp", [EXTENDED_FRAME_TAG, 3, 3, (3 << 4) | (3 << 6)], read("tests/fixtures/webp/reference-lossy.webp"))
seed_ext("transcode", "recipe-valid-hdr-avif", [EXTENDED_FRAME_TAG, 2, 2 | (2 << 4), 2 << 4],
         read("tests/fixtures/avif-color/cicp-pq-identity.avif"))

# JPEG XL output lane: control byte = input format | profile << 2 (0 lossy
# d1.0, 1 lossless) | policy << 3 | geometry class << 5 (fuzz/src/lib.rs).
def jxl_out(name, fmt, path, geometry, policy=0, profiles=("lossy", "lossless")):
    image = read(path)
    for profile in profiles:
        selector = fmt | (4 if profile == "lossless" else 0) | policy << 3 | geometry << 5
        seed("transcode_jxl_out", f"{name}-{profile}", selector, image)


def jxl_out_ext(name, fmt, image, geometry, ext_c1, policy=0, profiles=("lossy", "lossless")):
    for profile in profiles:
        c0 = fmt | (4 if profile == "lossless" else 0) | policy << 3 | geometry << 5
        seed_ext("transcode_jxl_out", f"{name}-{profile}", [EXTENDED_FRAME_TAG, c0, ext_c1], image)


JXL_DATA = "codecs/libjxl-rs/tests/data/"
for name, path, fmt in fixtures:
    jxl_out(f"{name}-64x64", fmt, path, 3)
jxl_out("jpeg-small", 0, "tests/fixtures/sample.jpg", 0)
jxl_out("jpeg-min-distance", 0, "tests/fixtures/sample.jpg", 6, profiles=("lossy",))
jxl_out("jpeg-max-distance", 0, "tests/fixtures/sample.jpg", 7, profiles=("lossy",))
# Alpha at the input's own size (class 4 never enlarges a small input).
jxl_out("jxl-rgba-37x19", 1, "tests/fixtures/jxl-lossless/rgba-37x19.jxl", 4)
jxl_out("jxl-rgb-alpha8", 1, JXL_DATA + "effects_rgb_alpha8.jxl", 4)
jxl_out("avif-alpha", 2, "codecs/libavif-rs/upstream/libavif/tests/data/abc_color_irot_alpha_irot.avif", 4)
# 16-bit and 12-bit gray with alpha, VarDCT and Modular. Since 2026-11-15
# (owner decision, ADR-0043) the pipeline expands gray JPEG XL to RGB(A), so
# these seeds and `jxl-gray-257x3` reach the encoder (`fuzz/src/lib.rs`
# asserts it); until then they started on the `UnsupportedInput` path.
jxl_out("jxl-gray-alpha16-effects", 1, JXL_DATA + "effects_gray_alpha16.jxl", 4)
jxl_out("jxl-gray-alpha16-vardct", 1, JXL_DATA + "vardct-gray-alpha16.jxl", 4)
jxl_out("jxl-gray-alpha12-modular", 1, JXL_DATA + "modular-gray-alpha12.jxl", 4)
# High bit depth RGB: 16-bit Modular palette (17x13), 31-bit Modular (3x8),
# and a 12-bit AVIF built with a sample transform (8-bit alpha).
jxl_out("jxl-rgb16-palette-17x13", 1, JXL_DATA + "modular-palette16.jxl", 4)
jxl_out("jxl-rgb31-3x8", 1, JXL_DATA + "modular-rgb31.jxl", 4)
jxl_out("avif-12bit-sample-transform", 2,
        "codecs/libavif-rs/upstream/libavif/tests/data/weld_sato_12B_8B_q0.avif", 3)
# Gray JPEG (no ICC: assume sRGB only because it is missing) and gray JPEG XL.
jxl_out("jpeg-gray-9x7", 0, JXL_DATA + "ycbcr-jpeg-gray-9x7.jpg", 4, policy=2)
jxl_out("jxl-gray-257x3", 1, JXL_DATA + "ycbcr-jpeg-gray-257x3.jxl", 4)
# Extreme aspect ratios: wide and tall inputs to wide and tall outputs.
jxl_out("jpeg-257x3-to-8192x1", 0, JXL_DATA + "ycbcr-jpeg-444-257x3.jpg", 1, policy=2)
jxl_out("jpeg-3x257-to-1x8192", 0, JXL_DATA + "ycbcr-jpeg-444-3x257.jpg", 2, policy=2)
jxl_out("jxl-257x3-inside", 1, JXL_DATA + "ycbcr-jpeg-420-257x3.jxl", 5)
jxl_out("jxl-3x257-inside", 1, JXL_DATA + "ycbcr-jpeg-420-3x257.jxl", 5)
# More than one 256x256 group: 300x260 at its own size.
jxl_out("jxl-rgb-300x260", 1, "tests/fixtures/jxl-lossless/rgb-300x260.jxl", 5)
jxl_out("jxl-unknown-colour-space", 1, "tests/fixtures/hostile/jxl-unknown-colour-space.jxl", 3)
jxl_out("jxl-oversized-toc-section", 1, "tests/fixtures/hostile/jxl-oversized-toc-section.jxl", 3)
for name in [
    "avif-oversized-alpha-ispe",
    "avif-oversized-alpha-seqhdr",
    "avif-frame-size-override",
]:
    jxl_out(name, 2, f"tests/fixtures/hostile/{name}.avif", 3)
for name in [
    "jxl-oversized-regular-frame",
    "jxl-oversized-reference-frame",
    "jxl-zero-duration-layer-flood",
    "jxl-skinny-allocator-cap",
]:
    jxl_out(name, 1, f"tests/fixtures/hostile/{name}.jxl", 3)
# Extended JXL output seeds: multi-threaded Libaom, HDR Preserve/ToneMap,
# JpegHalf, and multi-group JXL crop.
jxl_out_ext("opt-avif-libaom-mt", 2, avif_sample, 3, 3 | 4 | 8)
jxl_out_ext("opt-hdr-preserve-jxl-hlg", 1, read("tests/fixtures/jxl-color/lossless-hlg.jxl"), 3, 3 | (2 << 4))
jxl_out_ext("opt-hdr-tonemap-avif-hlg", 2, read("tests/fixtures/avif-color/cicp-hlg.avif"), 3, 3 | (1 << 4))
jxl_out_ext("opt-jpeg-half-640x512", 0, jpeg_dri_640x512, 3, 3 | 64)
jxl_out_ext("mt-jxl-multigroup-crop", 1, jxl_multigroup, 3, 3 | 128)

# JPEG APP2 carries a full ICC profile. Mutate the tag table count and the
# first tag offset while retaining the container framing and a valid profile
# baseline, so profile parsing is reached before or after mutation.
jpeg = read("tests/fixtures/sample.jpg")
profile = read("tests/fixtures/icc/DisplayP3-v4.icc")
assert jpeg[:2] == b"\xff\xd8" and len(profile) >= 144
for name, icc in [("icc-valid", profile),
                  ("icc-tag-count-overflow", profile[:128] + b"\xff" * 4 + profile[132:]),
                  ("icc-tag-offset-overflow", profile[:136] + b"\xff" * 4 + profile[140:])]:
    payload = b"ICC_PROFILE\x00\x01\x01" + icc
    app2 = b"\xff\xe2" + (len(payload) + 2).to_bytes(2, "big") + payload
    seed("transcode", name, 0x18, jpeg[:2] + app2 + jpeg[2:])


def raw_seed(lane, name, data):
    if len(data) > 512 * 1024:
        raise ValueError(f"{name} exceeds the driver's input cap")
    path = out / lane / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


# Recipe XMP focus parser lane (`parse_xmp_focus`, issue #489): raw UTF-8 XMP
# payloads covering IPTC attribute/element forms, MWG Face/BarCode preference,
# and multi-byte UTF-8 straddling the 2048-, 4096-, and 65536-byte caps.
raw_seed(
    "parse_xmp_focus",
    "iptc-relative",
    (
        '<x:xmpmeta><rdf:RDF><rdf:Description>'
        '<Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" '
        'Iptc4xmpExt:rbUnit="relative" Iptc4xmpExt:rbX="0.2" Iptc4xmpExt:rbY="0.1" '
        'Iptc4xmpExt:rbW="0.3" Iptc4xmpExt:rbH="0.4"/>'
        '</rdf:Description></rdf:RDF></x:xmpmeta>'
    ).encode("utf-8"),
)
raw_seed(
    "parse_xmp_focus",
    "iptc-pixel-elements",
    (
        '<x:xmpmeta><rdf:RDF><rdf:Description>'
        '<Iptc4xmpExt:RegionBoundary rdf:parseType="Resource">'
        '<Iptc4xmpExt:rbShape>rectangle</Iptc4xmpExt:rbShape>'
        '<Iptc4xmpExt:rbUnit>pixel</Iptc4xmpExt:rbUnit>'
        '<Iptc4xmpExt:rbX>200</Iptc4xmpExt:rbX><Iptc4xmpExt:rbY>100</Iptc4xmpExt:rbY>'
        '<Iptc4xmpExt:rbW>300</Iptc4xmpExt:rbW><Iptc4xmpExt:rbH>150</Iptc4xmpExt:rbH>'
        '</Iptc4xmpExt:RegionBoundary>'
        '</rdf:Description></rdf:RDF></x:xmpmeta>'
    ).encode("utf-8"),
)
raw_seed(
    "parse_xmp_focus",
    "mwg-face-preferred",
    (
        '<x:xmpmeta><mwg-rs:RegionList><rdf:Bag>'
        '<rdf:li><mwg-rs:Type>BarCode</mwg-rs:Type>'
        '<mwg-rs:Area stArea:x="0.1" stArea:y="0.1" stArea:w="0.1" stArea:h="0.1" stArea:unit="normalized"/></rdf:li>'
        '<rdf:li><mwg-rs:Type>Face</mwg-rs:Type>'
        '<mwg-rs:Area stArea:x="0.7" stArea:y="0.3" stArea:w="0.2" stArea:h="0.2" stArea:unit="normalized"/></rdf:li>'
        '</rdf:Bag></mwg-rs:RegionList></x:xmpmeta>'
    ).encode("utf-8"),
)
raw_seed(
    "parse_xmp_focus",
    "iptc-polygon-cjk-cap-2048",
    (
        '<x:xmpmeta><rdf:Description>'
        '<Iptc4xmpExt:RegionBoundary><Iptc4xmpExt:rbShape>polygon</Iptc4xmpExt:rbShape>'
        '</Iptc4xmpExt:RegionBoundary><Iptc4xmpExt:Name>'
        + ("a" * (2048 - 1 - len("RegionBoundary><Iptc4xmpExt:Name>")))
        + "日</Iptc4xmpExt:Name></rdf:Description></x:xmpmeta>"
    ).encode("utf-8"),
)
raw_seed(
    "parse_xmp_focus",
    "mwg-li-cjk-cap-4096",
    (
        '<x:xmpmeta><mwg-rs:RegionList><rdf:Bag><rdf:li><mwg-rs:Name>'
        + ("a" * (4096 - 1 - len("<rdf:li><mwg-rs:Name>")))
        + "日</mwg-rs:Name></rdf:li></rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"
    ).encode("utf-8"),
)
raw_seed(
    "parse_xmp_focus",
    "mwg-list-cjk-cap-65536",
    (
        '<x:xmpmeta><mwg-rs:RegionList><rdf:Bag><rdf:li><mwg-rs:Name>'
        + ("a" * (65536 - 1 - len("RegionList><rdf:Bag><rdf:li><mwg-rs:Name>")))
        + "日</mwg-rs:Name></rdf:li></rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"
    ).encode("utf-8"),
)

# PNG and metadata sanitizer lanes (issue #857). A `valid-` seed has to reach
# the end of its lane (`campaign_seeds_report_reachability`).
AVIF_DATA = "codecs/libavif-rs/upstream/libavif/tests/data/"
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
# `PngFraming` in fuzz/src/png.rs: bits 0-1 of the control byte.
VERBATIM, REPAIRED_CRCS, STORED_IDAT, STORED_ALL = range(4)


def split_png(data):
    """Return the `(type, payload)` chunks of a well-formed PNG."""
    assert data[:8] == PNG_SIGNATURE
    chunks, at = [], 8
    while at < len(data):
        (length,) = struct.unpack_from(">I", data, at)
        chunks.append((data[at + 4:at + 8], data[at + 8:at + 8 + length]))
        at += 12 + length
    return chunks


def join_png(chunks):
    body = b"".join(
        struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload))
        for kind, payload in chunks
    )
    return PNG_SIGNATURE + body


ADAM7 = [(0, 8, 0, 8), (4, 8, 0, 8), (0, 4, 4, 8), (2, 4, 0, 4), (0, 2, 2, 4), (1, 2, 0, 2), (0, 1, 1, 2)]
SAMPLES_PER_PIXEL = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}


def raw_scanlines(width, height, color_type, depth, interlaced):
    """Filtered scanlines that cycle through the five filter types.

    Indexed rows stay unfiltered and below index 2, so every palette admits them.
    """
    if interlaced:
        passes = [(-(-(width - x) // dx), -(-(height - y) // dy))
                  for x, dx, y, dy in ADAM7 if width > x and height > y]
    else:
        passes = [(width, height)]
    rows = bytearray()
    for pass_width, pass_height in passes:
        row_bytes = (pass_width * SAMPLES_PER_PIXEL[color_type] * depth + 7) // 8
        for _ in range(pass_height):
            start = len(rows)
            if color_type == 3:
                rows += b"\x00" + bytes((start + i) % 2 for i in range(row_bytes))
            else:
                rows.append(start % 5)
                rows += bytes((start * 7 + i * 29) & 0xFF for i in range(row_bytes))
    return bytes(rows)


def synthetic_png(color_type, depth, interlaced=False, before_idat=(), after_idat=(), size=(33, 9)):
    """A PNG for the stored framings: its IDAT chunks hold raw scanlines."""
    width, height = size
    rows = raw_scanlines(width, height, color_type, depth, interlaced)
    ihdr = struct.pack(">IIBBBBB", width, height, depth, color_type, 0, 0, int(interlaced))
    chunks = [(b"IHDR", ihdr)]
    if color_type == 3:
        chunks.append((b"PLTE", bytes(range(0, 6 * 29, 29))))
    chunks += before_idat
    # Two IDAT chunks, so the stream crosses a chunk boundary inside a row.
    chunks += [(b"IDAT", rows[:len(rows) // 2 + 1]), (b"IDAT", rows[len(rows) // 2 + 1:])]
    chunks += after_idat
    chunks.append((b"IEND", b""))
    return join_png(chunks)


def xmp_itxt(packet, compressed=False):
    """An `iTXt` XMP payload; `compressed` leaves the text raw for `STORED_ALL`."""
    return b"XML:com.adobe.xmp\x00" + bytes([int(compressed), 0]) + b"\x00\x00" + packet


def build_tiff(order, ifd0, exif):
    """TIFF bytes from `(tag, type, count, value)` entries in `order` ("<" or ">")."""
    def table(entries, offset):
        data_at = offset + 2 + 12 * len(entries) + 4
        rows, data = struct.pack(order + "H", len(entries)), b""
        for tag, kind, count, value in entries:
            if len(value) > 4:
                field = struct.pack(order + "I", data_at + len(data))
                data += value + b"\x00" * (len(value) % 2)
            else:
                field = value.ljust(4, b"\x00")
            rows += struct.pack(order + "HHI", tag, kind, count) + field
        return rows + struct.pack(order + "I", 0) + data

    def long(value):
        return struct.pack(order + "I", value)

    placeholder = sorted(ifd0 + [(0x8769, 4, 1, long(0))])
    exif_at = 8 + len(table(placeholder, 8))
    entries = sorted(ifd0 + [(0x8769, 4, 1, long(exif_at))])
    header = (b"II" if order == "<" else b"MM") + struct.pack(order + "HI", 42, 8)
    return header + table(entries, 8) + table(exif, exif_at)


def sample_tiff(order):
    """Kept rights and camera tags beside an orientation and a serial number."""
    def ascii_tag(tag, text):
        value = text.encode("ascii") + b"\x00"
        return (tag, 2, len(value), value)

    ifd0 = [
        ascii_tag(0x010F, "Maker"),
        (0x0112, 3, 1, struct.pack(order + "H", 6)),
        ascii_tag(0x0132, "2026:12:31 23:59:59"),
        ascii_tag(0x013B, "Artist"),
        ascii_tag(0x8298, "(c) Owner"),
    ]
    exif = [
        (0x829A, 5, 1, struct.pack(order + "II", 1, 125)),
        (0x8827, 3, 1, struct.pack(order + "H", 200)),
        (0x9000, 7, 4, b"0232"),
        ascii_tag(0xA431, "serial"),
        ascii_tag(0xA434, "Lens"),
    ]
    return build_tiff(order, ifd0, exif)


SAMPLE_XMP = (
    '<?xpacket begin="\ufeff" id="W5M0MpCehiHzreSzNTczkc9d"?>'
    '<x:xmpmeta xmlns:x="adobe:ns:meta/">'
    '<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">'
    '<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"'
    ' xmlns:tiff="http://ns.adobe.com/tiff/1.0/" xmlns:xmp="http://ns.adobe.com/xap/1.0/"'
    ' tiff:Orientation="6" xmp:Rating="5">'
    '<dc:creator><rdf:Seq><rdf:li>Cr&#xE9;ator &amp; Co</rdf:li></rdf:Seq></dc:creator>'
    '<dc:rights><rdf:Alt><rdf:li xml:lang="x-default"><![CDATA[(c) <Owner>]]></rdf:li></rdf:Alt></dc:rights>'
    '</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>'
).encode("utf-8")


def iim_dataset(record, dataset, value):
    return struct.pack(">BBBH", 0x1C, record, dataset, len(value)) + value


def app13(iim):
    return b"Photoshop 3.0\x00" + b"8BIM" + struct.pack(">HBBI", 0x0404, 0, 0, len(iim)) + iim


SAMPLE_IPTC = app13(
    iim_dataset(1, 90, b"\x1b%G")
    + iim_dataset(2, 80, "Aut\u00f6r".encode("utf-8"))
    + iim_dataset(2, 116, b"(c) Agency")
    + iim_dataset(2, 110, b"Credit")
    + iim_dataset(2, 5, b"Title")
    + iim_dataset(2, 120, b"Caption")
)

avif_pngs = {
    name: read(AVIF_DATA + name + ".png")
    for name in [
        "abc", "ArcTriomphe-cHRM-orig", "ArcTriomphe-cHRM-red-green-swap",
        "circle-trns-after-plte", "circle-trns-before-plte", "draw_points", "ffffcc-gamma1.6",
        "ffffcc-srgb", "ffffff-gamma2.2", "paris_icc_exif_xmp", "paris_icc_exif_xmp_at_end",
    ]
}

# Direct decoder lane: control byte = framing | rows << 2.
for index, (name, image) in enumerate(avif_pngs.items()):
    seed("png_decode", f"valid-{name}", VERBATIM, image)
    seed("png_decode", f"valid-{name}-repaired", REPAIRED_CRCS | (index % 4) << 2, image)
for color_type, depths in [(0, (1, 2, 4, 8, 16)), (2, (8, 16)), (3, (1, 2, 4, 8)), (4, (8, 16)), (6, (8, 16))]:
    for depth in depths:
        transparency = {0: b"\x00\x01", 2: b"\x00\x01\x00\x02\x00\x03", 3: b"\x80"}.get(color_type)
        trns = [(b"tRNS", transparency)] if transparency else []
        for interlaced in (False, True):
            label = f"valid-color{color_type}-depth{depth}" + ("-adam7" if interlaced else "")
            seed("png_decode", label, STORED_IDAT, synthetic_png(color_type, depth, interlaced, trns))
# Only the low bits of a `tRNS` value count below 16 bits. The first pixel is 0
# (gray) or (0, 29, 58), so ignoring that rule changes its alpha.
for color_type, depth in [(0, 1), (0, 2), (0, 4), (0, 8), (2, 8)]:
    samples = (0,) if color_type == 0 else (0, 29, 58)
    transparency = b"".join(struct.pack(">H", 0xFFFF << depth & 0xFFFF | sample) for sample in samples)
    seed("png_decode", f"valid-color{color_type}-depth{depth}-trns-unused-bits", STORED_IDAT,
         synthetic_png(color_type, depth, before_idat=[(b"tRNS", transparency)]))
every_chunk = synthetic_png(
    2, 16, False,
    before_idat=[
        (b"gAMA", struct.pack(">I", 45455)),
        (b"cHRM", struct.pack(">8I", 31270, 32900, 64000, 33000, 30000, 60000, 15000, 6000)),
        (b"sRGB", b"\x00"),
        (b"iCCP", b"icc\x00\x00" + read("tests/fixtures/icc/DisplayP3-v4.icc")),
        (b"cLLI", struct.pack(">II", 10_000_000, 4_000_000)),
        (b"mDCV", struct.pack(">8HII", 35400, 14600, 8500, 39850, 6550, 2300, 15635, 16450, 10_000_000, 1)),
        (b"pHYs", struct.pack(">IIB", 2835, 2835, 1)),
        (b"tEXt", b"Comment\x00text"),
    ],
    after_idat=[
        (b"eXIf", sample_tiff(">")),
        (b"iTXt", xmp_itxt(SAMPLE_XMP, compressed=True)),
        (b"prVt", b"private"),
    ],
)
seed("png_decode", "valid-every-chunk", STORED_ALL, every_chunk)
seed("png_decode", "apng-actl", REPAIRED_CRCS,
     synthetic_png(6, 8, before_idat=[(b"acTL", struct.pack(">II", 2, 0))]))

# Engine lane: control byte = framing | output << 2 | metadata << 4 | rendered
# ICC << 6 | inside 256x256 << 7 (`run_png_case`).
PNG_OUTPUTS = ["png", "jpeg", "webp", "jpeg-progressive"]
metadata_chunks = [(b"eXIf", sample_tiff("<")), (b"iTXt", xmp_itxt(SAMPLE_XMP))]
for output, label in enumerate(PNG_OUTPUTS):
    selector = output << 2
    seed("transcode_png", f"valid-srgb-to-{label}", selector, avif_pngs["ffffcc-srgb"])
    if label != "jpeg":  # Baseline JPEG refuses the alpha of this file.
        seed("transcode_png", f"valid-abc-to-{label}", selector | 0x80, avif_pngs["abc"])
    for policy, policy_label in [(1, "rights"), (2, "safe")]:
        seed("transcode_png", f"valid-metadata-{policy_label}-to-{label}",
             STORED_IDAT | selector | policy << 4 | 0x80, synthetic_png(2, 8, False, metadata_chunks))
    seed("transcode_png", f"valid-icc-exif-to-{label}", selector | 2 << 4 | 0x40,
         avif_pngs["paris_icc_exif_xmp_at_end"])
    seed("transcode_png", f"valid-gray16-adam7-to-{label}", STORED_IDAT | selector | 0x80,
         synthetic_png(0, 16, True))
# Alpha reaches the PNG and WebP writers; the baseline JPEG selector refuses it.
for output, name in [(0, "valid-alpha16-to-png"), (2, "valid-alpha16-to-webp"),
                     (1, "alpha16-to-jpeg"), (3, "valid-alpha16-to-jpeg-progressive")]:
    seed("transcode_png", name, STORED_IDAT | output << 2 | 0x80, synthetic_png(6, 16))
# This file keeps its EXIF and XMP in `zTXt` "Raw profile type" chunks.
seed("transcode_png", "valid-icc-raw-profile-text", 2 << 4 | 0x40, avif_pngs["paris_icc_exif_xmp"])
seed("transcode_png", "valid-trns-palette", STORED_IDAT | 0x80,
     synthetic_png(3, 8, before_idat=[(b"tRNS", b"\x80")]))
seed("transcode_png", "gray-cicp", 0, read(AVIF_DATA + "kodim03_grayscale_cicp.png"))
seed("transcode_png", "gamma-only", 0, avif_pngs["ffffff-gamma2.2"])
seed("transcode_png", "valid-hdr-pq-preserve", STORED_ALL | 3 << 4 | 0x80, synthetic_png(
    2, 16, before_idat=[
        (b"cICP", bytes([9, 16, 0, 1])),
        (b"cLLI", struct.pack(">II", 10_000_000, 4_000_000)),
        (b"mDCV", struct.pack(">8HII", 35400, 14600, 8500, 39850, 6550, 2300, 15635, 16450, 10_000_000, 1)),
    ], after_idat=[(b"iTXt", xmp_itxt(SAMPLE_XMP, compressed=True))]))


def jpeg_metadata(path):
    """The first EXIF and XMP segments and the APP13 bytes of a JPEG."""
    data, at, found = read(path), 2, {}
    while data[at] == 0xFF and data[at + 1] != 0xDA:
        length = int.from_bytes(data[at + 2:at + 4], "big")
        marker, payload = data[at + 1], data[at + 4:at + 2 + length]
        at += 2 + length
        if marker == 0xE1 and payload.startswith(b"Exif\x00\x00"):
            found.setdefault("exif", payload[6:])
        elif marker == 0xE1 and payload.startswith(b"http://ns.adobe.com/xap/1.0/\x00"):
            found.setdefault("xmp", payload[29:])
        elif marker == 0xED:
            found.setdefault("iptc", payload)
    return found


# Sanitizer lane: control byte 0 EXIF, 1 XMP, 2 IPTC, 3 all three behind two
# big-endian `u16` lengths (`split_metadata_case`). The JPEG and PNG files are
# those that `tests/metadata_preservation.rs` reads.
LANE_KINDS = {"exif": 0, "xmp": 1, "iptc": 2}
for name in ["paris_exif_xmp_icc", "paris_exif_orientation_5", "paris_extended_xmp",
             "paris_xmp_trailing_null", "dog_exif_extended_xmp_icc"]:
    for kind, payload in jpeg_metadata(AVIF_DATA + name + ".jpg").items():
        seed("sanitize_metadata", f"{name}-{kind}", LANE_KINDS[kind], payload)
for kind, payload in split_png(avif_pngs["paris_icc_exif_xmp_at_end"]):
    if kind == b"eXIf":
        seed("sanitize_metadata", "png-exif", 0, payload)
seed("sanitize_metadata", "valid-exif-little", 0, sample_tiff("<"))
seed("sanitize_metadata", "valid-exif-big-prefixed", 0, b"Exif\x00\x00" + sample_tiff(">"))
seed("sanitize_metadata", "valid-xmp", 1, SAMPLE_XMP)
# Nothing else in this packet is dropped, so the text alone has to be reported.
seed("sanitize_metadata", "valid-xmp-stray-text", 1, (
    '<x:xmpmeta xmlns:x="adobe:ns:meta/">'
    '<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">stray'
    '<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><![CDATA[stray]]>'
    '<dc:rights>(c) Owner &amp; Co</dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>'
).encode("ascii"))
seed("sanitize_metadata", "valid-iptc", 2, SAMPLE_IPTC)
seed("sanitize_metadata", "valid-all-three", 3,
     struct.pack(">HH", len(sample_tiff("<")), len(SAMPLE_XMP)) + sample_tiff("<") + SAMPLE_XMP + SAMPLE_IPTC)


def short_name(index):
    """A distinct four-letter name."""
    letters = "abcdefghijklmnopqrstuvwxyz"
    return "".join(letters[index // 26 ** place % 26] for place in range(4))


def rdf_packet(declarations, body):
    return (
        '<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF'
        f' xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"{declarations}>'
        f'{body}</rdf:RDF></x:xmpmeta>'
    ).encode("ascii")


# The shapes that once took time or memory out of proportion to their size. They
# are short here, because large seeds slow the lane down tenfold; the full-size
# inputs are in `hostile_xmp_and_iptc_within_the_limits_stay_cheap`.
seed("sanitize_metadata", "xmp-prefix-collisions", 1, rdf_packet(
    "", '<rdf:Description rdf:about="">'
    + "".join(f'<a:p xmlns:a="u{index}"/>' for index in range(40)) + "</rdf:Description>"))
seed("sanitize_metadata", "xmp-namespace-scopes", 1, rdf_packet(
    "".join(f' xmlns:{short_name(index)}="u"' for index in range(40)), "<rdf:li/>" * 40))
seed("sanitize_metadata", "xmp-long-namespace-uri", 1, rdf_packet(
    f' xmlns:a="{"u" * 600}"', '<rdf:Description rdf:about=""><a:p'
    + "".join(f' a:{short_name(index)}=""' for index in range(40)) + "/></rdf:Description>"))
seed("sanitize_metadata", "valid-iptc-many-creators", 2, app13(
    b"".join(iim_dataset(2, 80, short_name(index).encode("ascii")) for index in range(40))))


for path in sorted(out.rglob("*")):
    if path.is_file():
        print(f"{sha256(path.read_bytes()).hexdigest()}  {path.relative_to(out)}")
