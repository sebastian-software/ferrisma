//! Parallel strip and restart-interval decoding over the translated libjpeg API
//! (ADR 0006, issue #221). Not an upstream file.
//!
//! Three execution paths share one post-entropy rendering engine (IDCT,
//! upsampling and color conversion) that invokes the exact same scalar and
//! SIMD kernels as single-threaded decoding, guaranteeing bit-identical pixels
//! across thread counts:
//!
//! 1. **Restart-interval (`DRI` / `RST0..RST7`) parallel decode** for
//!    single-scan sequential Huffman images with restart markers: scans restart
//!    marker offsets once, then decodes restart intervals (Huffman + IDCT +
//!    upsampling + color conversion) in parallel across worker threads in
//!    memory-bounded horizontal bands.
//! 2. **Pipelined post-entropy parallel decode** for single-scan sequential
//!    Huffman images without restart markers: the calling thread continuously
//!    entropy-decodes strips of iMCU rows while worker threads execute IDCT,
//!    upsampling and color conversion on completed strips in parallel.
//! 3. **Progressive and multi-scan parallel decode**: all DCT coefficients are
//!    already resident in `virt_barray_list` after `jpeg_start_decompress`, so
//!    worker threads run block smoothing (when enabled), IDCT, upsampling and
//!    color conversion directly from the shared coefficient arrays in
//!    memory-bounded horizontal bands.
//!
//! Any unsupported mode, malformed restart stream, tight memory budget, or
//! small image falls back cleanly to single-threaded decoding so warnings,
//! errors and pixels match libjpeg-turbo identically.

use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};

use crate::jconfig::BITS_IN_JSAMPLE;
use crate::jdapistd::{jpeg_read_scanlines, jpeg_skip_scanlines};
use crate::jdcoefct::{decompress_smooth_data, start_iMCU_row};
use crate::jdcolor::my_color_deconverter;
use crate::jddctmgr::my_idct_controller;
#[cfg(target_pointer_width = "64")]
use crate::jdhuff::FAST_LOOKAHEAD;
use crate::jdhuff::{BIT_BUF_SIZE, HUFF_EXTEND, HUFF_LOOKAHEAD, bit_buf_type, d_derived_tbl};
use crate::jdmainct::{CTX_POSTPONED_ROW, set_wraparound_pointers};
use crate::jdmaster::my_decomp_master;
use crate::jdmerge::my_merged_upsampler;
use crate::jdsample::{ColorBuf, my_upsampler};
use crate::jerror::ErrorExit;
use crate::jmemmgr::{ALIGN_SIZE, jvirt_barray_control};
use crate::jmorecfg::{JCOEF, JDIMENSION, JOCTET, JSAMPLE, MAX_COMPONENTS};
use crate::jpegint::{
    DSTATE_SCANNING, JLONG, inverse_DCT_method_ptr, jpeg_entropy_decoder_impl, jpeg_upsampler_impl,
};
use crate::jpeglib::{
    D_MAX_BLOCKS_IN_MCU, DCTSIZE2, JBLOCK, JSAMPROWS, JSAMPROWS_MUT, MAX_COMPS_IN_SCAN,
    NUM_HUFF_TBLS, RowList, RowListAt, RowListMut, SampleArray, j_decompress_ptr,
    jpeg_component_info, jpeg_decompress_struct, jpeg_error_mgr, jvirt_barray_ptr,
};
use crate::jutils::{jcopy_block_row, jpeg_natural_order, jround_up};

/// Minimum output pixel count (`output_width * rows`) before spawning workers.
const MIN_PARALLEL_PIXELS: u64 = 262_144;

/// Minimum whole iMCU rows required before spawning workers.
const MIN_PARALLEL_IMCU_ROWS: u32 = 4;

/// Default ceiling on internal parallel strip working memory (16 MiB).
const DEFAULT_MAX_WORKING_BYTES: usize = 16 * 1024 * 1024;

/// Natural-order positions for progressive block smoothing (mirrors `jdcoefct.rs`).
const Q01_POS: usize = 1;
const Q10_POS: usize = 8;
const Q20_POS: usize = 16;
const Q11_POS: usize = 9;
const Q02_POS: usize = 2;
const Q03_POS: usize = 3;
const Q12_POS: usize = 10;
const Q21_POS: usize = 17;
const Q30_POS: usize = 24;
const SAVED_COEFS: usize = 10;

/// Minimum bytes remaining in an interval buffer for the fast Huffman decoder
/// (mirrors `jdhuff.rs` `BUFSIZE`).
const HUFF_FAST_BUFSIZE: usize = DCTSIZE2 * 8;

/// Target bit-buffer fill depth (mirrors `jdhuff.rs` `MIN_GET_BITS`).
const MIN_GET_BITS: i32 = BIT_BUF_SIZE - 7;

/// Rounds `n` up to a multiple of `align` (a power of two).
const fn round_up_pow2(n: usize, align: usize) -> usize {
    (n + align - 1) & !(align - 1)
}

/// Allocates a zeroed `SampleArray` with SIMD-aligned row stride matching
/// `jmemmgr::alloc_sarray`.
fn alloc_aligned_sarray(samples_per_row: usize, num_rows: usize) -> SampleArray {
    let stride = round_up_pow2(samples_per_row.max(1), 2 * ALIGN_SIZE);
    let buffer = vec![0u8; stride * num_rows];
    let rows = (0..num_rows).map(|r| r * stride).collect();
    SampleArray { buffer, rows }
}

/// Outcome of a parallel streaming decode attempt.
pub(crate) enum ParallelOutcome<E> {
    /// Parallel decoding handled `rows` scanlines (advancing `cinfo` cleanly).
    Done(u32),
    /// The input or state is not eligible; caller should run single-threaded.
    Fallback,
    /// Starting a parallel worker thread failed.
    ThreadSpawn,
    /// A libjpeg error occurred during entropy decoding.
    DecodeError(ErrorExit),
    /// The caller's row sink returned an error.
    SinkError(E),
}

#[cfg(test)]
thread_local! {
    /// Test-only fault injection: when `Some(n)`, fail the `n`-th scoped worker
    /// spawn attempt on this thread (0-based) with `WouldBlock`.
    static FAIL_SPAWN_AFTER: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

fn spawn_scoped_worker<'scope, 'env, F, T>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    f: F,
) -> std::io::Result<std::thread::ScopedJoinHandle<'scope, T>>
where
    F: FnOnce() -> T + Send + 'scope,
    T: Send + 'scope,
{
    #[cfg(test)]
    {
        let should_fail = FAIL_SPAWN_AFTER.with(|cell| match cell.get() {
            Some(0) => {
                cell.set(None);
                true
            }
            Some(n) => {
                cell.set(Some(n - 1));
                false
            }
            None => false,
        });
        if should_fail {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "injected thread spawn failure",
            ));
        }
    }
    std::thread::Builder::new().spawn_scoped(scope, f)
}

/// Per-component metadata hoisted once per scan for single-pass IDCT.
#[derive(Clone, Copy)]
struct OnepassComp {
    comp_idx: usize,
    component_index: usize,
    component_needed: bool,
    inverse_dct: Option<inverse_DCT_method_ptr>,
    mcu_width: usize,
    mcu_height: i32,
    mcu_blocks: usize,
    dct_scaled_size: i32,
    mcu_sample_width: JDIMENSION,
    last_col_width: usize,
    last_row_height: i32,
}

/// Which upsampler variant is active.
#[derive(Clone)]
enum UpsampleTemplate {
    Separate {
        upsample: Box<my_upsampler>,
        color_buf_widths: [Option<usize>; MAX_COMPONENTS],
    },
    Merged {
        upsample: my_merged_upsampler,
        spare_len: Option<usize>,
    },
}

/// Immutable, `Send + Sync` snapshot of the post-entropy decode configuration.
///
/// Captures only the read-only tables, geometry and function pointers that
/// IDCT, upsampling and color conversion read from `cinfo`, so worker threads
/// can materialize lightweight local `jpeg_decompress_struct<'static>` values
/// without any `unsafe` code.
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors jpeg_decompress_struct flags"
)]
#[derive(Clone)]
struct RenderContext {
    output_width: JDIMENSION,
    output_height: JDIMENSION,
    num_components: usize,
    out_color_components: i32,
    output_components: usize,
    out_color_space: crate::jpeglib::J_COLOR_SPACE,
    max_h_samp_factor: i32,
    max_v_samp_factor: i32,
    min_dct_scaled_size: i32,
    total_imcu_rows: JDIMENSION,
    mcus_per_row: JDIMENSION,
    mcu_rows_in_scan: JDIMENSION,
    blocks_in_mcu: usize,
    comps_in_scan: usize,
    cur_comp_info: [Option<usize>; MAX_COMPS_IN_SCAN],
    mcu_membership: [i32; D_MAX_BLOCKS_IN_MCU],
    data_precision: i32,
    dct_method: crate::jpeglib::J_DCT_METHOD,
    do_fancy_upsampling: bool,
    ccir601_sampling: bool,
    progressive_mode: bool,
    comp_info: Vec<jpeg_component_info>,
    sample_range_limit: Vec<JSAMPLE>,
    master: my_decomp_master,
    idct: my_idct_controller,
    cconvert: Option<my_color_deconverter>,
    upsample: UpsampleTemplate,
    need_context_rows: bool,
    rgroup: [usize; MAX_COMPONENTS],
    imcu_height: [usize; MAX_COMPONENTS],
    plane_samples_per_row: [usize; MAX_COMPONENTS],
    needs_v_context: [bool; MAX_COMPONENTS],
    lines_per_imcu: usize,
    row_bytes: usize,
    scan_comps: [OnepassComp; MAX_COMPS_IN_SCAN],
    /// For single-component scans, an iMCU row has `v_samp_factor` MCU rows.
    mcu_rows_per_full_imcu: usize,
    mcu_rows_last_imcu: usize,
    /// Number of cropped MCU columns stored per MCU row (`last - first + 1`).
    cropped_mcu_cols: usize,
    /// Number of blocks per cropped MCU row for components that need vertical
    /// context (`yindex = 0` or `v_samp - 1`).
    context_block_row_len: usize,
    /// Per-component offset into a context block-row buffer (if `needs_v_context`).
    context_comp_offset: [usize; MAX_COMPONENTS],
}

impl RenderContext {
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::too_many_lines,
        reason = "snapshots all read-only libjpeg fields once per decode"
    )]
    fn from_cinfo(cinfo: &jpeg_decompress_struct<'_>) -> Self {
        let num_components = cinfo.num_components as usize;
        let comps_in_scan = cinfo.comps_in_scan as usize;
        let max_v = cinfo.max_v_samp_factor as usize;
        let min_dct = cinfo.min_DCT_scaled_size as usize;
        let lines_per_imcu = max_v * min_dct;
        let output_components = cinfo.output_components as usize;
        let row_bytes = (cinfo.output_width as usize) * output_components;
        let comp_info = cinfo.comp_info().to_vec();
        let need_context_rows = cinfo.upsample().need_context_rows;

        let mut rgroup = [0usize; MAX_COMPONENTS];
        let mut imcu_height = [0usize; MAX_COMPONENTS];
        let mut plane_samples_per_row = [0usize; MAX_COMPONENTS];
        let mut needs_v_context = [false; MAX_COMPONENTS];

        for ci in 0..num_components {
            let comp = &comp_info[ci];
            let ih = (comp.v_samp_factor * comp.DCT_scaled_size) as usize;
            let rg = ih / min_dct;
            rgroup[ci] = rg;
            imcu_height[ci] = ih;
            plane_samples_per_row[ci] =
                (comp.width_in_blocks as usize) * (comp.DCT_scaled_size as usize);
            needs_v_context[ci] = need_context_rows && comp.component_needed && rg < max_v;
        }

        let upsample = match cinfo.upsample.as_deref().expect("cinfo->upsample is NULL") {
            jpeg_upsampler_impl::my_upsampler(up) => {
                let mut template = up.clone();
                let mut color_buf_widths = [None; MAX_COMPONENTS];
                let default_width = jround_up(
                    core::ffi::c_long::from(cinfo.output_width),
                    core::ffi::c_long::from(cinfo.max_h_samp_factor),
                ) as usize;
                for ci in 0..num_components {
                    if let ColorBuf::Own(_) = &template.color_buf[ci] {
                        color_buf_widths[ci] = Some(default_width);
                        template.color_buf[ci] = ColorBuf::None;
                    }
                }
                UpsampleTemplate::Separate {
                    upsample: Box::new(template),
                    color_buf_widths,
                }
            }
            jpeg_upsampler_impl::my_merged_upsampler(up) => {
                let mut template = up.clone();
                let spare_len = template.spare_row.as_ref().map(Vec::len);
                template.spare_row = None;
                UpsampleTemplate::Merged {
                    upsample: template,
                    spare_len,
                }
            }
        };

        let mut scan_comps = [OnepassComp {
            comp_idx: 0,
            component_index: 0,
            component_needed: false,
            inverse_dct: None,
            mcu_width: 0,
            mcu_height: 0,
            mcu_blocks: 0,
            dct_scaled_size: 0,
            mcu_sample_width: 0,
            last_col_width: 0,
            last_row_height: 0,
        }; MAX_COMPS_IN_SCAN];
        let idct_methods = &cinfo.idct().inverse_DCT;
        for (ci, slot) in scan_comps.iter_mut().enumerate().take(comps_in_scan) {
            let comp_idx = cinfo.cur_comp_info[ci].expect("cur_comp_info[ci] is NULL");
            let comp = &comp_info[comp_idx];
            let component_index = comp.component_index as usize;
            let inverse_dct = if comp.component_needed {
                Some(idct_methods[component_index].expect("inverse_DCT is NULL"))
            } else {
                None
            };
            *slot = OnepassComp {
                comp_idx,
                component_index,
                component_needed: comp.component_needed,
                inverse_dct,
                mcu_width: comp.MCU_width as usize,
                mcu_height: comp.MCU_height,
                mcu_blocks: comp.MCU_blocks as usize,
                dct_scaled_size: comp.DCT_scaled_size,
                mcu_sample_width: comp.MCU_sample_width as JDIMENSION,
                last_col_width: comp.last_col_width as usize,
                last_row_height: comp.last_row_height,
            };
        }

        let (mcu_rows_per_full_imcu, mcu_rows_last_imcu) = if comps_in_scan > 1 {
            (1, 1)
        } else {
            let comp = &comp_info[cinfo.cur_comp_info[0].expect("cur_comp_info[0] is NULL")];
            (comp.v_samp_factor as usize, comp.last_row_height as usize)
        };

        let master = cinfo.master().clone();
        let cropped_mcu_cols = if comps_in_scan > 0 {
            (master.pub_.last_iMCU_col - master.pub_.first_iMCU_col + 1) as usize
        } else {
            0
        };

        let mut context_block_row_len = 0usize;
        let mut context_comp_offset = [0usize; MAX_COMPONENTS];
        for sc in &scan_comps[..comps_in_scan] {
            let ci = sc.component_index;
            if needs_v_context[ci] {
                let blocks = cropped_mcu_cols * sc.mcu_width;
                context_comp_offset[ci] = context_block_row_len;
                context_block_row_len += blocks;
            }
        }

        Self {
            output_width: cinfo.output_width,
            output_height: cinfo.output_height,
            num_components,
            out_color_components: cinfo.out_color_components,
            output_components,
            out_color_space: cinfo.out_color_space,
            max_h_samp_factor: cinfo.max_h_samp_factor,
            max_v_samp_factor: cinfo.max_v_samp_factor,
            min_dct_scaled_size: cinfo.min_DCT_scaled_size,
            total_imcu_rows: cinfo.total_iMCU_rows,
            mcus_per_row: cinfo.MCUs_per_row,
            mcu_rows_in_scan: cinfo.MCU_rows_in_scan,
            blocks_in_mcu: cinfo.blocks_in_MCU as usize,
            comps_in_scan,
            cur_comp_info: cinfo.cur_comp_info,
            mcu_membership: cinfo.MCU_membership,
            data_precision: cinfo.data_precision,
            dct_method: cinfo.dct_method,
            do_fancy_upsampling: cinfo.do_fancy_upsampling,
            ccir601_sampling: cinfo.CCIR601_sampling,
            progressive_mode: cinfo.progressive_mode,
            comp_info,
            sample_range_limit: cinfo
                .sample_range_limit
                .as_ref()
                .expect("sample_range_limit is NULL")
                .clone(),
            master,
            idct: *cinfo.idct.as_deref().expect("cinfo->idct is NULL"),
            cconvert: cinfo.cconvert.as_deref().cloned(),
            upsample,
            need_context_rows,
            rgroup,
            imcu_height,
            plane_samples_per_row,
            needs_v_context,
            lines_per_imcu,
            row_bytes,
            scan_comps,
            mcu_rows_per_full_imcu,
            mcu_rows_last_imcu,
            cropped_mcu_cols,
            context_block_row_len,
            context_comp_offset,
        }
    }

    fn mcu_rows_in_imcu(&self, imcu_row: JDIMENSION) -> usize {
        if imcu_row + 1 < self.total_imcu_rows {
            self.mcu_rows_per_full_imcu
        } else {
            self.mcu_rows_last_imcu
        }
    }

    /// Number of valid downsampled sample rows in the last iMCU row for `ci`.
    fn last_imcu_valid_rows(&self, ci: usize) -> usize {
        let ih = self.imcu_height[ci];
        let rem = (self.comp_info[ci].downsampled_height as usize) % ih;
        if rem == 0 { ih } else { rem }
    }

    /// Number of valid row groups in the last iMCU row (matches `set_bottom_pointers`).
    fn last_imcu_rowgroups(&self) -> usize {
        let rows_left = self.last_imcu_valid_rows(0);
        let rg = self.rgroup[0];
        (rows_left - 1) / rg + 1
    }

    /// Extracts the last `rgroup[ci]` rows (for `above`) or first `rgroup[ci]`
    /// rows (for `below`) of context-needing components from a single-pass iMCU
    /// row's cropped DCT blocks.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "libjpeg MCU indices and small sampling factors"
    )]
    fn extract_context_blocks(
        &self,
        imcu_blocks: &[JBLOCK],
        imcu_row: JDIMENSION,
        take_bottom: bool,
        dst: &mut Vec<JBLOCK>,
    ) {
        dst.clear();
        if self.context_block_row_len == 0 {
            return;
        }
        dst.resize(self.context_block_row_len, [0; DCTSIZE2]);
        let mcu_rows = self.mcu_rows_in_imcu(imcu_row);
        let target_yoffset = if take_bottom { mcu_rows - 1 } else { 0 };
        let row_base = target_yoffset * self.cropped_mcu_cols * self.blocks_in_mcu;
        let last_mcu_col = self.mcus_per_row - 1;
        let first_col = self.master.pub_.first_iMCU_col;

        for col_idx in 0..self.cropped_mcu_cols {
            let mcu_col = first_col + col_idx as JDIMENSION;
            let not_last_col = mcu_col < last_mcu_col;
            let mcu_base = row_base + col_idx * self.blocks_in_mcu;
            let mut blkn = 0usize;
            for sc in &self.scan_comps[..self.comps_in_scan] {
                let ci = sc.component_index;
                if self.needs_v_context[ci] {
                    let useful_w = if not_last_col {
                        sc.mcu_width
                    } else {
                        sc.last_col_width
                    };
                    let yindex = if take_bottom {
                        (sc.mcu_height - 1) as usize
                    } else {
                        0
                    };
                    let src_start = mcu_base + blkn + yindex * sc.mcu_width;
                    let dst_start = self.context_comp_offset[ci] + col_idx * sc.mcu_width;
                    dst[dst_start..dst_start + useful_w]
                        .copy_from_slice(&imcu_blocks[src_start..src_start + useful_w]);
                }
                blkn += sc.mcu_blocks;
            }
        }
    }
}

/// Top boundary context for rendering a strip of iMCU rows when
/// `need_context_rows` is true.
#[derive(Clone)]
enum AboveContext {
    /// Strip starts at iMCU row 0: duplicate row 0 into `-rgroup..0`.
    TopOfImage,
    /// Pre-decoded downsampled rows (`rgroup[ci]` rows per component) from the
    /// previous iMCU row (used when resuming from `main_ptr` after `skip_rows`).
    Samples(Vec<SampleArray>),
    /// Last block-row of DCT blocks for context-needing components from
    /// `strip_start - 1`.
    Blocks(Vec<JBLOCK>),
}

/// Bottom boundary context for rendering a strip of iMCU rows when
/// `need_context_rows` is true.
#[derive(Clone)]
enum BelowContext {
    /// Strip ends at `total_iMCU_rows`: duplicate the last real row `2 * rgroup`
    /// times (exact `set_bottom_pointers` rule).
    BottomOfImage,
    /// First block-row of DCT blocks for context-needing components from
    /// `strip_end`.
    Blocks(Vec<JBLOCK>),
    /// Stopping before `total_iMCU_rows` without decoding `strip_end`: omit
    /// the last row group of `strip_end - 1` and return its last 2 row groups
    /// so `main_ptr` can resume cleanly at `CTX_POSTPONED_ROW`.
    PostponeLastRowGroup,
}

/// Per-worker reusable state for IDCT, upsampling and color conversion.
struct WorkerRenderState {
    cinfo: jpeg_decompress_struct<'static>,
    planes_cur: Vec<SampleArray>,
    planes_next: Vec<SampleArray>,
    context_scratch: Vec<SampleArray>,
    spare_row: Vec<JSAMPLE>,
}

