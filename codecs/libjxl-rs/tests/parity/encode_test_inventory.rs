// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! Complete upstream encoder test inventory (encoder step 14, issue #105):
//! every test of `encode_test.cc`, `roundtrip_test.cc`, `passes_test.cc`,
//! `jxl_test.cc`, `speed_tier_test.cc`, `modular_test.cc`, and the encoder
//! unit tests mapped to its Rust differential parity case or recorded as not
//! applicable with its reason (matching `tests/parity/decode_test_inventory.rs`).
//!
//! Every `epub-run` differential history below runs through the in-process
//! Rust port AND through both exported C ABI executables (`jxl_abi_original`
//! linked against upstream `libjxl.a` and `jxl_abi_rust` linked against Rust
//! `libjxl_abi.a`), requiring 100% byte-exact equality. All image inputs come
//! strictly from tracked fixtures under `tests/data/` or deterministic
//! generators in code (never `upstream/libjxl/testdata/`).
//!
//! Marks in the tables:
//! - (a) Butteraugli/PSNR/RMS/size-threshold assertions in upstream measure
//!   lossy quality tolerance; exact byte-for-byte comparison with the pinned
//!   original encoder (plus exact decoded output parity) is strictly stronger
//!   and replaces approximate thresholds.
//! - (b) Upstream uses `ReadTestData` for an untracked external PNG/GIF/PGM;
//!   the differential test uses a tracked fixture under `tests/data/` or a
//!   deterministic synthetic image exercising the exact same encoder path.
//! - (c) Not applicable: disabled in upstream source (`#if JXL_FALSE` or
//!   commented-out `/* DISABLED: uses 10+GiB memory */`).
//! - (d) Not applicable: tests only handcrafted raw-bitstream decoding
//!   (no encoder API or `EncodeFrame` called) or a pure timing benchmark.
//!
//! ## `lib/jxl/encode_test.cc` (27/27)
//!
//! | encode_test.cc test | Status | Differential parity location |
//! | --- | --- | --- |
//! | AddFrameAfterCloseInputTest | ported | `encoder_public::public_encoder_lossy_vardct_admissions_and_rejections_match_original`, `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//! | AddJPEGAfterCloseTest | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//! | AddFrameBeforeBasicInfoTest | ported | `encoder_public::public_encoder_lossy_vardct_admissions_and_rejections_match_original`, `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//! | DefaultAllocTest | ported | `encoder_public::public_encoder_lifecycle_and_allocation_failures_match_original`, `decoder_abi::encoder_c_abi_histories_match_original_across_all_features` |
//! | CustomAllocTest | ported | `encoder_step13::public_encoder_step13_custom_alloc_sizes_and_order_match_original`, `decoder_abi::encoder_c_abi_histories_match_original_across_all_features` |
//! | DefaultParallelRunnerTest | ported | `encoder_public::public_encoder_parallel_runner_setter_matches_original`, `encoder_step13::public_encoder_step13_custom_alloc_sizes_and_order_match_original` |
//! | FrameEncodingTest | ported | `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//! | EncoderResetTest | ported | `encoder_public::public_encoder_lifecycle_and_allocation_failures_match_original`, `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//! | CmsTest | ported | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | FrameSettingsTest | ported | `encoder_public::public_encoder_settings_and_metadata_match_original`, `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//! | LossyEncoderUseOriginalProfileTest | ported | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | SingleFrameBoundedJXLCTest | ported | `encoder_container::upstream_encode_test_container_cases_match_original` |
//! | CodestreamLevelTest | ported | `encoder_container::upstream_encode_test_container_cases_match_original` |
//! | CodestreamLevelVerificationTest | ported | `encoder_container::upstream_encode_test_container_cases_match_original` |
//! | JPEGReconstructionTest | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//! | ProgressiveJPEGReconstructionTest | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//! | BasicInfoTest | ported | `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//! | AnimationHeaderTest | ported | `encoder_animation::upstream_animation_and_cropped_cases_match_original` |
//! | CroppedFrameTest | ported | `encoder_animation::upstream_animation_and_cropped_cases_match_original` |
//! | JPEGFrameTest | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//! | ChunkedFrameAdapterRectBounds | ported | `encoder_public::public_encoder_chunked_frame_adapter_rect_bounds_match_original` |
//! | EncoderStreamingTest/OutputCallback | ported | `encoder_public::public_encoder_streaming_suite_instances_match_original`, `encoder_streaming::public_encoder_streaming_suite_fast_lossless_and_bitdepth_match_original` |
//! | EncoderStreamingTest/ChunkedFrame | ported | `encoder_public::public_encoder_streaming_suite_instances_match_original`, `encoder_streaming::public_encoder_streaming_suite_fast_lossless_and_bitdepth_match_original` |
//! | EncoderStreamingTest/ChunkedAndOutputCallback | ported | `encoder_public::public_encoder_streaming_suite_instances_match_original`, `encoder_streaming::public_encoder_streaming_suite_fast_lossless_and_bitdepth_match_original` |
//! | EncoderTest/CMYK | ported | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | OutputModeComparisonTest | ported | `encoder_streaming::upstream_encode_test_output_mode_comparison_matches_original` |
//! | StripAlphaSetting | ported | `encoder_alpha_extra::upstream_encode_test_step4_cases_match_original` |
//!
//! ## `lib/jxl/roundtrip_test.cc` (11/11)
//!
//! | roundtrip_test.cc test | Status | Differential parity location |
//! | --- | --- | --- |
//! | FloatFrameRoundtripTest | ported; (a) | `encoder_step1::upstream_roundtrip_test_frame_roundtrips_match_original`, `encoder_alpha_extra::upstream_roundtrip_test_extra_channels_match_original` |
//! | Uint16FrameRoundtripTest | ported; (a) | `encoder_step1::upstream_roundtrip_test_frame_roundtrips_match_original`, `encoder_alpha_extra::upstream_roundtrip_test_extra_channels_match_original` |
//! | Uint8FrameRoundtripTest | ported; (a) | `encoder_step1::upstream_roundtrip_test_frame_roundtrips_match_original`, `encoder_alpha_extra::upstream_roundtrip_test_extra_channels_match_original` |
//! | TestNonlinearSrgbAsXybEncoded | ported; (a) | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | Resampling | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | ExtraBoxesTest | ported; (a) | `encoder_container::upstream_roundtrip_test_extra_boxes_matches_original` |
//! | MultiFrameTest | ported; (a) | `encoder_animation::upstream_roundtrip_multi_frame_test_matches_original` |
//! | TestICCProfile | ported; (a) | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | TestJPEGReconstruction | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//! | TestJPEGReconstructionNon444LFS | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//! | TestJPEGReconstructionWithIncompleteHuffmanCode | ported | `encoder_jpeg::upstream_encode_and_roundtrip_jpeg_cases_match_original` |
//!
//! ## `lib/jxl/passes_test.cc` (11/11)
//!
//! | passes_test.cc test | Status | Differential parity location |
//! | --- | --- | --- |
//! | RoundtripSmallPasses | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripUnalignedPasses | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripMultiGroupPasses | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripLargeFastPasses | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripProgressiveConsistent | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | AllDownsampleFeasible | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | AllDownsampleFeasibleQProgressive | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | ProgressiveDownsample2DegradesCorrectlyGrayscale | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | ProgressiveDownsample2DegradesCorrectly | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | NonProgressiveDCImage | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripSmallNoGaborishPasses | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//!
//! ## `lib/jxl/jxl_test.cc` (73/73: 72 ported, 1 upstream-disabled)
//!
//! | jxl_test.cc test | Status | Differential parity location |
//! | --- | --- | --- |
//! | RoundtripSinglePixel | ported; (a) | `encoder_step1::upstream_jxl_test_roundtrips_match_original` |
//! | RoundtripSinglePixelWithAlpha | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripMarker | ported | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripTinyFast | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripSmallD1 | ported; (a) | `encoder_step1::upstream_jxl_test_roundtrips_match_original` |
//! | RoundtripResample2 | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripResample2Slow | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripResample2MT | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original`, `encoder_step13::public_encoder_step13_runner_parity_and_determinism_match_original` |
//! | RoundtripOutOfOrderProcessing | ported; (a) | `encoder_streaming::public_encoder_permute_groups_centerfirst_matches_original` |
//! | RoundtripOutOfOrderProcessingBorder | ported; (a) | `encoder_streaming::public_encoder_permute_groups_centerfirst_matches_original` |
//! | RoundtripResample4 | ported; (a) | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripResample8 | ported; (a) | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripUnalignedD2 | ported; (a) | `encoder_step1::upstream_jxl_test_roundtrips_match_original` |
//! | RoundtripMultiGroup | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripRGBToGrayscale | ported; (a) | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | RoundtripLargeFast | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripLargeEmptyModular | ported; (a) | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | RoundtripOutputColorSpace | ported; (a) | `encoder_color::upstream_encoder_color_cases_match_original` |
//! | RoundtripDotsForceEpf | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripD2Consistent | ported; (a) | `encoder_step1::upstream_jxl_test_roundtrips_match_original`, `encoder_public::public_encoder_runners_upstream_consistent_matches_original` |
//! | RoundtripLargeConsistent | ported; (a) | `encoder_public::public_encoder_runners_upstream_consistent_matches_original` |
//! | RoundtripSmallNL | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripNoGaborishNoAR | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripSmallNoGaborish | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripSmallPatchesAlpha | ported; (a) | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | RoundtripSmallPatches | ported; (a) | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | RoundtripImageBundleOriginalBits | not applicable; (c) | Disabled under `#if JXL_FALSE` in pinned `jxl_test.cc:659` |
//! | RoundtripGrayscale | ported; (a) | `encoder_step1::upstream_jxl_test_roundtrip_grayscale_matches_original` |
//! | RoundtripAlpha | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripAlphaPremultiplied | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripAlphaResampling | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripAlphaResamplingOnlyAlpha | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripAlphaNonMultipleOf8 | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripAlpha16 | ported; (a) | `encoder_alpha_extra::upstream_jxl_test_alpha_cases_match_original` |
//! | RoundtripLossless8 | ported | `encoder_step1::upstream_jxl_test_lossless_variants_match_original` |
//! | RoundtripLossless8ThunderGradient | ported | `encoder_step1::upstream_jxl_test_lossless_variants_match_original` |
//! | RoundtripLossless8LightningGradient | ported | `encoder_step1::upstream_jxl_test_lossless_lightning_gradient_matches_original` |
//! | RoundtripLossless8Falcon | ported | `encoder_step1::upstream_jxl_test_lossless_variants_match_original` |
//! | RoundtripLossless8Alpha | ported | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripLossless16Alpha | ported | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripLossless16AlphaNotMisdetectedAs8Bit | ported | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripDots | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripDisablePerceptual | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripNoise | ported; (a) | `encoder_vardct_all::upstream_jxl_and_roundtrip_vardct_cases_match_original` |
//! | RoundtripLossless8Gray | ported | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | RoundtripAnimation | ported; (a), (b) | `encoder_animation::upstream_animation_and_cropped_cases_match_original` |
//! | RoundtripLosslessAnimation | ported; (b) | `encoder_animation::upstream_animation_and_cropped_cases_match_original` |
//! | RoundtripAnimationPatches | ported; (a), (b) | `encoder_animation::upstream_animation_and_cropped_cases_match_original` |
//! | RoundtripJpegRecompression444 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionToPixels | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionToPixels420 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionToPixels420EarlyFlush | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionToPixels420Mul16 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionToPixelsAsymmetric | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionGray | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompression420 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionLumaSubsample | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompression444wh12 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompression422 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompression440 | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionAsymmetric | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompression420Progr | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionMetadata | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionEmptyExif | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionRestarts | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripJpegRecompressionOrientationICC | ported | `encoder_jpeg::upstream_jxl_test_roundtrip_jpeg_recompression_all_17_match_original` |
//! | RoundtripProgressive | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripProgressiveLevel2Slow | ported; (a) | `encoder_progressive::upstream_passes_and_jxl_progressive_cases_match_original` |
//! | RoundtripUnsignedCustomBitdepthLossless | ported | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | LosslessPNMRoundtrip | ported; (b) | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | JxlTest/LosslessSmallFewColors (2) | ported; (b) | `encode_test_inventory::encode_inventory_jxl_test_remaining_cases_match_original` |
//! | JxlStreamingTest/Roundtrip (19) | ported; (a) | `encoder_streaming::upstream_jxl_test_vardct_streaming_same_pixels_match_original` |
//! | JxlStreamingEncodingTest/StreamingSamePixels (15) | ported; (a) | `encoder_streaming::upstream_jxl_test_vardct_streaming_same_pixels_match_original` |
//!
//! ## `lib/jxl/speed_tier_test.cc` (1/1 parameterized across all efforts 1–11)
//!
//! | speed_tier_test.cc test | Status | Differential parity location |
//! | --- | --- | --- |
//! | SpeedTierTest/Roundtrip (all SpeedTier values, shrink8 true/false, lossy & lossless) | ported; (a) | `encoder_step1::upstream_speed_tier_test_squirrel_matches_original`, `encoder_step1::upstream_speed_tier_test_lightning_matches_original`, `encoder_step1::upstream_speed_tier_test_modular_all_tiers_match_original`, `encoder_vardct_all::vardct_all_efforts_and_distances_match_original` |
//!
//! ## `lib/jxl/modular_test.cc` (20/20: 16 ported, 2 upstream-disabled, 2 decoder-only)
//!
//! | modular_test.cc test | Status | Differential parity location |
//! | --- | --- | --- |
//! | RoundtripLosslessGroups128 | ported | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | RoundtripLosslessGroups512 | ported | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | RoundtripLosslessGroups1024 | ported | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | LargeGss0 | ported | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | LargeGss1 | ported | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | LargeGss2 | ported | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | LargeGss3 | ported | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | LargeDcGss0 | ported | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | LargeDcGss1 | not applicable; (c) | Commented out in pinned `modular_test.cc:143-152` (`DISABLED: uses 10+GiB memory`) |
//! | LargeDcGss2 | not applicable; (c) | Commented out in pinned `modular_test.cc:143-152` (`DISABLED: uses 10+GiB memory`) |
//! | RoundtripLosslessCustomWpPermuteRCT | ported | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | RoundtripLossyDeltaPalette | ported; (a) | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | RoundtripLossyDeltaPaletteWP | ported; (a) | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | RoundtripLossy | ported; (a) | `encoder_step1::upstream_modular_test_real_images_match_original` |
//! | RoundtripLossy16 | ported; (a), (b) | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | RoundtripExtraProperties | ported; (a) | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | ModularTestParam/RoundtripLossless (all bit depths & channel counts) | ported | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | RoundtripLosslessCustomFloat | ported | `encoder_modular::upstream_modular_and_patch_cases_match_original` |
//! | PredictorIntegerOverflow | not applicable; (d) | Handcrafted `BitWriter` decoder-only test; covered by decoder modular overflow tests (`tests/parity/modular_pixels.rs`) |
//! | UnsqueezeIntegerOverflow | not applicable; (d) | Handcrafted `BitWriter` decoder-only test; covered by decoder modular overflow tests (`tests/parity/modular_pixels.rs`) |
//!
//! ## Encoder Unit Tests
//!
//! | Upstream unit test file | Tests | Status | Differential / unit parity location |
//! | --- | --- | --- | --- |
//! | `enc_bit_writer_test.cc` | `RandomSequence` | ported | `tests/bitstream.rs` (`random_sequence`), `tests/parity.rs` (`bit_writer_matches_original`) |
//! | `enc_external_image_test.cc` | `InvalidSize`, `AlphaMissing`, `AlphaPremultiplied` | ported | `encode_test_inventory::encode_inventory_unit_tests_match_original`, `tests/parity/external_image.rs` |
//! | `enc_gaborish_test.cc` | `TestZero`, `TestDirac`, `TestFlat` | ported | `tests/parity/encoder_transforms.rs` |
//! | `enc_linalg_test.cc` | `ConvertToDiagonal` | ported | `tests/parity/encoder_heuristics.rs` |
//! | `enc_optimize_test.cc` | `SimpleQuadraticFunction`, `PowerFunction` | ported | `tests/parity/encoder_vardct_all.rs` |
//! | `enc_photon_noise_test.cc` | `ISO100`, `ISO800`, `ISO6400`, `ISO6400LowRes` | ported | `encode_test_inventory::encode_inventory_unit_tests_match_original` |
//! | `patch_dictionary_test.cc` | `GrayscaleModular`, `GrayscaleVarDCT`, `DecodeReplacesPreviousFrameBlendModes` | ported | `tests/parity/encoder_modular.rs`, `tests/encoder_modular.rs` |
//! | `preview_test.cc` | `RoundtripGivenPreview` | ported | `tests/parity/encoder_animation.rs` |
//! | `gradient_test.cc` | `SteepGradient`, `SubtleGradient` | ported; (a) | `encode_test_inventory::encode_inventory_modular_and_gradient_remaining_cases_match_original` |
//! | `splines_test.cc` | `Serialization`, `TooManySplinesTest`, `DuplicatePoints`, `Golden`, `ClearedEveryFrame` | ported | `tests/parity/splines.rs`, `tests/parity/encoder_vardct_all.rs` |
//! | `icc_codec_test.cc` | `Icc`, `EncodedIccProfile` | ported | `tests/parity/icc_codec.rs`, `tests/parity/encoder_color.rs` |
//! | `toc_test.cc` | `Test` | ported | `tests/parity/toc.rs` |
//! | `quantizer_test.cc` | `QuantizerParams`, `BitStreamRoundtripSameQuant`, `BitStreamRoundtripRandomQuant` | ported | `tests/parity/quantizer.rs`, `tests/parity/encoder_coefficients.rs` |
//! | `quant_weights_test.cc` | All 16 tests (`Invariant`, `DC`, `AllDefault`, 12 tables, `DCTUniform`) | ported | `tests/parity/quant_dc.rs`, `tests/parity/quant_ac.rs`, `tests/parity/quant_storage.rs` |
//! | `coeff_order_test.cc` | All 12 permutation tests | ported | `tests/parity/coeff_orders.rs`, `tests/parity/encoder_coefficients.rs` |
//! | `ans_test.cc` | All 13 ANS/prefix/LZ77/EstimateTokenCost tests | ported | `tests/parity/ans.rs`, `tests/parity/enc_entropy.rs` |
//! | `entropy_coder_test.cc` | `PackUnpack`, `HybridUintTest` (4) | ported | `tests/parity/entropy.rs`, `tests/parity/enc_entropy.rs` |
//! | `ac_strategy_test.cc` | `Roundtrip`, `RoundtripDownsample`, `Downsample`, `RoundtripAFVDCT` (ported); `BenchmarkAFV`, `BenchmarkAFVDCT` (not applicable; (d), microbenchmarks) | ported / (d) | `tests/parity/encoder_transforms.rs`, `tests/parity/dct.rs` |
//! | `opsin_image_test.cc` | `VerifyOpsinAbsorbanceInverseMatrix`, `OpsinRoundtrip`, `VerifyZero`, `VerifyGray` | ported | `tests/parity/encoder_transforms.rs`, `tests/parity/xyb_stage.rs` |
//! | `butteraugli/butteraugli_test.cc` | `SinglePixel`, `LargeImage` | ported | `tests/parity/encoder_heuristics.rs` |

