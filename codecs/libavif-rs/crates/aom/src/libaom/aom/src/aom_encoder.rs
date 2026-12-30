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

/*!\file
 * \brief Provides the high level interface to wrap encoder algorithms.
 *
 */

// Ported from upstream/aom/aom/src/aom_encoder.c.

#[cfg(feature = "encode")]
use ::core::slice;

#[cfg(feature = "encode")]
use crate::aom::aom_codec::{aom_codec_destroy, error_from_ctx, get_alg_priv, CodecContext};
#[cfg(feature = "encode")]
use crate::api::{Error, ErrorCode, FrameFlags, FramePacket, Packet};
#[cfg(feature = "encode")]
use crate::av1::av1_cx_iface::aom_codec_av1_cx;
use crate::types::*;

pub const FE_DIVBYZERO: i32 = 4;
pub const FE_OVERFLOW: i32 = 8;
pub const FE_UNDERFLOW: i32 = 16;
pub const FE_ALL_EXCEPT: i32 = 61;

#[forbid(unsafe_code)]
mod core {
    #[cfg(feature = "encode")]
    use ::core::ffi::CStr;

    #[cfg(feature = "encode")]
    use crate::api::{Error, ErrorCode};
    #[cfg(feature = "encode")]
    use crate::types::*;

    #[cfg(feature = "encode")]
    pub(super) const fn default_cfg_options() -> cfg_options_t {
        cfg_options_t {
            init_by_cfg_file: 0,
            super_block_size: 0,
            max_partition_size: 128,
            min_partition_size: 4,
            disable_ab_partition_type: 0,
            disable_rect_partition_type: 0,
            disable_1to4_partition_type: 0,
            disable_flip_idtx: 0,
            disable_cdef: 0,
            disable_lr: 0,
            disable_obmc: 0,
            disable_warp_motion: 0,
            disable_global_motion: 0,
            disable_dist_wtd_comp: 0,
            disable_diff_wtd_comp: 0,
            disable_inter_intra_comp: 0,
            disable_masked_comp: 0,
            disable_one_sided_comp: 0,
            disable_palette: 0,
            disable_intrabc: 0,
            disable_cfl: 0,
            disable_smooth_intra: 0,
            disable_filter_intra: 0,
            disable_dual_filter: 0,
            disable_intra_angle_delta: 0,
            disable_intra_edge_filter: 0,
            disable_tx_64x64: 0,
            disable_smooth_inter_intra: 0,
            disable_inter_inter_wedge: 0,
            disable_inter_intra_wedge: 0,
            disable_paeth_intra: 0,
            disable_trellis_quant: 3,
            disable_ref_frame_mv: 0,
            reduced_reference_set: 0,
            reduced_tx_type_set: 0,
        }
    }

    #[cfg(feature = "encode")]
    pub(super) fn zeroed_codec_ctx() -> aom_codec_ctx_t {
        aom_codec_ctx_t {
            name: ::core::ptr::null(),
            iface: ::core::ptr::null(),
            err: AOM_CODEC_OK,
            err_detail: ::core::ptr::null(),
            init_flags: 0,
            config: aom_codec_ctx_config {
                raw: ::core::ptr::null(),
            },
            priv_0: ::core::ptr::null_mut(),
        }
    }

    #[cfg(feature = "encode")]
    pub(super) fn find_default_enc_cfg(
        caps: aom_codec_caps_t,
        cfgs: &[aom_codec_enc_cfg_t],
        usage: u32,
    ) -> Result<aom_codec_enc_cfg_t, Error> {
        if caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            return Err(Error::new(ErrorCode::Incapable, None));
        }
        for &entry in cfgs {
            if entry.g_usage == usage {
                let mut cfg = entry;
                cfg.encoder_cfg = default_cfg_options();
                return Ok(cfg);
            }
        }
        Err(Error::new(ErrorCode::InvalidParam, None))
    }

    #[cfg(feature = "encode")]
    pub(super) fn validate_enc_open(
        abi_version: i32,
        caps: aom_codec_caps_t,
        cfg: &aom_codec_enc_cfg_t,
        flags: aom_codec_flags_t,
    ) -> Result<(), (aom_codec_err_t, Option<&'static CStr>)> {
        if abi_version != AOM_CODEC_INTERNAL_ABI_VERSION {
            return Err((AOM_CODEC_ABI_MISMATCH, None));
        }
        if caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0
            || (flags & AOM_CODEC_USE_PSNR as aom_codec_flags_t != 0
                && caps & AOM_CODEC_CAP_PSNR as aom_codec_caps_t == 0)
            || (flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t != 0
                && caps & AOM_CODEC_CAP_HIGHBITDEPTH as aom_codec_caps_t == 0)
        {
            return Err((AOM_CODEC_INCAPABLE, None));
        }
        if cfg.g_bit_depth > 8 && flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t == 0 {
            return Err((
                AOM_CODEC_INVALID_PARAM,
                Some(c"High bit-depth used without the AOM_CODEC_USE_HIGHBITDEPTH flag."),
            ));
        }
        Ok(())
    }

    #[cfg(feature = "encode")]
    pub(super) fn validate_enc_encode(
        caps: aom_codec_caps_t,
        init_flags: aom_codec_flags_t,
        img: Option<&aom_image_t>,
        duration: u32,
    ) -> Result<(), (aom_codec_err_t, Option<&'static CStr>)> {
        if img.is_some() && duration == 0 {
            return Err((AOM_CODEC_INVALID_PARAM, None));
        }
        if caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            return Err((AOM_CODEC_INCAPABLE, None));
        }
        if let Some(img) = img {
            let img_hbd = (img.fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0;
            let ctx_hbd = (init_flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t) != 0;
            if img_hbd != ctx_hbd {
                return Err((
                    AOM_CODEC_INVALID_PARAM,
                    Some(
                        c"img is high bit-depth and codec was not initialized with AOM_CODEC_USE_HIGHBITDEPTH, or vice versa.",
                    ),
                ));
            }
        }
        Ok(())
    }

    #[inline]
    pub(super) fn next_pkt_slot(cnt: u32, max: u32) -> Option<usize> {
        (cnt < max).then_some(cnt as usize)
    }
}