impl WorkerRenderState {
    /// Builds only the minimal `cinfo` needed for IDCT (no upsample or plane
    /// allocations). Used by Phase 1 of row-aligned DRI.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "libjpeg nonnegative counts"
    )]
    fn new_idct_cinfo(ctx: &RenderContext) -> jpeg_decompress_struct<'static> {
        let mut cinfo = jpeg_decompress_struct::new(Box::new(jpeg_error_mgr::default()));
        cinfo.output_width = ctx.output_width;
        cinfo.output_height = ctx.output_height;
        cinfo.num_components = ctx.num_components as i32;
        cinfo.out_color_components = ctx.out_color_components;
        cinfo.output_components = ctx.output_components as i32;
        cinfo.out_color_space = ctx.out_color_space;
        cinfo.max_h_samp_factor = ctx.max_h_samp_factor;
        cinfo.max_v_samp_factor = ctx.max_v_samp_factor;
        cinfo.min_DCT_scaled_size = ctx.min_dct_scaled_size;
        cinfo.total_iMCU_rows = ctx.total_imcu_rows;
        cinfo.MCUs_per_row = ctx.mcus_per_row;
        cinfo.MCU_rows_in_scan = ctx.mcu_rows_in_scan;
        cinfo.blocks_in_MCU = ctx.blocks_in_mcu as i32;
        cinfo.comps_in_scan = ctx.comps_in_scan as i32;
        cinfo.cur_comp_info = ctx.cur_comp_info;
        cinfo.MCU_membership = ctx.mcu_membership;
        cinfo.data_precision = ctx.data_precision;
        cinfo.dct_method = ctx.dct_method;
        cinfo.do_fancy_upsampling = ctx.do_fancy_upsampling;
        cinfo.CCIR601_sampling = ctx.ccir601_sampling;
        cinfo.progressive_mode = ctx.progressive_mode;
        cinfo.comp_info = Some(ctx.comp_info.clone());
        cinfo.sample_range_limit = Some(ctx.sample_range_limit.clone());
        cinfo.master = Some(Box::new(ctx.master.clone()));
        cinfo.idct = Some(Box::new(ctx.idct));
        cinfo
    }

    /// Builds `cinfo` + upsampler + color converter without downsampled plane
    /// storage. Used by Phase 2 of row-aligned DRI.
    #[expect(clippy::cast_sign_loss, reason = "libjpeg nonnegative counts")]
    fn new_upsample_only(ctx: &RenderContext) -> (jpeg_decompress_struct<'static>, Vec<JSAMPLE>) {
        let mut cinfo = Self::new_idct_cinfo(ctx);
        cinfo.cconvert = ctx.cconvert.clone().map(Box::new);
        let mut spare_row = Vec::new();
        let upsample_impl = match &ctx.upsample {
            UpsampleTemplate::Separate {
                upsample,
                color_buf_widths,
            } => {
                let mut up = (**upsample).clone();
                let num_rows = ctx.max_v_samp_factor as usize;
                for ci in 0..ctx.num_components {
                    if let Some(w) = color_buf_widths[ci] {
                        up.color_buf[ci] = ColorBuf::Own(alloc_aligned_sarray(w, num_rows));
                    }
                }
                jpeg_upsampler_impl::my_upsampler(up)
            }
            UpsampleTemplate::Merged {
                upsample,
                spare_len,
            } => {
                if let Some(len) = spare_len {
                    spare_row.resize(*len, 0);
                }
                jpeg_upsampler_impl::my_merged_upsampler(upsample.clone())
            }
        };
        cinfo.upsample = Some(Box::new(upsample_impl));
        (cinfo, spare_row)
    }

    #[expect(clippy::cast_sign_loss, reason = "libjpeg nonnegative counts")]
    fn new(ctx: &RenderContext) -> Self {
        let (cinfo, spare_row) = Self::new_upsample_only(ctx);

        let mut planes_cur = Vec::with_capacity(ctx.num_components);
        let mut planes_next = Vec::with_capacity(ctx.num_components);
        let mut context_scratch = Vec::with_capacity(ctx.num_components);
        for ci in 0..ctx.num_components {
            let rows = if ctx.need_context_rows {
                ctx.rgroup[ci] + ctx.imcu_height[ci] + 2 * ctx.rgroup[ci]
            } else {
                ctx.imcu_height[ci]
            };
            planes_cur.push(alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rows));
            if ctx.need_context_rows {
                planes_next.push(alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rows));
                let scratch_rows = if ctx.needs_v_context[ci] {
                    ctx.comp_info[ci].DCT_scaled_size as usize
                } else {
                    0
                };
                context_scratch.push(alloc_aligned_sarray(
                    ctx.plane_samples_per_row[ci],
                    scratch_rows,
                ));
            }
        }

        Self {
            cinfo,
            planes_cur,
            planes_next,
            context_scratch,
            spare_row,
        }
    }

    /// Runs single-pass IDCT on one iMCU row's cropped DCT blocks into `planes`
    /// starting at row offset `plane_origin[ci]`.
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "libjpeg nonnegative counts"
    )]
    fn idct_onepass_imcu_row(
        cinfo: &jpeg_decompress_struct<'static>,
        ctx: &RenderContext,
        imcu_blocks: &[JBLOCK],
        imcu_row: JDIMENSION,
        planes: &mut [SampleArray],
        plane_origin: &[usize; MAX_COMPONENTS],
    ) {
        let last_mcu_col = ctx.mcus_per_row - 1;
        let not_last_imcu_row = imcu_row + 1 < ctx.total_imcu_rows;
        let first_col = ctx.master.pub_.first_iMCU_col;
        let mcu_rows = ctx.mcu_rows_in_imcu(imcu_row);
        let comp_info = cinfo.comp_info();
        let scan_comps = &ctx.scan_comps[..ctx.comps_in_scan];

        for yoffset in 0..mcu_rows {
            let row_base = yoffset * ctx.cropped_mcu_cols * ctx.blocks_in_mcu;
            for col_idx in 0..ctx.cropped_mcu_cols {
                let mcu_col = first_col + col_idx as JDIMENSION;
                let not_last_col = mcu_col < last_mcu_col;
                let mcu_base = row_base + col_idx * ctx.blocks_in_mcu;
                let mut blkn = 0usize;

                for sc in scan_comps {
                    if !sc.component_needed {
                        blkn += sc.mcu_blocks;
                        continue;
                    }
                    let compptr = &comp_info[sc.comp_idx];
                    let inverse_dct = sc.inverse_dct.expect("inverse_DCT is NULL");
                    let useful_width = if not_last_col {
                        sc.mcu_width
                    } else {
                        sc.last_col_width
                    };
                    let dct_scaled_col = sc.dct_scaled_size as JDIMENSION;
                    let dct_scaled_size = sc.dct_scaled_size as usize;
                    let mut output_row =
                        plane_origin[sc.component_index] + yoffset * dct_scaled_size;
                    let start_col = (col_idx as JDIMENSION) * sc.mcu_sample_width;
                    let mut output_ptr = planes[sc.component_index].as_rows_mut();

                    for yindex in 0..sc.mcu_height {
                        if not_last_imcu_row || (yoffset as i32) + yindex < sc.last_row_height {
                            let mut row_out = output_ptr.offset(output_row);
                            let mut output_col = start_col;
                            for block in
                                &imcu_blocks[mcu_base + blkn..mcu_base + blkn + useful_width]
                            {
                                inverse_dct(cinfo, compptr, block, row_out.reborrow(), output_col);
                                output_col += dct_scaled_col;
                            }
                        }
                        blkn += sc.mcu_width;
                        output_row += dct_scaled_size;
                    }
                }
            }
        }
    }

    /// Runs IDCT on a single block-row of context-needing components and copies
    /// the needed `rgroup[ci]` boundary rows into `dst_planes`.
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::too_many_arguments,
        reason = "libjpeg nonnegative counts"
    )]
    fn idct_context_blocks(
        cinfo: &jpeg_decompress_struct<'static>,
        ctx: &RenderContext,
        context_blocks: &[JBLOCK],
        scratch: &mut [SampleArray],
        dst_planes: &mut [SampleArray],
        take_bottom: bool,
        target_imcu_row: JDIMENSION,
        dst_row_starts: &[usize; MAX_COMPONENTS],
    ) {
        let last_mcu_col = ctx.mcus_per_row - 1;
        let first_col = ctx.master.pub_.first_iMCU_col;
        let comp_info = cinfo.comp_info();
        let scan_comps = &ctx.scan_comps[..ctx.comps_in_scan];

        for sc in scan_comps {
            let ci = sc.component_index;
            if !ctx.needs_v_context[ci] {
                continue;
            }
            let compptr = &comp_info[sc.comp_idx];
            let inverse_dct = sc.inverse_dct.expect("inverse_DCT is NULL");
            let dct_scaled_col = sc.dct_scaled_size as JDIMENSION;
            let dct_scaled_size = sc.dct_scaled_size as usize;
            let base = ctx.context_comp_offset[ci];
            let mut scratch_rows = scratch[ci].as_rows_mut();

            for col_idx in 0..ctx.cropped_mcu_cols {
                let mcu_col = first_col + col_idx as JDIMENSION;
                let useful_w = if mcu_col < last_mcu_col {
                    sc.mcu_width
                } else {
                    sc.last_col_width
                };
                let mut output_col = (col_idx as JDIMENSION) * sc.mcu_sample_width;
                let block_start = base + col_idx * sc.mcu_width;
                for block in &context_blocks[block_start..block_start + useful_w] {
                    inverse_dct(cinfo, compptr, block, scratch_rows.reborrow(), output_col);
                    output_col += dct_scaled_col;
                }
            }

            let rg = ctx.rgroup[ci];
            let stride = dst_planes[ci]
                .rows
                .get(1)
                .copied()
                .unwrap_or(dst_planes[ci].buffer.len());
            let copy_len = stride.min(
                scratch[ci]
                    .rows
                    .get(1)
                    .copied()
                    .unwrap_or(scratch[ci].buffer.len()),
            );
            let valid_in_block = if target_imcu_row + 1 == ctx.total_imcu_rows {
                let rem = ctx.last_imcu_valid_rows(ci) % dct_scaled_size;
                if rem == 0 { dct_scaled_size } else { rem }
            } else {
                dct_scaled_size
            };
            for r in 0..rg {
                let src_r = if take_bottom {
                    dct_scaled_size - rg + r
                } else {
                    r.min(valid_in_block - 1)
                };
                let dst_r = dst_row_starts[ci] + r;
                let src_off = scratch[ci].rows[src_r];
                let dst_off = dst_planes[ci].rows[dst_r];
                dst_planes[ci].buffer[dst_off..dst_off + copy_len]
                    .copy_from_slice(&scratch[ci].buffer[src_off..src_off + copy_len]);
            }
        }
    }

    /// Runs multi-pass / progressive IDCT (with optional block smoothing) for
    /// one iMCU row directly from the shared virtual block arrays.
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "mirrors jdcoefct.rs decompress_data and decompress_smooth_data exactly"
    )]
    fn idct_multipass_imcu_row(
        cinfo: &jpeg_decompress_struct<'static>,
        ctx: &RenderContext,
        arrays: &[jvirt_barray_control],
        whole_image: &[Option<jvirt_barray_ptr>; MAX_COMPONENTS],
        coef_bits_latch: Option<&[i32]>,
        imcu_row: JDIMENSION,
        planes: &mut [SampleArray],
        plane_origin: &[usize; MAX_COMPONENTS],
    ) {
        let last_imcu_row = ctx.total_imcu_rows.wrapping_sub(1);
        let comp_info = cinfo.comp_info();
        let master = &ctx.master.pub_;
        let idct_methods = &ctx.idct.pub_.inverse_DCT;

        for ci in 0..ctx.num_components {
            let compptr = &comp_info[ci];
            if !compptr.component_needed {
                continue;
            }
            let v_samp_factor = compptr.v_samp_factor;
            let height_in_blocks = compptr.height_in_blocks;
            let array_ptr = whole_image[ci].expect("whole_image[ci] is NULL");
            let mem_buffer = arrays[array_ptr.0]
                .mem_buffer
                .as_ref()
                .expect("virtual array not realized");
            let block_rows = if imcu_row < last_imcu_row {
                v_samp_factor
            } else {
                let r = (height_in_blocks % v_samp_factor as JDIMENSION) as i32;
                if r == 0 { v_samp_factor } else { r }
            };
            let inverse_dct = idct_methods[ci].expect("inverse_DCT is NULL");
            let dct_scaled_col = compptr.DCT_scaled_size as JDIMENSION;
            let dct_scaled_size = compptr.DCT_scaled_size as usize;
            let first_col = master.first_MCU_col[ci] as usize;
            let last_col = master.last_MCU_col[ci] as usize;
            let base_row = (imcu_row * v_samp_factor as JDIMENSION) as usize;
            let mut output_ptr = planes[ci].as_rows_mut();
            let origin = plane_origin[ci];

            if let Some(latch) = coef_bits_latch {
                let coef_bits = if imcu_row > master.last_good_iMCU_row {
                    &latch[(ci + ctx.num_components) * SAVED_COEFS..]
                } else {
                    &latch[ci * SAVED_COEFS..]
                };
                let change_dc = coef_bits[1..10].iter().all(|&v| v == -1);
                let quanttbl = compptr
                    .quant_table
                    .as_deref()
                    .expect("compptr->quant_table is NULL");
                let q00 = JLONG::from(quanttbl.quantval[0]);
                let q01 = JLONG::from(quanttbl.quantval[Q01_POS]);
                let q10 = JLONG::from(quanttbl.quantval[Q10_POS]);
                let q20 = JLONG::from(quanttbl.quantval[Q20_POS]);
                let q11 = JLONG::from(quanttbl.quantval[Q11_POS]);
                let q02 = JLONG::from(quanttbl.quantval[Q02_POS]);
                let (q03, q12, q21, q30) = if change_dc {
                    (
                        JLONG::from(quanttbl.quantval[Q03_POS]),
                        JLONG::from(quanttbl.quantval[Q12_POS]),
                        JLONG::from(quanttbl.quantval[Q21_POS]),
                        JLONG::from(quanttbl.quantval[Q30_POS]),
                    )
                } else {
                    (0, 0, 0, 0)
                };
                let mut workspace: JBLOCK = [0; DCTSIZE2];
                let image_block_rows =
                    (block_rows as JDIMENSION).wrapping_mul(ctx.total_imcu_rows) as i32;
                let last_block_column = compptr.width_in_blocks.wrapping_sub(1);

                for block_row in 0..block_rows {
                    let image_block_row = imcu_row
                        .wrapping_mul(block_rows as JDIMENSION)
                        .wrapping_add(block_row as JDIMENSION)
                        as i32;
                    let row = base_row + block_row as usize;
                    let buffer_ptr = mem_buffer.row(row);
                    let prev_block_row = if image_block_row > 0 {
                        mem_buffer.row(row - 1)
                    } else {
                        buffer_ptr
                    };
                    let prev_prev_block_row = if image_block_row > 1 {
                        mem_buffer.row(row - 2)
                    } else {
                        prev_block_row
                    };
                    let next_block_row = if image_block_row < image_block_rows - 1 {
                        mem_buffer.row(row + 1)
                    } else {
                        buffer_ptr
                    };
                    let next_next_block_row = if image_block_row < image_block_rows - 2 {
                        mem_buffer.row(row + 2)
                    } else {
                        next_block_row
                    };

                    let buffer_ptr = &buffer_ptr[first_col..];
                    let prev_block_row = &prev_block_row[first_col..];
                    let prev_prev_block_row = &prev_prev_block_row[first_col..];
                    let next_block_row = &next_block_row[first_col..];
                    let next_next_block_row = &next_next_block_row[first_col..];

                    let mut dc01 = i32::from(prev_prev_block_row[0][0]);
                    let (mut dc02, mut dc03, mut dc04, mut dc05) = (dc01, dc01, dc01, dc01);
                    let mut dc06 = i32::from(prev_block_row[0][0]);
                    let (mut dc07, mut dc08, mut dc09, mut dc10) = (dc06, dc06, dc06, dc06);
                    let mut dc11 = i32::from(buffer_ptr[0][0]);
                    let (mut dc12, mut dc13, mut dc14, mut dc15) = (dc11, dc11, dc11, dc11);
                    let mut dc16 = i32::from(next_block_row[0][0]);
                    let (mut dc17, mut dc18, mut dc19, mut dc20) = (dc16, dc16, dc16, dc16);
                    let mut dc21 = i32::from(next_next_block_row[0][0]);
                    let (mut dc22, mut dc23, mut dc24, mut dc25) = (dc21, dc21, dc21, dc21);

                    let mut output_col: JDIMENSION = 0;
                    for block_num in master.first_MCU_col[ci]..=master.last_MCU_col[ci] {
                        let x = (block_num - master.first_MCU_col[ci]) as usize;
                        jcopy_block_row(&buffer_ptr[x..], core::slice::from_mut(&mut workspace), 1);
                        if block_num == master.first_MCU_col[ci] && block_num < last_block_column {
                            dc04 = i32::from(prev_prev_block_row[x + 1][0]);
                            dc05 = dc04;
                            dc09 = i32::from(prev_block_row[x + 1][0]);
                            dc10 = dc09;
                            dc14 = i32::from(buffer_ptr[x + 1][0]);
                            dc15 = dc14;
                            dc19 = i32::from(next_block_row[x + 1][0]);
                            dc20 = dc19;
                            dc24 = i32::from(next_next_block_row[x + 1][0]);
                            dc25 = dc24;
                        }
                        if block_num + 1 < last_block_column {
                            dc05 = i32::from(prev_prev_block_row[x + 2][0]);
                            dc10 = i32::from(prev_block_row[x + 2][0]);
                            dc15 = i32::from(buffer_ptr[x + 2][0]);
                            dc20 = i32::from(next_block_row[x + 2][0]);
                            dc25 = i32::from(next_next_block_row[x + 2][0]);
                        }

                        let apply_ac = |al: i32, q: JLONG, num: JLONG, slot: &mut JCOEF| {
                            if al != 0 && *slot == 0 {
                                let mut pred;
                                if num >= 0 {
                                    pred = (((q << 7) + num) / (q << 8)) as i32;
                                    if al > 0 && pred >= (1 << al) {
                                        pred = (1 << al) - 1;
                                    }
                                } else {
                                    pred = (((q << 7) - num) / (q << 8)) as i32;
                                    if al > 0 && pred >= (1 << al) {
                                        pred = (1 << al) - 1;
                                    }
                                    pred = -pred;
                                }
                                *slot = pred as JCOEF;
                            }
                        };

                        if coef_bits[1] != 0 && workspace[1] == 0 {
                            let num = q00
                                * JLONG::from(if change_dc {
                                    -dc01 - dc02 + dc04 + dc05 - 3 * dc06 + 13 * dc07 - 13 * dc09
                                        + 3 * dc10
                                        - 3 * dc11
                                        + 38 * dc12
                                        - 38 * dc14
                                        + 3 * dc15
                                        - 3 * dc16
                                        + 13 * dc17
                                        - 13 * dc19
                                        + 3 * dc20
                                        - dc21
                                        - dc22
                                        + dc24
                                        + dc25
                                } else {
                                    -7 * dc11 + 50 * dc12 - 50 * dc14 + 7 * dc15
                                });
                            apply_ac(coef_bits[1], q01, num, &mut workspace[1]);
                        }
                        if coef_bits[2] != 0 && workspace[8] == 0 {
                            let num = q00
                                * JLONG::from(if change_dc {
                                    -dc01 - 3 * dc02 - 3 * dc03 - 3 * dc04 - dc05 - dc06
                                        + 13 * dc07
                                        + 38 * dc08
                                        + 13 * dc09
                                        - dc10
                                        + dc16
                                        - 13 * dc17
                                        - 38 * dc18
                                        - 13 * dc19
                                        + dc20
                                        + dc21
                                        + 3 * dc22
                                        + 3 * dc23
                                        + 3 * dc24
                                        + dc25
                                } else {
                                    -7 * dc03 + 50 * dc08 - 50 * dc18 + 7 * dc23
                                });
                            apply_ac(coef_bits[2], q10, num, &mut workspace[8]);
                        }
                        if coef_bits[3] != 0 && workspace[16] == 0 {
                            let num = q00
                                * JLONG::from(if change_dc {
                                    dc03 + 2 * dc07 + 7 * dc08 + 2 * dc09
                                        - 5 * dc12
                                        - 14 * dc13
                                        - 5 * dc14
                                        + 2 * dc17
                                        + 7 * dc18
                                        + 2 * dc19
                                        + dc23
                                } else {
                                    -dc03 + 13 * dc08 - 24 * dc13 + 13 * dc18 - dc23
                                });
                            apply_ac(coef_bits[3], q20, num, &mut workspace[16]);
                        }
                        if coef_bits[4] != 0 && workspace[9] == 0 {
                            let num = q00
                                * JLONG::from(if change_dc {
                                    -dc01 + dc05 + 9 * dc07 - 9 * dc09 - 9 * dc17 + 9 * dc19 + dc21
                                        - dc25
                                } else {
                                    dc10 + dc16 - 10 * dc17 + 10 * dc19 - dc02 - dc20 + dc22 - dc24
                                        + dc04
                                        - dc06
                                        + 10 * dc07
                                        - 10 * dc09
                                });
                            apply_ac(coef_bits[4], q11, num, &mut workspace[9]);
                        }
                        if coef_bits[5] != 0 && workspace[2] == 0 {
                            let num = q00
                                * JLONG::from(if change_dc {
                                    2 * dc07 - 5 * dc08 + 2 * dc09 + dc11 + 7 * dc12 - 14 * dc13
                                        + 7 * dc14
                                        + dc15
                                        + 2 * dc17
                                        - 5 * dc18
                                        + 2 * dc19
                                } else {
                                    -dc11 + 13 * dc12 - 24 * dc13 + 13 * dc14 - dc15
                                });
                            apply_ac(coef_bits[5], q02, num, &mut workspace[2]);
                        }
                        if change_dc {
                            if coef_bits[6] != 0 && workspace[3] == 0 {
                                let num = q00
                                    * JLONG::from(dc07 - dc09 + 2 * dc12 - 2 * dc14 + dc17 - dc19);
                                apply_ac(coef_bits[6], q03, num, &mut workspace[3]);
                            }
                            if coef_bits[7] != 0 && workspace[10] == 0 {
                                let num = q00
                                    * JLONG::from(dc07 - 3 * dc08 + dc09 - dc17 + 3 * dc18 - dc19);
                                apply_ac(coef_bits[7], q12, num, &mut workspace[10]);
                            }
                            if coef_bits[8] != 0 && workspace[17] == 0 {
                                let num = q00
                                    * JLONG::from(dc07 - dc09 - 3 * dc12 + 3 * dc14 + dc17 - dc19);
                                apply_ac(coef_bits[8], q21, num, &mut workspace[17]);
                            }
                            if coef_bits[9] != 0 && workspace[24] == 0 {
                                let num = q00
                                    * JLONG::from(dc07 + 2 * dc08 + dc09 - dc17 - 2 * dc18 - dc19);
                                apply_ac(coef_bits[9], q30, num, &mut workspace[24]);
                            }
                            let num = q00
                                * JLONG::from(
                                    -2 * dc01
                                        - 6 * dc02
                                        - 8 * dc03
                                        - 6 * dc04
                                        - 2 * dc05
                                        - 6 * dc06
                                        + 6 * dc07
                                        + 42 * dc08
                                        + 6 * dc09
                                        - 6 * dc10
                                        - 8 * dc11
                                        + 42 * dc12
                                        + 152 * dc13
                                        + 42 * dc14
                                        - 8 * dc15
                                        - 6 * dc16
                                        + 6 * dc17
                                        + 42 * dc18
                                        + 6 * dc19
                                        - 6 * dc20
                                        - 2 * dc21
                                        - 6 * dc22
                                        - 8 * dc23
                                        - 6 * dc24
                                        - 2 * dc25,
                                );
                            let pred = if num >= 0 {
                                (((q00 << 7) + num) / (q00 << 8)) as i32
                            } else {
                                -((((q00 << 7) - num) / (q00 << 8)) as i32)
                            };
                            workspace[0] = pred as JCOEF;
                        }

                        inverse_dct(
                            cinfo,
                            compptr,
                            &workspace,
                            output_ptr.offset(origin + block_row as usize * dct_scaled_size),
                            output_col,
                        );
                        dc01 = dc02;
                        dc02 = dc03;
                        dc03 = dc04;
                        dc04 = dc05;
                        dc06 = dc07;
                        dc07 = dc08;
                        dc08 = dc09;
                        dc09 = dc10;
                        dc11 = dc12;
                        dc12 = dc13;
                        dc13 = dc14;
                        dc14 = dc15;
                        dc16 = dc17;
                        dc17 = dc18;
                        dc18 = dc19;
                        dc19 = dc20;
                        dc21 = dc22;
                        dc22 = dc23;
                        dc23 = dc24;
                        dc24 = dc25;
                        output_col += dct_scaled_col;
                    }
                }
            } else {
                for block_row in 0..block_rows as usize {
                    let buffer_ptr = &mem_buffer.row(base_row + block_row)[first_col..=last_col];
                    let mut row_out = output_ptr.offset(origin + block_row * dct_scaled_size);
                    let mut output_col: JDIMENSION = 0;
                    for block in buffer_ptr {
                        inverse_dct(cinfo, compptr, block, row_out.reborrow(), output_col);
                        output_col += dct_scaled_col;
                    }
                }
            }
        }
    }

    /// Duplicates top-of-image row 0 into `-rgroup..0` for every component.
    fn fill_top_context(ctx: &RenderContext, planes: &mut [SampleArray]) {
        for ci in 0..ctx.num_components {
            let rg = ctx.rgroup[ci];
            let row0_off = planes[ci].rows[rg];
            let stride = planes[ci]
                .rows
                .get(1)
                .copied()
                .unwrap_or(planes[ci].buffer.len());
            for r in 0..rg {
                let dst_off = planes[ci].rows[r];
                planes[ci]
                    .buffer
                    .copy_within(row0_off..row0_off + stride, dst_off);
            }
        }
    }

    /// Duplicates the last real sample row `2 * rgroup` times at the bottom of
    /// the image (exact `jdmainct::set_bottom_pointers` rule).
    fn fill_bottom_context(ctx: &RenderContext, planes: &mut [SampleArray]) {
        for ci in 0..ctx.num_components {
            let rg = ctx.rgroup[ci];
            let rows_left = ctx.last_imcu_valid_rows(ci);
            let src_row = rg + rows_left - 1;
            let src_off = planes[ci].rows[src_row];
            let stride = planes[ci]
                .rows
                .get(1)
                .copied()
                .unwrap_or(planes[ci].buffer.len());
            for i in 0..rg * 2 {
                let dst_off = planes[ci].rows[rg + rows_left + i];
                planes[ci]
                    .buffer
                    .copy_within(src_off..src_off + stride, dst_off);
            }
        }
    }

    /// Copies the first `rgroup[ci]` rows of `src` (starting at `rgroup[ci]`)
    /// into the below-context slot of `dst` (at `rgroup[ci] + imcu_height[ci]`),
    /// clamping at the last real row if `src` is the final iMCU row.
    fn copy_below_from_next(
        ctx: &RenderContext,
        src_next: &[SampleArray],
        src_imcu_row: JDIMENSION,
        dst_cur: &mut [SampleArray],
    ) {
        let is_last = src_imcu_row + 1 == ctx.total_imcu_rows;
        for ci in 0..ctx.num_components {
            let rg = ctx.rgroup[ci];
            let ih = ctx.imcu_height[ci];
            let valid = if is_last {
                ctx.last_imcu_valid_rows(ci)
            } else {
                ih
            };
            let stride = dst_cur[ci]
                .rows
                .get(1)
                .copied()
                .unwrap_or(dst_cur[ci].buffer.len());
            for r in 0..rg {
                let src_off = src_next[ci].rows[rg + r.min(valid - 1)];
                let dst_off = dst_cur[ci].rows[rg + ih + r];
                dst_cur[ci].buffer[dst_off..dst_off + stride]
                    .copy_from_slice(&src_next[ci].buffer[src_off..src_off + stride]);
            }
        }
    }

    /// Copies the last `rgroup[ci]` rows of `src_cur` into the above-context
    /// slot (`0..rgroup[ci]`) of `dst_next`.
    fn copy_above_from_cur(
        ctx: &RenderContext,
        src_cur: &[SampleArray],
        dst_next: &mut [SampleArray],
    ) {
        for ci in 0..ctx.num_components {
            let rg = ctx.rgroup[ci];
            let ih = ctx.imcu_height[ci];
            let stride = dst_next[ci]
                .rows
                .get(1)
                .copied()
                .unwrap_or(dst_next[ci].buffer.len());
            for r in 0..rg {
                let src_off = src_cur[ci].rows[rg + ih - rg + r];
                let dst_off = dst_next[ci].rows[r];
                dst_next[ci].buffer[dst_off..dst_off + stride]
                    .copy_from_slice(&src_cur[ci].buffer[src_off..src_off + stride]);
            }
        }
    }

    /// Saves the last 2 row groups (`M-2` and `M-1`) of `planes` so `main_ptr`
    /// can resume at `CTX_POSTPONED_ROW` when stopping before `total_iMCU_rows`.
    fn save_last_two_rowgroups(ctx: &RenderContext, planes: &[SampleArray]) -> Vec<SampleArray> {
        let mut out = Vec::with_capacity(ctx.num_components);
        for ci in 0..ctx.num_components {
            let rg = ctx.rgroup[ci];
            let ih = ctx.imcu_height[ci];
            let mut arr = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg * 2);
            let stride = arr.rows.get(1).copied().unwrap_or(arr.buffer.len());
            for r in 0..rg * 2 {
                let src_off = planes[ci].rows[rg + ih - rg * 2 + r];
                let dst_off = arr.rows[r];
                arr.buffer[dst_off..dst_off + stride]
                    .copy_from_slice(&planes[ci].buffer[src_off..src_off + stride]);
            }
            out.push(arr);
        }
        out
    }

    /// Upsamples and color-converts `rowgroups_to_emit` row groups from `planes`
    /// into `out_buf`, returning the number of scanlines written.
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "libjpeg nonnegative counts"
    )]
    fn upsample_and_convert(
        cinfo: &mut jpeg_decompress_struct<'static>,
        spare_row: &mut [JSAMPLE],
        ctx: &RenderContext,
        planes: &[SampleArray],
        plane_origin: &[usize; MAX_COMPONENTS],
        start_rg: usize,
        rowgroups_to_emit: usize,
        start_scanline: usize,
        out_buf: &mut [u8],
    ) -> usize {
        let mut input_buf = [RowListAt {
            storage: &[],
            rows: &[],
            origin: 0,
        }; MAX_COMPONENTS];
        for ci in 0..ctx.num_components {
            input_buf[ci] = RowListAt {
                storage: &planes[ci].buffer,
                rows: &planes[ci].rows,
                origin: plane_origin[ci],
            };
        }

        let output_height = ctx.output_height as usize;
        let max_v = ctx.max_v_samp_factor as usize;
        let row_bytes = ctx.row_bytes;
        let mut written = 0usize;

        let mut upsample_slot = cinfo.upsample.take().expect("cinfo->upsample is NULL");
        match &mut *upsample_slot {
            jpeg_upsampler_impl::my_upsampler(upsample) => {
                let color_convert = cinfo
                    .cconvert()
                    .color_convert
                    .expect("color_convert is NULL");
                let mut offsets = [0usize; 4];
                for (i, slot) in offsets.iter_mut().enumerate().take(max_v) {
                    *slot = i * row_bytes;
                }
                for rg in start_rg..start_rg + rowgroups_to_emit {
                    let scanline = start_scanline + written;
                    if scanline >= output_height {
                        break;
                    }
                    let num_rows = max_v.min(output_height - scanline);

                    for ci in 0..ctx.num_components {
                        let compptr = &cinfo.comp_info()[ci];
                        let method = upsample.methods[ci].expect("upsample->methods[ci] is NULL");
                        let mut color_buf = core::mem::take(&mut upsample.color_buf[ci]);
                        method(
                            cinfo,
                            upsample,
                            compptr,
                            input_buf[ci].offset(rg * upsample.rowgroup_height[ci] as usize),
                            &mut color_buf,
                        );
                        upsample.color_buf[ci] = color_buf;
                    }
                    let mut color_image: [JSAMPROWS<'_>; MAX_COMPONENTS] = [RowList {
                        storage: &[],
                        rows: &[],
                    };
                        MAX_COMPONENTS];
                    for (ci, entry) in color_image.iter_mut().enumerate().take(ctx.num_components) {
                        *entry = match &upsample.color_buf[ci] {
                            ColorBuf::None => RowList {
                                storage: &[],
                                rows: &[],
                            },
                            ColorBuf::Own(array) => array.as_rows(),
                            ColorBuf::Input(index) => RowList {
                                storage: input_buf[ci].storage,
                                rows: &input_buf[ci].rows[*index..],
                            },
                        };
                    }
                    let out_off = written * row_bytes;
                    let out_list = RowListMut::Shared {
                        storage: &mut out_buf[out_off..out_off + num_rows * row_bytes],
                        rows: &offsets[..num_rows],
                    };
                    color_convert(
                        cinfo,
                        &color_image[..ctx.num_components],
                        0,
                        out_list,
                        num_rows as i32,
                    );
                    written += num_rows;
                }
            }
            jpeg_upsampler_impl::my_merged_upsampler(merged) => {
                let upmethod = merged.upmethod.expect("upmethod is NULL");
                for rg in start_rg..start_rg + rowgroups_to_emit {
                    let scanline = start_scanline + written;
                    if scanline >= output_height {
                        break;
                    }
                    let remaining = output_height - scanline;
                    let out_off = written * row_bytes;
                    if max_v == 1 {
                        let row0 = &mut out_buf[out_off..out_off + row_bytes];
                        upmethod(
                            cinfo,
                            merged,
                            &input_buf[..ctx.num_components],
                            rg as JDIMENSION,
                            &mut [row0],
                        );
                        written += 1;
                    } else if remaining >= 2 {
                        let (row0, row1) =
                            out_buf[out_off..out_off + 2 * row_bytes].split_at_mut(row_bytes);
                        upmethod(
                            cinfo,
                            merged,
                            &input_buf[..ctx.num_components],
                            rg as JDIMENSION,
                            &mut [row0, row1],
                        );
                        written += 2;
                    } else {
                        let row0 = &mut out_buf[out_off..out_off + row_bytes];
                        upmethod(
                            cinfo,
                            merged,
                            &input_buf[..ctx.num_components],
                            rg as JDIMENSION,
                            &mut [row0, spare_row],
                        );
                        written += 1;
                    }
                }
            }
        }
        cinfo.upsample = Some(upsample_slot);
        written
    }

    /// Renders a contiguous strip of single-pass iMCU rows
    /// `strip_start..strip_start + count` from cropped DCT blocks into `out_buf`.
    ///
    /// Returns `(rows_written, optional_saved_tail)` where `optional_saved_tail`
    /// is populated only for `BelowContext::PostponeLastRowGroup`.
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "libjpeg nonnegative counts"
    )]
    fn render_onepass_strip(
        &mut self,
        ctx: &RenderContext,
        blocks: &[JBLOCK],
        imcu_block_offsets: &[usize],
        strip_start: JDIMENSION,
        count: usize,
        above: &AboveContext,
        below: &BelowContext,
        out_buf: &mut [u8],
    ) -> (usize, Option<Vec<SampleArray>>) {
        let origin = if ctx.need_context_rows {
            ctx.rgroup
        } else {
            [0usize; MAX_COMPONENTS]
        };
        let mut total_written = 0usize;
        let mut saved_tail = None;
        let base_scanline = (strip_start as usize) * ctx.lines_per_imcu;

        if !ctx.need_context_rows {
            let m = ctx.min_dct_scaled_size as usize;
            for idx in 0..count {
                let imcu_row = strip_start + idx as JDIMENSION;
                let b_start = imcu_block_offsets[idx];
                let b_end = imcu_block_offsets[idx + 1];
                Self::idct_onepass_imcu_row(
                    &self.cinfo,
                    ctx,
                    &blocks[b_start..b_end],
                    imcu_row,
                    &mut self.planes_cur,
                    &origin,
                );
                let out_off = total_written * ctx.row_bytes;
                let w = Self::upsample_and_convert(
                    &mut self.cinfo,
                    &mut self.spare_row,
                    ctx,
                    &self.planes_cur,
                    &origin,
                    0,
                    m,
                    base_scanline + total_written,
                    &mut out_buf[out_off..],
                );
                total_written += w;
            }
            return (total_written, None);
        }

        // Context-row path: ping-pong between planes_cur and planes_next so
        // every iMCU row is IDCT'd once while staying hot in L2 cache.
        let m = ctx.min_dct_scaled_size as usize;
        Self::idct_onepass_imcu_row(
            &self.cinfo,
            ctx,
            &blocks[imcu_block_offsets[0]..imcu_block_offsets[1]],
            strip_start,
            &mut self.planes_cur,
            &origin,
        );
        match above {
            AboveContext::TopOfImage => Self::fill_top_context(ctx, &mut self.planes_cur),
            AboveContext::Samples(samples) => {
                for ci in 0..ctx.num_components {
                    let rg = ctx.rgroup[ci];
                    let stride = self.planes_cur[ci]
                        .rows
                        .get(1)
                        .copied()
                        .unwrap_or(self.planes_cur[ci].buffer.len());
                    for r in 0..rg {
                        let src_off = samples[ci].rows[r];
                        let dst_off = self.planes_cur[ci].rows[r];
                        self.planes_cur[ci].buffer[dst_off..dst_off + stride]
                            .copy_from_slice(&samples[ci].buffer[src_off..src_off + stride]);
                    }
                }
            }
            AboveContext::Blocks(above_blocks) => {
                let dst_starts = [0usize; MAX_COMPONENTS];
                Self::idct_context_blocks(
                    &self.cinfo,
                    ctx,
                    above_blocks,
                    &mut self.context_scratch,
                    &mut self.planes_cur,
                    true,
                    strip_start - 1,
                    &dst_starts,
                );
            }
        }

        for idx in 0..count {
            let imcu_row = strip_start + idx as JDIMENSION;
            let rowgroups_to_emit = if idx + 1 < count {
                let next_imcu = imcu_row + 1;
                Self::idct_onepass_imcu_row(
                    &self.cinfo,
                    ctx,
                    &blocks[imcu_block_offsets[idx + 1]..imcu_block_offsets[idx + 2]],
                    next_imcu,
                    &mut self.planes_next,
                    &origin,
                );
                Self::copy_below_from_next(ctx, &self.planes_next, next_imcu, &mut self.planes_cur);
                m
            } else {
                match below {
                    BelowContext::BottomOfImage => {
                        Self::fill_bottom_context(ctx, &mut self.planes_cur);
                        ctx.last_imcu_rowgroups()
                    }
                    BelowContext::Blocks(below_blocks) => {
                        let mut dst_starts = [0usize; MAX_COMPONENTS];
                        for ci in 0..ctx.num_components {
                            dst_starts[ci] = ctx.rgroup[ci] + ctx.imcu_height[ci];
                        }
                        Self::idct_context_blocks(
                            &self.cinfo,
                            ctx,
                            below_blocks,
                            &mut self.context_scratch,
                            &mut self.planes_cur,
                            false,
                            imcu_row + 1,
                            &dst_starts,
                        );
                        m
                    }
                    BelowContext::PostponeLastRowGroup => {
                        saved_tail = Some(Self::save_last_two_rowgroups(ctx, &self.planes_cur));
                        m - 1
                    }
                }
            };

            let out_off = total_written * ctx.row_bytes;
            let w = Self::upsample_and_convert(
                &mut self.cinfo,
                &mut self.spare_row,
                ctx,
                &self.planes_cur,
                &origin,
                0,
                rowgroups_to_emit,
                base_scanline + total_written,
                &mut out_buf[out_off..],
            );
            total_written += w;

            if idx + 1 < count {
                Self::copy_above_from_cur(ctx, &self.planes_cur, &mut self.planes_next);
                core::mem::swap(&mut self.planes_cur, &mut self.planes_next);
            }
        }

        (total_written, saved_tail)
    }

    /// Renders a contiguous range of progressive/multi-scan iMCU rows
    /// `strip_start..strip_start + count` directly from `virt_barray_list`.
    #[expect(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "libjpeg nonnegative counts"
    )]
    fn render_multipass_strip(
        &mut self,
        ctx: &RenderContext,
        arrays: &[jvirt_barray_control],
        whole_image: &[Option<jvirt_barray_ptr>; MAX_COMPONENTS],
        coef_bits_latch: Option<&[i32]>,
        strip_start: JDIMENSION,
        count: usize,
        postpone_last: bool,
        out_buf: &mut [u8],
    ) -> (usize, Option<Vec<SampleArray>>) {
        let origin = if ctx.need_context_rows {
            ctx.rgroup
        } else {
            [0usize; MAX_COMPONENTS]
        };
        let m = ctx.min_dct_scaled_size as usize;
        let base_scanline = (strip_start as usize) * ctx.lines_per_imcu;
        let mut total_written = 0usize;
        let mut saved_tail = None;

        if !ctx.need_context_rows {
            for idx in 0..count {
                let imcu_row = strip_start + idx as JDIMENSION;
                Self::idct_multipass_imcu_row(
                    &self.cinfo,
                    ctx,
                    arrays,
                    whole_image,
                    coef_bits_latch,
                    imcu_row,
                    &mut self.planes_cur,
                    &origin,
                );
                let out_off = total_written * ctx.row_bytes;
                let w = Self::upsample_and_convert(
                    &mut self.cinfo,
                    &mut self.spare_row,
                    ctx,
                    &self.planes_cur,
                    &origin,
                    0,
                    m,
                    base_scanline + total_written,
                    &mut out_buf[out_off..],
                );
                total_written += w;
            }
            return (total_written, None);
        }

        // Fill `planes_cur` for `strip_start` and its top context.
        if strip_start > 0 {
            Self::idct_multipass_imcu_row(
                &self.cinfo,
                ctx,
                arrays,
                whole_image,
                coef_bits_latch,
                strip_start - 1,
                &mut self.planes_next,
                &origin,
            );
            Self::copy_above_from_cur(ctx, &self.planes_next, &mut self.planes_cur);
        }
        Self::idct_multipass_imcu_row(
            &self.cinfo,
            ctx,
            arrays,
            whole_image,
            coef_bits_latch,
            strip_start,
            &mut self.planes_cur,
            &origin,
        );
        if strip_start == 0 {
            Self::fill_top_context(ctx, &mut self.planes_cur);
        }

        for idx in 0..count {
            let imcu_row = strip_start + idx as JDIMENSION;
            let rowgroups_to_emit = if idx + 1 < count {
                let next_imcu = imcu_row + 1;
                Self::idct_multipass_imcu_row(
                    &self.cinfo,
                    ctx,
                    arrays,
                    whole_image,
                    coef_bits_latch,
                    next_imcu,
                    &mut self.planes_next,
                    &origin,
                );
                Self::copy_below_from_next(ctx, &self.planes_next, next_imcu, &mut self.planes_cur);
                m
            } else if imcu_row + 1 == ctx.total_imcu_rows {
                Self::fill_bottom_context(ctx, &mut self.planes_cur);
                ctx.last_imcu_rowgroups()
            } else if postpone_last {
                saved_tail = Some(Self::save_last_two_rowgroups(ctx, &self.planes_cur));
                m - 1
            } else {
                let next_imcu = imcu_row + 1;
                Self::idct_multipass_imcu_row(
                    &self.cinfo,
                    ctx,
                    arrays,
                    whole_image,
                    coef_bits_latch,
                    next_imcu,
                    &mut self.planes_next,
                    &origin,
                );
                Self::copy_below_from_next(ctx, &self.planes_next, next_imcu, &mut self.planes_cur);
                m
            };

            let out_off = total_written * ctx.row_bytes;
            let w = Self::upsample_and_convert(
                &mut self.cinfo,
                &mut self.spare_row,
                ctx,
                &self.planes_cur,
                &origin,
                0,
                rowgroups_to_emit,
                base_scanline + total_written,
                &mut out_buf[out_off..],
            );
            total_written += w;

            if idx + 1 < count {
                Self::copy_above_from_cur(ctx, &self.planes_cur, &mut self.planes_next);
                core::mem::swap(&mut self.planes_cur, &mut self.planes_next);
            }
        }

        (total_written, saved_tail)
    }
}

