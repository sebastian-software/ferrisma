// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.
//! DecodeFrame and the complete incremental FrameDecoder from dec_frame.{h,cc},
//! with closed lossless Thunder and first VarDCT raw-codestream profiles plus an
//! admitted shared-state sequence boundary. FrameDecoder exposes the original
//! InitFrame/InitFrameOutput, ProcessSections (partial input, permuted section
//! order, progressive pauses), Flush, FinalizeFrame, References/SavedAs, TOC,
//! pass-completion and output-descriptor methods used by decode.cc.
//!
//! Language-required deviations:
//! - Frame-owned fields live in `FrameDecoder`; each call borrows the original
//!   `PassesDecoderState` pointer target explicitly (ADR 0003), so no exclusive
//!   borrow of codec state outlives a call. `decoded_` is an `Rc<RefCell>`
//!   bundle owner shared with the retained pipeline writers.
//! - The frame's pool is the source's retained `pool_` pointer: null for the
//!   internal fixed profiles, the public decoder's pool otherwise. The DC
//!   and AC group tasks (ProcessSections and Flush) run concurrently through
//!   `run_on_pool_shared`: the frame state is split into a `Sync` part the
//!   tasks read and an exclusive part they enter in short locked sections
//!   (ADR 0003, "Concurrent decoder tasks"); the runner chooses the init
//!   thread count, the threads and the task order.
//! - The decoder's JxlMemoryManager is supplied to `FrameDecoder::new`, because
//!   the codec state is lent per call: it is the modular frame decoder's
//!   manager and the WriteToOutputStage scratch manager, as the source's
//!   `dec_state_->memory_manager()`. The codec state's own owners use the
//!   manager it was constructed with.
//! - The constructor's use_slow_rendering_pipeline flag selects the simple
//!   or low-memory pipeline; the fixed profiles select the simple one.
//! - Private metadata/header admission excludes unported configurations before
//!   output initialization; Unsupported is an admission result, not a general
//!   decoder status. Admitted paths retain original section scheduling, DC/AC
//!   setup, scalar reconstruction, output and reader-close checkpoints.
//! - InitFrame parses into a fresh header owner initialized like the
//!   constructor's; earlier pipelines may still retain the previous header.
//! - JXL_HIGH_PRECISION=1 (the pinned default) compiles out the fast XYB->sRGB8
//!   branch of SetImageOutput/PreparePipeline.
use super::base::data_parallel::{ExclusiveSection, ThreadPool, run_on_pool_shared};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::cms_interface::JxlCmsInterface;
use super::color_encoding_internal::ColorEncoding;
use super::dct_util::AcType;
use super::dec_ans::ANSCode;
use super::dec_bit_reader::BitReader;
use super::dec_cache::{
    GroupDecCache, ImageOutput, PassesDecoderState, PipelineOptions, PixelCallback,
    add_color_transform_stage, add_from_linear_stage_before_write, add_output_color_stages,
};
use super::dec_group::{AcGroupDecoderView, GroupDecoderShared, decode_ac_group_shared};
use super::dec_modular::{
    ModularFrameDecoder, ModularGroupContext, ModularStreamId, PendingGroupWrite,
};
use super::decode::JxlProgressiveDetail;
use super::enc_frame::LosslessThunderConfig;
use super::frame_dimensions::FrameDimensions;
use super::frame_header::{
    BlendMode, ColorTransform, FLAG_SKIP_ADAPTIVE_DC_SMOOTHING, FrameEncoding, FrameHeader,
    FrameType, read_frame_header,
};
use super::image::Image3;
use super::image_bundle::ImageBundle;
use super::memory_manager::JxlMemoryManager;
use super::memory_manager_internal::MemoryManagerPtr;
use super::modular::modular_image::Image as ModularImage;
use super::passes_state::initialize_passes_shared_state;
use super::quant_weights::DequantMatrices;
use super::render_pipeline::render_pipeline::RenderPipelineBuilder;
use super::render_pipeline::render_pipeline::{RenderPipeline, RenderPipelineInput};
use super::render_pipeline::render_pipeline_stage::RenderPipelineStage;
use super::render_pipeline::render_pipeline_stage::WriteToImageBundleStage;
use super::toc::{num_toc_entries, read_toc};
use super::types::{JxlDataType, JxlPixelFormat};
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

pub struct LosslessThunderFrameDecode<'m> {
    pub status: Status,
    pub image: ImageBundle<'m>,
    // DecodeFrame copies this only after successful InitFrameOutput.
    pub header: Option<FrameHeader<'m>>,
}
/// FrameDecoder::SectionInfo. The reader borrows only this section's bytes.
pub struct SectionInfo<'r, 'b> {
    pub br: &'r mut BitReader<'b>,
    /// Logical section index, independent of TOC permutation or file position.
    pub id: usize,
    /// Index of the section in the byte order of the frame.
    pub index: usize,
}
/// FrameDecoder::TocEntry.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TocEntry {
    pub size: usize,
    pub id: usize,
}
/// FrameDecoder::SectionStatus with its original values. Default mirrors the
/// caller's value-initialized element (kDone), which ProcessSections overwrites.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum SectionStatus {
    /// Processed correctly.
    #[default]
    Done = 0,
    /// Skipped because other required sections were not yet processed.
    Skipped = 1,
    /// Skipped because the section was already processed.
    Duplicate = 2,
    /// Only partially decoded: the section must be processed again.
    Partial = 3,
}

enum FrameOutput<'p, 'm> {
    Borrowed(&'p crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>),
    Owned(std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>>),
}
impl<'m> std::ops::Deref for FrameOutput<'_, 'm> {
    type Target = crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(output) => output,
            Self::Owned(output) => output,
        }
    }
}

// Owns each parsed header. Admission bounds the implemented source paths; the
// decoder processes a header only after its profile predicate succeeds.
// Fixed configurations own their metadata; sequential metadata is borrowed
// immutably for the decoder lifetime.
struct AdmittedHeader<'m>(std::sync::Arc<FrameHeader<'m>>);
impl AdmittedHeader<'_> {
    // FrameHeader::VisitFields reads the complete U64 flag field. The original
    // decoder tests individual known bits and accepts reserved bits unchanged;
    // rejecting those here would precede its output initialization and errors.
    fn admit_sequence(h: &FrameHeader<'_>) -> Status {
        if !matches!(h.encoding, FrameEncoding::MODULAR | FrameEncoding::VAR_DCT)
            || !matches!(
                h.color_transform,
                ColorTransform::NONE | ColorTransform::XYB | ColorTransform::YCBCR
            )
            || !(h.chroma_subsampling.is_444() || h.color_transform == ColorTransform::YCBCR)
            || h.extra_channel_upsampling.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_blending_info.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
        {
            return Err(StatusCode::Unsupported);
        }
        Ok(())
    }
    fn admit(h: &FrameHeader<'_>) -> Status {
        if h.encoding != FrameEncoding::MODULAR
            || h.frame_type != FrameType::REGULAR
            || h.nonserialized_is_preview
            || !h.is_last
            || h.can_be_referenced()
            || h.color_transform != ColorTransform::NONE
            || !h.chroma_subsampling.is_444()
            || h.flags & !FLAG_SKIP_ADAPTIVE_DC_SMOOTHING != 0
            || h.loop_filter.gab
            || h.loop_filter.epf_iters != 0
            || h.dc_level != 0
            || h.upsampling != 1
            || h.extra_channel_upsampling.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_upsampling.iter().any(|&up| up != 1)
            || h.extra_channel_blending_info.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_blending_info
                .iter()
                .any(|blend| blend.mode != BlendMode::REPLACE)
            || h.custom_size_or_origin
            || h.blending_info.mode != BlendMode::REPLACE
            || h.passes.num_passes != 1
            || h.passes.num_downsample != 0
        {
            return Err(StatusCode::Unsupported);
        }
        Ok(())
    }
    fn admit_modular(h: &FrameHeader<'_>) -> Status {
        if h.encoding != FrameEncoding::MODULAR
            || h.frame_type != FrameType::REGULAR
            || h.nonserialized_is_preview
            || !h.is_last
            || h.can_be_referenced()
            || !matches!(
                h.color_transform,
                ColorTransform::NONE | ColorTransform::XYB
            )
            || !h.chroma_subsampling.is_444()
            || h.flags
                & !(FLAG_SKIP_ADAPTIVE_DC_SMOOTHING
                    | super::frame_header::FLAG_NOISE
                    | super::frame_header::FLAG_SPLINES
                    | super::frame_header::FLAG_PATCHES)
                != 0
            || h.dc_level != 0
            || h.upsampling != 1
            || h.extra_channel_upsampling.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_upsampling.iter().any(|&up| up != 1)
            || h.extra_channel_blending_info.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_blending_info
                .iter()
                .any(|blend| blend.mode != BlendMode::REPLACE)
            || h.custom_size_or_origin
            || h.blending_info.mode != BlendMode::REPLACE
        {
            return Err(StatusCode::Unsupported);
        }
        Ok(())
    }
    fn admit_vardct(h: &FrameHeader<'_>) -> Status {
        if h.encoding != FrameEncoding::VAR_DCT
            || h.frame_type != FrameType::REGULAR
            || h.nonserialized_is_preview
            || !h.is_last
            || h.can_be_referenced()
            || h.color_transform != ColorTransform::XYB
            || !h.chroma_subsampling.is_444()
            || h.flags
                & !(FLAG_SKIP_ADAPTIVE_DC_SMOOTHING
                    | super::frame_header::FLAG_NOISE
                    | super::frame_header::FLAG_SPLINES
                    | super::frame_header::FLAG_PATCHES)
                != 0
            || h.dc_level != 0
            || h.upsampling != 1
            || h.extra_channel_upsampling.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_upsampling.iter().any(|&up| up != 1)
            || h.extra_channel_blending_info.len()
                != h.nonserialized_metadata.unwrap().m.num_extra_channels as usize
            || h.extra_channel_blending_info
                .iter()
                .any(|blend| blend.mode != BlendMode::REPLACE)
            || h.custom_size_or_origin
            || h.blending_info.mode != BlendMode::REPLACE
        {
            return Err(StatusCode::Unsupported);
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
pub enum FrameWriteTarget {
    Output,
    ReferenceStorage,
}
/// Retained writer checkpoints, recorded only when a caller requests a
/// DecodeFrame trace. Clear/allocation starts a new coverage generation; row
/// events identify the source-defined sample spans, including error prefixes.
#[derive(Clone)]
pub enum FrameWriteEvent {
    BundleClear {
        target: FrameWriteTarget,
    },
    BundleAllocate {
        target: FrameWriteTarget,
        sizes: Vec<(usize, usize)>,
    },
    BundleRow {
        target: FrameWriteTarget,
        channel: usize,
        x: usize,
        y: usize,
        width: usize,
    },
    BundleMoveToReference {
        slot: usize,
    },
    Allocate {
        slot: usize,
        width: usize,
        height: usize,
    },
    Row {
        slot: usize,
        x: usize,
        y: usize,
        width: usize,
    },
}
pub type FrameWriteTrace = Rc<RefCell<Vec<FrameWriteEvent>>>;
struct TracedDcWriter<'a> {
    original: super::render_pipeline::render_pipeline_stage::WriteToImage3FStage<'a>,
    events: FrameWriteTrace,
    slot: usize,
}
impl super::render_pipeline::render_pipeline_stage::RenderPipelineStage for TracedDcWriter<'_> {
    fn settings(&self) -> super::render_pipeline::render_pipeline_stage::Settings {
        self.original.settings()
    }
    fn set_input_sizes(&mut self, sizes: &[(usize, usize)]) -> Status {
        self.original.set_input_sizes(sizes)?;
        self.events.borrow_mut().push(FrameWriteEvent::Allocate {
            slot: self.slot,
            width: sizes[0].0,
            height: sizes[0].1,
        });
        Ok(())
    }
    fn process_row(
        &self,
        input: &super::render_pipeline::render_pipeline_stage::RowInfo,
        output: &super::render_pipeline::render_pipeline_stage::RowInfo,
        buffers: &mut super::render_pipeline::render_pipeline_stage::RowBuffers<'_>,
        left: usize,
        right: usize,
        width: usize,
        x: usize,
        y: usize,
        thread: usize,
    ) -> Status {
        self.original
            .process_row(input, output, buffers, left, right, width, x, y, thread)?;
        self.events.borrow_mut().push(FrameWriteEvent::Row {
            slot: self.slot,
            x,
            y,
            width,
        });
        Ok(())
    }
    fn get_channel_mode(
        &self,
        channel: usize,
    ) -> super::render_pipeline::render_pipeline_stage::RenderPipelineChannelMode {
        self.original.get_channel_mode(channel)
    }
    fn get_name(&self) -> &str {
        self.original.get_name()
    }
}
struct TracedBundleWriter<'a> {
    original: Box<dyn super::render_pipeline::render_pipeline_stage::RenderPipelineStage + 'a>,
    events: FrameWriteTrace,
    target: FrameWriteTarget,
    sizes: Vec<(usize, usize)>,
}
impl super::render_pipeline::render_pipeline_stage::RenderPipelineStage for TracedBundleWriter<'_> {
    fn settings(&self) -> super::render_pipeline::render_pipeline_stage::Settings {
        self.original.settings()
    }
    fn set_input_sizes(&mut self, sizes: &[(usize, usize)]) -> Status {
        self.original.set_input_sizes(sizes)?;
        self.sizes = sizes.to_vec();
        self.events
            .borrow_mut()
            .push(FrameWriteEvent::BundleAllocate {
                target: self.target,
                sizes: sizes.to_vec(),
            });
        Ok(())
    }
    fn process_row(
        &self,
        input: &super::render_pipeline::render_pipeline_stage::RowInfo,
        output: &super::render_pipeline::render_pipeline_stage::RowInfo,
        buffers: &mut super::render_pipeline::render_pipeline_stage::RowBuffers<'_>,
        left: usize,
        right: usize,
        width: usize,
        x: usize,
        y: usize,
        thread: usize,
    ) -> Status {
        let status = self
            .original
            .process_row(input, output, buffers, left, right, width, x, y, thread);
        // The original checks padding before its three color memcpy calls,
        // then checks/copies extra planes in order. Preserve that partial
        // mutation even if an extra-plane width guard returns an error.
        if left == 0 && right == 0 {
            for channel in 0..self.sizes.len() {
                if channel >= 3 && self.sizes[channel].0 < x.wrapping_add(width) {
                    break;
                }
                self.events.borrow_mut().push(FrameWriteEvent::BundleRow {
                    target: self.target,
                    channel,
                    x,
                    y,
                    width,
                });
            }
        }
        status
    }
    fn get_channel_mode(
        &self,
        c: usize,
    ) -> super::render_pipeline::render_pipeline_stage::RenderPipelineChannelMode {
        self.original.get_channel_mode(c)
    }
    fn get_name(&self) -> &str {
        self.original.get_name()
    }
    fn is_initialized(&self) -> Status {
        self.original.is_initialized()
    }
    fn prepare_for_threads(&self, n: usize) -> Status {
        self.original.prepare_for_threads(n)
    }
}
fn trace_bundle_writer<'a>(
    original: Box<dyn super::render_pipeline::render_pipeline_stage::RenderPipelineStage + 'a>,
    events: &Option<FrameWriteTrace>,
    target: FrameWriteTarget,
) -> Box<dyn super::render_pipeline::render_pipeline_stage::RenderPipelineStage + 'a> {
    if let Some(events) = events {
        Box::new(TracedBundleWriter {
            original,
            events: events.clone(),
            target,
            sizes: Vec::new(),
        })
    } else {
        original
    }
}
/// FrameDecoder from dec_frame.h. Source frame fields retain their owner
/// independently of each call's `PassesDecoderState` loan (the source's
/// `dec_state_` pointer). The existing frame fields keep their relative order.
/// `'m` is the codestream metadata lifetime; `'p` that of a borrowed output.
pub struct FrameDecoder<'m, 'p> {
    // Supplied explicitly; see the module deviations. Read only by the
    // WriteToOutputStage factory, under FrameDecoder::new's contract.
    memory_manager: *const JxlMemoryManager,
    metadata: &'m super::image_metadata::CodecMetadata,
    // pool_; null or valid under FrameDecoder::new's contract.
    pool: *const ThreadPool,
    // decoded_; set by InitFrame.
    output: Option<FrameOutput<'p, 'm>>,
    header: AdmittedHeader<'m>,
    // Whether `header` passed the profile admission after a successful InitFrame.
    admitted: bool,
    dim: FrameDimensions,
    modular: ModularFrameDecoder,
    render_spotcolors: bool,
    coalescing: bool,
    toc: Vec<TocEntry>,
    section_sizes_sum: u64,
    processed: Vec<u8>,
    passes: Vec<u8>,
    dc_groups: Vec<u8>,
    decoded_dc_global: bool,
    decoded_ac_global: bool,
    finalized_dc: bool,
    num_sections_done: usize,
    is_finalized: bool,
    allocated: bool,
    group_caches: Vec<GroupDecCache>,
    use_task_id: bool,
    use_slow_rendering_pipeline: bool,
    progressive_detail: JxlProgressiveDetail,
    passes_to_pause: Vec<i32>,
    profile: DecodeProfile,
    write_trace: Option<FrameWriteTrace>,
}
// The processing scope lends disjoint frame and codec state. This view owns
// no frame payload and ends before the caller accesses either owner again.
struct FrameDecoderScope<'s, 'm, 'p> {
    state: &'s mut PassesDecoderState<'m, 'p>,
    storage: &'s mut FrameDecoder<'m, 'p>,
}
impl<'m, 'p> FrameDecoder<'m, 'p> {
    /// The retained pool; its lifetime is not tied to this borrow, so that
    /// RunOnPool may lend the decoder exclusively.
    fn pool<'x>(&self) -> Option<&'x ThreadPool> {
        // SAFETY: FrameDecoder::new's caller keeps a non-null pool valid and
        // unmoved while this decoder is used, and never mutates it meanwhile.
        unsafe { self.pool.as_ref() }
    }
    fn decoded(&self) -> &crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>> {
        self.output
            .as_deref()
            .expect("source InitFrame sets the decoded bundle")
    }
    /// The owner of the decoded bundle released it. The source's `decoded_`
    /// pointer then dangles and is not used until the next InitFrame; this
    /// handle is dropped so that the bundle is freed at the owner's checkpoint.
    pub fn release_output(&mut self) {
        self.output = None;
    }
}
impl Drop for FrameDecoder<'_, '_> {
    /// The implicit destructor's reverse member order for the owners that
    /// hold memory-manager allocations: the group caches (last first) before
    /// the modular frame decoder.
    fn drop(&mut self) {
        super::base::libcpp_vector::clear(&mut self.group_caches);
        drop(std::mem::take(&mut self.modular));
    }
}

