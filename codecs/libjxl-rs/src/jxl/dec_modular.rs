// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! ModularStreamId storage, constructors, index mapping, and `debug_string`
//! from `lib/jxl/dec_modular.{h,cc}`, and sample conversion from
//! `lib/jxl/dec_modular.cc`. ModularFrameDecoder storage, Init,
//! DecodeGlobalInfo, and MaybeDropFullImage retain their complete source
//! control flow. DecodeGroup and image-to-pipeline conversion support both the
//! simple and low-memory pipelines (`dec_frame.rs` / `decode.rs` own full
//! decoder state orchestration); FinalizeDecoding runs its transforms and
//! groups on the frame's pool: the transforms' row tasks serialized by
//! `run_on_pool_exclusive`, the group tasks concurrently through
//! `run_on_pool_shared` (port ADR 0003, "Concurrent decoder tasks"), as
//! DecodeGroup's are in the frame decoder, which reads `ModularGroupContext`
//! and defers its full-image writes to `PendingGroupWrite`. VarDCT DC and AC
//! metadata decoding preserve their reached dequantization, context, strategy,
//! sharpness, and sigma updates. The three Highway kernels keep their one-lane
//! scalar paths here and dispatch to NEON/AVX2 via `dec_modular_simd`
//! (AVX-512/SVE tracked in #245); disjoint row slices replace restrict
//! pointers. Custom-float shifts retain source caller preconditions. Kind
//! retains raw fixed-underlying-type enum values: the source switch leaves an
//! unknown kind's initialized index at zero. All size_t arithmetic wraps.

use super::ac_strategy::{AcStrategy, AcStrategyType};
use super::base::bits::ceil_log2_nonzero;
use super::base::data_parallel::{ExclusiveSection, ThreadPool, run_on_pool_shared};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::compressed_dc::dequant_dc;
use super::dec_ans::{ANSCode, decode_histograms};
use super::dec_bit_reader::BitReader;
use super::dec_cache::{DecoderShared, PassesDecoderState};
use super::dec_modular_simd::{multiply_sum_simd, rgb_from_single_simd, single_from_single_simd};
use super::epf::compute_sigma;
use super::frame_dimensions::FrameDimensions;
use super::frame_header::{ColorTransform, FLAG_NOISE, FrameEncoding, FrameHeader};
use super::hwy::decoder_target;
use super::image::Plane;
use super::image_ops::{convert_plane_and_clamp_i32_to_i8, copy_rect_to, zero_fill_image};
use super::loop_filter::EPF_SHARP_ENTRIES;
use super::memory_manager_internal::MemoryManagerPtr;
use super::modular::encoding::dec_ma::{Tree, decode_tree};
use super::modular::encoding::encoding::{GroupHeader, modular_generic_decompress};
use super::modular::modular_image::{Channel, Image};
use super::modular::options::ModularOptions;
use super::modular::transform::transform::{Transform, TransformId};
use super::passes_state::PassesSharedState;
use super::quant_weights::{DequantMatrices, NUM_QUANT_TABLES};
use super::quantizer::Quantizer;
use super::render_pipeline::render_pipeline::RenderPipeline;
use super::render_pipeline::simple_render_pipeline::RenderPipelineInput;
use std::sync::atomic::Ordering;

fn shift_right(n: usize, shift: i32) -> usize {
    assert!(
        (0..usize::BITS as i32).contains(&shift),
        "source shift precondition"
    );
    n >> shift
}
fn div_ceil_shift(n: usize, shift: i32) -> usize {
    assert!((0..31).contains(&shift), "source int shift precondition");
    let d = 1usize << shift;
    n.wrapping_add(d - 1) / d
}

pub fn multiply_sum(
    xsize: usize,
    row_in: &[i32],
    row_in_y: &[i32],
    factor: f32,
    row_out: &mut [f32],
) {
    assert!(row_in.len() >= xsize && row_in_y.len() >= xsize && row_out.len() >= xsize);
    for x in 0..xsize {
        let input = row_in[x].wrapping_add(row_in_y[x]);
        row_out[x] = input as f32 * factor;
    }
}

pub fn rgb_from_single(
    xsize: usize,
    row_in: &[i32],
    factor: f32,
    out_r: &mut [f32],
    out_g: &mut [f32],
    out_b: &mut [f32],
) {
    assert!(
        row_in.len() >= xsize
            && out_r.len() >= xsize
            && out_g.len() >= xsize
            && out_b.len() >= xsize
    );
    for x in 0..xsize {
        let output = row_in[x] as f32 * factor;
        out_r[x] = output;
        out_g[x] = output;
        out_b[x] = output;
    }
}

pub fn single_from_single(xsize: usize, row_in: &[i32], factor: f32, row_out: &mut [f32]) {
    assert!(row_in.len() >= xsize && row_out.len() >= xsize);
    for x in 0..xsize {
        row_out[x] = row_in[x] as f32 * factor;
    }
}

pub fn single_from_single_accurate(xsize: usize, row_in: &[i32], factor: f64, row_out: &mut [f32]) {
    assert!(row_in.len() >= xsize && row_out.len() >= xsize);
    for x in 0..xsize {
        row_out[x] = (row_in[x] as f64 * factor) as f32;
    }
}