// ============================================================================
// Restart-interval (`DRI` / `RST0..RST7`) scanner and standalone worker
// ============================================================================

/// Byte range of one restart interval inside the compressed JPEG bitstream.
#[derive(Clone, Copy, Debug)]
struct RestartInterval {
    /// First entropy-coded byte of this interval (after SOS or previous `RSTm`).
    start: usize,
    /// Offset of the first `0xFF` byte starting the terminating `RSTm` or `EOI`.
    end: usize,
    /// Offset immediately after the terminating marker byte (`end + 2` unless
    /// preceded by extra `0xFF` fill bytes).
    end_after_marker: usize,
    /// Terminating marker code (`0xD0..=0xD7` or `0xD9`).
    end_marker: i32,
}

/// Verified restart-interval map for a single-scan baseline JPEG.
#[derive(Clone, Debug)]
pub(crate) struct RestartIndex {
    intervals: Vec<RestartInterval>,
    eoi_marker_pos: usize,
}

/// Cached result of scanning for restart intervals on a `Scanlines` instance.
#[derive(Clone, Debug)]
pub(crate) enum RestartScanState {
    /// Not scanned yet.
    Unscanned,
    /// Scanned and ineligible (anomalous markers, wrong count, or missing EOI).
    Unavailable,
    /// Verified restart index ready for parallel decoding.
    Ready(RestartIndex),
}