impl FrameDecoderScope<'_, '_, '_> {
    fn init_output(&mut self) -> Status {
        let h = &self.storage.header.0;
        initialize_passes_shared_state(h, &mut self.state.shared_storage, false)?;
        self.state.init(h)?;
        self.storage.modular.init(&self.storage.dim);
        if let Some(jpeg) = self.storage.decoded().borrow_mut().jpeg_data.as_deref_mut() {
            if h.encoding == FrameEncoding::MODULAR {
                return Err(StatusCode::GenericError);
            }
            let num_components = jpeg.components.len();
            if num_components != 1 && num_components != 3 {
                return Err(StatusCode::GenericError);
            }
            if h.nonserialized_metadata.unwrap().m.xyb_encoded {
                return Err(StatusCode::GenericError);
            }
            let map = super::frame_header::jpeg_order(ColorTransform::YCBCR, num_components == 1);
            jpeg.width = self.storage.dim.xsize as i32;
            jpeg.height = self.storage.dim.ysize as i32;
            for (c, &index) in map.iter().enumerate().take(num_components) {
                let component = &mut jpeg.components[index as usize];
                component.width_in_blocks =
                    (self.storage.dim.xsize_blocks >> h.chroma_subsampling.h_shift(c)) as u32;
                component.height_in_blocks =
                    (self.storage.dim.ysize_blocks >> h.chroma_subsampling.v_shift(c)) as u32;
                component.h_samp_factor = 1 << h.chroma_subsampling.raw_h_shift(c);
                component.v_samp_factor = 1 << h.chroma_subsampling.raw_v_shift(c);
                let blocks =
                    component.width_in_blocks as usize * component.height_in_blocks as usize;
                component
                    .coeffs
                    .resize(blocks * super::frame_dimensions::DCT_BLOCK_SIZE, 0);
            }
        }
        self.storage.decoded_dc_global = false;
        self.storage.decoded_ac_global = false;
        self.storage.is_finalized = false;
        self.storage.finalized_dc = false;
        self.storage.num_sections_done = 0;
        self.storage.dc_groups.clear();
        self.storage
            .dc_groups
            .resize(self.storage.dim.num_dc_groups, 0);
        self.storage.passes.clear();
        self.storage.passes.resize(self.storage.dim.num_groups, 0);
        self.storage.processed.clear();
        self.storage.processed.resize(self.storage.toc.len(), 0);
        self.storage.allocated = false;
        Ok(())
    }
    fn process_dc_global(&mut self, reader: &mut BitReader<'_>) -> Status {
        let shared = &mut self.state.shared_storage;
        let memory_manager = shared.memory_manager();
        if self.storage.header.0.flags & super::frame_header::FLAG_PATCHES != 0 {
            let mut uses_extra_channels = false;
            shared.image_features.patches.borrow_mut().decode(
                memory_manager,
                reader,
                self.storage.dim.xsize_padded,
                self.storage.dim.ysize_padded,
                self.storage
                    .header
                    .0
                    .nonserialized_metadata
                    .unwrap()
                    .m
                    .num_extra_channels as usize,
                &mut uses_extra_channels,
                &shared.reference_frames.borrow(),
            )?;
            if self.storage.header.0.upsampling != 1
                && self
                    .storage
                    .header
                    .0
                    .extra_channel_upsampling
                    .iter()
                    .any(|&up| up != self.storage.header.0.upsampling)
            {
                return Err(StatusCode::GenericError);
            }
        } else {
            shared.image_features.patches.borrow_mut().clear();
        }
        shared.image_features.splines.borrow_mut().clear();
        if self.storage.header.0.flags & super::frame_header::FLAG_SPLINES != 0 {
            shared
                .image_features
                .splines
                .borrow_mut()
                .decode(reader, self.storage.dim.xsize * self.storage.dim.ysize)?;
        }
        if self.storage.header.0.flags & super::frame_header::FLAG_NOISE != 0 {
            super::dec_noise::decode_noise(
                reader,
                &mut shared.image_features.noise_params.borrow_mut(),
            )?;
        }
        shared.matrices.decode_dc(reader)?;
        if self.storage.header.0.encoding == FrameEncoding::VAR_DCT {
            shared.quantizer.decode(&shared.matrices, reader)?;
            super::entropy_coder::decode_block_ctx_map(
                memory_manager,
                reader,
                &mut shared.block_ctx_map,
            )?;
            shared.cmap.decode_dc(reader)?;
            if self.storage.decoded().borrow().jpeg_data.is_some() {
                shared.quantizer.clear_dc_mul();
            }
            shared.ac_strategy.fill_invalid();
        }
        if self.storage.header.0.flags & super::frame_header::FLAG_SPLINES != 0 {
            let shared = self.state.shared();
            shared
                .image_features
                .splines
                .borrow_mut()
                .initialize_draw_cache(
                    self.storage.dim.xsize_upsampled,
                    self.storage.dim.ysize_upsampled,
                    &shared.cmap.base(),
                )?;
        }
        let status = self
            .storage
            .modular
            .decode_global_info(reader, &self.storage.header.0, false);
        if status.is_ok() {
            self.storage.decoded_dc_global = true;
        }
        status
    }
    fn prepare_pipeline(&mut self, options: PipelineOptions) -> Status {
        if self.storage.header.0.can_be_referenced() {
            if let Some(events) = &self.storage.write_trace {
                events.borrow_mut().push(FrameWriteEvent::BundleClear {
                    target: FrameWriteTarget::ReferenceStorage,
                });
            }
            // The source move assignment, with its member release order.
            let _ = self
                .state
                .frame_storage_for_referencing
                .borrow_mut()
                .move_from(&mut ImageBundle::new_in(
                    self.state.memory_manager(),
                    Some(&self.storage.header.0.nonserialized_metadata.unwrap().m),
                ));
        }
        // PassesDecoderState::PreparePipeline with the simple implementation.
        // Header admission proves only the explicitly connected filter and
        // transform branches are reachable.
        let num_c = 3 + self
            .storage
            .header
            .0
            .nonserialized_metadata
            .unwrap()
            .m
            .num_extra_channels as usize;
        let render_noise = options.render_noise
            && self.storage.header.0.flags & super::frame_header::FLAG_NOISE != 0;
        let memory_manager = self.state.memory_manager();
        let mut builder =
            RenderPipelineBuilder::new_in(memory_manager, num_c + if render_noise { 3 } else { 0 });
        if options.use_slow_render_pipeline {
            builder.use_simple_implementation();
        }
        if !self.storage.header.0.chroma_subsampling.is_444() {
            for c in 0..3 {
                if self.storage.header.0.chroma_subsampling.h_shift(c) != 0 {
                    builder.add_stage(Some(
                        super::render_pipeline::stage_chroma_upsampling::get_chroma_upsampling_stage(c, true),
                    ))?;
                }
                if self.storage.header.0.chroma_subsampling.v_shift(c) != 0 {
                    builder.add_stage(Some(
                        super::render_pipeline::stage_chroma_upsampling::get_chroma_upsampling_stage(c, false),
                    ))?;
                }
            }
        }
        if self.storage.header.0.loop_filter.gab {
            builder.add_stage(super::render_pipeline::stage_gaborish::get_gaborish_stage(
                &self.storage.header.0.loop_filter,
            ))?;
        }
        {
            use super::render_pipeline::stage_epf::{EpfStage, get_epf_stage_shared};
            let lf = &self.storage.header.0.loop_filter;
            if lf.epf_iters >= 3 {
                builder.add_stage(get_epf_stage_shared(
                    lf,
                    self.state.sigma.clone(),
                    EpfStage::Zero,
                ))?;
            }
            if lf.epf_iters >= 1 {
                builder.add_stage(get_epf_stage_shared(
                    lf,
                    self.state.sigma.clone(),
                    EpfStage::One,
                ))?;
            }
            if lf.epf_iters >= 2 {
                builder.add_stage(get_epf_stage_shared(
                    lf,
                    self.state.sigma.clone(),
                    EpfStage::Two,
                ))?;
            }
        }
        let h = &self.storage.header.0;
        let late_ec_upsample = h.upsampling != 1
            && h.extra_channel_upsampling
                .iter()
                .all(|&up| up == h.upsampling);
        if !late_ec_upsample {
            for (ec, &up) in h.extra_channel_upsampling.iter().enumerate() {
                if up != 1 {
                    builder.add_stage(
                        super::render_pipeline::stage_upsampling::get_upsampling_stage_in(
                            memory_manager,
                            &h.nonserialized_metadata.unwrap().transform_data,
                            3 + ec,
                            super::base::bits::ceil_log2_nonzero(up),
                        ),
                    )?;
                }
            }
        }
        if self.storage.header.0.flags & super::frame_header::FLAG_PATCHES != 0 {
            builder.add_stage(Some(
                super::render_pipeline::stage_patches::get_patches_stage_shared(
                    self.state.shared().image_features.patches.clone(),
                    self.state.shared().reference_frames.clone(),
                    &self
                        .storage
                        .header
                        .0
                        .nonserialized_metadata
                        .unwrap()
                        .m
                        .extra_channel_info,
                ),
            ))?;
        }
        if self.storage.header.0.flags & super::frame_header::FLAG_SPLINES != 0 {
            builder.add_stage(Some(Box::new(
                super::render_pipeline::stage_splines::get_spline_stage_shared(
                    self.state.shared().image_features.splines.clone(),
                ),
            )))?;
        }
        if h.upsampling != 1 {
            let channels = 3 + if late_ec_upsample {
                h.extra_channel_upsampling.len()
            } else {
                0
            };
            for c in 0..channels {
                builder.add_stage(
                    super::render_pipeline::stage_upsampling::get_upsampling_stage_in(
                        memory_manager,
                        &h.nonserialized_metadata.unwrap().transform_data,
                        c,
                        super::base::bits::ceil_log2_nonzero(h.upsampling),
                    ),
                )?;
            }
        }
        if render_noise {
            builder.add_stage(Some(
                super::render_pipeline::stage_noise::get_convolve_noise_stage(num_c),
            ))?;
            builder.add_stage(Some(
                super::render_pipeline::stage_noise::get_add_noise_stage_shared(
                    self.state.shared().image_features.noise_params.clone(),
                    self.state.shared().cmap.base_shared(),
                    num_c,
                ),
            ))?;
        }
        if self.storage.header.0.dc_level != 0 {
            let slot = self.storage.header.0.dc_level as usize - 1;
            let original =
                super::render_pipeline::render_pipeline_stage::WriteToImage3FStage::from_dc_frame(
                    self.state.shared_storage.dc_frames.clone(),
                    slot,
                )
                .with_memory_manager(memory_manager);
            let writer: Box<
                dyn super::render_pipeline::render_pipeline_stage::RenderPipelineStage,
            > = if let Some(events) = &self.storage.write_trace {
                Box::new(TracedDcWriter {
                    original,
                    events: events.clone(),
                    slot,
                })
            } else {
                Box::new(original)
            };
            builder.add_stage(Some(writer))?;
        }
        if self.storage.header.0.can_be_referenced()
            && self.storage.header.0.save_before_color_transform
        {
            builder.add_stage(Some(trace_bundle_writer(
                Box::new(WriteToImageBundleStage::from_owned(
                    self.state.frame_storage_for_referencing.clone(),
                    &self
                        .storage
                        .header
                        .0
                        .nonserialized_metadata
                        .unwrap()
                        .m
                        .color_encoding,
                )),
                &self.storage.write_trace,
                FrameWriteTarget::ReferenceStorage,
            )))?;
        }
        // Color selection from dec_cache.cc, with the original interleaved
        // blending and reference writers.
        let mut linear = add_color_transform_stage(
            self.storage.header.0.color_transform,
            &self.state.output_encoding_info,
            &mut builder,
        )?;
        if options.coalescing && super::blending::needs_blending(&self.storage.header.0) {
            add_from_linear_stage_before_write(
                &self.state.output_encoding_info,
                &mut builder,
                &mut linear,
            )?;
            builder.add_stage(Some(
                super::render_pipeline::stage_blending::get_blending_stage_shared(
                    self.storage.header.0.clone(),
                    self.state,
                    &self.state.output_encoding_info.color_encoding,
                ),
            ))?;
        }
        if options.coalescing
            && self.storage.header.0.can_be_referenced()
            && !self.storage.header.0.save_before_color_transform
        {
            add_from_linear_stage_before_write(
                &self.state.output_encoding_info,
                &mut builder,
                &mut linear,
            )?;
            builder.add_stage(Some(trace_bundle_writer(
                Box::new(WriteToImageBundleStage::from_owned(
                    self.state.frame_storage_for_referencing.clone(),
                    &self
                        .storage
                        .header
                        .0
                        .nonserialized_metadata
                        .unwrap()
                        .m
                        .color_encoding,
                )),
                &self.storage.write_trace,
                FrameWriteTarget::ReferenceStorage,
            )))?;
        }
        // dec_cache.cc retains coefficients in the immutable metadata owner.
        // The reference writer above observes color before spot rendering.
        let m = &self.storage.header.0.nonserialized_metadata.unwrap().m;
        if options.render_spotcolors
            && m.find(super::image_metadata::ExtraChannel::SPOT_COLOR)
                .is_some()
        {
            for (ec, eci) in m.extra_channel_info.iter().enumerate() {
                // Not Find: there may be multiple spot color channels.
                if eci.channel_type == super::image_metadata::ExtraChannel::SPOT_COLOR {
                    builder.add_stage(Some(
                        super::render_pipeline::stage_spot::get_spot_color_stage(
                            ec,
                            &eci.spot_color,
                        ),
                    ))?;
                }
            }
        }
        // SAFETY: Internal decoder states are private to this module.
        // The fixed profiles never set cms_set. SequenceDecoder sets it only
        // through set_default_cms, whose translated default CMS is static and
        // obeys cms_interface.h, or the unsafe set_cms, whose caller keeps the
        // interface valid until the decoder and its pipeline are dropped.
        // Public FrameDecoder callers carry FrameDecoder::new's contract.
        let cms_stage = unsafe {
            add_output_color_stages(&mut self.state.output_encoding_info, &mut builder, linear)
        }?;
        if cms_stage && options.use_slow_render_pipeline {
            // The original simple pipeline prepares stages for threads before
            // its first SetInputSizes, so CmsStage::PrepareForThreads would
            // initialize the CMS with its indeterminate xsize_. That sequence
            // has no defined source behavior; admission stops before it. The
            // low-memory pipeline's Init sets input sizes during Finalize,
            // before PrepareForThreads, so it is defined and admitted there;
            // decode.cc always selects that pipeline.
            return Err(StatusCode::Unsupported);
        }
        let info = &self.state.output_encoding_info;
        let main = &self.state.main_output;
        if main.callback.is_present() || !main.buffer.is_null() {
            let mut has_alpha = false;
            let mut alpha_c = 0;
            for (i, eci) in m.extra_channel_info.iter().enumerate() {
                if eci.channel_type == super::image_metadata::ExtraChannel::ALPHA {
                    has_alpha = true;
                    alpha_c = 3 + i;
                    break;
                }
            }
            // SAFETY: The fixed entry points never install descriptors after
            // InitFrameOutput's dec_state_->Init cleared them, so they cannot
            // reach this branch. For public decoders, FrameDecoder::new's
            // contract makes every present descriptor's buffers/callbacks and
            // the supplied manager valid until this pipeline is destroyed.
            let stage = unsafe {
                super::render_pipeline::stage_write::get_write_to_output_stage(
                    main,
                    self.state.width,
                    self.state.height,
                    has_alpha,
                    self.state.unpremul_alpha,
                    alpha_c,
                    self.state.undo_orientation,
                    &self.state.extra_output,
                    self.storage.memory_manager,
                )
            };
            builder.add_stage(Some(stage))?;
        } else {
            let writer = match self.storage.output.as_ref().unwrap() {
                FrameOutput::Borrowed(output) => {
                    WriteToImageBundleStage::from_shared(output, &info.color_encoding)
                }
                // The source stage keeps `decoded_` as a raw pointer; its
                // owner releases the bundle at its own checkpoint.
                FrameOutput::Owned(output) => {
                    WriteToImageBundleStage::from_pointer(output, &info.color_encoding)
                }
            };
            builder.add_stage(Some(trace_bundle_writer(
                Box::new(writer),
                &self.storage.write_trace,
                FrameWriteTarget::Output,
            )))?;
        }
        // public gate: test observation only (decode_trace.rs).
        super::decode_trace::note(|| {
            let h = &self.storage.header.0;
            format!(
                "frame encoding={} type={} flags={:#x} color_transform={} chroma444={} upsampling={} ec_upsampling={:?} blend={} ec_blend={:?}",
                h.encoding.0,
                h.frame_type.0,
                h.flags,
                h.color_transform.0,
                h.chroma_subsampling.is_444(),
                h.upsampling,
                h.extra_channel_upsampling,
                h.blending_info.mode.0,
                h.extra_channel_blending_info
                    .iter()
                    .map(|b| b.mode.0)
                    .collect::<Vec<_>>(),
            )
        });
        self.state.render_pipeline = Some(builder.finalize(self.state.shared().frame_dim)?);
        self.state
            .render_pipeline
            .as_ref()
            .unwrap()
            .is_initialized()
    }
    fn allocate_output(&mut self) -> Status {
        if self.storage.allocated {
            return Ok(());
        }
        self.storage.modular.maybe_drop_full_image();
        self.storage.decoded().borrow_mut().origin = self.storage.header.0.frame_origin;
        self.state
            .init_for_ac(self.storage.header.0.passes.num_passes as usize)?;
        self.storage.allocated = true;
        Ok(())
    }
    fn process_ac_global(&mut self, reader: &mut BitReader<'_>) -> Status {
        if !self.storage.finalized_dc {
            return Err(StatusCode::GenericError);
        }
        if self.storage.header.0.encoding == FrameEncoding::VAR_DCT {
            let used = self
                .state
                .used_acs
                .load(std::sync::atomic::Ordering::SeqCst);
            let memory_manager = self.state.memory_manager();
            let shared = &mut self.state.shared_storage;
            shared
                .matrices
                .decode_in(memory_manager, reader, Some(&self.storage.modular))?;
            shared.matrices.ensure_computed_in(memory_manager, used)?;
            let bits = super::base::bits::ceil_log2_nonzero(self.storage.dim.num_groups);
            shared.num_histograms = 1 + reader.read_bits(bits) as usize;
            self.state
                .code
                .resize_with(super::common::MAX_NUM_PASSES, Default::default);
            self.state
                .context_map
                .resize_with(super::common::MAX_NUM_PASSES, Vec::new);
            let mut max_bits = 0usize;
            for pass in 0..self.storage.header.0.passes.num_passes as usize {
                let orders =
                    super::fields::u32_coder::read(super::frame_header::ORDER_ENC, reader) as u16;
                let start = pass * shared.coeff_order_size;
                super::coeff_order::decode_coeff_orders(
                    memory_manager,
                    orders,
                    used,
                    &mut shared.coeff_orders[start..start + shared.coeff_order_size],
                    reader,
                )?;
                let contexts =
                    shared.num_histograms * shared.block_ctx_map.num_ac_contexts() as usize;
                super::dec_ans::decode_histograms(
                    memory_manager,
                    reader,
                    contexts,
                    &mut self.state.code[pass],
                    &mut self.state.context_map[pass],
                    false,
                )?;
                self.state.context_map[pass].resize(contexts + 16, 0);
                max_bits = max_bits.max(self.state.code[pass].max_num_bits);
            }
            max_bits +=
                super::base::bits::ceil_log2_nonzero(self.storage.header.0.passes.num_passes);
            let kind = if max_bits < 16 && self.storage.decoded().borrow().jpeg_data.is_none() {
                super::dct_util::AcType::I16
            } else {
                super::dct_util::AcType::I32
            };
            let store = self.storage.header.0.passes.num_passes > 1;
            self.state.coefficients = Some(super::dct_util::AcImage::make_in(
                memory_manager,
                kind,
                if store {
                    super::frame_dimensions::GROUP_DIM * super::frame_dimensions::GROUP_DIM
                } else {
                    0
                },
                if store {
                    self.storage.dim.num_groups
                } else {
                    0
                },
            )?);
            if store {
                self.state.coefficients.as_mut().unwrap().zero_fill();
            }
        }
        let mut decoded = self.storage.decoded().borrow_mut();
        if decoded.jpeg_data.is_some() {
            decoded.color_transform = self.storage.header.0.color_transform;
            decoded.chroma_subsampling = self.storage.header.0.chroma_subsampling.clone();
            let jpeg = decoded.jpeg_data.as_deref_mut().unwrap();
            let encodings = self.state.shared_storage.matrices.encodings();
            let Some(encoding) = encodings.first() else {
                return Err(StatusCode::GenericError);
            };
            let super::quant_weights::QuantEncodingData::Raw { qtable, qtable_den } =
                encoding.data()
            else {
                return Err(StatusCode::GenericError);
            };
            if (*qtable_den - 1.0f32 / (8 * 255) as f32).abs() > 1e-8f32 {
                return Err(StatusCode::GenericError);
            }
            let num_components = jpeg.components.len();
            let is_gray = num_components == 1;
            if self.storage.header.0.color_transform == ColorTransform::XYB || num_components > 3 {
                return Err(StatusCode::GenericError);
            }
            let map =
                super::frame_header::jpeg_order(self.storage.header.0.color_transform, is_gray);
            let qtable = qtable
                .as_deref()
                .expect("source RAW quantization allocation");
            if qtable.len() != 3 * 8 * 8 {
                return Err(StatusCode::GenericError);
            }
            let mut qt_set = 0usize;
            for (c, &index) in map.iter().enumerate().take(num_components) {
                let quant_c = if is_gray { 1 } else { c };
                let qpos = jpeg.components[index as usize].quant_idx as usize;
                if qpos == jpeg.quant.len() {
                    return Err(StatusCode::GenericError);
                }
                qt_set |= 1usize << qpos;
                for x in 0..8 {
                    for y in 0..8 {
                        jpeg.quant[qpos].values[x * 8 + y] = qtable[quant_c * 64 + y * 8 + x];
                    }
                }
            }
            for i in 0..jpeg.quant.len() {
                if qt_set & (1 << i) != 0 {
                    continue;
                }
                if i == 0 {
                    return Err(StatusCode::GenericError);
                }
                jpeg.quant[i].values = jpeg.quant[i - 1].values;
            }
        }
        Ok(())
    }
    /// RunOnPool over the AC groups with PrepareStorage as its init and
    /// ProcessACGroup as its tasks, the frame state split into what the
    /// tasks read and what they write (port ADR 0003, "Concurrent decoder
    /// tasks"). `job` is the caller's per-group work.
    fn run_ac_groups(
        &mut self,
        sections: &mut [SectionInfo<'_, '_>],
        statuses: &mut [SectionStatus],
        job: &AcGroupJob<'_>,
    ) -> Status {
        let pool = self.storage.pool();
        let num_tasks = self.storage.passes.len() as u32;
        let FrameDecoder {
            header,
            dim,
            modular,
            output,
            passes,
            group_caches,
            use_task_id,
            ..
        } = &mut *self.storage;
        let PassesDecoderState {
            shared_storage,
            upsampler8x,
            code,
            context_map,
            x_dm_multiplier,
            b_dm_multiplier,
            visible_frame_index,
            nonvisible_frame_index,
            used_acs,
            coefficients,
            render_pipeline,
            output_encoding_info,
            ..
        } = &mut *self.state;
        let decoded: &crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'_>> = output
            .as_deref()
            .expect("source InitFrame sets the decoded bundle");
        let is_jpeg = decoded.borrow().jpeg_data.is_some();
        let coefficients = coefficients.as_deref_mut().unwrap();
        // The DC image and the base correlation stay borrowed for the call;
        // the tasks read them through the shared view. A DC frame's image
        // lives in the DC frames' cell, which a DC frame's own output stage
        // borrows mutably while rendering: such groups borrow it in their
        // exclusive section instead, for the group body only, as the source
        // order of the serialized translation does.
        // A DC frame that reads a higher-level DC frame's image writes its
        // own output into the same cell while rendering, so its groups
        // borrow the image per group in their exclusive section.
        let dc_frame = match shared_storage.dc_source {
            super::passes_state::DcSource::Frame(i) if header.0.frame_type == FrameType::DC => {
                Some((&shared_storage.dc_frames, i))
            }
            _ => None,
        };
        let dc = dc_frame.is_none().then(|| shared_storage.dc());
        let cmap_base = shared_storage.cmap.base();
        let (modular, full_image) = modular.split_for_groups();
        let serial = is_jpeg || dc_frame.is_some();
        let coefficient_type = coefficients.image_type();
        // Each group owns its row of the accumulated coefficients: the AC
        // image split into disjoint group rows, each behind its own lock,
        // which only that group's task takes (port ADR 0003, "Concurrent
        // decoder tasks").
        let coefficient_rows: Vec<_> = coefficients
            .split_group_rows()
            .into_iter()
            .map(std::sync::Mutex::new)
            .collect();
        // Rendering runs on the tasks' threads when every stage may (port ADR
        // 0003, "Concurrent decoder tasks"): the pipeline is then split into
        // its shared render view and the storage the tasks lock.
        let concurrent_render = !serial
            && render_pipeline
                .as_deref()
                .is_some_and(|p| p.renders_concurrently());
        let (pipeline, render, render_storage) = if concurrent_render {
            let split = render_pipeline
                .as_deref_mut()
                .unwrap()
                .split_concurrent()
                .expect("a pipeline that renders concurrently splits");
            (None, Some(split.cx), Some(split.storage))
        } else {
            (render_pipeline.as_deref_mut(), None, None)
        };
        let shared = AcGroupShared {
            header: &header.0,
            dim,
            memory_manager: shared_storage.memory_manager(),
            group: GroupDecoderShared::new(shared_storage, dc.as_deref(), &cmap_base),
            code,
            context_map,
            x_dm_multiplier: *x_dm_multiplier,
            b_dm_multiplier: *b_dm_multiplier,
            quant_biases: &output_encoding_info.opsin_params.quant_biases,
            used_acs,
            modular,
            visible_frame_index: *visible_frame_index,
            nonvisible_frame_index: *nonvisible_frame_index,
            is_jpeg,
            serial,
            coefficient_type,
            coefficient_rows,
            render,
        };
        let mut exclusive = AcGroupExclusive {
            dc_frame,
            pipeline,
            render_storage,
            upsampler8x: upsampler8x.as_deref_mut(),
            decoded,
            group_caches,
            use_task_id,
            passes,
            full_image,
            sections,
            statuses,
        };
        // SAFETY: The exclusive part holds the pipeline, whose stages share
        // decoder owners through Rc/RefCell handles (ADR 0003), the section
        // readers and frame owners without thread affinity; the tasks move
        // readers, a group cache and lent pipeline input planes out of it,
        // all plain owners. Nothing else uses those owners until this call
        // returns. The shared view's DC image and base correlation are lent
        // from the `dc` and `cmap_base` guards, held across the call; the
        // noise stage borrows the correlation cell only immutably, inside
        // exclusive sections.
        unsafe {
            run_on_pool_shared(
                pool,
                0,
                num_tasks,
                &shared,
                &mut exclusive,
                prepare_storage,
                |shared, exclusive, g, thread| job.run(shared, exclusive, g as usize, thread),
            )
        }
    }
    /// RunOnPool over the DC groups with ProcessDCGroup as its task, the
    /// frame state split as for the AC groups (port ADR 0003, "Concurrent
    /// decoder tasks"): each task decodes its DC, modular DC and AC metadata
    /// images from the shared state outside every section and writes them
    /// into the decoder's images in exclusive sections, in the source's
    /// order.
    fn run_dc_groups(
        &mut self,
        sections: &mut [SectionInfo<'_, '_>],
        statuses: &mut [SectionStatus],
        dc: &[usize],
        num: usize,
    ) -> Status {
        let pool = self.storage.pool();
        let shared_dim = self.state.shared().frame_dim;
        let memory_manager = self.state.memory_manager();
        let FrameDecoder {
            header,
            dim,
            modular,
            dc_groups,
            ..
        } = &mut *self.storage;
        let (modular, full_image) = modular.split_for_groups();
        let header: &FrameHeader<'_> = &header.0;
        let shared = DcGroupShared {
            header,
            dim: *dim,
            shared_dim,
            memory_manager,
            modular,
        };
        let mut exclusive = DcGroupExclusive {
            state: &mut *self.state,
            full_image,
            dc_groups,
            sections,
            statuses,
        };
        let task = |shared: &DcGroupShared<'_, '_>,
                    exclusive: &ExclusiveSection<'_, DcGroupExclusive<'_, '_, '_, '_, '_>>,
                    i: u32,
                    _thread: usize|
         -> Status {
            let i = i as usize;
            if dc[i] == num {
                return Ok(());
            }
            let mut reader = exclusive.with(|e| std::mem::take(&mut *e.sections[dc[i]].br));
            let status = process_dc_group(shared, exclusive, i, &mut reader);
            exclusive.with(|e| {
                *e.sections[dc[i]].br = reader;
                if status.is_ok() {
                    e.statuses[dc[i]] = SectionStatus::Done;
                }
            });
            status
        };
        // SAFETY: The exclusive part holds the codec state, whose owners
        // share Rc/Arc handles with the pipeline (ADR 0003), the full image,
        // the DC group flags and the section readers, none thread-affine;
        // the tasks move only their section's reader out of it. Nothing else
        // uses those owners until this call returns. The shared part is
        // checked Sync.
        unsafe {
            run_on_pool_shared(
                pool,
                0,
                dc.len() as u32,
                &shared,
                &mut exclusive,
                |_, _, _| Ok(()),
                task,
            )
        }
    }
    fn mark_sections(&mut self, sections: &[SectionInfo<'_, '_>], statuses: &[SectionStatus]) {
        self.storage.num_sections_done =
            self.storage.num_sections_done.wrapping_add(sections.len());
        for (section, status) in sections.iter().zip(statuses) {
            if *status != SectionStatus::Done {
                self.storage.processed[section.id] = 0;
                self.storage.num_sections_done = self.storage.num_sections_done.wrapping_sub(1);
            }
        }
    }
    #[expect(
        clippy::collapsible_if,
        reason = "Mirror the source nested conditions."
    )]
    fn process_sections(
        &mut self,
        sections: &mut [SectionInfo<'_, '_>],
        statuses: &mut [SectionStatus],
    ) -> Status {
        let num = sections.len();
        if num == 0 {
            return Ok(());
        }
        statuses.fill(SectionStatus::Skipped);
        let mut dc_global = num;
        let mut ac_global = num;
        let mut dc = vec![num; self.storage.dim.num_dc_groups];
        let mut ac = vec![
            vec![num; self.storage.header.0.passes.num_passes as usize];
            self.storage.dim.num_groups
        ];
        // The number of AC passes to process for each group during this call.
        let mut desired = vec![0usize; self.storage.dim.num_groups];
        let single =
            self.storage.dim.num_groups == 1 && self.storage.header.0.passes.num_passes == 1;
        if single {
            if num != 1 || sections[0].id != 0 {
                return Err(StatusCode::GenericError);
            }
            if self.storage.processed[0] == 0 {
                self.storage.processed[0] = 1;
                ac[0].resize(1, num);
                dc_global = 0;
                ac_global = 0;
                dc[0] = 0;
                ac[0][0] = 0;
                desired[0] = 1;
            } else {
                statuses[0] = SectionStatus::Duplicate;
            }
        } else {
            let ac_global_index = self.storage.dim.num_dc_groups + 1;
            for i in 0..num {
                let id = sections[i].id;
                if id >= self.storage.processed.len() {
                    return Err(StatusCode::GenericError);
                }
                if self.storage.processed[id] != 0 {
                    statuses[i] = SectionStatus::Duplicate;
                    continue;
                }
                if id == 0 {
                    dc_global = i;
                } else if id < ac_global_index {
                    dc[id - 1] = i;
                } else if id == ac_global_index {
                    ac_global = i;
                } else {
                    let idx = id - ac_global_index - 1;
                    let g = idx % self.storage.dim.num_groups;
                    let p = idx / self.storage.dim.num_groups;
                    if p >= self.storage.header.0.passes.num_passes as usize {
                        return Err(StatusCode::GenericError);
                    }
                    ac[g][p] = i;
                }
                self.storage.processed[id] = 1;
            }
            // Count the number of new passes per group.
            for g in 0..ac.len() {
                let mut j = 0;
                while j + (self.storage.passes[g] as usize)
                    < self.storage.header.0.passes.num_passes as usize
                {
                    if ac[g][j + self.storage.passes[g] as usize] == num {
                        break;
                    }
                    j += 1;
                }
                desired[g] = j;
            }
        }
        if dc_global != num {
            let status = self.process_dc_global(&mut *sections[dc_global].br);
            if let Err(e) = status {
                if e.is_fatal_error() {
                    return Err(e);
                }
            }
            statuses[dc_global] = if status.is_ok() {
                SectionStatus::Done
            } else {
                SectionStatus::Partial
            };
        }
        if self.storage.decoded_dc_global {
            self.run_dc_groups(sections, statuses, &dc, num)?;
        }
        if !self.storage.dc_groups.contains(&0) && !self.storage.finalized_dc {
            let options = PipelineOptions {
                use_slow_render_pipeline: self.storage.use_slow_rendering_pipeline,
                coalescing: self.storage.coalescing,
                render_spotcolors: self.storage.render_spotcolors,
                render_noise: true,
            };
            self.prepare_pipeline(options)?;
            // FinalizeDC: adaptive DC smoothing must happen between all DC and
            // AC group processing.
            if self.storage.header.0.encoding == FrameEncoding::VAR_DCT
                && self.storage.header.0.flags & FLAG_SKIP_ADAPTIVE_DC_SMOOTHING == 0
                && self.storage.header.0.flags & super::frame_header::FLAG_USE_DC_FRAME == 0
                && self.storage.decoded().borrow().jpeg_data.is_none()
            {
                let memory_manager = self.state.memory_manager();
                let shared = &mut self.state.shared_storage;
                // vardct kernels: HWY_DYNAMIC_DISPATCH(AdaptiveDCSmoothing).
                match super::hwy::decoder_target() {
                    Some(t) => super::compressed_dc_simd::adaptive_dc_smoothing_simd(
                        t,
                        memory_manager,
                        shared.quantizer.mul_dc(),
                        &mut shared.dc_storage,
                        &self.storage.header.0.chroma_subsampling,
                        self.storage.pool(),
                    )?,
                    None => super::compressed_dc::adaptive_dc_smoothing_in(
                        memory_manager,
                        shared.quantizer.mul_dc(),
                        &mut shared.dc_storage,
                        &self.storage.header.0.chroma_subsampling,
                        self.storage.pool(),
                    )?,
                }
            }
            self.storage.finalized_dc = true;
            self.allocate_output()?;
            if self.storage.progressive_detail >= JxlProgressiveDetail::DC {
                self.mark_sections(sections, statuses);
                return Ok(());
            }
        }
        if self.storage.finalized_dc && ac_global != num && !self.storage.decoded_ac_global {
            self.process_ac_global(&mut *sections[ac_global].br)?;
            self.storage.decoded_ac_global = true;
            statuses[ac_global] = SectionStatus::Done;
        }
        if self.storage.progressive_detail >= JxlProgressiveDetail::LAST_PASSES {
            // Only process the next progression step.
            let target = self.storage.next_num_passes_to_pause();
            for (g, count) in desired.iter_mut().enumerate() {
                *count = (*count).min(target.wrapping_sub(self.storage.passes[g] as usize));
            }
        }
        if self.storage.decoded_ac_global {
            // Mark all received AC groups as not complete yet.
            for (g, &count) in desired.iter().enumerate() {
                if count != 0 {
                    self.state.render_pipeline.as_mut().unwrap().clear_done(g);
                }
            }
            let job = AcGroupJob::Sections {
                desired: &desired,
                ac: &ac,
                num,
            };
            self.run_ac_groups(sections, statuses, &job)?;
        }
        self.mark_sections(sections, statuses);
        Ok(())
    }
    fn flush(&mut self) -> Status {
        let h = &self.storage.header.0;
        let mut has_blending =
            h.blending_info.mode != BlendMode::REPLACE || h.custom_size_or_origin;
        for info in &h.extra_channel_blending_info {
            if info.mode != BlendMode::REPLACE {
                has_blending = true;
            }
        }
        // No early Flush() if blending is enabled.
        if has_blending && !self.storage.is_finalized {
            return Err(StatusCode::GenericError);
        }
        // No early Flush() - nothing to do - for a kSkipProgressive frame.
        if h.frame_type == FrameType::SKIP_PROGRESSIVE && !self.storage.is_finalized {
            return Ok(());
        }
        if self.storage.decoded().borrow().jpeg_data.is_some() {
            // Nothing to do.
            return Ok(());
        }
        self.allocate_output()?;
        let num_passes = self.storage.header.0.passes.num_passes as usize;
        let completely_decoded_ac_pass = *self.storage.passes.iter().min().unwrap() as usize;
        if completely_decoded_ac_pass < num_passes {
            // Not all AC is available yet: force a draw of all missing areas.
            for g in 0..self.storage.passes.len() {
                if (self.storage.passes[g] as usize) < num_passes {
                    self.state.render_pipeline.as_mut().unwrap().clear_done(g);
                }
            }
            let job = AcGroupJob::Flush {
                num_passes,
                dc_only: !self.storage.decoded_ac_global,
            };
            self.run_ac_groups(&mut [], &mut [], &job)?;
        }
        // Undo global modular transforms and copy int pixel buffers to floats.
        let pool = self.storage.pool();
        self.storage.modular.finalize_decoding(
            &self.storage.header.0,
            &self.state.shared_storage,
            &mut **self.state.render_pipeline.as_mut().unwrap(),
            pool,
            self.storage.is_finalized,
        )
    }
    fn finalize_frame(&mut self) -> Status {
        if self.storage.is_finalized {
            return Err(StatusCode::GenericError);
        }
        self.storage.is_finalized = true;
        if self.storage.decoded().borrow().jpeg_data.is_some() {
            return Ok(());
        }
        let pool = self.storage.pool();
        self.storage.modular.finalize_decoding(
            &self.storage.header.0,
            &self.state.shared_storage,
            &mut **self.state.render_pipeline.as_mut().unwrap(),
            pool,
            true,
        )?;
        if self.storage.header.0.can_be_referenced() {
            let mut references = self.state.shared_storage.reference_frames.borrow_mut();
            let info = &mut references[self.storage.header.0.save_as_reference as usize];
            info.frame
                .as_deref_mut()
                .expect("source requires an existing reference bundle")
                .move_from(&mut self.state.frame_storage_for_referencing.borrow_mut());
            if let Some(events) = &self.storage.write_trace {
                events
                    .borrow_mut()
                    .push(FrameWriteEvent::BundleMoveToReference {
                        slot: self.storage.header.0.save_as_reference as usize,
                    });
            }
            info.ib_is_in_xyb = self.storage.header.0.save_before_color_transform;
        }
        Ok(())
    }
}