/// Send/Sync wrapper for `aom_codec_enc_cfg_t`.
///
/// The safe `EncodeConfig` API never exposes or sets `rc_twopass_stats_in` or
/// `rc_firstpass_mb_stats_in`, so both raw pointer fields remain null and the
/// config is pure plain data.
#[cfg(feature = "encode")]
#[derive(Clone, Copy)]
pub(crate) struct RawEncCfg(pub(crate) aom_codec_enc_cfg_t);

// SAFETY: `RawEncCfg` is only constructed by `enc_config_default`, which leaves
// all pointer fields null, and `EncodeConfig` never sets any pointer fields.
#[cfg(feature = "encode")]
unsafe impl Send for RawEncCfg {}

// SAFETY: as above; `RawEncCfg` contains no interior mutability or live raw
// pointers.
#[cfg(feature = "encode")]
unsafe impl Sync for RawEncCfg {}

#[cfg(feature = "encode")]
pub(crate) fn enc_config_default(usage: u32) -> Result<RawEncCfg, Error> {
    // SAFETY: `aom_codec_av1_cx()` returns the static AV1 encoder interface
    // table whose `enc.cfgs` slice has `enc.cfg_count` valid entries.
    let (caps, cfgs) = unsafe {
        let iface = aom_codec_av1_cx();
        if iface.is_null() {
            return Err(Error::new(ErrorCode::InvalidParam, None));
        }
        let count = (*iface).enc.cfg_count.max(0) as usize;
        let cfgs = if count == 0 || (*iface).enc.cfgs.is_null() {
            &[]
        } else {
            slice::from_raw_parts((*iface).enc.cfgs, count)
        };
        ((*iface).caps, cfgs)
    };
    core::find_default_enc_cfg(caps, cfgs, usage).map(RawEncCfg)
}

#[cfg(feature = "encode")]
pub(crate) fn enc_open(
    cfg: &aom_codec_enc_cfg_t,
    flags: aom_codec_flags_t,
) -> Result<CodecContext, Error> {
    let iface = aom_codec_av1_cx();
    // SAFETY: `iface` is the static AV1 encoder interface, `cfg` is borrowed
    // only during `init`, and `aom_codec_destroy` cleans up partial state on
    // error after `error_from_ctx` copies any detail string.
    unsafe {
        let mut ctx = core::zeroed_codec_ctx();
        if let Err((code, detail)) =
            core::validate_enc_open((*iface).abi_version, (*iface).caps, cfg, flags)
        {
            ctx.err = code;
            if let Some(msg) = detail {
                ctx.err_detail = msg.as_ptr();
            }
            return Err(error_from_ctx(&ctx, code));
        }
        ctx.iface = iface;
        ctx.name = (*iface).name;
        ctx.priv_0 = ::core::ptr::null_mut();
        ctx.init_flags = flags;
        ctx.config.enc = ::core::ptr::from_ref(cfg);
        let res = ((*iface).init).expect("non-null function pointer")(&raw mut ctx);
        ctx.err = res;
        if res != AOM_CODEC_OK {
            let err = error_from_ctx(&ctx, res);
            aom_codec_destroy(&raw mut ctx);
            return Err(err);
        }
        Ok(CodecContext::from_initialized(ctx))
    }
}