/// Convert a custom floating-point bit pattern to binary32 without rounding.
///
/// Both rows must contain `xsize` samples. Except for binary32, the source
/// requires positive width, 1..=8 exponent bits, and 0..=23 mantissa bits.
pub fn int_to_float(
    row_in: &[i32],
    row_out: &mut [f32],
    xsize: usize,
    bits: i32,
    exp_bits: i32,
) -> Status {
    if bits == 32 {
        if exp_bits != 8 {
            return Err(StatusCode::GenericError);
        }
        assert!(row_in.len() >= xsize && row_out.len() >= xsize);
        for x in 0..xsize {
            row_out[x] = f32::from_bits(row_in[x] as u32);
        }
        return Ok(());
    }
    assert!(
        (1..=31).contains(&bits)
            && (1..=8).contains(&exp_bits)
            && bits > exp_bits
            && bits - exp_bits - 1 <= 23
    );
    let exp_bias = (1 << (exp_bits - 1)) - 1;
    let sign_shift = bits - 1;
    let mant_bits = bits - exp_bits - 1;
    let mant_shift = 23 - mant_bits;
    assert!(row_in.len() >= xsize && row_out.len() >= xsize);
    for x in 0..xsize {
        let mut f = row_in[x] as u32;
        let signbit = f >> sign_shift;
        f &= (1 << sign_shift) - 1;
        if f == 0 {
            row_out[x] = if signbit != 0 { -0.0 } else { 0.0 };
            continue;
        }
        let mut exp = (f >> mant_bits) as i32;
        let mut mantissa = (f & ((1 << mant_bits) - 1)) as i32;
        if exp == (1 << exp_bits) - 1 {
            f = if signbit != 0 { 0x8000_0000 } else { 0 };
            f |= 0b1111_1111 << 23;
            f |= (mantissa << mant_shift) as u32;
            row_out[x] = f32::from_bits(f);
            continue;
        }
        mantissa <<= mant_shift;
        if exp == 0 && exp_bits < 8 {
            while mantissa & 0x80_0000 == 0 {
                mantissa <<= 1;
                exp -= 1;
            }
            exp += 1;
            mantissa &= 0x7f_ffff;
        }
        exp -= exp_bias;
        exp += 127;
        if exp < 0 {
            return Err(StatusCode::GenericError);
        }
        f = if signbit != 0 { 0x8000_0000 } else { 0 };
        f |= (exp << 23) as u32;
        f |= mantissa as u32;
        row_out[x] = f32::from_bits(f);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(transparent)]
pub struct ModularStreamKind(pub i32);
impl ModularStreamKind {
    pub const GLOBAL_DATA: Self = Self(0);
    pub const VAR_DCT_DC: Self = Self(1);
    pub const MODULAR_DC: Self = Self(2);
    pub const AC_METADATA: Self = Self(3);
    pub const QUANT_TABLE: Self = Self(4);
    pub const MODULAR_AC: Self = Self(5);
}
#[derive(Clone, Copy, Debug)]
pub struct ModularStreamId {
    pub kind: ModularStreamKind,
    pub quant_table_id: usize,
    pub group_id: usize,
    pub pass_id: usize,
}
impl ModularStreamId {
    pub fn id(&self, frame_dim: &FrameDimensions) -> usize {
        match self.kind {
            ModularStreamKind::GLOBAL_DATA => 0,
            ModularStreamKind::VAR_DCT_DC => 1usize.wrapping_add(self.group_id),
            ModularStreamKind::MODULAR_DC => 1usize
                .wrapping_add(frame_dim.num_dc_groups)
                .wrapping_add(self.group_id),
            ModularStreamKind::AC_METADATA => 1usize
                .wrapping_add(frame_dim.num_dc_groups.wrapping_mul(2))
                .wrapping_add(self.group_id),
            ModularStreamKind::QUANT_TABLE => 1usize
                .wrapping_add(frame_dim.num_dc_groups.wrapping_mul(3))
                .wrapping_add(self.quant_table_id),
            ModularStreamKind::MODULAR_AC => 1usize
                .wrapping_add(frame_dim.num_dc_groups.wrapping_mul(3))
                .wrapping_add(NUM_QUANT_TABLES as usize)
                .wrapping_add(frame_dim.num_groups.wrapping_mul(self.pass_id))
                .wrapping_add(self.group_id),
            _ => 0,
        }
    }
    pub fn global() -> Self {
        Self {
            kind: ModularStreamKind::GLOBAL_DATA,
            quant_table_id: 0,
            group_id: 0,
            pass_id: 0,
        }
    }
    pub fn var_dct_dc(group_id: usize) -> Self {
        Self {
            kind: ModularStreamKind::VAR_DCT_DC,
            group_id,
            ..Self::global()
        }
    }
    pub fn modular_dc(group_id: usize) -> Self {
        Self {
            kind: ModularStreamKind::MODULAR_DC,
            group_id,
            ..Self::global()
        }
    }
    pub fn ac_metadata(group_id: usize) -> Self {
        Self {
            kind: ModularStreamKind::AC_METADATA,
            group_id,
            ..Self::global()
        }
    }
    pub fn quant_table(quant_table_id: usize) -> StatusOr<Self> {
        if quant_table_id >= NUM_QUANT_TABLES as usize {
            return Err(StatusCode::GenericError);
        }
        Ok(Self {
            kind: ModularStreamKind::QUANT_TABLE,
            quant_table_id,
            ..Self::global()
        })
    }
    pub fn modular_ac(group_id: usize, pass_id: usize) -> Self {
        Self {
            kind: ModularStreamKind::MODULAR_AC,
            group_id,
            pass_id,
            ..Self::global()
        }
    }
    pub fn num(frame_dim: &FrameDimensions, passes: usize) -> usize {
        Self::modular_ac(0, passes).id(frame_dim)
    }
    /// Source `ModularStreamId::DebugString()` from `lib/jxl/dec_modular.cc`.
    pub fn debug_string(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::from(match self.kind {
            ModularStreamKind::GLOBAL_DATA => "ModularGlobal",
            ModularStreamKind::VAR_DCT_DC => "VarDCTDC",
            ModularStreamKind::MODULAR_DC => "ModularDC",
            ModularStreamKind::AC_METADATA => "ACMeta",
            ModularStreamKind::QUANT_TABLE => "QuantTable",
            ModularStreamKind::MODULAR_AC => "ModularAC",
            _ => "",
        });
        if matches!(
            self.kind,
            ModularStreamKind::VAR_DCT_DC
                | ModularStreamKind::MODULAR_DC
                | ModularStreamKind::AC_METADATA
                | ModularStreamKind::MODULAR_AC
        ) {
            let _ = write!(out, " group {}", self.group_id);
        }
        if self.kind == ModularStreamKind::MODULAR_AC {
            let _ = write!(out, " pass {}", self.pass_id);
        }
        if self.kind == ModularStreamKind::QUANT_TABLE {
            let _ = write!(out, " {}", self.quant_table_id);
        }
        out
    }
}

/// Original frame decoder owners. Safe initial values for source-indeterminate
/// fields do not give them source meaning before Init/DecodeGlobalInfo assigns
/// them. Images allocate through the decoder's memory manager.
pub struct ModularFrameDecoder {
    memory_manager: MemoryManagerPtr,
    full_image: Image,
    global_transform: Vec<Transform>,
    frame_dim: FrameDimensions,
    do_color: bool,
    have_something: bool,
    use_full_image: bool,
    all_same_shift: bool,
    tree: Tree,
    code: ANSCode,
    context_map: Vec<u8>,
    global_header: GroupHeader,
}
impl Default for ModularFrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for ModularFrameDecoder {
    /// The implicit destructor's reverse member order: the global code's
    /// alias tables before the full image's channels.
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.code));
        drop(std::mem::take(&mut self.full_image));
    }
}
impl ModularFrameDecoder {
    pub fn new() -> Self {
        Self::new_in(MemoryManagerPtr::NATIVE)
    }
    /// The source ModularFrameDecoder(JxlMemoryManager*) constructor.
    pub fn new_in(memory_manager: MemoryManagerPtr) -> Self {
        Self {
            memory_manager,
            full_image: Image::empty_in(memory_manager),
            global_transform: Vec::new(),
            frame_dim: FrameDimensions::default(),
            do_color: false,
            have_something: false,
            use_full_image: true,
            all_same_shift: false,
            tree: Vec::new(),
            code: ANSCode::default(),
            context_map: Vec::new(),
            global_header: GroupHeader::default(),
        }
    }
    pub fn init(&mut self, new_frame_dim: &FrameDimensions) {
        self.frame_dim = *new_frame_dim;
    }
    pub fn decode_global_info(
        &mut self,
        reader: &mut BitReader<'_>,
        frame_header: &FrameHeader<'_>,
        allow_truncated_group: bool,
    ) -> Status {
        let memory_manager = self.memory_manager;
        let decode_color = frame_header.encoding == FrameEncoding::MODULAR;
        let metadata = &frame_header
            .nonserialized_metadata
            .expect("source requires frame metadata")
            .m;
        let is_gray = metadata.color_encoding.is_gray();
        let mut nb_chans = 3usize;
        if is_gray && frame_header.color_transform == ColorTransform::NONE {
            nb_chans = 1;
        }
        self.do_color = decode_color;
        let nb_extra = metadata.extra_channel_info.len();
        let has_tree = reader.read_bits(1) != 0;
        #[expect(
            clippy::collapsible_if,
            reason = "Keep the original truncation guard outside the tree-presence branch."
        )]
        if !allow_truncated_group
            || reader.total_bits_consumed() < reader.total_bytes().wrapping_mul(8)
        {
            if has_tree {
                let tree_size_limit = (1usize << 22).min(
                    1024usize.wrapping_add(
                        self.frame_dim
                            .xsize
                            .wrapping_mul(self.frame_dim.ysize)
                            .wrapping_mul(nb_chans.wrapping_add(nb_extra))
                            / 16,
                    ),
                );
                decode_tree(memory_manager, reader, &mut self.tree, tree_size_limit)?;
                decode_histograms(
                    memory_manager,
                    reader,
                    self.tree.len().wrapping_add(1) / 2,
                    &mut self.code,
                    &mut self.context_map,
                    false,
                )?;
            }
        }
        if !self.do_color {
            nb_chans = 0;
        }
        let fp = metadata.bit_depth.floating_point_sample;
        #[expect(
            clippy::if_same_then_else,
            reason = "Preserve the distinct original uint32 and greater-than-32 rejection checkpoints."
        )]
        if metadata.bit_depth.bits_per_sample >= 32
            && self.do_color
            && frame_header.color_transform != ColorTransform::XYB
        {
            if metadata.bit_depth.bits_per_sample == 32 && !fp {
                return Err(StatusCode::GenericError);
            } else if metadata.bit_depth.bits_per_sample > 32 {
                return Err(StatusCode::GenericError);
            }
        }
        let mut gi = Image::create_in(
            memory_manager,
            self.frame_dim.xsize,
            self.frame_dim.ysize,
            metadata.bit_depth.bits_per_sample as i32,
            nb_chans.wrapping_add(nb_extra) as i32,
        )?;
        self.all_same_shift = true;
        if frame_header.color_transform == ColorTransform::YCBCR {
            for c in 0..nb_chans {
                gi.channel[c].hshift = frame_header.chroma_subsampling.h_shift(c) as i32;
                gi.channel[c].vshift = frame_header.chroma_subsampling.v_shift(c) as i32;
                let xsize_shifted = self
                    .frame_dim
                    .xsize
                    .wrapping_add((1usize << gi.channel[c].hshift) - 1)
                    / (1usize << gi.channel[c].hshift);
                let ysize_shifted = self
                    .frame_dim
                    .ysize
                    .wrapping_add((1usize << gi.channel[c].vshift) - 1)
                    / (1usize << gi.channel[c].vshift);
                gi.channel[c].shrink_to(xsize_shifted as i32, ysize_shifted as i32)?;
                if gi.channel[c].hshift != gi.channel[0].hshift
                    || gi.channel[c].vshift != gi.channel[0].vshift
                {
                    self.all_same_shift = false;
                }
            }
        }
        for ec in 0..nb_extra {
            let c = nb_chans + ec;
            let ecups = frame_header.extra_channel_upsampling[ec] as usize;
            let w = self.frame_dim.xsize_upsampled.wrapping_add(ecups - 1) / ecups;
            let h = self.frame_dim.ysize_upsampled.wrapping_add(ecups - 1) / ecups;
            gi.channel[c].shrink_to(w as i32, h as i32)?;
            let shift = (ceil_log2_nonzero(ecups) as i32)
                .wrapping_sub(ceil_log2_nonzero(frame_header.upsampling as usize) as i32);
            gi.channel[c].hshift = shift;
            gi.channel[c].vshift = shift;
            if gi.channel[c].hshift != gi.channel[0].hshift
                || gi.channel[c].vshift != gi.channel[0].vshift
            {
                self.all_same_shift = false;
            }
        }
        let mut options = ModularOptions {
            max_chan_size: self.frame_dim.group_dim,
            group_dim: self.frame_dim.group_dim,
            ..ModularOptions::default()
        };
        let dec_status = modular_generic_decompress(
            reader,
            &mut gi,
            Some(&mut self.global_header),
            ModularStreamId::global().id(&self.frame_dim),
            &mut options,
            false,
            Some(&self.tree),
            Some(&self.code),
            Some(&self.context_map),
            allow_truncated_group,
        );
        if !allow_truncated_group {
            dec_status?;
        }
        if dec_status.is_err_and(StatusCode::is_fatal_error) {
            return Err(StatusCode::GenericError);
        }
        self.have_something = false;
        for (c, gic) in gi.channel.iter().enumerate() {
            if c >= gi.nb_meta_channels
                && gic.w <= self.frame_dim.group_dim
                && gic.h <= self.frame_dim.group_dim
            {
                self.have_something = true;
            }
        }
        if !self.have_something
            && self.all_same_shift
            && gi.transform.len() == 1
            && gi.transform[0].id == TransformId::RCT
        {
            self.global_transform = gi.transform.clone();
            gi.transform.clear();
        }
        self.full_image.move_assign(&mut gi);
        dec_status
    }
    pub fn maybe_drop_full_image(&mut self) {
        if self.full_image.transform.is_empty() && !self.have_something && self.all_same_shift {
            self.use_full_image = false;
            for ch in &mut self.full_image.channel {
                ch.plane = Plane::default();
            }
        }
    }
    pub fn decode_var_dct_dc(
        &mut self,
        header: &FrameHeader<'_>,
        group_id: usize,
        reader: &mut BitReader<'_>,
        state: &mut PassesDecoderState<'_, '_>,
    ) -> Status {
        let memory_manager = state.memory_manager();
        let rect = state.shared().frame_dim.dc_group_rect(group_id);
        let (image, multiplier) = self.group_context().decode_var_dct_dc_image(
            header,
            group_id,
            reader,
            memory_manager,
            rect,
        )?;
        commit_var_dct_dc(header, rect, &image, multiplier, state);
        Ok(())
    }
    pub fn decode_ac_metadata(
        &mut self,
        header: &FrameHeader<'_>,
        group_id: usize,
        reader: &mut BitReader<'_>,
        state: &mut PassesDecoderState<'_, '_>,
    ) -> Status {
        let memory_manager = state.memory_manager();
        let rect = state.shared().frame_dim.dc_group_rect(group_id);
        let metadata = self.group_context().decode_ac_metadata_image(
            group_id,
            reader,
            memory_manager,
            rect,
        )?;
        commit_ac_metadata(header, rect, &metadata, state)
    }
    /// Complete original DecodeGroup. The optional decoder-state pointer is
    /// reified as its actual const shared-state dependency; pipeline storage
    /// is borrowed separately. No PassesDecoderState constructor is substituted.
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep original group, shift, reader, state, and output checkpoint parameters."
    )]
    pub fn decode_group(
        &mut self,
        header: &FrameHeader<'_>,
        rect: Rect,
        reader: Option<&mut BitReader<'_>>,
        min_shift: i32,
        max_shift: i32,
        stream: &ModularStreamId,
        zerofill: bool,
        shared: Option<&PassesSharedState<'_>>,
        input: Option<&mut RenderPipelineInput<'_, '_>>,
        allow_truncated: bool,
        should_run_pipeline: Option<&mut bool>,
    ) -> Status {
        let (context, full_image) = self.split_for_groups();
        context
            .decode_group(
                header,
                rect,
                reader,
                min_shift,
                max_shift,
                stream,
                zerofill,
                shared.map(|shared| &shared.matrices),
                input,
                allow_truncated,
                should_run_pipeline,
            )?
            .write_to(full_image)
    }
    /// The group-decoding state, borrowed apart from the full image's
    /// planes, which only `PendingGroupWrite::write_to` writes (port ADR
    /// 0003, "Concurrent decoder tasks").
    pub fn split_for_groups(&mut self) -> (ModularGroupContext<'_>, &mut Image) {
        let channels = self
            .full_image
            .channel
            .iter()
            .map(|ch| ChannelGeometry {
                w: ch.w,
                h: ch.h,
                hshift: ch.hshift,
                vshift: ch.vshift,
            })
            .collect();
        let context = ModularGroupContext {
            memory_manager: self.memory_manager,
            frame_dim: self.frame_dim,
            do_color: self.do_color,
            use_full_image: self.use_full_image,
            tree: &self.tree,
            code: &self.code,
            context_map: &self.context_map,
            global_header: &self.global_header,
            global_transform: &self.global_transform,
            bitdepth: self.full_image.bitdepth,
            nb_meta_channels: self.full_image.nb_meta_channels,
            channels,
        };
        (context, &mut self.full_image)
    }
    /// Original ModularImageToDecodedRect with a null pool. Its only decoder
    /// state read is shared->matrices; the actual shared owner is borrowed.
    pub fn modular_image_to_decoded_rect(
        &self,
        header: &FrameHeader<'_>,
        gi: &Image,
        shared: Option<&PassesSharedState<'_>>,
        input: &mut RenderPipelineInput<'_, '_>,
        modular_rect: Rect,
    ) -> Status {
        self.group_context().modular_image_to_decoded_rect(
            header,
            gi,
            shared.map(|shared| &shared.matrices),
            input,
            modular_rect,
        )
    }
    /// The group-decoding state without the full image's planes.
    pub fn group_context(&self) -> ModularGroupContext<'_> {
        ModularGroupContext {
            memory_manager: self.memory_manager,
            frame_dim: self.frame_dim,
            do_color: self.do_color,
            use_full_image: self.use_full_image,
            tree: &self.tree,
            code: &self.code,
            context_map: &self.context_map,
            global_header: &self.global_header,
            global_transform: &self.global_transform,
            bitdepth: self.full_image.bitdepth,
            nb_meta_channels: self.full_image.nb_meta_channels,
            channels: Vec::new(),
        }
    }
}