/// The frame state DC group tasks read, shared by every task at once.
struct DcGroupShared<'s, 'm> {
    header: &'s FrameHeader<'m>,
    dim: FrameDimensions,
    /// The codec state's frame dimensions, which DecodeVarDCTDC and
    /// DecodeAcMetadata read.
    shared_dim: FrameDimensions,
    memory_manager: MemoryManagerPtr,
    modular: ModularGroupContext<'s>,
}

/// The frame state DC group tasks write, entered one section at a time.
struct DcGroupExclusive<'e, 'm, 'p, 'r, 'b> {
    state: &'e mut PassesDecoderState<'m, 'p>,
    full_image: &'e mut ModularImage,
    dc_groups: &'e mut Vec<u8>,
    sections: &'e mut [SectionInfo<'r, 'b>],
    statuses: &'e mut [SectionStatus],
}

/// ProcessDCGroup: each decode outside the exclusive section, each write
/// into the decoder's images in it, right after its decode.
fn process_dc_group(
    shared: &DcGroupShared<'_, '_>,
    exclusive: &ExclusiveSection<'_, DcGroupExclusive<'_, '_, '_, '_, '_>>,
    g: usize,
    reader: &mut BitReader<'_>,
) -> Status {
    let header = shared.header;
    let dc_rect = shared.shared_dim.dc_group_rect(g);
    if header.encoding == FrameEncoding::VAR_DCT
        && header.flags & super::frame_header::FLAG_USE_DC_FRAME == 0
    {
        let (image, multiplier) = shared.modular.decode_var_dct_dc_image(
            header,
            g,
            reader,
            shared.memory_manager,
            dc_rect,
        )?;
        exclusive.with(|e| {
            super::dec_modular::commit_var_dct_dc(header, dc_rect, &image, multiplier, e.state)
        });
    }
    let d = &shared.dim;
    let rect = Rect::new(
        (g % d.xsize_dc_groups) * d.dc_group_dim,
        (g / d.xsize_dc_groups) * d.dc_group_dim,
        d.dc_group_dim,
        d.dc_group_dim,
    );
    let pending = shared.modular.decode_group(
        header,
        rect,
        Some(reader),
        3,
        1000,
        &ModularStreamId::modular_dc(g),
        false,
        None,
        None,
        false,
        None,
    )?;
    exclusive.with(|e| pending.write_to(e.full_image))?;
    if header.encoding == FrameEncoding::VAR_DCT {
        let metadata =
            shared
                .modular
                .decode_ac_metadata_image(g, reader, shared.memory_manager, dc_rect)?;
        exclusive.with(|e| {
            super::dec_modular::commit_ac_metadata(header, dc_rect, &metadata, e.state)
        })?;
    } else if header.loop_filter.epf_iters > 0 {
        exclusive.with(|e| {
            super::image_ops::fill_image(
                super::epf::INV_SIGMA_NUM / header.loop_filter.epf_sigma_for_modular,
                &mut e.state.sigma.borrow_mut(),
            );
        });
    }
    exclusive.with(|e| e.dc_groups[g] = 1);
    Ok(())
}

