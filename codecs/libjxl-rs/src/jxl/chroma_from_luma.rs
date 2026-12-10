// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! ColorCorrelation and ColorCorrelationMap from lib/jxl/chroma_from_luma.{h,cc}.
//! The scalar reference's contraction sites and partial DecodeDC state remain
//! explicit. Image planes allocate through the given memory manager.

use super::base::float::mul_add_f32;
use super::base::status::{Status, StatusCode, StatusOr};
use super::cms::opsin_params::Y_TO_B_RATIO;
use super::dec_bit_reader::BitReader;
use super::field_encodings::{U32Enc, bits_offset, val};
use super::fields::{f16_coder, u32_coder};
use super::frame_dimensions::BLOCK_DIM;
use super::image::Plane;
use super::image_ops::zero_fill_image;
use super::memory_manager_internal::MemoryManagerPtr;

pub const COLOR_TILE_DIM: usize = 64;
pub const COLOR_TILE_DIM_IN_BLOCKS: usize = COLOR_TILE_DIM / BLOCK_DIM;
pub const DEFAULT_COLOR_FACTOR: u8 = 84;
pub const CFL_FIXED_POINT_PRECISION: u8 = 11;
pub const CFL_FIXED_POINT_RATIO_MAX: i32 = (256 << CFL_FIXED_POINT_PRECISION) - 1;
pub const COLOR_FACTOR_DIST: U32Enc = U32Enc::new(
    val(DEFAULT_COLOR_FACTOR as u32),
    val(256),
    bits_offset(8, 2),
    bits_offset(16, 258),
);

#[derive(Clone)]
pub struct ColorCorrelation {
    dc_factors: [f32; 4],
    color_factor: u32,
    color_scale: f32,
    base_correlation_x: f32,
    base_correlation_b: f32,
    ytox_dc: i32,
    ytob_dc: i32,
}
impl Default for ColorCorrelation {
    fn default() -> Self {
        Self {
            dc_factors: [0.0; 4],
            color_factor: u32::from(DEFAULT_COLOR_FACTOR),
            color_scale: 1.0 / f32::from(DEFAULT_COLOR_FACTOR),
            base_correlation_x: 0.0,
            base_correlation_b: Y_TO_B_RATIO,
            ytox_dc: 0,
            ytob_dc: 0,
        }
    }
}
impl ColorCorrelation {
    pub fn y_to_x_ratio(&self, factor: i32) -> f32 {
        mul_add_f32(factor as f32, self.color_scale, self.base_correlation_x)
    }
    pub fn y_to_b_ratio(&self, factor: i32) -> f32 {
        mul_add_f32(factor as f32, self.color_scale, self.base_correlation_b)
    }
    // vardct kernels: YtoXRatio/YtoBRatio inlined into a SIMD target's
    // DecodeGroupImpl (HWY_NAMESPACE, whose target attributes include FMA on
    // NEON and AVX2): Clang contracts `base + x_factor * color_scale` to one
    // fused operation on both targets, also on x86-64 where the scalar
    // build cannot (port ADR 0004).
    pub fn y_to_x_ratio_simd(&self, factor: i32) -> f32 {
        (factor as f32).mul_add(self.color_scale, self.base_correlation_x)
    }
    pub fn y_to_b_ratio_simd(&self, factor: i32) -> f32 {
        (factor as f32).mul_add(self.color_scale, self.base_correlation_b)
    }
    pub fn is_jpeg_compatible(&self) -> bool {
        self.base_correlation_x == 0.0
            && self.base_correlation_b == 0.0
            && self.ytob_dc == 0
            && self.ytox_dc == 0
            && self.color_factor == u32::from(DEFAULT_COLOR_FACTOR)
    }
    pub fn ratio_jpeg(factor: i32) -> i32 {
        factor
            .checked_mul(1 << CFL_FIXED_POINT_PRECISION)
            .expect("source fixed-point product must fit i32")
            / i32::from(DEFAULT_COLOR_FACTOR)
    }
    pub fn set_color_factor(&mut self, factor: u32) {
        self.color_factor = factor;
        self.color_scale = 1.0 / self.color_factor as f32;
        self.recompute_dc_factors();
    }
    pub fn set_y_to_b_dc(&mut self, value: i32) {
        self.ytob_dc = value;
        self.recompute_dc_factors();
    }
    pub fn set_y_to_x_dc(&mut self, value: i32) {
        self.ytox_dc = value;
        self.recompute_dc_factors();
    }
    pub fn y_to_x_dc(&self) -> i32 {
        self.ytox_dc
    }
    pub fn y_to_b_dc(&self) -> i32 {
        self.ytob_dc
    }
    pub fn color_factor(&self) -> f32 {
        self.color_factor as f32
    }
    pub fn raw_color_factor(&self) -> u32 {
        self.color_factor
    }
    pub fn color_scale(&self) -> f32 {
        self.color_scale
    }
    pub fn base_correlation_x(&self) -> f32 {
        self.base_correlation_x
    }
    pub fn base_correlation_b(&self) -> f32 {
        self.base_correlation_b
    }
    pub fn dc_factors(&self) -> &[f32; 4] {
        &self.dc_factors
    }
    pub fn recompute_dc_factors(&mut self) {
        self.dc_factors[0] = self.y_to_x_ratio(self.ytox_dc);
        self.dc_factors[2] = self.y_to_b_ratio(self.ytob_dc);
    }
    pub fn decode_dc(&mut self, reader: &mut BitReader<'_>) -> Status {
        if reader.read_fixed_bits::<1>() == 1 {
            return Ok(());
        }
        self.set_color_factor(u32_coder::read(COLOR_FACTOR_DIST, reader));
        f16_coder::read(reader, &mut self.base_correlation_x)?;
        if self.base_correlation_x.abs() > 4.0 {
            return Err(StatusCode::GenericError);
        }
        f16_coder::read(reader, &mut self.base_correlation_b)?;
        if self.base_correlation_b.abs() > 4.0 {
            return Err(StatusCode::GenericError);
        }
        self.ytox_dc = reader.read_fixed_bits::<8>() as i32 + i32::from(i8::MIN);
        self.ytob_dc = reader.read_fixed_bits::<8>() as i32 + i32::from(i8::MIN);
        self.recompute_dc_factors();
        Ok(())
    }
}

