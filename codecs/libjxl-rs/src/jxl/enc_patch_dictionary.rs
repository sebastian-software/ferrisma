// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Patch dictionary encoder from lib/jxl/enc_patch_dictionary.{h,cc}:
//! PatchDictionaryEncoder (Encode, SetPositions, SubtractFrom),
//! FindTextLikePatches (row schedule through RunOnPool, serialized under a
//! runner, without WantDebugOutput dumps), FindBestPatchDictionary (including
//! `FindDotDictionary`, area sort with the reference libc++ specialization,
//! bin packing, and RoundtripPatchFrame).
//!
//! Contraction map: `is_similar_v`'s `distance += std::abs(v1[c] - v2[c]) *
//! kChannelWeights[c]` and `FindBestPatchDictionary`'s
//! `ref_xsize * kBinPackingSlackness + 1` / `ref_ysize * kBinPackingSlackness + 1`
//! are front-end fmuladd sites, fused on AArch64 and separate on x86-64.

use super::base::data_parallel::{ThreadPool, run_on_pool_exclusive_no_init};
use super::base::float::mul_add_f32;
use super::base::libcpp_sort;
use super::base::override_option::{Override, apply_override};
use super::base::random::Rng;
use super::base::status::{Status, StatusCode, StatusOr};
use super::cms_interface::JxlCmsInterface;
use super::common::SpeedTier;
use super::dec_frame::SequenceDecoder;
use super::dec_patch_dictionary::{
    PatchBlendMode, PatchBlending, PatchDictionary, PatchPosition, PatchReferencePosition,
    ReferenceFrame, uses_alpha, uses_clamp,
};
use super::enc_ans::{
    EntropyEncodingData, Token, build_and_encode_histograms, write_tokens_with_allotment,
};
use super::enc_ans_params::HistogramParams;
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_cache::PassesEncoderState;
use super::enc_debug_image::{
    dump_image_f32, dump_plane_normalized_f32, dump_plane_normalized_u8, dump_xyb_image,
    want_debug_output,
};
use super::enc_frame::FrameInfo;
use super::enc_frame_vardct::{FrameResult, encode_frame_image_bundle};
use super::enc_params::{CompressParams, MIN_BUTTERAUGLI_FOR_DOTS};
use super::frame_dimensions::FrameDimensions;
use super::frame_header::FrameType;
use super::image::{Image3, Image3F, Plane};
use super::image_bundle::ImageBundle;
use super::image_ops::{zero_fill_image, zero_fill_image3};
use super::modular::options::Predictor;
use super::pack_signed::pack_signed;
use super::patch_dictionary_internal::{
    NUM_PATCH_DICTIONARY_CONTEXTS, NUM_REF_PATCH_CONTEXT, PATCH_ALPHA_CHANNEL_CONTEXT,
    PATCH_BLEND_MODE_CONTEXT, PATCH_CLAMP_CONTEXT, PATCH_COUNT_CONTEXT, PATCH_OFFSET_CONTEXT,
    PATCH_POSITION_CONTEXT, PATCH_REFERENCE_POSITION_CONTEXT, PATCH_SIZE_CONTEXT,
    REFERENCE_FRAME_CONTEXT,
};
use std::cmp::Ordering;
use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};

/// kMaxPatchSize from enc_patch_dictionary.h.
pub const MAX_PATCH_SIZE: usize = 32;
const PATCH_SIDE: usize = 4;
const PATCH_FRAME_REFERENCE_ID: usize = 3;

/// PatchDictionaryEncoder from lib/jxl/enc_patch_dictionary.{h,cc}.
pub struct PatchDictionaryEncoder;

impl PatchDictionaryEncoder {
    /// PatchDictionaryEncoder::SetPositions.
    pub fn set_positions(
        pdic: &mut PatchDictionary,
        positions: Vec<PatchPosition>,
        ref_positions: Vec<PatchReferencePosition>,
        blendings: Vec<PatchBlending>,
        blendings_stride: usize,
    ) {
        pdic.set_positions(positions, ref_positions, blendings, blendings_stride);
    }