/// Scans the entropy stream starting at `sos_offset` once using SWAR 8-byte
/// `0xFF` detection to locate every `RST0..RST7` marker and the terminating
/// `EOI`. Returns `None` on any anomaly (wrong RST sequence, unexpected marker,
/// wrong interval count, or missing EOI) so the caller falls back cleanly to
/// single-threaded decoding.
fn scan_restart_intervals(
    data: &[u8],
    sos_offset: usize,
    total_mcus: u64,
    restart_interval: u32,
) -> Option<RestartIndex> {
    if restart_interval == 0 || total_mcus == 0 || sos_offset >= data.len() {
        return None;
    }
    let expected = usize::try_from(total_mcus.div_ceil(u64::from(restart_interval))).ok()?;
    if expected < 2 {
        return None;
    }

    let mut intervals = Vec::with_capacity(expected);
    let mut pos = sos_offset;
    let mut interval_start = pos;
    let mut expected_rst: u8 = 0;
    let len = data.len();

    while pos < len {
        // Fast SWAR scan: skip 8 bytes at a time when no byte is 0xFF.
        while pos + 8 <= len {
            let chunk: [u8; 8] = data[pos..pos + 8].try_into().ok()?;
            let v = u64::from_ne_bytes(chunk);
            let x = !v;
            if (x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080) == 0 {
                pos += 8;
            } else {
                break;
            }
        }
        while pos < len && data[pos] != 0xFF {
            pos += 1;
        }
        if pos >= len {
            return None;
        }
        let marker_start = pos;
        while pos < len && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= len {
            return None;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0x00 {
            continue;
        }
        if (0xD0..=0xD7).contains(&marker) {
            if marker - 0xD0 != expected_rst {
                return None;
            }
            if intervals.len() + 1 >= expected {
                return None;
            }
            intervals.push(RestartInterval {
                start: interval_start,
                end: marker_start,
                end_after_marker: pos,
                end_marker: i32::from(marker),
            });
            expected_rst = (expected_rst + 1) & 7;
            interval_start = pos;
        } else if marker == 0xD9 {
            intervals.push(RestartInterval {
                start: interval_start,
                end: marker_start,
                end_after_marker: pos,
                end_marker: 0xD9,
            });
            if intervals.len() != expected {
                return None;
            }
            return Some(RestartIndex {
                intervals,
                eoi_marker_pos: marker_start,
            });
        } else {
            return None;
        }
    }
    None
}

/// Immutable Huffman decoding tables and MCU layout shared across DRI workers.
#[derive(Clone)]
struct HuffWorkerTables {
    dc_derived: [Option<d_derived_tbl>; NUM_HUFF_TBLS],
    ac_derived: [Option<d_derived_tbl>; NUM_HUFF_TBLS],
    dc_cur_tbls: [usize; D_MAX_BLOCKS_IN_MCU],
    ac_cur_tbls: [usize; D_MAX_BLOCKS_IN_MCU],
    dc_needed: [bool; D_MAX_BLOCKS_IN_MCU],
    ac_needed: [bool; D_MAX_BLOCKS_IN_MCU],
    mcu_membership: [usize; D_MAX_BLOCKS_IN_MCU],
    blocks_in_mcu: usize,
}

impl HuffWorkerTables {
    #[expect(clippy::cast_sign_loss, reason = "libjpeg nonnegative indices")]
    fn from_cinfo(cinfo: &jpeg_decompress_struct<'_>) -> Option<Self> {
        let jpeg_entropy_decoder_impl::huff_entropy_decoder(huff) = cinfo.entropy.as_deref()?
        else {
            return None;
        };
        let mut dc_derived: [Option<d_derived_tbl>; NUM_HUFF_TBLS] = Default::default();
        let mut ac_derived: [Option<d_derived_tbl>; NUM_HUFF_TBLS] = Default::default();
        for i in 0..NUM_HUFF_TBLS {
            dc_derived[i] = huff.dc_derived_tbls[i].as_deref().cloned();
            ac_derived[i] = huff.ac_derived_tbls[i].as_deref().cloned();
        }
        let mut mcu_membership = [0usize; D_MAX_BLOCKS_IN_MCU];
        let blocks_in_mcu = cinfo.blocks_in_MCU as usize;
        for (i, slot) in mcu_membership.iter_mut().enumerate().take(blocks_in_mcu) {
            *slot = cinfo.MCU_membership[i] as usize;
        }
        Some(Self {
            dc_derived,
            ac_derived,
            dc_cur_tbls: huff.dc_cur_tbls,
            ac_cur_tbls: huff.ac_cur_tbls,
            dc_needed: huff.dc_needed,
            ac_needed: huff.ac_needed,
            mcu_membership,
            blocks_in_mcu,
        })
    }
}

/// Standalone marker-aware Huffman bit reader for one restart interval.
struct IntervalBitReader<'a> {
    bytes: &'a [JOCTET],
    pos: usize,
    get_buffer: bit_buf_type,
    bits_left: i32,
    unread_marker: i32,
    bad_stream: bool,
}

impl<'a> IntervalBitReader<'a> {
    fn new(bytes: &'a [JOCTET]) -> Self {
        Self {
            bytes,
            pos: 0,
            get_buffer: 0,
            bits_left: 0,
            unread_marker: 0,
            bad_stream: false,
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot Huffman refill loop")]
    #[cfg(target_pointer_width = "64")]
    fn fill_fast(&mut self) {
        if self.bits_left <= 16 {
            if let Some(chunk) = self
                .bytes
                .get(self.pos..)
                .and_then(<[u8]>::first_chunk::<8>)
            {
                let v = u64::from_be_bytes(*chunk) >> 16;
                let x = !v;
                if (x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080) == 0 {
                    self.get_buffer = (self.get_buffer << 48) | (v as bit_buf_type);
                    self.bits_left += 48;
                    self.pos += 6;
                    return;
                }
            }
            self.fill_fast_slow();
        }
    }

    #[cfg(target_pointer_width = "64")]
    #[cold]
    fn fill_fast_slow(&mut self) {
        for _ in 0..6 {
            let c0 = self.bytes[self.pos];
            self.pos += 1;
            let c1 = self.bytes[self.pos];
            self.get_buffer = (self.get_buffer << 8) | bit_buf_type::from(c0);
            self.bits_left += 8;
            if c0 == 0xFF {
                self.pos += 1;
                if c1 != 0 {
                    self.unread_marker = i32::from(c1);
                    self.pos -= 2;
                    self.get_buffer &= !0xFF;
                }
            }
        }
    }

    #[inline]
    #[cfg(not(target_pointer_width = "64"))]
    fn fill_fast(&mut self) {
        if self.bits_left <= 16 {
            for _ in 0..2 {
                let c0 = self.bytes[self.pos];
                self.pos += 1;
                let c1 = self.bytes[self.pos];
                self.get_buffer = (self.get_buffer << 8) | bit_buf_type::from(c0);
                self.bits_left += 8;
                if c0 == 0xFF {
                    self.pos += 1;
                    if c1 != 0 {
                        self.unread_marker = i32::from(c1);
                        self.pos -= 2;
                        self.get_buffer &= !0xFF;
                    }
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        reason = "hot Huffman symbol decode matching jdhuff::HUFF_DECODE_FAST"
    )]
    #[expect(clippy::inline_always, reason = "hot Huffman symbol decode")]
    #[inline(always)]
    fn decode_fast(&mut self, htbl: &d_derived_tbl) -> i32 {
        self.fill_fast();
        #[cfg(target_pointer_width = "64")]
        let (mut nb, mut s, lookahead) = {
            let la = FAST_LOOKAHEAD as i32;
            let look = (self.get_buffer >> (self.bits_left - la)) & ((1 << la) - 1);
            let entry = i32::from(htbl.fast_lookup[look]);
            (entry >> 8, entry & 0xFF, la)
        };
        #[cfg(not(target_pointer_width = "64"))]
        let (mut nb, mut s, lookahead) = {
            let look = (self.get_buffer >> (self.bits_left - HUFF_LOOKAHEAD))
                & ((1 << HUFF_LOOKAHEAD) - 1);
            let entry = htbl.lookup[look];
            (
                entry >> HUFF_LOOKAHEAD,
                entry & ((1 << HUFF_LOOKAHEAD) - 1),
                HUFF_LOOKAHEAD,
            )
        };
        self.bits_left -= nb;
        if nb > lookahead {
            s = ((self.get_buffer >> self.bits_left) & ((1 << nb) - 1)) as i32;
            while JLONG::from(s) > htbl.maxcode[nb as usize] {
                s <<= 1;
                self.bits_left -= 1;
                s |= ((self.get_buffer >> self.bits_left) as i32) & 1;
                nb += 1;
            }
            if nb > 16 {
                self.bad_stream = true;
                return 0;
            }
            s = i32::from(
                htbl.pub_.huffval
                    [((JLONG::from(s) + htbl.valoffset[nb as usize]) as i32 & 0xFF) as usize],
            );
        }
        s
    }

    #[expect(clippy::cast_sign_loss, reason = "libjpeg bit buffer refill")]
    fn fill_slow(&mut self, nbits: i32) -> bool {
        if self.unread_marker == 0 {
            while self.bits_left < MIN_GET_BITS {
                if self.pos >= self.bytes.len() {
                    self.bad_stream = true;
                    return false;
                }
                let mut c = i32::from(self.bytes[self.pos]);
                self.pos += 1;
                if c == 0xFF {
                    loop {
                        if self.pos >= self.bytes.len() {
                            self.bad_stream = true;
                            return false;
                        }
                        c = i32::from(self.bytes[self.pos]);
                        self.pos += 1;
                        if c != 0xFF {
                            break;
                        }
                    }
                    if c == 0 {
                        c = 0xFF;
                    } else {
                        self.unread_marker = c;
                        break;
                    }
                }
                self.get_buffer = (self.get_buffer << 8) | c as bit_buf_type;
                self.bits_left += 8;
            }
        }
        if self.unread_marker != 0 && nbits > self.bits_left {
            self.bad_stream = true;
            return false;
        }
        true
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "libjpeg bit extraction"
    )]
    #[inline]
    fn get_bits_slow(&mut self, nbits: i32) -> Option<i32> {
        if self.bits_left < nbits && !self.fill_slow(nbits) {
            return None;
        }
        self.bits_left -= nbits;
        Some(((self.get_buffer >> self.bits_left) as i32) & ((1 << nbits) - 1))
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "libjpeg Huffman slow decode"
    )]
    fn decode_slow(&mut self, htbl: &d_derived_tbl) -> Option<i32> {
        let mut slow = false;
        if self.bits_left < HUFF_LOOKAHEAD {
            if !self.fill_slow(0) {
                return None;
            }
            if self.bits_left < HUFF_LOOKAHEAD {
                slow = true;
            }
        }
        let mut l = if slow {
            1
        } else {
            let look = (self.get_buffer >> (self.bits_left - HUFF_LOOKAHEAD))
                & ((1 << HUFF_LOOKAHEAD) - 1);
            let nb = htbl.lookup[look] >> HUFF_LOOKAHEAD;
            if nb <= HUFF_LOOKAHEAD {
                self.bits_left -= nb;
                return Some(htbl.lookup[look] & ((1 << HUFF_LOOKAHEAD) - 1));
            }
            nb
        };
        let mut code = JLONG::from(self.get_bits_slow(l)?);
        while code > htbl.maxcode[l as usize] {
            code <<= 1;
            code |= JLONG::from(self.get_bits_slow(1)?);
            l += 1;
        }
        if l > 16 {
            self.bad_stream = true;
            return None;
        }
        Some(i32::from(
            htbl.pub_.huffval[(code + htbl.valoffset[l as usize]) as i32 as usize],
        ))
    }

    /// Decodes one MCU into `out_blocks` (or discards if `None`).
    /// Returns `false` if a malformed stream condition requires falling back to
    /// single-threaded decoding.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::too_many_lines,
        reason = "libjpeg Huffman MCU decode"
    )]
    fn decode_mcu(
        &mut self,
        tables: &HuffWorkerTables,
        last_dc: &mut [i32; MAX_COMPS_IN_SCAN],
        mut out_blocks: Option<&mut [JBLOCK]>,
    ) -> bool {
        let blocks_in_mcu = tables.blocks_in_mcu;
        let can_fast = self.unread_marker == 0
            && self.bytes.len().saturating_sub(self.pos) >= HUFF_FAST_BUFSIZE * blocks_in_mcu;

        if can_fast {
            let saved_pos = self.pos;
            let saved_buf = self.get_buffer;
            let saved_bits = self.bits_left;
            let mut state_dc = *last_dc;

            for blkn in 0..blocks_in_mcu {
                let dctbl = tables.dc_derived[tables.dc_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                    .as_ref()
                    .expect("DC table derived");
                let actbl = tables.ac_derived[tables.ac_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
                    .as_ref()
                    .expect("AC table derived");

                let mut s = self.decode_fast(dctbl);
                if s != 0 {
                    self.fill_fast();
                    self.bits_left -= s;
                    let r = ((self.get_buffer >> self.bits_left) as i32) & ((1 << s) - 1);
                    s = HUFF_EXTEND(r, s);
                }
                if tables.dc_needed[blkn] {
                    let ci = tables.mcu_membership[blkn] & 3;
                    s = s.wrapping_add(state_dc[ci]);
                    state_dc[ci] = s;
                    if let Some(blocks) = out_blocks.as_deref_mut() {
                        blocks[blkn][0] = s as JCOEF;
                    }
                }
                if tables.ac_needed[blkn]
                    && let Some(blocks) = out_blocks.as_deref_mut()
                {
                    let block = &mut blocks[blkn];
                    let mut k: usize = 1;
                    while k < DCTSIZE2 {
                        let mut sym = self.decode_fast(actbl);
                        let r = ((sym >> 4) & 15) as usize;
                        sym &= 15;
                        if sym != 0 {
                            k += r;
                            self.fill_fast();
                            self.bits_left -= sym;
                            let bits =
                                ((self.get_buffer >> self.bits_left) as i32) & ((1 << sym) - 1);
                            sym = HUFF_EXTEND(bits, sym);
                            block[(jpeg_natural_order[k] & 63) as usize] = sym as JCOEF;
                        } else {
                            if r != 15 {
                                break;
                            }
                            k += 15;
                        }
                        k += 1;
                    }
                } else {
                    let mut k: usize = 1;
                    while k < DCTSIZE2 {
                        let mut sym = self.decode_fast(actbl);
                        let r = ((sym >> 4) & 15) as usize;
                        sym &= 15;
                        if sym != 0 {
                            k += r;
                            self.fill_fast();
                            self.bits_left -= sym;
                        } else {
                            if r != 15 {
                                break;
                            }
                            k += 15;
                        }
                        k += 1;
                    }
                }
            }

            if self.bad_stream {
                return false;
            }
            if self.unread_marker == 0 {
                *last_dc = state_dc;
                return true;
            }
            // Hit a marker during fast decode: roll back and redo with slow path.
            self.pos = saved_pos;
            self.get_buffer = saved_buf;
            self.bits_left = saved_bits;
            self.unread_marker = 0;
            if let Some(blocks) = out_blocks.as_deref_mut() {
                blocks[..blocks_in_mcu].fill([0; DCTSIZE2]);
            }
        }

        // Slow marker-aware path.
        let mut state_dc = *last_dc;
        for blkn in 0..blocks_in_mcu {
            let dctbl = tables.dc_derived[tables.dc_cur_tbls[blkn]]
                .as_ref()
                .expect("DC table derived");
            let actbl = tables.ac_derived[tables.ac_cur_tbls[blkn]]
                .as_ref()
                .expect("AC table derived");

            let Some(mut s) = self.decode_slow(dctbl) else {
                return false;
            };
            if s != 0 {
                let Some(r) = self.get_bits_slow(s) else {
                    return false;
                };
                s = HUFF_EXTEND(r, s);
            }
            if tables.dc_needed[blkn] {
                let ci = tables.mcu_membership[blkn];
                s = s.wrapping_add(state_dc[ci]);
                state_dc[ci] = s;
                if let Some(blocks) = out_blocks.as_deref_mut() {
                    blocks[blkn][0] = s as JCOEF;
                }
            }
            if tables.ac_needed[blkn]
                && let Some(blocks) = out_blocks.as_deref_mut()
            {
                let block = &mut blocks[blkn];
                let mut k: usize = 1;
                while k < DCTSIZE2 {
                    let Some(mut sym) = self.decode_slow(actbl) else {
                        return false;
                    };
                    let r = (sym >> 4) as usize;
                    sym &= 15;
                    if sym != 0 {
                        k += r;
                        let Some(bits) = self.get_bits_slow(sym) else {
                            return false;
                        };
                        sym = HUFF_EXTEND(bits, sym);
                        block[jpeg_natural_order[k] as usize] = sym as JCOEF;
                    } else {
                        if r != 15 {
                            break;
                        }
                        k += 15;
                    }
                    k += 1;
                }
            } else {
                let mut k: usize = 1;
                while k < DCTSIZE2 {
                    let Some(mut sym) = self.decode_slow(actbl) else {
                        return false;
                    };
                    let r = (sym >> 4) as usize;
                    sym &= 15;
                    if sym != 0 {
                        k += r;
                        if self.get_bits_slow(sym).is_none() {
                            return false;
                        }
                    } else {
                        if r != 15 {
                            break;
                        }
                        k += 15;
                    }
                    k += 1;
                }
            }
        }
        if self.bad_stream {
            return false;
        }
        *last_dc = state_dc;
        true
    }

    /// Verifies that the interval ended cleanly right before its terminating
    /// `RSTm` or `EOI` marker with zero extraneous bytes (so single-threaded
    /// libjpeg would emit zero warnings).
    fn finished_cleanly(&self, expected_marker: i32, marker_start_in_slice: usize) -> bool {
        if self.bad_stream || self.bits_left >= 8 {
            return false;
        }
        if self.unread_marker != 0 {
            return self.unread_marker == expected_marker;
        }
        // Only optional 0xFF fill bytes may sit between `self.pos` and the marker.
        if self.pos > marker_start_in_slice {
            return false;
        }
        self.bytes[self.pos..marker_start_in_slice]
            .iter()
            .all(|&b| b == 0xFF)
    }
}

// ============================================================================
// Alignment helpers and state restoration
// ============================================================================

/// Restores `cinfo.main` and `cinfo.upsample` after parallel decoding finished
/// `end_imcu` iMCU rows.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "libjpeg nonnegative counts"
)]
fn finish_cinfo_state(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    end_imcu: JDIMENSION,
    new_scanline: JDIMENSION,
    saved_tail: Option<Vec<SampleArray>>,
    is_multipass: bool,
) {
    cinfo.output_scanline = new_scanline;
    cinfo.output_iMCU_row = end_imcu;
    if !is_multipass {
        cinfo.input_iMCU_row = end_imcu;
        if end_imcu >= ctx.total_imcu_rows {
            let finish_input_pass = cinfo.inputctl().pub_.finish_input_pass;
            finish_input_pass(cinfo);
        } else {
            let mut coef = cinfo.coef.take().expect("cinfo->coef is NULL");
            start_iMCU_row(cinfo, &mut coef);
            cinfo.coef = Some(coef);
        }
    }

    let rows_to_go = ctx.output_height - new_scanline;
    match cinfo
        .upsample
        .as_deref_mut()
        .expect("cinfo->upsample is NULL")
    {
        jpeg_upsampler_impl::my_upsampler(up) => {
            up.next_row_out = ctx.max_v_samp_factor;
            up.rows_to_go = rows_to_go;
        }
        jpeg_upsampler_impl::my_merged_upsampler(up) => {
            up.spare_full = false;
            up.rows_to_go = rows_to_go;
        }
    }

    let mut main_ptr = cinfo.main.take().expect("cinfo->main is NULL");
    if ctx.need_context_rows {
        main_ptr.iMCU_row_ctr = end_imcu;
        main_ptr.buffer_full = false;
        if let Some(tail) = saved_tail {
            // Restore exact `CTX_POSTPONED_ROW` state with the last 2 row groups
            // of `end_imcu - 1` placed at `xbuffer[w][M]` and `xbuffer[w][M+1]`.
            set_wraparound_pointers(cinfo, &mut main_ptr);
            let w = (end_imcu & 1) as usize;
            let m = ctx.min_dct_scaled_size as usize;
            for (ci, tail_arr) in tail.iter().enumerate().take(ctx.num_components) {
                let rg = ctx.rgroup[ci];
                let stride = tail_arr
                    .rows
                    .get(1)
                    .copied()
                    .unwrap_or(tail_arr.buffer.len());
                let xbase = main_ptr.xbuffer[w][ci];
                for r in 0..rg * 2 {
                    let dst_off = main_ptr.xbuf[ci][xbase + rg * m + r];
                    let src_off = tail_arr.rows[r];
                    main_ptr.buffer[ci].buffer[dst_off..dst_off + stride]
                        .copy_from_slice(&tail_arr.buffer[src_off..src_off + stride]);
                }
            }
            main_ptr.whichptr = w as i32;
            main_ptr.context_state = CTX_POSTPONED_ROW;
            main_ptr.rowgroup_ctr = (m + 1) as JDIMENSION;
            main_ptr.rowgroups_avail = (m + 2) as JDIMENSION;
        } else {
            main_ptr.rowgroup_ctr = 0;
        }
    } else {
        main_ptr.buffer_full = false;
        main_ptr.rowgroup_ctr = 0;
    }
    cinfo.main = Some(main_ptr);
}

/// Extracts the postponed row group's `above` context (row group `M-1` of
/// `iMCU_row_ctr - 1`) from `main_ptr` when resuming from `CTX_POSTPONED_ROW`.
/// Returns `(saved_m2_and_m1_for_postponed_rg, next_imcu_row)`.
#[expect(clippy::cast_sign_loss, reason = "libjpeg nonnegative counts")]
fn extract_main_context(
    cinfo: &jpeg_decompress_struct<'_>,
    ctx: &RenderContext,
) -> (Vec<SampleArray>, Vec<SampleArray>) {
    let main_ptr = cinfo.main.as_deref().expect("cinfo->main is NULL");
    let w = main_ptr.whichptr as usize;
    let m = ctx.min_dct_scaled_size as usize;
    let mut rg_m2 = Vec::with_capacity(ctx.num_components);
    let mut rg_m1 = Vec::with_capacity(ctx.num_components);
    for ci in 0..ctx.num_components {
        let rg = ctx.rgroup[ci];
        let xbase = main_ptr.xbuffer[w][ci];
        let mut a = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg);
        let mut b = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg);
        let stride = a.rows.get(1).copied().unwrap_or(a.buffer.len());
        for r in 0..rg {
            let off_a = main_ptr.xbuf[ci][xbase + rg * m + r];
            let off_b = main_ptr.xbuf[ci][xbase + rg * (m + 1) + r];
            a.buffer[a.rows[r]..a.rows[r] + stride]
                .copy_from_slice(&main_ptr.buffer[ci].buffer[off_a..off_a + stride]);
            b.buffer[b.rows[r]..b.rows[r] + stride]
                .copy_from_slice(&main_ptr.buffer[ci].buffer[off_b..off_b + stride]);
        }
        rg_m2.push(a);
        rg_m1.push(b);
    }
    (rg_m2, rg_m1)
}