/// The ModularFrameDecoder state that DecodeGroup and
/// ModularImageToDecodedRect read, apart from the full image's planes (port
/// ADR 0003, "Concurrent decoder tasks"): the global tree, code and context
/// map, the transforms, the flags and a copy of the full image's channel
/// geometry. It is `Sync`, so group tasks read it concurrently; the planes
/// are written only through `PendingGroupWrite::write_to`.
pub struct ModularGroupContext<'a> {
    memory_manager: MemoryManagerPtr,
    frame_dim: FrameDimensions,
    do_color: bool,
    use_full_image: bool,
    tree: &'a Tree,
    code: &'a ANSCode,
    context_map: &'a [u8],
    global_header: &'a GroupHeader,
    global_transform: &'a [Transform],
    bitdepth: i32,
    nb_meta_channels: usize,
    channels: Vec<ChannelGeometry>,
}
impl ModularGroupContext<'_> {
    pub fn use_full_image(&self) -> bool {
        self.use_full_image
    }
    /// DecodeVarDCTDC up to DequantDC: the group's quantized DC image and
    /// its multiplier, decoded from the shared state; see
    /// `commit_var_dct_dc`.
    pub fn decode_var_dct_dc_image(
        &self,
        header: &FrameHeader<'_>,
        group_id: usize,
        reader: &mut BitReader<'_>,
        memory_manager: MemoryManagerPtr,
        rect: Rect,
    ) -> StatusOr<(Image, f32)> {
        let mut image =
            Image::create_in(memory_manager, rect.xsize(), rect.ysize(), self.bitdepth, 3)?;
        let stream_id = ModularStreamId::var_dct_dc(group_id).id(&self.frame_dim);
        reader.refill();
        let extra_precision = reader.read_fixed_bits::<2>();
        let multiplier = 1.0f32 / (1 << extra_precision) as f32;
        let mut options = ModularOptions::default();
        for c in 0..3 {
            let channel = &mut image.channel[if c < 2 { c ^ 1 } else { c }];
            channel.w >>= header.chroma_subsampling.h_shift(c);
            channel.h >>= header.chroma_subsampling.v_shift(c);
            channel.shrink()?;
        }
        if modular_generic_decompress(
            reader,
            &mut image,
            None,
            stream_id,
            &mut options,
            true,
            Some(self.tree),
            Some(self.code),
            Some(self.context_map),
            false,
        )
        .is_err()
        {
            return Err(StatusCode::GenericError);
        }
        Ok((image, multiplier))
    }
    /// DecodeAcMetadata up to the writes into the decoder's images: the
    /// group's decoded metadata image; see `commit_ac_metadata`.
    pub fn decode_ac_metadata_image(
        &self,
        group_id: usize,
        reader: &mut BitReader<'_>,
        memory_manager: MemoryManagerPtr,
        rect: Rect,
    ) -> StatusOr<AcMetadataImage> {
        let upper_bound = rect.xsize().wrapping_mul(rect.ysize());
        reader.refill();
        let count = reader.read_bits(ceil_log2_nonzero(upper_bound)) as usize + 1;
        let stream_id = ModularStreamId::ac_metadata(group_id).id(&self.frame_dim);
        let mut image =
            Image::create_in(memory_manager, rect.xsize(), rect.ysize(), self.bitdepth, 4)?;
        let color_rect = Rect::new(
            rect.x0() >> 3,
            rect.y0() >> 3,
            (rect.xsize() + 7) >> 3,
            (rect.ysize() + 7) >> 3,
        );
        image.channel[0] =
            Channel::create_in(memory_manager, color_rect.xsize(), color_rect.ysize(), 3, 3)?;
        image.channel[1] =
            Channel::create_in(memory_manager, color_rect.xsize(), color_rect.ysize(), 3, 3)?;
        image.channel[2] = Channel::create_in(memory_manager, count, 2, 0, 0)?;
        let mut options = ModularOptions::default();
        if modular_generic_decompress(
            reader,
            &mut image,
            None,
            stream_id,
            &mut options,
            true,
            Some(self.tree),
            Some(self.code),
            Some(self.context_map),
            false,
        )
        .is_err()
        {
            return Err(StatusCode::GenericError);
        }
        Ok(AcMetadataImage {
            image,
            count,
            color_rect,
        })
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep original group, shift, reader, state, and output checkpoint parameters."
    )]
    #[expect(
        clippy::collapsible_if,
        reason = "Mirror the source nested conditions."
    )]
    pub fn decode_group(
        &self,
        header: &FrameHeader<'_>,
        rect: Rect,
        reader: Option<&mut BitReader<'_>>,
        min_shift: i32,
        max_shift: i32,
        stream: &ModularStreamId,
        zerofill: bool,
        shared: Option<&DequantMatrices>,
        input: Option<&mut RenderPipelineInput<'_, '_>>,
        allow_truncated: bool,
        should_run_pipeline: Option<&mut bool>,
    ) -> StatusOr<PendingGroupWrite> {
        if stream.kind != ModularStreamKind::MODULAR_DC
            && stream.kind != ModularStreamKind::MODULAR_AC
        {
            return Err(StatusCode::GenericError);
        }
        let mut gi = Image::create_in(
            self.memory_manager,
            rect.xsize(),
            rect.ysize(),
            self.bitdepth,
            0,
        )?;
        let mut c = self.nb_meta_channels;
        while c < self.channels.len() {
            let fc = &self.channels[c];
            if fc.w > self.frame_dim.group_dim || fc.h > self.frame_dim.group_dim {
                break;
            }
            c += 1;
        }
        let beginc = c;
        for fc in self.channels.iter().skip(c) {
            let shift = fc.hshift.min(fc.vshift);
            if shift > max_shift {
                continue;
            }
            if shift < min_shift {
                continue;
            }
            let r = Rect::new_clamped(
                shift_right(rect.x0(), fc.hshift),
                shift_right(rect.y0(), fc.vshift),
                shift_right(rect.xsize(), fc.hshift),
                shift_right(rect.ysize(), fc.vshift),
                fc.w,
                fc.h,
            );
            if r.xsize() == 0 || r.ysize() == 0 {
                continue;
            }
            if zerofill && self.use_full_image {
                // PendingGroupWrite::ZeroFill clears this rect of the plane.
            } else {
                let mut gc = Channel::create_in(self.memory_manager, r.xsize(), r.ysize(), 0, 0)?;
                if zerofill {
                    zero_fill_image(&mut gc.plane);
                }
                gc.hshift = fc.hshift;
                gc.vshift = fc.vshift;
                gi.channel.push(gc);
            }
        }
        if zerofill && self.use_full_image {
            return Ok(PendingGroupWrite::ZeroFill {
                rect,
                min_shift,
                max_shift,
                beginc,
            });
        }
        if gi.channel.is_empty() {
            if let (Some(_), Some(should)) = (shared, should_run_pipeline) {
                if self.do_color
                    || header
                        .nonserialized_metadata
                        .expect("source requires metadata")
                        .m
                        .num_extra_channels
                        > 0
                {
                    *should = false;
                }
            }
            return Ok(PendingGroupWrite::None);
        }
        let mut options = ModularOptions::default();
        if !zerofill {
            let status = modular_generic_decompress(
                reader.expect("source requires a reader for nonempty encoded groups"),
                &mut gi,
                None,
                stream.id(&self.frame_dim),
                &mut options,
                true,
                Some(self.tree),
                Some(self.code),
                Some(self.context_map),
                allow_truncated,
            );
            if !allow_truncated {
                status?;
            }
            if let Err(e) = status
                && e.is_fatal_error()
            {
                return Err(e);
            }
        }
        if !self.use_full_image {
            let input = input.ok_or(StatusCode::GenericError)?;
            for t in self.global_transform {
                t.inverse(&mut gi, &self.global_header.wp_header, None)?;
            }
            let r = Rect::new(0, 0, gi.w, gi.h);
            self.modular_image_to_decoded_rect(header, &gi, shared, input, r)?;
            return Ok(PendingGroupWrite::None);
        }
        Ok(PendingGroupWrite::Copy {
            gi,
            rect,
            min_shift,
            max_shift,
            beginc,
            use_full_image: self.use_full_image,
        })
    }
}