/// The frame state AC group tasks read, shared by every task at once (port
/// ADR 0003, "Concurrent decoder tasks"). The compiler checks it is `Sync`.
struct AcGroupShared<'s, 'm> {
    header: &'s FrameHeader<'m>,
    dim: &'s FrameDimensions,
    memory_manager: MemoryManagerPtr,
    group: GroupDecoderShared<'s>,
    code: &'s [ANSCode],
    context_map: &'s [Vec<u8>],
    x_dm_multiplier: f32,
    b_dm_multiplier: f32,
    quant_biases: &'s [f32; 4],
    used_acs: &'s std::sync::atomic::AtomicU32,
    modular: ModularGroupContext<'s>,
    visible_frame_index: usize,
    nonvisible_frame_index: usize,
    is_jpeg: bool,
    // JPEG output writes owners the tasks share, and a DC frame's DC image
    // is borrowed per group; those groups run their whole body in the
    // exclusive section.
    serial: bool,
    coefficient_type: AcType,
    /// The AC image's rows by group, empty when the frame keeps no
    /// coefficients.
    coefficient_rows: Vec<std::sync::Mutex<[super::dct_util::AcPtrMut<'s>; 3]>>,
    /// The low-memory pipeline's render view when the tasks render
    /// concurrently; its storage is `AcGroupExclusive::render_storage`.
    render: Option<
        super::render_pipeline::low_memory_render_pipeline::RenderCx<
            's,
            dyn RenderPipelineStage + Sync + 's,
        >,
    >,
}

/// The frame state AC group tasks write, entered one section at a time.
struct AcGroupExclusive<'e, 'm, 'p, 'r, 'b> {
    /// The DC frames' cell and index when the DC image is a DC frame's.
    dc_frame: Option<(&'e super::passes_state::SharedDcFrames, usize)>,
    /// The pipeline, unless the tasks render concurrently.
    pipeline: Option<&'e mut (dyn RenderPipeline<'p> + 'p)>,
    /// The concurrent render's storage (input planes, per-thread buffers,
    /// borders, completed passes).
    render_storage:
        Option<super::render_pipeline::low_memory_render_pipeline::ConcurrentStorage<'e>>,
    upsampler8x: Option<&'e mut (dyn RenderPipelineStage + 'static)>,
    decoded: &'e crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>,
    group_caches: &'e mut Vec<GroupDecCache>,
    use_task_id: &'e mut bool,
    passes: &'e mut Vec<u8>,
    full_image: &'e mut ModularImage,
    sections: &'e mut [SectionInfo<'r, 'b>],
    statuses: &'e mut [SectionStatus],
}

/// The per-group work of one `run_ac_groups` call.
enum AcGroupJob<'j> {
    /// ProcessSections: `desired[g]` new passes from `ac[g]`.
    Sections {
        desired: &'j [usize],
        ac: &'j [Vec<usize>],
        num: usize,
    },
    /// Flush: a forced draw of every incomplete group.
    Flush { num_passes: usize, dc_only: bool },
}

/// PrepareStorage, the init of both AC RunOnPool calls.
fn prepare_storage(
    shared: &AcGroupShared<'_, '_>,
    exclusive: &mut AcGroupExclusive<'_, '_, '_, '_, '_>,
    threads: usize,
) -> Status {
    let tasks = exclusive.passes.len();
    let size = threads.min(tasks);
    if size > exclusive.group_caches.len() {
        exclusive
            .group_caches
            .resize_with(size, GroupDecCache::default);
    }
    *exclusive.use_task_id = threads > tasks;
    // Original full-image VarDCT/noise paths retain group input owners.
    let use_group_ids = shared.modular.use_full_image()
        && (shared.header.encoding == FrameEncoding::VAR_DCT
            || shared.header.flags & super::frame_header::FLAG_NOISE != 0);
    if let Some(storage) = &mut exclusive.render_storage {
        shared
            .render
            .as_ref()
            .unwrap()
            .prepare_for_threads(size, use_group_ids, storage.s)?;
    } else if let Some(p) = &mut exclusive.pipeline {
        p.prepare_for_threads(size, use_group_ids)?;
    }
    exclusive
        .upsampler8x
        .as_mut()
        .unwrap()
        .prepare_for_threads(threads)
}

impl AcGroupJob<'_> {
    /// The task body of both AC RunOnPool calls.
    fn run(
        &self,
        shared: &AcGroupShared<'_, '_>,
        exclusive: &ExclusiveSection<'_, AcGroupExclusive<'_, '_, '_, '_, '_>>,
        g: usize,
        thread: usize,
    ) -> Status {
        match *self {
            Self::Sections { desired, ac, num } => {
                if desired[g] == 0 {
                    // No new AC pass, nothing to do.
                    return Ok(());
                }
                let first = exclusive.with(|e| e.passes[g]) as usize;
                for i in 0..desired[g] {
                    if ac[g][first + i] == num {
                        return Err(StatusCode::GenericError);
                    }
                }
                process_ac_group(
                    shared, exclusive, g, &ac[g], desired[g], thread, false, false,
                )?;
                exclusive.with(|e| {
                    for i in 0..desired[g] {
                        e.statuses[ac[g][first + i]] = SectionStatus::Done;
                    }
                });
                Ok(())
            }
            Self::Flush {
                num_passes,
                dc_only,
            } => {
                if exclusive.with(|e| e.passes[g]) as usize == num_passes {
                    // This group was drawn already, nothing to do.
                    return Ok(());
                }
                process_ac_group(shared, exclusive, g, &[], 0, thread, true, dc_only)
            }
        }
    }
}

/// A group's lock on its accumulated coefficients, or their absence.
enum GroupLock<'g, 's> {
    Empty(AcType),
    Rows(std::sync::MutexGuard<'g, [super::dct_util::AcPtrMut<'s>; 3]>),
}
impl GroupLock<'_, '_> {
    fn view(&mut self) -> super::dct_util::GroupCoefficients<'_> {
        use super::dct_util::{AcPtrMut, GroupCoefficients};
        match self {
            Self::Empty(kind) => GroupCoefficients::Empty(*kind),
            Self::Rows(rows) => GroupCoefficients::Rows(rows.each_mut().map(|row| match row {
                AcPtrMut::I16(values) => AcPtrMut::I16(&mut values[..]),
                AcPtrMut::I32(values) => AcPtrMut::I32(&mut values[..]),
            })),
        }
    }
}
/// Group `g`'s coefficients: its row lock, uncontended, since only `g`'s task
/// takes it.
fn group_coefficients<'g, 's>(shared: &'g AcGroupShared<'s, '_>, g: usize) -> GroupLock<'g, 's> {
    match shared.coefficient_rows.get(g) {
        Some(rows) => GroupLock::Rows(
            rows.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ),
        None => GroupLock::Empty(shared.coefficient_type),
    }
}

/// The owners one AC group task moves out of the exclusive state to decode
/// outside it: the lent pipeline input, its group cache and its pass
/// readers.
struct AcGroupOwned<'x, 'p, 'b> {
    input: RenderPipelineInput<'x, 'p>,
    cache: GroupDecCache,
    readers: Vec<BitReader<'b>>,
    location: usize,
    pass0: usize,
    /// The body's result when it ran in the lending section.
    decoded: Option<StatusOr<(bool, bool)>>,
}

// ProcessACGroup. `sections[indices[pass]]` supplies each new pass reader;
// Flush passes no sections, zero passes and force_draw. Under a runner the
// group decodes concurrently with the other tasks (port ADR 0003,
// "Concurrent decoder tasks"): one exclusive section lends it its pipeline
// input, group cache and readers, it decodes from the shared state into
// them, writes its full-image rects in short sections, and a last section
// returns the owners; the group then renders on this thread when the
// pipeline renders concurrently. JPEG output, the DC image of a DC frame
// that reads another, the 8x-upsampled first draw (whose body runs in the
// lending section) and a pipeline that cannot lend its input run the whole
// body in one exclusive section instead.
#[expect(
    clippy::too_many_arguments,
    reason = "Keep the original group, reader, pass, thread and draw parameters."
)]
fn process_ac_group(
    shared: &AcGroupShared<'_, '_>,
    exclusive: &ExclusiveSection<'_, AcGroupExclusive<'_, '_, '_, '_, '_>>,
    g: usize,
    indices: &[usize],
    num_passes: usize,
    thread: usize,
    force_draw: bool,
    dc_only: bool,
) -> Status {
    let lent = exclusive.with(|e| {
        // GetStorageLocation.
        let location = if *e.use_task_id { g } else { thread };
        let pass0 = e.passes[g] as usize;
        let total = shared.header.passes.num_passes as usize;
        let draws_upsampled_dc = shared.header.encoding == FrameEncoding::VAR_DCT
            && num_passes == 0
            && pass0 == 0
            && (num_passes + pass0 == total || force_draw);
        if let Some(storage) = &mut e.render_storage {
            // Concurrent rendering: lend the input from the split pipeline.
            // The 8x-upsampled first draw needs the shared upsampler, so its
            // body runs here, in this section.
            let render = shared.render.as_ref().unwrap();
            storage.check_group(g);
            let buffers = render.prepare_buffers_impl(g, location, storage.s.use_group_ids());
            let set = buffers.first().map_or(0, |b| b.0);
            let planes = storage.s.take_input_planes(set);
            let mut input = RenderPipelineInput::lent(g, location, buffers, set, planes);
            let mut readers: Vec<_> = (pass0..pass0 + num_passes)
                .map(|i| std::mem::take(&mut *e.sections[indices[i]].br))
                .collect();
            let mut cache = std::mem::take(&mut e.group_caches[location]);
            let decoded = draws_upsampled_dc.then(|| {
                let full_image = &mut *e.full_image;
                decode_ac_group_body(
                    shared,
                    &shared.group,
                    g,
                    &mut readers,
                    num_passes,
                    location,
                    pass0,
                    force_draw,
                    dc_only,
                    &mut cache,
                    &mut input,
                    &mut group_coefficients(shared, g),
                    e.upsampler8x.as_deref_mut(),
                    None,
                    &mut |pending| pending.write_to(full_image),
                )
            });
            return Ok(AcGroupOwned {
                input,
                cache,
                readers,
                location,
                pass0,
                decoded,
            });
        }
        let input = if shared.serial || draws_upsampled_dc {
            None
        } else {
            e.pipeline.as_mut().unwrap().lend_input_buffers(g, location)
        };
        let Some(input) = input else {
            return Err(process_ac_group_serial(
                shared, e, g, indices, num_passes, location, pass0, force_draw, dc_only,
            ));
        };
        let readers = (pass0..pass0 + num_passes)
            .map(|i| std::mem::take(&mut *e.sections[indices[i]].br))
            .collect();
        Ok(AcGroupOwned {
            input,
            cache: std::mem::take(&mut e.group_caches[location]),
            readers,
            location,
            pass0,
            decoded: None,
        })
    });
    let mut owned = match lent {
        Ok(owned) => owned,
        Err(status) => return status,
    };
    let decoded = match owned.decoded.take() {
        Some(decoded) => decoded,
        None => decode_ac_group_body(
            shared,
            &shared.group,
            g,
            &mut owned.readers,
            num_passes,
            owned.location,
            owned.pass0,
            force_draw,
            dc_only,
            &mut owned.cache,
            &mut owned.input,
            &mut group_coefficients(shared, g),
            None,
            None,
            &mut |pending| exclusive.with(|e| pending.write_to(e.full_image)),
        ),
    };
    if shared.render.is_some() {
        return finish_ac_group_concurrent(
            shared, exclusive, g, indices, num_passes, force_draw, owned, decoded,
        );
    }
    exclusive.with(|e| {
        let AcGroupOwned {
            input,
            cache,
            readers,
            location,
            pass0,
            ..
        } = owned;
        for (i, reader) in (pass0..pass0 + num_passes).zip(readers) {
            *e.sections[indices[i]].br = reader;
        }
        e.group_caches[location] = cache;
        let pipeline = e.pipeline.as_mut().unwrap();
        let (should_run_pipeline, modular_ready) = match decoded {
            Ok(ready) => ready,
            Err(status) => {
                pipeline.return_input_buffers(input, false)?;
                return Err(status);
            }
        };
        e.passes[g] = e.passes[g].wrapping_add(num_passes as u8);
        let done = !shared.modular.use_full_image()
            && !shared.is_jpeg
            && should_run_pipeline
            && modular_ready;
        pipeline.return_input_buffers(input, done)?;
        if !shared.modular.use_full_image()
            && !shared.is_jpeg
            && !(should_run_pipeline && modular_ready)
            && force_draw
        {
            return Err(StatusCode::GenericError);
        }
        Ok(())
    })
}