/// Drains single-threaded scanlines until `cinfo` sits cleanly at an iMCU row
/// boundary (or `CTX_POSTPONED_ROW` with `!buffer_full` when context rows are
/// active). Returns how many rows were drained and delivered to `sink`.
fn drain_to_imcu_boundary<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    max_rows: u32,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> Result<Result<u32, E>, ErrorExit> {
    let mut drained = 0u32;
    let mut row_buf = Vec::new();
    let offsets = [0usize];

    while drained < max_rows {
        let aligned = if ctx.need_context_rows {
            let main = cinfo.main.as_deref().expect("cinfo->main is NULL");
            let up_empty = match cinfo.upsample.as_deref().expect("cinfo->upsample is NULL") {
                jpeg_upsampler_impl::my_upsampler(u) => u.next_row_out >= ctx.max_v_samp_factor,
                jpeg_upsampler_impl::my_merged_upsampler(u) => !u.spare_full,
            };
            !main.buffer_full
                && up_empty
                && (main.iMCU_row_ctr == 0 || main.context_state == CTX_POSTPONED_ROW)
        } else {
            let main = cinfo.main.as_deref().expect("cinfo->main is NULL");
            let up_empty = match cinfo.upsample.as_deref().expect("cinfo->upsample is NULL") {
                jpeg_upsampler_impl::my_upsampler(u) => u.next_row_out >= ctx.max_v_samp_factor,
                jpeg_upsampler_impl::my_merged_upsampler(u) => !u.spare_full,
            };
            !main.buffer_full && main.rowgroup_ctr == 0 && up_empty
        };
        if aligned {
            break;
        }
        if row_buf.is_empty() {
            row_buf.resize(ctx.row_bytes, 0);
        }
        let y = cinfo.output_scanline;
        let got = jpeg_read_scanlines(
            cinfo,
            RowListMut::Shared {
                storage: &mut row_buf,
                rows: &offsets,
            },
            1,
        )?;
        if got == 0 {
            break;
        }
        if let Err(err) = sink(y, &row_buf) {
            return Ok(Err(err));
        }
        drained += got;
    }
    Ok(Ok(drained))
}

/// Emits the single postponed row group (`rg = M - 1` of `start_imcu - 1`) once
/// `first_imcu_planes` (row 0 of `start_imcu`) is available.
#[expect(
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    reason = "postponed row group emission"
)]
fn emit_postponed_rowgroup<E>(
    cinfo: &mut jpeg_decompress_struct<'static>,
    spare_row: &mut [JSAMPLE],
    ctx: &RenderContext,
    rg_m2: &[SampleArray],
    rg_m1: &[SampleArray],
    next_imcu_planes: &[SampleArray],
    next_imcu_row: JDIMENSION,
    scanline: u32,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> Result<u32, E> {
    // Place rg_m2 at [0..rg], rg_m1 at [rg..2*rg], and first rg rows of
    // next_imcu_planes at [2*rg..3*rg] inside a tiny 3-row-group plane.
    let is_last = next_imcu_row + 1 == ctx.total_imcu_rows;
    let mut mini = Vec::with_capacity(ctx.num_components);
    for ci in 0..ctx.num_components {
        let rg = ctx.rgroup[ci];
        let mut arr = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg * 3);
        let stride = arr.rows.get(1).copied().unwrap_or(arr.buffer.len());
        let valid_next = if is_last {
            ctx.last_imcu_valid_rows(ci)
        } else {
            ctx.imcu_height[ci]
        };
        for r in 0..rg {
            let off_a = rg_m2[ci].rows[r];
            arr.buffer[arr.rows[r]..arr.rows[r] + stride]
                .copy_from_slice(&rg_m2[ci].buffer[off_a..off_a + stride]);
            let off_b = rg_m1[ci].rows[r];
            arr.buffer[arr.rows[rg + r]..arr.rows[rg + r] + stride]
                .copy_from_slice(&rg_m1[ci].buffer[off_b..off_b + stride]);
            let off_c = next_imcu_planes[ci].rows[rg + r.min(valid_next - 1)];
            arr.buffer[arr.rows[rg * 2 + r]..arr.rows[rg * 2 + r] + stride]
                .copy_from_slice(&next_imcu_planes[ci].buffer[off_c..off_c + stride]);
        }
        mini.push(arr);
    }

    let max_v = usize::try_from(ctx.max_v_samp_factor).unwrap_or(1);
    let mut out = vec![0u8; max_v * ctx.row_bytes];
    let written = WorkerRenderState::upsample_and_convert(
        cinfo,
        spare_row,
        ctx,
        &mini,
        &ctx.rgroup,
        0,
        1,
        scanline as usize,
        &mut out,
    );
    for r in 0..written {
        let off = r * ctx.row_bytes;
        sink(scanline + r as u32, &out[off..off + ctx.row_bytes])?;
    }
    Ok(written as u32)
}

// ============================================================================
// Path 1: Restart-interval (`DRI`) parallel decode
// ============================================================================

/// Executes Path 1 (DRI parallel decode) when `cinfo` is at `output_scanline == 0`
/// and the entire image height is requested (or a vertical crop aligned to DRI).
/// Returns `Ok(ParallelOutcome::Fallback)` without mutating `cinfo` if any
/// interval hits a warning or malformed stream condition.
#[expect(
    clippy::too_many_arguments,
    reason = "self-contained band-parallel DRI driver"
)]
fn run_dri_parallel<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    data: &[u8],
    index: &RestartIndex,
    threads: usize,
    max_working_bytes: usize,
    wanted: u32,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> ParallelOutcome<E> {
    // Only take the fast DRI full-frame / full-height path when starting at row 0
    // and reading through the bottom of the image (which keeps cinfo state
    // untouched on fallback before emitting any row, or positions cleanly at EOI).
    if cinfo.output_scanline != 0 || wanted < ctx.output_height {
        return ParallelOutcome::Fallback;
    }

    let Some(tables) = HuffWorkerTables::from_cinfo(cinfo) else {
        return ParallelOutcome::Fallback;
    };

    let restart_interval = cinfo.restart_interval as usize;
    let mcus_per_row = ctx.mcus_per_row as usize;
    let total_imcu = ctx.total_imcu_rows as usize;
    let mcus_per_full_imcu = mcus_per_row * ctx.mcu_rows_per_full_imcu;
    let total_mcus = (mcus_per_row as u64) * u64::from(ctx.mcu_rows_in_scan);

    // Check whether restart intervals align cleanly to iMCU row boundaries
    // (the common case, e.g. `cjpeg -restart N` rows).
    let row_aligned = ctx.comps_in_scan > 1
        && restart_interval >= mcus_per_full_imcu
        && restart_interval.is_multiple_of(mcus_per_full_imcu);
    let imcus_per_interval = if row_aligned {
        restart_interval / mcus_per_full_imcu
    } else {
        0
    };

    // Size bands so peak working memory stays within `max_working_bytes`.
    let bytes_per_imcu_rgb = ctx.lines_per_imcu * ctx.row_bytes;
    let bytes_per_imcu_work = if row_aligned {
        // RGB band + downsampled planes (only when need_context_rows)
        let plane_bytes: usize = if ctx.need_context_rows {
            (0..ctx.num_components)
                .map(|ci| {
                    round_up_pow2(ctx.plane_samples_per_row[ci].max(1), 2 * ALIGN_SIZE)
                        * ctx.imcu_height[ci]
                })
                .sum()
        } else {
            0
        };
        bytes_per_imcu_rgb + plane_bytes
    } else {
        // RGB band + cropped DCT blocks for the band
        let block_bytes = ctx.mcu_rows_per_full_imcu
            * ctx.cropped_mcu_cols
            * ctx.blocks_in_mcu
            * size_of::<JBLOCK>();
        bytes_per_imcu_rgb + block_bytes
    };

    let max_band_imcus = (max_working_bytes / bytes_per_imcu_work.max(1)).max(2);
    let target_band_imcus = if row_aligned {
        let intervals_per_band = (max_band_imcus / imcus_per_interval.max(1))
            .min(index.intervals.len())
            .max(1);
        (intervals_per_band * imcus_per_interval).min(total_imcu)
    } else {
        max_band_imcus.min(total_imcu)
    };
    if target_band_imcus < 2 {
        return ParallelOutcome::Fallback;
    }

    // Verify ALL intervals decode cleanly on the very first pass?
    // Even better: if we emit rows to `sink` band-by-band, a malformed interval
    // in band 2 cannot "un-emit" band 0 rows!
    // Wait: in `JpegSource` (`fail_on_warning = true`), any malformed interval
    // fails the whole decode anyway; for callers with `fail_on_warning = false`,
    // emitting band 0 and then falling back on band 2 would NOT have changed
    // band 0 pixels because every restart interval is independent!
    // Still, to keep `cinfo` 100% consistent if any interval fails cleanly,
    // we track `emitted_imcus` and only emit once each band's workers succeed.
    let worker_count = threads.min(index.intervals.len()).max(1);

    if row_aligned {
        run_dri_row_aligned(
            cinfo,
            ctx,
            data,
            index,
            &tables,
            imcus_per_interval,
            target_band_imcus,
            worker_count,
            sink,
        )
    } else {
        run_dri_general(
            cinfo,
            ctx,
            data,
            index,
            &tables,
            restart_interval,
            total_mcus,
            target_band_imcus,
            worker_count,
            sink,
        )
    }
}

/// Row-aligned DRI fast path: each restart interval covers `imcus_per_interval`
/// complete iMCU rows, so workers fuse Huffman + IDCT directly into L2-hot
/// buffers with zero intermediate DCT block storage.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::if_not_else,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "fused row-aligned DRI parallel path"
)]
fn run_dri_row_aligned<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    data: &[u8],
    index: &RestartIndex,
    tables: &HuffWorkerTables,
    imcus_per_interval: usize,
    band_imcus: usize,
    worker_count: usize,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> ParallelOutcome<E> {
    let total_imcu = ctx.total_imcu_rows as usize;
    let mcus_per_row = ctx.mcus_per_row as usize;
    let first_col = ctx.master.pub_.first_iMCU_col as usize;
    let last_col = ctx.master.pub_.last_iMCU_col as usize;
    let intervals_per_band = (band_imcus / imcus_per_interval).max(1);
    let band_imcu_cap = (intervals_per_band * imcus_per_interval).min(total_imcu);
    let band_scanlines_cap = band_imcu_cap * ctx.lines_per_imcu;
    let mut rgb_band = vec![0u8; band_scanlines_cap * ctx.row_bytes];

    // For `need_context_rows`, we keep a compact band plane buffer of
    // `band_imcu_cap` iMCU rows plus `rgroup` top context and `2 * rgroup`
    // bottom context/padding, and carry `rgroup` rows across bands.
    let mut band_planes: Vec<SampleArray> = if ctx.need_context_rows {
        (0..ctx.num_components)
            .map(|ci| {
                let rows =
                    ctx.rgroup[ci] + band_imcu_cap * ctx.imcu_height[ci] + 2 * ctx.rgroup[ci];
                alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rows)
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut prev_tail_two_rg: Option<Vec<SampleArray>> = None;
    let mut emitted_rows = 0u32;

    // Decode band-by-band. For `need_context_rows`, we hold back the last row
    // group of each non-final band until the next band supplies row 0 below it.
    let mut interval_cursor = 0usize;
    let mut band_start_imcu = 0usize;

    while band_start_imcu < total_imcu {
        let band_end_interval = (interval_cursor + intervals_per_band).min(index.intervals.len());
        let band_end_imcu = (band_end_interval * imcus_per_interval).min(total_imcu);
        let band_imcu_count = band_end_imcu - band_start_imcu;
        let active_intervals = band_end_interval - interval_cursor;
        let threads_here = worker_count.min(active_intervals).max(1);

        if !ctx.need_context_rows {
            // Each worker owns a disjoint slice of intervals -> disjoint iMCU
            // rows -> disjoint slice of `rgb_band`. Fused Huffman + IDCT +
            // upsample + color conversion in one L2-hot pass!
            let total_band_rows = (band_imcu_count * ctx.lines_per_imcu)
                .min((ctx.output_height as usize) - (band_start_imcu * ctx.lines_per_imcu));
            let active_rgb = &mut rgb_band[..total_band_rows * ctx.row_bytes];

            let mut ranges: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(threads_here);
            let mut iv_pos = interval_cursor;
            let mut rgb_row_pos = 0usize;
            for t in 0..threads_here {
                let rem_iv = band_end_interval - iv_pos;
                let rem_t = threads_here - t;
                let take_iv = rem_iv.div_ceil(rem_t);
                let imcu_lo = iv_pos * imcus_per_interval;
                let imcu_hi = ((iv_pos + take_iv) * imcus_per_interval).min(total_imcu);
                let rows_here =
                    ((imcu_hi - imcu_lo) * ctx.lines_per_imcu).min(total_band_rows - rgb_row_pos);
                ranges.push((iv_pos, iv_pos + take_iv, imcu_lo, rows_here));
                iv_pos += take_iv;
                rgb_row_pos += rows_here;
            }

            let mut slices: Vec<&mut [u8]> = Vec::with_capacity(threads_here);
            let mut rest = active_rgb;
            for &(_, _, _, rows_here) in &ranges {
                let (head, tail) = rest.split_at_mut(rows_here * ctx.row_bytes);
                slices.push(head);
                rest = tail;
            }

            let mut ok = true;
            let mut spawn_failed = false;
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(threads_here);
                for (&(iv_lo, iv_hi, imcu_lo, _), out_slice) in ranges.iter().zip(slices) {
                    let spawned = spawn_scoped_worker(scope, move || -> bool {
                        let mut worker = WorkerRenderState::new(ctx);
                        let mut mcu_buf = vec![[0 as JCOEF; DCTSIZE2]; ctx.blocks_in_mcu];
                        let origin = [0usize; MAX_COMPONENTS];
                        let m = ctx.min_dct_scaled_size as usize;
                        let mut local_written = 0usize;
                        let mut cur_imcu = imcu_lo;

                        for (iv_idx, &iv) in
                            index.intervals.iter().enumerate().take(iv_hi).skip(iv_lo)
                        {
                            let mut br =
                                IntervalBitReader::new(&data[iv.start..iv.end_after_marker]);
                            let mut last_dc = [0i32; MAX_COMPS_IN_SCAN];
                            let iv_end_imcu = ((iv_idx + 1) * imcus_per_interval).min(total_imcu);

                            while cur_imcu < iv_end_imcu {
                                let not_last_imcu_row = cur_imcu + 1 < total_imcu;
                                for mcu_col in 0..mcus_per_row {
                                    let needed = mcu_col >= first_col && mcu_col <= last_col;
                                    if needed {
                                        mcu_buf.fill([0; DCTSIZE2]);
                                        if !br.decode_mcu(tables, &mut last_dc, Some(&mut mcu_buf))
                                        {
                                            return false;
                                        }
                                        idct_single_mcu(
                                            &worker.cinfo,
                                            ctx,
                                            &mcu_buf,
                                            mcu_col,
                                            not_last_imcu_row,
                                            &mut worker.planes_cur,
                                            &origin,
                                        );
                                    } else if !br.decode_mcu(tables, &mut last_dc, None) {
                                        return false;
                                    }
                                }
                                let out_off = local_written * ctx.row_bytes;
                                let w = WorkerRenderState::upsample_and_convert(
                                    &mut worker.cinfo,
                                    &mut worker.spare_row,
                                    ctx,
                                    &worker.planes_cur,
                                    &origin,
                                    0,
                                    m,
                                    cur_imcu * ctx.lines_per_imcu,
                                    &mut out_slice[out_off..],
                                );
                                local_written += w;
                                cur_imcu += 1;
                            }
                            if !br.finished_cleanly(iv.end_marker, iv.end - iv.start) {
                                return false;
                            }
                        }
                        true
                    });
                    if let Ok(handle) = spawned {
                        handles.push(handle);
                    } else {
                        spawn_failed = true;
                        break;
                    }
                }
                for h in handles {
                    if !h.join().unwrap_or(false) {
                        ok = false;
                    }
                }
            });
            if spawn_failed {
                return ParallelOutcome::ThreadSpawn;
            }

            if ok {
                let base_y = (band_start_imcu * ctx.lines_per_imcu) as u32;
                for r in 0..total_band_rows {
                    let off = r * ctx.row_bytes;
                    if let Err(err) = sink(base_y + r as u32, &rgb_band[off..off + ctx.row_bytes]) {
                        return ParallelOutcome::SinkError(err);
                    }
                }
                emitted_rows += total_band_rows as u32;
            } else {
                if emitted_rows == 0 {
                    return ParallelOutcome::Fallback;
                }
                // Advance cinfo cleanly to the start of the failing band so
                // single-threaded decoding handles the rest with exact warnings.
                return resume_dri_fallback(
                    cinfo,
                    ctx,
                    data,
                    index,
                    interval_cursor,
                    band_start_imcu,
                    emitted_rows,
                    None,
                );
            }
        } else {
            // Context-row path (`need_context_rows == true`, e.g. 4:2:0 fancy):
            // Phase 1: Workers decode Huffman + IDCT in parallel directly into
            // disjoint iMCU-row slices of `band_planes`!
            let mut iv_ranges: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(threads_here);
            let mut iv_pos = interval_cursor;
            for t in 0..threads_here {
                let rem_iv = band_end_interval - iv_pos;
                let rem_t = threads_here - t;
                let take_iv = rem_iv.div_ceil(rem_t);
                let imcu_lo = iv_pos * imcus_per_interval;
                let imcu_hi = ((iv_pos + take_iv) * imcus_per_interval).min(total_imcu);
                iv_ranges.push((iv_pos, iv_pos + take_iv, imcu_lo, imcu_hi));
                iv_pos += take_iv;
            }

            // Split each component's `band_planes[ci]` into disjoint mutable
            // slices covering each worker's iMCU rows (starting after the
            // `rgroup[ci]` top-context prefix!).
            let mut worker_plane_slices: Vec<Vec<(&mut [u8], usize)>> = (0..threads_here)
                .map(|_| Vec::with_capacity(ctx.num_components))
                .collect();
            for (ci, plane) in band_planes.iter_mut().enumerate() {
                let stride = plane.rows.get(1).copied().unwrap_or(plane.buffer.len());
                let top_bytes = ctx.rgroup[ci] * stride;
                let mut rest = &mut plane.buffer[top_bytes..];
                for (t, &(_, _, imcu_lo, imcu_hi)) in iv_ranges.iter().enumerate() {
                    let rows_here = (imcu_hi - imcu_lo) * ctx.imcu_height[ci];
                    let (head, tail) = rest.split_at_mut(rows_here * stride);
                    worker_plane_slices[t].push((head, stride));
                    rest = tail;
                }
            }

            let mut ok = true;
            let mut spawn_failed = false;
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(threads_here);
                for (&(iv_lo, iv_hi, imcu_lo, _), comp_slices) in
                    iv_ranges.iter().zip(worker_plane_slices)
                {
                    let spawned = spawn_scoped_worker(scope, move || -> bool {
                        let worker_cinfo = WorkerRenderState::new_idct_cinfo(ctx);
                        let mut mcu_buf = vec![[0 as JCOEF; DCTSIZE2]; ctx.blocks_in_mcu];
                        let mut comp_slices = comp_slices;
                        let mut row_offsets: Vec<Vec<usize>> = (0..ctx.num_components)
                            .map(|ci| {
                                let stride = comp_slices[ci].1;
                                (0..ctx.imcu_height[ci]).map(|r| r * stride).collect()
                            })
                            .collect();
                        let mut cur_imcu = imcu_lo;

                        for (iv_idx, &iv) in
                            index.intervals.iter().enumerate().take(iv_hi).skip(iv_lo)
                        {
                            let mut br =
                                IntervalBitReader::new(&data[iv.start..iv.end_after_marker]);
                            let mut last_dc = [0i32; MAX_COMPS_IN_SCAN];
                            let iv_end_imcu = ((iv_idx + 1) * imcus_per_interval).min(total_imcu);

                            while cur_imcu < iv_end_imcu {
                                let local_imcu = cur_imcu - imcu_lo;
                                let not_last_imcu_row = cur_imcu + 1 < total_imcu;
                                for (ci, offsets) in row_offsets.iter_mut().enumerate() {
                                    let stride = comp_slices[ci].1;
                                    let base = local_imcu * ctx.imcu_height[ci] * stride;
                                    for (r, slot) in offsets.iter_mut().enumerate() {
                                        *slot = base + r * stride;
                                    }
                                }
                                for mcu_col in 0..mcus_per_row {
                                    let needed = mcu_col >= first_col && mcu_col <= last_col;
                                    if needed {
                                        mcu_buf.fill([0; DCTSIZE2]);
                                        if !br.decode_mcu(tables, &mut last_dc, Some(&mut mcu_buf))
                                        {
                                            return false;
                                        }
                                        idct_single_mcu_into_slices(
                                            &worker_cinfo,
                                            ctx,
                                            &mcu_buf,
                                            mcu_col,
                                            not_last_imcu_row,
                                            &mut comp_slices,
                                            &row_offsets,
                                        );
                                    } else if !br.decode_mcu(tables, &mut last_dc, None) {
                                        return false;
                                    }
                                }
                                cur_imcu += 1;
                            }
                            if !br.finished_cleanly(iv.end_marker, iv.end - iv.start) {
                                return false;
                            }
                        }
                        true
                    });
                    if let Ok(handle) = spawned {
                        handles.push(handle);
                    } else {
                        spawn_failed = true;
                        break;
                    }
                }
                for h in handles {
                    if !h.join().unwrap_or(false) {
                        ok = false;
                    }
                }
            });
            if spawn_failed {
                return ParallelOutcome::ThreadSpawn;
            }

            if !ok {
                if emitted_rows == 0 {
                    return ParallelOutcome::Fallback;
                }
                return resume_dri_fallback(
                    cinfo,
                    ctx,
                    data,
                    index,
                    interval_cursor,
                    band_start_imcu,
                    emitted_rows,
                    prev_tail_two_rg.take(),
                );
            }

            // If we held back the last row group of the previous band, emit it
            // now using row 0 of the newly decoded `band_planes`!
            if let Some(prev_two) = prev_tail_two_rg.take() {
                let mut helper = WorkerRenderState::new(ctx);
                let mut rg_m2 = Vec::with_capacity(ctx.num_components);
                let mut rg_m1 = Vec::with_capacity(ctx.num_components);
                for (ci, arr) in prev_two.iter().enumerate() {
                    let rg = ctx.rgroup[ci];
                    let stride = arr.rows.get(1).copied().unwrap_or(arr.buffer.len());
                    let mut a = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg);
                    let mut b = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg);
                    for r in 0..rg {
                        a.buffer[a.rows[r]..a.rows[r] + stride]
                            .copy_from_slice(&arr.buffer[arr.rows[r]..arr.rows[r] + stride]);
                        b.buffer[b.rows[r]..b.rows[r] + stride].copy_from_slice(
                            &arr.buffer[arr.rows[rg + r]..arr.rows[rg + r] + stride],
                        );
                    }
                    // Also install rg_m1 as top context (`0..rg`) of `band_planes[ci]`!
                    for r in 0..rg {
                        let dst_off = band_planes[ci].rows[r];
                        band_planes[ci].buffer[dst_off..dst_off + stride]
                            .copy_from_slice(&b.buffer[b.rows[r]..b.rows[r] + stride]);
                    }
                    rg_m2.push(a);
                    rg_m1.push(b);
                }
                match emit_postponed_rowgroup(
                    &mut helper.cinfo,
                    &mut helper.spare_row,
                    ctx,
                    &rg_m2,
                    &rg_m1,
                    &band_planes,
                    band_start_imcu as JDIMENSION,
                    emitted_rows,
                    sink,
                ) {
                    Ok(n) => emitted_rows += n,
                    Err(err) => return ParallelOutcome::SinkError(err),
                }
            } else {
                // First band (band_start_imcu == 0): duplicate row 0 into `0..rg`.
                WorkerRenderState::fill_top_context(ctx, &mut band_planes);
            }

            let m = ctx.min_dct_scaled_size as usize;
            let is_last_band = band_end_imcu == total_imcu;
            let total_band_rgs = if is_last_band {
                // Apply bottom-of-image duplication on the last iMCU row inside `band_planes`.
                for ci in 0..ctx.num_components {
                    let rg = ctx.rgroup[ci];
                    let ih = ctx.imcu_height[ci];
                    let rows_left = ctx.last_imcu_valid_rows(ci);
                    let last_real = rg + (band_imcu_count - 1) * ih + rows_left - 1;
                    let src_off = band_planes[ci].rows[last_real];
                    let stride = band_planes[ci]
                        .rows
                        .get(1)
                        .copied()
                        .unwrap_or(band_planes[ci].buffer.len());
                    for i in 0..rg * 2 {
                        let dst_off = band_planes[ci].rows[last_real + 1 + i];
                        band_planes[ci]
                            .buffer
                            .copy_within(src_off..src_off + stride, dst_off);
                    }
                }
                (band_imcu_count - 1) * m + ctx.last_imcu_rowgroups()
            } else {
                // Save the last 2 row groups of this band for the next band's
                // postponed row group and top context.
                let mut saved = Vec::with_capacity(ctx.num_components);
                for ci in 0..ctx.num_components {
                    let rg = ctx.rgroup[ci];
                    let ih = ctx.imcu_height[ci];
                    let mut arr = alloc_aligned_sarray(ctx.plane_samples_per_row[ci], rg * 2);
                    let stride = arr.rows.get(1).copied().unwrap_or(arr.buffer.len());
                    let base = rg + band_imcu_count * ih - rg * 2;
                    for r in 0..rg * 2 {
                        let src_off = band_planes[ci].rows[base + r];
                        let dst_off = arr.rows[r];
                        arr.buffer[dst_off..dst_off + stride]
                            .copy_from_slice(&band_planes[ci].buffer[src_off..src_off + stride]);
                    }
                    saved.push(arr);
                }
                prev_tail_two_rg = Some(saved);
                band_imcu_count * m - 1
            };

            // Phase 2: Upsample + color-convert `0..total_band_rgs` in parallel!
            let max_v = ctx.max_v_samp_factor as usize;
            let base_y = emitted_rows as usize;
            let total_band_rows =
                (total_band_rgs * max_v).min((ctx.output_height as usize) - base_y);
            let up_threads = worker_count.min(total_band_rgs).max(1);

            let mut up_ranges: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(up_threads);
            let mut rg_pos = 0usize;
            let mut row_pos = 0usize;
            for t in 0..up_threads {
                let rem_rg = total_band_rgs - rg_pos;
                let rem_t = up_threads - t;
                let take_rg = rem_rg.div_ceil(rem_t);
                let rows_here = (take_rg * max_v).min(total_band_rows - row_pos);
                up_ranges.push((rg_pos, take_rg, base_y + row_pos, rows_here));
                rg_pos += take_rg;
                row_pos += rows_here;
            }

            let mut out_slices: Vec<&mut [u8]> = Vec::with_capacity(up_threads);
            let mut rest = &mut rgb_band[..total_band_rows * ctx.row_bytes];
            for &(_, _, _, rows_here) in &up_ranges {
                let (head, tail) = rest.split_at_mut(rows_here * ctx.row_bytes);
                out_slices.push(head);
                rest = tail;
            }

            let planes_ref = &band_planes;
            let mut spawn_failed = false;
            std::thread::scope(|scope| {
                for (&(rg_start, rg_cnt, scanline_start, _), out_slice) in
                    up_ranges.iter().zip(out_slices)
                {
                    if spawn_scoped_worker(scope, move || {
                        let (mut cinfo, mut spare_row) = WorkerRenderState::new_upsample_only(ctx);
                        WorkerRenderState::upsample_and_convert(
                            &mut cinfo,
                            &mut spare_row,
                            ctx,
                            planes_ref,
                            &ctx.rgroup,
                            rg_start,
                            rg_cnt,
                            scanline_start,
                            out_slice,
                        );
                    })
                    .is_err()
                    {
                        spawn_failed = true;
                        break;
                    }
                }
            });
            if spawn_failed {
                return ParallelOutcome::ThreadSpawn;
            }

            for r in 0..total_band_rows {
                let off = r * ctx.row_bytes;
                if let Err(err) = sink(emitted_rows + r as u32, &rgb_band[off..off + ctx.row_bytes])
                {
                    return ParallelOutcome::SinkError(err);
                }
            }
            emitted_rows += total_band_rows as u32;
        }

        interval_cursor = band_end_interval;
        band_start_imcu = band_end_imcu;
    }

    // Position cinfo right at EOI so `finish()` succeeds with zero warnings.
    cinfo.src_mut().next_input_byte = index.eoi_marker_pos;
    cinfo.src_mut().bytes_in_buffer = data.len() - index.eoi_marker_pos;
    cinfo.unread_marker = 0;
    finish_cinfo_state(
        cinfo,
        ctx,
        ctx.total_imcu_rows,
        ctx.output_height,
        None,
        false,
    );
    ParallelOutcome::Done(emitted_rows)
}