    /// PatchDictionaryEncoder::Encode. Only call if `pdic.has_any()`.
    pub fn encode(
        pdic: &PatchDictionary,
        writer: &mut BitWriter,
        layer: LayerType,
        mut aux_out: Option<&mut AuxOut>,
    ) -> Status {
        if !pdic.has_any() {
            return Err(StatusCode::GenericError);
        }
        let mut tokens: Vec<Vec<Token>> = vec![Vec::new()];
        let add_num = |tokens: &mut Vec<Token>, context: usize, num: usize| {
            tokens.push(Token::new(context as u32, num as u32));
        };
        let positions = pdic.positions();
        let ref_positions = pdic.ref_positions();
        let blendings = pdic.blendings();
        let mut num_ref_patch = 0usize;
        let mut i = 0usize;
        while i < positions.len() {
            let ref_pos_idx = positions[i].ref_pos_idx;
            while i < positions.len() && positions[i].ref_pos_idx == ref_pos_idx {
                i += 1;
            }
            num_ref_patch += 1;
        }
        add_num(&mut tokens[0], NUM_REF_PATCH_CONTEXT, num_ref_patch);
        let mut blend_pos = 0usize;
        let blending_stride = pdic.blendings_stride().unwrap_or(0);
        // blending_stride == num_ec + 1; num_ec > 1 =>
        let choose_alpha = blending_stride > 1 + 1;
        let mut i = 0usize;
        while i < positions.len() {
            let i_start = i;
            let ref_pos_idx = positions[i].ref_pos_idx;
            let ref_pos = ref_positions[ref_pos_idx];
            while i < positions.len() && positions[i].ref_pos_idx == ref_pos_idx {
                i += 1;
            }
            let num = i - i_start;
            if num == 0 {
                return Err(StatusCode::GenericError);
            }
            add_num(&mut tokens[0], REFERENCE_FRAME_CONTEXT, ref_pos.reference);
            add_num(&mut tokens[0], PATCH_REFERENCE_POSITION_CONTEXT, ref_pos.x0);
            add_num(&mut tokens[0], PATCH_REFERENCE_POSITION_CONTEXT, ref_pos.y0);
            add_num(&mut tokens[0], PATCH_SIZE_CONTEXT, ref_pos.xsize - 1);
            add_num(&mut tokens[0], PATCH_SIZE_CONTEXT, ref_pos.ysize - 1);
            add_num(&mut tokens[0], PATCH_COUNT_CONTEXT, num - 1);
            for j in i_start..i {
                let pos = positions[j];
                if j == i_start {
                    add_num(&mut tokens[0], PATCH_POSITION_CONTEXT, pos.x);
                    add_num(&mut tokens[0], PATCH_POSITION_CONTEXT, pos.y);
                } else {
                    add_num(
                        &mut tokens[0],
                        PATCH_OFFSET_CONTEXT,
                        pack_signed(pos.x.wrapping_sub(positions[j - 1].x) as i32) as usize,
                    );
                    add_num(
                        &mut tokens[0],
                        PATCH_OFFSET_CONTEXT,
                        pack_signed(pos.y.wrapping_sub(positions[j - 1].y) as i32) as usize,
                    );
                }
                for _k in 0..blending_stride {
                    let info = blendings[blend_pos];
                    blend_pos += 1;
                    add_num(
                        &mut tokens[0],
                        PATCH_BLEND_MODE_CONTEXT,
                        usize::from(info.mode.0),
                    );
                    if uses_alpha(info.mode) && choose_alpha {
                        add_num(
                            &mut tokens[0],
                            PATCH_ALPHA_CHANNEL_CONTEXT,
                            info.alpha_channel as usize,
                        );
                    }
                    if uses_clamp(info.mode) {
                        add_num(&mut tokens[0], PATCH_CLAMP_CONTEXT, usize::from(info.clamp));
                    }
                }
            }
        }
        let mut codes = EntropyEncodingData::default();
        let _cost = build_and_encode_histograms(
            &HistogramParams::default(),
            NUM_PATCH_DICTIONARY_CONTEXTS,
            &mut tokens,
            &mut codes,
            Some(writer),
            layer,
            aux_out.as_deref_mut(),
        )?;
        write_tokens_with_allotment(&tokens[0], &codes, 0, writer, layer, aux_out)
    }