/// The geometry of one full-image channel, read by group decoding while
/// other groups write the channel's plane.
#[derive(Clone, Copy)]
struct ChannelGeometry {
    w: usize,
    h: usize,
    hshift: i32,
    vshift: i32,
}

/// The rest of DecodeGroup that writes the full image: the zero fill of an
/// absent pass or the copy of the decoded group image (port ADR 0003,
/// "Concurrent decoder tasks"). Groups write disjoint rects, so the order of
/// the writes of different groups does not change the image.
pub enum PendingGroupWrite {
    None,
    ZeroFill {
        rect: Rect,
        min_shift: i32,
        max_shift: i32,
        beginc: usize,
    },
    Copy {
        gi: Image,
        rect: Rect,
        min_shift: i32,
        max_shift: i32,
        beginc: usize,
        use_full_image: bool,
    },
}
impl PendingGroupWrite {
    /// Completes DecodeGroup on `full_image`, the decoder's full image whose
    /// geometry the group was decoded with. The decoded group image is
    /// released afterwards, at DecodeGroup's end.
    pub fn write_to(self, full_image: &mut Image) -> Status {
        match self {
            Self::None => Ok(()),
            Self::ZeroFill {
                rect,
                min_shift,
                max_shift,
                beginc,
            } => {
                for fc in full_image.channel.iter_mut().skip(beginc) {
                    let shift = fc.hshift.min(fc.vshift);
                    if shift > max_shift {
                        continue;
                    }
                    if shift < min_shift {
                        continue;
                    }
                    let r = Rect::new_clamped(
                        shift_right(rect.x0(), fc.hshift),
                        shift_right(rect.y0(), fc.vshift),
                        shift_right(rect.xsize(), fc.hshift),
                        shift_right(rect.ysize(), fc.vshift),
                        fc.w,
                        fc.h,
                    );
                    if r.xsize() == 0 || r.ysize() == 0 {
                        continue;
                    }
                    for y in 0..r.ysize() {
                        fc.plane.row_mut(r.y0() + y)[r.x0()..r.x1()].fill(0);
                    }
                }
                Ok(())
            }
            Self::Copy {
                gi,
                rect,
                min_shift,
                max_shift,
                beginc,
                use_full_image,
            } => {
                let mut gic = 0usize;
                for fc in full_image.channel.iter_mut().skip(beginc) {
                    let shift = fc.hshift.min(fc.vshift);
                    if shift > max_shift {
                        continue;
                    }
                    if shift < min_shift {
                        continue;
                    }
                    let r = Rect::new_clamped(
                        shift_right(rect.x0(), fc.hshift),
                        shift_right(rect.y0(), fc.vshift),
                        shift_right(rect.xsize(), fc.hshift),
                        shift_right(rect.ysize(), fc.vshift),
                        fc.w,
                        fc.h,
                    );
                    if r.xsize() == 0 || r.ysize() == 0 {
                        continue;
                    }
                    if !use_full_image {
                        return Err(StatusCode::GenericError);
                    }
                    copy_rect_to(
                        Rect::new(0, 0, r.xsize(), r.ysize()),
                        &gi.channel[gic].plane,
                        r,
                        &mut fc.plane,
                    )?;
                    gic += 1;
                }
                Ok(())
            }
        }
    }
}