#[derive(Default)]
pub struct ColorCorrelationMap {
    // Declared in reverse of C++ order (`ytox_map`, `ytob_map`) so Rust's
    // forward field drop matches C++'s reverse destructor order.
    pub ytob_map: Plane<i8>,
    pub ytox_map: Plane<i8>,
    base: std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<ColorCorrelation>>,
}
impl ColorCorrelationMap {
    pub fn create(xsize: usize, ysize: usize, xyb: bool) -> StatusOr<Self> {
        Self::create_in(MemoryManagerPtr::NATIVE, xsize, ysize, xyb)
    }
    /// The source ColorCorrelationMap::Create(memory_manager, xsize, ysize, XYB).
    pub fn create_in(
        memory_manager: MemoryManagerPtr,
        xsize: usize,
        ysize: usize,
        xyb: bool,
    ) -> StatusOr<Self> {
        let mut result = Self::default();
        let xblocks = xsize.wrapping_add(COLOR_TILE_DIM - 1) / COLOR_TILE_DIM;
        let yblocks = ysize.wrapping_add(COLOR_TILE_DIM - 1) / COLOR_TILE_DIM;
        result.ytox_map = Plane::create_in(xblocks, yblocks, 0, memory_manager)?;
        result.ytob_map = Plane::create_in(xblocks, yblocks, 0, memory_manager)?;
        zero_fill_image(&mut result.ytox_map);
        zero_fill_image(&mut result.ytob_map);
        if !xyb {
            result.base.borrow_mut().base_correlation_b = 0.0;
        }
        result.base.borrow_mut().recompute_dc_factors();
        Ok(result)
    }
    /// The implicit move assignment: `ytox_map` is assigned before `ytob_map`,
    /// releasing old maps first to last. Plain Rust assignment instead drops
    /// fields in the destructor's last-to-first order.
    pub fn assign(&mut self, mut source: Self) {
        self.ytox_map = std::mem::take(&mut source.ytox_map);
        self.ytob_map = std::mem::take(&mut source.ytob_map);
        self.base = source.base;
    }
    /// A map of this map's size with zeroed tile maps and a copy of its base
    /// correlation, for a thread of the encoder's concurrent tile tasks
    /// (port ADR 0003, "Concurrent encoder tasks").
    pub(crate) fn working_copy_in(&self, memory_manager: MemoryManagerPtr) -> StatusOr<Self> {
        let mut result = Self {
            ytox_map: Plane::create_in(
                self.ytox_map.xsize(),
                self.ytox_map.ysize(),
                0,
                memory_manager,
            )?,
            ytob_map: Plane::create_in(
                self.ytob_map.xsize(),
                self.ytob_map.ysize(),
                0,
                memory_manager,
            )?,
            ..Self::default()
        };
        zero_fill_image(&mut result.ytox_map);
        zero_fill_image(&mut result.ytob_map);
        let base = self.base.borrow().clone();
        *result.base.borrow_mut() = base;
        Ok(result)
    }
    pub fn base(&self) -> std::sync::RwLockReadGuard<'_, ColorCorrelation> {
        self.base.borrow()
    }
    pub fn base_shared(
        &self,
    ) -> std::sync::Arc<crate::jxl::base::sync_cell::SyncRefCell<ColorCorrelation>> {
        std::sync::Arc::clone(&self.base)
    }
    pub fn decode_dc(&mut self, reader: &mut BitReader<'_>) -> Status {
        self.base.borrow_mut().decode_dc(reader)
    }
}