#[cfg(feature = "encode")]
pub(crate) fn enc_set_config(
    ctx: &mut CodecContext,
    cfg: &aom_codec_enc_cfg_t,
) -> Result<(), Error> {
    // SAFETY: `ctx.ctx` is an initialized encoder context and `cfg` is borrowed
    // only for the duration of `cfg_set`.
    let res = unsafe {
        let raw = &raw mut ctx.ctx;
        let res = if (*(*raw).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            AOM_CODEC_INCAPABLE
        } else {
            ((*(*raw).iface).enc.cfg_set).expect("non-null function pointer")(
                get_alg_priv(raw),
                cfg,
            )
        };
        (*raw).err = res;
        res
    };
    if res == AOM_CODEC_OK {
        Ok(())
    } else {
        Err(ctx.error(res))
    }
}

#[cfg(feature = "encode")]
pub(crate) fn enc_encode(
    ctx: &mut CodecContext,
    img: Option<&aom_image_t>,
    pts: i64,
    duration: u32,
    flags: u32,
) -> Result<(), Error> {
    ctx.iter = ::core::ptr::null();
    // SAFETY: `ctx.ctx` is an initialized encoder context; when `img` is
    // `Some`, `Frame` has validated its plane pointers, strides, and extents
    // for the call, and libaom copies input samples synchronously.
    let res = unsafe {
        let raw = &raw mut ctx.ctx;
        let caps = (*(*raw).iface).caps;
        let res = match core::validate_enc_encode(caps, (*raw).init_flags, img, duration) {
            Err((code, detail)) => {
                if let Some(msg) = detail {
                    (*(*raw).priv_0).err_detail = msg.as_ptr();
                }
                code
            }
            Ok(()) => {
                let img_ptr = img.map_or(::core::ptr::null(), ::core::ptr::from_ref);
                let float_excepts: i32 = crate::platform::ferrisma_feenableexcept(
                    FE_DIVBYZERO | FE_UNDERFLOW | FE_OVERFLOW,
                ) as i32;
                let res = ((*(*raw).iface).enc.encode).expect("non-null function pointer")(
                    get_alg_priv(raw),
                    img_ptr,
                    pts,
                    duration as ::core::ffi::c_ulong,
                    flags as aom_enc_frame_flags_t,
                );
                if float_excepts != -1 {
                    crate::platform::ferrisma_fedisableexcept(FE_ALL_EXCEPT);
                    crate::platform::ferrisma_feenableexcept(float_excepts);
                }
                res
            }
        };
        (*raw).err = res;
        res
    };
    if res == AOM_CODEC_OK {
        Ok(())
    } else {
        Err(ctx.error(res))
    }
}

#[cfg(feature = "encode")]
pub(crate) fn enc_next_packet(ctx: &mut CodecContext) -> Option<Packet<'_>> {
    // SAFETY: `ctx.ctx` is an initialized encoder context and `ctx.iter` is
    // owned by `ctx` and reset on every `enc_encode` call. Returned packet
    // slices borrow `&mut ctx`, preventing any further encoder mutation while
    // alive.
    unsafe {
        let raw = &raw mut ctx.ctx;
        if (*(*raw).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            (*raw).err = AOM_CODEC_INCAPABLE;
            return None;
        }
        let pkt = ((*(*raw).iface).enc.get_cx_data).expect("non-null function pointer")(
            get_alg_priv(raw),
            &raw mut ctx.iter,
        );
        let pkt = pkt.as_ref()?;
        if pkt.kind == AOM_CODEC_CX_FRAME_PKT {
            let frame = pkt.data.frame;
            let data = if frame.sz == 0 || frame.buf.is_null() {
                &[]
            } else {
                slice::from_raw_parts(frame.buf.cast::<u8>(), frame.sz)
            };
            Some(Packet::Frame(FramePacket {
                data,
                pts: frame.pts,
                duration: frame.duration as u64,
                flags: FrameFlags::from_bits(frame.flags),
                partition_id: frame.partition_id,
                vis_frame_size: frame.vis_frame_size,
            }))
        } else {
            Some(Packet::Other { kind: pkt.kind })
        }
    }
}

// SAFETY: caller guarantees `list` points to the flexible-array `head` of an
// allocation holding at least `(*list).max` contiguous `aom_codec_cx_pkt`
// slots starting at `(&raw mut (*list).pkts)` (without narrowing provenance to
// the 1-element header array), and `pkt` is a valid readable packet.
pub unsafe extern "C-unwind" fn aom_codec_pkt_list_add(
    list: *mut aom_codec_pkt_list,
    pkt: *const aom_codec_cx_pkt,
) -> i32 {
    let cnt = (*list).cnt;
    let max = (*list).max;
    if let Some(slot) = core::next_pkt_slot(cnt, max) {
        let pkts_ptr = (&raw mut (*list).pkts).cast::<aom_codec_cx_pkt>();
        pkts_ptr.add(slot).write(*pkt);
        (*list).cnt = cnt.wrapping_add(1);
        0
    } else {
        1
    }
}