/// The end of ProcessACGroup under concurrent rendering: one section returns
/// the readers and the cache and counts the pass; the group then renders on
/// this thread through the shared render view, entering the pipeline's
/// storage only for its border copies and buffer lending; a last section
/// returns its input planes.
#[expect(
    clippy::too_many_arguments,
    reason = "Keep the original group, reader, pass and draw parameters."
)]
fn finish_ac_group_concurrent<'p, 'b>(
    shared: &AcGroupShared<'_, '_>,
    exclusive: &ExclusiveSection<'_, AcGroupExclusive<'_, '_, 'p, '_, 'b>>,
    g: usize,
    indices: &[usize],
    num_passes: usize,
    force_draw: bool,
    owned: AcGroupOwned<'_, 'p, 'b>,
    decoded: StatusOr<(bool, bool)>,
) -> Status {
    let AcGroupOwned {
        input,
        cache,
        readers,
        location,
        pass0,
        ..
    } = owned;
    let (_, thread, set, mut planes) = input.into_lent();
    let render = shared.render.as_ref().unwrap();
    let ready = exclusive.with(|e| {
        for (i, reader) in (pass0..pass0 + num_passes).zip(readers) {
            *e.sections[indices[i]].br = reader;
        }
        e.group_caches[location] = cache;
        let storage = e.render_storage.as_mut().unwrap();
        let (should_run_pipeline, modular_ready) = decoded?;
        e.passes[g] = e.passes[g].wrapping_add(num_passes as u8);
        let done = !shared.modular.use_full_image()
            && !shared.is_jpeg
            && should_run_pipeline
            && modular_ready;
        if done {
            // RenderPipelineInput::Done: InputReady's count, then
            // ProcessBuffers below.
            storage.input_ready(g)?;
        }
        Ok((done, should_run_pipeline && modular_ready))
    });
    let status = match ready {
        Ok((true, _)) => render.process_buffers_with(g, thread, &mut planes, &mut |f| {
            exclusive.with(|e| f(e.render_storage.as_mut().unwrap().s))
        }),
        Ok((false, ready)) => {
            if !shared.modular.use_full_image() && !shared.is_jpeg && !ready && force_draw {
                Err(StatusCode::GenericError)
            } else {
                Ok(())
            }
        }
        Err(status) => Err(status),
    };
    exclusive.with(|e| {
        e.render_storage
            .as_mut()
            .unwrap()
            .s
            .restore_input_planes(set, planes)
    });
    status
}

/// ProcessACGroup with every step in the caller's exclusive section.
#[expect(
    clippy::too_many_arguments,
    reason = "Keep the original group, reader, pass, thread and draw parameters."
)]
fn process_ac_group_serial(
    shared: &AcGroupShared<'_, '_>,
    e: &mut AcGroupExclusive<'_, '_, '_, '_, '_>,
    g: usize,
    indices: &[usize],
    num_passes: usize,
    location: usize,
    pass0: usize,
    force_draw: bool,
    dc_only: bool,
) -> Status {
    let mut input = e.pipeline.as_mut().unwrap().get_input_buffers(g, location);
    let mut readers: Vec<_> = (pass0..pass0 + num_passes)
        .map(|i| std::mem::take(&mut *e.sections[indices[i]].br))
        .collect();
    let decoded = {
        let mut bundle = shared.is_jpeg.then(|| e.decoded.borrow_mut());
        let full_image = &mut *e.full_image;
        let frames = e.dc_frame.map(|(frames, i)| (frames.borrow(), i));
        let group = frames
            .as_ref()
            .map(|(frames, i)| shared.group.with_dc(&frames[*i]));
        decode_ac_group_body(
            shared,
            group.as_ref().unwrap_or(&shared.group),
            g,
            &mut readers,
            num_passes,
            location,
            pass0,
            force_draw,
            dc_only,
            &mut e.group_caches[location],
            &mut input,
            &mut group_coefficients(shared, g),
            e.upsampler8x.as_deref_mut(),
            bundle.as_mut().and_then(|b| b.jpeg_data.as_deref_mut()),
            &mut |pending| pending.write_to(full_image),
        )
    };
    for (i, reader) in (pass0..pass0 + num_passes).zip(readers) {
        *e.sections[indices[i]].br = reader;
    }
    let (should_run_pipeline, modular_ready) = decoded?;
    e.passes[g] = e.passes[g].wrapping_add(num_passes as u8);
    if !shared.modular.use_full_image() && !shared.is_jpeg {
        if should_run_pipeline && modular_ready {
            input.done()?;
        } else if force_draw {
            return Err(StatusCode::GenericError);
        }
    }
    Ok(())
}

/// The decoding steps of ProcessACGroup, up to and including the noise
/// input: the VarDCT group, each modular pass (its full-image writes through
/// `write_full_image`) and PrepareNoiseInput. Returns `should_run_pipeline`
/// and `modular_ready`.
#[expect(
    clippy::too_many_arguments,
    reason = "Keep the original group, reader, pass, thread and draw parameters."
)]
fn decode_ac_group_body(
    shared: &AcGroupShared<'_, '_>,
    group: &GroupDecoderShared<'_>,
    g: usize,
    readers: &mut [BitReader<'_>],
    num_passes: usize,
    thread: usize,
    pass0: usize,
    force_draw: bool,
    dc_only: bool,
    cache: &mut GroupDecCache,
    input: &mut RenderPipelineInput<'_, '_>,
    coefficients: &mut GroupLock<'_, '_>,
    upsampler8x: Option<&mut (dyn RenderPipelineStage + 'static)>,
    jpeg_data: Option<&mut super::jpeg::jpeg_data::JpegData>,
    write_full_image: &mut dyn FnMut(PendingGroupWrite) -> Status,
) -> StatusOr<(bool, bool)> {
    let d = shared.dim;
    let header = shared.header;
    let rect = Rect::new(
        (g % d.xsize_groups) * d.group_dim,
        (g / d.xsize_groups) * d.group_dim,
        d.group_dim,
        d.group_dim,
    );
    let mut should_run_pipeline = true;
    if header.encoding == FrameEncoding::VAR_DCT {
        cache.init_once_in(
            shared.memory_manager,
            header.passes.num_passes as usize,
            shared.used_acs.load(std::sync::atomic::Ordering::SeqCst) as usize,
        )?;
        let group_state = AcGroupDecoderView {
            shared: group,
            code: shared.code,
            context_map: shared.context_map,
            coefficients: coefficients.view(),
            x_dm_multiplier: shared.x_dm_multiplier,
            b_dm_multiplier: shared.b_dm_multiplier,
            quant_biases: shared.quant_biases,
            upsampler8x,
        };
        decode_ac_group_shared(
            header,
            readers,
            num_passes,
            g,
            group_state,
            cache,
            thread,
            input,
            jpeg_data,
            pass0,
            force_draw,
            dc_only,
            Some(&mut should_run_pipeline),
        )?;
    }
    // Modular rectangles are not limited to the image here (DecodeGroup does).
    let mut modular_ready = false;
    let pass1 = if force_draw {
        header.passes.num_passes as usize
    } else {
        pass0 + num_passes
    };
    for i in pass0..pass1 {
        let (min, max) = header.passes.get_downsampling_bracket(i);
        let mut modular_pass_ready = true;
        let pending = if i < pass0 + num_passes {
            shared.modular.decode_group(
                header,
                rect,
                Some(&mut readers[i - pass0]),
                min,
                max,
                &ModularStreamId::modular_ac(g, i),
                false,
                Some(shared.group.matrices),
                Some(&mut *input),
                false,
                Some(&mut modular_pass_ready),
            )?
        } else {
            shared.modular.decode_group(
                header,
                rect,
                None,
                min,
                max,
                &ModularStreamId::modular_ac(g, i),
                true,
                Some(shared.group.matrices),
                Some(&mut *input),
                false,
                Some(&mut modular_pass_ready),
            )?
        };
        write_full_image(pending)?;
        if modular_pass_ready {
            modular_ready = true;
        }
    }
    if header.flags & super::frame_header::FLAG_NOISE != 0 {
        super::dec_noise::prepare_noise_input(
            shared.visible_frame_index,
            shared.nonvisible_frame_index,
            d,
            header,
            g,
            input,
        );
    }
    Ok((should_run_pipeline, modular_ready))
}

impl<'m, 'p> FrameDecoder<'m, 'p> {
    /// `modular_memory_manager` is the source's `dec_state_->memory_manager()`
    /// given to the modular frame decoder at construction.
    fn with_profile(
        metadata: &'m super::image_metadata::CodecMetadata,
        memory_manager: *const JxlMemoryManager,
        pool: *const ThreadPool,
        modular_memory_manager: MemoryManagerPtr,
        use_slow_rendering_pipeline: bool,
        profile: DecodeProfile,
    ) -> Self {
        Self {
            memory_manager,
            metadata,
            pool,
            output: None,
            header: AdmittedHeader(std::sync::Arc::new(FrameHeader::new(Some(metadata)))),
            admitted: false,
            dim: FrameDimensions::default(),
            modular: ModularFrameDecoder::new_in(modular_memory_manager),
            render_spotcolors: true,
            coalescing: true,
            toc: Vec::new(),
            section_sizes_sum: 0,
            processed: Vec::new(),
            passes: Vec::new(),
            dc_groups: Vec::new(),
            decoded_dc_global: false,
            decoded_ac_global: false,
            finalized_dc: true,
            num_sections_done: 0,
            is_finalized: true,
            allocated: false,
            group_caches: Vec::new(),
            use_task_id: false,
            use_slow_rendering_pipeline,
            progressive_detail: JxlProgressiveDetail::FRAMES,
            passes_to_pause: Vec::new(),
            profile,
            write_trace: None,
        }
    }
    /// The FrameDecoder constructor. Metadata must outlive the decoder; the
    /// state passed to each call is the source's `dec_state`. Metadata outside
    /// the admitted sequence profile returns Unsupported.
    /// `use_slow_rendering_pipeline` selects the simple (true) or low-memory
    /// (false) render pipeline, as the original constructor flag does.
    ///
    /// # Safety
    /// For every `PassesDecoderState` passed to this decoder, until each render
    /// pipeline built during those calls is destroyed or replaced:
    /// - every present main/extra output descriptor (see `set_image_output`)
    ///   must satisfy `WriteToOutputStage::new`'s buffer and callback contract;
    /// - `memory_manager`, when such a descriptor is present, must be null or
    ///   satisfy that same contract's manager requirements;
    /// - `memory_manager` is the manager of every such `PassesDecoderState`:
    ///   null, or a manager satisfying `MemoryManagerPtr::from_raw` until this
    ///   decoder and every owner allocated through it are dropped;
    /// - an output encoding with `cms_set` must satisfy `get_cms_stage`'s CMS
    ///   callback contract.
    ///
    /// `pool` is null or a ThreadPool that stays valid, unmoved and unmutated
    /// while this decoder is used. Its RunOnPool tasks may call the output
    /// callbacks from any runner thread, one at a time.
    pub unsafe fn new(
        metadata: &'m super::image_metadata::CodecMetadata,
        memory_manager: *const JxlMemoryManager,
        pool: *const ThreadPool,
        use_slow_rendering_pipeline: bool,
    ) -> Result<Self, StatusCode> {
        admit_sequence_metadata(metadata)?;
        // SAFETY: The caller's contract above is from_raw's for this manager.
        let modular_memory_manager = unsafe { MemoryManagerPtr::from_raw(memory_manager) };
        Ok(Self::with_profile(
            metadata,
            memory_manager,
            pool,
            modular_memory_manager,
            use_slow_rendering_pipeline,
            DecodeProfile::Sequence,
        ))
    }
    fn scope<'s>(
        &'s mut self,
        state: &'s mut PassesDecoderState<'m, 'p>,
    ) -> Result<FrameDecoderScope<'s, 'm, 'p>, StatusCode> {
        if !self.admitted {
            return Err(StatusCode::Unsupported);
        }
        Ok(FrameDecoderScope {
            state,
            storage: self,
        })
    }
    /// Retain allocation and row-write checkpoints for test observation.
    pub fn set_write_trace(&mut self, trace: Option<FrameWriteTrace>) {
        self.write_trace = trace;
    }
    pub fn set_render_spotcolors(&mut self, rsc: bool) {
        self.render_spotcolors = rsc;
    }
    pub fn set_coalescing(&mut self, c: bool) {
        self.coalescing = c;
    }
    /// Read the FrameHeader and table of contents. A successfully parsed header
    /// outside the admitted profile returns Unsupported.
    pub fn init_frame(
        &mut self,
        state: &mut PassesDecoderState<'m, 'p>,
        br: &mut BitReader<'_>,
        decoded: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>>,
        is_preview: bool,
    ) -> Status {
        self.init_frame_source(state, br, FrameOutput::Owned(decoded), is_preview, None)?;
        self.admit()
    }
    /// Like [`Self::init_frame`], invoking `on_header` with the parsed frame
    /// dimensions immediately after the frame header has been completely read
    /// in bounds, before TOC allocation or parsing begins.
    pub fn init_frame_with_header_check(
        &mut self,
        state: &mut PassesDecoderState<'m, 'p>,
        br: &mut BitReader<'_>,
        decoded: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>>,
        is_preview: bool,
        mut on_header: impl FnMut(&FrameDimensions) -> Status,
    ) -> Status {
        self.init_frame_source(
            state,
            br,
            FrameOutput::Owned(decoded),
            is_preview,
            Some(&mut on_header),
        )?;
        self.admit()
    }
    // The original InitFrame body, before profile admission.
    #[expect(
        clippy::manual_is_multiple_of,
        reason = "Mirror the source modulo test."
    )]
    fn init_frame_source(
        &mut self,
        state: &mut PassesDecoderState<'m, 'p>,
        br: &mut BitReader<'_>,
        decoded: FrameOutput<'p, 'm>,
        is_preview: bool,
        on_header: Option<&mut dyn FnMut(&FrameDimensions) -> Status>,
    ) -> Status {
        self.output = Some(decoded);
        // JXL_ENSURE(is_finalized_) leaves the current frame unchanged.
        if !self.is_finalized {
            return Err(StatusCode::GenericError);
        }
        self.admitted = false;
        // Reset the dequantization matrices to their default values.
        state.shared_storage.matrices = DequantMatrices::default();
        let mut header = FrameHeader::new(Some(self.metadata));
        header.nonserialized_is_preview = is_preview;
        let read = read_frame_header(br, &mut header);
        self.header = AdmittedHeader(std::sync::Arc::new(header));
        read?;
        let header = &self.header.0;
        self.dim = header.to_frame_dimensions();
        if let Some(check) = on_header {
            // Never reject on garbage bits read past EOF: let the caller
            // request more input if the header itself was truncated.
            if br.all_reads_within_bounds().is_err() {
                return Err(StatusCode::NotEnoughBytes);
            }
            check(&self.dim)?;
        }
        let num_passes = header.passes.num_passes as usize;
        let num_groups = self.dim.num_groups;
        // If the previous frame was not a kRegularFrame, `decoded` may have
        // different dimensions; reset it to avoid errors.
        {
            let mut decoded = self.decoded().borrow_mut();
            decoded.color_mut().assign(Image3::default());
            super::base::libcpp_vector::clear(decoded.extra_channels_mut());
            if let Some(events) = &self.write_trace {
                events.borrow_mut().push(FrameWriteEvent::BundleClear {
                    target: FrameWriteTarget::Output,
                });
            }
            decoded.duration = header.animation_frame.duration;
        }
        if !header.nonserialized_is_preview
            && (header.is_last || header.animation_frame.duration > 0)
            && (header.frame_type == FrameType::REGULAR
                || header.frame_type == FrameType::SKIP_PROGRESSIVE)
        {
            state.visible_frame_index = state.visible_frame_index.wrapping_add(1);
            state.nonvisible_frame_index = 0;
        } else {
            state.nonvisible_frame_index = state.nonvisible_frame_index.wrapping_add(1);
        }
        // Read the TOC.
        let toc_entries = num_toc_entries(num_groups, self.dim.num_dc_groups, num_passes);
        let mut sizes = Vec::new();
        let mut permutation = Vec::new();
        let memory_manager = self.decoded().borrow().memory_manager();
        read_toc(
            memory_manager,
            toc_entries,
            br,
            &mut sizes,
            &mut permutation,
        )?;
        let have_permutation = !permutation.is_empty();
        self.toc.resize(toc_entries, TocEntry::default());
        self.section_sizes_sum = 0;
        for i in 0..toc_entries {
            self.toc[i].size = sizes[i] as usize;
            let index = if have_permutation {
                permutation[i] as usize
            } else {
                i
            };
            self.toc[index].id = i;
            let next = self.section_sizes_sum.wrapping_add(self.toc[i].size as u64);
            if next < self.section_sizes_sum {
                return Err(StatusCode::GenericError);
            }
            self.section_sizes_sum = next;
        }
        if br.total_bits_consumed() % 8 != 0 {
            return Err(StatusCode::GenericError);
        }
        let group_codes_begin = br.total_bits_consumed() / 8;
        if self.toc.is_empty() {
            return Err(StatusCode::GenericError);
        }
        // Overflow check.
        if (group_codes_begin as u64).wrapping_add(self.section_sizes_sum)
            < group_codes_begin as u64
        {
            return Err(StatusCode::GenericError);
        }
        Ok(())
    }
    // Profile admission of a successfully parsed header.
    fn admit(&mut self) -> Status {
        let header = self.header.0.as_ref();
        let admitted = match self.profile {
            DecodeProfile::VarDct => AdmittedHeader::admit_vardct(header),
            DecodeProfile::LosslessThunder => AdmittedHeader::admit(header),
            DecodeProfile::Modular => AdmittedHeader::admit_modular(header),
            DecodeProfile::Sequence => AdmittedHeader::admit_sequence(header),
            DecodeProfile::Jpeg => Ok(()),
        };
        self.admitted = admitted.is_ok();
        admitted
    }
    /// InitFrameOutput: initialize shared/decoder state and the frame's own
    /// section, pass and group bookkeeping.
    pub fn init_frame_output(&mut self, state: &mut PassesDecoderState<'m, 'p>) -> Status {
        self.scope(state)?.init_output()
    }
    /// ProcessSections over `sections`, filling one status per section. Each
    /// reader must contain exactly its section's bytes.
    pub fn process_sections(
        &mut self,
        state: &mut PassesDecoderState<'m, 'p>,
        sections: &mut [SectionInfo<'_, '_>],
        section_status: &mut [SectionStatus],
    ) -> Status {
        assert_eq!(sections.len(), section_status.len());
        if sections.is_empty() {
            // Nothing to process.
            return Ok(());
        }
        self.scope(state)?
            .process_sections(sections, section_status)
    }
    /// Flush all data decoded so far to pixels. The source requires a decoded
    /// DC (HasDecodedDC); decode.cc checks it before calling.
    pub fn flush(&mut self, state: &mut PassesDecoderState<'m, 'p>) -> Status {
        self.scope(state)?.flush()
    }
    /// FinalizeFrame; must be called exactly once per frame after all
    /// ProcessSections calls.
    pub fn finalize_frame(&mut self, state: &mut PassesDecoderState<'m, 'p>) -> Status {
        self.scope(state)?.finalize_frame()
    }
    fn has_dc_group_to_decode(&self) -> bool {
        self.dc_groups.contains(&0)
    }
    fn has_everything(&self) -> bool {
        if !self.decoded_dc_global {
            return false;
        }
        if !self.decoded_ac_global {
            return false;
        }
        if self.has_dc_group_to_decode() {
            return false;
        }
        for &nb_passes in &self.passes {
            if (nb_passes as u32) < self.header.0.passes.num_passes {
                return false;
            }
        }
        true
    }
    /// Reference ids this frame depends on as a bit mask: bits 0-3 for patch
    /// and blending references, bits 4-7 for DC frames. Valid after all
    /// ProcessSections calls and before FinalizeFrame.
    pub fn references(&self, state: &PassesDecoderState<'m, 'p>) -> i32 {
        if self.is_finalized {
            return 0;
        }
        if !self.has_everything() {
            return 0;
        }
        let h = &self.header.0;
        let mut result = 0;
        // Blending.
        if h.frame_type == FrameType::REGULAR || h.frame_type == FrameType::SKIP_PROGRESSIVE {
            let cropped = h.custom_size_or_origin;
            if cropped || h.blending_info.mode != BlendMode::REPLACE {
                result |= 1 << h.blending_info.source;
            }
            for info in &h.extra_channel_blending_info {
                if cropped || info.mode != BlendMode::REPLACE {
                    result |= 1 << info.source;
                }
            }
        }
        // Patches.
        if h.flags & super::frame_header::FLAG_PATCHES != 0 {
            result |= state
                .shared()
                .image_features
                .patches
                .borrow()
                .get_references();
        }
        // DC level: reads from the next DC level.
        if h.flags & super::frame_header::FLAG_USE_DC_FRAME != 0 {
            let dc_level = h.dc_level + 1;
            result |= 16 << (dc_level - 1);
        }
        result
    }
    /// SavedAs: the storage location bit of this frame, or 0.
    pub fn saved_as(header: &FrameHeader<'_>) -> i32 {
        frame_saved_as(header)
    }
    pub fn sum_section_sizes(&self) -> u64 {
        self.section_sizes_sum
    }
    pub fn toc(&self) -> &[TocEntry] {
        &self.toc
    }
    pub fn get_frame_header(&self) -> &FrameHeader<'m> {
        &self.header.0
    }
    /// Number of groups in this frame (`FrameDimensions::num_groups`),
    /// accounting for `group_size_shift`.
    pub fn num_groups(&self) -> usize {
        self.dim.num_groups
    }
    /// Number of pixels in this frame (`FrameDimensions::xsize * ysize`).
    pub fn frame_pixels(&self) -> u64 {
        u64::try_from(self.dim.xsize)
            .unwrap_or(u64::MAX)
            .saturating_mul(u64::try_from(self.dim.ysize).unwrap_or(u64::MAX))
    }
    /// Whether the DC image has been decoded (FinalizeDC has run).
    pub fn has_decoded_dc(&self) -> bool {
        self.finalized_dc
    }
    pub fn has_decoded_all(&self) -> bool {
        self.toc.len() == self.num_sections_done
    }
    pub fn num_complete_passes(&self) -> usize {
        *self
            .passes
            .iter()
            .min()
            .expect("source min_element requires an AC group") as usize
    }
    /// SetPauseAtProgressive; returns the progressive detail effective for the
    /// frame. Pause points accumulate as in the source.
    #[allow(clippy::needless_range_loop, reason = "Keep the source index loops.")]
    pub fn set_pause_at_progressive(
        &mut self,
        prog_detail: JxlProgressiveDetail,
    ) -> JxlProgressiveDetail {
        let h = &self.header.0;
        let single_section = self.dim.num_groups == 1 && h.passes.num_passes == 1;
        if h.frame_type != FrameType::SKIP_PROGRESSIVE
            // A single group and pass has no separate DC section.
            && !single_section
            // Extra channels and Modular DC do not support a DC pause.
            && self
                .decoded()
                .borrow()
                .metadata()
                .expect("source decoded bundle has metadata")
                .extra_channel_info
                .is_empty()
            && h.encoding == FrameEncoding::VAR_DCT
        {
            self.progressive_detail = prog_detail;
        } else {
            self.progressive_detail = JxlProgressiveDetail::FRAMES;
        }
        if self.progressive_detail >= JxlProgressiveDetail::PASSES {
            for i in 1..h.passes.num_passes {
                self.passes_to_pause.push(i as i32);
            }
        } else if self.progressive_detail >= JxlProgressiveDetail::LAST_PASSES {
            for i in 0..h.passes.num_downsample as usize {
                self.passes_to_pause.push(h.passes.last_pass[i] as i32 + 1);
            }
            // The format does not guarantee that these values are sorted.
            self.passes_to_pause.sort_unstable();
        }
        self.progressive_detail
    }
    pub fn next_num_passes_to_pause(&self) -> usize {
        let complete = self.num_complete_passes() as i32;
        let index = self
            .passes_to_pause
            .partition_point(|&value| value <= complete);
        match self.passes_to_pause.get(index) {
            Some(&value) => value as usize,
            None => usize::MAX,
        }
    }
    /// SetImageOutput: install the pixel callback or image buffer for the
    /// state's next PreparePipeline. `undo_orientation` applies the metadata
    /// orientation. The descriptors are subject to `FrameDecoder::new`'s
    /// contract.
    #[expect(
        clippy::too_many_arguments,
        reason = "Original SetImageOutput boundary."
    )]
    pub fn set_image_output(
        &self,
        state: &mut PassesDecoderState<'m, 'p>,
        pixel_callback: PixelCallback,
        image_buffer: *mut c_void,
        image_buffer_size: usize,
        xsize: usize,
        ysize: usize,
        format: JxlPixelFormat,
        bits_per_sample: usize,
        unpremul_alpha: bool,
        undo_orientation: bool,
    ) -> Status {
        state.width = xsize;
        state.height = ysize;
        state.main_output.format = format;
        state.main_output.bits_per_sample = bits_per_sample;
        state.main_output.callback = pixel_callback;
        state.main_output.buffer = image_buffer;
        state.main_output.buffer_size = image_buffer_size;
        state.main_output.stride = get_stride(xsize, format)?;
        let decoded = self.decoded().borrow();
        let metadata = decoded
            .metadata()
            .expect("source decoded bundle has metadata");
        let alpha = metadata.find(super::image_metadata::ExtraChannel::ALPHA);
        if alpha.is_some_and(|alpha| alpha.alpha_associated) && unpremul_alpha {
            state.unpremul_alpha = true;
        }
        if undo_orientation {
            state.undo_orientation = metadata.get_orientation();
            if state.undo_orientation.0 > 4 {
                std::mem::swap(&mut state.width, &mut state.height);
            }
        }
        state.extra_output.clear();
        Ok(())
    }
    /// AddExtraChannelOutput, subject to `FrameDecoder::new`'s contract.
    pub fn add_extra_channel_output(
        &mut self,
        state: &mut PassesDecoderState<'m, 'p>,
        buffer: *mut c_void,
        buffer_size: usize,
        xsize: usize,
        format: JxlPixelFormat,
        bits_per_sample: usize,
    ) -> Status {
        let out = ImageOutput {
            format,
            bits_per_sample,
            buffer,
            buffer_size,
            stride: get_stride(xsize, format)?,
            ..ImageOutput::default()
        };
        state.extra_output.push(out);
        Ok(())
    }
}

