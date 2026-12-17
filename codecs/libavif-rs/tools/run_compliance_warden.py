#!/usr/bin/env python3
"""Configure, build, verify Rust linkage, and run ComplianceWarden against libavif-rs.

This tool enables upstream `libavif`'s ComplianceWarden C++ bitstream-compliance
bridge (`upstream/libavif/src/compliance.cc`, validating ISOBMFF/HEIF/MIAF/AVIF/AV1
conformance) against the translated Rust `ferrisma-libavif` static archive
(`libavif.a`) without modifying any vendored upstream source files.

How it works:
1. Reads the pinned gpac/ComplianceWarden repository, commit, and `globalSpec*`
   registration exports from `upstream/libavif/ext/compliance_warden.sh` and the
   ComplianceWarden source list from `upstream/libavif/CMakeLists.txt`.
2. Clones ComplianceWarden into `codecs/libavif-rs/build/deps/compliance-warden`
   (and pinned `googletest` / `libargparse` into `build/deps/`), exports a
   disposable ComplianceWarden copy inside `<build-dir>/compliance-warden-source`,
   generates `src/cw_version.cpp`, and applies the exact upstream `globalSpec*`
   registration exports.
3. Configures upstream `libavif` via `tools/compliance-warden.cmake`, which wraps
   `tools/local-dependencies.cmake` + `tools/rust-library.cmake` so ALL core C
   `libavif` units stay replaced by Rust `libavif.a` while strictly adding
   `upstream/libavif/src/compliance.cc` (to `avif_obj`) and the ComplianceWarden
   C++ library (`compliance_warden`).
4. Audits `libavif.a`, `compile_commands.json` (accepting ONLY `rust_archive_anchor.c`
   and `upstream/libavif/src/compliance.cc` in `avif_obj`, zero core C `libavif`
   units), linker `.map` files (strict Rust symbol ownership for `avif`, `aom`,
   `dav1d`/`dav1d_kernels`, `sharpyuv`/`libsharpyuv_core`, plus `avifIsCompliant`
   owned by `compliance.cc.o`), and dynamic library closures.
5. Runs:
   - `avif_compliance_warden_test` (GoogleTest suite covering Rust-encoded AVIF
     streams across bit depths, chroma formats, alpha, grids, lossless, SharpYUV,
     CICP/CLLI/ICC/Exif/XMP/transforms, animations, progressive layers, real
     upstream PNG/JPEG/Y4M fixtures, Rust decode round-trips, and negative
     corrupted/non-compliant stream rejection),
   - CLI `avifenc` -> `avif_compliance_warden_check` -> `avifdec` pipeline
     (plus corrupted-stream CLI rejection), and
   - Optional upstream GTest regression targets linked with ComplianceWarden.
6. Writes `<build-dir>/compliance-warden-summary.json`.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from check_aom_linkage import consumer_owners
from check_aom_root_linkage import dynamic_graph

ROOT = TOOLS_DIR.parent
WORKSPACE_ROOT = ROOT.parents[1]

COMPLIANCE_WARDEN_REPO = "https://github.com/gpac/ComplianceWarden.git"
COMPLIANCE_WARDEN_REVISION = "e26973641f747cf3282004dcfb0747881207e748"

PINNED_TEST_DEPS = {
    "googletest": (
        "https://github.com/google/googletest.git",
        "52eb8108c5bdec04579160ae17225d66034bd723",
    ),
    "libargparse": (
        "https://github.com/kmurray/libargparse.git",
        "ee74d1b53bd680748af14e737378de57e2a0a954",
    ),
}

# Exact spec-registration exports from upstream/libavif/ext/compliance_warden.sh.
UPSTREAM_SPEC_EXPORTS = (
    (
        "src/specs/avif/avif.cpp",
        "extern const SpecDesc *const globalSpecAvif = &specAvif;",
    ),
    (
        "src/specs/av1_hdr10plus/av1_hdr10plus.cpp",
        "extern const SpecDesc *const globalSpecAv1Hdr10plus = &specAv1Hdr10plus;",
    ),
    (
        "src/specs/heif/heif.cpp",
        "extern const SpecDesc *const globalSpecHeif = &specHeif;",
    ),
    (
        "src/specs/isobmff/isobmff.cpp",
        "extern const SpecDesc *const globalSpecIsobmff = &specIsobmff;",
    ),
    (
        "src/specs/miaf/miaf.cpp",
        "extern const SpecDesc *const globalSpecMiaf = &specMiaf;",
    ),
)

# Exact library translation units from upstream/libavif/CMakeLists.txt under
# AVIF_ENABLE_COMPLIANCE_WARDEN (excluding src/app/cw.cpp, whose standalone
# CLI main() is replaced by src/compliance.cc).
UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES = (
    "src/app/options.cpp",
    "src/app/report_std.cpp",
    "src/app/report_json.cpp",
    "src/utils/common_boxes.cpp",
    "src/utils/tools.cpp",
    "src/utils/av1_utils.cpp",
    "src/utils/isobmff_utils.cpp",
    "src/utils/isobmff_derivations.cpp",
    "src/utils/spec_utils.cpp",
    "src/specs/av1_hdr10plus/av1_hdr10plus.cpp",
    "src/specs/avif/avif.cpp",
    "src/specs/avif/profiles.cpp",
    "src/specs/avif/utils.cpp",
    "src/specs/isobmff/isobmff.cpp",
    "src/specs/heif/heif.cpp",
    "src/specs/miaf/miaf.cpp",
    "src/specs/miaf/audio.cpp",
    "src/specs/miaf/brands.cpp",
    "src/specs/miaf/derivations.cpp",
    "src/specs/miaf/colours.cpp",
    "src/specs/miaf/num_pixels.cpp",
    "src/specs/miaf/profiles.cpp",
    "src/cw_version.cpp",
)

CORE_COMPLIANCE_TARGETS = (
    "avif_compliance_warden_test",
    "avif_compliance_warden_check",
    "avifenc",
    "avifdec",
)

UPSTREAM_GTEST_TARGETS = (
    "avifbasictest",
    "avifencodetest",
    "avifgridapitest",
    "avifcicptest",
    "avifcllitest",
    "aviflosslesstest",
    "avifmetadatatest",
)

UPSTREAM_GTEST_WITH_DATA = frozenset(
    {
        "avifencodetest",
        "aviflosslesstest",
        "avifmetadatatest",
    }
)

COMPLIANCE_BRIDGE_TARGETS = frozenset(
    {
        "avif_compliance_warden_test",
        "avif_compliance_warden_check",
    }
)

REQUIRED_RUST_CRATES = ("avif", "aom", "dav1d", "sharpyuv")
FORBIDDEN_DYNAMIC_LIBS = re.compile(r"lib(?:avif|aom|dav1d|sharpyuv)(?:[.-]|$)")
FORBIDDEN_NATIVE_ARCHIVE = re.compile(r"(?:^|/)(?:libaom|libdav1d|libsharpyuv)\.a(?:\(|$)")
ALLOWED_TEST_HARNESS_MARKERS = (
    "aviftest_helpers",
    "avifincrtest_helpers",
    "avif_apps",
    "avif_compliance_warden_",
    "avifenc",
    "avifdec",
    "avifbasictest",
    "avifencodetest",
    "avifgridapitest",
    "avifcicptest",
    "avifcllitest",
    "aviflosslesstest",
    "avifmetadatatest",
)

# CLI avifenc -> avif_compliance_warden_check -> avifdec test cases.
CLI_COMPLIANCE_CASES = (
    {
        "name": "cli_png_rgb_srgb",
        "input": "abc.png",
        "avifenc_args": ["-s", "8", "-q", "75"],
    },
    {
        "name": "cli_png_icc_profile",
        "input": "paris_icc_exif_xmp.png",
        "avifenc_args": ["-s", "8", "-q", "70", "--ignore-exif", "--ignore-xmp"],
    },
    {
        "name": "cli_png_grayscale_cicp",
        "input": "kodim03_grayscale_cicp.png",
        "avifenc_args": ["-s", "8", "-q", "75"],
    },
    {
        "name": "cli_png_16bit_to_10bit",
        "input": "weld_16bit.png",
        "avifenc_args": ["-s", "8", "-d", "10", "-q", "75"],
    },
    {
        "name": "cli_png_lossless",
        "input": "abc.png",
        "avifenc_args": ["-s", "8", "--lossless"],
    },
    {
        "name": "cli_png_sharpyuv_420",
        "input": "abc.png",
        "avifenc_args": ["-s", "8", "-y", "420", "--sharpyuv", "-q", "75"],
    },
    {
        "name": "cli_jpg_orientation_transform",
        "input": "paris_exif_orientation_5.jpg",
        "avifenc_args": ["-s", "8", "-q", "75", "--ignore-exif", "--ignore-xmp"],
    },
    {
        "name": "cli_y4m_yuv420_8bit",
        "input": "kodim03_yuv420_8bpc_384x256.y4m",
        "avifenc_args": ["-s", "8", "-q", "70"],
    },
    {
        "name": "cli_y4m_hdr_pq_cicp",
        "input": "kodim03_yuv420_8bpc_384x256.y4m",
        "avifenc_args": ["-s", "8", "-q", "70", "--cicp", "9/16/9"],
    },
)

HARNESS_TEST_CC = r"""// Generated by codecs/libavif-rs/tools/run_compliance_warden.py.
// Exercises upstream src/compliance.cc (avifIsCompliant) against AVIF streams
// encoded and decoded by the translated Rust ferrisma-libavif archive.

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <string>
#include <vector>

#include "avif/avif.h"
#include "avif/avif_cxx.h"
#include "aviftest_helpers.h"
#include "avifutil.h"
#include "gtest/gtest.h"

#if !defined(AVIF_ENABLE_COMPLIANCE_WARDEN)
#error "AVIF_ENABLE_COMPLIANCE_WARDEN must be defined"
#endif

extern "C" avifResult avifIsCompliant(const uint8_t* data, size_t size);