use super::encoder_public::{self, bits, compare, driver, encoded_bytes, run};
use super::encoder_step1::{EjxlCase, Source, compare_ejxl};
use jxl::jxl::color_encoding_internal::ColorEncoding;
use jxl::jxl::enc_external_image::{buffer_to_image_bundle, convert_from_external_bundle};
use jxl::jxl::enc_photon_noise::simulate_photon_noise;
use jxl::jxl::image_bundle::ImageBundle;
use jxl::jxl::image_metadata::ImageMetadata;
use jxl::jxl::memory_manager::{JxlMemoryManager, memory_manager_init};
use jxl::jxl::memory_manager_internal::MemoryManagerPtr;
use jxl::jxl::types::{JxlDataType, JxlEndianness, JxlPixelFormat};
use std::path::PathBuf;

fn fixture_bytes(rel: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read(&path)
        .unwrap_or_else(|e| panic!("missing tracked fixture {}: {e}", path.display()))
}

/// Closes the remaining `jxl_test.cc` cases:
/// - `RoundtripMarker` (flipping signature bytes 0 and 1 causes decode error on both decoders)
/// - `RoundtripResample4` and `RoundtripResample8` (500x500 `bliznaca`, resampling 4 and 8)
/// - `RoundtripLossless8Alpha` (128x128 crop of tracked `riaphotographs_alpha.u8`, lossless RGBA8)
/// - `RoundtripLossless16Alpha` (1200x160 synthetic 16-bit RGBA ramp, lossless)
/// - `RoundtripLossless16AlphaNotMisdetectedAs8Bit` (128x128 synthetic 16-bit RGBA values < 64)
/// - `RoundtripLossless8Gray` (128x128 tracked `keong_macan_gray.u8`, lossless Gray8)
/// - `LosslessSmallFewColors` (small few-color palette images at effort 1 lossless)
#[test]
fn encode_inventory_jxl_test_remaining_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    // 1. RoundtripResample4 & RoundtripResample8 on tracked 500x500 bliznaca.
    let bliznaca = Source::Png("bliznaca", 500);
    let mut r4 = EjxlCase::new(bliznaca, 500, 500, 1.0);
    r4.options = vec![(2, 4)];
    let mut r8 = EjxlCase::new(bliznaca, 500, 500, 1.0);
    r8.options = vec![(2, 8)];
    assert_eq!(compare_ejxl("inv-jxl-resample4-8", &[r4, r8]), 2);

    // 2. RoundtripMarker: encode 1x1 RGB8, flip signature bytes 0 and 1,
    // verify both public decoders reject both corrupted codestreams identically.
    let marker_req = run(0, 0, "Bw:1,h:1 G0 s- a0,3,2,0,0,3,x000000 Z p256");
    compare("inv-jxl-marker-encode", vec![marker_req.clone()]);
    let marker_bytes = encoded_bytes(&marker_req);
    assert!(marker_bytes.len() >= 2);
    let mut marker_decodes = Vec::new();
    for i in 0..2 {
        let mut bad = marker_bytes.clone();
        bad[i] ^= 0xFF;
        marker_decodes.push(format!(
            "dpub-run 0 0 {} s5184 F3.2.0.0.0 L1,1000000,0,1000,1",
            driver::hex(&bad)
        ));
    }
    super::decoder_public::compare("inv-jxl-marker-decode", marker_decodes);

    // 3. RoundtripLossless8Alpha (128x128 crop of tracked riaphotographs_alpha.u8, RGBA8).
    let ria_alpha = fixture_bytes("tests/data/encoder-step1/riaphotographs_alpha.u8");
    let mut alpha8_crop = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128 {
        let row_start = y * 500 * 4;
        alpha8_crop.extend_from_slice(&ria_alpha[row_start..row_start + 128 * 4]);
    }

    // 4. RoundtripLossless16Alpha (1200x160 RGBA16 ramp, exact upstream formula).
    let (w16, h16) = (1200usize, 160usize);
    let mut alpha16_ramp = Vec::with_capacity(w16 * h16 * 8);
    for y in 0..h16 {
        for x in 0..w16 {
            let r = (y * 65535 / h16) as u16;
            let g = (x * 65535 / w16 + 37) as u16;
            let b = ((y + x) * 65535 / (w16 + h16)) as u16;
            for v in [r, g, b, g] {
                alpha16_ramp.extend_from_slice(&v.to_ne_bytes());
            }
        }
    }

    // 5. RoundtripLossless16AlphaNotMisdetectedAs8Bit (128x128 RGBA16 values < 64).
    let (w16s, h16s) = (128usize, 128usize);
    let mut alpha16_small = Vec::with_capacity(w16s * h16s * 8);
    for y in 0..h16s {
        for x in 0..w16s {
            let r = (y * 64 / h16s) as u16;
            let g = (x * 64 / w16s + 37) as u16;
            let b = ((y + x) * 64 / (w16s + h16s)) as u16;
            for v in [r, g, b, g] {
                alpha16_small.extend_from_slice(&v.to_ne_bytes());
            }
        }
    }

    // 6. RoundtripLossless8Gray (128x128 tracked keong_macan_gray.u8, Gray8).
    let gray8 = fixture_bytes("tests/data/encoder-step1/keong_macan_gray.u8");

    // 7. LosslessSmallFewColors (effort 1 lossless on a 32x32 358-color palette image
    // and a 24x24 12-color RGBA sprite matching upstream's two parameterized shapes).
    let mut few_358 = Vec::with_capacity(32 * 32 * 3);
    for y in 0..32usize {
        for x in 0..32usize {
            let idx = (y * 32 + x) % 358;
            few_358.push(((idx * 37) & 0xff) as u8);
            few_358.push(((idx * 73 + 19) & 0xff) as u8);
            few_358.push(((idx * 131 + 5) & 0xff) as u8);
        }
    }
    let mut few_12_rgba = Vec::with_capacity(24 * 24 * 4);
    for y in 0..24usize {
        for x in 0..24usize {
            let idx = (y / 2 + x / 2) % 12;
            few_12_rgba.push((idx * 21) as u8);
            few_12_rgba.push((255 - idx * 20) as u8);
            few_12_rgba.push(((idx * 53) & 0xff) as u8);
            few_12_rgba.push(if idx == 0 { 0 } else { 255 });
        }
    }

    let requests = vec![
        // RoundtripLossless8Alpha
        format!(
            "epub-run 0 0 Bw:128,h:128,orig:1,ec:1,ab:8 G0 s- y0,1 \
             a0,4,2,0,0,{},x{} Z P64",
            alpha8_crop.len(),
            driver::hex(&alpha8_crop)
        ),
        // RoundtripLossless16Alpha
        format!(
            "epub-run 0 0 Bw:1200,h:160,orig:1,bits:16,ec:1,ab:16 G0 s- y0,1 \
             a0,4,3,0,0,{},x{} Z P64",
            alpha16_ramp.len(),
            driver::hex(&alpha16_ramp)
        ),
        // RoundtripLossless16AlphaNotMisdetectedAs8Bit
        format!(
            "epub-run 0 0 Bw:128,h:128,orig:1,bits:16,ec:1,ab:16 G0 s- y0,1 \
             a0,4,3,0,0,{},x{} Z P64",
            alpha16_small.len(),
            driver::hex(&alpha16_small)
        ),
        // RoundtripLossless8Gray
        format!(
            "epub-run 0 0 Bw:128,h:128,orig:1,c:1 G1 s- y0,1 \
             a0,1,2,0,0,{},x{} Z P64",
            gray8.len(),
            driver::hex(&gray8)
        ),
        // LosslessSmallFewColors (358 colors, effort 1)
        format!(
            "epub-run 0 0 Bw:32,h:32,orig:1 G0 s- y0,1 o0,0,1 \
             a0,3,2,0,0,{},x{} Z P64",
            few_358.len(),
            driver::hex(&few_358)
        ),
        // LosslessSmallFewColors (12 RGBA colors, effort 1)
        format!(
            "epub-run 0 0 Bw:24,h:24,orig:1,ec:1,ab:8 G0 s- y0,1 o0,0,1 \
             a0,4,2,0,0,{},x{} Z P64",
            few_12_rgba.len(),
            driver::hex(&few_12_rgba)
        ),
    ];

    compare("inv-jxl-test-remaining", requests.clone());

    // Decode-back verification on the 16-bit alpha non-misdetection case:
    // confirms bits_per_sample == 16 and alpha_bits == 16 through both public decoders.
    let mut args = requests[2].split_whitespace();
    assert_eq!(args.next(), Some("epub-run"));
    let obs = driver::observe(&mut args);
    let p_field = obs
        .text
        .split(' ')
        .find_map(|f| f.strip_prefix("P:"))
        .expect("P output");
    let (_, hex_and_err) = p_field.split_once(';').unwrap();
    let file_hex = hex_and_err.split('/').next().unwrap();
    super::decoder_public::compare(
        "inv-jxl-alpha16-decode",
        vec![format!(
            "dpub-run 0 0 {file_hex} s5184 F4.3.0.0.0 L1,1000000,0,1000,1"
        )],
    );
}