// FrameDecoder::BytesPerChannel.
fn bytes_per_channel(data_type: JxlDataType) -> usize {
    if data_type == JxlDataType::UINT8 {
        1
    } else if data_type == JxlDataType::FLOAT {
        4
    } else {
        2
    }
}
// FrameDecoder::GetStride with SafeMul and SafeRoundUpTo.
fn get_stride(xsize: usize, format: JxlPixelFormat) -> Result<usize, StatusCode> {
    let safe_mul = |a: usize, b: usize| -> Option<usize> {
        if a == 0 || b == 0 {
            return Some(0);
        }
        a.checked_mul(b)
    };
    let x_stride = safe_mul(
        bytes_per_channel(format.data_type),
        format.num_channels as usize,
    )
    .ok_or(StatusCode::GenericError)?;
    let y_stride = safe_mul(x_stride, xsize).ok_or(StatusCode::GenericError)?;
    if format.align < 2 {
        return Ok(y_stride);
    }
    let reminder = y_stride % format.align;
    if reminder == 0 {
        return Ok(y_stride);
    }
    y_stride
        .checked_add(format.align - reminder)
        .ok_or(StatusCode::GenericError)
}

impl LosslessThunderConfig {
    /// Decode a complete raw frame (header, TOC, all sections), with metadata
    /// supplied by this fixed configuration. This is not complete codestream
    /// decoding. Unsupported means the parsed header is outside the admitted
    /// profile; it does not stand in for an unported generic decoder branch.
    pub fn decode_frame<'m>(&'m self, bytes: &[u8]) -> LosslessThunderFrameDecode<'m> {
        // enable: a decoder entry point, inside the default dispatch scope
        // (port ADR 0004, "Scope of the selection").
        super::hwy::decoding(|| self.decode_frame_in_scope(bytes))
    }
    fn decode_frame_in_scope<'m>(&'m self, bytes: &[u8]) -> LosslessThunderFrameDecode<'m> {
        let output = crate::jxl::base::sync_cell::SyncRefCell::new(ImageBundle::new(Some(
            &self.metadata().m,
        )));
        let mut copied_header = None;
        let mut state = PassesDecoderState::new();
        let status = state
            .output_encoding_info
            .set_from_metadata(self.metadata())
            .and_then(|()| self.decode_frame_into(bytes, &mut state, &output, &mut copied_header));
        drop(state);
        LosslessThunderFrameDecode {
            status,
            image: output.into_inner(),
            header: copied_header,
        }
    }
    fn decode_frame_into<'m, 'p>(
        &'m self,
        bytes: &[u8],
        state: &mut PassesDecoderState<'m, 'p>,
        output: &'p crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>,
        copied_header: &mut Option<FrameHeader<'m>>,
    ) -> Status {
        decode_profile_frame_into(
            self.metadata(),
            bytes,
            state,
            output,
            copied_header,
            DecodeProfile::LosslessThunder,
        )
    }
}

/// Defined reader/section checkpoints of the original DecodeFrame caller.
/// An absent status denotes a source operation that was never reached.
#[derive(Default)]
pub struct FrameDecodeTrace {
    pub init_status: Option<Status>,
    pub output_status: Option<Status>,
    pub header_bits: usize,
    pub header_bounds: Option<Status>,
    pub header_close: Option<Status>,
    pub sections_status: Option<Status>,
    pub section_statuses: Vec<u8>,
    pub section_readers: Vec<(usize, Status)>,
    pub references: Option<i32>,
    pub has_decoded_dc: bool,
    pub has_decoded_all: bool,
    pub finalize_status: Option<Status>,
    pub write_events: Vec<FrameWriteEvent>,
}

pub struct SequenceFrameDecode<'m> {
    pub status: Status,
    pub header: Option<FrameHeader<'m>>,
    pub trace: FrameDecodeTrace,
}

/// The shared-state loop around the original DecodeFrame/InitFrame boundary.
/// Metadata is supplied once and borrowed unchanged by all frames. The output
/// and every retained pipeline writer share one bundle allocation owner.
/// This boundary admits NONE/XYB frames and every parsed YCbCr channel mode,
/// references, DC frames, animation and previews, including source early/late
/// extra-channel and main spatial upsampling, associated/subsampled alpha,
/// and all source-defined extra-channel types. Orientation/intrinsic metadata
/// stays attached to the bundle; external conversion applies orientation.
/// Every metadata color encoding, ICC profile and intensity target is
/// admitted. The output-encoding setters below perform the OutputEncodingInfo
/// operations that decode.cc's color-profile, CMS and intensity-target API
/// applies; that API's own argument and state checks belong to its caller.
/// With the simple pipeline, a frame whose source pipeline needs a CMS stage
/// returns Unsupported when its pipeline is prepared: that pipeline would
/// initialize the stage before its input sizes are defined. The low-memory
/// pipeline (`with_rendering_pipeline(metadata, false)`) admits such frames.
pub struct SequenceDecoder<'m> {
    state: PassesDecoderState<'m, 'm>,
    output: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>>,
    metadata: &'m super::image_metadata::CodecMetadata,
    use_slow_rendering_pipeline: bool,
}
// Metadata admission of the sequence profile. Every color encoding, ICC
// profile and intensity target is admitted; with the simple pipeline, a frame
// that needs a CMS stage returns Unsupported when its pipeline is prepared.
fn admit_sequence_metadata(metadata: &super::image_metadata::CodecMetadata) -> Status {
    let m = &metadata.m;
    if !(1..=32).contains(&m.bit_depth.bits_per_sample)
        || m.num_extra_channels as usize != m.extra_channel_info.len()
    {
        return Err(StatusCode::Unsupported);
    }
    Ok(())
}

impl<'m> SequenceDecoder<'m> {
    /// Decode with the original simple pipeline (use_slow_rendering_pipeline).
    pub fn new(metadata: &'m super::image_metadata::CodecMetadata) -> Result<Self, StatusCode> {
        Self::with_rendering_pipeline(metadata, true)
    }
    /// Construct every frame's FrameDecoder with the given original
    /// use_slow_rendering_pipeline flag; false selects LowMemoryRenderPipeline.
    pub fn with_rendering_pipeline(
        metadata: &'m super::image_metadata::CodecMetadata,
        use_slow_rendering_pipeline: bool,
    ) -> Result<Self, StatusCode> {
        Self::with_rendering_pipeline_in(
            MemoryManagerPtr::NATIVE,
            metadata,
            use_slow_rendering_pipeline,
        )
    }
    /// Construct every frame's FrameDecoder with an explicit memory manager.
    pub fn with_rendering_pipeline_in(
        memory_manager: MemoryManagerPtr,
        metadata: &'m super::image_metadata::CodecMetadata,
        use_slow_rendering_pipeline: bool,
    ) -> Result<Self, StatusCode> {
        admit_sequence_metadata(metadata)?;
        let mut state = PassesDecoderState::new_in(memory_manager);
        state.output_encoding_info.set_from_metadata(metadata)?;
        Ok(Self {
            state,
            output: std::sync::Arc::new(crate::jxl::base::sync_cell::SyncRefCell::new(
                ImageBundle::new_in(memory_manager, Some(&metadata.m)),
            )),
            metadata,
            use_slow_rendering_pipeline,
        })
    }
    /// decode.cc's `output_encoding_info.desired_intensity_target` assignment.
    pub fn set_desired_intensity_target(&mut self, desired_intensity_target: f32) {
        self.state.output_encoding_info.desired_intensity_target = desired_intensity_target;
    }
    /// decode.cc's `output_encoding.orig_color_encoding` replacement after it
    /// parses a raw original ICC profile with the selected CMS.
    pub fn set_orig_color_encoding(&mut self, orig_color_encoding: ColorEncoding) {
        self.state.output_encoding_info.orig_color_encoding = orig_color_encoding;
    }
    /// OutputEncodingInfo::MaybeSetColorEncoding on the decoder's state.
    pub fn maybe_set_color_encoding(&mut self, c_desired: &ColorEncoding) -> Status {
        self.state
            .output_encoding_info
            .maybe_set_color_encoding(c_desired)
    }
    /// JxlDecoderSetCms's state effect with the translated default CMS.
    pub fn set_default_cms(&mut self) {
        // SAFETY: The translated default CMS is a static interface whose
        // callbacks implement cms_interface.h for every profile/buffer request.
        unsafe { self.set_cms(*super::cms::jxl_cms::get_default_cms()) };
    }
    /// JxlDecoderSetCms's state effect: store the interface and set cms_set.
    ///
    /// # Safety
    /// Every CMS callback and opaque pointer must satisfy `get_cms_stage`'s
    /// contract and stay valid until this decoder, and every pipeline it
    /// built, is dropped. Later frames reuse the stored interface.
    pub unsafe fn set_cms(&mut self, cms: JxlCmsInterface) {
        self.state.output_encoding_info.color_management_system = cms;
        self.state.output_encoding_info.cms_set = true;
    }
    pub fn decode_frame(&mut self, bytes: &[u8], preview: bool) -> SequenceFrameDecode<'m> {
        // enable: a decoder entry point, inside the default dispatch scope
        // (port ADR 0004, "Scope of the selection").
        super::hwy::decoding(|| self.decode_frame_in_scope(bytes, preview))
    }
    /// Decode one frame without overriding the caller's dispatch scope, used by
    /// encoder-internal roundtrips (e.g. RoundtripPatchFrame).
    pub(crate) fn decode_frame_in_current_scope(
        &mut self,
        bytes: &[u8],
        preview: bool,
    ) -> SequenceFrameDecode<'m> {
        self.decode_frame_in_scope(bytes, preview)
    }
    fn decode_frame_in_scope(&mut self, bytes: &[u8], preview: bool) -> SequenceFrameDecode<'m> {
        let mut header = None;
        let mut trace = FrameDecodeTrace::default();
        let status = decode_frame_with_pipeline(
            self.metadata,
            bytes,
            &mut self.state,
            FrameOutput::Owned(self.output.clone()),
            &mut header,
            DecodeProfile::Sequence,
            preview,
            Some(&mut trace),
            self.use_slow_rendering_pipeline,
        );
        SequenceFrameDecode {
            status,
            header,
            trace,
        }
    }
    pub fn output(&self) -> std::sync::RwLockReadGuard<'_, ImageBundle<'m>> {
        self.output.borrow()
    }
    pub fn state(&self) -> &PassesDecoderState<'m, 'm> {
        &self.state
    }
    pub(crate) fn take_reference_frame(
        &mut self,
        idx: usize,
    ) -> super::dec_patch_dictionary::ReferenceFrame<'m> {
        std::mem::take(&mut self.state.shared_storage.reference_frames.borrow_mut()[idx])
    }
}

