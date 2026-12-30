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

// Ported from upstream/aom/aom_dsp/flow_estimation/flow_estimation.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::flow_estimation::corner_match::av1_compute_global_motion_feature_match;
use crate::aom_dsp::flow_estimation::disflow::av1_compute_global_motion_disflow;
use crate::platform::c_assert;
use crate::types::*;

pub static kIdentityParams: [f64; 6] = [0.0f64, 0.0f64, 1.0f64, 0.0f64, 0.0f64, 1.0f64];

// SAFETY: caller guarantees `src` and `ref_0` point to valid
// `YV12_BUFFER_CONFIG` buffers with allocated pyramids (and corners for `src`,
// plus `ref_0` when using feature match), `motion_models` points to
// `num_motion_models` writable `MotionModel` slots, and `mem_alloc_failed` is
// valid for writes.
pub unsafe extern "C-unwind" fn aom_compute_global_motion(
    type_0: TransformationType,
    src: *mut YV12_BUFFER_CONFIG,
    ref_0: *mut YV12_BUFFER_CONFIG,
    bit_depth: i32,
    gm_method: GlobalMotionMethod,
    downsample_level: i32,
    motion_models: *mut MotionModel,
    num_motion_models: i32,
    mem_alloc_failed: *mut bool,
) -> bool {
    match gm_method {
        GLOBAL_MOTION_METHOD_FEATURE_MATCH => av1_compute_global_motion_feature_match(
            type_0,
            src,
            ref_0,
            bit_depth,
            downsample_level,
            motion_models,
            num_motion_models,
            mem_alloc_failed,
        ),
        GLOBAL_MOTION_METHOD_DISFLOW => av1_compute_global_motion_disflow(
            type_0,
            src,
            ref_0,
            bit_depth,
            downsample_level,
            motion_models,
            num_motion_models,
            mem_alloc_failed,
        ),
        _ => {
            c_assert!(
                false,
                c"0 && \"Unknown global motion estimation type\"",
                c"upstream/aom/aom_dsp/flow_estimation/flow_estimation.c",
                49,
                c"aom_compute_global_motion"
            );
            false
        }
    }
}

#[cfg(all(test, feature = "encode", not(miri)))]
mod tests {
    use crate::{EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat, Usage};

    #[test]
    fn multiframe_good_encode_with_global_motion_flushes_all_frames() {
        const W: usize = 128;
        const H: usize = 96;
        const FRAMES: usize = 4;

        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
        cfg.set_size(W as u32, H as u32)
            .set_threads(2)
            .set_lag_in_frames(4)
            .set_bit_depth(8)
            .set_profile(0);
        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_option("cpu-used", "3").unwrap();
        enc.set_option("enable-global-motion", "1").unwrap();

        let mut emitted_frames = 0usize;
        let uv_w = W / 2;
        let uv_h = H / 2;
        let u_plane = vec![128u8; uv_w * uv_h];
        let v_plane = vec![128u8; uv_w * uv_h];

        for frame_idx in 0..FRAMES {
            let mut y_plane = vec![0u8; W * H];
            let shift = (frame_idx * 2) as isize;
            for y in 0..H {
                for x in 0..W {
                    let sx = (x as isize - shift).clamp(0, (W - 1) as isize) as usize;
                    let sy =
                        (y as isize - (frame_idx as isize)).clamp(0, (H - 1) as isize) as usize;
                    let checker = if ((sx / 8) + (sy / 8)) % 2 == 0 {
                        200
                    } else {
                        40
                    };
                    let detail = ((sx * 7 + sy * 11) % 37) as u8;
                    y_plane[y * W + x] = (checker as u8).saturating_add(detail);
                }
            }
            let frame = Frame::from_u8(
                W as u32,
                H as u32,
                PixelFormat::I420,
                [&y_plane, &u_plane, &v_plane],
                [W, uv_w, uv_w],
            )
            .unwrap();
            let mut pkts = enc
                .encode(&frame, frame_idx as i64, 1, EncodeFlags::NONE)
                .unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if matches!(pkt, Packet::Frame(_)) {
                    emitted_frames += 1;
                }
            }
        }

        // Loop `enc.flush` until no more packets are emitted.
        loop {
            let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).unwrap();
            let mut got_any = false;
            while let Some(pkt) = pkts.next_packet() {
                got_any = true;
                if matches!(pkt, Packet::Frame(_)) {
                    emitted_frames += 1;
                }
            }
            if !got_any {
                break;
            }
        }
        assert_eq!(emitted_frames, FRAMES);
    }
}