/// Positions `cinfo` at restart interval `interval_cursor` if a mid-stream DRI
/// band hit a malformed interval (so single-threaded decoding finishes cleanly).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::too_many_arguments,
    reason = "restart num is 0..7"
)]
fn resume_dri_fallback<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    data: &[u8],
    index: &RestartIndex,
    interval_cursor: usize,
    band_start_imcu: usize,
    emitted_rows: u32,
    saved_tail: Option<Vec<SampleArray>>,
) -> ParallelOutcome<E> {
    let iv = index.intervals[interval_cursor];
    cinfo.src_mut().next_input_byte = iv.start;
    cinfo.src_mut().bytes_in_buffer = data.len() - iv.start;
    cinfo.unread_marker = 0;
    cinfo.marker_mut().pub_.next_restart_num = (interval_cursor & 7) as i32;
    if let Some(jpeg_entropy_decoder_impl::huff_entropy_decoder(h)) = cinfo.entropy.as_deref_mut() {
        h.bitstate.bits_left = 0;
        h.bitstate.get_buffer = 0;
        h.saved.last_dc_val = [0; MAX_COMPS_IN_SCAN];
        h.restarts_to_go = cinfo.restart_interval;
        h.pub_.insufficient_data = false;
    }
    finish_cinfo_state(
        cinfo,
        ctx,
        band_start_imcu as JDIMENSION,
        emitted_rows,
        saved_tail,
        false,
    );
    ParallelOutcome::Done(emitted_rows)
}

/// Runs IDCT for one interleaved MCU directly into `planes` (at `origin`).
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "libjpeg nonnegative counts"
)]
fn idct_single_mcu(
    cinfo: &jpeg_decompress_struct<'static>,
    ctx: &RenderContext,
    mcu_buf: &[JBLOCK],
    mcu_col: usize,
    not_last_imcu_row: bool,
    planes: &mut [SampleArray],
    origin: &[usize; MAX_COMPONENTS],
) {
    let comp_info = cinfo.comp_info();
    let col_offset = (mcu_col as JDIMENSION) - ctx.master.pub_.first_iMCU_col;
    let not_last_col = (mcu_col as JDIMENSION) < ctx.mcus_per_row - 1;
    let mut blkn = 0usize;

    for sc in &ctx.scan_comps[..ctx.comps_in_scan] {
        if !sc.component_needed {
            blkn += sc.mcu_blocks;
            continue;
        }
        let compptr = &comp_info[sc.comp_idx];
        let inverse_dct = sc.inverse_dct.expect("inverse_DCT is NULL");
        let useful_width = if not_last_col {
            sc.mcu_width
        } else {
            sc.last_col_width
        };
        let dct_scaled_col = sc.dct_scaled_size as JDIMENSION;
        let dct_scaled_size = sc.dct_scaled_size as usize;
        let mut output_row = origin[sc.component_index];
        let start_col = col_offset * sc.mcu_sample_width;
        let mut output_ptr = planes[sc.component_index].as_rows_mut();

        for yindex in 0..sc.mcu_height {
            if not_last_imcu_row || yindex < sc.last_row_height {
                let mut row_out = output_ptr.offset(output_row);
                let mut output_col = start_col;
                for block in &mcu_buf[blkn..blkn + useful_width] {
                    inverse_dct(cinfo, compptr, block, row_out.reborrow(), output_col);
                    output_col += dct_scaled_col;
                }
            }
            blkn += sc.mcu_width;
            output_row += dct_scaled_size;
        }
    }
}

/// Runs IDCT for one interleaved MCU directly into worker-owned mutable plane slices.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    reason = "libjpeg nonnegative counts"
)]
fn idct_single_mcu_into_slices(
    cinfo: &jpeg_decompress_struct<'static>,
    ctx: &RenderContext,
    mcu_buf: &[JBLOCK],
    mcu_col: usize,
    not_last_imcu_row: bool,
    comp_slices: &mut [(&mut [u8], usize)],
    row_offsets: &[Vec<usize>],
) {
    let comp_info = cinfo.comp_info();
    let col_offset = (mcu_col as JDIMENSION) - ctx.master.pub_.first_iMCU_col;
    let not_last_col = (mcu_col as JDIMENSION) < ctx.mcus_per_row - 1;
    let mut blkn = 0usize;

    for sc in &ctx.scan_comps[..ctx.comps_in_scan] {
        if !sc.component_needed {
            blkn += sc.mcu_blocks;
            continue;
        }
        let compptr = &comp_info[sc.comp_idx];
        let inverse_dct = sc.inverse_dct.expect("inverse_DCT is NULL");
        let useful_width = if not_last_col {
            sc.mcu_width
        } else {
            sc.last_col_width
        };
        let dct_scaled_col = sc.dct_scaled_size as JDIMENSION;
        let dct_scaled_size = sc.dct_scaled_size as usize;
        let mut output_row = 0usize;
        let start_col = col_offset * sc.mcu_sample_width;
        let mut output_ptr = RowListMut::Shared {
            storage: comp_slices[sc.component_index].0,
            rows: &row_offsets[sc.component_index],
        };

        for yindex in 0..sc.mcu_height {
            if not_last_imcu_row || yindex < sc.last_row_height {
                let mut row_out = output_ptr.offset(output_row);
                let mut output_col = start_col;
                for block in &mcu_buf[blkn..blkn + useful_width] {
                    inverse_dct(cinfo, compptr, block, row_out.reborrow(), output_col);
                    output_col += dct_scaled_col;
                }
            }
            blkn += sc.mcu_width;
            output_row += dct_scaled_size;
        }
    }
}

/// Decoded MCU entries collected by one general-DRI worker: flat destination
/// block offsets and contiguous `JBLOCK` storage (avoids per-MCU allocations).
type GeneralDriResult = Option<(Vec<usize>, Vec<JBLOCK>)>;

/// General DRI parallel path supporting ANY `restart_interval >= 1` (including
/// arbitrary non-row-aligned intervals like `-restart 17B` or single-component
/// grayscale scans with `restart_interval > 0`).
#[expect(
    clippy::cast_possible_truncation,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "general DRI parallel path over arbitrary restart intervals"
)]
fn run_dri_general<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    data: &[u8],
    index: &RestartIndex,
    tables: &HuffWorkerTables,
    restart_interval: usize,
    total_mcus: u64,
    band_imcus: usize,
    worker_count: usize,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> ParallelOutcome<E> {
    let total_imcu = ctx.total_imcu_rows as usize;
    let mcus_per_row = ctx.mcus_per_row as usize;
    let first_col = ctx.master.pub_.first_iMCU_col as usize;
    let last_col = ctx.master.pub_.last_iMCU_col as usize;
    let blocks_in_mcu = ctx.blocks_in_mcu;
    let cropped_cols = ctx.cropped_mcu_cols;

    // Decode in bands of `band_imcus` iMCU rows. For each band, find the
    // restart intervals overlapping that band (plus 1 extra iMCU row below if
    // `need_context_rows` and not the last band), decode those intervals in
    // parallel, and render the band's iMCU rows in parallel!
    let mut prev_above_blocks: Option<Vec<JBLOCK>> = None;
    let mut band_rgb = vec![0u8; band_imcus * ctx.lines_per_imcu * ctx.row_bytes];
    let mut emitted_rows = 0u32;

    // Precompute MCU start offset of each iMCU row.
    let mut imcu_mcu_start = Vec::with_capacity(total_imcu + 1);
    let mut mcu_acc = 0u64;
    for r in 0..total_imcu {
        imcu_mcu_start.push(mcu_acc);
        mcu_acc += (ctx.mcu_rows_in_imcu(r as JDIMENSION) * mcus_per_row) as u64;
    }
    imcu_mcu_start.push(mcu_acc);

    let mut band_start = 0usize;
    while band_start < total_imcu {
        let band_end = (band_start + band_imcus).min(total_imcu);
        let band_count = band_end - band_start;
        let need_below_row = ctx.need_context_rows && band_end < total_imcu;
        let decode_end_imcu = band_end + usize::from(need_below_row);

        let mcu_lo = imcu_mcu_start[band_start];
        let mcu_hi = imcu_mcu_start[decode_end_imcu];
        let iv_lo = (mcu_lo / restart_interval as u64) as usize;
        let iv_hi = (mcu_hi.div_ceil(restart_interval as u64) as usize).min(index.intervals.len());

        // Allocate cropped DCT blocks for `band_start..decode_end_imcu`.
        let mut imcu_block_offsets = Vec::with_capacity(decode_end_imcu - band_start + 1);
        let mut total_blocks = 0usize;
        for r in band_start..decode_end_imcu {
            imcu_block_offsets.push(total_blocks);
            total_blocks += ctx.mcu_rows_in_imcu(r as JDIMENSION) * cropped_cols * blocks_in_mcu;
        }
        imcu_block_offsets.push(total_blocks);

        // Decode intervals `iv_lo..iv_hi` in parallel. Each worker decodes its
        // disjoint subset of restart intervals into a small per-worker vector of
        // `(imcu_row, yoffset, col_idx, blocks)`, then scatters into `band_blocks`.
        // (Actually: scatter per-interval MCU blocks cleanly by range!)
        let iv_count = iv_hi - iv_lo;
        let huff_threads = worker_count.min(iv_count).max(1);
        let mut iv_chunks: Vec<(usize, usize)> = Vec::with_capacity(huff_threads);
        let mut p = iv_lo;
        for t in 0..huff_threads {
            let take = (iv_hi - p).div_ceil(huff_threads - t);
            iv_chunks.push((p, p + take));
            p += take;
        }

        let mut band_blocks = vec![[0 as JCOEF; DCTSIZE2]; total_blocks];
        let mut worker_results: Vec<GeneralDriResult> = (0..huff_threads).map(|_| None).collect();
        let imcu_offsets_ref = &imcu_block_offsets;

        let mut spawn_failed = false;
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(huff_threads);
            for &(c_lo, c_hi) in &iv_chunks {
                let spawned = spawn_scoped_worker(scope, move || -> GeneralDriResult {
                    let est_mcus = (c_hi - c_lo) * restart_interval;
                    let mut dst_offs = Vec::with_capacity(est_mcus);
                    let mut flat_blocks = Vec::with_capacity(est_mcus * blocks_in_mcu);
                    for (iv_idx, &iv) in index.intervals.iter().enumerate().take(c_hi).skip(c_lo) {
                        let iv_mcu_start = (iv_idx as u64) * (restart_interval as u64);
                        let iv_mcu_end =
                            ((iv_idx as u64 + 1) * (restart_interval as u64)).min(total_mcus);
                        let mut br = IntervalBitReader::new(&data[iv.start..iv.end_after_marker]);
                        let mut last_dc = [0i32; MAX_COMPS_IN_SCAN];

                        for mcu_idx in iv_mcu_start..iv_mcu_end {
                            if mcu_idx < mcu_lo || mcu_idx >= mcu_hi {
                                if !br.decode_mcu(tables, &mut last_dc, None) {
                                    return None;
                                }
                                continue;
                            }
                            let mcu_row = (mcu_idx / mcus_per_row as u64) as usize;
                            let mcu_col = (mcu_idx % mcus_per_row as u64) as usize;
                            let needed = mcu_col >= first_col && mcu_col <= last_col;
                            if !needed {
                                if !br.decode_mcu(tables, &mut last_dc, None) {
                                    return None;
                                }
                                continue;
                            }
                            let start = flat_blocks.len();
                            flat_blocks.resize(start + blocks_in_mcu, [0; DCTSIZE2]);
                            if !br.decode_mcu(
                                tables,
                                &mut last_dc,
                                Some(&mut flat_blocks[start..start + blocks_in_mcu]),
                            ) {
                                return None;
                            }
                            let (imcu_row, yoffset) = if ctx.comps_in_scan > 1 {
                                (mcu_row, 0)
                            } else {
                                (
                                    mcu_row / ctx.mcu_rows_per_full_imcu,
                                    mcu_row % ctx.mcu_rows_per_full_imcu,
                                )
                            };
                            let rel_imcu = imcu_row - band_start;
                            let dst_block_off = imcu_offsets_ref[rel_imcu]
                                + (yoffset * cropped_cols + (mcu_col - first_col)) * blocks_in_mcu;
                            dst_offs.push(dst_block_off);
                        }
                        if !br.finished_cleanly(iv.end_marker, iv.end - iv.start) {
                            return None;
                        }
                    }
                    Some((dst_offs, flat_blocks))
                });
                if let Ok(handle) = spawned {
                    handles.push(handle);
                } else {
                    spawn_failed = true;
                    break;
                }
            }
            for (slot, h) in worker_results.iter_mut().zip(handles) {
                *slot = h.join().unwrap_or(None);
            }
        });
        if spawn_failed {
            return ParallelOutcome::ThreadSpawn;
        }

        for res in worker_results {
            let Some((dst_offs, flat_blocks)) = res else {
                if emitted_rows == 0 {
                    return ParallelOutcome::Fallback;
                }
                // `cinfo` is still positioned at scanline 0: advance it cleanly
                // to `emitted_rows` so single-threaded decoding handles the rest.
                if let Err(err) = jpeg_skip_scanlines(cinfo, emitted_rows) {
                    return ParallelOutcome::DecodeError(err);
                }
                return ParallelOutcome::Done(emitted_rows);
            };
            for (i, dst_off) in dst_offs.into_iter().enumerate() {
                let src_off = i * blocks_in_mcu;
                band_blocks[dst_off..dst_off + blocks_in_mcu]
                    .copy_from_slice(&flat_blocks[src_off..src_off + blocks_in_mcu]);
            }
        }

        // Now render `band_start..band_end` in parallel across workers!
        let render_threads = worker_count.min(band_count).max(1);
        let total_band_rows = (band_count * ctx.lines_per_imcu)
            .min((ctx.output_height as usize) - (band_start * ctx.lines_per_imcu));

        let mut chunk_specs = Vec::with_capacity(render_threads);
        let mut r_pos = 0usize;
        let mut row_pos = 0usize;
        for t in 0..render_threads {
            let take = (band_count - r_pos).div_ceil(render_threads - t);
            let rows_here = (take * ctx.lines_per_imcu).min(total_band_rows - row_pos);
            let chunk_start_imcu = band_start + r_pos;
            let chunk_end_imcu = chunk_start_imcu + take;

            let above = if !ctx.need_context_rows || chunk_start_imcu == 0 {
                AboveContext::TopOfImage
            } else if r_pos == 0 {
                AboveContext::Blocks(prev_above_blocks.clone().unwrap_or_default())
            } else {
                let mut v = Vec::new();
                ctx.extract_context_blocks(
                    &band_blocks[imcu_block_offsets[r_pos - 1]..imcu_block_offsets[r_pos]],
                    (chunk_start_imcu - 1) as JDIMENSION,
                    true,
                    &mut v,
                );
                AboveContext::Blocks(v)
            };

            let below = if !ctx.need_context_rows || chunk_end_imcu == total_imcu {
                BelowContext::BottomOfImage
            } else {
                let below_rel = r_pos + take;
                let mut v = Vec::new();
                ctx.extract_context_blocks(
                    &band_blocks[imcu_block_offsets[below_rel]..imcu_block_offsets[below_rel + 1]],
                    chunk_end_imcu as JDIMENSION,
                    false,
                    &mut v,
                );
                BelowContext::Blocks(v)
            };

            chunk_specs.push((r_pos, take, chunk_start_imcu, rows_here, above, below));
            r_pos += take;
            row_pos += rows_here;
        }

        if ctx.need_context_rows && band_end < total_imcu {
            let mut next_above = Vec::new();
            ctx.extract_context_blocks(
                &band_blocks[imcu_block_offsets[band_count - 1]..imcu_block_offsets[band_count]],
                (band_end - 1) as JDIMENSION,
                true,
                &mut next_above,
            );
            prev_above_blocks = Some(next_above);
        }

        let mut out_slices: Vec<&mut [u8]> = Vec::with_capacity(render_threads);
        let mut rest = &mut band_rgb[..total_band_rows * ctx.row_bytes];
        for &(_, _, _, rows_here, _, _) in &chunk_specs {
            let (head, tail) = rest.split_at_mut(rows_here * ctx.row_bytes);
            out_slices.push(head);
            rest = tail;
        }

        let blocks_ref = &band_blocks;
        let offsets_ref = &imcu_block_offsets;
        let mut spawn_failed = false;
        std::thread::scope(|scope| {
            for ((rel_start, take, chunk_start_imcu, _, above, below), out_slice) in
                chunk_specs.iter().zip(out_slices)
            {
                if spawn_scoped_worker(scope, move || {
                    let mut worker = WorkerRenderState::new(ctx);
                    let local_base = offsets_ref[*rel_start];
                    let local_offsets: Vec<usize> = offsets_ref[*rel_start..=*rel_start + *take]
                        .iter()
                        .map(|&o| o - local_base)
                        .collect();
                    let local_blocks = &blocks_ref[local_base..offsets_ref[*rel_start + *take]];
                    worker.render_onepass_strip(
                        ctx,
                        local_blocks,
                        &local_offsets,
                        *chunk_start_imcu as JDIMENSION,
                        *take,
                        above,
                        below,
                        out_slice,
                    );
                })
                .is_err()
                {
                    spawn_failed = true;
                    break;
                }
            }
        });
        if spawn_failed {
            return ParallelOutcome::ThreadSpawn;
        }

        let base_y = (band_start * ctx.lines_per_imcu) as u32;
        for r in 0..total_band_rows {
            let off = r * ctx.row_bytes;
            if let Err(err) = sink(base_y + r as u32, &band_rgb[off..off + ctx.row_bytes]) {
                return ParallelOutcome::SinkError(err);
            }
        }
        emitted_rows += total_band_rows as u32;
        band_start = band_end;
    }

    cinfo.src_mut().next_input_byte = index.eoi_marker_pos;
    cinfo.src_mut().bytes_in_buffer = data.len() - index.eoi_marker_pos;
    cinfo.unread_marker = 0;
    finish_cinfo_state(
        cinfo,
        ctx,
        ctx.total_imcu_rows,
        ctx.output_height,
        None,
        false,
    );
    ParallelOutcome::Done(emitted_rows)
}

