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
use core::{mem, slice};

#[cfg(feature = "encode")]
use crate::aom::aom_codec::{aom_codec_destroy, error_from_ctx, get_alg_priv, CodecContext};
#[cfg(feature = "encode")]
use crate::api::{Error, ErrorCode, FrameFlags, FramePacket, Packet};
#[cfg(feature = "encode")]
use crate::av1::av1_cx_iface::aom_codec_av1_cx;
use crate::types::*;
#[cfg(feature = "encode")]
use libc::memset;

pub const FE_DIVBYZERO: i32 = 4;
pub const FE_OVERFLOW: i32 = 8;
pub const FE_UNDERFLOW: i32 = 16;
pub const FE_ALL_EXCEPT: i32 = 61;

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
    unsafe {
        let iface = aom_codec_av1_cx();
        if iface.is_null() {
            return Err(Error::new(ErrorCode::InvalidParam, None));
        }
        if (*iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            return Err(Error::new(ErrorCode::Incapable, None));
        }
        let mut i: i32 = 0;
        while i < (*iface).enc.cfg_count {
            let entry = *((*iface).enc.cfgs).offset(i as isize);
            if entry.g_usage == usage {
                let mut cfg = entry;
                memset(
                    &raw mut cfg.encoder_cfg as *mut cfg_options_t as *mut core::ffi::c_void,
                    0,
                    mem::size_of::<cfg_options_t>(),
                );
                cfg.encoder_cfg.super_block_size = 0;
                cfg.encoder_cfg.max_partition_size = 128;
                cfg.encoder_cfg.min_partition_size = 4;
                cfg.encoder_cfg.disable_trellis_quant = 3;
                return Ok(RawEncCfg(cfg));
            }
            i += 1;
        }
        Err(Error::new(ErrorCode::InvalidParam, None))
    }
}

#[cfg(feature = "encode")]
pub(crate) fn enc_open(
    cfg: &aom_codec_enc_cfg_t,
    flags: aom_codec_flags_t,
) -> Result<CodecContext, Error> {
    // SAFETY: zeroed `aom_codec_ctx_t` is valid for initialization, `iface` is
    // the static AV1 encoder interface, and `cfg` is borrowed only during
    // `init`. On failure, `error_from_ctx` copies any detail string before
    // `aom_codec_destroy` releases partial state.
    unsafe {
        let iface = aom_codec_av1_cx();
        let mut ctx: aom_codec_ctx_t = mem::zeroed();
        if (*iface).abi_version != AOM_CODEC_INTERNAL_ABI_VERSION {
            ctx.err = AOM_CODEC_ABI_MISMATCH;
            return Err(error_from_ctx(&ctx, AOM_CODEC_ABI_MISMATCH));
        }
        if (*iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0
            || (flags & AOM_CODEC_USE_PSNR as aom_codec_flags_t != 0
                && (*iface).caps & AOM_CODEC_CAP_PSNR as aom_codec_caps_t == 0)
            || (flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t != 0
                && (*iface).caps & AOM_CODEC_CAP_HIGHBITDEPTH as aom_codec_caps_t == 0)
        {
            ctx.err = AOM_CODEC_INCAPABLE;
            return Err(error_from_ctx(&ctx, AOM_CODEC_INCAPABLE));
        }
        if cfg.g_bit_depth > 8 && flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t == 0 {
            ctx.err = AOM_CODEC_INVALID_PARAM;
            ctx.err_detail = b"High bit-depth used without the AOM_CODEC_USE_HIGHBITDEPTH flag.\0"
                .as_ptr() as *const core::ffi::c_char;
            return Err(error_from_ctx(&ctx, AOM_CODEC_INVALID_PARAM));
        }
        ctx.iface = iface;
        ctx.name = (*iface).name;
        ctx.priv_0 = core::ptr::null_mut();
        ctx.init_flags = flags;
        ctx.config.enc = cfg as *const aom_codec_enc_cfg;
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
    ctx.iter = core::ptr::null();
    // SAFETY: `ctx.ctx` is an initialized encoder context; when `img` is
    // `Some`, `Frame` has validated its plane pointers, strides, and extents
    // for the call, and libaom copies input samples synchronously.
    let res = unsafe {
        let raw = &raw mut ctx.ctx;
        let img_ptr: *const aom_image_t = img.map_or(core::ptr::null(), core::ptr::from_ref);
        let res = if !img_ptr.is_null() && duration == 0 {
            AOM_CODEC_INVALID_PARAM
        } else if (*(*raw).iface).caps & AOM_CODEC_CAP_ENCODER as aom_codec_caps_t == 0 {
            AOM_CODEC_INCAPABLE
        } else if !img_ptr.is_null()
            && ((*img_ptr).fmt & (AOM_IMG_FMT_HIGHBITDEPTH as u32) != 0)
                != ((*raw).init_flags & AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t != 0)
        {
            (*(*raw).priv_0).err_detail = b"img is high bit-depth and codec was not initialized with AOM_CODEC_USE_HIGHBITDEPTH, or vice versa.\0"
                .as_ptr() as *const core::ffi::c_char;
            AOM_CODEC_INVALID_PARAM
        } else {
            let float_excepts: i32 =
                crate::platform::ferrisma_feenableexcept(FE_DIVBYZERO | FE_UNDERFLOW | FE_OVERFLOW)
                    as i32;
            let res = ((*(*raw).iface).enc.encode).expect("non-null function pointer")(
                get_alg_priv(raw),
                img_ptr,
                pts,
                duration as core::ffi::c_ulong,
                flags as aom_enc_frame_flags_t,
            );
            if float_excepts != -1 {
                crate::platform::ferrisma_fedisableexcept(FE_ALL_EXCEPT);
                crate::platform::ferrisma_feenableexcept(float_excepts);
            }
            res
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

pub unsafe extern "C-unwind" fn aom_codec_pkt_list_add(
    list: *mut aom_codec_pkt_list,
    pkt: *const aom_codec_cx_pkt,
) -> i32 {
    if (*list).cnt < (*list).max {
        let fresh0 = (*list).cnt;
        (*list).cnt = ((*list).cnt).wrapping_add(1);
        *((*list).pkts).as_mut_ptr().offset(fresh0 as isize) = *pkt;
        return 0;
    }
    return 1;
}

pub unsafe extern "C-unwind" fn aom_codec_pkt_list_get(
    list: *mut aom_codec_pkt_list,
    iter: *mut aom_codec_iter_t,
) -> *const aom_codec_cx_pkt_t {
    let mut pkt: *const aom_codec_cx_pkt_t = 0 as *const aom_codec_cx_pkt_t;
    if (*iter).is_null() {
        *iter = ((*list).pkts).as_mut_ptr() as aom_codec_iter_t;
    }
    pkt = *iter as *const aom_codec_cx_pkt_t;
    if (pkt.offset_from(((*list).pkts).as_mut_ptr()) as isize as usize) < (*list).cnt as usize {
        *iter = pkt.offset(1) as aom_codec_iter_t;
    } else {
        pkt = 0 as *const aom_codec_cx_pkt_t;
    }
    return pkt;
}
