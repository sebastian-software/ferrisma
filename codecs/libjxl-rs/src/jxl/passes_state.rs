// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Shared storage/constructors from lib/jxl/passes_state.h. Pointer bindings to
//! containing members use owner-relative selectors; matrix operations receive
//! the existing same-owner borrow. InitializePassesSharedState retains complete
//! allocation/assignment order and owner-relative DC-frame bindings.
use super::ac_context::BlockCtxMap;
use super::ac_strategy::AcStrategyImage;
use super::base::status::{Status, StatusCode};
use super::chroma_from_luma::ColorCorrelationMap;
use super::coeff_order::COEFF_ORDER_MAX_SIZE;
use super::coeff_order_fwd::CoeffOrder;
use super::dec_patch_dictionary::{PatchDictionary, ReferenceFrame};
use super::frame_dimensions::FrameDimensions;
use super::frame_header::{FLAG_USE_DC_FRAME, FrameEncoding, FrameHeader};
use super::image::{Image3, Plane};
use super::image_bundle::ImageBundle;
use super::image_metadata::CodecMetadata;
use super::image_ops::zero_fill_image;
use super::memory_manager_internal::MemoryManagerPtr;
use super::noise::NoiseParams;
use super::quant_weights::DequantMatrices;
use super::quantizer::Quantizer;
use super::splines::Splines;
pub type SharedDcFrames =
    std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<[Image3<f32>; 4]>>;
pub type SharedReferenceFrames<'a> =
    std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<[ReferenceFrame<'a>; 4]>>;
/// A source DC pointer borrows either direct storage or a retained array slot.
/// The guard keeps the selected slot alive without a self-reference or copy.
pub enum DcImage<'a> {
    Storage(&'a Image3<f32>),
    // The DC frames' guard and the frame's index in them.
    Frame(std::sync::RwLockReadGuard<'a, [Image3<f32>; 4]>, usize),
}
impl std::ops::Deref for DcImage<'_> {
    type Target = Image3<f32>;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Storage(image) => image,
            Self::Frame(frames, i) => &frames[*i],
        }
    }
}
pub struct ImageFeatures<'a> {
    // Reverse of C++ declaration order (`noise_params`, `patches`, `splines`)
    // so Rust's forward field drop matches C++'s reverse destructor order.
    pub splines: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<Splines<'a>>>,
    pub patches: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<PatchDictionary>>,
    pub noise_params: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<NoiseParams>>,
}
impl Default for ImageFeatures<'_> {
    fn default() -> Self {
        Self::new_in(MemoryManagerPtr::NATIVE)
    }
}
impl ImageFeatures<'_> {
    /// The source ImageFeatures(JxlMemoryManager*) constructor.
    pub fn new_in(memory_manager: MemoryManagerPtr) -> Self {
        Self {
            noise_params: std::sync::Arc::default(),
            patches: std::sync::Arc::new(crate::jxl::base::sync_cell::SyncRefCell::new(
                PatchDictionary::new_in(memory_manager),
            )),
            splines: std::sync::Arc::new(crate::jxl::base::sync_cell::SyncRefCell::new(
                Splines::new_in(memory_manager),
            )),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DcSource {
    Storage,
    Frame(usize),
}
pub struct PassesSharedState<'a> {
    memory_manager: MemoryManagerPtr,
    pub metadata: Option<&'a CodecMetadata>,
    pub frame_dim: FrameDimensions,
    pub num_histograms: usize,
    // Owning fields are declared in reverse of C++ `passes_state.h` order so
    // Rust's forward field drop matches C++'s reverse destructor order.
    pub reference_frames: SharedReferenceFrames<'a>,
    pub dc_frames: SharedDcFrames,
    pub block_ctx_map: BlockCtxMap,
    pub dc_source: DcSource,
    pub dc_storage: Image3<f32>,
    pub quant_dc: Plane<u8>,
    pub coeff_orders: Vec<CoeffOrder>,
    pub coeff_order_size: usize,
    pub image_features: ImageFeatures<'a>,
    pub cmap: ColorCorrelationMap,
    pub epf_sharpness: Plane<u8>,
    pub raw_quant_field: Plane<i32>,
    pub quantizer: Quantizer,
    pub matrices: DequantMatrices,
    pub ac_strategy: AcStrategyImage,
}
impl Default for PassesSharedState<'_> {
    fn default() -> Self {
        Self::new()
    }
}
impl<'a> PassesSharedState<'a> {
    pub fn new() -> Self {
        Self::new_in(MemoryManagerPtr::NATIVE)
    }
    /// The source PassesSharedState(JxlMemoryManager*) constructor.
    pub fn new_in(memory_manager: MemoryManagerPtr) -> Self {
        let metadata = None;
        let frame_dim = FrameDimensions::default();
        let ac_strategy = AcStrategyImage::default();
        let matrices = DequantMatrices::default();
        let quantizer = Quantizer::new(&matrices);
        let raw_quant_field = Plane::default();
        let epf_sharpness = Plane::default();
        let cmap = ColorCorrelationMap::default();
        let image_features = ImageFeatures::new_in(memory_manager);
        let coeff_order_size = 0;
        let coeff_orders = Vec::new();
        let quant_dc = Plane::default();
        let dc_storage = Image3::default();
        let dc_source = DcSource::Storage;
        let block_ctx_map = BlockCtxMap::default();
        let dc_frames = std::array::from_fn(|_| Image3::default());
        let mut reference_frames = std::array::from_fn(|_| ReferenceFrame::default());
        let num_histograms = 0;
        for reference in &mut reference_frames {
            reference.frame = Some(Box::new(ImageBundle::new_in(memory_manager, None)));
        }
        Self {
            memory_manager,
            metadata,
            frame_dim,
            ac_strategy,
            matrices,
            quantizer,
            raw_quant_field,
            epf_sharpness,
            cmap,
            image_features,
            coeff_order_size,
            coeff_orders,
            quant_dc,
            dc_storage,
            dc_source,
            block_ctx_map,
            dc_frames: std::sync::Arc::new(crate::jxl::base::sync_cell::SyncRefCell::new(
                dc_frames,
            )),
            reference_frames: std::sync::Arc::new(crate::jxl::base::sync_cell::SyncRefCell::new(
                reference_frames,
            )),
            num_histograms,
        }
    }
    pub fn have_memory_manager(&self) -> bool {
        self.memory_manager.is_some()
    }
    pub fn memory_manager(&self) -> MemoryManagerPtr {
        self.memory_manager
    }
    pub fn dc(&self) -> DcImage<'_> {
        match self.dc_source {
            DcSource::Storage => DcImage::Storage(&self.dc_storage),
            DcSource::Frame(i) => DcImage::Frame(self.dc_frames.borrow(), i),
        }
    }
    pub fn bind_own_reference_frames(&mut self) {
        self.image_features
            .patches
            .borrow_mut()
            .bind_own_reference_frames();
    }
}