/// Original FrameDecoder::SavedAs. A DC header has a parsed level in 1..=4.
pub fn frame_saved_as(header: &FrameHeader<'_>) -> i32 {
    if header.frame_type == FrameType::DC {
        16 << (header.dc_level - 1)
    } else if header.can_be_referenced() {
        1 << header.save_as_reference
    } else {
        0
    }
}

#[derive(Clone, Copy)]
enum DecodeProfile {
    LosslessThunder,
    VarDct,
    Modular,
    Sequence,
    Jpeg,
}

fn decode_profile_frame_into<'m, 'p>(
    metadata: &'m super::image_metadata::CodecMetadata,
    bytes: &[u8],
    state: &mut PassesDecoderState<'m, 'p>,
    output: &'p crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>,
    copied_header: &mut Option<FrameHeader<'m>>,
    profile: DecodeProfile,
) -> Status {
    decode_frame_into(
        metadata,
        bytes,
        state,
        FrameOutput::Borrowed(output),
        copied_header,
        profile,
        false,
        None,
    )
}

/// DecodeFrame from dec_frame.cc over the FrameDecoder methods, with the null
/// pool. The fixed profiles construct their FrameDecoder with the simple
/// pipeline. The optional trace records reached checkpoints.
#[expect(
    clippy::too_many_arguments,
    reason = "DecodeFrame arguments plus the private profile, preview and trace."
)]
fn decode_frame_into<'m, 'p>(
    metadata: &'m super::image_metadata::CodecMetadata,
    bytes: &[u8],
    state: &mut PassesDecoderState<'m, 'p>,
    output: FrameOutput<'p, 'm>,
    copied_header: &mut Option<FrameHeader<'m>>,
    profile: DecodeProfile,
    is_preview: bool,
    trace: Option<&mut FrameDecodeTrace>,
) -> Status {
    decode_frame_with_pipeline(
        metadata,
        bytes,
        state,
        output,
        copied_header,
        profile,
        is_preview,
        trace,
        true,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "Add the FrameDecoder constructor's pipeline flag to the original caller."
)]
fn decode_frame_with_pipeline<'m, 'p>(
    metadata: &'m super::image_metadata::CodecMetadata,
    bytes: &[u8],
    state: &mut PassesDecoderState<'m, 'p>,
    output: FrameOutput<'p, 'm>,
    copied_header: &mut Option<FrameHeader<'m>>,
    profile: DecodeProfile,
    is_preview: bool,
    mut trace: Option<&mut FrameDecodeTrace>,
    use_slow_rendering_pipeline: bool,
) -> Status {
    let write_trace = trace.as_ref().map(|_| Rc::new(RefCell::new(Vec::new())));
    let status = (|| {
        // The internal state never receives output descriptors or a CMS, so
        // no memory manager is reached and no foreign callback is installed.
        let mut decoder = FrameDecoder::with_profile(
            metadata,
            std::ptr::null(),
            std::ptr::null(),
            state.memory_manager(),
            use_slow_rendering_pipeline,
            profile,
        );
        decoder.set_write_trace(write_trace.clone());
        let mut reader = BitReader::new(bytes);
        // InitFrame: header and TOC parsing precede profile admission.
        let initialized = decoder.init_frame_source(state, &mut reader, output, is_preview, None);
        if let Some(trace) = &mut trace {
            trace.init_status = Some(initialized);
            trace.header_bits = reader.total_bits_consumed();
        }
        if let Err(e) = initialized.and_then(|()| decoder.admit()) {
            let close = reader.close();
            if let Some(trace) = &mut trace {
                trace.header_close = Some(close);
            }
            return Err(e);
        }
        let initialized = decoder.init_frame_output(state);
        if let Some(trace) = &mut trace {
            trace.output_status = Some(initialized);
        }
        if let Err(e) = initialized {
            let close = reader.close();
            if let Some(trace) = &mut trace {
                trace.header_close = Some(close);
            }
            return Err(e);
        }
        *copied_header = Some(decoder.get_frame_header().clone());
        let bounds = reader.all_reads_within_bounds();
        if let Some(trace) = &mut trace {
            trace.header_bounds = Some(bounds);
        }
        if let Err(e) = bounds {
            let close = reader.close();
            if let Some(trace) = &mut trace {
                trace.header_close = Some(close);
            }
            return Err(e);
        }
        let header_bytes = reader.total_bits_consumed() / 8;
        let close = reader.close();
        if let Some(trace) = &mut trace {
            trace.header_close = Some(close);
        }
        close?;
        let mut processed_bytes = header_bytes;
        let mut readers = Vec::new();
        let mut pos = header_bytes;
        let toc = decoder.toc().to_vec();
        let work = (|| {
            for entry in &toc {
                let end = pos.wrapping_add(entry.size);
                if end > bytes.len() {
                    return Err(StatusCode::GenericError);
                }
                readers.push(BitReader::new(&bytes[pos..end]));
                pos = end;
            }
            let mut sections: Vec<_> = readers
                .iter_mut()
                .zip(&toc)
                .enumerate()
                .map(|(index, (br, entry))| SectionInfo {
                    br,
                    id: entry.id,
                    index,
                })
                .collect();
            let mut statuses = vec![SectionStatus::Skipped; sections.len()];
            let status = decoder.process_sections(state, &mut sections, &mut statuses);
            if let Some(trace) = &mut trace {
                trace.sections_status = Some(status);
                trace.section_statuses = statuses.iter().map(|status| *status as u8).collect();
            }
            status?;
            for (i, status) in statuses.iter().enumerate() {
                if *status != SectionStatus::Done {
                    return Err(StatusCode::GenericError);
                }
                processed_bytes = processed_bytes.wrapping_add(toc[i].size);
            }
            Ok(())
        })();
        let mut close_ok = Ok(());
        if let Some(trace) = &mut trace {
            trace.section_readers.resize(readers.len(), (0, Ok(())));
        }
        // Scoped closers run in reverse construction order at the physical
        // section index checkpoints.
        for (index, reader) in readers.iter_mut().enumerate().rev() {
            let bits = reader.total_bits_consumed();
            let closed = reader.close();
            if let Some(trace) = &mut trace {
                trace.section_readers[index] = (bits, closed);
            }
            if let Err(e) = closed {
                close_ok = Err(e);
            }
        }
        work?;
        close_ok?;
        if let Some(trace) = &mut trace {
            trace.references = Some(decoder.references(state));
            trace.has_decoded_dc = decoder.has_decoded_dc();
            trace.has_decoded_all = decoder.has_decoded_all();
        }
        let finalized = decoder.finalize_frame(state);
        if let Some(trace) = &mut trace {
            trace.finalize_status = Some(finalized);
        }
        finalized?;
        decoder
            .decoded()
            .borrow_mut()
            .set_decoded_bytes(processed_bytes);
        Ok(())
    })();
    if let Some(trace) = trace {
        trace.write_events = write_trace.unwrap().borrow().clone();
    }
    status
}

/// Complete first-profile codestream result with owned metadata and integer
/// samples. Error reports retain parsed metadata, consumed bits, and defined
/// frame dimensions/byte accounting; no self-referential bundle escapes.
pub struct LosslessThunderImageDecode {
    pub status: Status,
    pub metadata: super::image_metadata::CodecMetadata,
    pub pixels: Vec<u8>,
    pub reader_bits: usize,
    pub frame_size: (usize, usize),
    pub frame_decoded_bytes: usize,
}

/// The fixed-profile path from render_pipeline_test.cc DecodeFile, followed by
/// the integer buffer branch of dec_external_image.cc ConvertToExternal.
/// Global fields are actually parsed from input; dimensions and samples are
/// not supplied by the caller. ICC/preview/animation and other configurations
/// remain outside this entry point's explicit admission boundary.
///
/// The profile is the one [`LosslessThunderConfig`] encodes (ADR 0001). The decoder selects the original simple render
/// pipeline explicitly (`use_slow_rendering_pipeline = true`), admits the
/// parsed metadata to private configuration ownership, and runs the frame,
/// TOC and section path before the original integer buffer conversion.
/// Output is interleaved bytes, with native-endian words for 16-bit samples.
pub fn decode_lossless_thunder(bytes: &[u8]) -> LosslessThunderImageDecode {
    // enable: a decoder entry point, inside the default dispatch scope
    // (port ADR 0004, "Scope of the selection").
    super::hwy::decoding(|| decode_lossless_thunder_in_scope(bytes))
}
fn decode_lossless_thunder_in_scope(bytes: &[u8]) -> LosslessThunderImageDecode {
    use super::dec_external_image::convert_uint_to_buffer;
    use super::fields::bundle;
    use super::headers::read_size_header;
    use super::image_metadata::{CodecMetadata, Orientation, read_image_metadata};
    use super::types::JxlEndianness;
    let mut metadata = Some(CodecMetadata::default());
    let mut pixels = Vec::new();
    let mut frame_size = (0, 0);
    let mut frame_decoded_bytes = 0;
    let mut reader = BitReader::new(bytes);
    let parsed = (|| {
        if reader.read_fixed_bits::<16>() != 0x0aff {
            return Err(StatusCode::GenericError);
        }
        {
            let m = metadata.as_mut().unwrap();
            read_size_header(&mut reader, &mut m.size)?;
            read_image_metadata(&mut reader, &mut m.m)?;
            m.transform_data.nonserialized_xyb_encoded = m.m.xyb_encoded;
            bundle::read(&mut reader, &mut m.transform_data)?;
        }
        Ok(())
    })();
    let config = if parsed.is_ok() {
        LosslessThunderConfig::admit_decoded_metadata(&mut metadata)
    } else {
        None
    };
    let output = config.as_ref().map(|cfg| {
        crate::jxl::base::sync_cell::SyncRefCell::new(ImageBundle::new(Some(&cfg.metadata().m)))
    });
    let body = (|| {
        parsed?;
        let cfg = config.as_ref().ok_or(StatusCode::Unsupported)?;
        // These external owners keep the source decoder's pointer bindings
        // live. Empty/default bundle construction allocates no pixel storage.
        let preview = ImageBundle::new(Some(&cfg.metadata().m));
        let output = output.as_ref().unwrap();
        let mut state = PassesDecoderState::new();
        state
            .output_encoding_info
            .set_from_metadata(cfg.metadata())?;
        reader.jump_to_byte_boundary()?;
        let mut header = None;
        // The admitted final regular frame makes both original do/while
        // continuation conditions false. No additional frame is skipped.
        let start = reader.total_bits_consumed() / 8;
        let frame_status = cfg.decode_frame_into(&bytes[start..], &mut state, output, &mut header);
        {
            let image = output.borrow();
            frame_size = (image.color().xsize(), image.color().ysize());
            frame_decoded_bytes = image.decoded_bytes();
        }
        frame_status?;
        reader.skip_bits(frame_decoded_bytes.wrapping_mul(8));
        if reader.total_bits_consumed() != bytes.len().wrapping_mul(8) {
            return Err(StatusCode::GenericError);
        }
        if reader.all_reads_within_bounds().is_err() {
            return Err(StatusCode::GenericError);
        }
        // CodecInOut::CheckMetadata's actual no-preview/one-frame path.
        let m = cfg.metadata();
        if m.m.bit_depth.bits_per_sample == 0 || m.m.color_encoding.icc().is_empty() {
            return Err(StatusCode::GenericError);
        }
        if preview.xsize() != 0 {
            preview.verify_metadata()?;
        }
        if !std::ptr::eq(preview.metadata().unwrap(), &m.m) {
            return Err(StatusCode::GenericError);
        }
        let image = output.borrow();
        image.verify_metadata()?;
        if !std::ptr::eq(image.metadata().unwrap(), &m.m) {
            return Err(StatusCode::GenericError);
        }
        Ok(())
    })();
    let reader_bits = reader.total_bits_consumed();
    let closed = reader.close();
    let mut status = body.and(closed);
    if status.is_ok() {
        // The source decoder state and scoped reader close have completed
        // before the caller invokes the original external conversion.
        let cfg = config.as_ref().unwrap();
        let m = cfg.metadata();
        let n = m.m.color_encoding.channels() + usize::from(m.m.has_alpha());
        let bits = m.m.bit_depth.bits_per_sample as usize;
        status = (|| {
            let stride = m
                .xsize()
                .checked_mul(n)
                .and_then(|v| v.checked_mul(bits / 8))
                .ok_or(StatusCode::GenericError)?;
            let size = stride
                .checked_mul(m.ysize())
                .ok_or(StatusCode::GenericError)?;
            pixels.resize(size, 0);
            convert_uint_to_buffer(
                &output.as_ref().unwrap().borrow(),
                bits,
                n,
                JxlEndianness::NATIVE,
                stride,
                &mut pixels,
                size,
                Orientation::IDENTITY,
                false,
            )
        })();
    }
    drop(output);
    if let Some(cfg) = config {
        metadata = Some(cfg.into_metadata());
    }
    LosslessThunderImageDecode {
        status,
        metadata: metadata.unwrap(),
        pixels,
        reader_bits,
        frame_size,
        frame_decoded_bytes,
    }
}

// Immutable metadata ownership keeps this first complete VarDCT profile closed
// until its other original rendering/frame branches have been translated.
struct VarDctConfig {
    metadata: super::image_metadata::CodecMetadata,
}
impl VarDctConfig {
    fn metadata(&self) -> &super::image_metadata::CodecMetadata {
        &self.metadata
    }
    fn into_metadata(self) -> super::image_metadata::CodecMetadata {
        self.metadata
    }
    fn admit_decoded_metadata(
        owner: &mut Option<super::image_metadata::CodecMetadata>,
    ) -> Option<Self> {
        use super::color_encoding::RenderingIntent;
        use super::image_metadata::ExtraChannel;
        let m = &owner.as_ref()?.m;
        if m.bit_depth.floating_point_sample
            || ![8, 16].contains(&m.bit_depth.bits_per_sample)
            || !m.xyb_encoded
            || m.num_extra_channels as usize != m.extra_channel_info.len()
            || m.extra_channel_info.len() > 1
            || m.extra_channel_info.iter().any(|ec| {
                ec.channel_type != ExtraChannel::ALPHA
                    || ec.bit_depth.floating_point_sample
                    || ec.bit_depth.bits_per_sample != m.bit_depth.bits_per_sample
                    || ec.bit_depth.exponent_bits_per_sample != 0
                    || ec.dim_shift != 0
                    || ec.alpha_associated
            })
            || m.have_animation
            || m.have_preview
            || m.have_intrinsic_size
            || m.orientation != 1
            || m.color_encoding.want_icc()
            || !m.color_encoding.is_srgb()
            || m.color_encoding.to_external().rendering_intent != RenderingIntent::RELATIVE
            || m.tone_mapping.intensity_target != 255.0
            || m.tone_mapping.min_nits != 0.0
            || m.tone_mapping.relative_to_max_display
            || m.tone_mapping.linear_below != 0.0
        {
            return None;
        }
        Some(Self {
            metadata: owner.take().unwrap(),
        })
    }
    fn decode_frame_into<'m, 'p>(
        &'m self,
        bytes: &[u8],
        state: &mut PassesDecoderState<'m, 'p>,
        output: &'p crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>,
        header: &mut Option<FrameHeader<'m>>,
    ) -> Status {
        decode_profile_frame_into(
            self.metadata(),
            bytes,
            state,
            output,
            header,
            DecodeProfile::VarDct,
        )
    }
}

/// Complete raw-codestream VarDCT result for the admitted sRGB XYB profile.
/// Integer samples retain the source bit depth; float samples are interleaved
/// sRGB color from the original image-bundle output stage, before quantization.
/// General frames, saved references, resampling and container boxes remain outside
/// admission. Scalar EPF, noise and spline effects follow their original stages.
pub struct VarDctImageDecode {
    pub status: Status,
    pub metadata: super::image_metadata::CodecMetadata,
    pub pixels: Vec<u8>,
    pub float_pixels: Vec<f32>,
    pub reader_bits: usize,
    pub frame_size: (usize, usize),
    pub frame_decoded_bytes: usize,
}