impl ModularGroupContext<'_> {
    /// Original ModularImageToDecodedRect with a null pool. Its only decoder
    /// state read is shared->matrices, borrowed as `shared`.
    /// Source input image rows are only read, so gi has an immutable borrow.
    #[allow(clippy::needless_range_loop, reason = "Keep the source index loops.")]
    pub fn modular_image_to_decoded_rect(
        &self,
        header: &FrameHeader<'_>,
        gi: &Image,
        shared: Option<&DequantMatrices>,
        input: &mut RenderPipelineInput<'_, '_>,
        modular_rect: Rect,
    ) -> Status {
        let metadata = header
            .nonserialized_metadata
            .expect("source requires metadata");
        if !gi.transform.is_empty() {
            return Err(StatusCode::GenericError);
        }
        let mut c = 0usize;
        if self.do_color {
            let rgb_from_gray = metadata.m.color_encoding.is_gray()
                && header.color_transform == ColorTransform::NONE;
            let fp = metadata.m.bit_depth.floating_point_sample
                && header.color_transform != ColorTransform::XYB;
            while c < 3 {
                let mut factor = if self.bitdepth < 32 {
                    assert!(self.bitdepth >= 0, "source shift precondition");
                    1.0 / f64::from((1u32 << self.bitdepth) - 1)
                } else {
                    0.0
                };
                let mut c_in = c;
                if header.color_transform == ColorTransform::XYB {
                    factor = f64::from(
                        shared
                            .expect("source XYB conversion requires decoder shared state")
                            .dc_quants()[c],
                    );
                    if c < 2 {
                        c_in = 1 - c;
                    }
                } else if rgb_from_gray {
                    c_in = 0;
                }
                if c_in >= gi.channel.len() {
                    return Err(StatusCode::GenericError);
                }
                let ch = &gi.channel[c_in];
                if ch.w == 0 || ch.h == 0 {
                    return Err(StatusCode::GenericError);
                }
                if ch.hshift > 3 || ch.vshift > 3 {
                    return Err(StatusCode::GenericError);
                }
                let r = input.get_buffer(c).1;
                let mr = Rect::new(
                    shift_right(modular_rect.x0(), ch.hshift),
                    shift_right(modular_rect.y0(), ch.vshift),
                    div_ceil_shift(modular_rect.xsize(), ch.hshift),
                    div_ceil_shift(modular_rect.ysize(), ch.vshift),
                )
                .crop(ch.plane.xsize(), ch.plane.ysize());
                let width = r.xsize();
                let height = r.ysize();
                if r.ysize() != mr.ysize() || r.xsize() != mr.xsize() {
                    return Err(StatusCode::GenericError);
                }
                if header.color_transform == ColorTransform::XYB && c == 2 {
                    if fp {
                        return Err(StatusCode::GenericError);
                    }
                    for task in 0..height as u32 {
                        let y = task as usize;
                        let row_in = &ch.row(mr.y0() + y)[mr.x0()..];
                        let row_y = &gi.channel[0].row(mr.y0() + y)[mr.x0()..];
                        let (out, rect) = input.get_buffer_mut(c);
                        let row_out = &mut out.row_mut(rect.y0() + y)[rect.x0()..];
                        // HWY_DYNAMIC_DISPATCH(MultiplySum) (port ADR 0004).
                        match decoder_target() {
                            Some(t) => {
                                multiply_sum_simd(t, width, row_in, row_y, factor as f32, row_out)
                            }
                            None => multiply_sum(width, row_in, row_y, factor as f32, row_out),
                        }
                    }
                } else if fp {
                    let bits = metadata.m.bit_depth.bits_per_sample as i32;
                    let exp = metadata.m.bit_depth.exponent_bits_per_sample as i32;
                    for task in 0..height as u32 {
                        let y = task as usize;
                        let row_in = &ch.row(mr.y0() + y)[mr.x0()..];
                        if rgb_from_gray {
                            for cc in 0..3 {
                                let (out, rect) = input.get_buffer_mut(cc);
                                int_to_float(
                                    row_in,
                                    &mut out.row_mut(rect.y0() + y)[rect.x0()..],
                                    width,
                                    bits,
                                    exp,
                                )
                                .map_err(|_| StatusCode::GenericError)?;
                            }
                        } else {
                            let (out, rect) = input.get_buffer_mut(c);
                            int_to_float(
                                row_in,
                                &mut out.row_mut(rect.y0() + y)[rect.x0()..],
                                width,
                                bits,
                                exp,
                            )
                            .map_err(|_| StatusCode::GenericError)?;
                        }
                    }
                } else {
                    for task in 0..height as u32 {
                        let y = task as usize;
                        let row_in = &ch.row(mr.y0() + y)[mr.x0()..];
                        if rgb_from_gray {
                            if self.bitdepth < 23 {
                                let mut buffers = input.get_buffers_mut();
                                let (r, rr) = buffers.next().expect("source RGB buffer");
                                let (g, gr) = buffers.next().expect("source RGB buffer");
                                let (b, br) = buffers.next().expect("source RGB buffer");
                                let out_r = &mut r.row_mut(rr.y0() + y)[rr.x0()..];
                                let out_g = &mut g.row_mut(gr.y0() + y)[gr.x0()..];
                                let out_b = &mut b.row_mut(br.y0() + y)[br.x0()..];
                                // HWY_DYNAMIC_DISPATCH(RgbFromSingle) (port ADR 0004).
                                match decoder_target() {
                                    Some(t) => rgb_from_single_simd(
                                        t,
                                        width,
                                        row_in,
                                        factor as f32,
                                        out_r,
                                        out_g,
                                        out_b,
                                    ),
                                    None => rgb_from_single(
                                        width,
                                        row_in,
                                        factor as f32,
                                        out_r,
                                        out_g,
                                        out_b,
                                    ),
                                }
                            } else {
                                for cc in 0..3 {
                                    let (out, rect) = input.get_buffer_mut(cc);
                                    single_from_single_accurate(
                                        width,
                                        row_in,
                                        factor,
                                        &mut out.row_mut(rect.y0() + y)[rect.x0()..],
                                    );
                                }
                            }
                        } else {
                            let (out, rect) = input.get_buffer_mut(c);
                            let row_out = &mut out.row_mut(rect.y0() + y)[rect.x0()..];
                            if self.bitdepth < 23 {
                                // HWY_DYNAMIC_DISPATCH(SingleFromSingle) (port ADR 0004).
                                match decoder_target() {
                                    Some(t) => single_from_single_simd(
                                        t,
                                        width,
                                        row_in,
                                        factor as f32,
                                        row_out,
                                    ),
                                    None => {
                                        single_from_single(width, row_in, factor as f32, row_out)
                                    }
                                }
                            } else {
                                single_from_single_accurate(width, row_in, factor, row_out);
                            }
                        }
                    }
                }
                if rgb_from_gray {
                    break;
                }
                c += 1;
            }
            if rgb_from_gray {
                c = 1;
            }
        }
        for ec in 0..metadata.m.num_extra_channels as usize {
            let eci = &metadata.m.extra_channel_info[ec];
            let bits = eci.bit_depth.bits_per_sample as i32;
            let exp = eci.bit_depth.exponent_bits_per_sample as i32;
            let fp = eci.bit_depth.floating_point_sample;
            if !fp && bits >= 32 {
                return Err(StatusCode::GenericError);
            }
            let factor = if fp {
                0.0
            } else {
                assert!((0..32).contains(&bits), "source shift precondition");
                1.0 / f64::from((1u32 << bits) - 1)
            };
            if c >= gi.channel.len() {
                return Err(StatusCode::GenericError);
            }
            let ch = &gi.channel[c];
            let r = input.get_buffer(3 + ec).1;
            let mr = Rect::new(
                shift_right(modular_rect.x0(), ch.hshift),
                shift_right(modular_rect.y0(), ch.vshift),
                div_ceil_shift(modular_rect.xsize(), ch.hshift),
                div_ceil_shift(modular_rect.ysize(), ch.vshift),
            )
            .crop(ch.plane.xsize(), ch.plane.ysize());
            if r.ysize() != mr.ysize() || r.xsize() != mr.xsize() {
                return Err(StatusCode::GenericError);
            }
            let (out, rect) = input.get_buffer_mut(3 + ec);
            for y in 0..r.ysize() {
                let row_in = &ch.row(mr.y0() + y)[mr.x0()..];
                let row_out = &mut out.row_mut(rect.y0() + y)[rect.x0()..];
                if fp {
                    int_to_float(row_in, row_out, r.xsize(), bits, exp)?;
                } else if self.bitdepth < 23 {
                    // HWY_DYNAMIC_DISPATCH(SingleFromSingle) (port ADR 0004).
                    match decoder_target() {
                        Some(t) => {
                            single_from_single_simd(t, r.xsize(), row_in, factor as f32, row_out)
                        }
                        None => single_from_single(r.xsize(), row_in, factor as f32, row_out),
                    }
                } else {
                    single_from_single_accurate(r.xsize(), row_in, factor, row_out);
                }
            }
            c += 1;
        }
        Ok(())
    }
}

