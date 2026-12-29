/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

//! The C-ABI types and constants that libaom's decoder modules share.
//!
//! They follow the headers of the pinned original, in the order of those
//! headers. `tools/check_aom_abi.py` compares every record with the original C
//! layout.

#![forbid(unsafe_code)]

use crate::platform::{pthread_cond_t, pthread_mutex_t};
use crate::types::*;

// ---- av1/decoder/decoder.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DecoderCodingBlock {
    pub __aom_align_xd: [crate::platform::Align32; 0],

    pub xd: MACROBLOCKD,
    pub corrupted: i32,
    pub mc_buf: [*mut u8; 2],
    pub dqcoeff_block: [*mut tran_low_t; 3],
    pub cb_offset: [u16; 3],
    pub eob_data: [*mut eob_info; 3],
    pub txb_offset: [u16; 3],
    pub ref_mv_count: [u8; 29],
}

pub type decode_block_visitor_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *const AV1_COMMON,
        *mut DecoderCodingBlock,
        *mut aom_reader,
        i32,
        i32,
        i32,
        TX_SIZE,
    ) -> (),
>;

pub type predict_inter_block_visitor_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut AV1_COMMON, *mut DecoderCodingBlock, BLOCK_SIZE) -> ()>;

pub type cfl_store_inter_block_visitor_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut AV1_COMMON, *mut MACROBLOCKD) -> ()>;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct ThreadData {
    pub dcb: DecoderCodingBlock,
    pub cb_buffer_base: CB_BUFFER,
    pub bit_reader: *mut aom_reader,
    pub mc_buf: [*mut u8; 2],
    pub seg_mask: *mut u8,
    pub mc_buf_size: i32,
    pub mc_buf_use_highbd: i32,
    pub tmp_conv_dst: *mut CONV_BUF_TYPE,
    pub tmp_obmc_bufs: [*mut u8; 2],
    pub read_coeffs_tx_intra_block_visit: decode_block_visitor_fn_t,
    pub predict_and_recon_intra_block_visit: decode_block_visitor_fn_t,
    pub read_coeffs_tx_inter_block_visit: decode_block_visitor_fn_t,
    pub inverse_tx_inter_block_visit: decode_block_visitor_fn_t,
    pub predict_inter_block_visit: predict_inter_block_visitor_fn_t,
    pub cfl_store_inter_block_visit: cfl_store_inter_block_visitor_fn_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1DecRowMTJobInfo {
    pub tile_row: i32,
    pub tile_col: i32,
    pub mi_row: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1DecRowMTSyncData {
    pub mutex_: *mut pthread_mutex_t,
    pub cond_: *mut pthread_cond_t,
    pub allocated_sb_rows: i32,
    pub cur_sb_col: *mut i32,
    pub sync_range: i32,
    pub intrabc_extra_top_right_sb_delay: i32,
    pub mi_rows: i32,
    pub mi_cols: i32,
    pub mi_rows_parse_done: i32,
    pub mi_rows_decode_started: i32,
    pub num_threads_working: i32,
}

pub type AV1DecRowMTSync = AV1DecRowMTSyncData;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1DecRowMTInfo {
    pub tile_rows_start: i32,
    pub tile_rows_end: i32,
    pub tile_cols_start: i32,
    pub tile_cols_end: i32,
    pub start_tile: i32,
    pub end_tile: i32,
    pub mi_rows_to_decode: i32,
    pub mi_rows_parse_done: i32,
    pub mi_rows_decode_started: i32,
    pub row_mt_exit: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileDataDec {
    pub tile_info: TileInfo,
    pub bit_reader: aom_reader,
    pub __aom_align_tctx: [crate::platform::Align16; 0],
    pub tctx: FRAME_CONTEXT,
    pub dec_row_mt_sync: AV1DecRowMTSync,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileBufferDec {
    pub data: *const u8,
    pub size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DataBuffer {
    pub data: *const u8,
    pub size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct EXTERNAL_REFERENCES {
    pub refs: [YV12_BUFFER_CONFIG; 128],
    pub num: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct TileJobsDec {
    pub tile_buffer: *mut TileBufferDec,
    pub tile_data: *mut TileDataDec,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1DecTileMTData {
    pub job_mutex: *mut pthread_mutex_t,
    pub job_queue: *mut TileJobsDec,
    pub jobs_enqueued: i32,
    pub jobs_dequeued: i32,
    pub alloc_tile_rows: i32,
    pub alloc_tile_cols: i32,
}

pub type AV1DecTileMT = AV1DecTileMTData;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AV1Decoder {
    pub dcb: DecoderCodingBlock,
    pub __aom_align_common: [crate::platform::Align32; 0],
    pub common: AV1_COMMON,
    pub lf_worker: AVxWorker,
    pub lf_row_sync: AV1LfSync,
    pub lr_row_sync: AV1LrSync,
    pub lr_ctxt: AV1LrStruct,
    pub cdef_sync: AV1CdefSync,
    pub cdef_worker: *mut AV1CdefWorkerData,
    pub tile_workers: *mut AVxWorker,
    pub num_workers: i32,
    pub thread_data: *mut DecWorkerData,
    pub td: ThreadData,
    pub tile_data: *mut TileDataDec,
    pub allocated_tiles: i32,
    pub tile_buffers: [[TileBufferDec; 64]; 64],
    pub tile_mt_info: AV1DecTileMT,
    pub output_all_layers: i32,
    pub output_frames: [*mut RefCntBuffer; 4],
    pub num_output_frames: usize,
    pub decoding_first_frame: i32,
    pub allow_lowbitdepth: i32,
    pub max_threads: i32,
    pub inv_tile_order: i32,
    pub need_resync: i32,
    pub reset_decoder_state: i32,
    pub tile_size_bytes: i32,
    pub tile_col_size_bytes: i32,
    pub dec_tile_row: i32,
    pub dec_tile_col: i32,
    pub sequence_header_ready: i32,
    pub sequence_header_changed: i32,
    pub operating_point: i32,
    pub current_operating_point: i32,
    pub frame_size_limit: u32,
    pub seen_frame_header: i32,
    pub next_start_tile: i32,
    pub camera_frame_header_ready: i32,
    pub frame_header_size: usize,
    pub obu_size_hdr: DataBuffer,
    pub output_frame_width_in_tiles_minus_1: i32,
    pub output_frame_height_in_tiles_minus_1: i32,
    pub tile_count_minus_1: i32,
    pub coded_tile_data_size: u32,
    pub ext_tile_debug: u32,
    pub row_mt: u32,
    pub ext_refs: EXTERNAL_REFERENCES,
    pub tile_list_outbuf: YV12_BUFFER_CONFIG,
    pub cb_buffer_base: *mut CB_BUFFER,
    pub cb_buffer_alloc_size: i32,
    pub allocated_row_mt_sync_rows: i32,
    pub row_mt_mutex_: *mut pthread_mutex_t,
    pub row_mt_cond_: *mut pthread_cond_t,
    pub frame_row_mt_info: AV1DecRowMTInfo,
    pub metadata: *mut aom_metadata_array_t,
    pub context_update_tile_id: i32,
    pub skip_loop_filter: i32,
    pub skip_film_grain: i32,
    pub is_annexb: i32,
    pub valid_for_referencing: [i32; 8],
    pub is_fwd_kf_present: i32,
    pub is_arf_frame_present: i32,
    pub num_tile_groups: i32,
    pub sframe_info: aom_s_frame_info,
    pub seq_params: SequenceHeader,
    pub buffer_removal_time_present: bool,
    pub error: aom_internal_error_info,
    pub number_temporal_layers: u32,
    pub number_spatial_layers: u32,
}

pub type palette_visitor_fn_t =
    Option<unsafe extern "C-unwind" fn(*mut MACROBLOCKD, i32, *mut aom_reader) -> ()>;

pub type block_visitor_fn_t = Option<
    unsafe extern "C-unwind" fn(
        *mut AV1Decoder,
        *mut ThreadData,
        i32,
        i32,
        *mut aom_reader,
        PARTITION_TYPE,
        BLOCK_SIZE,
    ) -> (),
>;

// ---- av1/decoder/dthread.h ----

#[derive(Copy, Clone)]
#[repr(C)]
pub struct DecWorkerData {
    pub td: *mut ThreadData,
    pub data_end: *const u8,
    pub error_info: aom_internal_error_info,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct FrameWorkerData {
    pub pbi: *mut AV1Decoder,
    pub data: *const u8,
    pub data_end: *const u8,
    pub data_size: usize,
    pub user_priv: *mut core::ffi::c_void,
    pub received_frame: i32,
    pub frame_context_ready: i32,
    pub frame_decoded: i32,
}