// ============================================================================
// Path 2A: Baseline non-DRI pipelined entropy + parallel post-entropy
// ============================================================================

/// Reusable strip slot passed between the entropy producer (calling thread),
/// parallel post-entropy workers, and the ordered row emitter (calling thread).
struct PipelineSlot {
    strip_id: usize,
    strip_start: JDIMENSION,
    count: usize,
    blocks: Vec<JBLOCK>,
    imcu_block_offsets: Vec<usize>,
    above: AboveContext,
    below: BelowContext,
    rgb_out: Vec<u8>,
    rows_written: usize,
    saved_tail: Option<Vec<SampleArray>>,
}

struct PipelineQueues {
    work: VecDeque<PipelineSlot>,
    completed: BTreeMap<usize, PipelineSlot>,
    closed: bool,
    cancelled: bool,
}

/// Attempts to decode one MCU using only the fast register-resident path of
/// `IntervalBitReader`. Returns `false` (leaving `br` and `last_dc` untouched
/// and `out_blocks` zeroed) if a marker or bad code is encountered.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "hot Huffman fast MCU decode matching jdhuff::decode_mcu_fast"
)]
fn try_decode_mcu_fast(
    br: &mut IntervalBitReader<'_>,
    tables: &HuffWorkerTables,
    last_dc: &mut [i32; MAX_COMPS_IN_SCAN],
    mut out_blocks: Option<&mut [JBLOCK]>,
) -> bool {
    let blocks_in_mcu = tables.blocks_in_mcu;
    if br.unread_marker != 0
        || br.bytes.len().saturating_sub(br.pos) < HUFF_FAST_BUFSIZE * blocks_in_mcu
    {
        return false;
    }
    let saved_pos = br.pos;
    let saved_buf = br.get_buffer;
    let saved_bits = br.bits_left;
    let mut state_dc = *last_dc;

    for blkn in 0..blocks_in_mcu {
        let dctbl = tables.dc_derived[tables.dc_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
            .as_ref()
            .expect("DC table derived");
        let actbl = tables.ac_derived[tables.ac_cur_tbls[blkn] & (NUM_HUFF_TBLS - 1)]
            .as_ref()
            .expect("AC table derived");

        let mut s = br.decode_fast(dctbl);
        if s != 0 {
            br.fill_fast();
            br.bits_left -= s;
            let r = ((br.get_buffer >> br.bits_left) as i32) & ((1 << s) - 1);
            s = HUFF_EXTEND(r, s);
        }
        if tables.dc_needed[blkn] {
            let ci = tables.mcu_membership[blkn] & 3;
            s = s.wrapping_add(state_dc[ci]);
            state_dc[ci] = s;
            if let Some(blocks) = out_blocks.as_deref_mut() {
                blocks[blkn][0] = s as JCOEF;
            }
        }
        if tables.ac_needed[blkn]
            && let Some(blocks) = out_blocks.as_deref_mut()
        {
            let block = &mut blocks[blkn];
            let mut k: usize = 1;
            while k < DCTSIZE2 {
                let mut sym = br.decode_fast(actbl);
                let r = ((sym >> 4) & 15) as usize;
                sym &= 15;
                if sym != 0 {
                    k += r;
                    br.fill_fast();
                    br.bits_left -= sym;
                    let bits = ((br.get_buffer >> br.bits_left) as i32) & ((1 << sym) - 1);
                    sym = HUFF_EXTEND(bits, sym);
                    block[(jpeg_natural_order[k] & 63) as usize] = sym as JCOEF;
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        } else {
            let mut k: usize = 1;
            while k < DCTSIZE2 {
                let mut sym = br.decode_fast(actbl);
                let r = ((sym >> 4) & 15) as usize;
                sym &= 15;
                if sym != 0 {
                    k += r;
                    br.fill_fast();
                    br.bits_left -= sym;
                } else {
                    if r != 15 {
                        break;
                    }
                    k += 15;
                }
                k += 1;
            }
        }
    }

    if br.bad_stream || br.unread_marker != 0 {
        br.pos = saved_pos;
        br.get_buffer = saved_buf;
        br.bits_left = saved_bits;
        br.unread_marker = 0;
        br.bad_stream = false;
        if let Some(blocks) = out_blocks {
            blocks[..blocks_in_mcu].fill([0; DCTSIZE2]);
        }
        return false;
    }
    *last_dc = state_dc;
    true
}

/// Entropy-decodes one iMCU row directly into `dst_blocks` (keeping only MCU
/// columns in `first_iMCU_col..=last_iMCU_col`).
#[expect(
    clippy::too_many_lines,
    reason = "fast batch loop with libjpeg fallback"
)]
fn entropy_decode_imcu_row(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    fast_tables: Option<&HuffWorkerTables>,
    imcu_row: JDIMENSION,
    dst_blocks: &mut Vec<JBLOCK>,
) -> Result<bool, ErrorExit> {
    let first_col = ctx.master.pub_.first_iMCU_col;
    let last_col = ctx.master.pub_.last_iMCU_col;
    let mcus_per_row = ctx.mcus_per_row;
    let blocks_in_mcu = ctx.blocks_in_mcu;
    let mcu_rows = ctx.mcu_rows_in_imcu(imcu_row);

    let start_len = dst_blocks.len();
    let row_blocks = mcu_rows * ctx.cropped_mcu_cols * blocks_in_mcu;
    dst_blocks.resize(start_len + row_blocks, [0; DCTSIZE2]);

    let mut write_pos = start_len;
    let mut resume_yoffset = 0usize;
    let mut resume_col: JDIMENSION = 0;
    let mut fast_done = false;

    // Register-resident fast batch loop when decoding sequential non-DRI
    // Huffman from a memory slice with enough bytes ahead (avoids per-MCU
    // `Option::take`, state load/save, and stack dummy arrays).
    if cinfo.restart_interval == 0
        && cinfo.unread_marker == 0
        && !cinfo.entropy().insufficient_data
        && let Some(tables) = fast_tables
        && let crate::jpeglib::InputBuffer::Borrowed(slice) = cinfo.src().buffer
    {
        let start_pos = cinfo.src().next_input_byte;
        let bytes_avail = cinfo.src().bytes_in_buffer;
        if start_pos + bytes_avail <= slice.len()
            && let Some(jpeg_entropy_decoder_impl::huff_entropy_decoder(huff)) =
                cinfo.entropy.as_deref_mut()
        {
            let mut br = IntervalBitReader {
                bytes: &slice[..start_pos + bytes_avail],
                pos: start_pos,
                get_buffer: huff.bitstate.get_buffer,
                bits_left: huff.bitstate.bits_left,
                unread_marker: 0,
                bad_stream: false,
            };
            let mut last_dc = huff.saved.last_dc_val;
            let mut hit_slow = false;

            'outer: for yoffset in 0..mcu_rows {
                for mcu_col in 0..mcus_per_row {
                    let ok = if mcu_col >= first_col && mcu_col <= last_col {
                        let ok = try_decode_mcu_fast(
                            &mut br,
                            tables,
                            &mut last_dc,
                            Some(&mut dst_blocks[write_pos..write_pos + blocks_in_mcu]),
                        );
                        if ok {
                            write_pos += blocks_in_mcu;
                        }
                        ok
                    } else {
                        try_decode_mcu_fast(&mut br, tables, &mut last_dc, None)
                    };
                    if !ok {
                        resume_yoffset = yoffset;
                        resume_col = mcu_col;
                        hit_slow = true;
                        break 'outer;
                    }
                }
            }

            let consumed = br.pos - start_pos;
            huff.bitstate.get_buffer = br.get_buffer;
            huff.bitstate.bits_left = br.bits_left;
            huff.saved.last_dc_val = last_dc;
            cinfo.src_mut().next_input_byte = br.pos;
            cinfo.src_mut().bytes_in_buffer -= consumed;
            cinfo.master_mut().pub_.last_good_iMCU_row = imcu_row;
            fast_done = !hit_slow;
        }
    }

    if !fast_done {
        let decode_mcu = cinfo.entropy().decode_mcu.expect("decode_mcu is NULL");
        let mut marked_good = false;
        let mut dummy_blocks = [[0 as JCOEF; DCTSIZE2]; D_MAX_BLOCKS_IN_MCU];

        for yoffset in resume_yoffset..mcu_rows {
            let col_start = if yoffset == resume_yoffset {
                resume_col
            } else {
                0
            };
            for mcu_col in col_start..mcus_per_row {
                if !marked_good && !cinfo.entropy().insufficient_data {
                    cinfo.master_mut().pub_.last_good_iMCU_row = imcu_row;
                    marked_good = true;
                }
                if mcu_col >= first_col && mcu_col <= last_col {
                    let slice = &mut dst_blocks[write_pos..write_pos + blocks_in_mcu];
                    let mut refs: [&mut JBLOCK; D_MAX_BLOCKS_IN_MCU] = dummy_blocks.each_mut();
                    for (slot, blk) in refs.iter_mut().zip(slice.iter_mut()) {
                        *slot = blk;
                    }
                    if !decode_mcu(cinfo, Some(&mut refs[..blocks_in_mcu]))? {
                        return Ok(false);
                    }
                    write_pos += blocks_in_mcu;
                } else if !decode_mcu(cinfo, None)? {
                    return Ok(false);
                }
            }
        }
    }

    cinfo.input_iMCU_row += 1;
    cinfo.output_iMCU_row += 1;
    if cinfo.input_iMCU_row < ctx.total_imcu_rows {
        let mut coef = cinfo.coef.take().expect("cinfo->coef is NULL");
        start_iMCU_row(cinfo, &mut coef);
        cinfo.coef = Some(coef);
    }
    Ok(true)
}

/// Emits one completed pipeline slot's rows in order to `sink`.
fn emit_pipeline_slot<E>(
    slot: &mut PipelineSlot,
    ctx: &RenderContext,
    emitted_total: &mut u32,
    final_saved_tail: &mut Option<Vec<SampleArray>>,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> Result<(), E> {
    let base_y = slot.strip_start * u32::try_from(ctx.lines_per_imcu).unwrap_or(1);
    for r in 0..slot.rows_written {
        let off = r * ctx.row_bytes;
        sink(
            base_y + u32::try_from(r).unwrap_or(0),
            &slot.rgb_out[off..off + ctx.row_bytes],
        )?;
    }
    *emitted_total += u32::try_from(slot.rows_written).unwrap_or(0);
    if let Some(tail) = slot.saved_tail.take() {
        *final_saved_tail = Some(tail);
    }
    Ok(())
}

/// Runs Path 2A: pipelined entropy decoding on the calling thread overlapped
/// with parallel IDCT + upsampling + color conversion on `worker_count` threads.
#[expect(
    clippy::cast_possible_truncation,
    clippy::too_many_lines,
    reason = "pipelined producer/worker/emitter loop"
)]
fn run_pipelined_onepass<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    threads: usize,
    max_working_bytes: usize,
    wanted: u32,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> ParallelOutcome<E> {
    // 1. Drain any partial iMCU row to reach a clean boundary.
    let drained = match drain_to_imcu_boundary(cinfo, ctx, wanted, sink) {
        Ok(Ok(n)) => n,
        Ok(Err(err)) => return ParallelOutcome::SinkError(err),
        Err(err) => return ParallelOutcome::DecodeError(err),
    };
    let remaining_wanted = wanted - drained;
    if remaining_wanted == 0 {
        return ParallelOutcome::Done(drained);
    }

    // 2. Determine the exact iMCU row range `[start_imcu .. end_imcu]` to process
    // in parallel, plus any postponed context row group from `main_ptr`.
    let resuming_postponed = ctx.need_context_rows
        && cinfo
            .main
            .as_deref()
            .expect("cinfo->main is NULL")
            .iMCU_row_ctr
            > 0;
    let initial_postponed = if resuming_postponed {
        Some(extract_main_context(cinfo, ctx))
    } else {
        None
    };

    let start_imcu = if ctx.need_context_rows {
        cinfo
            .main
            .as_deref()
            .expect("cinfo->main is NULL")
            .iMCU_row_ctr
    } else {
        cinfo.output_iMCU_row
    };
    let start_scanline = cinfo.output_scanline;
    let target_scanline = (start_scanline + remaining_wanted).min(ctx.output_height);
    let reaches_bottom = target_scanline >= ctx.output_height;

    let end_imcu = if reaches_bottom {
        ctx.total_imcu_rows
    } else {
        // Compute whole iMCU rows whose emitted scanlines stay <= target_scanline.
        let imcu = target_scanline / (ctx.lines_per_imcu as JDIMENSION);
        imcu.min(ctx.total_imcu_rows)
    };
    let imcu_count = end_imcu.saturating_sub(start_imcu) as usize;
    if imcu_count < MIN_PARALLEL_IMCU_ROWS as usize {
        return if drained > 0 {
            ParallelOutcome::Done(drained)
        } else {
            ParallelOutcome::Fallback
        };
    }

    // 3. Size strips and slot pool cleanly within `max_working_bytes`.
    // One entropy thread saturates at most ~4 SIMD post-entropy workers;
    // capping workers here avoids lock contention and per-thread malloc arenas.
    let bytes_per_imcu =
        ctx.mcu_rows_per_full_imcu * ctx.cropped_mcu_cols * ctx.blocks_in_mcu * size_of::<JBLOCK>()
            + ctx.lines_per_imcu * ctx.row_bytes;
    let worker_count = (threads - 1).clamp(1, 4);
    let strip_imcus = if imcu_count >= worker_count * 8 {
        4usize
    } else if imcu_count >= worker_count * 4 {
        2usize
    } else {
        1usize
    };
    let max_slots =
        (max_working_bytes / (bytes_per_imcu * strip_imcus).max(1)).clamp(0, worker_count + 2);
    if max_slots < 2 {
        return if drained > 0 {
            ParallelOutcome::Done(drained)
        } else {
            ParallelOutcome::Fallback
        };
    }
    let num_slots = max_slots.min(imcu_count.div_ceil(strip_imcus) + 1).max(2);
    let fast_tables = if cinfo.restart_interval == 0 {
        HuffWorkerTables::from_cinfo(cinfo)
    } else {
        None
    };

    let mut free_pool: Vec<PipelineSlot> = (0..num_slots)
        .map(|_| PipelineSlot {
            strip_id: 0,
            strip_start: 0,
            count: 0,
            blocks: Vec::new(),
            imcu_block_offsets: Vec::with_capacity(strip_imcus + 1),
            above: AboveContext::TopOfImage,
            below: BelowContext::BottomOfImage,
            rgb_out: vec![0u8; strip_imcus * ctx.lines_per_imcu * ctx.row_bytes],
            rows_written: 0,
            saved_tail: None,
        })
        .collect();

    let state = Mutex::new(PipelineQueues {
        work: VecDeque::new(),
        completed: BTreeMap::new(),
        closed: false,
        cancelled: false,
    });
    let work_cv = Condvar::new();
    let done_cv = Condvar::new();

    let mut emitted_total = drained;
    let mut final_saved_tail: Option<Vec<SampleArray>> = None;
    let mut outcome_err: Option<ParallelOutcome<E>> = None;

    // Track postponed row group emission when resuming from `skip_rows` with
    // `need_context_rows == true`.
    let mut pending_postponed = initial_postponed;
    let mut prev_above_context = if let Some((_, ref rg_m1)) = pending_postponed {
        AboveContext::Samples(rg_m1.clone())
    } else {
        AboveContext::TopOfImage
    };

    let mut next_imcu = start_imcu;
    let mut next_strip_id = 0usize;
    let mut next_emit_id = 0usize;
    let mut dispatched_strips = 0usize;
    // When `need_context_rows == true`, we hold the previous strip for 1 iMCU
    // row so we can attach the first chroma block-row of the next strip as its
    // `BelowContext::Blocks`.
    let mut held_strip: Option<PipelineSlot> = None;

    std::thread::scope(|scope| {
        let state_ref = &state;
        let work_cv_ref = &work_cv;
        let done_cv_ref = &done_cv;

        let mut spawn_failed = false;
        for _ in 0..worker_count {
            if spawn_scoped_worker(scope, move || {
                let mut worker = WorkerRenderState::new(ctx);
                loop {
                    let mut slot = {
                        let mut guard = state_ref.lock().unwrap();
                        loop {
                            if guard.cancelled {
                                return;
                            }
                            if let Some(s) = guard.work.pop_front() {
                                break s;
                            }
                            if guard.closed {
                                return;
                            }
                            guard = work_cv_ref.wait(guard).unwrap();
                        }
                    };

                    let needed_bytes = slot.count * ctx.lines_per_imcu * ctx.row_bytes;
                    if slot.rgb_out.len() < needed_bytes {
                        slot.rgb_out.resize(needed_bytes, 0);
                    }
                    let (written, saved_tail) = worker.render_onepass_strip(
                        ctx,
                        &slot.blocks,
                        &slot.imcu_block_offsets,
                        slot.strip_start,
                        slot.count,
                        &slot.above,
                        &slot.below,
                        &mut slot.rgb_out[..needed_bytes],
                    );
                    slot.rows_written = written;
                    slot.saved_tail = saved_tail;

                    let mut guard = state_ref.lock().unwrap();
                    if guard.cancelled {
                        return;
                    }
                    guard.completed.insert(slot.strip_id, slot);
                    done_cv_ref.notify_one();
                }
            })
            .is_err()
            {
                spawn_failed = true;
                break;
            }
        }
        if spawn_failed {
            let mut guard = state.lock().unwrap();
            guard.cancelled = true;
            guard.closed = true;
            work_cv.notify_all();
            outcome_err = Some(ParallelOutcome::ThreadSpawn);
            return;
        }

        // Main producer + ordered-emitter loop on the calling thread.
        loop {
            // 1. Non-blocking drain of any completed strips ready in order.
            loop {
                let ready = {
                    let mut guard = state.lock().unwrap();
                    guard.completed.remove(&next_emit_id)
                };
                if let Some(mut slot) = ready {
                    if let Err(err) = emit_pipeline_slot(
                        &mut slot,
                        ctx,
                        &mut emitted_total,
                        &mut final_saved_tail,
                        sink,
                    ) {
                        let mut guard = state.lock().unwrap();
                        guard.cancelled = true;
                        work_cv.notify_all();
                        outcome_err = Some(ParallelOutcome::SinkError(err));
                        break;
                    }
                    next_emit_id += 1;
                    free_pool.push(slot);
                } else {
                    break;
                }
            }
            if outcome_err.is_some() {
                break;
            }

            // 2. Produce the next strip if work remains and a slot is free.
            if next_imcu < end_imcu
                && let Some(mut slot) = free_pool.pop()
            {
                let count = ((end_imcu - next_imcu) as usize).min(strip_imcus);
                slot.strip_id = next_strip_id;
                slot.strip_start = next_imcu;
                slot.count = count;
                slot.blocks.clear();
                slot.imcu_block_offsets.clear();
                slot.above = prev_above_context.clone();
                slot.rows_written = 0;
                slot.saved_tail = None;

                let mut decode_err = None;
                for i in 0..count {
                    let imcu_row = next_imcu + i as JDIMENSION;
                    slot.imcu_block_offsets.push(slot.blocks.len());
                    match entropy_decode_imcu_row(
                        cinfo,
                        ctx,
                        fast_tables.as_ref(),
                        imcu_row,
                        &mut slot.blocks,
                    ) {
                        Ok(true) => {}
                        Ok(false) => {
                            decode_err = Some(ErrorExit);
                            break;
                        }
                        Err(e) => {
                            decode_err = Some(e);
                            break;
                        }
                    }
                    // On the very first iMCU row of the first strip: if we
                    // resumed from `CTX_POSTPONED_ROW`, emit that 1 postponed
                    // row group right now before any strip rows!
                    if i == 0
                        && let Some((rg_m2, rg_m1)) = pending_postponed.take()
                    {
                        let mut helper = WorkerRenderState::new(ctx);
                        WorkerRenderState::idct_onepass_imcu_row(
                            &helper.cinfo,
                            ctx,
                            &slot.blocks,
                            imcu_row,
                            &mut helper.planes_cur,
                            &ctx.rgroup,
                        );
                        match emit_postponed_rowgroup(
                            &mut helper.cinfo,
                            &mut helper.spare_row,
                            ctx,
                            &rg_m2,
                            &rg_m1,
                            &helper.planes_cur,
                            imcu_row,
                            start_scanline,
                            sink,
                        ) {
                            Ok(n) => emitted_total += n,
                            Err(err) => {
                                let mut guard = state.lock().unwrap();
                                guard.cancelled = true;
                                work_cv.notify_all();
                                outcome_err = Some(ParallelOutcome::SinkError(err));
                                break;
                            }
                        }
                    }
                    // If we were holding the previous strip waiting for row 0
                    // of this strip as its `below` context, attach and dispatch!
                    if i == 0
                        && let Some(mut prev) = held_strip.take()
                    {
                        let mut below_blks = Vec::new();
                        ctx.extract_context_blocks(&slot.blocks, imcu_row, false, &mut below_blks);
                        prev.below = BelowContext::Blocks(below_blks);
                        let mut guard = state.lock().unwrap();
                        guard.work.push_back(prev);
                        work_cv.notify_one();
                        dispatched_strips += 1;
                    }
                }
                if outcome_err.is_some() {
                    break;
                }
                if let Some(err) = decode_err {
                    let mut guard = state.lock().unwrap();
                    guard.cancelled = true;
                    work_cv.notify_all();
                    outcome_err = Some(ParallelOutcome::DecodeError(err));
                    break;
                }
                slot.imcu_block_offsets.push(slot.blocks.len());
                next_imcu += count as JDIMENSION;
                next_strip_id += 1;

                if ctx.need_context_rows {
                    let mut next_above = Vec::new();
                    let last_idx = count - 1;
                    ctx.extract_context_blocks(
                        &slot.blocks
                            [slot.imcu_block_offsets[last_idx]..slot.imcu_block_offsets[count]],
                        next_imcu - 1,
                        true,
                        &mut next_above,
                    );
                    prev_above_context = AboveContext::Blocks(next_above);

                    if next_imcu == end_imcu {
                        slot.below = if reaches_bottom {
                            BelowContext::BottomOfImage
                        } else {
                            BelowContext::PostponeLastRowGroup
                        };
                        let mut guard = state.lock().unwrap();
                        guard.work.push_back(slot);
                        work_cv.notify_one();
                        dispatched_strips += 1;
                    } else {
                        held_strip = Some(slot);
                    }
                } else {
                    slot.below = BelowContext::BottomOfImage;
                    let mut guard = state.lock().unwrap();
                    guard.work.push_back(slot);
                    work_cv.notify_one();
                    dispatched_strips += 1;
                }
                continue;
            }

            // 3. Signal workers if production is finished.
            if next_imcu >= end_imcu {
                let mut guard = state.lock().unwrap();
                if !guard.closed {
                    guard.closed = true;
                    work_cv.notify_all();
                }
                if next_emit_id >= dispatched_strips {
                    break;
                }
            }

            // 4. Wait for `next_emit_id` to complete.
            let mut slot = {
                let mut guard = state.lock().unwrap();
                loop {
                    if let Some(s) = guard.completed.remove(&next_emit_id) {
                        break s;
                    }
                    guard = done_cv.wait(guard).unwrap();
                }
            };
            if let Err(err) = emit_pipeline_slot(
                &mut slot,
                ctx,
                &mut emitted_total,
                &mut final_saved_tail,
                sink,
            ) {
                let mut guard = state.lock().unwrap();
                guard.cancelled = true;
                work_cv.notify_all();
                outcome_err = Some(ParallelOutcome::SinkError(err));
                break;
            }
            next_emit_id += 1;
            free_pool.push(slot);
        }

        // Ensure workers exit cleanly before scope drops.
        let mut guard = state.lock().unwrap();
        guard.closed = true;
        work_cv.notify_all();
    });

    if let Some(err) = outcome_err {
        return err;
    }

    let new_scanline = start_scanline + (emitted_total - drained);
    finish_cinfo_state(cinfo, ctx, end_imcu, new_scanline, final_saved_tail, false);
    ParallelOutcome::Done(emitted_total)
}