impl ModularFrameDecoder {
    /// FinalizeDecoding's original full-image move/clone, transforms, and group
    /// rendering on the frame's pool, with either original pipeline
    /// implementation. The shared/pipeline field borrows replace the
    /// containing decoder pointer.
    pub fn finalize_decoding<'p>(
        &mut self,
        header: &FrameHeader<'_>,
        shared: &PassesSharedState<'_>,
        pipeline: &mut (dyn RenderPipeline<'p> + 'p),
        pool: Option<&ThreadPool>,
        inplace: bool,
    ) -> Status {
        if !self.use_full_image {
            return Ok(());
        }
        let mut gi = Image::empty_in(shared.memory_manager());
        if inplace {
            gi.move_assign(&mut self.full_image);
        } else {
            gi.move_assign(&mut Image::clone_image(&self.full_image)?);
        }
        let xsize = gi.w;
        let ysize = gi.h;
        // Don't use threads if total image size is smaller than a group
        let pool = if xsize.wrapping_mul(ysize)
            < self
                .frame_dim
                .group_dim
                .wrapping_mul(self.frame_dim.group_dim)
        {
            None
        } else {
            pool
        };
        // Undo the global transforms
        gi.undo_transforms(&self.global_header.wp_header, pool);
        if !self.global_transform.is_empty() {
            return Err(StatusCode::GenericError);
        }
        if gi.error {
            return Err(StatusCode::GenericError);
        }
        for i in 0..shared.frame_dim.num_groups {
            pipeline.clear_done(i);
        }
        let init = |pipeline: &mut (dyn RenderPipeline<'p> + 'p), num_threads: usize| -> Status {
            let use_group_ids =
                header.encoding == FrameEncoding::VAR_DCT || (header.flags & FLAG_NOISE) != 0;
            pipeline.prepare_for_threads(num_threads, use_group_ids)?;
            Ok(())
        };
        // The tasks read the image, this decoder's group context, the
        // matrices and the frame dimensions concurrently and fill lent
        // pipeline input; the pipeline is entered in exclusive sections (ADR
        // 0003, "Concurrent decoder tasks").
        let context = self.group_context();
        let gi = &gi;
        let frame_dim = &shared.frame_dim;
        let matrices = &shared.matrices;
        if pipeline.renders_concurrently() {
            let use_group_ids =
                header.encoding == FrameEncoding::VAR_DCT || (header.flags & FLAG_NOISE) != 0;
            let split = pipeline
                .split_concurrent()
                .expect("a pipeline that renders concurrently splits");
            return render_groups_concurrent(
                header,
                gi,
                &context,
                frame_dim,
                matrices,
                split,
                use_group_ids,
                pool,
            );
        }
        let read = (header, gi, &context, frame_dim, matrices);
        let init = |_: &_,
                    pipeline: &mut &mut (dyn RenderPipeline<'p> + 'p),
                    num_threads: usize| { init(&mut **pipeline, num_threads) };
        let process_group =
            |&(header, gi, context, frame_dim, matrices): &(
                &FrameHeader<'_>,
                &Image,
                &ModularGroupContext<'_>,
                &FrameDimensions,
                &DequantMatrices,
            ),
             pipeline: &ExclusiveSection<'_, &mut (dyn RenderPipeline<'p> + 'p)>,
             group: u32,
             thread_id: usize|
             -> Status {
                let group = group as usize;
                let lent = pipeline.with(|p| p.lend_input_buffers(group, thread_id));
                let Some(mut input) = lent else {
                    // The simple pipeline's input is the whole frame: fill it in
                    // the exclusive section.
                    return pipeline.with(|p| {
                        let mut input = p.get_input_buffers(group, thread_id);
                        context.modular_image_to_decoded_rect(
                            header,
                            gi,
                            Some(matrices),
                            &mut input,
                            frame_dim.group_rect(group),
                        )?;
                        input.done()
                    });
                };
                let status = context.modular_image_to_decoded_rect(
                    header,
                    gi,
                    Some(matrices),
                    &mut input,
                    frame_dim.group_rect(group),
                );
                pipeline.with(|p| p.return_input_buffers(input, status.is_ok()))?;
                status
            };
        let mut pipeline = pipeline;
        // SAFETY: The exclusive part is the pipeline, whose stages share
        // decoder owners through Rc/RefCell handles (ADR 0003); the tasks move
        // only lent input planes out of it. None holds a thread-affine value,
        // and the frame decoder does not use those owners until this call
        // returns. The shared part is plain data, checked Sync.
        unsafe {
            run_on_pool_shared(
                pool,
                0,
                shared.frame_dim.num_groups as u32,
                &read,
                &mut pipeline,
                init,
                process_group,
            )
        }
    }
    pub fn have_dc(&self) -> bool {
        self.have_something
    }
    pub fn uses_full_image(&self) -> bool {
        self.use_full_image
    }
    pub fn have_memory_manager(&self) -> bool {
        self.memory_manager.is_some()
    }
    pub fn memory_manager(&self) -> MemoryManagerPtr {
        self.memory_manager
    }
    pub fn full_image(&self) -> &Image {
        &self.full_image
    }
    pub fn global_transforms(&self) -> &[Transform] {
        &self.global_transform
    }
    pub fn frame_dimensions(&self) -> &FrameDimensions {
        &self.frame_dim
    }
    pub fn do_color(&self) -> bool {
        self.do_color
    }
    pub fn all_same_shift(&self) -> bool {
        self.all_same_shift
    }
    pub fn tree(&self) -> &Tree {
        &self.tree
    }
    pub fn code(&self) -> &ANSCode {
        &self.code
    }
    pub fn context_map(&self) -> &[u8] {
        &self.context_map
    }
    pub fn global_header(&self) -> &GroupHeader {
        &self.global_header
    }
}