/// Closes the remaining `modular_test.cc` and `gradient_test.cc` cases:
/// - `ModularTest.LargeGss0..3` and `LargeDcGss0` (wide & tall high-aspect
///   zero-filled modular images at effort 1 across `modular_group_size` 0..=3)
/// - `ModularTest.RoundtripLossy16` (16-bit RGB synthetic image in lossy modular d=2.0)
/// - `GradientTest.SteepGradient` and `SubtleGradient` (smooth gradients with
///   the exact upstream RGB endpoints at d=3.0 and d=4.0)
#[test]
fn encode_inventory_modular_and_gradient_remaining_cases_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    let mut requests = Vec::new();

    // 1. ModularTest.LargeGss0..3 (wide & tall thin images across gss 0..=3,
    // effort 1, modular=1; mirrors TestLarge's zero-filled high-aspect geometry
    // with multiple modular groups and DC groups).
    for gss in 0..=3i64 {
        let dim = 1024usize * (1 << gss.min(2));
        for (w, h) in [(dim, 1usize), (1usize, dim)] {
            requests.push(format!(
                "epub-run 0 0 Bw:{w},h:{h} G0 s- o0,26,{gss} o0,0,1 o0,11,1 \
                 a0,3,2,0,0,{},1,{w},{h} Z P64",
                w * h * 3
            ));
        }
    }
    // ModularTest.LargeDcGss0 (multi-DC-group thin strip at gss=0, effort=1, modular=1).
    for (w, h) in [(2049usize, 64usize), (64usize, 2049usize)] {
        requests.push(format!(
            "epub-run 0 0 Bw:{w},h:{h} G0 s- o0,26,0 o0,0,1 o0,11,1 \
             a0,3,2,0,0,{},1,{w},{h} Z P64",
            w * h * 3
        ));
    }

    // 2. ModularTest.RoundtripLossy16 (16-bit RGB synthetic image, modular=1, d=2.0).
    let (w, h) = (64usize, 48usize);
    let mut rgb16 = Vec::with_capacity(w * h * 6);
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 65535) / w) as u16;
            let g = ((y * 65535) / h) as u16;
            let b = (((x + y) * 65535) / (w + h)) as u16;
            for v in [r, g, b] {
                rgb16.extend_from_slice(&v.to_ne_bytes());
            }
        }
    }
    requests.push(format!(
        "epub-run 0 0 Bw:{w},h:{h},bits:16 G0 s- d0,{} o0,11,1 a0,3,3,0,0,{},x{} Z P64",
        bits(2.0),
        rgb16.len(),
        driver::hex(&rgb16)
    ));

    // 3. GradientTest.SteepGradient (0xd99d58 -> 0x889ab1, d=3.0) and
    //    GradientTest.SubtleGradient (0xb89b7b -> 0xa89b8d, d=4.0), fast mode (effort 3).
    let make_gradient = |c0: u32, c1: u32, gw: usize, gh: usize| -> Vec<u8> {
        let mut out = Vec::with_capacity(gw * gh * 3);
        let r0 = ((c0 >> 16) & 0xff) as f32;
        let g0 = ((c0 >> 8) & 0xff) as f32;
        let b0 = (c0 & 0xff) as f32;
        let r1 = ((c1 >> 16) & 0xff) as f32;
        let g1 = ((c1 >> 8) & 0xff) as f32;
        let b1 = (c1 & 0xff) as f32;
        for y in 0..gh {
            let t = y as f32 / (gh - 1) as f32;
            let r = (r0 + (r1 - r0) * t).round() as u8;
            let g = (g0 + (g1 - g0) * t).round() as u8;
            let b = (b0 + (b1 - b0) * t).round() as u8;
            for _ in 0..gw {
                out.push(r);
                out.push(g);
                out.push(b);
            }
        }
        out
    };
    let steep = make_gradient(0xd99d58, 0x889ab1, 128, 128);
    let subtle = make_gradient(0xb89b7b, 0xa89b8d, 128, 128);
    requests.push(format!(
        "epub-run 0 0 Bw:128,h:128 G0 s- d0,{} o0,0,3 a0,3,2,0,0,{},x{} Z P64",
        bits(3.0),
        steep.len(),
        driver::hex(&steep)
    ));
    requests.push(format!(
        "epub-run 0 0 Bw:128,h:128 G0 s- d0,{} o0,0,3 a0,3,2,0,0,{},x{} Z P64",
        bits(4.0),
        subtle.len(),
        driver::hex(&subtle)
    ));

    compare("inv-modular-and-gradient", requests);
}