// SAFETY: caller guarantees `list` points to the flexible-array `head` of an
// allocation holding at least `(*list).cnt` initialized `aom_codec_cx_pkt`
// entries starting at `(&raw const (*list).pkts)`, and `iter` points to a
// writable cursor initialized to null or a previous result from this list.
pub unsafe extern "C-unwind" fn aom_codec_pkt_list_get(
    list: *mut aom_codec_pkt_list,
    iter: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let base = (&raw const (*list).pkts).cast::<aom_codec_cx_pkt_t>();
    if (*iter).is_null() {
        *iter = base.cast();
    }
    let pkt = (*iter).cast::<aom_codec_cx_pkt_t>();
    if (pkt.offset_from(base) as usize) < (*list).cnt as usize {
        *iter = pkt.add(1).cast();
        pkt
    } else {
        ::core::ptr::null()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    union TestPktList {
        head: aom_codec_pkt_list,
        alloc: TestPktListAlloc,
    }

    #[derive(Copy, Clone)]
    #[repr(C)]
    struct TestPktListAlloc {
        head: aom_codec_pkt_list,
        pkts: [aom_codec_cx_pkt; 4],
    }

    fn dummy_pkt(pts: i64) -> aom_codec_cx_pkt {
        aom_codec_cx_pkt {
            kind: AOM_CODEC_CX_FRAME_PKT,
            data: aom_codec_cx_pkt_data {
                frame: aom_codec_cx_pkt_frame {
                    buf: ::core::ptr::null_mut(),
                    sz: pts as usize,
                    pts,
                    duration: 1,
                    flags: 0,
                    partition_id: -1,
                    vis_frame_size: 0,
                },
            },
        }
    }

    #[test]
    fn pkt_list_add_and_get_preserves_flexible_array_provenance() {
        let mut storage = TestPktList {
            alloc: TestPktListAlloc {
                head: aom_codec_pkt_list {
                    cnt: 0,
                    max: 4,
                    pkts: [dummy_pkt(0)],
                },
                pkts: [dummy_pkt(0); 4],
            },
        };
        // Cast the full union pointer so provenance covers all 4 packet slots.
        let list = (&raw mut storage).cast::<aom_codec_pkt_list>();
        // SAFETY: `list` is derived via `&raw mut storage` from `TestPktList`, which
        // provides 4 contiguous `aom_codec_cx_pkt` slots starting at `head.pkts`.
        unsafe {
            for i in 0..4 {
                let pkt = dummy_pkt(10 + i);
                assert_eq!(aom_codec_pkt_list_add(list, &raw const pkt), 0);
            }
            let overflow = dummy_pkt(99);
            assert_eq!(aom_codec_pkt_list_add(list, &raw const overflow), 1);

            let mut iter: aom_codec_iter_t = ::core::ptr::null();
            for i in 0..4 {
                let got = aom_codec_pkt_list_get(list, &raw mut iter);
                assert!(!got.is_null());
                assert_eq!((*got).data.frame.pts, 10 + i);
            }
            assert!(aom_codec_pkt_list_get(list, &raw mut iter).is_null());
        }
    }

    #[cfg(feature = "encode")]
    #[test]
    fn enc_open_and_encode_validation_checks() {
        let cfg = enc_config_default(AOM_USAGE_ALL_INTRA).unwrap().0;
        assert_eq!(cfg.encoder_cfg.max_partition_size, 128);
        assert_eq!(cfg.encoder_cfg.min_partition_size, 4);
        assert_eq!(cfg.encoder_cfg.disable_trellis_quant, 3);
        assert!(enc_config_default(999).is_err());

        let mut hbd_cfg = cfg;
        hbd_cfg.g_bit_depth = AOM_BITS_10;
        let err = core::validate_enc_open(
            AOM_CODEC_INTERNAL_ABI_VERSION,
            (AOM_CODEC_CAP_ENCODER | AOM_CODEC_CAP_HIGHBITDEPTH) as aom_codec_caps_t,
            &hbd_cfg,
            0,
        )
        .unwrap_err();
        assert_eq!(err.0, AOM_CODEC_INVALID_PARAM);
        assert!(err.1.is_some());

        let bad_abi = core::validate_enc_open(
            AOM_CODEC_INTERNAL_ABI_VERSION + 1,
            AOM_CODEC_CAP_ENCODER as aom_codec_caps_t,
            &cfg,
            0,
        )
        .unwrap_err();
        assert_eq!(bad_abi.0, AOM_CODEC_ABI_MISMATCH);
    }
}