/// FinalizeDecoding's ModularToRect tasks with concurrent rendering (port
/// ADR 0003, "Concurrent decoder tasks"): each task borrows its group's
/// input planes from the split pipeline's storage, fills them from the
/// shared image outside every section, counts the pass, renders through the
/// shared render view and returns the planes.
#[expect(
    clippy::too_many_arguments,
    reason = "The FinalizeDecoding locals the group tasks read."
)]
fn render_groups_concurrent(
    header: &FrameHeader<'_>,
    gi: &Image,
    context: &ModularGroupContext<'_>,
    frame_dim: &FrameDimensions,
    matrices: &DequantMatrices,
    split: crate::jxl::render_pipeline::low_memory_render_pipeline::ConcurrentRender<'_>,
    use_group_ids: bool,
    pool: Option<&ThreadPool>,
) -> Status {
    use crate::jxl::render_pipeline::low_memory_render_pipeline::ConcurrentStorage;
    let crate::jxl::render_pipeline::low_memory_render_pipeline::ConcurrentRender {
        cx,
        mut storage,
    } = split;
    let read = (header, gi, context, frame_dim, matrices, cx);
    let init = |read: &(
        &FrameHeader<'_>,
        &Image,
        &ModularGroupContext<'_>,
        &FrameDimensions,
        &DequantMatrices,
        crate::jxl::render_pipeline::low_memory_render_pipeline::RenderCx<
            '_,
            dyn crate::jxl::render_pipeline::render_pipeline_stage::RenderPipelineStage + Sync + '_,
        >,
    ),
                storage: &mut ConcurrentStorage<'_>,
                num_threads: usize|
     -> Status {
        read.5
            .prepare_for_threads(num_threads, use_group_ids, storage.s)
    };
    let process_group = |read: &(
        &FrameHeader<'_>,
        &Image,
        &ModularGroupContext<'_>,
        &FrameDimensions,
        &DequantMatrices,
        crate::jxl::render_pipeline::low_memory_render_pipeline::RenderCx<
            '_,
            dyn crate::jxl::render_pipeline::render_pipeline_stage::RenderPipelineStage + Sync + '_,
        >,
    ),
                         storage: &ExclusiveSection<'_, ConcurrentStorage<'_>>,
                         group: u32,
                         thread_id: usize|
     -> Status {
        let (header, gi, context, frame_dim, matrices, cx) = read;
        let group = group as usize;
        let (buffers, set, planes) = storage.with(|s| {
            s.check_group(group);
            let buffers = cx.prepare_buffers_impl(group, thread_id, s.s.use_group_ids());
            let set = buffers.first().map_or(0, |b| b.0);
            let planes = s.s.take_input_planes(set);
            (buffers, set, planes)
        });
        let mut input = RenderPipelineInput::lent(group, thread_id, buffers, set, planes);
        let filled = context.modular_image_to_decoded_rect(
            header,
            gi,
            Some(*matrices),
            &mut input,
            frame_dim.group_rect(group),
        );
        let (_, _, set, mut planes) = input.into_lent();
        let status = filled
            .and_then(|()| storage.with(|s| s.input_ready(group)))
            .and_then(|()| {
                cx.process_buffers_with(group, thread_id, &mut planes, &mut |f| {
                    storage.with(|s| f(s.s))
                })
            });
        storage.with(|s| s.s.restore_input_planes(set, planes));
        status
    };
    // SAFETY: The exclusive part is the split pipeline's storage (planes,
    // per-thread buffers, borders, pass counts), plain owners without thread
    // affinity that nothing else uses until this call returns; the shared
    // part, the render view included, is checked Sync.
    unsafe {
        run_on_pool_shared(
            pool,
            0,
            frame_dim.num_groups as u32,
            &read,
            &mut storage,
            init,
            process_group,
        )
    }
}