/// Parse a complete original VarDCT codestream and decode its DC/AC groups,
/// dequantization, inverse transforms, optional Gaborish, XYB and sRGB output.
/// The private admission boundary excludes every other codec configuration;
/// the public decoder in `decode.rs` is the general entry point.
///
/// The profile (ADR 0001) follows `GeneratePipelineTests` in the pinned
/// `lib/jxl/render_pipeline/render_pipeline_test.cc`: distance 1, XYB,
/// patches and dots off, with and without Gaborish. It admits one final
/// regular 4:4:4 XYB frame with sRGB metadata, 8-bit or 16-bit gray or RGB
/// samples, and optionally one full-resolution unassociated alpha plane at
/// the color sample depth. Progressive AC passes, coefficient-order
/// selection, both coefficient widths, default adaptive DC smoothing and
/// multiple DC and AC groups are decoded, and the EPF, noise and spline
/// stages run where the frame has them. The original simple render pipeline
/// is selected explicitly. References and DC frames, animation, previews,
/// cropping, resampling, associated or subsampled alpha, other extra
/// channels and other color profiles return `Unsupported` at admission;
/// container boxes are outside this raw-codestream entry point. Malformed
/// admitted streams follow the source's status, partial writes, bounds
/// checks and reader-close lifecycle.
///
/// Connected source boundaries, in order:
///
/// 1. Global size, metadata and transform parsing, frame header and TOC.
/// 2. `ProcessDCGlobal`: matrices, quantizer fields, block contexts, DC color
///    correlation and the modular global stream.
/// 3. `DecodeVarDCTDC`, `DequantDC`, modular DC groups and `DecodeAcMetadata`:
///    strategies, quantization fields, color-correlation and sharpness maps.
/// 4. Pipeline preparation, adaptive DC smoothing, AC allocation, matrix
///    decoding, coefficient orders and histogram setup, including the
///    source's padding contexts.
/// 5. Group cache initialization, pass/channel readers and histogram
///    selection, AC symbol reconstruction, coefficient accumulation and ANS
///    checks.
/// 6. Quantization-bias adjustment, block dequantization, DC/AC composition
///    and `TransformToPixels` for all 27 strategies.
/// 7. Optional Gaborish, XYB conversion, the high-precision sRGB transfer,
///    image-bundle output and integer export.
/// 8. Deferred modular alpha conversion, section-reader close, finalization,
///    consumed-byte accounting and the complete-file EOF and metadata checks.
pub fn decode_vardct(bytes: &[u8]) -> VarDctImageDecode {
    // enable: a decoder entry point, inside the default dispatch scope
    // (port ADR 0004, "Scope of the selection").
    super::hwy::decoding(|| decode_vardct_in_scope(bytes))
}
fn decode_vardct_in_scope(bytes: &[u8]) -> VarDctImageDecode {
    use super::dec_external_image::convert_uint_to_buffer;
    use super::fields::bundle;
    use super::headers::read_size_header;
    use super::image_metadata::{CodecMetadata, Orientation, read_image_metadata};
    use super::types::JxlEndianness;
    let mut metadata = Some(CodecMetadata::default());
    let mut pixels = Vec::new();
    let mut frame_size = (0, 0);
    let mut frame_decoded_bytes = 0;
    let mut reader = BitReader::new(bytes);
    let parsed = (|| {
        if reader.read_fixed_bits::<16>() != 0x0aff {
            return Err(StatusCode::GenericError);
        }
        {
            let m = metadata.as_mut().unwrap();
            read_size_header(&mut reader, &mut m.size)?;
            read_image_metadata(&mut reader, &mut m.m)?;
            m.transform_data.nonserialized_xyb_encoded = m.m.xyb_encoded;
            bundle::read(&mut reader, &mut m.transform_data)?;
        }
        Ok(())
    })();
    let config = if parsed.is_ok() {
        VarDctConfig::admit_decoded_metadata(&mut metadata)
    } else {
        None
    };
    let output = config.as_ref().map(|cfg| {
        crate::jxl::base::sync_cell::SyncRefCell::new(ImageBundle::new(Some(&cfg.metadata().m)))
    });
    let body = (|| {
        parsed?;
        let cfg = config.as_ref().ok_or(StatusCode::Unsupported)?;
        // These external owners keep the source decoder's pointer bindings
        // live. Empty/default bundle construction allocates no pixel storage.
        let preview = ImageBundle::new(Some(&cfg.metadata().m));
        let output = output.as_ref().unwrap();
        let mut state = PassesDecoderState::new();
        state
            .output_encoding_info
            .set_from_metadata(cfg.metadata())?;
        reader.jump_to_byte_boundary()?;
        let mut header = None;
        // The admitted final regular frame makes both original do/while
        // continuation conditions false. No additional frame is skipped.
        let start = reader.total_bits_consumed() / 8;
        let frame_status = cfg.decode_frame_into(&bytes[start..], &mut state, output, &mut header);
        {
            let image = output.borrow();
            frame_size = (image.color().xsize(), image.color().ysize());
            frame_decoded_bytes = image.decoded_bytes();
        }
        frame_status?;
        reader.skip_bits(frame_decoded_bytes.wrapping_mul(8));
        if reader.total_bits_consumed() != bytes.len().wrapping_mul(8) {
            return Err(StatusCode::GenericError);
        }
        if reader.all_reads_within_bounds().is_err() {
            return Err(StatusCode::GenericError);
        }
        // CodecInOut::CheckMetadata's actual no-preview/one-frame path.
        let m = cfg.metadata();
        if m.m.bit_depth.bits_per_sample == 0 || m.m.color_encoding.icc().is_empty() {
            return Err(StatusCode::GenericError);
        }
        if preview.xsize() != 0 {
            preview.verify_metadata()?;
        }
        if !std::ptr::eq(preview.metadata().unwrap(), &m.m) {
            return Err(StatusCode::GenericError);
        }
        let image = output.borrow();
        image.verify_metadata()?;
        if !std::ptr::eq(image.metadata().unwrap(), &m.m) {
            return Err(StatusCode::GenericError);
        }
        Ok(())
    })();
    let reader_bits = reader.total_bits_consumed();
    let closed = reader.close();
    let mut status = body.and(closed);
    if status.is_ok() {
        // The source decoder state and scoped reader close have completed
        // before the caller invokes the original external conversion.
        let cfg = config.as_ref().unwrap();
        let m = cfg.metadata();
        let n = m.m.color_encoding.channels() + usize::from(m.m.has_alpha());
        let bits = m.m.bit_depth.bits_per_sample as usize;
        status = (|| {
            let stride = m
                .xsize()
                .checked_mul(n)
                .and_then(|v| v.checked_mul(bits / 8))
                .ok_or(StatusCode::GenericError)?;
            let size = stride
                .checked_mul(m.ysize())
                .ok_or(StatusCode::GenericError)?;
            pixels.resize(size, 0);
            convert_uint_to_buffer(
                &output.as_ref().unwrap().borrow(),
                bits,
                n,
                JxlEndianness::NATIVE,
                stride,
                &mut pixels,
                size,
                Orientation::IDENTITY,
                false,
            )
        })();
    }
    let mut float_pixels = Vec::new();
    if status.is_ok() {
        let image = output.as_ref().unwrap().borrow();
        for y in 0..image.color().ysize() {
            for x in 0..image.color().xsize() {
                for c in 0..3 {
                    float_pixels.push(image.color().plane(c).row(y)[x]);
                }
            }
        }
    }
    drop(output);
    if let Some(cfg) = config {
        metadata = Some(cfg.into_metadata());
    }
    VarDctImageDecode {
        status,
        metadata: metadata.unwrap(),
        pixels,
        float_pixels,
        reader_bits,
        frame_size,
        frame_decoded_bytes,
    }
}

/// Explicit original external-output choice. SourceInteger retains the stored
/// integer depth (the original exporter accepts 1..16); Float32 exports native
/// binary32 samples for larger integer depths and custom floating samples.
#[derive(Clone, Copy)]
pub enum ModularOutput {
    SourceInteger,
    Float32,
}
/// Complete single final regular Modular codestream result. The metadata/header
/// owner admits NONE/XYB sRGB and same-depth full-resolution unassociated alpha.
/// References, chroma subsampling, spatial transforms and ICC remain separate.
pub type ModularImageDecode = VarDctImageDecode;

struct ModularConfig {
    metadata: super::image_metadata::CodecMetadata,
}
impl ModularConfig {
    fn metadata(&self) -> &super::image_metadata::CodecMetadata {
        &self.metadata
    }
    fn into_metadata(self) -> super::image_metadata::CodecMetadata {
        self.metadata
    }
    fn admit_decoded_metadata(
        owner: &mut Option<super::image_metadata::CodecMetadata>,
    ) -> Option<Self> {
        use super::color_encoding::RenderingIntent;
        use super::image_metadata::ExtraChannel;
        let m = &owner.as_ref()?.m;
        if !(1..=32).contains(&m.bit_depth.bits_per_sample)
            || m.num_extra_channels as usize != m.extra_channel_info.len()
            || m.extra_channel_info.len() > 1
            || m.extra_channel_info.iter().any(|ec| {
                ec.channel_type != ExtraChannel::ALPHA
                    || ec.bit_depth.floating_point_sample != m.bit_depth.floating_point_sample
                    || ec.bit_depth.bits_per_sample != m.bit_depth.bits_per_sample
                    || ec.bit_depth.exponent_bits_per_sample != m.bit_depth.exponent_bits_per_sample
                    || ec.dim_shift != 0
                    || ec.alpha_associated
            })
            || m.have_animation
            || m.have_preview
            || m.have_intrinsic_size
            || m.orientation != 1
            || m.color_encoding.want_icc()
            || !m.color_encoding.is_srgb()
            || m.color_encoding.to_external().rendering_intent != RenderingIntent::RELATIVE
            || m.tone_mapping.intensity_target != 255.0
            || m.tone_mapping.min_nits != 0.0
            || m.tone_mapping.relative_to_max_display
            || m.tone_mapping.linear_below != 0.0
        {
            return None;
        }
        Some(Self {
            metadata: owner.take().unwrap(),
        })
    }
    fn decode_frame_into<'m, 'p>(
        &'m self,
        bytes: &[u8],
        state: &mut PassesDecoderState<'m, 'p>,
        output: &'p crate::jxl::base::sync_cell::SyncRefCell<ImageBundle<'m>>,
        header: &mut Option<FrameHeader<'m>>,
    ) -> Status {
        decode_profile_frame_into(
            self.metadata(),
            bytes,
            state,
            output,
            header,
            DecodeProfile::Modular,
        )
    }
}

/// Decode the admitted general Modular profile through original group decoding,
/// inverse transforms, rendering, scoped reader close and explicit export.
pub fn decode_modular(bytes: &[u8], output_format: ModularOutput) -> ModularImageDecode {
    // enable: a decoder entry point, inside the default dispatch scope
    // (port ADR 0004, "Scope of the selection").
    super::hwy::decoding(|| decode_modular_in_scope(bytes, output_format))
}
fn decode_modular_in_scope(bytes: &[u8], output_format: ModularOutput) -> ModularImageDecode {
    use super::dec_external_image::convert_uint_to_buffer;
    use super::fields::bundle;
    use super::headers::read_size_header;
    use super::image_metadata::{CodecMetadata, Orientation, read_image_metadata};
    use super::types::JxlEndianness;
    let mut metadata = Some(CodecMetadata::default());
    let mut pixels = Vec::new();
    let mut frame_size = (0, 0);
    let mut frame_decoded_bytes = 0;
    let mut reader = BitReader::new(bytes);
    let parsed = (|| {
        if reader.read_fixed_bits::<16>() != 0x0aff {
            return Err(StatusCode::GenericError);
        }
        {
            let m = metadata.as_mut().unwrap();
            read_size_header(&mut reader, &mut m.size)?;
            read_image_metadata(&mut reader, &mut m.m)?;
            m.transform_data.nonserialized_xyb_encoded = m.m.xyb_encoded;
            bundle::read(&mut reader, &mut m.transform_data)?;
        }
        Ok(())
    })();
    let config = if parsed.is_ok() {
        ModularConfig::admit_decoded_metadata(&mut metadata)
    } else {
        None
    };
    let output = config.as_ref().map(|cfg| {
        crate::jxl::base::sync_cell::SyncRefCell::new(ImageBundle::new(Some(&cfg.metadata().m)))
    });
    let body = (|| {
        parsed?;
        let cfg = config.as_ref().ok_or(StatusCode::Unsupported)?;
        // These external owners keep the source decoder's pointer bindings
        // live. Empty/default bundle construction allocates no pixel storage.
        let preview = ImageBundle::new(Some(&cfg.metadata().m));
        let output = output.as_ref().unwrap();
        let mut state = PassesDecoderState::new();
        state
            .output_encoding_info
            .set_from_metadata(cfg.metadata())?;
        reader.jump_to_byte_boundary()?;
        let mut header = None;
        // The admitted final regular frame makes both original do/while
        // continuation conditions false. No additional frame is skipped.
        let start = reader.total_bits_consumed() / 8;
        let frame_status = cfg.decode_frame_into(&bytes[start..], &mut state, output, &mut header);
        {
            let image = output.borrow();
            frame_size = (image.color().xsize(), image.color().ysize());
            frame_decoded_bytes = image.decoded_bytes();
        }
        frame_status?;
        reader.skip_bits(frame_decoded_bytes.wrapping_mul(8));
        if reader.total_bits_consumed() != bytes.len().wrapping_mul(8) {
            return Err(StatusCode::GenericError);
        }
        if reader.all_reads_within_bounds().is_err() {
            return Err(StatusCode::GenericError);
        }
        // CodecInOut::CheckMetadata's actual no-preview/one-frame path.
        let m = cfg.metadata();
        if m.m.bit_depth.bits_per_sample == 0 || m.m.color_encoding.icc().is_empty() {
            return Err(StatusCode::GenericError);
        }
        if preview.xsize() != 0 {
            preview.verify_metadata()?;
        }
        if !std::ptr::eq(preview.metadata().unwrap(), &m.m) {
            return Err(StatusCode::GenericError);
        }
        let image = output.borrow();
        image.verify_metadata()?;
        if !std::ptr::eq(image.metadata().unwrap(), &m.m) {
            return Err(StatusCode::GenericError);
        }
        Ok(())
    })();
    let reader_bits = reader.total_bits_consumed();
    let closed = reader.close();
    let mut status = body.and(closed);
    if status.is_ok() {
        // The source decoder state and scoped reader close have completed
        // before the caller invokes the original external conversion.
        let cfg = config.as_ref().unwrap();
        let m = cfg.metadata();
        let n = m.m.color_encoding.channels() + usize::from(m.m.has_alpha());
        let (bits, fp) = match output_format {
            ModularOutput::SourceInteger => (m.m.bit_depth.bits_per_sample as usize, false),
            ModularOutput::Float32 => (32, true),
        };
        status = (|| {
            let stride = m
                .xsize()
                .checked_mul(n)
                .and_then(|v| v.checked_mul(bits.div_ceil(8)))
                .ok_or(StatusCode::GenericError)?;
            let size = stride
                .checked_mul(m.ysize())
                .ok_or(StatusCode::GenericError)?;
            pixels.resize(size, 0);
            let convert = if fp {
                super::dec_external_image::convert_float_to_buffer
            } else {
                convert_uint_to_buffer
            };
            convert(
                &output.as_ref().unwrap().borrow(),
                bits,
                n,
                JxlEndianness::NATIVE,
                stride,
                &mut pixels,
                size,
                Orientation::IDENTITY,
                false,
            )
        })();
    }
    let mut float_pixels = Vec::new();
    if status.is_ok() {
        let image = output.as_ref().unwrap().borrow();
        for y in 0..image.color().ysize() {
            for x in 0..image.color().xsize() {
                for c in 0..3 {
                    float_pixels.push(image.color().plane(c).row(y)[x]);
                }
            }
        }
    }
    drop(output);
    if let Some(cfg) = config {
        metadata = Some(cfg.into_metadata());
    }
    ModularImageDecode {
        status,
        metadata: metadata.unwrap(),
        pixels,
        float_pixels,
        reader_bits,
        frame_size,
        frame_decoded_bytes,
    }
}

/// Defined frame result retaining its original JPEGData owner and partial state.
pub struct JpegFrameDecode<'m> {
    pub status: Status,
    pub image: ImageBundle<'m>,
    pub header: Option<FrameHeader<'m>>,
    pub trace: FrameDecodeTrace,
}

/// DecodeFrame with an existing JPEGData owner, preserving coefficient and
/// metadata mutations even when a later section fails. Metadata remains borrowed.
/// The input starts at the original frame header, after codestream metadata.
pub fn decode_jpeg_frame<'m>(
    metadata: &'m super::image_metadata::CodecMetadata,
    bytes: &[u8],
    jpeg_data: Box<super::jpeg::jpeg_data::JpegData>,
) -> JpegFrameDecode<'m> {
    // enable: a decoder entry point, inside the default dispatch scope
    // (port ADR 0004, "Scope of the selection").
    super::hwy::decoding(|| decode_jpeg_frame_in_scope(metadata, bytes, jpeg_data))
}
fn decode_jpeg_frame_in_scope<'m>(
    metadata: &'m super::image_metadata::CodecMetadata,
    bytes: &[u8],
    jpeg_data: Box<super::jpeg::jpeg_data::JpegData>,
) -> JpegFrameDecode<'m> {
    let output = crate::jxl::base::sync_cell::SyncRefCell::new(ImageBundle::new(Some(&metadata.m)));
    output.borrow_mut().jpeg_data = Some(jpeg_data);
    let mut state = PassesDecoderState::new();
    let mut header = None;
    let mut trace = FrameDecodeTrace::default();
    let status = decode_frame_into(
        metadata,
        bytes,
        &mut state,
        FrameOutput::Borrowed(&output),
        &mut header,
        DecodeProfile::Jpeg,
        false,
        Some(&mut trace),
    );
    drop(state);
    JpegFrameDecode {
        status,
        image: output.into_inner(),
        header,
        trace,
    }
}