    /// PatchDictionaryEncoder::SubtractFrom.
    pub fn subtract_from(
        pdic: &PatchDictionary,
        references: &[ReferenceFrame<'_>; 4],
        opsin: &mut Image3F,
    ) -> Status {
        let blending_stride = pdic.blendings_stride().unwrap_or(0);
        for y in 0..opsin.ysize() {
            for pos_idx in pdic.get_patches_for_row(y) {
                let blending_idx = pos_idx * blending_stride;
                let pos = pdic.positions()[pos_idx];
                let ref_pos = pdic.ref_positions()[pos.ref_pos_idx];
                let mode = pdic.blendings()[blending_idx].mode;
                let by = pos.y;
                let bx = pos.x;
                let xsize = ref_pos.xsize;
                if y < by || y >= by + ref_pos.ysize {
                    return Err(StatusCode::GenericError);
                }
                let iy = y - by;
                let ref_ib = references[ref_pos.reference]
                    .frame
                    .as_ref()
                    .ok_or(StatusCode::GenericError)?;
                let ref_color = ref_ib.color();
                for ix in 0..xsize {
                    for c in 0..3 {
                        let ref_val = ref_color.plane_row(c, ref_pos.y0 + iy)[ref_pos.x0 + ix];
                        if mode == PatchBlendMode::ADD {
                            opsin.plane_row_mut(c, y)[bx + ix] -= ref_val;
                        } else if mode == PatchBlendMode::REPLACE {
                            opsin.plane_row_mut(c, y)[bx + ix] = 0.0;
                        } else if mode == PatchBlendMode::NONE {
                            // Nothing to do.
                        } else {
                            return Err(StatusCode::GenericError);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

struct PatchColorspaceInfo {
    channel_dequant: [f32; 3],
    channel_weights: [f32; 3],
}
impl PatchColorspaceInfo {
    fn new(is_xyb: bool) -> Self {
        if is_xyb {
            Self {
                channel_dequant: [0.01615, 0.08875, 0.1922],
                channel_weights: [30.0, 3.0, 1.0],
            }
        } else {
            Self {
                channel_dequant: [20.0f32 / 255.0, 22.0f32 / 255.0, 20.0f32 / 255.0],
                channel_weights: [
                    (0.017f64 * 255.0) as f32,
                    (0.02f64 * 255.0) as f32,
                    (0.017f64 * 255.0) as f32,
                ],
            }
        }
    }
    fn quantize(&self, val: f32, c: usize) -> i32 {
        let mut scaled = val / self.channel_dequant[c];
        // Clamping allows values outside of target range (int8_t); caller should
        // deal with out-of-range values.
        // Clamp1 keeps NaN and orders its comparisons as f32::clamp does.
        scaled = scaled.clamp(-32768.0, 32767.0);
        scaled.trunc() as i32
    }
    fn is_similar_v(&self, v1: [f32; 3], v2: [f32; 3], threshold: f32) -> bool {
        let mut distance = 0.0f32;
        for c in 0..3 {
            distance = mul_add_f32((v1[c] - v2[c]).abs(), self.channel_weights[c], distance);
        }
        distance <= threshold
    }
}

/// A quantized patch, compared by shape and pixels as QuantizedPatch is.
#[derive(Clone, Default)]
pub struct QuantizedPatch {
    pub xsize: usize,
    pub ysize: usize,
    pub pixels: [Vec<i8>; 3],
    pub fpixels: [Vec<f32>; 3],
}
impl QuantizedPatch {
    fn same(&self, other: &Self) -> bool {
        self.cmp_key(other) == Ordering::Equal
    }
    fn cmp_key(&self, other: &Self) -> Ordering {
        if self.xsize != other.xsize {
            return self.xsize.cmp(&other.xsize);
        }
        if self.ysize != other.ysize {
            return self.ysize.cmp(&other.ysize);
        }
        let n = self.xsize * self.ysize;
        for c in 0..3 {
            // memcmp compares unsigned bytes.
            let a = self.pixels[c][..n].iter().map(|&v| v as u8);
            let b = other.pixels[c][..n].iter().map(|&v| v as u8);
            match a.cmp(b) {
                Ordering::Equal => {}
                ord => return ord,
            }
        }
        Ordering::Equal
    }
}

/// Patches with their occurrences, after the source's duplicate removal and
/// minimum-size check.
#[derive(Default)]
pub struct PatchInfo {
    pub patch: QuantizedPatch,
    pub positions: Vec<(u32, u32)>,
}

/// FindTextLikePatches.
pub fn find_text_like_patches(
    cparams: &CompressParams<'_>,
    opsin: &Image3<f32>,
    frame_dim: &FrameDimensions,
    pool: Option<&ThreadPool>,
    is_xyb: bool,
) -> StatusOr<Vec<PatchInfo>> {
    let mut info: Vec<PatchInfo> = Vec::new();
    if cparams.patches == Override::OFF {
        return Ok(info);
    }
    let pci = PatchColorspaceInfo::new(is_xyb);
    const SIMILAR_THRESHOLD: f32 = 0.8;

    let opsin_stride = opsin.pixels_per_row() as usize;
    let opsin_rows: [&[f32]; 3] =
        std::array::from_fn(|c| opsin.plane(c).pixels().expect("allocated opsin plane"));
    let pick = |x: usize, y: usize| -> [f32; 3] {
        let offset = y * opsin_stride + x;
        [
            opsin_rows[0][offset],
            opsin_rows[1][offset],
            opsin_rows[2][offset],
        ]
    };
    let is_same_color = |x: usize, y: usize, c: [f32; 3]| -> usize {
        let offset = y * opsin_stride + x;
        for i in 0..3 {
            if f64::from((c[i] - opsin_rows[i][offset]).abs()) > 1e-4 {
                return 0;
            }
        }
        1
    };

    // Look for kPatchSide size squares, naturally aligned, that all have the same
    // pixel values.
    let memory_manager = opsin.memory_manager();
    let mut is_screenshot_like = Plane::<u8>::create_in(
        frame_dim.xsize.div_ceil(PATCH_SIDE),
        frame_dim.ysize.div_ceil(PATCH_SIDE),
        0,
        memory_manager,
    )?;
    zero_fill_image(&mut is_screenshot_like);
    let pw = frame_dim.xsize / PATCH_SIDE;
    let ph = frame_dim.ysize / PATCH_SIDE;

    let flat_patch = |ox: usize, oy: usize, base: [f32; 3]| -> bool {
        for iy in 0..PATCH_SIDE {
            for ix in 0..PATCH_SIDE {
                if is_same_color(ox + ix, oy + iy, base) == 0 {
                    return false;
                }
            }
        }
        true
    };

    // std::atomic<uint32_t> screenshot_area_seeds: each row task adds its
    // count once.
    let screenshot_area_seeds = AtomicU32::new(0);
    let process_row = |is_screenshot_like: &mut Plane<u8>, py: u32, _thread: usize| -> Status {
        {
            let py = py as usize;
            let mut found = 0u32;
            for px in 1..=pw - 2 {
                let (ox, oy) = (px * PATCH_SIDE, py * PATCH_SIDE);
                let base = pick(ox, oy);
                if !flat_patch(ox, oy, base) {
                    continue;
                }
                let mut num_same = 0;
                let mut y = (py - 1) * PATCH_SIDE;
                while y <= (py + 1) * PATCH_SIDE {
                    let mut x = (px - 1) * PATCH_SIDE;
                    while x <= (px + 1) * PATCH_SIDE {
                        num_same += is_same_color(x, y, base);
                        x += PATCH_SIDE;
                    }
                    y += PATCH_SIDE;
                }
                // Too few equal pixels nearby.
                if num_same < 8 {
                    continue;
                }
                is_screenshot_like.row_mut(py)[px] = 1;
                found += 1;
            }
            screenshot_area_seeds.fetch_add(found, AtomicOrdering::SeqCst);
        }
        Ok(())
    };
    let can_have_seeds = pw >= 3 && ph >= 3;
    if can_have_seeds {
        // RunOnPool(pool, 1, ph - 2): rows 1 .. ph - 3.
        // SAFETY: The rows write only the exclusively borrowed plane and read
        // the opsin image through shared borrows; neither holds a
        // thread-affine value, and nothing else uses the plane until the
        // call returns.
        unsafe {
            run_on_pool_exclusive_no_init(
                pool,
                1,
                (ph - 2) as u32,
                &mut is_screenshot_like,
                process_row,
            )
        }?;
    }

    if want_debug_output(cparams) {
        // SAFETY: Caller upholds the `JxlDebugImageCallback` contract on `cparams`.
        unsafe { dump_plane_normalized_u8(cparams, "screenshot_like", &is_screenshot_like) }?;
    }

    const SEARCH_RADIUS: i32 = 1;

    let num_seeds = screenshot_area_seeds.load(AtomicOrdering::SeqCst) as usize;
    if !apply_override(cparams.patches, num_seeds > 0) {
        return Ok(info);
    }

    // Search for "similar enough" pixels near the screenshot-like areas.
    let mut is_background =
        Plane::<u8>::create_in(frame_dim.xsize, frame_dim.ysize, 0, memory_manager)?;
    zero_fill_image(&mut is_background);
    let mut background =
        Image3::<f32>::create_in(frame_dim.xsize, frame_dim.ysize, memory_manager)?;
    zero_fill_image3(&mut background);
    const DISTANCE_LIMIT: u32 = 50;
    let background_stride = background.pixels_per_row() as usize;
    let is_background_stride = is_background.pixels_per_row() as usize;
    let mut queue: Vec<((i32, i32), (i32, i32))> =
        Vec::with_capacity(2 * num_seeds * PATCH_SIDE * PATCH_SIDE);
    let mut queue_front = 0usize;
    {
        let is_bg = is_background.pixels_mut().expect("allocated plane");
        if can_have_seeds {
            for py in 1..ph - 1 {
                for px in 1..pw - 1 {
                    if is_screenshot_like.row(py)[px] == 0 {
                        continue;
                    }
                    for y in py * PATCH_SIDE..(py + 1) * PATCH_SIDE {
                        for x in px * PATCH_SIDE..(px + 1) * PATCH_SIDE {
                            let p = (x as i32, y as i32);
                            queue.push((p, p));
                            is_bg[y * is_background_stride + x] = 1;
                        }
                    }
                }
            }
        }
        let mut background_rows: Vec<&mut [f32]> = Vec::with_capacity(3);
        {
            let [p0, p1, p2] = background.planes_mut();
            background_rows.push(p0.pixels_mut().expect("allocated plane"));
            background_rows.push(p1.pixels_mut().expect("allocated plane"));
            background_rows.push(p2.pixels_mut().expect("allocated plane"));
        }
        while queue_front < queue.len() {
            let (cur, src) = queue[queue_front];
            queue_front += 1;
            for c in 0..3 {
                let clr = opsin_rows[c][src.1 as usize * opsin_stride + src.0 as usize];
                background_rows[c][cur.1 as usize * background_stride + cur.0 as usize] = clr;
            }
            for dx in -SEARCH_RADIUS..=SEARCH_RADIUS {
                for dy in -SEARCH_RADIUS..=SEARCH_RADIUS {
                    let next = (cur.0 + dx, cur.1 + dy);
                    if next.0 < 0
                        || next.1 < 0
                        || next.0 as u32 >= frame_dim.xsize as u32
                        || next.1 as u32 >= frame_dim.ysize as u32
                    {
                        continue;
                    }
                    let bg = &mut is_bg[next.1 as usize * is_background_stride + next.0 as usize];
                    if *bg != 0 {
                        continue;
                    }
                    if ((next.0 - src.0).abs() + (next.1 - src.1).abs()) as u32 > DISTANCE_LIMIT {
                        continue;
                    }
                    let v1 = pick(src.0 as usize, src.1 as usize);
                    let v2 = pick(next.0 as usize, next.1 as usize);
                    if pci.is_similar_v(v1, v2, SIMILAR_THRESHOLD) {
                        queue.push((next, src));
                        *bg = 1;
                    }
                }
            }
        }
    }
    queue.clear();

    let mut ccs = Plane::<f32>::default();
    let mut rng = Rng::new(0);
    let mut paint_ccs = false;
    if want_debug_output(cparams) {
        // SAFETY: Caller upholds the `JxlDebugImageCallback` contract on `cparams`.
        unsafe {
            dump_plane_normalized_u8(cparams, "is_background", &is_background)?;
            if is_xyb {
                dump_xyb_image(cparams, "background", &background)?;
            } else {
                dump_image_f32(cparams, "background", &background)?;
            }
        }
        ccs = Plane::<f32>::create_in(frame_dim.xsize, frame_dim.ysize, 0, memory_manager)?;
        zero_fill_image(&mut ccs);
        paint_ccs = true;
    }

    const VERY_SIMILAR_THRESHOLD: f32 = 0.03;
    const HAS_SIMILAR_THRESHOLD: f32 = 0.03;
    let bg_rows: [&[f32]; 3] =
        std::array::from_fn(|c| background.plane(c).pixels().expect("allocated plane"));
    let bg_pick = |x: u32, y: u32| -> [f32; 3] {
        let offset = y as usize * background_stride + x as usize;
        [bg_rows[0][offset], bg_rows[1][offset], bg_rows[2][offset]]
    };
    let is_background_row = is_background.pixels().expect("allocated plane");

    const MIN_PEAK: i32 = 2;
    const HAS_SIMILAR_RADIUS: i32 = 2;

    // Find small CC outside the "similar enough" areas, compute bounding boxes,
    // and run heuristics to exclude some patches.
    let mut visited = Plane::<u8>::create_in(frame_dim.xsize, frame_dim.ysize, 0, memory_manager)?;
    zero_fill_image(&mut visited);
    let visited_stride = visited.pixels_per_row() as usize;
    let visited_row = visited.pixels_mut().expect("allocated plane");
    let mut stack: Vec<(u32, u32)> = Vec::new();
    let mut cc: Vec<(u32, u32)> = Vec::new();
    for y in 0..frame_dim.ysize {
        for x in 0..frame_dim.xsize {
            if is_background_row[y * is_background_stride + x] != 0 {
                continue;
            }
            cc.clear();
            stack.clear();
            stack.push((x as u32, y as u32));
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (x, x, y, y);
            let mut reference = (0u32, 0u32);
            let mut found_border = false;
            let mut all_similar = true;
            while let Some(cur) = stack.pop() {
                let vi = cur.1 as usize * visited_stride + cur.0 as usize;
                if visited_row[vi] != 0 {
                    continue;
                }
                visited_row[vi] = 1;
                min_x = min_x.min(cur.0 as usize);
                max_x = max_x.max(cur.0 as usize);
                min_y = min_y.min(cur.1 as usize);
                max_y = max_y.max(cur.1 as usize);
                if paint_ccs {
                    cc.push(cur);
                }
                for dx in -SEARCH_RADIUS..=SEARCH_RADIUS {
                    for dy in -SEARCH_RADIUS..=SEARCH_RADIUS {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let next_first = cur.0 as i32 + dx;
                        let next_second = cur.1 as i32 + dy;
                        if next_first < 0
                            || next_second < 0
                            || next_first as u32 >= frame_dim.xsize as u32
                            || next_second as u32 >= frame_dim.ysize as u32
                        {
                            continue;
                        }
                        let next = (next_first as u32, next_second as u32);
                        if is_background_row
                            [next.1 as usize * is_background_stride + next.0 as usize]
                            == 0
                        {
                            stack.push(next);
                        } else if !found_border {
                            reference = next;
                            found_border = true;
                        } else if !pci.is_similar_v(
                            bg_pick(next.0, next.1),
                            bg_pick(reference.0, reference.1),
                            VERY_SIMILAR_THRESHOLD,
                        ) {
                            all_similar = false;
                        }
                    }
                }
            }
            if !found_border
                || !all_similar
                || max_x - min_x >= MAX_PATCH_SIZE
                || max_y - min_y >= MAX_PATCH_SIZE
            {
                continue;
            }
            let reference_color = bg_pick(reference.0, reference.1);
            let mut has_similar = false;
            let iy0 = (min_y as i32 - HAS_SIMILAR_RADIUS).max(0) as usize;
            let iy1 = (max_y + HAS_SIMILAR_RADIUS as usize + 1).min(frame_dim.ysize);
            let ix0 = (min_x as i32 - HAS_SIMILAR_RADIUS).max(0) as usize;
            let ix1 = (max_x + HAS_SIMILAR_RADIUS as usize + 1).min(frame_dim.xsize);
            for iy in iy0..iy1 {
                for ix in ix0..ix1 {
                    if pci.is_similar_v(reference_color, pick(ix, iy), HAS_SIMILAR_THRESHOLD) {
                        has_similar = true;
                    }
                }
            }
            if !has_similar {
                continue;
            }
            let xsize = max_x - min_x + 1;
            let ysize = max_y - min_y + 1;
            let mut patch = QuantizedPatch {
                xsize,
                ysize,
                pixels: std::array::from_fn(|_| vec![0i8; MAX_PATCH_SIZE * MAX_PATCH_SIZE]),
                fpixels: std::array::from_fn(|_| vec![0.0f32; MAX_PATCH_SIZE * MAX_PATCH_SIZE]),
            };
            let mut too_big = false;
            let mut too_small = true;
            for c in [1usize, 0, 2] {
                for iy in min_y..=max_y {
                    for ix in min_x..=max_x {
                        let offset = (iy - min_y) * xsize + ix - min_x;
                        let fval = opsin_rows[c][iy * opsin_stride + ix] - reference_color[c];
                        patch.fpixels[c][offset] = fval;
                        let val = pci.quantize(fval, c);
                        let qval = val as i8;
                        patch.pixels[c][offset] = qval;
                        too_big |= val != i32::from(qval);
                        too_small &= val < MIN_PEAK && val > -MIN_PEAK;
                    }
                }
            }
            if too_small || too_big {
                continue;
            }
            if paint_ccs {
                let cc_color = rng.uniform_f(0.5, 1.0);
                for &(px, py) in &cc {
                    ccs.row_mut(py as usize)[px as usize] = cc_color;
                }
            }
            info.push(PatchInfo {
                patch,
                positions: vec![(min_x as u32, min_y as u32)],
            });
        }
    }

    if paint_ccs {
        if !want_debug_output(cparams) {
            return Err(StatusCode::GenericError);
        }
        // SAFETY: Caller upholds the `JxlDebugImageCallback` contract on `cparams`.
        unsafe { dump_plane_normalized_f32(cparams, "ccs", &ccs) }?;
    }

    if info.is_empty() {
        return Ok(info);
    }

    // Remove duplicates.
    const MIN_PATCH_OCCURRENCES: usize = 2;
    info.sort_by(|a, b| {
        a.patch
            .cmp_key(&b.patch)
            .then_with(|| a.positions.cmp(&b.positions))
    });
    let mut unique = 0usize;
    for i in 1..info.len() {
        if info[i].patch.same(&info[unique].patch) {
            let positions = info[i].positions.clone();
            info[unique].positions.extend(positions);
        } else {
            if info[unique].positions.len() >= MIN_PATCH_OCCURRENCES {
                unique += 1;
            }
            info.swap(unique, i);
        }
    }
    if info[unique].positions.len() >= MIN_PATCH_OCCURRENCES {
        unique += 1;
    }
    info.truncate(unique);

    let mut max_patch_size = 0usize;
    for patch in &info {
        let pixels = patch.patch.xsize * patch.patch.ysize;
        if pixels > max_patch_size {
            max_patch_size = pixels;
        }
    }

    // don't use patches if all patches are smaller than this
    const MIN_MAX_PATCH_SIZE: usize = 20;
    if max_patch_size < MIN_MAX_PATCH_SIZE {
        info.clear();
    }

    Ok(info)
}

/// FindBestPatchDictionary from lib/jxl/enc_patch_dictionary.cc.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::needless_range_loop,
    reason = "Preserve the source index loops."
)]
pub unsafe fn find_best_patch_dictionary<'m>(
    opsin: &Image3F,
    state: &mut PassesEncoderState<'m>,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    aux_out: Option<&mut AuxOut>,
    is_xyb: bool,
) -> FrameResult {
    let mut info =
        find_text_like_patches(&state.cparams, opsin, &state.shared.frame_dim, pool, is_xyb)?;
    let memory_manager = opsin.memory_manager();

    if info.is_empty()
        && apply_override(
            state.cparams.dots,
            state.cparams.speed_tier <= SpeedTier::Squirrel
                && state.cparams.butteraugli_distance >= MIN_BUTTERAUGLI_FOR_DOTS
                && !state.cparams.disable_perceptual_optimizations,
        )
    {
        let rect = super::base::rect::Rect::new(
            0,
            0,
            state.shared.frame_dim.xsize,
            state.shared.frame_dim.ysize,
        );
        info = super::enc_dot_dictionary::find_dot_dictionary(
            &state.cparams,
            opsin,
            rect,
            &state.shared.cmap.base(),
            pool,
        )?;
    }

    if info.is_empty() {
        return Ok(());
    }

    libcpp_sort::sort_by(&mut info, |a, b| {
        a.patch.xsize * a.patch.ysize > b.patch.xsize * b.patch.ysize
    });

    let mut max_x_size = 0usize;
    let mut max_y_size = 0usize;
    let mut total_pixels = 0usize;
    for patch in &info {
        let pixels = patch.patch.xsize * patch.patch.ysize;
        if max_x_size < patch.patch.xsize {
            max_x_size = patch.patch.xsize;
        }
        if max_y_size < patch.patch.ysize {
            max_y_size = patch.patch.ysize;
        }
        total_pixels += pixels;
    }

    // Bin-packing & conversion of patches.
    const BIN_PACKING_SLACKNESS: f32 = 1.05;
    let sqrt_total = (total_pixels as f64).sqrt() as f32;
    let mut ref_xsize = (max_x_size as f32).max(sqrt_total) as usize;
    let mut ref_ysize = (max_y_size as f32).max(sqrt_total) as usize;
    let mut ref_positions: Vec<(usize, usize)> = vec![(0, 0); info.len()];
    let mut max_y: usize;
    loop {
        max_y = 0;
        // Increase packed image size.
        ref_xsize = mul_add_f32(ref_xsize as f32, BIN_PACKING_SLACKNESS, 1.0) as usize;
        ref_ysize = mul_add_f32(ref_ysize as f32, BIN_PACKING_SLACKNESS, 1.0) as usize;

        let mut occupied = Plane::<u8>::create_in(ref_xsize, ref_ysize, 0, memory_manager)?;
        zero_fill_image(&mut occupied);
        let occupied_stride = occupied.pixels_per_row() as usize;
        let occupied_rows = occupied.pixels_mut().expect("allocated occupied plane");

        let mut success = true;
        // For every patch...
        for patch in 0..info.len() {
            let mut x0 = 0usize;
            let mut y0 = 0usize;
            let xsize = info[patch].patch.xsize;
            let ysize = info[patch].patch.ysize;
            let mut found = false;
            // For every possible start position ...
            while y0 + ysize <= ref_ysize {
                x0 = 0;
                while x0 + xsize <= ref_xsize {
                    let mut has_occupied_pixel = false;
                    let mut x = x0;
                    // Check if it is possible to place the patch in this position in the
                    // reference frame. Note: preserves the source's lack of early outer break.
                    for y in y0..y0 + ysize {
                        x = x0;
                        while x < x0 + xsize {
                            if occupied_rows[y * occupied_stride + x] != 0 {
                                has_occupied_pixel = true;
                                break;
                            }
                            x += 1;
                        }
                    }
                    if !has_occupied_pixel {
                        found = true;
                        break;
                    }
                    x0 = x; // Jump to next pixel after the occupied one.
                    x0 += 1;
                }
                if found {
                    break;
                }
                y0 += 1;
            }

            if !found {
                success = false;
                break;
            }

            ref_positions[patch] = (x0, y0);
            for y in y0..y0 + ysize {
                for x in x0..x0 + xsize {
                    occupied_rows[y * occupied_stride + x] = 1;
                }
            }
            max_y = max_y.max(y0 + ysize);
        }

        if success {
            break;
        }
    }

    if ref_ysize < max_y {
        return Err(StatusCode::GenericError.into());
    }
    ref_ysize = max_y;

    let mut reference_frame = Image3F::create_in(ref_xsize, ref_ysize, memory_manager)?;
    zero_fill_image3(&mut reference_frame);
    let mut positions: Vec<PatchPosition> = Vec::new();
    let mut pref_positions: Vec<PatchReferencePosition> = Vec::new();
    let mut blendings: Vec<PatchBlending> = Vec::new();
    let metadata = state.shared.metadata.ok_or(StatusCode::GenericError)?;
    let num_ec = metadata.m.num_extra_channels as usize;

    for i in 0..info.len() {
        let ref_pos = PatchReferencePosition {
            xsize: info[i].patch.xsize,
            ysize: info[i].patch.ysize,
            x0: ref_positions[i].0,
            y0: ref_positions[i].1,
            reference: PATCH_FRAME_REFERENCE_ID,
        };
        for y in 0..ref_pos.ysize {
            for x in 0..ref_pos.xsize {
                for c in 0..3 {
                    reference_frame.plane_row_mut(c, y + ref_pos.y0)[x + ref_pos.x0] =
                        info[i].patch.fpixels[c][y * ref_pos.xsize + x];
                }
            }
        }
        for &(px, py) in &info[i].positions {
            positions.push(PatchPosition {
                x: px as usize,
                y: py as usize,
                ref_pos_idx: pref_positions.len(),
            });
            // Add blending for color channels, ignore other channels.
            blendings.push(PatchBlending {
                mode: PatchBlendMode::ADD,
                alpha_channel: 0,
                clamp: false,
            });
            for _j in 0..num_ec {
                blendings.push(PatchBlending {
                    mode: PatchBlendMode::NONE,
                    alpha_channel: 0,
                    clamp: false,
                });
            }
        }
        pref_positions.push(ref_pos);
    }

    let mut cparams = state.cparams.clone();
    // Recursive application of patches could create very weird issues.
    cparams.patches = Override::OFF;

    if want_debug_output(&cparams) {
        // SAFETY: Caller upholds the `JxlDebugImageCallback` contract on `cparams`.
        unsafe {
            if is_xyb {
                dump_xyb_image(&cparams, "patch_reference", &reference_frame)?;
            } else {
                dump_image_f32(&cparams, "patch_reference", &reference_frame)?;
            }
        }
    }

    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        roundtrip_patch_frame(
            &mut reference_frame,
            state,
            PATCH_FRAME_REFERENCE_ID,
            &mut cparams,
            cms,
            pool,
            aux_out,
            /*subtract=*/ true,
        )
    }?;

    PatchDictionaryEncoder::set_positions(
        &mut state.shared.image_features.patches.borrow_mut(),
        positions,
        pref_positions,
        blendings,
        num_ec + 1,
    );
    Ok(())
}

/// RoundtripPatchFrame from lib/jxl/enc_patch_dictionary.cc.
///
/// # Safety
/// `cms` callbacks and opaque pointers must satisfy `cms_interface.h` for the
/// duration of this call.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the source's RoundtripPatchFrame parameters"
)]
pub unsafe fn roundtrip_patch_frame<'m>(
    reference_frame: &mut Image3F,
    state: &mut PassesEncoderState<'m>,
    idx: usize,
    cparams: &mut CompressParams<'m>,
    cms: &JxlCmsInterface,
    pool: Option<&ThreadPool>,
    aux_out: Option<&mut AuxOut>,
    subtract: bool,
) -> FrameResult {
    let memory_manager = state.shared.memory_manager();
    let metadata = state.shared.metadata.ok_or(StatusCode::GenericError)?;
    let mut patch_frame_info = FrameInfo::default();
    cparams.resampling = 1;
    cparams.ec_resampling = 1;
    cparams.dots = Override::OFF;
    cparams.noise = Override::OFF;
    cparams.modular_mode = true;
    cparams.responsive = 0;
    cparams.progressive_dc = 0;
    cparams.progressive_mode = Override::OFF;
    cparams.qprogressive_mode = Override::OFF;
    // Use gradient predictor and not Predictor::Best.
    cparams.options.predictor = Predictor::GRADIENT;
    patch_frame_info.save_as_reference = idx; // always saved.
    patch_frame_info.frame_type = FrameType::REFERENCE_ONLY;
    patch_frame_info.save_before_color_transform = true;
    patch_frame_info.ib_needs_color_transform = false;

    let mut ib = ImageBundle::new_in(memory_manager, Some(&metadata.m));
    let mut ref_image = Some(std::mem::take(reference_frame));
    ib.set_from_image(&mut ref_image, &metadata.m.color_encoding)?;
    if !metadata.m.extra_channel_info.is_empty() {
        let mut extra_channels = Vec::with_capacity(metadata.m.extra_channel_info.len());
        for _ in 0..metadata.m.extra_channel_info.len() {
            let mut ch = Plane::<f32>::create_in(ib.xsize(), ib.ysize(), 0, memory_manager)?;
            zero_fill_image(&mut ch);
            extra_channels.push(ch);
        }
        ib.set_extra_channels(extra_channels)?;
    }

    let mut special_frame = Box::new(BitWriter::new_in(memory_manager));
    let mut patch_aux_out = AuxOut::default();
    let has_aux = aux_out.is_some();
    // SAFETY: Caller guarantees `cms` upholds `cms_interface.h`.
    unsafe {
        encode_frame_image_bundle(
            cparams,
            &patch_frame_info,
            metadata,
            &mut ib,
            cms,
            pool,
            &mut special_frame,
            has_aux.then_some(&mut patch_aux_out),
        )
    }?;
    if let Some(aux_out) = aux_out {
        for layer in &patch_aux_out.layers {
            aux_out.layer_mut(LayerType::Dictionary).assimilate(layer);
        }
    }
    let encoded = special_frame.get_span().to_vec();
    state.special_frames.push(Some(special_frame));
    if subtract {
        let mut decoder =
            SequenceDecoder::with_rendering_pipeline_in(memory_manager, metadata, false)?;
        let mut offset = 0usize;
        let mut encoded_size = encoded.len();
        let res = decoder.decode_frame_in_current_scope(&encoded[offset..], false);
        res.status?;
        let consumed = decoder.output().decoded_bytes();
        offset += consumed;
        encoded_size -= consumed;
        let ref_xsize = decoder.state().shared_storage.reference_frames.borrow()[idx]
            .frame
            .as_ref()
            .map_or(0, |f| f.color().xsize());
        // if the frame itself uses patches, we need to decode another frame
        if ref_xsize == 0 {
            let res2 = decoder.decode_frame_in_current_scope(&encoded[offset..], false);
            res2.status?;
        }
        if encoded_size != 0 {
            return Err(StatusCode::GenericError.into());
        }
        state.shared.reference_frames.borrow_mut()[idx] = decoder.take_reference_frame(idx);
    } else {
        state.shared.reference_frames.borrow_mut()[idx].frame = Some(Box::new(ib));
    }
    Ok(())
}