pub fn initialize_passes_shared_state<'a>(
    header: &FrameHeader<'a>,
    shared: &mut PassesSharedState<'a>,
    encoder: bool,
) -> Status {
    let metadata = header
        .nonserialized_metadata
        .ok_or(StatusCode::GenericError)?;
    shared.metadata = Some(metadata);
    shared.frame_dim = header.to_frame_dimensions();
    shared.bind_own_reference_frames();
    let dim = &shared.frame_dim;
    let memory_manager = shared.memory_manager;
    shared.ac_strategy =
        AcStrategyImage::create_in(memory_manager, dim.xsize_blocks, dim.ysize_blocks)?;
    shared.raw_quant_field =
        Plane::create_in(dim.xsize_blocks, dim.ysize_blocks, 0, memory_manager)?;
    shared.epf_sharpness = Plane::create_in(dim.xsize_blocks, dim.ysize_blocks, 0, memory_manager)?;
    // The original call uses ColorCorrelationMap::Create's default xyb=true.
    shared.cmap.assign(ColorCorrelationMap::create_in(
        memory_manager,
        dim.xsize,
        dim.ysize,
        true,
    )?);
    shared.coeff_order_size = COEFF_ORDER_MAX_SIZE;
    if encoder
        && shared.coeff_orders.len()
            < (header.passes.num_passes as usize).wrapping_mul(COEFF_ORDER_MAX_SIZE)
        && header.encoding == FrameEncoding::VAR_DCT
    {
        shared.coeff_orders.resize(
            (header.passes.num_passes as usize).wrapping_mul(COEFF_ORDER_MAX_SIZE),
            0,
        );
    }
    shared.quant_dc = Plane::create_in(dim.xsize_blocks, dim.ysize_blocks, 0, memory_manager)?;
    let use_dc_frame = header.flags & FLAG_USE_DC_FRAME != 0;
    if !encoder && use_dc_frame {
        if header.dc_level == 4 {
            return Err(StatusCode::GenericError);
        }
        shared.dc_storage.assign(Image3::default());
        shared.dc_source = DcSource::Frame(header.dc_level as usize);
        if shared.dc().xsize() == 0 {
            return Err(StatusCode::GenericError);
        }
        zero_fill_image(&mut shared.quant_dc);
    } else {
        shared.dc_storage.assign(Image3::create_in(
            dim.xsize_blocks,
            dim.ysize_blocks,
            memory_manager,
        )?);
        shared.dc_source = DcSource::Storage;
    }
    Ok(())
}