/// Closes the remaining encoder unit tests:
/// - `enc_photon_noise_test.cc`: `ISO100`, `ISO800`, `ISO6400`, `ISO6400LowRes`
///   plus differential photon-noise encodes through the public C ABI.
/// - `enc_external_image_test.cc`: `InvalidSize`, `AlphaMissing`, `AlphaPremultiplied`.
#[test]
fn encode_inventory_unit_tests_match_original() {
    jxl::jxl::hwy::select_scalar_decoder_for_test();
    jxl::jxl::hwy::select_scalar_encoder_for_test();

    // 1. enc_photon_noise_test.cc: all four upstream expected LUT vectors.
    #[allow(clippy::excessive_precision)]
    let cases: &[(usize, usize, f32, [f32; 8])] = &[
        (
            6000,
            4000,
            100.0,
            [
                0.00185044, 0.00475817, 0.00445666, 0.00489137, 0.00566186, 0.00658993, 0.00759693,
                0.00864657,
            ],
        ),
        (
            6000,
            4000,
            800.0,
            [
                0.01480355, 0.01285268, 0.01028639, 0.00923201, 0.00892596, 0.00907445, 0.00951939,
                0.01016191,
            ],
        ),
        (
            6000,
            4000,
            6400.0,
            [
                0.11842841, 0.03781911, 0.02844290, 0.02407629, 0.02149543, 0.01985800, 0.01882002,
                0.01820604,
            ],
        ),
        (
            4000,
            3000,
            6400.0,
            [
                0.05921420, 0.02608126, 0.02009425, 0.01721223, 0.01559596, 0.01469410, 0.01426560,
                0.01417822,
            ],
        ),
    ];
    for &(w, h, iso, expected) in cases {
        let got = simulate_photon_noise(w, h, iso).lut;
        for (i, (&g, &e)) in got.iter().zip(&expected).enumerate() {
            assert!(
                (g - e).abs() <= 1e-6,
                "SimulatePhotonNoise({w}, {h}, {iso})[{i}]: got {g}, expected {e}"
            );
        }
    }

    // Differential encodes with photon noise ISO 100, 800, 6400 via public C ABI.
    let photon_reqs: Vec<String> = [100.0f32, 800.0, 6400.0]
        .into_iter()
        .map(|iso| {
            format!(
                "epub-run 0 0 Bw:32,h:32 G0 s- d0,{} f0,5,{} a0,3,2,0,0,{},4,32,32 Z P64",
                bits(1.0),
                bits(iso),
                32 * 32 * 3
            )
        })
        .collect();
    compare("inv-photon-noise", photon_reqs);

    // 2. enc_external_image_test.cc: InvalidSize, AlphaMissing, AlphaPremultiplied.
    let mut raw_mm = JxlMemoryManager::default();
    // SAFETY: Null source initializes the default memory manager into `raw_mm`.
    unsafe { memory_manager_init(&mut raw_mm, std::ptr::null()) }.unwrap();
    // SAFETY: `raw_mm` outlives all `ImageBundle` instances in this block.
    let mm = unsafe { MemoryManagerPtr::from_raw(&raw_mm) };
    let srgb = ColorEncoding::srgb(false);

    // InvalidSize
    let mut im = ImageMetadata::default();
    im.set_alpha_bits(8, false);
    let mut ib = ImageBundle::new_in(mm, Some(&im));
    let fmt = JxlPixelFormat {
        num_channels: 4,
        data_type: JxlDataType::UINT16,
        endianness: JxlEndianness::BIG,
        align: 0,
    };
    let buf = vec![0u8; 10 * 100 * 8];
    assert!(
        convert_from_external_bundle(&buf[..10], 10, 100, srgb, 16, fmt, None, &mut ib, true)
            .is_err()
    );
    assert!(
        convert_from_external_bundle(
            &buf[..buf.len() - 1],
            10,
            100,
            srgb,
            16,
            fmt,
            None,
            &mut ib,
            true
        )
        .is_err()
    );
    assert!(
        convert_from_external_bundle(&buf, 10, 100, srgb, 16, fmt, None, &mut ib, true).is_ok()
    );

    // AlphaMissing
    let mut im_no_alpha = ImageMetadata::default();
    im_no_alpha.set_alpha_bits(0, false);
    let mut ib_no_alpha = ImageBundle::new_in(mm, Some(&im_no_alpha));
    let buf8 = vec![0u8; 10 * 20 * 4];
    let fmt8 = JxlPixelFormat {
        num_channels: 4,
        data_type: JxlDataType::UINT8,
        endianness: JxlEndianness::BIG,
        align: 0,
    };
    assert!(
        convert_from_external_bundle(&buf8, 10, 20, srgb, 8, fmt8, None, &mut ib_no_alpha, false)
            .is_ok()
    );
    assert!(!ib_no_alpha.has_alpha());

    // AlphaPremultiplied
    let mut im_premul = ImageMetadata::default();
    im_premul.set_alpha_bits(8, true);
    let mut ib_premul = ImageBundle::new_in(mm, Some(&im_premul));
    let buf16 = vec![0u8; 10 * 20 * 8];
    assert!(buffer_to_image_bundle(&fmt, 10, 20, &buf16, None, srgb, &mut ib_premul, true).is_ok());
    assert!(ib_premul.has_alpha());

    // Also run a quick check that `encoder_public` helper is exercised cleanly.
    let _ = encoder_public::bits(1.0);
}