/// DecodeVarDCTDC's DequantDC of a decoded group image into the decoder's DC
/// storage, at the group's rect.
pub fn commit_var_dct_dc(
    header: &FrameHeader<'_>,
    rect: Rect,
    image: &Image,
    multiplier: f32,
    state: &mut PassesDecoderState<'_, '_>,
) {
    let factors = *state.shared().quantizer.mul_dc();
    let cfl_factors = *state.shared().cmap.base().dc_factors();
    let storage = &mut state.shared_storage;
    let block_context = match &state.shared {
        DecoderShared::Own => &storage.block_ctx_map,
        DecoderShared::External(shared) => &shared.block_ctx_map,
    };
    // vardct kernels: HWY_DYNAMIC_DISPATCH(DequantDC).
    match super::hwy::decoder_target() {
        Some(t) => super::compressed_dc_simd::dequant_dc_simd(
            t,
            rect,
            &mut storage.dc_storage,
            &mut storage.quant_dc,
            image,
            &factors,
            multiplier,
            &cfl_factors,
            &header.chroma_subsampling,
            block_context,
        ),
        None => dequant_dc(
            rect,
            &mut storage.dc_storage,
            &mut storage.quant_dc,
            image,
            &factors,
            multiplier,
            &cfl_factors,
            &header.chroma_subsampling,
            block_context,
        ),
    }
}

/// A DC group's decoded AC metadata image (DecodeAcMetadata's `image`), its
/// strategy count and its color-correlation rect.
pub struct AcMetadataImage {
    image: Image,
    count: usize,
    color_rect: Rect,
}

/// DecodeAcMetadata's writes of a decoded metadata image into the decoder's
/// color-correlation maps, strategy, quant field, sharpness, used strategies
/// and sigma, at the group's rect.
pub fn commit_ac_metadata(
    header: &FrameHeader<'_>,
    rect: Rect,
    metadata: &AcMetadataImage,
    state: &mut PassesDecoderState<'_, '_>,
) -> Status {
    convert_plane_and_clamp_i32_to_i8(
        Rect::new(
            0,
            0,
            metadata.image.channel[0].plane.xsize(),
            metadata.image.channel[0].plane.ysize(),
        ),
        &metadata.image.channel[0].plane,
        metadata.color_rect,
        &mut state.shared_storage.cmap.ytox_map,
    )?;
    convert_plane_and_clamp_i32_to_i8(
        Rect::new(
            0,
            0,
            metadata.image.channel[1].plane.xsize(),
            metadata.image.channel[1].plane.ysize(),
        ),
        &metadata.image.channel[1].plane,
        metadata.color_rect,
        &mut state.shared_storage.cmap.ytob_map,
    )?;
    let mut num = 0;
    let is444 = header.chroma_subsampling.is_444();
    let strategy = &mut state.shared_storage.ac_strategy;
    let xlim = strategy.xsize().min(rect.x0() + rect.xsize());
    let ylim = strategy.ysize().min(rect.y0() + rect.ysize());
    let mut local_used = 0;
    for iy in 0..rect.ysize() {
        let y = rect.y0() + iy;
        let quant_row = &mut state.shared_storage.raw_quant_field.row_mut(y)[rect.x0()..];
        let sharp_row = &mut state.shared_storage.epf_sharpness.row_mut(y)[rect.x0()..];
        let strategies = metadata.image.channel[2].plane.row(0);
        let quants = metadata.image.channel[2].plane.row(1);
        let sharpness = metadata.image.channel[3].plane.row(iy);
        for ix in 0..rect.xsize() {
            let x = rect.x0() + ix;
            let sharp = sharpness[ix];
            if sharp < 0 || sharp >= EPF_SHARP_ENTRIES as i32 {
                return Err(StatusCode::GenericError);
            }
            sharp_row[ix] = sharp as u8;
            if strategy.is_valid(x, y) {
                continue;
            }
            if num >= metadata.count {
                return Err(StatusCode::GenericError);
            }
            if !AcStrategy::is_raw_strategy_valid(strategies[num]) {
                return Err(StatusCode::GenericError);
            }
            local_used |= 1u32 << strategies[num];
            let acs = AcStrategy::from_raw_strategy(AcStrategyType(strategies[num] as u32));
            if (acs.covered_blocks_x() > 1 || acs.covered_blocks_y() > 1) && !is444 {
                return Err(StatusCode::GenericError);
            }
            let next_x_group = (x / super::frame_dimensions::GROUP_DIM_IN_BLOCKS + 1)
                * super::frame_dimensions::GROUP_DIM_IN_BLOCKS;
            let next_y_group = (y / super::frame_dimensions::GROUP_DIM_IN_BLOCKS + 1)
                * super::frame_dimensions::GROUP_DIM_IN_BLOCKS;
            let next_x = x + acs.covered_blocks_x();
            let next_y = y + acs.covered_blocks_y();
            if next_x > next_x_group || next_x > xlim {
                return Err(StatusCode::GenericError);
            }
            if next_y > next_y_group || next_y > ylim {
                return Err(StatusCode::GenericError);
            }
            strategy.set_no_bounds_check(x, y, AcStrategyType(strategies[num] as u32), true)?;
            quant_row[ix] = 1 + quants[num].clamp(0, Quantizer::QUANT_MAX - 1);
            num += 1;
        }
    }
    state.used_acs.fetch_or(local_used, Ordering::SeqCst);
    if header.loop_filter.epf_iters > 0 {
        compute_sigma(&header.loop_filter, rect, state)?;
    }
    Ok(())
}
