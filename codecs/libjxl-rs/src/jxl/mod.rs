pub mod ac_context;
pub mod ac_strategy;
pub mod alpha;
pub mod ans_common;
pub mod ans_params;
pub mod base;
pub mod blending;
pub mod butteraugli;
pub mod butteraugli_simd;
pub mod chroma_from_luma;
pub mod cms;
pub mod cms_interface;
pub mod codestream_header;
pub mod coeff_order;
pub mod coeff_order_fwd;
pub mod color_encoding;
pub mod color_encoding_internal;
mod color_space_transform;
pub mod common;
pub mod compressed_dc;
pub mod convolve;
pub mod convolve_slow;
pub mod convolve_symmetric5;
pub mod dct;
pub mod dct_scales;
pub mod dct_util;
pub mod dec_ans;
pub mod dec_bit_reader;
pub mod dec_cache;
pub mod dec_context_map;
pub mod dec_external_image;
pub mod dec_frame;
pub mod dec_group;
pub mod dec_group_border;
pub mod dec_group_render;
pub mod dec_huffman;
pub mod dec_modular;
pub mod dec_noise;
pub mod dec_patch_dictionary;
pub mod dec_transforms;
pub mod dec_xyb;
pub mod dec_xyb_scalar;
pub mod decode;
pub mod decode_abi;
pub mod decode_to_jpeg;
pub mod decoder_input;
pub mod decoder_input_cursor;
pub mod enc_ac_strategy;
pub mod enc_adaptive_quantization;
pub mod enc_ans;
mod enc_ans_histogram;
pub mod enc_ans_params;
pub mod enc_aux_out;
pub mod enc_bit_writer;
pub mod enc_butteraugli_comparator;
pub mod enc_cache;
pub mod enc_chroma_from_luma;
pub mod enc_cluster;
pub mod enc_coeff_order;
pub mod enc_comparator;
pub mod enc_context_map;
pub mod enc_convolve_separable5;
pub mod enc_convolve_separable5_simd;
pub mod enc_debug_image;
pub mod enc_detect_dots;
pub mod enc_detect_dots_simd;
pub mod enc_dot_dictionary;
pub mod enc_downsample;
pub mod enc_entropy;
pub mod enc_entropy_coder;
pub mod enc_external_image;
pub mod enc_fast_lossless;
mod enc_fast_lossless_simd;
pub mod enc_fields;
pub mod enc_frame;
pub mod enc_frame_vardct;
pub mod enc_gaborish;
pub mod enc_gamma_correct;
pub mod enc_group;
pub mod enc_heuristics;
pub mod enc_heuristics_ar;
pub mod enc_heuristics_lossy;
pub mod enc_huffman;
pub mod enc_huffman_tree;
pub mod enc_icc_codec;
pub mod enc_image_bundle;
pub mod enc_linalg;
pub mod enc_lz77;
mod enc_lz77_costs;
pub mod enc_modular;
pub mod enc_modular_simd;
pub mod enc_noise;
pub mod enc_optimize;
pub mod enc_params;
pub mod enc_patch_dictionary;
pub mod enc_photon_noise;
pub mod enc_progressive_split;
pub mod enc_quant_weights;
pub mod enc_splines;
pub mod enc_toc;
pub mod enc_transforms;
pub mod enc_xyb;
pub mod encode;
pub mod encode_abi;
pub mod encode_internal;
pub mod entropy_coder;
pub mod epf;
pub mod field_encodings;
pub mod fields;
pub mod frame_dimensions;
pub mod frame_header;
pub mod gain_map;
pub mod headers;
pub mod huffman_table;
// Highway operations of the NEON and AVX2 SIMD paths (ADR 0004).
pub mod hwy;
pub mod icc_codec;
pub mod icc_codec_common;
pub mod image;
pub mod image_bundle;
pub mod image_metadata;
mod image_metadata_weights;
pub mod image_ops;
pub mod inverse_mtf;
pub mod jpeg;
pub mod lehmer_code;
pub mod loop_filter;
pub mod luminance;
pub mod memory_manager;
pub mod memory_manager_internal;
pub mod modular;
pub mod noise;
pub mod opsin_params;
pub mod pack_signed;
pub mod padded_bytes;
pub mod padded_bytes_callbacks;
pub mod passes_state;
pub mod patch_dictionary_internal;
pub mod quant_weights;
pub mod quantizer;
pub mod quantizer_inl;
pub mod render_pipeline;
pub mod splines;
pub mod toc;
pub mod types;
pub mod xorshift128plus;

pub mod box_content_decoder;

// vardct kernels: the SIMD VarDCT decode kernels (port ADR 0004, Plan item 2).
pub mod compressed_dc_simd;
pub mod dct_simd;
pub mod dec_group_simd;
pub mod dec_transforms_simd;
pub mod quant_weights_simd;
// end vardct kernels

// public gate: test observation of what a decode reaches (port ADR 0004).
#[doc(hidden)]
pub mod decode_trace;
// end public gate
// modular: the SIMD modular and output-conversion kernels (port ADR 0004,
// Plan item 2).
pub mod dec_external_image_simd;
pub mod dec_modular_simd;
// end modular
// stages2: SIMD noise generation and spline rendering (ADR 0004 Plan item 1).
pub mod dec_noise_simd;
pub mod splines_simd;
// end stages2
// encoder simd: the encoder's SIMD kernels (port ADR 0004, "Encoder path").
pub mod enc_group_simd;
pub mod enc_transforms_simd;
pub mod enc_xyb_simd;
// end encoder simd
// encoder acs: the AC strategy search of enc_ac_strategy (port ADR 0004,
// "Encoder path").
pub mod enc_ac_strategy_simd;
// end encoder acs
// encoder cfl: the encoder's chroma-from-luma SIMD kernels (port ADR 0004,
// "Encoder path").
pub mod convolve_symmetric5_simd;
pub mod enc_chroma_from_luma_simd;
// end encoder cfl
// encoder entropy: the encoder's smaller SIMD exports (port ADR 0004,
// "Encoder path").
pub mod enc_ans_simd;
pub mod enc_cluster_simd;
pub mod enc_entropy_coder_simd;
pub mod enc_modular_simd_simd;
// end encoder entropy
// encoder step 1: read-only checkpoint observation of the frame encoder
// (#118, tests/parity/encoder_step1_checkpoints.rs).
pub mod enc_checkpoints;
// end encoder step 1
// encoder aq: the SIMD AdaptiveQuantizationMap (port ADR 0004, "Encoder path").
pub mod enc_adaptive_quantization_simd;
// end encoder aq