// ============================================================================
// Path 2B: Progressive and multi-scan parallel decode
// ============================================================================

/// Runs Path 2B: parallel IDCT (+ block smoothing when enabled) + upsampling +
/// color conversion directly from `cinfo.mem().virt_barray_list`.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::too_many_lines,
    reason = "band-parallel progressive/multi-scan driver"
)]
fn run_multipass_parallel<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    ctx: &RenderContext,
    threads: usize,
    max_working_bytes: usize,
    wanted: u32,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> ParallelOutcome<E> {
    // 1. Drain any partial iMCU row to reach a clean boundary.
    let drained = match drain_to_imcu_boundary(cinfo, ctx, wanted, sink) {
        Ok(Ok(n)) => n,
        Ok(Err(err)) => return ParallelOutcome::SinkError(err),
        Err(err) => return ParallelOutcome::DecodeError(err),
    };
    let remaining_wanted = wanted - drained;
    if remaining_wanted == 0 {
        return ParallelOutcome::Done(drained);
    }

    let resuming_postponed = ctx.need_context_rows
        && cinfo
            .main
            .as_deref()
            .expect("cinfo->main is NULL")
            .iMCU_row_ctr
            > 0;
    let initial_postponed = if resuming_postponed {
        Some(extract_main_context(cinfo, ctx))
    } else {
        None
    };

    let start_imcu = if ctx.need_context_rows {
        cinfo
            .main
            .as_deref()
            .expect("cinfo->main is NULL")
            .iMCU_row_ctr
    } else {
        cinfo.output_iMCU_row
    };
    let start_scanline = cinfo.output_scanline;
    let target_scanline = (start_scanline + remaining_wanted).min(ctx.output_height);
    let reaches_bottom = target_scanline >= ctx.output_height;
    let end_imcu = if reaches_bottom {
        ctx.total_imcu_rows
    } else {
        (target_scanline / (ctx.lines_per_imcu as JDIMENSION)).min(ctx.total_imcu_rows)
    };
    let imcu_count = end_imcu.saturating_sub(start_imcu) as usize;
    if imcu_count < MIN_PARALLEL_IMCU_ROWS as usize {
        return if drained > 0 {
            ParallelOutcome::Done(drained)
        } else {
            ParallelOutcome::Fallback
        };
    }

    let whole_image = cinfo
        .coef
        .as_deref()
        .expect("cinfo->coef is NULL")
        .whole_image;
    let smooth_fn: fn(
        j_decompress_ptr<'_, '_>,
        &mut [JSAMPROWS_MUT<'_, '_>],
    ) -> Result<i32, ErrorExit> = decompress_smooth_data;
    let use_smooth = core::ptr::fn_addr_eq(cinfo.coef().decompress_data, smooth_fn);
    let coef_bits_latch = if use_smooth {
        cinfo
            .coef
            .as_deref()
            .expect("cinfo->coef is NULL")
            .coef_bits_latch
            .clone()
    } else {
        None
    };

    let mut emitted_total = drained;

    // If resuming from `CTX_POSTPONED_ROW`, emit that 1 postponed row group first.
    if let Some((rg_m2, rg_m1)) = initial_postponed {
        let arrays = &cinfo.mem().virt_barray_list;
        let mut helper = WorkerRenderState::new(ctx);
        WorkerRenderState::idct_multipass_imcu_row(
            &helper.cinfo,
            ctx,
            arrays,
            &whole_image,
            coef_bits_latch.as_deref(),
            start_imcu,
            &mut helper.planes_cur,
            &ctx.rgroup,
        );
        match emit_postponed_rowgroup(
            &mut helper.cinfo,
            &mut helper.spare_row,
            ctx,
            &rg_m2,
            &rg_m1,
            &helper.planes_cur,
            start_imcu,
            start_scanline,
            sink,
        ) {
            Ok(n) => emitted_total += n,
            Err(err) => return ParallelOutcome::SinkError(err),
        }
    }

    // Size the RGB band buffer cleanly within `max_working_bytes` to minimize
    // thread-scope barrier frequency while keeping peak memory bounded.
    let bytes_per_imcu_rgb = ctx.lines_per_imcu * ctx.row_bytes;
    let max_band_imcus = (max_working_bytes / bytes_per_imcu_rgb.max(1)).max(2);
    let band_imcus = max_band_imcus.min(imcu_count).max(2);
    let mut band_rgb = vec![0u8; band_imcus * bytes_per_imcu_rgb];

    let arrays = &cinfo.mem().virt_barray_list;
    let latch_ref = coef_bits_latch.as_deref();
    let mut final_saved_tail: Option<Vec<SampleArray>> = None;

    let mut band_start = start_imcu as usize;
    let end_imcu_usize = end_imcu as usize;

    while band_start < end_imcu_usize {
        let band_end = (band_start + band_imcus).min(end_imcu_usize);
        let count = band_end - band_start;
        let is_final_early = ctx.need_context_rows && band_end == end_imcu_usize && !reaches_bottom;
        let base_y = band_start * ctx.lines_per_imcu;
        let max_rows_this_band = if is_final_early {
            count * ctx.lines_per_imcu - (ctx.max_v_samp_factor as usize)
        } else {
            (count * ctx.lines_per_imcu).min((ctx.output_height as usize) - base_y)
        };

        let active_threads = threads.min(count).max(1);
        let mut ranges = Vec::with_capacity(active_threads);
        let mut r_pos = 0usize;
        let mut row_pos = 0usize;
        for t in 0..active_threads {
            let take = (count - r_pos).div_ceil(active_threads - t);
            let is_last_chunk = t + 1 == active_threads;
            let postpone_here = is_final_early && is_last_chunk;
            let rows_here = if postpone_here {
                take * ctx.lines_per_imcu - (ctx.max_v_samp_factor as usize)
            } else {
                (take * ctx.lines_per_imcu).min(max_rows_this_band - row_pos)
            };
            ranges.push((band_start + r_pos, take, postpone_here, rows_here));
            r_pos += take;
            row_pos += rows_here;
        }

        let mut slices: Vec<&mut [u8]> = Vec::with_capacity(active_threads);
        let mut rest = &mut band_rgb[..max_rows_this_band * ctx.row_bytes];
        for &(_, _, _, rows_here) in &ranges {
            let (head, tail) = rest.split_at_mut(rows_here * ctx.row_bytes);
            slices.push(head);
            rest = tail;
        }

        let mut spawn_failed = false;
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(active_threads);
            for (&(chunk_start, take, postpone_here, _), out_slice) in ranges.iter().zip(slices) {
                let spawned = spawn_scoped_worker(scope, move || {
                    let mut worker = WorkerRenderState::new(ctx);
                    worker.render_multipass_strip(
                        ctx,
                        arrays,
                        &whole_image,
                        latch_ref,
                        chunk_start as JDIMENSION,
                        take,
                        postpone_here,
                        out_slice,
                    )
                });
                if let Ok(handle) = spawned {
                    handles.push(handle);
                } else {
                    spawn_failed = true;
                    break;
                }
            }
            for h in handles {
                let (_, saved) = h.join().expect("progressive worker panicked");
                if saved.is_some() {
                    final_saved_tail = saved;
                }
            }
        });
        if spawn_failed {
            return ParallelOutcome::ThreadSpawn;
        }

        for r in 0..max_rows_this_band {
            let off = r * ctx.row_bytes;
            if let Err(err) = sink((base_y + r) as u32, &band_rgb[off..off + ctx.row_bytes]) {
                return ParallelOutcome::SinkError(err);
            }
        }
        emitted_total += max_rows_this_band as u32;
        band_start = band_end;
    }

    let new_scanline = start_scanline + (emitted_total - drained);
    finish_cinfo_state(cinfo, ctx, end_imcu, new_scanline, final_saved_tail, true);
    ParallelOutcome::Done(emitted_total)
}

// ============================================================================
// Top-level entry point called by `decode::Scanlines`
// ============================================================================

/// Streams up to `wanted` rows from `cinfo` in parallel when eligible, calling
/// `sink(row_index, row_bytes)` in strict sequential order.
///
/// Returns [`ParallelOutcome::Fallback`] if the image, mode, thread count or
/// memory ceiling should stay on the standard single-threaded decoder.
#[expect(clippy::cast_sign_loss, reason = "libjpeg nonnegative counts")]
pub(crate) fn stream_rows_parallel<E>(
    cinfo: j_decompress_ptr<'_, '_>,
    threads: usize,
    max_working_bytes: Option<usize>,
    sos_offset: Option<usize>,
    restart_index: &mut RestartScanState,
    wanted: u32,
    sink: &mut impl FnMut(u32, &[u8]) -> Result<(), E>,
) -> ParallelOutcome<E> {
    if threads <= 1 || wanted == 0 {
        return ParallelOutcome::Fallback;
    }
    if cinfo.global_state != DSTATE_SCANNING
        || cinfo.data_precision != BITS_IN_JSAMPLE
        || cinfo.raw_data_out
        || cinfo.quantize_colors
        || cinfo.master().pub_.lossless
        || cinfo.progress.is_some()
        || cinfo.arith_code
    {
        return ParallelOutcome::Fallback;
    }
    if u64::from(cinfo.output_width) * u64::from(wanted) < MIN_PARALLEL_PIXELS {
        return ParallelOutcome::Fallback;
    }

    let lines_per_imcu = (cinfo.min_DCT_scaled_size * cinfo.max_v_samp_factor) as u32;
    if lines_per_imcu == 0 || wanted / lines_per_imcu < MIN_PARALLEL_IMCU_ROWS {
        return ParallelOutcome::Fallback;
    }

    let budget = max_working_bytes.unwrap_or(DEFAULT_MAX_WORKING_BYTES);
    let ctx = RenderContext::from_cinfo(cinfo);

    // Path 2B: Progressive or multi-scan image with full coefficient arrays.
    if cinfo.coef().coef_arrays.is_some() {
        if cinfo.input_scan_number == cinfo.output_scan_number && cinfo.inputctl().pub_.eoi_reached
        {
            return run_multipass_parallel(cinfo, &ctx, threads, budget, wanted, sink);
        }
        return ParallelOutcome::Fallback;
    }

    // Single-pass sequential Huffman paths (Path 1 DRI, Path 2A Pipelined).
    if cinfo.progressive_mode || cinfo.inputctl().pub_.has_multiple_scans {
        return ParallelOutcome::Fallback;
    }

    // Path 1: Restart-interval (`DRI`) parallel decode.
    if cinfo.restart_interval > 0
        && cinfo.output_scanline == 0
        && wanted >= ctx.output_height
        && cinfo.unread_marker == 0
        && let Some(sos) = sos_offset
    {
        if matches!(restart_index, RestartScanState::Unscanned) {
            let total_mcus = u64::from(cinfo.MCUs_per_row) * u64::from(cinfo.MCU_rows_in_scan);
            let data = cinfo.src().buffer.bytes();
            *restart_index =
                match scan_restart_intervals(data, sos, total_mcus, cinfo.restart_interval) {
                    Some(index) => RestartScanState::Ready(index),
                    None => RestartScanState::Unavailable,
                };
        }
        if let RestartScanState::Ready(index) = restart_index.clone() {
            let outcome = if let crate::jpeglib::InputBuffer::Borrowed(slice) = cinfo.src().buffer {
                run_dri_parallel(cinfo, &ctx, slice, &index, threads, budget, wanted, sink)
            } else {
                ParallelOutcome::Fallback
            };
            if !matches!(outcome, ParallelOutcome::Fallback) {
                return outcome;
            }
        }
    }

    // Path 2A: Non-DRI (or DRI partial-crop / fallback) pipelined post-entropy.
    run_pipelined_onepass(cinfo, &ctx, threads, budget, wanted, sink)
}

#[cfg(test)]
mod thread_spawn_tests {
    use super::FAIL_SPAWN_AFTER;
    use crate::{Decoder, Error, OutputOptions, PixelFormat, StreamError};

    struct SpawnFailGuard;

    impl Drop for SpawnFailGuard {
        fn drop(&mut self) {
            FAIL_SPAWN_AFTER.with(|cell| cell.set(None));
        }
    }

    struct ZeroBitWriter<'a> {
        out: &'a mut Vec<u8>,
        buf: u32,
        bits: u8,
    }

    impl<'a> ZeroBitWriter<'a> {
        fn new(out: &'a mut Vec<u8>) -> Self {
            Self {
                out,
                buf: 0,
                bits: 0,
            }
        }

        fn write_bits(&mut self, value: u32, count: u8) {
            self.buf = (self.buf << count) | (value & ((1u32 << count) - 1));
            self.bits += count;
            while self.bits >= 8 {
                self.bits -= 8;
                let byte = ((self.buf >> self.bits) & 0xFF) as u8;
                self.out.push(byte);
                if byte == 0xFF {
                    self.out.push(0x00);
                }
            }
        }

        fn flush_ones(&mut self) {
            if self.bits > 0 {
                let pad = 8 - self.bits;
                self.write_bits((1u32 << pad) - 1, pad);
            }
        }
    }

    /// Minimal valid DHT: DC symbol 0 -> `0` (1 bit), AC EOB symbol 0x00 -> `0` (1 bit).
    fn write_minimal_tables(out: &mut Vec<u8>) {
        // DQT table 0: all 16s.
        out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, 0x00]);
        out.extend_from_slice(&[16u8; 64]);
        // DHT DC table 0: one 1-bit code for symbol 0.
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x00, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
        // DHT AC table 0: one 1-bit code for EOB (0x00).
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 20, 0x10, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
    }

    fn build_baseline(width: u16, height: u16, yuv420: bool, restart_interval: u16) -> Vec<u8> {
        let (h0, v0, blocks_per_mcu) = if yuv420 {
            (2u8, 2u8, 6usize)
        } else {
            (1, 1, 3)
        };
        let mcu_cols = usize::from(width).div_ceil(usize::from(h0) * 8);
        let mcu_rows = usize::from(height).div_ceil(usize::from(v0) * 8);
        let total_mcus = mcu_cols * mcu_rows;

        let mut out = vec![0xFF, 0xD8];
        write_minimal_tables(&mut out);
        // SOF0
        out.extend_from_slice(&[0xFF, 0xC0, 0x00, 17, 8]);
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&[3, 1, (h0 << 4) | v0, 0, 2, 0x11, 0, 3, 0x11, 0]);
        if restart_interval > 0 {
            out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
            out.extend_from_slice(&restart_interval.to_be_bytes());
        }
        // SOS
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
        let mut bw = ZeroBitWriter::new(&mut out);
        let mut rst = 0u8;
        for mcu in 0..total_mcus {
            for _ in 0..blocks_per_mcu {
                bw.write_bits(0, 2); // DC=0 (`0`) + AC EOB (`0`)
            }
            if restart_interval > 0
                && mcu + 1 < total_mcus
                && (mcu + 1).is_multiple_of(usize::from(restart_interval))
            {
                bw.flush_ones();
                bw.out.push(0xFF);
                bw.out.push(0xD0 + (rst & 7));
                rst = (rst + 1) & 7;
            }
        }
        bw.flush_ones();
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    fn build_progressive(width: u16, height: u16) -> Vec<u8> {
        let mcu_cols = usize::from(width).div_ceil(16);
        let mcu_rows = usize::from(height).div_ceil(16);
        let total_mcus = mcu_cols * mcu_rows;

        let mut out = vec![0xFF, 0xD8];
        write_minimal_tables(&mut out);
        // SOF2 (progressive 4:2:0)
        out.extend_from_slice(&[0xFF, 0xC2, 0x00, 17, 8]);
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0]);
        // Scan 1: interleaved DC (Ss=0, Se=0)
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0, 2, 0, 3, 0, 0, 0, 0]);
        {
            let mut bw = ZeroBitWriter::new(&mut out);
            for _ in 0..total_mcus * 6 {
                bw.write_bits(0, 1); // DC=0 (`0`)
            }
            bw.flush_ones();
        }
        // Scans 2..4: non-interleaved AC per component (Ss=1, Se=63)
        for &(comp_id, h, v) in &[(1u8, 2usize, 2usize), (2, 1, 1), (3, 1, 1)] {
            let blocks = (mcu_cols * h) * (mcu_rows * v);
            out.extend_from_slice(&[0xFF, 0xDA, 0x00, 8, 1, comp_id, 0, 1, 63, 0]);
            let mut bw = ZeroBitWriter::new(&mut out);
            for _ in 0..blocks {
                bw.write_bits(0, 1); // AC EOB (`0`)
            }
            bw.flush_ones();
        }
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    fn assert_spawn_failure(jpeg: &[u8], fail_after: usize, label: &str) {
        let _guard = SpawnFailGuard;
        let opts = OutputOptions {
            format: Some(PixelFormat::Rgb),
            ..OutputOptions::default()
        };

        // 1. Streaming `for_each_row` path.
        let mut scanlines = Decoder::new(jpeg).unwrap().start(&opts).unwrap();
        scanlines.set_threads(4);
        let height = scanlines.info().height;
        FAIL_SPAWN_AFTER.with(|cell| cell.set(Some(fail_after)));
        let err = scanlines
            .for_each_row::<()>(height, |_, _| Ok(()))
            .expect_err(label);
        assert_eq!(
            err,
            StreamError::Decode(Error::ThreadSpawn),
            "{label} (for_each_row, fail_after={fail_after})"
        );
        assert_eq!(
            FAIL_SPAWN_AFTER.with(std::cell::Cell::get),
            None,
            "{label}: expected fault counter to fire"
        );

        // 2. Buffered `read_rows` path.
        let mut scanlines = Decoder::new(jpeg).unwrap().start(&opts).unwrap();
        scanlines.set_threads(4);
        let mut buf = vec![0u8; scanlines.info().row_bytes() * height as usize];
        FAIL_SPAWN_AFTER.with(|cell| cell.set(Some(fail_after)));
        let err = scanlines.read_rows(&mut buf).expect_err(label);
        assert_eq!(
            err,
            Error::ThreadSpawn,
            "{label} (read_rows, fail_after={fail_after})"
        );
        assert_eq!(
            FAIL_SPAWN_AFTER.with(std::cell::Cell::get),
            None,
            "{label}: expected fault counter to fire"
        );
    }

    #[test]
    fn thread_spawn_failures_return_typed_error_across_all_parallel_paths() {
        // Site 1: DRI row-aligned non-context (4:4:4, 64 MCUs per iMCU row).
        let dri_non_context = build_baseline(512, 512, false, 64);
        for fail_after in [0, 1] {
            assert_spawn_failure(&dri_non_context, fail_after, "dri-non-context");
        }

        // Sites 2 & 3: DRI row-aligned context (4:2:0, 32 MCUs per iMCU row):
        // fail_after 0/1 hits phase 1 (Huffman+IDCT), fail_after 4/5 hits phase 2 (upsample).
        let dri_context = build_baseline(512, 512, true, 32);
        for fail_after in [0, 1, 4, 5] {
            assert_spawn_failure(&dri_context, fail_after, "dri-context");
        }

        // Sites 4 & 5: DRI general (4:2:0, non-row-aligned interval 17):
        // fail_after 0/1 hits Huffman phase, fail_after 4/5 hits render phase.
        let dri_general = build_baseline(512, 512, true, 17);
        for fail_after in [0, 1, 4, 5] {
            assert_spawn_failure(&dri_general, fail_after, "dri-general");
        }

        // Site 6: Baseline non-DRI pipelined post-entropy (4:2:0).
        // Failing after 1 or 2 workers started must wake and join them without deadlock.
        let pipelined = build_baseline(512, 512, true, 0);
        for fail_after in [0, 1, 2] {
            assert_spawn_failure(&pipelined, fail_after, "pipelined-onepass");
        }

        // Site 7: Progressive/multi-scan parallel render (4:2:0).
        let progressive = build_progressive(512, 512);
        for fail_after in [0, 1] {
            assert_spawn_failure(&progressive, fail_after, "multipass-progressive");
        }
    }
}