namespace {

using avif::DecoderPtr;
using avif::EncoderPtr;
using avif::ImagePtr;
using avif::testutil::AvifRgbImage;
using avif::testutil::AvifRwData;
using avif::testutil::CreateImage;
using avif::testutil::FillImageGradient;
using avif::testutil::kSampleExif;
using avif::testutil::kSampleXmp;

std::string TestDataPath(const std::string& filename) {
  const char* dir = std::getenv("AVIF_TEST_DATA_DIR");
  EXPECT_NE(dir, nullptr) << "AVIF_TEST_DATA_DIR environment variable must be set";
  if (dir == nullptr) {
    return filename;
  }
  std::string path(dir);
  if (!path.empty() && path.back() != '/') {
    path.push_back('/');
  }
  return path + filename;
}

std::vector<uint8_t> ReadFileBytes(const std::string& path) {
  std::ifstream file(path, std::ios::binary | std::ios::ate);
  EXPECT_TRUE(file.is_open()) << "Failed to open fixture file: " << path;
  if (!file.is_open()) {
    return {};
  }
  const std::streamsize size = file.tellg();
  file.seekg(0, std::ios::beg);
  std::vector<uint8_t> bytes(static_cast<size_t>(size));
  if (size > 0) {
    file.read(reinterpret_cast<char*>(bytes.data()), size);
  }
  return bytes;
}

void EncodeVerifyComplianceAndDecode(
    const avifImage* image,
    avifEncoder* encoder,
    avifCodecChoice decode_codec = AVIF_CODEC_CHOICE_DAV1D,
    std::vector<uint8_t>* out_encoded = nullptr) {
  AvifRwData encoded;
  ASSERT_EQ(avifEncoderWrite(encoder, image, &encoded), AVIF_RESULT_OK);
  ASSERT_GT(encoded.size, 0u);

  // Validate bitstream conformance through upstream src/compliance.cc.
  ASSERT_EQ(avifIsCompliant(encoded.data, encoded.size), AVIF_RESULT_OK);

  // Confirm Rust decoder decodes the compliant bitstream cleanly.
  DecoderPtr decoder(avifDecoderCreate());
  ASSERT_NE(decoder, nullptr);
  decoder->codecChoice = decode_codec;
  ASSERT_EQ(avifDecoderSetIOMemory(decoder.get(), encoded.data, encoded.size), AVIF_RESULT_OK);
  ASSERT_EQ(avifDecoderParse(decoder.get()), AVIF_RESULT_OK);
  ASSERT_EQ(avifDecoderNextImage(decoder.get()), AVIF_RESULT_OK);
  EXPECT_EQ(decoder->image->width, image->width);
  EXPECT_EQ(decoder->image->height, image->height);
  EXPECT_EQ(decoder->image->depth, image->depth);

  if (out_encoded != nullptr) {
    out_encoded->assign(encoded.data, encoded.data + encoded.size);
  }
}

EncoderPtr MakeFastEncoder(int quality = 70, int speed = 8) {
  EncoderPtr encoder(avifEncoderCreate());
  if (encoder != nullptr) {
    encoder->codecChoice = AVIF_CODEC_CHOICE_AOM;
    encoder->speed = speed;
    encoder->quality = quality;
    encoder->qualityAlpha = quality;
  }
  return encoder;
}

TEST(ComplianceWardenTest, StillFormatsAndBitDepths) {
  struct Config {
    int width;
    int height;
    int depth;
    avifPixelFormat format;
    avifPlanesFlags planes;
  };
  const Config configs[] = {
      {64, 48, 8, AVIF_PIXEL_FORMAT_YUV444, AVIF_PLANES_YUV},
      {64, 48, 8, AVIF_PIXEL_FORMAT_YUV422, AVIF_PLANES_YUV},
      {64, 48, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV},
      {64, 48, 8, AVIF_PIXEL_FORMAT_YUV400, AVIF_PLANES_YUV},
      {64, 48, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_ALL},
      {32, 24, 10, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_ALL},
      {32, 24, 12, AVIF_PIXEL_FORMAT_YUV444, AVIF_PLANES_YUV},
      {13, 17, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_ALL},
      {1, 1, 8, AVIF_PIXEL_FORMAT_YUV444, AVIF_PLANES_YUV},
  };

  for (const auto& cfg : configs) {
    SCOPED_TRACE(testing::Message()
                 << cfg.width << "x" << cfg.height << " depth=" << cfg.depth
                 << " fmt=" << cfg.format << " planes=" << cfg.planes);
    ImagePtr image = CreateImage(cfg.width, cfg.height, cfg.depth, cfg.format, cfg.planes);
    ASSERT_NE(image, nullptr);
    FillImageGradient(image.get());

    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    EncodeVerifyComplianceAndDecode(image.get(), encoder.get(), AVIF_CODEC_CHOICE_DAV1D);
  }
}

TEST(ComplianceWardenTest, PremultipliedAlphaAndAomDecode) {
  ImagePtr image = CreateImage(48, 32, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_ALL);
  ASSERT_NE(image, nullptr);
  FillImageGradient(image.get());
  image->alphaPremultiplied = AVIF_TRUE;

  EncoderPtr encoder = MakeFastEncoder();
  ASSERT_NE(encoder, nullptr);
  EncodeVerifyComplianceAndDecode(image.get(), encoder.get(), AVIF_CODEC_CHOICE_AOM);
}

TEST(ComplianceWardenTest, LosslessIdentityMatrix) {
  ImagePtr image = CreateImage(32, 32, 8, AVIF_PIXEL_FORMAT_YUV444, AVIF_PLANES_YUV);
  ASSERT_NE(image, nullptr);
  image->matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_IDENTITY;
  FillImageGradient(image.get());

  EncoderPtr encoder = MakeFastEncoder(AVIF_QUALITY_LOSSLESS, 8);
  ASSERT_NE(encoder, nullptr);
  EncodeVerifyComplianceAndDecode(image.get(), encoder.get());
}

TEST(ComplianceWardenTest, SharpYuvDownsampling) {
  ImagePtr image = CreateImage(64, 48, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_ALL);
  ASSERT_NE(image, nullptr);
  AvifRgbImage rgb(image.get(), 8, AVIF_RGB_FORMAT_RGBA);
  for (uint32_t y = 0; y < rgb.height; ++y) {
    uint8_t* row = rgb.pixels + y * rgb.rowBytes;
    for (uint32_t x = 0; x < rgb.width; ++x) {
      row[x * 4 + 0] = static_cast<uint8_t>((x * 7 + y * 3) & 0xFF);
      row[x * 4 + 1] = static_cast<uint8_t>((x * 5 + y * 11) & 0xFF);
      row[x * 4 + 2] = static_cast<uint8_t>((x * 13 + y * 2) & 0xFF);
      row[x * 4 + 3] = static_cast<uint8_t>(128 + ((x + y) & 0x7F));
    }
  }
  rgb.chromaDownsampling = AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV;
  ASSERT_EQ(avifImageRGBToYUV(image.get(), &rgb), AVIF_RESULT_OK);

  EncoderPtr encoder = MakeFastEncoder();
  ASSERT_NE(encoder, nullptr);
  EncodeVerifyComplianceAndDecode(image.get(), encoder.get());
}

TEST(ComplianceWardenTest, ColorSignalingClliIccAndTransforms) {
  // 1. HDR BT.2020 PQ + CLLI + transforms (irot, imir, clap).
  {
    ImagePtr image = CreateImage(64, 48, 10, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV);
    ASSERT_NE(image, nullptr);
    FillImageGradient(image.get());
    image->colorPrimaries = AVIF_COLOR_PRIMARIES_BT2020;
    image->transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084;
    image->matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_BT2020_NCL;
    image->clli.maxCLL = 1000;
    image->clli.maxPALL = 400;
    image->transformFlags = AVIF_TRANSFORM_CLAP | AVIF_TRANSFORM_IROT | AVIF_TRANSFORM_IMIR;
    image->irot.angle = 1;
    image->imir.axis = 0;
    avifCropRect crop = {8, 4, 48, 32};
    avifDiagnostics diag;
    avifDiagnosticsClearError(&diag);
    ASSERT_TRUE(avifCleanApertureBoxConvertCropRect(
        &image->clap, &crop, image->width, image->height, image->yuvFormat, &diag));

    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    EncodeVerifyComplianceAndDecode(image.get(), encoder.get());
  }

  // 2. Real ICC profile fixture (sRGB2014.icc) on 10-bit image.
  {
    const std::vector<uint8_t> icc = ReadFileBytes(TestDataPath("sRGB2014.icc"));
    ASSERT_GT(icc.size(), 128u);
    ImagePtr image = CreateImage(48, 48, 10, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV);
    ASSERT_NE(image, nullptr);
    FillImageGradient(image.get(), 17);
    image->colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
    image->transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
    image->matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_BT601;
    ASSERT_EQ(avifImageSetProfileICC(image.get(), icc.data(), icc.size()), AVIF_RESULT_OK);

    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    EncodeVerifyComplianceAndDecode(image.get(), encoder.get());
  }
}

TEST(ComplianceWardenTest, KnownPinnedComplianceWardenV33Diagnostics) {
  // Upstream pins gpac/ComplianceWarden v33 (e26973641f), which has three
  // documented false-positive/warning-as-error behaviors on valid libavif
  // outputs. Verify Rust encodes and decodes each case cleanly and that
  // ComplianceWarden reports zero errors outside those exact v33 diagnostics.

  // 1. 2x2 grid (color + alpha): zero errors in avif/heif/isobmff; v33 miaf
  // Rule #5 flags construction_method=-1 because iloc v0 omits the field.
  {
    std::vector<ImagePtr> cells;
    std::vector<const avifImage*> cell_ptrs;
    for (int i = 0; i < 4; ++i) {
      ImagePtr cell = CreateImage(64, 64, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_ALL);
      ASSERT_NE(cell, nullptr);
      FillImageGradient(cell.get(), i * 23);
      cell_ptrs.push_back(cell.get());
      cells.push_back(std::move(cell));
    }
    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    ASSERT_EQ(
        avifEncoderAddImageGrid(
            encoder.get(), 2, 2, cell_ptrs.data(), AVIF_ADD_IMAGE_FLAG_SINGLE),
        AVIF_RESULT_OK);
    AvifRwData encoded;
    ASSERT_EQ(avifEncoderFinish(encoder.get(), &encoded), AVIF_RESULT_OK);

    testing::internal::CaptureStdout();
    const avifResult cw = avifIsCompliant(encoded.data, encoded.size);
    const std::string report = testing::internal::GetCapturedStdout();
    EXPECT_EQ(cw, AVIF_RESULT_BMFF_PARSE_FAILED);
    EXPECT_NE(report.find("[avif] No errors."), std::string::npos);
    EXPECT_NE(report.find("[heif] No errors."), std::string::npos);
    EXPECT_NE(report.find("[isobmff] No errors."), std::string::npos);
    EXPECT_NE(report.find("[miaf][Rule #5] Error: construction_method=-1"), std::string::npos);

    DecoderPtr decoder(avifDecoderCreate());
    ASSERT_NE(decoder, nullptr);
    ASSERT_EQ(avifDecoderSetIOMemory(decoder.get(), encoded.data, encoded.size), AVIF_RESULT_OK);
    ASSERT_EQ(avifDecoderParse(decoder.get()), AVIF_RESULT_OK);
    ASSERT_EQ(avifDecoderNextImage(decoder.get()), AVIF_RESULT_OK);
    EXPECT_EQ(decoder->image->width, 128u);
    EXPECT_EQ(decoder->image->height, 128u);
  }

  // 2. Exif + XMP metadata: zero errors in avif/heif/isobmff; v33 miaf
  // Rule #26 counts Exif/mime infe items as displayable images needing pixi.
  {
    ImagePtr image = CreateImage(48, 32, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV);
    ASSERT_NE(image, nullptr);
    FillImageGradient(image.get());
    ASSERT_EQ(avifImageSetMetadataExif(image.get(), kSampleExif.data(), kSampleExif.size()),
              AVIF_RESULT_OK);
    ASSERT_EQ(avifImageSetMetadataXMP(image.get(), kSampleXmp.data(), kSampleXmp.size()),
              AVIF_RESULT_OK);
    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    AvifRwData encoded;
    ASSERT_EQ(avifEncoderWrite(encoder.get(), image.get(), &encoded), AVIF_RESULT_OK);

    testing::internal::CaptureStdout();
    const avifResult cw = avifIsCompliant(encoded.data, encoded.size);
    const std::string report = testing::internal::GetCapturedStdout();
    EXPECT_EQ(cw, AVIF_RESULT_BMFF_PARSE_FAILED);
    EXPECT_NE(report.find("[avif] No errors."), std::string::npos);
    EXPECT_NE(report.find("[heif] No errors."), std::string::npos);
    EXPECT_NE(report.find("[isobmff] No errors."), std::string::npos);
    EXPECT_NE(report.find("[miaf][Rule #26] Error:"), std::string::npos);
  }

  // 3. Multi-frame animation: zero errors across all 4 specs; v33 treats the 2
  // still_picture warnings as non-zero in checkComplianceStd().
  {
    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    encoder->timescale = 30;
    for (int i = 0; i < 3; ++i) {
      ImagePtr frame = CreateImage(48, 32, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV);
      ASSERT_NE(frame, nullptr);
      FillImageGradient(frame.get(), i * 31);
      ASSERT_EQ(
          avifEncoderAddImage(encoder.get(), frame.get(), 1, AVIF_ADD_IMAGE_FLAG_NONE),
          AVIF_RESULT_OK);
    }
    AvifRwData encoded;
    ASSERT_EQ(avifEncoderFinish(encoder.get(), &encoded), AVIF_RESULT_OK);

    testing::internal::CaptureStdout();
    const avifResult cw = avifIsCompliant(encoded.data, encoded.size);
    const std::string report = testing::internal::GetCapturedStdout();
    EXPECT_EQ(cw, AVIF_RESULT_BMFF_PARSE_FAILED);
    EXPECT_NE(report.find("[avif] 0 error(s), 2 warning(s)."), std::string::npos);
    EXPECT_NE(report.find("[miaf] No errors."), std::string::npos);
    EXPECT_NE(report.find("[heif] No errors."), std::string::npos);
    EXPECT_NE(report.find("[isobmff] No errors."), std::string::npos);

    DecoderPtr decoder(avifDecoderCreate());
    ASSERT_NE(decoder, nullptr);
    ASSERT_EQ(avifDecoderSetIOMemory(decoder.get(), encoded.data, encoded.size), AVIF_RESULT_OK);
    ASSERT_EQ(avifDecoderParse(decoder.get()), AVIF_RESULT_OK);
    EXPECT_EQ(decoder->imageCount, 3);
    for (int i = 0; i < 3; ++i) {
      ASSERT_EQ(avifDecoderNextImage(decoder.get()), AVIF_RESULT_OK);
    }
  }

  // 4. Progressive layered AVIF: zero errors across all 4 specs; only the 2
  // still_picture warnings in avif validation.
  {
    ImagePtr image = CreateImage(64, 48, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV);
    ASSERT_NE(image, nullptr);
    FillImageGradient(image.get());
    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    encoder->extraLayerCount = 1;
    ASSERT_EQ(avifEncoderAddImage(encoder.get(), image.get(), 1, AVIF_ADD_IMAGE_FLAG_NONE),
              AVIF_RESULT_OK);
    ASSERT_EQ(avifEncoderAddImage(encoder.get(), image.get(), 1, AVIF_ADD_IMAGE_FLAG_NONE),
              AVIF_RESULT_OK);
    AvifRwData encoded;
    ASSERT_EQ(avifEncoderFinish(encoder.get(), &encoded), AVIF_RESULT_OK);

    testing::internal::CaptureStdout();
    const avifResult cw = avifIsCompliant(encoded.data, encoded.size);
    const std::string report = testing::internal::GetCapturedStdout();
    EXPECT_EQ(cw, AVIF_RESULT_BMFF_PARSE_FAILED);
    EXPECT_NE(report.find("[avif] 0 error(s), 2 warning(s)."), std::string::npos);
    EXPECT_NE(report.find("[miaf] No errors."), std::string::npos);
    EXPECT_NE(report.find("[heif] No errors."), std::string::npos);
    EXPECT_NE(report.find("[isobmff] No errors."), std::string::npos);
  }
}

TEST(ComplianceWardenTest, UpstreamFixtureImagesRoundTrip) {
  const char* fixtures[] = {
      "abc.png",
      "paris_icc_exif_xmp.png",
      "kodim03_grayscale_cicp.png",
      "weld_16bit.png",
      "paris_exif_orientation_5.jpg",
      "kodim03_yuv420_8bpc_384x256.y4m",
  };
  for (const char* name : fixtures) {
    SCOPED_TRACE(name);
    ImagePtr image(avifImageCreateEmpty());
    ASSERT_NE(image, nullptr);
    const std::string path = TestDataPath(name);
    // Preserve ICC profiles and EXIF orientation transforms while omitting raw
    // Exif/XMP metadata items so ComplianceWarden v33's miaf Rule #26 bug does
    // not mask real container/bitstream compliance checks.
    const avifAppFileFormat fmt = avifReadImage(
        path.c_str(),
        AVIF_APP_FILE_FORMAT_UNKNOWN,
        AVIF_PIXEL_FORMAT_NONE,
        0,
        AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        AVIF_FALSE,
        AVIF_TRUE,
        AVIF_TRUE,
        AVIF_FALSE,
        AVIF_FALSE,
        AVIF_DEFAULT_IMAGE_SIZE_LIMIT,
        image.get(),
        nullptr,
        nullptr,
        nullptr);
    ASSERT_NE(fmt, AVIF_APP_FILE_FORMAT_UNKNOWN) << "Failed to read fixture " << path;

    EncoderPtr encoder = MakeFastEncoder();
    ASSERT_NE(encoder, nullptr);
    EncodeVerifyComplianceAndDecode(image.get(), encoder.get());
  }
}

TEST(ComplianceWardenTest, RejectsCorruptedAndNonCompliantStreams) {
  // Produce a real compliant Rust-encoded baseline AVIF to mutate.
  ImagePtr image = CreateImage(32, 32, 8, AVIF_PIXEL_FORMAT_YUV420, AVIF_PLANES_YUV);
  ASSERT_NE(image, nullptr);
  FillImageGradient(image.get());
  EncoderPtr encoder = MakeFastEncoder();
  ASSERT_NE(encoder, nullptr);
  std::vector<uint8_t> valid;
  EncodeVerifyComplianceAndDecode(image.get(), encoder.get(), AVIF_CODEC_CHOICE_DAV1D, &valid);
  ASSERT_GT(valid.size(), 64u);

  // 1. Corrupted ftyp major + compatible brands (violates AVIF/MIAF/HEIF brand rules).
  {
    std::vector<uint8_t> bad_brand(valid);
    ASSERT_EQ(std::memcmp(bad_brand.data() + 4, "ftyp", 4), 0);
    std::memcpy(bad_brand.data() + 8, "XXXX", 4);
    const uint32_t ftyp_size = (static_cast<uint32_t>(bad_brand[0]) << 24) |
                               (static_cast<uint32_t>(bad_brand[1]) << 16) |
                               (static_cast<uint32_t>(bad_brand[2]) << 8) |
                               static_cast<uint32_t>(bad_brand[3]);
    ASSERT_LE(ftyp_size, bad_brand.size());
    for (uint32_t pos = 16; pos + 4 <= ftyp_size; pos += 4) {
      std::memcpy(bad_brand.data() + pos, "XXXX", 4);
    }
    EXPECT_EQ(avifIsCompliant(bad_brand.data(), bad_brand.size()), AVIF_RESULT_BMFF_PARSE_FAILED);
  }

  // 2. Corrupted av1C seq_profile / seq_level_idx_0 byte (mismatches AV1 Sequence
  // Header OBU and violates AVIF Baseline Profile Main Profile / level <= 5.1).
  {
    std::vector<uint8_t> bad_av1c(valid);
    bool patched = false;
    for (size_t i = 4; i + 8 < bad_av1c.size(); ++i) {
      if (std::memcmp(bad_av1c.data() + i, "av1C", 4) == 0) {
        bad_av1c[i + 5] = 0x5f;  // seq_profile=2 (Professional), seq_level_idx_0=31.
        patched = true;
        break;
      }
    }
    ASSERT_TRUE(patched) << "Expected an av1C box in Rust-encoded AVIF";
    EXPECT_EQ(avifIsCompliant(bad_av1c.data(), bad_av1c.size()), AVIF_RESULT_BMFF_PARSE_FAILED);
  }

  // 3. Missing required pixi property (mutate pixi fourcc -> violates MIAF Rule #26).
  {
    std::vector<uint8_t> bad_pixi(valid);
    bool patched = false;
    for (size_t i = 4; i + 8 < bad_pixi.size(); ++i) {
      if (std::memcmp(bad_pixi.data() + i, "pixi", 4) == 0) {
        std::memcpy(bad_pixi.data() + i, "xxxx", 4);
        patched = true;
        break;
      }
    }
    ASSERT_TRUE(patched) << "Expected a pixi box in Rust-encoded AVIF";
    EXPECT_EQ(avifIsCompliant(bad_pixi.data(), bad_pixi.size()), AVIF_RESULT_BMFF_PARSE_FAILED);
  }

  // 4. Valid ISOBMFF ftyp-only file missing required meta/mdat boxes.
  {
    const uint32_t ftyp_size = (static_cast<uint32_t>(valid[0]) << 24) |
                               (static_cast<uint32_t>(valid[1]) << 16) |
                               (static_cast<uint32_t>(valid[2]) << 8) |
                               static_cast<uint32_t>(valid[3]);
    ASSERT_LE(ftyp_size, valid.size());
    EXPECT_EQ(avifIsCompliant(valid.data(), ftyp_size), AVIF_RESULT_BMFF_PARSE_FAILED);
  }

  // 5. Box-framing errors: ComplianceWarden ENSURE() terminates with exit(1).
  EXPECT_EXIT(
      static_cast<void>(avifIsCompliant(valid.data(), valid.size() / 2)),
      testing::ExitedWithCode(1),
      "BitReader::sub\\(\\): overflow");
  {
    std::vector<uint8_t> bad_size(valid);
    bad_size[0] = 0x7f;
    bad_size[1] = 0xff;
    bad_size[2] = 0xff;
    bad_size[3] = 0xff;
    EXPECT_EXIT(
        static_cast<void>(avifIsCompliant(bad_size.data(), bad_size.size())),
        testing::ExitedWithCode(1),
        "BitReader::sub\\(\\): overflow");
  }
}

}  // namespace
"""

HARNESS_CHECK_CC = r"""// Generated by codecs/libavif-rs/tools/run_compliance_warden.py.
// CLI compliance verifier exercising upstream src/compliance.cc (avifIsCompliant)
// and Rust avifDecoder on .avif files (including outputs from avifenc).

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <string>
#include <vector>

#include "avif/internal.h"

#if !defined(AVIF_ENABLE_COMPLIANCE_WARDEN)
#error "AVIF_ENABLE_COMPLIANCE_WARDEN must be defined"
#endif

int main(int argc, char** argv) {
  bool expect_fail = false;
  bool verify_decode = true;
  std::string path;

  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--expect-fail") == 0) {
      expect_fail = true;
      verify_decode = false;
    } else if (std::strcmp(argv[i], "--no-decode") == 0) {
      verify_decode = false;
    } else if (path.empty()) {
      path = argv[i];
    } else {
      std::fprintf(stderr, "Unexpected argument: %s\n", argv[i]);
      return 2;
    }
  }
  if (path.empty()) {
    std::fprintf(stderr, "Usage: %s [--expect-fail] [--no-decode] <file.avif>\n", argv[0]);
    return 2;
  }

  std::ifstream file(path, std::ios::binary | std::ios::ate);
  if (!file.is_open()) {
    std::fprintf(stderr, "Failed to open %s\n", path.c_str());
    return 2;
  }
  const std::streamsize size = file.tellg();
  file.seekg(0, std::ios::beg);
  std::vector<uint8_t> bytes(size > 0 ? static_cast<size_t>(size) : 0u);
  if (size > 0) {
    file.read(reinterpret_cast<char*>(bytes.data()), size);
  }

  const uint8_t dummy = 0;
  const uint8_t* ptr = bytes.empty() ? &dummy : bytes.data();
  const avifResult compliance = avifIsCompliant(ptr, bytes.size());

  if (expect_fail) {
    if (compliance == AVIF_RESULT_OK) {
      std::fprintf(stderr, "Expected compliance failure for %s, but avifIsCompliant returned OK\n",
                   path.c_str());
      return 1;
    }
    std::printf("OK: expected compliance rejection (%s) for %s\n",
                avifResultToString(compliance), path.c_str());
    return 0;
  }

  if (compliance != AVIF_RESULT_OK) {
    std::fprintf(stderr, "ComplianceWarden rejected %s: %s\n",
                 path.c_str(), avifResultToString(compliance));
    return 1;
  }

  if (verify_decode) {
    avifDecoder* decoder = avifDecoderCreate();
    if (decoder == nullptr) {
      std::fprintf(stderr, "avifDecoderCreate failed\n");
      return 1;
    }
    avifResult res = avifDecoderSetIOMemory(decoder, bytes.data(), bytes.size());
    if (res == AVIF_RESULT_OK) {
      res = avifDecoderParse(decoder);
    }
    if (res == AVIF_RESULT_OK) {
      res = avifDecoderNextImage(decoder);
    }
    if (res != AVIF_RESULT_OK) {
      std::fprintf(stderr, "Rust avifDecoder failed on %s: %s\n",
                   path.c_str(), avifResultToString(res));
      avifDecoderDestroy(decoder);
      return 1;
    }
    std::printf("OK: compliant and decoded %s (%ux%u, %u-bit, %d frame(s))\n",
                path.c_str(),
                decoder->image->width,
                decoder->image->height,
                decoder->image->depth,
                decoder->imageCount);
    avifDecoderDestroy(decoder);
  }
  return 0;
}
"""


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def detect_host_target(system: str | None = None, machine: str | None = None) -> tuple[str, str]:
    host_system = platform.system() if system is None else system
    host_machine = platform.machine() if machine is None else machine
    if (host_system, host_machine) == ("Darwin", "arm64"):
        return "macos", "aarch64-apple-darwin"
    if (host_system, host_machine) == ("Linux", "x86_64"):
        return "linux", "x86_64-unknown-linux-gnu"
    raise ValueError(
        f"Unsupported native host {host_system}/{host_machine}; "
        "libavif-rs requires macOS ARM64 or GNU Linux x86-64"
    )


def read_upstream_compliance_pin(
    script_path: Path | None = None,
) -> dict[str, object]:
    """Read pinned ComplianceWarden repo, commit, and globalSpec exports from upstream."""
    path = script_path or (ROOT / "upstream/libavif/ext/compliance_warden.sh")
    text = path.read_text()
    repo_match = re.search(r"git\s+clone\s+(\S+)", text)
    rev_match = re.search(r"git\s+checkout\s+([0-9a-f]{40})", text)
    if not repo_match or not rev_match:
        raise SystemExit(f"Could not parse ComplianceWarden repo/revision from {path}")
    exports = tuple(
        (rel_path, line.strip())
        for line, rel_path in re.findall(
            r'printf\s+"([^"\\]+)\\n"\s+>>\s+ComplianceWarden/(\S+)',
            text,
        )
    )
    if not exports:
        raise SystemExit(f"Could not parse globalSpec exports from {path}")
    return {
        "repo": repo_match.group(1),
        "revision": rev_match.group(1),
        "spec_exports": exports,
    }


def read_upstream_compliance_sources(
    cmake_lists_path: Path | None = None,
) -> tuple[str, ...]:
    """Read the ComplianceWarden .cpp list from upstream/libavif/CMakeLists.txt."""
    path = cmake_lists_path or (ROOT / "upstream/libavif/CMakeLists.txt")
    text = path.read_text()
    block_match = re.search(
        r"list\(\s*APPEND\s+AVIF_SRCS\s+src/compliance\.cc(.*?)\)",
        text,
        re.S,
    )
    if not block_match:
        raise SystemExit(f"Could not find ComplianceWarden AVIF_SRCS list in {path}")
    block = block_match.group(1)
    sources = tuple(
        rel
        for rel in re.findall(r"ext/ComplianceWarden/(src/\S+\.cpp)", block)
        if rel != "src/app/cw.cpp"
    )
    if not sources:
        raise SystemExit(f"No ComplianceWarden sources parsed from {path}")
    return sources


def read_upstream_test_dep_pins(
    modules_dir: Path | None = None,
) -> dict[str, str]:
    base = modules_dir or (ROOT / "upstream/libavif/cmake/Modules")
    gtest_match = re.search(
        r"set\(AVIF_GTEST_GIT_TAG\s+([^\s)]+)\)",
        (base / "LocalGTest.cmake").read_text(),
    )
    argparse_match = re.search(
        r"set\(AVIF_LIBARGPARSE_GIT_TAG\s+([^\s)]+)\)",
        (base / "LocalLibargparse.cmake").read_text(),
    )
    if not gtest_match or not argparse_match:
        raise SystemExit(f"Could not read gtest/libargparse pins from {base}")
    return {
        "googletest_tag": gtest_match.group(1),
        "libargparse_revision": argparse_match.group(1),
    }


def resolve_targets(
    requested: list[str] | None = None,
    *,
    include_upstream_gtest: bool = True,
) -> list[str]:
    available = CORE_COMPLIANCE_TARGETS + UPSTREAM_GTEST_TARGETS
    available_set = set(available)
    if requested:
        items: list[str] = []
        for raw in requested:
            for part in raw.split(","):
                name = part.strip()
                if name:
                    items.append(name)
        unknown = sorted(set(items) - available_set)
        if unknown:
            raise ValueError(f"Unknown ComplianceWarden target(s): {', '.join(unknown)}")
        selected = list(dict.fromkeys(items))
        if not selected:
            raise ValueError("No ComplianceWarden targets selected")
        return selected
    if include_upstream_gtest:
        return list(available)
    return list(CORE_COMPLIANCE_TARGETS)


def resolve_compilers(
    c_compiler: str | None = None,
    cxx_compiler: str | None = None,
) -> tuple[str | None, str | None]:
    if bool(c_compiler) != bool(cxx_compiler):
        raise ValueError("--c-compiler and --cxx-compiler must be provided together")
    return c_compiler, cxx_compiler


def default_build_dir(
    profile: str,
    host_name: str,
    features: list[str],
    root: Path = ROOT,
) -> Path:
    suffix = f"{host_name}-{profile}"
    if features:
        suffix += "-" + "-".join(features)
    return root / "build" / f"compliance-warden-{suffix}"


def default_archive_path(
    profile: str,
    cargo_target_dir: Path | None = None,
    workspace_root: Path = WORKSPACE_ROOT,
) -> Path:
    base = cargo_target_dir or Path(os.environ.get("CARGO_TARGET_DIR", workspace_root / "target"))
    return base / profile / "libavif.a"


def build_cargo_command(
    profile: str,
    features: list[str],
    cargo_target_dir: Path | None = None,
) -> list[str]:
    command = [
        "cargo",
        "rustc",
        "-p",
        "ferrisma-libavif",
        "--locked",
        "--lib",
        "--crate-type",
        "staticlib",
    ]
    if profile == "release":
        command.append("--release")
    all_features = ["c-abi", *(feature for feature in features if feature != "c-abi")]
    command += ["--features", ",".join(all_features)]
    if cargo_target_dir is not None:
        command += ["--target-dir", str(cargo_target_dir)]
    return command


def build_cmake_configure_command(
    *,
    source_dir: Path,
    cmake_build_dir: Path,
    archive_path: Path,
    compliance_warden_source_dir: Path,
    harness_dir: Path,
    googletest_dir: Path,
    libargparse_dir: Path,
    profile: str,
    features: list[str],
    root: Path = ROOT,
    c_compiler: str | None = None,
    cxx_compiler: str | None = None,
) -> list[str]:
    if profile not in ("release", "debug"):
        raise ValueError(f"Unsupported profile: {profile}")

    feature_set = set(features)
    command = [
        "cmake",
        "-S",
        str(source_dir),
        "-B",
        str(cmake_build_dir),
        "-G",
        "Ninja",
        f"-DCMAKE_BUILD_TYPE={'Debug' if profile == 'debug' else 'Release'}",
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON",
        "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
        "-DCMAKE_C_FLAGS=-ffp-contract=off",
        "-DBUILD_SHARED_LIBS=OFF",
        "-DAVIF_BUILD_TESTS=ON",
        "-DAVIF_BUILD_APPS=ON",
        "-DAVIF_GTEST=LOCAL",
        "-DAVIF_FUZZTEST=OFF",
        "-DAVIF_ENABLE_WERROR=OFF",
        # Keep upstream's ext/ComplianceWarden path check OFF so upstream/ stays
        # untouched; tools/compliance-warden.cmake injects src/compliance.cc and
        # the prepared ComplianceWarden sources from build/.
        "-DAVIF_ENABLE_COMPLIANCE_WARDEN=OFF",
        "-DAVIF_CODEC_AOM=SYSTEM",
        "-DAVIF_CODEC_DAV1D=SYSTEM",
        "-DAVIF_LIBSHARPYUV=SYSTEM",
        f"-DAVIF_LIBYUV={'SYSTEM' if 'libyuv' in feature_set else 'OFF'}",
        "-DAVIF_LIBXML2=SYSTEM",
        f"-DAVIF_ENABLE_EXPERIMENTAL_MINI={'ON' if 'mini' in feature_set else 'OFF'}",
        f"-DAVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI={'ON' if 'extended-pixi' in feature_set else 'OFF'}",
        "-DLIBAVIF_RS_AOM_IN_RUST=ON",
        "-DCMAKE_DISABLE_FIND_PACKAGE_aom=TRUE",
        f"-DLIBAVIF_RS_ARCHIVE={archive_path}",
        f"-DLIBAVIF_RS_NATIVE_DEPENDENCY_ROOT={root}",
        f"-DLIBAVIF_RS_COMPLIANCE_WARDEN_SOURCE_DIR={compliance_warden_source_dir}",
        f"-DLIBAVIF_RS_COMPLIANCE_WARDEN_HARNESS_DIR={harness_dir}",
        f"-DCMAKE_PROJECT_libavif_INCLUDE={root / 'tools/compliance-warden.cmake'}",
        # Satisfy Finddav1d / Findlibsharpyuv without requiring native system
        # codec installs; rust-library.cmake removes dav1d/sharpyuv from link
        # requirements and supplies both from LIBAVIF_RS_ARCHIVE.
        f"-DDAV1D_LIBRARY={archive_path}",
        f"-DDAV1D_INCLUDE_DIR={root / 'upstream/dav1d/include'}",
        f"-DLIBSHARPYUV_LIBRARY={archive_path}",
        f"-DLIBSHARPYUV_INCLUDE_DIR={root / 'upstream/libwebp'}",
        f"-DFETCHCONTENT_SOURCE_DIR_GOOGLETEST={googletest_dir}",
        f"-DFETCHCONTENT_SOURCE_DIR_LIBARGPARSE={libargparse_dir}",
        "-DFETCHCONTENT_FULLY_DISCONNECTED=ON",
    ]
    if c_compiler and cxx_compiler:
        command += [
            f"-DCMAKE_C_COMPILER={c_compiler}",
            f"-DCMAKE_CXX_COMPILER={cxx_compiler}",
        ]
    return command


def build_cmake_build_command(
    cmake_build_dir: Path,
    targets: list[str],
    jobs: int,
) -> list[str]:
    return [
        "cmake",
        "--build",
        str(cmake_build_dir),
        "-j",
        str(jobs),
        "--target",
        *targets,
    ]


def apply_upstream_compliance_warden_prep(
    export_dir: Path,
    version_line: str,
) -> dict[str, object]:
    """Generate cw_version.cpp and apply the exact upstream globalSpec* exports."""
    version_file = export_dir / "src/cw_version.cpp"
    version_file.parent.mkdir(parents=True, exist_ok=True)
    normalized_version = version_line.strip() + "\n"
    version_file.write_text(normalized_version, encoding="utf-8")

    applied: list[dict[str, str]] = []
    for rel_path, export_line in UPSTREAM_SPEC_EXPORTS:
        target = export_dir / rel_path
        if not target.is_file():
            raise SystemExit(f"Expected ComplianceWarden file missing: {target}")
        text = target.read_text(encoding="utf-8")
        if export_line not in text:
            if text and not text.endswith("\n"):
                text += "\n"
            text += export_line + "\n"
            target.write_text(text, encoding="utf-8")
        applied.append({"file": rel_path, "append": export_line})

    for rel_source in UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES:
        if not (export_dir / rel_source).is_file():
            raise SystemExit(
                f"Expected ComplianceWarden source missing after prep: {export_dir / rel_source}"
            )

    payload = {
        "revision": COMPLIANCE_WARDEN_REVISION,
        "version_line": version_line.strip(),
        "spec_exports": applied,
    }
    payload["patch_sha256"] = hashlib.sha256(
        json.dumps(payload, sort_keys=True).encode("utf-8")
    ).hexdigest()
    return payload


def _read_compliance_warden_version_line(deps_checkout: Path) -> str:
    version_script = deps_checkout / "scripts/version.sh"
    if version_script.is_file():
        proc = subprocess.run(
            ["bash", str(version_script)],
            cwd=deps_checkout,
            text=True,
            capture_output=True,
        )
        if proc.returncode == 0 and proc.stdout.strip().startswith("const char* g_version ="):
            return proc.stdout.strip()
    short_rev = COMPLIANCE_WARDEN_REVISION[:7]
    return f'const char* g_version = "UNKNOWN-HEAD-rev{short_rev}";'


def ensure_pinned_repo(
    deps_checkout: Path,
    repo_url: str,
    revision: str,
    *,
    fetch_deps: bool,
    name: str,
) -> None:
    if not deps_checkout.exists():
        if not fetch_deps:
            raise SystemExit(
                f"Missing pinned {name} checkout at {deps_checkout}; rerun with --fetch-deps"
            )
        deps_checkout.parent.mkdir(parents=True, exist_ok=True)
        run_cmd(["git", "clone", "--no-checkout", repo_url, deps_checkout])
        run_cmd(["git", "-C", deps_checkout, "checkout", "--detach", revision])

    actual = subprocess.check_output(
        ["git", "-C", str(deps_checkout), "rev-parse", "HEAD"],
        text=True,
    ).strip()
    if actual != revision:
        raise SystemExit(
            f"Unexpected {name} revision at {deps_checkout}: {actual}; expected {revision}"
        )


def prepare_compliance_warden_source(
    deps_checkout: Path,
    export_dir: Path,
    *,
    fetch_deps: bool,
) -> dict[str, object]:
    pin = read_upstream_compliance_pin()
    if pin["repo"] != COMPLIANCE_WARDEN_REPO or pin["revision"] != COMPLIANCE_WARDEN_REVISION:
        raise SystemExit(
            f"Upstream compliance_warden.sh pin ({pin['repo']}@{pin['revision']}) "
            f"differs from pinned {COMPLIANCE_WARDEN_REPO}@{COMPLIANCE_WARDEN_REVISION}"
        )
    if pin["spec_exports"] != UPSTREAM_SPEC_EXPORTS:
        raise SystemExit("Upstream compliance_warden.sh globalSpec exports changed")
    upstream_sources = read_upstream_compliance_sources()
    if upstream_sources != UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES:
        raise SystemExit("Upstream CMakeLists.txt ComplianceWarden source list changed")

    ensure_pinned_repo(
        deps_checkout,
        COMPLIANCE_WARDEN_REPO,
        COMPLIANCE_WARDEN_REVISION,
        fetch_deps=fetch_deps,
        name="ComplianceWarden",
    )

    version_line = _read_compliance_warden_version_line(deps_checkout)
    expected_payload = {
        "revision": COMPLIANCE_WARDEN_REVISION,
        "version_line": version_line.strip(),
        "spec_exports": [
            {"file": rel_path, "append": export_line}
            for rel_path, export_line in UPSTREAM_SPEC_EXPORTS
        ],
    }
    expected_digest = hashlib.sha256(
        json.dumps(expected_payload, sort_keys=True).encode("utf-8")
    ).hexdigest()

    stamp_path = export_dir / ".libavif-rs-compliance-warden-patch.json"
    if stamp_path.is_file():
        recorded = json.loads(stamp_path.read_text(encoding="utf-8"))
        if (
            recorded.get("revision") == COMPLIANCE_WARDEN_REVISION
            and recorded.get("patch_sha256") == expected_digest
        ):
            return recorded
        shutil.rmtree(export_dir)

    export_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryFile() as archive_file:
        run_cmd(
            ["git", "-C", deps_checkout, "archive", COMPLIANCE_WARDEN_REVISION],
            stdout=archive_file,
        )
        archive_file.seek(0)
        with tarfile.open(fileobj=archive_file) as members:
            if sys.version_info >= (3, 12):
                members.extractall(export_dir, filter="data")
            else:
                members.extractall(export_dir)

    record = apply_upstream_compliance_warden_prep(export_dir, version_line)
    stamp_path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return record


def write_harness_sources(harness_dir: Path) -> dict[str, Path]:
    harness_dir.mkdir(parents=True, exist_ok=True)
    test_src = harness_dir / "avif_compliance_warden_test.cc"
    check_src = harness_dir / "avif_compliance_warden_check.cc"
    if not test_src.is_file() or test_src.read_text(encoding="utf-8") != HARNESS_TEST_CC:
        test_src.write_text(HARNESS_TEST_CC, encoding="utf-8")
    if not check_src.is_file() or check_src.read_text(encoding="utf-8") != HARNESS_CHECK_CC:
        check_src.write_text(HARNESS_CHECK_CC, encoding="utf-8")
    return {"test": test_src, "check": check_src}


def verify_compile_commands(cmake_build_dir: Path) -> dict[str, object]:
    """Verify avif_obj compiles ONLY rust_archive_anchor.c + src/compliance.cc.

    Every core C libavif translation unit must remain uncompiled (0 units),
    and ComplianceWarden C++ sources must come from the disposable build export
    rather than upstream/.
    """
    compile_db = cmake_build_dir / "compile_commands.json"
    if not compile_db.is_file():
        raise SystemExit(f"Missing CMake compilation database: {compile_db}")
    entries = json.loads(compile_db.read_text(encoding="utf-8"))

    avif_obj_files = sorted(
        entry["file"].replace("\\", "/")
        for entry in entries
        if "avif_obj.dir" in entry.get("command", "")
    )
    avif_obj_names = sorted(Path(p).name for p in avif_obj_files)
    if avif_obj_names != ["compliance.cc", "rust_archive_anchor.c"]:
        raise SystemExit(
            f"Unexpected translation units compiled into avif_obj: {avif_obj_files} "
            "(expected strictly rust_archive_anchor.c and src/compliance.cc)"
        )

    compliance_units = [p for p in avif_obj_files if p.endswith("/upstream/libavif/src/compliance.cc")]
    if len(compliance_units) != 1:
        raise SystemExit(
            f"Expected upstream/libavif/src/compliance.cc in avif_obj, got: {avif_obj_files}"
        )

    forbidden_c = [
        entry["file"]
        for entry in entries
        if (
            "/upstream/libavif/src/" in entry["file"].replace("\\", "/")
            and not entry["file"].replace("\\", "/").endswith("/upstream/libavif/src/compliance.cc")
        )
        or "/upstream/libavif/third_party/libyuv/" in entry["file"].replace("\\", "/")
        or "/upstream/libavif/ext/ComplianceWarden/" in entry["file"].replace("\\", "/")
    ]
    if forbidden_c:
        raise SystemExit(
            f"Forbidden original C libavif/libyuv or upstream ext/ComplianceWarden sources compiled: {forbidden_c}"
        )

    cw_units = sorted(
        entry["file"].replace("\\", "/")
        for entry in entries
        if "compliance_warden.dir" in entry.get("command", "")
    )
    if len(cw_units) != len(UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES):
        raise SystemExit(
            f"Expected {len(UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES)} ComplianceWarden "
            f"C++ units compiled, found {len(cw_units)}"
        )

    return {
        "compile_commands_sha256": digest(compile_db),
        "avif_obj_units": avif_obj_files,
        "compliance_bridge_units": compliance_units,
        "compliance_warden_cpp_units": len(cw_units),
        "c_libavif_units_compiled": 0,
    }


def _member_matches_crate(member: str, crate: str) -> bool:
    if not member.endswith(".rcgu.o"):
        return False
    return member.startswith(f"{crate}.") or member.startswith(f"{crate}-")


def verify_rust_archive(archive_path: Path) -> dict[str, object]:
    if not archive_path.is_file():
        raise SystemExit(f"Missing Rust static archive: {archive_path}")
    members = subprocess.check_output(["ar", "-t", str(archive_path)], text=True).splitlines()
    crate_units: dict[str, int] = {}
    for crate in REQUIRED_RUST_CRATES:
        count = sum(1 for name in members if _member_matches_crate(name, crate))
        if count == 0:
            raise SystemExit(
                f"Rust archive {archive_path} is missing codegen units for crate '{crate}'"
            )
        crate_units[crate] = count
    suspicious_c = [
        name
        for name in members
        if re.search(r"(?:^|/)(?:avif|aom|dav1d|sharpyuv)[^/]*\.c\.o$", name)
    ]
    if suspicious_c:
        raise SystemExit(f"Unexpected C object members inside Rust archive: {suspicious_c}")
    return {
        "path": str(archive_path),
        "sha256": digest(archive_path),
        "member_count": len(members),
        "rust_codegen_units": crate_units,
    }


def _is_rust_member(owner: str, archive_prefix: str, crate: str) -> bool:
    if not owner.startswith(f"{archive_prefix}(") or not owner.endswith(".rcgu.o)"):
        return False
    member = owner[len(archive_prefix) + 1 : -1]
    return _member_matches_crate(member, crate)


def _is_compliance_cc_owner(owner: str) -> bool:
    normalized = owner.replace("\\", "/")
    return (
        normalized.endswith("compliance.cc.o")
        or normalized.endswith("(compliance.cc.o)")
        or "compliance.cc.o)" in normalized
    )


def _is_compliance_warden_owner(owner: str) -> bool:
    normalized = owner.replace("\\", "/")
    return "libcompliance_warden.a(" in normalized or "compliance_warden.dir/" in normalized


def _is_allowed_test_harness_owner(owner: str) -> bool:
    return any(marker in owner for marker in ALLOWED_TEST_HARNESS_MARKERS)


def verify_binary_linkage(
    binary_path: Path,
    archive_path: Path,
    *,
    link_map_path: Path | None = None,
    check_dynamic: bool = True,
    require_compliance_bridge: bool = False,
) -> dict[str, object]:
    binary = binary_path.resolve()
    archive = archive_path.resolve()
    link_map = (link_map_path or Path(str(binary) + ".map")).resolve()
    if not binary.is_file():
        raise SystemExit(f"Missing built executable: {binary}")
    if not link_map.is_file():
        raise SystemExit(f"Missing linker map for executable: {link_map}")

    owners, objects = consumer_owners(link_map)
    archive_prefix = str(archive)

    for obj in objects:
        normalized = obj.replace("\\", "/")
        if FORBIDDEN_NATIVE_ARCHIVE.search(normalized):
            raise SystemExit(
                f"Forbidden native C codec archive loaded into {binary.name}: {obj}"
            )
        if (
            "avif_obj.dir" in normalized
            and not normalized.endswith("rust_archive_anchor.c.o")
            and not normalized.endswith("compliance.cc.o")
        ):
            raise SystemExit(
                f"Forbidden C libavif object loaded into {binary.name}: {obj}"
            )

    rust_counts: dict[str, int] = {}
    for crate in REQUIRED_RUST_CRATES:
        rust_counts[crate] = sum(
            1 for owner in owners.values() if _is_rust_member(owner, archive_prefix, crate)
        )
    if rust_counts["avif"] == 0:
        raise SystemExit(
            f"Executable {binary.name} loaded zero Rust libavif symbols from {archive}"
        )

    compliance_owner = owners.get("avifIsCompliant")
    if compliance_owner is not None and not _is_compliance_cc_owner(compliance_owner):
        raise SystemExit(
            f"avifIsCompliant in {binary.name} is not owned by src/compliance.cc: {compliance_owner}"
        )
    cw_symbol_count = sum(1 for owner in owners.values() if _is_compliance_warden_owner(owner))
    if require_compliance_bridge:
        if compliance_owner is None:
            raise SystemExit(
                f"Compliance executable {binary.name} did not load avifIsCompliant from src/compliance.cc"
            )
        if cw_symbol_count == 0:
            raise SystemExit(
                f"Compliance executable {binary.name} loaded zero ComplianceWarden library symbols"
            )

    foreign_avif = [
        (sym, owner)
        for sym, owner in owners.items()
        if sym.startswith("avif")
        and not _is_rust_member(owner, archive_prefix, "avif")
        and not _is_allowed_test_harness_owner(owner)
        and not (sym == "avifIsCompliant" and _is_compliance_cc_owner(owner))
    ]
    if foreign_avif:
        sample = ", ".join(f"{sym}={owner}" for sym, owner in foreign_avif[:5])
        raise SystemExit(
            f"Non-Rust libavif symbol(s) loaded into {binary.name}: {sample}"
        )

    for prefix, crate, allowed_crates in (
        ("aom_", "aom", ("aom",)),
        ("dav1d_", "dav1d", ("dav1d", "dav1d_kernels")),
        ("SharpYuv", "sharpyuv", ("sharpyuv", "libsharpyuv_core")),
    ):
        foreign_codec = [
            (sym, owner)
            for sym, owner in owners.items()
            if sym.startswith(prefix)
            and not any(
                _is_rust_member(owner, archive_prefix, allowed)
                for allowed in allowed_crates
            )
        ]
        if foreign_codec:
            sample = ", ".join(f"{sym}={owner}" for sym, owner in foreign_codec[:5])
            raise SystemExit(
                f"Non-Rust {crate} symbol(s) loaded into {binary.name}: {sample}"
            )

    dyn_graph: dict[str, list[str]] = {}
    if check_dynamic:
        dyn_graph = dynamic_graph(binary)
        for dep_path, imports in dyn_graph.items():
            for lib in imports:
                if FORBIDDEN_DYNAMIC_LIBS.search(Path(lib).name):
                    raise SystemExit(
                        f"Forbidden dynamic codec library in {binary.name}: {dep_path} -> {lib}"
                    )

    return {
        "executable": binary.name,
        "executable_sha256": digest(binary),
        "map_sha256": digest(link_map),
        "rust_symbols_loaded": rust_counts,
        "compliance_bridge_loaded": compliance_owner is not None,
        "compliance_bridge_owner": compliance_owner,
        "compliance_warden_symbols_loaded": cw_symbol_count,
        "dynamic_dependency_nodes": len(dyn_graph),
        "forbidden_native_dependencies": 0,
    }


def binary_path_for_target(cmake_build_dir: Path, target: str) -> Path:
    if target in ("avifenc", "avifdec", "avif_compliance_warden_check"):
        return cmake_build_dir / target
    return cmake_build_dir / "tests" / target


def parse_gtest_counts(output: str) -> dict[str, int]:
    passed_match = re.search(r"\[\s*PASSED\s*\]\s+(\d+)\s+test", output)
    failed_match = re.search(r"\[\s*FAILED\s*\]\s+(\d+)\s+test", output)
    return {
        "passed": int(passed_match.group(1)) if passed_match else 0,
        "failed": int(failed_match.group(1)) if failed_match else 0,
    }


def run_cmd(command: list[object], **kwargs) -> subprocess.CompletedProcess:
    argv = [str(arg) for arg in command]
    print("+ " + shlex.join(argv), flush=True)
    return subprocess.run(argv, cwd=kwargs.pop("cwd", ROOT), check=True, **kwargs)


def execute_gtest_target(
    target_name: str,
    binary_path: Path,
    *,
    test_data_dir: Path,
    temp_root: Path,
    logs_dir: Path,
) -> dict[str, object]:
    target_tmp = temp_root / target_name
    target_tmp.mkdir(parents=True, exist_ok=True)
    logs_dir.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    env["AVIF_TEST_DATA_DIR"] = str(test_data_dir)
    env["TMPDIR"] = str(target_tmp)
    env["TMP"] = str(target_tmp)
    env["TEMP"] = str(target_tmp)

    cmd = [str(binary_path)]
    if target_name in UPSTREAM_GTEST_WITH_DATA:
        cmd.append(str(test_data_dir) + os.sep)

    started = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd=ROOT,
        env=env,
        text=True,
        encoding="utf-8",
        errors="replace",
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    elapsed = round(time.monotonic() - started, 3)
    log_path = logs_dir / f"{target_name}.log"
    log_path.write_text(f"$ {shlex.join(cmd)}\n{proc.stdout}\n", encoding="utf-8")
    gtest_counts = parse_gtest_counts(proc.stdout)
    return {
        "name": target_name,
        "kind": "gtest",
        "command": cmd,
        "status": "passed" if proc.returncode == 0 else "failed",
        "exit_code": proc.returncode,
        "gtest_passed": gtest_counts["passed"],
        "gtest_failed": gtest_counts["failed"],
        "duration_seconds": elapsed,
        "log_path": str(log_path),
    }


def execute_cli_compliance_suite(
    *,
    avifenc_path: Path,
    avifdec_path: Path,
    checker_path: Path,
    test_data_dir: Path,
    work_dir: Path,
    logs_dir: Path,
) -> list[dict[str, object]]:
    """Run avifenc -> avif_compliance_warden_check -> avifdec plus negative CLI rejection."""
    work_dir.mkdir(parents=True, exist_ok=True)
    logs_dir.mkdir(parents=True, exist_ok=True)
    results: list[dict[str, object]] = []
    first_valid_avif: Path | None = None

    for case in CLI_COMPLIANCE_CASES:
        name = str(case["name"])
        input_path = test_data_dir / str(case["input"])
        output_avif = work_dir / f"{name}.avif"
        decoded_png = work_dir / f"{name}.decoded.png"
        log_path = logs_dir / f"{name}.log"
        started = time.monotonic()

        enc_cmd = [
            str(avifenc_path),
            *case["avifenc_args"],
            str(input_path),
            str(output_avif),
        ]
        chk_cmd = [str(checker_path), str(output_avif)]
        dec_cmd = [str(avifdec_path), str(output_avif), str(decoded_png)]

        steps: list[tuple[str, list[str]]] = [
            ("avifenc", enc_cmd),
            ("avif_compliance_warden_check", chk_cmd),
            ("avifdec", dec_cmd),
        ]
        log_chunks: list[str] = []
        failed_step: str | None = None
        exit_code = 0
        for step_name, cmd in steps:
            proc = subprocess.run(
                cmd,
                cwd=ROOT,
                text=True,
                encoding="utf-8",
                errors="replace",
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
            )
            log_chunks.append(f"=== {step_name} ===\n$ {shlex.join(cmd)}\n{proc.stdout}\n")
            if proc.returncode != 0:
                failed_step = step_name
                exit_code = proc.returncode
                break

        elapsed = round(time.monotonic() - started, 3)
        log_path.write_text("\n".join(log_chunks), encoding="utf-8")
        passed = failed_step is None
        if passed and first_valid_avif is None and output_avif.is_file():
            first_valid_avif = output_avif
        results.append(
            {
                "name": name,
                "kind": "cli",
                "input": str(case["input"]),
                "status": "passed" if passed else "failed",
                "failed_step": failed_step,
                "exit_code": exit_code,
                "encoded_bytes": output_avif.stat().st_size if output_avif.is_file() else 0,
                "duration_seconds": elapsed,
                "log_path": str(log_path),
            }
        )

    # Negative CLI checks:
    # 1. Corrupt ftyp brands on a real avifenc output -> avifIsCompliant returns BMFF_PARSE_FAILED.
    # 2. Truncate a real avifenc output -> ComplianceWarden rejects malformed box length (exit != 0).
    neg_name = "cli_negative_corrupted_avif"
    neg_log = logs_dir / f"{neg_name}.log"
    started = time.monotonic()
    if first_valid_avif is None:
        neg_log.write_text("No valid avifenc output available to corrupt.\n", encoding="utf-8")
        results.append(
            {
                "name": neg_name,
                "kind": "cli_negative",
                "status": "failed",
                "failed_step": "setup",
                "exit_code": 1,
                "duration_seconds": round(time.monotonic() - started, 3),
                "log_path": str(neg_log),
            }
        )
    else:
        valid_bytes = first_valid_avif.read_bytes()
        corrupt_path = work_dir / "corrupted.avif"
        raw = bytearray(valid_bytes)
        if len(raw) >= 24:
            raw[8:12] = b"XXXX"
            ftyp_size = int.from_bytes(raw[0:4], "big")
            for offset in range(16, min(ftyp_size, len(raw)) - 3, 4):
                raw[offset : offset + 4] = b"XXXX"
        corrupt_path.write_bytes(bytes(raw))
        neg_cmd = [str(checker_path), "--expect-fail", str(corrupt_path)]
        proc = subprocess.run(
            neg_cmd,
            cwd=ROOT,
            text=True,
            encoding="utf-8",
            errors="replace",
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        neg_log.write_text(f"$ {shlex.join(neg_cmd)}\n{proc.stdout}\n", encoding="utf-8")
        results.append(
            {
                "name": neg_name,
                "kind": "cli_negative",
                "status": "passed" if proc.returncode == 0 else "failed",
                "failed_step": None if proc.returncode == 0 else "avif_compliance_warden_check",
                "exit_code": proc.returncode,
                "duration_seconds": round(time.monotonic() - started, 3),
                "log_path": str(neg_log),
            }
        )

        trunc_name = "cli_negative_truncated_avif"
        trunc_log = logs_dir / f"{trunc_name}.log"
        trunc_started = time.monotonic()
        trunc_path = work_dir / "truncated.avif"
        trunc_path.write_bytes(valid_bytes[: max(20, len(valid_bytes) // 2)])
        trunc_cmd = [str(checker_path), "--no-decode", str(trunc_path)]
        trunc_proc = subprocess.run(
            trunc_cmd,
            cwd=ROOT,
            text=True,
            encoding="utf-8",
            errors="replace",
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        trunc_log.write_text(f"$ {shlex.join(trunc_cmd)}\n{trunc_proc.stdout}\n", encoding="utf-8")
        trunc_ok = trunc_proc.returncode != 0
        results.append(
            {
                "name": trunc_name,
                "kind": "cli_negative",
                "status": "passed" if trunc_ok else "failed",
                "failed_step": None if trunc_ok else "avif_compliance_warden_check",
                "exit_code": trunc_proc.returncode,
                "duration_seconds": round(time.monotonic() - trunc_started, 3),
                "log_path": str(trunc_log),
            }
        )
    return results


def summarize_run(
    *,
    host_name: str,
    target_triple: str,
    profile: str,
    features: list[str],
    archive_info: dict[str, object],
    compile_info: dict[str, object],
    binary_audits: list[dict[str, object]],
    gtest_results: list[dict[str, object]],
    cli_results: list[dict[str, object]],
    total_duration_seconds: float,
    patch_record: dict[str, object] | None = None,
    build_only: bool = False,
) -> dict[str, object]:
    all_runs = list(gtest_results) + list(cli_results)
    passed = sum(1 for item in all_runs if item["status"] == "passed")
    failed = sum(1 for item in all_runs if item["status"] == "failed")
    gtest_cases_passed = sum(int(item.get("gtest_passed", 0)) for item in gtest_results)
    gtest_cases_failed = sum(int(item.get("gtest_failed", 0)) for item in gtest_results)
    return {
        "schema_version": 1,
        "platform": {
            "host": host_name,
            "target_triple": target_triple,
        },
        "profile": profile,
        "features": list(features),
        "build_only": build_only,
        "compliance_warden": {
            "repo": COMPLIANCE_WARDEN_REPO,
            "revision": COMPLIANCE_WARDEN_REVISION,
            "version_line": patch_record.get("version_line") if patch_record else None,
            "patch_sha256": patch_record.get("patch_sha256") if patch_record else None,
            "library_cpp_units": len(UPSTREAM_COMPLIANCE_WARDEN_LIBRARY_SOURCES),
        },
        "linkage": {
            "rust_archive": archive_info,
            "compile_commands": compile_info,
            "binaries": binary_audits,
            "verified": True,
        },
        "counts": {
            "built_binaries": len(binary_audits),
            "executed_suites": len(all_runs),
            "passed_suites": passed,
            "failed_suites": failed,
            "gtest_targets": len(gtest_results),
            "gtest_cases_passed": gtest_cases_passed,
            "gtest_cases_failed": gtest_cases_failed,
            "cli_cases": len(cli_results),
            "cli_passed": sum(1 for item in cli_results if item["status"] == "passed"),
            "cli_failed": sum(1 for item in cli_results if item["status"] == "failed"),
        },
        "gtest_results": gtest_results,
        "cli_results": cli_results,
        "total_duration_seconds": round(total_duration_seconds, 3),
    }


def parse_args(
    argv: list[str] | None = None,
    *,
    system: str | None = None,
    machine: str | None = None,
) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--profile",
        choices=("release", "debug"),
        default="release",
        help="Rust and CMake build profile",
    )
    parser.add_argument(
        "--targets",
        action="append",
        help="Comma-separated or repeatable CMake target names",
    )
    parser.add_argument(
        "--no-upstream-gtest",
        action="store_true",
        help="Skip building/running upstream libavif GTest regression binaries",
    )
    parser.add_argument(
        "--no-cli",
        action="store_true",
        help="Skip the avifenc -> avif_compliance_warden_check -> avifdec CLI suite",
    )
    parser.add_argument("--jobs", type=int, default=4, help="Parallel build/execution jobs")
    parser.add_argument(
        "--fetch-deps",
        action="store_true",
        help="Clone pinned ComplianceWarden, googletest, and libargparse into build/deps/",
    )
    parser.add_argument(
        "--build-only",
        action="store_true",
        help="Configure, build, and verify Rust linkage without executing tests",
    )
    parser.add_argument(
        "--run-only",
        action="store_true",
        help="Skip Cargo/CMake build and verify/run already-built binaries",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the planned commands and configuration as JSON without executing",
    )
    parser.add_argument("--c-compiler", help="Explicit C compiler path or name")
    parser.add_argument("--cxx-compiler", help="Explicit C++ compiler path or name")
    parser.add_argument("--archive", type=Path, help="Reuse an existing Rust libavif.a archive")
    parser.add_argument("--cargo-target-dir", type=Path, help="Explicit CARGO_TARGET_DIR")
    parser.add_argument(
        "--build-dir",
        type=Path,
        help="Build directory inside codecs/libavif-rs/build/",
    )
    parser.add_argument(
        "--summary",
        type=Path,
        help="Path to write JSON summary report (default: <build-dir>/compliance-warden-summary.json)",
    )
    parser.add_argument("--mini", action="store_true", help="Enable experimental AVIF mini feature")
    parser.add_argument(
        "--extended-pixi",
        action="store_true",
        help="Enable experimental AVIF extended-pixi feature",
    )
    parser.add_argument(
        "--libyuv",
        action="store_true",
        help="Enable optional external libyuv (must be prepared under build/deps/libyuv-build)",
    )

    args = parser.parse_args(argv)
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if args.build_only and args.run_only:
        parser.error("--build-only and --run-only are mutually exclusive")

    try:
        args.host_name, args.target_triple = detect_host_target(system=system, machine=machine)
    except ValueError as err:
        parser.error(str(err))

    args.features = [
        name
        for name, enabled in (
            ("mini", args.mini),
            ("extended-pixi", args.extended_pixi),
            ("libyuv", args.libyuv),
        )
        if enabled
    ]
    try:
        args.selected_targets = resolve_targets(
            args.targets,
            include_upstream_gtest=not args.no_upstream_gtest,
        )
    except ValueError as err:
        parser.error(str(err))

    try:
        args.resolved_c_compiler, args.resolved_cxx_compiler = resolve_compilers(
            c_compiler=args.c_compiler,
            cxx_compiler=args.cxx_compiler,
        )
    except ValueError as err:
        parser.error(str(err))

    if args.build_dir:
        build_dir = args.build_dir.resolve()
        if not build_dir.is_relative_to((ROOT / "build").resolve()):
            parser.error("--build-dir must stay inside codecs/libavif-rs/build/")
        args.build_dir = build_dir
    else:
        args.build_dir = default_build_dir(args.profile, args.host_name, args.features)

    args.summary_path = (
        args.summary.resolve()
        if args.summary
        else args.build_dir / "compliance-warden-summary.json"
    )
    return args


def plan_execution(args: argparse.Namespace) -> dict[str, object]:
    cmake_build_dir = args.build_dir / "cmake-build"
    cw_export = args.build_dir / "compliance-warden-source"
    harness_dir = args.build_dir / "harness"
    googletest_dir = ROOT / "build/deps/googletest"
    libargparse_dir = ROOT / "build/deps/libargparse"
    archive_path = (
        args.archive.resolve()
        if args.archive
        else default_archive_path(args.profile, args.cargo_target_dir)
    )
    cargo_cmd = (
        None
        if (args.archive or args.run_only)
        else build_cargo_command(args.profile, args.features, args.cargo_target_dir)
    )
    cmake_configure_cmd = build_cmake_configure_command(
        source_dir=ROOT / "upstream/libavif",
        cmake_build_dir=cmake_build_dir,
        archive_path=archive_path,
        compliance_warden_source_dir=cw_export,
        harness_dir=harness_dir,
        googletest_dir=googletest_dir,
        libargparse_dir=libargparse_dir,
        profile=args.profile,
        features=args.features,
        c_compiler=args.resolved_c_compiler,
        cxx_compiler=args.resolved_cxx_compiler,
    )
    cmake_build_cmd = build_cmake_build_command(
        cmake_build_dir,
        args.selected_targets,
        args.jobs,
    )
    return {
        "host": args.host_name,
        "target_triple": args.target_triple,
        "profile": args.profile,
        "features": args.features,
        "compliance_warden_repo": COMPLIANCE_WARDEN_REPO,
        "compliance_warden_revision": COMPLIANCE_WARDEN_REVISION,
        "selected_targets": args.selected_targets,
        "run_cli_suite": not args.no_cli,
        "archive_path": str(archive_path),
        "build_dir": str(args.build_dir),
        "cmake_build_dir": str(cmake_build_dir),
        "compliance_warden_source_dir": str(cw_export),
        "harness_dir": str(harness_dir),
        "summary_path": str(args.summary_path),
        "cargo_command": cargo_cmd,
        "cmake_configure_command": cmake_configure_cmd,
        "cmake_build_command": cmake_build_cmd,
    }


def main(argv: list[str] | None = None) -> int:
    started = time.monotonic()
    args = parse_args(argv)
    plan = plan_execution(args)
    if args.dry_run:
        print(json.dumps(plan, indent=2))
        return 0

    run_cmd(["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "avif"])

    cmake_build_dir = Path(plan["cmake_build_dir"])
    cw_export = Path(plan["compliance_warden_source_dir"])
    harness_dir = Path(plan["harness_dir"])
    archive_path = Path(plan["archive_path"])
    patch_record: dict[str, object] | None = None

    if not args.run_only:
        deps_checkout = ROOT / "build/deps/compliance-warden"
        patch_record = prepare_compliance_warden_source(
            deps_checkout,
            cw_export,
            fetch_deps=args.fetch_deps,
        )
        for dep_name, (repo_url, rev) in PINNED_TEST_DEPS.items():
            ensure_pinned_repo(
                ROOT / "build/deps" / dep_name,
                repo_url,
                rev,
                fetch_deps=args.fetch_deps,
                name=dep_name,
            )
        write_harness_sources(harness_dir)
        if plan["cargo_command"] is not None:
            run_cmd(plan["cargo_command"], cwd=WORKSPACE_ROOT)
        run_cmd(plan["cmake_configure_command"])
        run_cmd(plan["cmake_build_command"])
    else:
        stamp = cw_export / ".libavif-rs-compliance-warden-patch.json"
        if stamp.is_file():
            patch_record = json.loads(stamp.read_text(encoding="utf-8"))

    archive_info = verify_rust_archive(archive_path)
    compile_info = verify_compile_commands(cmake_build_dir)
    binary_audits = [
        verify_binary_linkage(
            binary_path_for_target(cmake_build_dir, target),
            archive_path,
            require_compliance_bridge=(target in COMPLIANCE_BRIDGE_TARGETS),
        )
        for target in args.selected_targets
    ]
    print(
        f"Verified Rust linkage for {len(binary_audits)} ComplianceWarden-enabled binaries "
        f"(0 core C libavif units, src/compliance.cc verified, 0 native codec dylibs)",
        flush=True,
    )

    gtest_results: list[dict[str, object]] = []
    cli_results: list[dict[str, object]] = []
    if not args.build_only:
        test_data_dir = ROOT / "upstream/libavif/tests/data"
        temp_root = args.build_dir / "test-tmp"
        logs_dir = args.build_dir / "logs"

        gtest_targets = [
            target
            for target in args.selected_targets
            if target not in ("avifenc", "avifdec", "avif_compliance_warden_check")
        ]
        if gtest_targets:

            def _run_gtest(target: str) -> dict[str, object]:
                return execute_gtest_target(
                    target,
                    binary_path_for_target(cmake_build_dir, target),
                    test_data_dir=test_data_dir,
                    temp_root=temp_root,
                    logs_dir=logs_dir,
                )

            max_workers = max(1, min(args.jobs, len(gtest_targets)))
            with ThreadPoolExecutor(max_workers=max_workers) as pool:
                gtest_results = list(pool.map(_run_gtest, gtest_targets))

            for result in gtest_results:
                print(
                    f"  [{result['status'].upper():6s}] {result['name']} "
                    f"({result['gtest_passed']} passed, {result['gtest_failed']} failed, "
                    f"{result['duration_seconds']:.2f}s)",
                    flush=True,
                )
                if result["status"] != "passed":
                    log_file = Path(str(result["log_path"]))
                    if log_file.is_file():
                        tail = "\n".join(log_file.read_text(encoding="utf-8").splitlines()[-40:])
                        print(f"--- tail of {log_file} ---\n{tail}\n---", flush=True)

        can_run_cli = (
            not args.no_cli
            and "avifenc" in args.selected_targets
            and "avifdec" in args.selected_targets
            and "avif_compliance_warden_check" in args.selected_targets
        )
        if can_run_cli:
            cli_results = execute_cli_compliance_suite(
                avifenc_path=binary_path_for_target(cmake_build_dir, "avifenc"),
                avifdec_path=binary_path_for_target(cmake_build_dir, "avifdec"),
                checker_path=binary_path_for_target(cmake_build_dir, "avif_compliance_warden_check"),
                test_data_dir=test_data_dir,
                work_dir=args.build_dir / "cli-outputs",
                logs_dir=logs_dir,
            )
            for result in cli_results:
                print(
                    f"  [{result['status'].upper():6s}] {result['name']} "
                    f"({result['duration_seconds']:.2f}s)",
                    flush=True,
                )
                if result["status"] != "passed":
                    log_file = Path(str(result["log_path"]))
                    if log_file.is_file():
                        tail = "\n".join(log_file.read_text(encoding="utf-8").splitlines()[-40:])
                        print(f"--- tail of {log_file} ---\n{tail}\n---", flush=True)

    run_cmd(["cargo", "run", "--frozen", "-p", "ferrisma-xtask", "--", "provenance", "--codec", "avif"])

    summary = summarize_run(
        host_name=args.host_name,
        target_triple=args.target_triple,
        profile=args.profile,
        features=args.features,
        archive_info=archive_info,
        compile_info=compile_info,
        binary_audits=binary_audits,
        gtest_results=gtest_results,
        cli_results=cli_results,
        total_duration_seconds=time.monotonic() - started,
        patch_record=patch_record,
        build_only=args.build_only,
    )
    args.summary_path.parent.mkdir(parents=True, exist_ok=True)
    args.summary_path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    counts = summary["counts"]
    print(
        f"libavif ComplianceWarden ({args.profile}, {args.host_name}): "
        f"{counts['passed_suites']}/{counts['executed_suites']} suites passed "
        f"({counts['gtest_cases_passed']} gtest cases, {counts['cli_passed']}/{counts['cli_cases']} CLI cases), "
        f"{counts['failed_suites']} failed; summary: {args.summary_path}",
        flush=True,
    )
    return 1 if counts["failed_suites"] > 0 else 0


if __name__ == "__main__":
    raise SystemExit(main())
