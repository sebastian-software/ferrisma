/*
 * Copyright © 2020, VideoLAN and dav1d authors
 * Copyright © 2020, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Mechanically translated from upstream/dav1d/src/refmvs.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::tables::dav1d_block_dimensions;
use crate::types::*;

extern "C" {
    fn abs(_: i32) -> i32;
}
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn imin(a: i32, b: i32) -> i32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn apply_sign(v: i32, s: i32) -> i32 {
    return if s < 0 { -v } else { v };
}
#[inline]
unsafe extern "C" fn get_poc_diff(order_hint_n_bits: i32, poc0: i32, poc1: i32) -> i32 {
    if order_hint_n_bits == 0 {
        return 0;
    }
    let mask: i32 = 1 << order_hint_n_bits - 1;
    let diff: i32 = poc0 - poc1;
    return (diff & mask - 1) - (diff & mask);
}
#[inline]
unsafe extern "C" fn fix_int_mv_precision(mv: *mut mv) {
    (*mv).c2rust_unnamed.x =
        (((*mv).c2rust_unnamed.x as i32 - ((*mv).c2rust_unnamed.x as i32 >> 15) + 3) as u32
            & !(7 as u32)) as i16;
    (*mv).c2rust_unnamed.y =
        (((*mv).c2rust_unnamed.y as i32 - ((*mv).c2rust_unnamed.y as i32 >> 15) + 3) as u32
            & !(7 as u32)) as i16;
}
#[inline]
unsafe extern "C" fn fix_mv_precision(hdr: *const Dav1dFrameHeader, mv: *mut mv) {
    if (*hdr).force_integer_mv != 0 {
        fix_int_mv_precision(mv);
    } else if (*hdr).hp == 0 {
        (*mv).c2rust_unnamed.x = (((*mv).c2rust_unnamed.x as i32
            - ((*mv).c2rust_unnamed.x as i32 >> 15)) as u32
            & !(1 as u32)) as i16;
        (*mv).c2rust_unnamed.y = (((*mv).c2rust_unnamed.y as i32
            - ((*mv).c2rust_unnamed.y as i32 >> 15)) as u32
            & !(1 as u32)) as i16;
    }
}
#[inline]
unsafe extern "C" fn get_gmv_2d(
    gmv: *const Dav1dWarpedMotionParams,
    bx4: i32,
    by4: i32,
    bw4: i32,
    bh4: i32,
    hdr: *const Dav1dFrameHeader,
) -> mv {
    match (*gmv).type_0 as u32 {
        2 => {
            if !((*gmv).matrix[5] == (*gmv).matrix[2]) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"get_gmv_2d\0"))
                        .as_ptr(),
                    b"env.h\0" as *const u8 as *const core::ffi::c_char,
                    485,
                    b"gmv->matrix[5] == gmv->matrix[2]\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            if !((*gmv).matrix[4] == -(*gmv).matrix[3]) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 11], [core::ffi::c_char; 11]>(*b"get_gmv_2d\0"))
                        .as_ptr(),
                    b"env.h\0" as *const u8 as *const core::ffi::c_char,
                    486,
                    b"gmv->matrix[4] == -gmv->matrix[3]\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
        }
        1 => {
            let mut res_0: mv = mv {
                c2rust_unnamed: {
                    let mut init = mv_yx {
                        y: ((*gmv).matrix[0] >> 13) as i16,
                        x: ((*gmv).matrix[1] >> 13) as i16,
                    };
                    init
                },
            };
            if (*hdr).force_integer_mv != 0 {
                fix_int_mv_precision(&raw mut res_0);
            }
            return res_0;
        }
        0 => {
            return mv {
                c2rust_unnamed: {
                    let mut init = mv_yx {
                        y: 0 as i16,
                        x: 0 as i16,
                    };
                    init
                },
            };
        }
        3 | _ => {}
    }
    let x: i32 = bx4 * 4 + bw4 * 2 - 1;
    let y: i32 = by4 * 4 + bh4 * 2 - 1;
    let xc: i32 = ((*gmv).matrix[2] - (1 << 16)) * x + (*gmv).matrix[3] * y + (*gmv).matrix[0];
    let yc: i32 = ((*gmv).matrix[5] - (1 << 16)) * y + (*gmv).matrix[4] * x + (*gmv).matrix[1];
    let shift: i32 = 16 - (3 - ((*hdr).hp == 0) as i32);
    let round: i32 = 1 << shift >> 1;
    let mut res: mv = mv {
        c2rust_unnamed: {
            let mut init = mv_yx {
                y: apply_sign(abs(yc) + round >> shift << ((*hdr).hp == 0) as i32, yc) as i16,
                x: apply_sign(abs(xc) + round >> shift << ((*hdr).hp == 0) as i32, xc) as i16,
            };
            init
        },
    };
    if (*hdr).force_integer_mv != 0 {
        fix_int_mv_precision(&raw mut res);
    }
    return res;
}
#[inline]
unsafe extern "C" fn dav1d_alloc_aligned_internal(
    sz: usize,
    align: usize,
) -> *mut core::ffi::c_void {
    if (align & align.wrapping_sub(1 as usize) != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"dav1d_alloc_aligned_internal\0",
            ))
            .as_ptr(),
            b"mem.h\0" as *const u8 as *const core::ffi::c_char,
            90,
            b"!(align & (align - 1))\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    return crate::platform::alloc_aligned(sz, align);
}
#[inline]
unsafe extern "C" fn dav1d_free_aligned_internal(mut ptr: *mut core::ffi::c_void) {
    crate::platform::free_aligned(ptr);
}
unsafe extern "C" fn add_spatial_candidate(
    mvstack: *mut refmvs_candidate,
    cnt: *mut i32,
    weight: i32,
    b: *const refmvs_block,
    ref_0: refmvs_refpair,
    mut gmv: *const mv,
    have_newmv_match: *mut i32,
    have_refmv_match: *mut i32,
) {
    if (*b).mv.mv[0].n == INVALID_MV as u32 {
        return;
    }
    if ref_0.ref_0[1] as i32 == -1 {
        let mut n: i32 = 0;
        while n < 2 {
            if (*b).ref_0.ref_0[n as usize] as i32 == ref_0.ref_0[0] as i32 {
                let cand_mv: mv =
                    if (*b).mf as i32 & 1 != 0 && (*gmv.offset(0)).n != INVALID_MV as u32 {
                        *gmv.offset(0)
                    } else {
                        (*b).mv.mv[n as usize]
                    };
                *have_refmv_match = 1;
                *have_newmv_match |= (*b).mf as i32 >> 1;
                let last: i32 = *cnt;
                let mut m: i32 = 0;
                while m < last {
                    if (*mvstack.offset(m as isize)).mv.mv[0].n == cand_mv.n {
                        (*mvstack.offset(m as isize)).weight += weight;
                        return;
                    }
                    m += 1;
                }
                if last < 8 {
                    (*mvstack.offset(last as isize)).mv.mv[0] = cand_mv;
                    (*mvstack.offset(last as isize)).weight = weight;
                    *cnt = last + 1;
                }
                return;
            }
            n += 1;
        }
    } else if (*b).ref_0.pair as i32 == ref_0.pair as i32 {
        let cand_mv_0: refmvs_mvpair = refmvs_mvpair {
            mv: [
                if (*b).mf as i32 & 1 != 0 && (*gmv.offset(0)).n != INVALID_MV as u32 {
                    *gmv.offset(0)
                } else {
                    (*b).mv.mv[0]
                },
                if (*b).mf as i32 & 1 != 0 && (*gmv.offset(1)).n != INVALID_MV as u32 {
                    *gmv.offset(1)
                } else {
                    (*b).mv.mv[1]
                },
            ],
        };
        *have_refmv_match = 1;
        *have_newmv_match |= (*b).mf as i32 >> 1;
        let last_0: i32 = *cnt;
        let mut n_0: i32 = 0;
        while n_0 < last_0 {
            if (*mvstack.offset(n_0 as isize)).mv.n == cand_mv_0.n {
                (*mvstack.offset(n_0 as isize)).weight += weight;
                return;
            }
            n_0 += 1;
        }
        if last_0 < 8 {
            (*mvstack.offset(last_0 as isize)).mv = cand_mv_0;
            (*mvstack.offset(last_0 as isize)).weight = weight;
            *cnt = last_0 + 1;
        }
    }
}
unsafe extern "C" fn scan_row(
    mvstack: *mut refmvs_candidate,
    cnt: *mut i32,
    ref_0: refmvs_refpair,
    mut gmv: *const mv,
    mut b: *const refmvs_block,
    bw4: i32,
    w4: i32,
    max_rows: i32,
    step: i32,
    have_newmv_match: *mut i32,
    have_refmv_match: *mut i32,
) -> i32 {
    let mut cand_b: *const refmvs_block = b;
    let first_cand_bs: BlockSize = (*cand_b).bs as BlockSize;
    let first_cand_b_dim: *const u8 = (dav1d_block_dimensions[first_cand_bs as usize]).as_ptr();
    let mut cand_bw4: i32 = *first_cand_b_dim.offset(0) as i32;
    let mut len: i32 = imax(step, imin(bw4, cand_bw4));
    if bw4 <= cand_bw4 {
        let weight: i32 = if bw4 == 1 {
            2
        } else {
            imax(2, imin(2 * max_rows, *first_cand_b_dim.offset(1) as i32)) as i32
        };
        add_spatial_candidate(
            mvstack,
            cnt,
            len * weight,
            cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        return weight >> 1;
    }
    let mut x: i32 = 0;
    loop {
        add_spatial_candidate(
            mvstack,
            cnt,
            len * 2,
            cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        x += len;
        if x >= w4 {
            return 1;
        }
        cand_b = &*b.offset(x as isize) as *const refmvs_block;
        cand_bw4 = dav1d_block_dimensions[(*cand_b).bs as usize][0] as i32;
        if !(cand_bw4 < bw4) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"scan_row\0"))
                    .as_ptr(),
                b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
                131,
                b"cand_bw4 < bw4\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        len = imax(step, cand_bw4);
    }
}
unsafe extern "C" fn scan_col(
    mvstack: *mut refmvs_candidate,
    cnt: *mut i32,
    ref_0: refmvs_refpair,
    mut gmv: *const mv,
    mut b: *const *mut refmvs_block,
    bh4: i32,
    h4: i32,
    bx4: i32,
    max_cols: i32,
    step: i32,
    have_newmv_match: *mut i32,
    have_refmv_match: *mut i32,
) -> i32 {
    let mut cand_b: *const refmvs_block =
        &raw mut *(*b.offset(0)).offset(bx4 as isize) as *mut refmvs_block;
    let first_cand_bs: BlockSize = (*cand_b).bs as BlockSize;
    let first_cand_b_dim: *const u8 = (dav1d_block_dimensions[first_cand_bs as usize]).as_ptr();
    let mut cand_bh4: i32 = *first_cand_b_dim.offset(1) as i32;
    let mut len: i32 = imax(step, imin(bh4, cand_bh4));
    if bh4 <= cand_bh4 {
        let weight: i32 = if bh4 == 1 {
            2
        } else {
            imax(2, imin(2 * max_cols, *first_cand_b_dim.offset(0) as i32)) as i32
        };
        add_spatial_candidate(
            mvstack,
            cnt,
            len * weight,
            cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        return weight >> 1;
    }
    let mut y: i32 = 0;
    loop {
        add_spatial_candidate(
            mvstack,
            cnt,
            len * 2,
            cand_b,
            ref_0,
            gmv,
            have_newmv_match,
            have_refmv_match,
        );
        y += len;
        if y >= h4 {
            return 1;
        }
        cand_b = &raw mut *(*b.offset(y as isize)).offset(bx4 as isize) as *mut refmvs_block;
        cand_bh4 = dav1d_block_dimensions[(*cand_b).bs as usize][1] as i32;
        if !(cand_bh4 < bh4) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 9], [core::ffi::c_char; 9]>(*b"scan_col\0"))
                    .as_ptr(),
                b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
                170,
                b"cand_bh4 < bh4\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        len = imax(step, cand_bh4);
    }
}
#[inline]
unsafe extern "C" fn mv_projection(mv: mv, num: i32, den: i32) -> mv {
    static div_mult: [u16; 32] = [
        0, 16384, 8192, 5461, 4096, 3276, 2730, 2340, 2048, 1820, 1638, 1489, 1365, 1260, 1170,
        1092, 1024, 963, 910, 862, 819, 780, 744, 712, 682, 655, 630, 606, 585, 564, 546, 528,
    ];
    if !(den > 0 && den < 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"mv_projection\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            182,
            b"den > 0 && den < 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !(num > -32 && num < 32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"mv_projection\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            183,
            b"num > -32 && num < 32\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let frac: i32 = num * div_mult[den as usize] as i32;
    let y: i32 = mv.c2rust_unnamed.y as i32 * frac;
    let x: i32 = mv.c2rust_unnamed.x as i32 * frac;
    return mv {
        c2rust_unnamed: {
            let mut init = mv_yx {
                y: iclip(y + 8192 + (y >> 31) >> 14, -(0x3fff), 0x3fff) as i16,
                x: iclip(x + 8192 + (x >> 31) >> 14, -(0x3fff), 0x3fff) as i16,
            };
            init
        },
    };
}
unsafe extern "C" fn add_temporal_candidate(
    rf: *const refmvs_frame,
    mvstack: *mut refmvs_candidate,
    cnt: *mut i32,
    rb: *const refmvs_temporal_block,
    ref_0: refmvs_refpair,
    globalmv_ctx: *mut i32,
    mut gmv: *const mv,
) {
    if (*rb).mv.n == INVALID_MV as u32 {
        return;
    }
    let mut mv: mv = mv_projection(
        (*rb).mv as mv,
        (*rf).pocdiff[(ref_0.ref_0[0] as i32 - 1) as usize] as i32,
        (*rb).ref_0 as i32,
    );
    fix_mv_precision((*rf).frm_hdr, &raw mut mv);
    let last: i32 = *cnt;
    if ref_0.ref_0[1] as i32 == -1 {
        if !globalmv_ctx.is_null() {
            *globalmv_ctx =
                (abs(mv.c2rust_unnamed.x as i32 - (*gmv.offset(0)).c2rust_unnamed.x as i32)
                    | abs(mv.c2rust_unnamed.y as i32 - (*gmv.offset(0)).c2rust_unnamed.y as i32)
                    >= 16) as i32;
        }
        let mut n: i32 = 0;
        while n < last {
            if (*mvstack.offset(n as isize)).mv.mv[0].n == mv.n {
                (*mvstack.offset(n as isize)).weight += 2;
                return;
            }
            n += 1;
        }
        if last < 8 {
            (*mvstack.offset(last as isize)).mv.mv[0] = mv as mv;
            (*mvstack.offset(last as isize)).weight = 2;
            *cnt = last + 1;
        }
    } else {
        let mut mvp: refmvs_mvpair = refmvs_mvpair {
            mv: [
                mv,
                mv_projection(
                    (*rb).mv as mv,
                    (*rf).pocdiff[(ref_0.ref_0[1] as i32 - 1) as usize] as i32,
                    (*rb).ref_0 as i32,
                ),
            ],
        };
        fix_mv_precision((*rf).frm_hdr, &raw mut *(mvp.mv).as_mut_ptr().offset(1));
        let mut n_0: i32 = 0;
        while n_0 < last {
            if (*mvstack.offset(n_0 as isize)).mv.n == mvp.n {
                (*mvstack.offset(n_0 as isize)).weight += 2;
                return;
            }
            n_0 += 1;
        }
        if last < 8 {
            (*mvstack.offset(last as isize)).mv = mvp;
            (*mvstack.offset(last as isize)).weight = 2;
            *cnt = last + 1;
        }
    };
}
unsafe extern "C" fn add_compound_extended_candidate(
    same: *mut refmvs_candidate,
    same_count: *mut i32,
    cand_b: *const refmvs_block,
    sign0: i32,
    sign1: i32,
    ref_0: refmvs_refpair,
    sign_bias: *const u8,
) {
    let diff: *mut refmvs_candidate = &raw mut *same.offset(2) as *mut refmvs_candidate;
    let diff_count: *mut i32 = &raw mut *same_count.offset(2) as *mut i32;
    let mut n: i32 = 0;
    while n < 2 {
        let cand_ref: i32 = (*cand_b).ref_0.ref_0[n as usize] as i32;
        if cand_ref <= 0 {
            break;
        }
        let mut cand_mv: mv = (*cand_b).mv.mv[n as usize];
        if cand_ref == ref_0.ref_0[0] as i32 {
            if *same_count.offset(0) < 2 {
                let fresh5 = &raw mut *same_count.offset(0);
                let fresh6 = *fresh5;
                *fresh5 = *fresh5 + 1;
                (*same.offset(fresh6 as isize)).mv.mv[0] = cand_mv;
            }
            if *diff_count.offset(1) < 2 {
                if sign1 ^ *sign_bias.offset((cand_ref - 1) as isize) as i32 != 0 {
                    cand_mv.c2rust_unnamed.y = -(cand_mv.c2rust_unnamed.y as i32) as i16;
                    cand_mv.c2rust_unnamed.x = -(cand_mv.c2rust_unnamed.x as i32) as i16;
                }
                let fresh7 = &raw mut *diff_count.offset(1);
                let fresh8 = *fresh7;
                *fresh7 = *fresh7 + 1;
                (*diff.offset(fresh8 as isize)).mv.mv[1] = cand_mv;
            }
        } else if cand_ref == ref_0.ref_0[1] as i32 {
            if *same_count.offset(1) < 2 {
                let fresh9 = &raw mut *same_count.offset(1);
                let fresh10 = *fresh9;
                *fresh9 = *fresh9 + 1;
                (*same.offset(fresh10 as isize)).mv.mv[1] = cand_mv;
            }
            if *diff_count.offset(0) < 2 {
                if sign0 ^ *sign_bias.offset((cand_ref - 1) as isize) as i32 != 0 {
                    cand_mv.c2rust_unnamed.y = -(cand_mv.c2rust_unnamed.y as i32) as i16;
                    cand_mv.c2rust_unnamed.x = -(cand_mv.c2rust_unnamed.x as i32) as i16;
                }
                let fresh11 = &raw mut *diff_count.offset(0);
                let fresh12 = *fresh11;
                *fresh11 = *fresh11 + 1;
                (*diff.offset(fresh12 as isize)).mv.mv[0] = cand_mv;
            }
        } else {
            let mut i_cand_mv: mv = mv {
                c2rust_unnamed: {
                    let mut init = mv_yx {
                        y: -(cand_mv.c2rust_unnamed.y as i32) as i16,
                        x: -(cand_mv.c2rust_unnamed.x as i32) as i16,
                    };
                    init
                },
            };
            if *diff_count.offset(0) < 2 {
                let fresh13 = &raw mut *diff_count.offset(0);
                let fresh14 = *fresh13;
                *fresh13 = *fresh13 + 1;
                (*diff.offset(fresh14 as isize)).mv.mv[0] =
                    if sign0 ^ *sign_bias.offset((cand_ref - 1) as isize) as i32 != 0 {
                        i_cand_mv
                    } else {
                        cand_mv
                    };
            }
            if *diff_count.offset(1) < 2 {
                let fresh15 = &raw mut *diff_count.offset(1);
                let fresh16 = *fresh15;
                *fresh15 = *fresh15 + 1;
                (*diff.offset(fresh16 as isize)).mv.mv[1] =
                    if sign1 ^ *sign_bias.offset((cand_ref - 1) as isize) as i32 != 0 {
                        i_cand_mv
                    } else {
                        cand_mv
                    };
            }
        }
        n += 1;
    }
}
unsafe extern "C" fn add_single_extended_candidate(
    mut mvstack: *mut refmvs_candidate,
    cnt: *mut i32,
    cand_b: *const refmvs_block,
    sign: i32,
    sign_bias: *const u8,
) {
    let mut n: i32 = 0;
    while n < 2 {
        let cand_ref: i32 = (*cand_b).ref_0.ref_0[n as usize] as i32;
        if cand_ref <= 0 {
            break;
        }
        let mut cand_mv: mv = (*cand_b).mv.mv[n as usize];
        if sign ^ *sign_bias.offset((cand_ref - 1) as isize) as i32 != 0 {
            cand_mv.c2rust_unnamed.y = -(cand_mv.c2rust_unnamed.y as i32) as i16;
            cand_mv.c2rust_unnamed.x = -(cand_mv.c2rust_unnamed.x as i32) as i16;
        }
        let mut m: i32 = 0;
        let last: i32 = *cnt;
        m = 0;
        while m < last {
            if cand_mv.n == (*mvstack.offset(m as isize)).mv.mv[0].n {
                break;
            }
            m += 1;
        }
        if m == last {
            (*mvstack.offset(m as isize)).mv.mv[0] = cand_mv;
            (*mvstack.offset(m as isize)).weight = 2;
            *cnt = last + 1;
        }
        n += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_refmvs_find")]
pub unsafe extern "C" fn dav1d_refmvs_find(
    rt: *const refmvs_tile,
    mut mvstack: *mut refmvs_candidate,
    cnt: *mut i32,
    ctx: *mut i32,
    ref_0: refmvs_refpair,
    bs: BlockSize,
    edge_flags: EdgeFlags,
    by4: i32,
    bx4: i32,
) {
    let rf: *const refmvs_frame = (*rt).rf;
    let b_dim: *const u8 = (dav1d_block_dimensions[bs as usize]).as_ptr();
    let bw4: i32 = *b_dim.offset(0) as i32;
    let w4: i32 = imin(imin(bw4, 16), (*rt).tile_col.end - bx4) as i32;
    let bh4: i32 = *b_dim.offset(1) as i32;
    let h4: i32 = imin(imin(bh4, 16), (*rt).tile_row.end - by4) as i32;
    let mut gmv: [mv; 2] = [mv {
        c2rust_unnamed: mv_yx { y: 0, x: 0 },
    }; 2];
    let mut tgmv: [mv; 2] = [mv {
        c2rust_unnamed: mv_yx { y: 0, x: 0 },
    }; 2];
    *cnt = 0;
    if !(ref_0.ref_0[0] as i32 >= 0
        && ref_0.ref_0[0] as i32 <= 8
        && ref_0.ref_0[1] as i32 >= -1
        && ref_0.ref_0[1] as i32 <= 8) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_refmvs_find\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            363,
            b"ref.ref[0] >= 0 && ref.ref[0] <= 8 && ref.ref[1] >= -1 && ref.ref[1] <= 8\0"
                as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if ref_0.ref_0[0] as i32 > 0 {
        tgmv[0] = get_gmv_2d(
            &*((*(*rf).frm_hdr).gmv)
                .as_ptr()
                .offset((*(ref_0.ref_0).as_ptr().offset(0) as i32 - 1) as isize),
            bx4,
            by4,
            bw4,
            bh4,
            (*rf).frm_hdr,
        );
        gmv[0] = if (*(*rf).frm_hdr).gmv[(ref_0.ref_0[0] as i32 - 1) as usize].type_0 as u32
            > DAV1D_WM_TYPE_TRANSLATION as i32 as u32
        {
            tgmv[0]
        } else {
            mv { n: INVALID_MV }
        };
    } else {
        tgmv[0] = mv { n: 0 as u32 };
        gmv[0] = mv { n: INVALID_MV };
    }
    if ref_0.ref_0[1] as i32 > 0 {
        tgmv[1] = get_gmv_2d(
            &*((*(*rf).frm_hdr).gmv)
                .as_ptr()
                .offset((*(ref_0.ref_0).as_ptr().offset(1) as i32 - 1) as isize),
            bx4,
            by4,
            bw4,
            bh4,
            (*rf).frm_hdr,
        );
        gmv[1] = if (*(*rf).frm_hdr).gmv[(ref_0.ref_0[1] as i32 - 1) as usize].type_0 as u32
            > DAV1D_WM_TYPE_TRANSLATION as i32 as u32
        {
            tgmv[1]
        } else {
            mv { n: INVALID_MV }
        };
    }
    let mut have_newmv: i32 = 0;
    let mut have_col_mvs: i32 = 0;
    let mut have_row_mvs: i32 = 0;
    let mut max_rows: u32 = 0 as u32;
    let mut n_rows: u32 = !(0) as u32;
    let mut b_top: *const refmvs_block = 0 as *const refmvs_block;
    if by4 > (*rt).tile_row.start {
        max_rows = imin(by4 - (*rt).tile_row.start + 1 >> 1, 2 + (bh4 > 1) as i32) as u32;
        b_top = &raw mut *(*((*rt).r).as_ptr().offset(((by4 & 31) - 1 + 5) as isize))
            .offset(bx4 as isize) as *mut refmvs_block;
        n_rows = scan_row(
            mvstack as *mut refmvs_candidate,
            cnt,
            ref_0,
            gmv.as_mut_ptr() as *const mv,
            b_top,
            bw4,
            w4,
            max_rows as i32,
            if bw4 >= 16 { 4 } else { 1 },
            &raw mut have_newmv,
            &raw mut have_row_mvs,
        ) as u32;
    }
    let mut max_cols: u32 = 0 as u32;
    let mut n_cols: u32 = !(0 as u32);
    let mut b_left: *const *mut refmvs_block = 0 as *const *mut refmvs_block;
    if bx4 > (*rt).tile_col.start {
        max_cols = imin(bx4 - (*rt).tile_col.start + 1 >> 1, 2 + (bw4 > 1) as i32) as u32;
        b_left = &*((*rt).r).as_ptr().offset(((by4 & 31) + 5) as isize) as *const *mut refmvs_block;
        n_cols = scan_col(
            mvstack as *mut refmvs_candidate,
            cnt,
            ref_0,
            gmv.as_mut_ptr() as *const mv,
            b_left,
            bh4,
            h4,
            bx4 - 1,
            max_cols as i32,
            if bh4 >= 16 { 4 } else { 1 },
            &raw mut have_newmv,
            &raw mut have_col_mvs,
        ) as u32;
    }
    if n_rows != !(0 as u32)
        && edge_flags as u32 & EDGE_I444_TOP_HAS_RIGHT as i32 as u32 != 0
        && imax(bw4, bh4) <= 16
        && bw4 + bx4 < (*rt).tile_col.end
    {
        add_spatial_candidate(
            mvstack as *mut refmvs_candidate,
            cnt,
            4,
            &*b_top.offset(bw4 as isize),
            ref_0,
            gmv.as_mut_ptr() as *const mv,
            &raw mut have_newmv,
            &raw mut have_row_mvs,
        );
    }
    let nearest_match: i32 = have_col_mvs + have_row_mvs;
    let nearest_cnt: i32 = *cnt;
    let mut n: i32 = 0;
    while n < nearest_cnt {
        (*mvstack.offset(n as isize)).weight += 640;
        n += 1;
    }
    let mut globalmv_ctx: i32 = (*(*rf).frm_hdr).use_ref_frame_mvs as i32;
    if (*rf).use_ref_frame_mvs != 0 {
        let stride: isize = (*rf).rp_stride;
        let by8: i32 = by4 >> 1;
        let bx8: i32 = bx4 >> 1;
        let rbi: *const refmvs_temporal_block = &raw mut *((*rt).rp_proj)
            .offset(((by8 & 15) as isize * stride + bx8 as isize) as isize)
            as *mut refmvs_temporal_block;
        let mut rb: *const refmvs_temporal_block = rbi;
        let step_h: i32 = if bw4 >= 16 { 2 } else { 1 };
        let step_v: i32 = if bh4 >= 16 { 2 } else { 1 };
        let w8: i32 = imin(w4 + 1 >> 1, 8) as i32;
        let h8: i32 = imin(h4 + 1 >> 1, 8) as i32;
        let mut y: i32 = 0;
        while y < h8 {
            let mut x: i32 = 0;
            while x < w8 {
                add_temporal_candidate(
                    rf,
                    mvstack as *mut refmvs_candidate,
                    cnt,
                    &*rb.offset(x as isize),
                    ref_0,
                    if x | y == 0 {
                        &raw mut globalmv_ctx
                    } else {
                        0 as *mut i32
                    },
                    tgmv.as_mut_ptr() as *const mv,
                );
                x += step_h;
            }
            rb = rb.offset((stride * step_v as isize) as isize);
            y += step_v;
        }
        if imin(bw4, bh4) >= 2 && imax(bw4, bh4) < 16 {
            let bh8: i32 = bh4 >> 1;
            let bw8: i32 = bw4 >> 1;
            rb = &*rbi.offset((bh8 as isize * stride) as isize) as *const refmvs_temporal_block;
            let has_bottom: i32 =
                (by8 + bh8 < imin((*rt).tile_row.end >> 1, (by8 & !(7)) + 8)) as i32;
            if has_bottom != 0 && bx8 - 1 >= imax((*rt).tile_col.start >> 1, bx8 & !(7)) {
                add_temporal_candidate(
                    rf,
                    mvstack as *mut refmvs_candidate,
                    cnt,
                    &*rb.offset(-1 as isize),
                    ref_0,
                    0 as *mut i32,
                    0 as *const mv,
                );
            }
            if bx8 + bw8 < imin((*rt).tile_col.end >> 1, (bx8 & !(7)) + 8) {
                if has_bottom != 0 {
                    add_temporal_candidate(
                        rf,
                        mvstack as *mut refmvs_candidate,
                        cnt,
                        &*rb.offset(bw8 as isize),
                        ref_0,
                        0 as *mut i32,
                        0 as *const mv,
                    );
                }
                if (by8 + bh8 - 1) < imin((*rt).tile_row.end >> 1, (by8 & !(7)) + 8) {
                    add_temporal_candidate(
                        rf,
                        mvstack as *mut refmvs_candidate,
                        cnt,
                        &*rb.offset((bw8 as isize - stride) as isize),
                        ref_0,
                        0 as *mut i32,
                        0 as *const mv,
                    );
                }
            }
        }
    }
    if !(*cnt <= 8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_refmvs_find\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            453,
            b"*cnt <= 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut have_dummy_newmv_match: i32 = 0;
    if n_rows | n_cols != !(0 as u32) {
        add_spatial_candidate(
            mvstack as *mut refmvs_candidate,
            cnt,
            4,
            &*b_top.offset(-1 as isize),
            ref_0,
            gmv.as_mut_ptr() as *const mv,
            &raw mut have_dummy_newmv_match,
            &raw mut have_row_mvs,
        );
    }
    let mut n_0: i32 = 2;
    while n_0 <= 3 {
        if n_0 as u32 > n_rows && n_0 as u32 <= max_rows {
            n_rows = n_rows.wrapping_add(scan_row(
                mvstack as *mut refmvs_candidate,
                cnt,
                ref_0,
                gmv.as_mut_ptr() as *const mv,
                &raw mut *(*((*rt).r)
                    .as_ptr()
                    .offset((((by4 & 31) - 2 * n_0 + 1 | 1) + 5) as isize))
                .offset((bx4 | 1) as isize),
                bw4,
                w4,
                (1 as u32).wrapping_add(max_rows).wrapping_sub(n_0 as u32) as i32,
                if bw4 >= 16 { 4 } else { 2 },
                &raw mut have_dummy_newmv_match,
                &raw mut have_row_mvs,
            ) as u32);
        }
        if n_0 as u32 > n_cols && n_0 as u32 <= max_cols {
            n_cols = n_cols.wrapping_add(scan_col(
                mvstack as *mut refmvs_candidate,
                cnt,
                ref_0,
                gmv.as_mut_ptr() as *const mv,
                &*((*rt).r).as_ptr().offset(((by4 & 31 | 1) + 5) as isize),
                bh4,
                h4,
                bx4 - n_0 * 2 + 1 | 1,
                (1 as u32).wrapping_add(max_cols).wrapping_sub(n_0 as u32) as i32,
                if bh4 >= 16 { 4 } else { 2 },
                &raw mut have_dummy_newmv_match,
                &raw mut have_col_mvs,
            ) as u32);
        }
        n_0 += 1;
    }
    if !(*cnt <= 8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_refmvs_find\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            479,
            b"*cnt <= 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let ref_match_count: i32 = have_col_mvs + have_row_mvs;
    let mut refmv_ctx: i32 = 0;
    let mut newmv_ctx: i32 = 0;
    match nearest_match {
        0 => {
            refmv_ctx = imin(2, ref_match_count);
            newmv_ctx = (ref_match_count > 0) as i32;
        }
        1 => {
            refmv_ctx = imin(ref_match_count * 3, 4);
            newmv_ctx = 3 - have_newmv;
        }
        2 => {
            refmv_ctx = 5;
            newmv_ctx = 5 - have_newmv;
        }
        _ => {}
    }
    let mut len: i32 = nearest_cnt;
    while len != 0 {
        let mut last: i32 = 0;
        let mut n_1: i32 = 1;
        while n_1 < len {
            if (*mvstack.offset((n_1 - 1) as isize)).weight < (*mvstack.offset(n_1 as isize)).weight
            {
                let mut tmp: refmvs_candidate = *mvstack.offset((n_1 - 1) as isize);
                *mvstack.offset((n_1 - 1) as isize) = *mvstack.offset(n_1 as isize);
                *mvstack.offset(n_1 as isize) = tmp;
                last = n_1;
            }
            n_1 += 1;
        }
        len = last;
    }
    len = *cnt;
    while len > nearest_cnt {
        let mut last_0: i32 = nearest_cnt;
        let mut n_2: i32 = nearest_cnt + 1;
        while n_2 < len {
            if (*mvstack.offset((n_2 - 1) as isize)).weight < (*mvstack.offset(n_2 as isize)).weight
            {
                let mut tmp_0: refmvs_candidate = *mvstack.offset((n_2 - 1) as isize);
                *mvstack.offset((n_2 - 1) as isize) = *mvstack.offset(n_2 as isize);
                *mvstack.offset(n_2 as isize) = tmp_0;
                last_0 = n_2;
            }
            n_2 += 1;
        }
        len = last_0;
    }
    if ref_0.ref_0[1] as i32 > 0 {
        if *cnt < 2 {
            let sign0: i32 = (*rf).sign_bias[(ref_0.ref_0[0] as i32 - 1) as usize] as i32;
            let sign1: i32 = (*rf).sign_bias[(ref_0.ref_0[1] as i32 - 1) as usize] as i32;
            let sz4: i32 = imin(w4, h4) as i32;
            let same: *mut refmvs_candidate =
                &raw mut *mvstack.offset(*cnt as isize) as *mut refmvs_candidate;
            let mut same_count: [i32; 4] = [0; 4];
            if n_rows != !(0 as u32) {
                let mut x_0: i32 = 0;
                while x_0 < sz4 {
                    let cand_b: *const refmvs_block =
                        &*b_top.offset(x_0 as isize) as *const refmvs_block;
                    add_compound_extended_candidate(
                        same,
                        same_count.as_mut_ptr(),
                        cand_b,
                        sign0,
                        sign1,
                        ref_0,
                        ((*rf).sign_bias).as_ptr(),
                    );
                    x_0 += dav1d_block_dimensions[(*cand_b).bs as usize][0] as i32;
                }
            }
            if n_cols != !(0 as u32) {
                let mut y_0: i32 = 0;
                while y_0 < sz4 {
                    let cand_b_0: *const refmvs_block = &raw mut *(*b_left.offset(y_0 as isize))
                        .offset((bx4 - 1) as isize)
                        as *mut refmvs_block;
                    add_compound_extended_candidate(
                        same,
                        same_count.as_mut_ptr(),
                        cand_b_0,
                        sign0,
                        sign1,
                        ref_0,
                        ((*rf).sign_bias).as_ptr(),
                    );
                    y_0 += dav1d_block_dimensions[(*cand_b_0).bs as usize][1] as i32;
                }
            }
            let diff: *mut refmvs_candidate = &raw mut *same.offset(2) as *mut refmvs_candidate;
            let diff_count: *const i32 = &raw mut *same_count.as_mut_ptr().offset(2) as *mut i32;
            let mut current_block_109: u64;
            let mut n_3: i32 = 0;
            while n_3 < 2 {
                let mut m: i32 = same_count[n_3 as usize];
                if !(m >= 2) {
                    let l: i32 = *diff_count.offset(n_3 as isize);
                    if l != 0 {
                        (*same.offset(m as isize)).mv.mv[n_3 as usize] =
                            (*diff.offset(0)).mv.mv[n_3 as usize];
                        m += 1;
                        if m == 2 {
                            current_block_109 = 0;
                        } else if l == 2 {
                            (*same.offset(1)).mv.mv[n_3 as usize] =
                                (*diff.offset(1)).mv.mv[n_3 as usize];
                            current_block_109 = 0;
                        } else {
                            current_block_109 = 1;
                        }
                    } else {
                        current_block_109 = 1;
                    }
                    match current_block_109 {
                        0 => {}
                        _ => loop {
                            (*same.offset(m as isize)).mv.mv[n_3 as usize] = tgmv[n_3 as usize];
                            m += 1;
                            if !(m < 2) {
                                break;
                            }
                        },
                    }
                }
                n_3 += 1;
            }
            let mut n_4: i32 = *cnt;
            if n_4 == 1 && (*mvstack.offset(0)).mv.n == (*same.offset(0)).mv.n {
                (*mvstack.offset(1)).mv = (*mvstack.offset(2)).mv;
            }
            loop {
                (*mvstack.offset(n_4 as isize)).weight = 2;
                n_4 += 1;
                if !(n_4 < 2) {
                    break;
                }
            }
            *cnt = 2;
        }
        let left: i32 = -(bx4 + bw4 + 4) * 4 * 8;
        let right: i32 = ((*rf).iw4 - bx4 + 4) * 4 * 8;
        let top: i32 = -(by4 + bh4 + 4) * 4 * 8;
        let bottom: i32 = ((*rf).ih4 - by4 + 4) * 4 * 8;
        let n_refmvs: i32 = *cnt;
        let mut n_5: i32 = 0;
        loop {
            (*mvstack.offset(n_5 as isize)).mv.mv[0].c2rust_unnamed.x = iclip(
                (*mvstack.offset(n_5 as isize)).mv.mv[0].c2rust_unnamed.x as i32,
                left,
                right,
            ) as i16;
            (*mvstack.offset(n_5 as isize)).mv.mv[0].c2rust_unnamed.y = iclip(
                (*mvstack.offset(n_5 as isize)).mv.mv[0].c2rust_unnamed.y as i32,
                top,
                bottom,
            ) as i16;
            (*mvstack.offset(n_5 as isize)).mv.mv[1].c2rust_unnamed.x = iclip(
                (*mvstack.offset(n_5 as isize)).mv.mv[1].c2rust_unnamed.x as i32,
                left,
                right,
            ) as i16;
            (*mvstack.offset(n_5 as isize)).mv.mv[1].c2rust_unnamed.y = iclip(
                (*mvstack.offset(n_5 as isize)).mv.mv[1].c2rust_unnamed.y as i32,
                top,
                bottom,
            ) as i16;
            n_5 += 1;
            if !(n_5 < n_refmvs) {
                break;
            }
        }
        match refmv_ctx >> 1 {
            0 => {
                *ctx = imin(newmv_ctx, 1);
            }
            1 => {
                *ctx = 1 + imin(newmv_ctx, 3);
            }
            2 => {
                *ctx = iclip(3 + newmv_ctx, 4, 7);
            }
            _ => {}
        }
        return;
    } else if *cnt < 2 && ref_0.ref_0[0] as i32 > 0 {
        let sign: i32 = (*rf).sign_bias[(ref_0.ref_0[0] as i32 - 1) as usize] as i32;
        let sz4_0: i32 = imin(w4, h4) as i32;
        if n_rows != !(0 as u32) {
            let mut x_1: i32 = 0;
            while x_1 < sz4_0 && *cnt < 2 {
                let cand_b_1: *const refmvs_block =
                    &*b_top.offset(x_1 as isize) as *const refmvs_block;
                add_single_extended_candidate(
                    mvstack,
                    cnt,
                    cand_b_1,
                    sign,
                    ((*rf).sign_bias).as_ptr(),
                );
                x_1 += dav1d_block_dimensions[(*cand_b_1).bs as usize][0] as i32;
            }
        }
        if n_cols != !(0 as u32) {
            let mut y_1: i32 = 0;
            while y_1 < sz4_0 && *cnt < 2 {
                let cand_b_2: *const refmvs_block = &raw mut *(*b_left.offset(y_1 as isize))
                    .offset((bx4 - 1) as isize)
                    as *mut refmvs_block;
                add_single_extended_candidate(
                    mvstack,
                    cnt,
                    cand_b_2,
                    sign,
                    ((*rf).sign_bias).as_ptr(),
                );
                y_1 += dav1d_block_dimensions[(*cand_b_2).bs as usize][1] as i32;
            }
        }
    }
    if !(*cnt <= 8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"dav1d_refmvs_find\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            630,
            b"*cnt <= 8\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut n_refmvs_0: i32 = *cnt;
    if n_refmvs_0 != 0 {
        let left_0: i32 = -(bx4 + bw4 + 4) * 4 * 8;
        let right_0: i32 = ((*rf).iw4 - bx4 + 4) * 4 * 8;
        let top_0: i32 = -(by4 + bh4 + 4) * 4 * 8;
        let bottom_0: i32 = ((*rf).ih4 - by4 + 4) * 4 * 8;
        let mut n_6: i32 = 0;
        loop {
            (*mvstack.offset(n_6 as isize)).mv.mv[0].c2rust_unnamed.x = iclip(
                (*mvstack.offset(n_6 as isize)).mv.mv[0].c2rust_unnamed.x as i32,
                left_0,
                right_0,
            ) as i16;
            (*mvstack.offset(n_6 as isize)).mv.mv[0].c2rust_unnamed.y = iclip(
                (*mvstack.offset(n_6 as isize)).mv.mv[0].c2rust_unnamed.y as i32,
                top_0,
                bottom_0,
            ) as i16;
            n_6 += 1;
            if !(n_6 < n_refmvs_0) {
                break;
            }
        }
    }
    let mut n_7: i32 = *cnt;
    while n_7 < 2 {
        (*mvstack.offset(n_7 as isize)).mv.mv[0] = tgmv[0];
        n_7 += 1;
    }
    *ctx = refmv_ctx << 4 | globalmv_ctx << 3 | newmv_ctx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_refmvs_tile_sbrow_init"
)]
pub unsafe extern "C" fn dav1d_refmvs_tile_sbrow_init(
    rt: *mut refmvs_tile,
    rf: *const refmvs_frame,
    tile_col_start4: i32,
    tile_col_end4: i32,
    tile_row_start4: i32,
    tile_row_end4: i32,
    sby: i32,
    mut tile_row_idx: i32,
    pass: i32,
) {
    if (*rf).n_tile_threads == 1 {
        tile_row_idx = 0;
    }
    (*rt).rp_proj = &raw mut *((*rf).rp_proj)
        .offset((16 as isize * (*rf).rp_stride * tile_row_idx as isize) as isize)
        as *mut refmvs_temporal_block;
    let r_stride: isize = (*rf).rp_stride * 2 as isize;
    let pass_off: isize = (if (*rf).n_frame_threads > 1 && pass == 2 {
        35 * 2 * (*rf).n_blocks
    } else {
        0
    }) as isize;
    let mut r: *mut refmvs_block = &raw mut *((*rf).r)
        .offset((35 as isize * r_stride * tile_row_idx as isize + pass_off) as isize)
        as *mut refmvs_block;
    let sbsz: i32 = (*rf).sbsz;
    let off: i32 = sbsz * sby & 16;
    let mut i: i32 = 0;
    while i < sbsz {
        (*rt).r[(off + 5 + i) as usize] = r;
        i += 1;
        r = r.offset(r_stride as isize);
    }
    (*rt).r[(off + 0) as usize] = r;
    r = r.offset(r_stride as isize);
    (*rt).r[(off + 1) as usize] = 0 as *mut refmvs_block;
    (*rt).r[(off + 2) as usize] = r;
    r = r.offset(r_stride as isize);
    (*rt).r[(off + 3) as usize] = 0 as *mut refmvs_block;
    (*rt).r[(off + 4) as usize] = r;
    if sby & 1 != 0 {
        let tmp: *mut core::ffi::c_void = (*rt).r[(off + 0) as usize] as *mut core::ffi::c_void;
        (*rt).r[(off + 0) as usize] = (*rt).r[(off + sbsz + 0) as usize];
        (*rt).r[(off + sbsz + 0) as usize] = tmp as *mut refmvs_block;
        let tmp_0: *mut core::ffi::c_void = (*rt).r[(off + 2) as usize] as *mut core::ffi::c_void;
        (*rt).r[(off + 2) as usize] = (*rt).r[(off + sbsz + 2) as usize];
        (*rt).r[(off + sbsz + 2) as usize] = tmp_0 as *mut refmvs_block;
        let tmp_1: *mut core::ffi::c_void = (*rt).r[(off + 4) as usize] as *mut core::ffi::c_void;
        (*rt).r[(off + 4) as usize] = (*rt).r[(off + sbsz + 4) as usize];
        (*rt).r[(off + sbsz + 4) as usize] = tmp_1 as *mut refmvs_block;
    }
    (*rt).rf = rf;
    (*rt).tile_row.start = tile_row_start4;
    (*rt).tile_row.end = imin(tile_row_end4, (*rf).ih4);
    (*rt).tile_col.start = tile_col_start4;
    (*rt).tile_col.end = imin(tile_col_end4, (*rf).iw4);
}
unsafe extern "C" fn load_tmvs_c(
    rf: *const refmvs_frame,
    mut tile_row_idx: i32,
    col_start8: i32,
    col_end8: i32,
    row_start8: i32,
    mut row_end8: i32,
) {
    if (*rf).n_tile_threads == 1 {
        tile_row_idx = 0;
    }
    if !(row_start8 >= 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"load_tmvs_c\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            695,
            b"row_start8 >= 0\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((row_end8 - row_start8) as u32 <= 16 as u32) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(*b"load_tmvs_c\0"))
                .as_ptr(),
            b"refmvs.c\0" as *const u8 as *const core::ffi::c_char,
            696,
            b"(unsigned) (row_end8 - row_start8) <= 16U\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    row_end8 = imin(row_end8, (*rf).ih8);
    let col_start8i: i32 = imax(col_start8 - 8, 0) as i32;
    let col_end8i: i32 = imin(col_end8 + 8, (*rf).iw8) as i32;
    let stride: isize = (*rf).rp_stride;
    let mut rp_proj: *mut refmvs_temporal_block = &raw mut *((*rf).rp_proj).offset(
        (16 as isize * stride * tile_row_idx as isize + (row_start8 & 15) as isize * stride)
            as isize,
    ) as *mut refmvs_temporal_block;
    let mut y: i32 = row_start8;
    while y < row_end8 {
        let mut x: i32 = col_start8;
        while x < col_end8 {
            (*rp_proj.offset(x as isize)).mv.n = INVALID_MV as u32;
            x += 1;
        }
        rp_proj = rp_proj.offset(stride as isize);
        y += 1;
    }
    rp_proj = &raw mut *((*rf).rp_proj)
        .offset((16 as isize * stride * tile_row_idx as isize) as isize)
        as *mut refmvs_temporal_block;
    let mut n: i32 = 0;
    while n < (*rf).n_mfmvs {
        let ref2cur: i32 = (*rf).mfmv_ref2cur[n as usize] as i32;
        if !(ref2cur == INVALID_REF2CUR) {
            let ref_0: i32 = (*rf).mfmv_ref[n as usize] as i32;
            let ref_sign: i32 = ref_0 - 4;
            let mut r: *const refmvs_temporal_block = &raw mut *(*((*rf).rp_ref)
                .offset(ref_0 as isize))
            .offset((row_start8 as isize * stride) as isize)
                as *mut refmvs_temporal_block;
            let mut y_0: i32 = row_start8;
            while y_0 < row_end8 {
                let y_sb_align: i32 = y_0 & !(7);
                let y_proj_start: i32 = imax(y_sb_align, row_start8) as i32;
                let y_proj_end: i32 = imin(y_sb_align + 8, row_end8) as i32;
                let mut x_0: i32 = col_start8i;
                while x_0 < col_end8i {
                    let mut rb: *const refmvs_temporal_block =
                        &*r.offset(x_0 as isize) as *const refmvs_temporal_block;
                    let b_ref: i32 = (*rb).ref_0 as i32;
                    if !(b_ref == 0) {
                        let ref2ref: i32 =
                            (*rf).mfmv_ref2ref[n as usize][(b_ref - 1) as usize] as i32;
                        if !(ref2ref == 0) {
                            let b_mv: mv = (*rb).mv;
                            let offset: mv = mv_projection(b_mv as mv, ref2cur, ref2ref) as mv;
                            let mut pos_x: i32 = x_0
                                + apply_sign(
                                    abs(offset.c2rust_unnamed.x as i32) >> 6,
                                    offset.c2rust_unnamed.x as i32 ^ ref_sign,
                                );
                            let pos_y: i32 = y_0
                                + apply_sign(
                                    abs(offset.c2rust_unnamed.y as i32) >> 6,
                                    offset.c2rust_unnamed.y as i32 ^ ref_sign,
                                ) as i32;
                            if pos_y >= y_proj_start && pos_y < y_proj_end {
                                let pos: isize = (pos_y & 15) as isize * stride;
                                loop {
                                    let x_sb_align: i32 = x_0 & !(7);
                                    if pos_x >= imax(x_sb_align - 8, col_start8)
                                        && pos_x < imin(x_sb_align + 16, col_end8)
                                    {
                                        (*rp_proj.offset((pos + pos_x as isize) as isize)).mv =
                                            (*rb).mv;
                                        (*rp_proj.offset((pos + pos_x as isize) as isize)).ref_0 =
                                            ref2ref as u8;
                                    }
                                    x_0 += 1;
                                    if x_0 >= col_end8i {
                                        break;
                                    }
                                    rb = rb.offset(1);
                                    if (*rb).ref_0 as i32 != b_ref || (*rb).mv.n != b_mv.n {
                                        break;
                                    }
                                    pos_x += 1;
                                }
                            } else {
                                loop {
                                    x_0 += 1;
                                    if x_0 >= col_end8i {
                                        break;
                                    }
                                    rb = rb.offset(1);
                                    if (*rb).ref_0 as i32 != b_ref || (*rb).mv.n != b_mv.n {
                                        break;
                                    }
                                }
                            }
                            x_0 -= 1;
                        }
                    }
                    x_0 += 1;
                }
                r = r.offset(stride as isize);
                y_0 += 1;
            }
        }
        n += 1;
    }
}
unsafe extern "C" fn save_tmvs_c(
    mut rp: *mut refmvs_temporal_block,
    stride: isize,
    rr: *const *mut refmvs_block,
    ref_sign: *const u8,
    col_end8: i32,
    row_end8: i32,
    col_start8: i32,
    row_start8: i32,
) {
    let mut y: i32 = row_start8;
    while y < row_end8 {
        let b: *const refmvs_block = *rr.offset(((y & 15) * 2) as isize);
        let mut x: i32 = col_start8;
        while x < col_end8 {
            let cand_b: *const refmvs_block =
                &*b.offset((x * 2 + 1) as isize) as *const refmvs_block;
            let bw8: i32 = dav1d_block_dimensions[(*cand_b).bs as usize][0] as i32 + 1 >> 1;
            if (*cand_b).ref_0.ref_0[1] as i32 > 0
                && *ref_sign.offset(((*cand_b).ref_0.ref_0[1] as i32 - 1) as isize) as i32 != 0
                && abs((*cand_b).mv.mv[1].c2rust_unnamed.y as i32)
                    | abs((*cand_b).mv.mv[1].c2rust_unnamed.x as i32)
                    < 4096
            {
                let tmv: refmvs_temporal_block = {
                    let mut init = refmvs_temporal_block {
                        mv: (*cand_b).mv.mv[1],
                        ref_0: (*cand_b).ref_0.ref_0[1] as u8,
                    };
                    init
                };
                let mut n: i32 = 0;
                while n < bw8 {
                    *rp.offset(x as isize) = tmv;
                    n += 1;
                    x += 1;
                }
            } else if (*cand_b).ref_0.ref_0[0] as i32 > 0
                && *ref_sign.offset(((*cand_b).ref_0.ref_0[0] as i32 - 1) as isize) as i32 != 0
                && abs((*cand_b).mv.mv[0].c2rust_unnamed.y as i32)
                    | abs((*cand_b).mv.mv[0].c2rust_unnamed.x as i32)
                    < 4096
            {
                let tmv_0: refmvs_temporal_block = {
                    let mut init = refmvs_temporal_block {
                        mv: (*cand_b).mv.mv[0],
                        ref_0: (*cand_b).ref_0.ref_0[0] as u8,
                    };
                    init
                };
                let mut n_0: i32 = 0;
                while n_0 < bw8 {
                    *rp.offset(x as isize) = tmv_0;
                    n_0 += 1;
                    x += 1;
                }
            } else {
                let tmv_1: refmvs_temporal_block = {
                    let mut init = refmvs_temporal_block {
                        mv: mv { n: 0 as u32 },
                        ref_0: 0 as u8,
                    };
                    init
                };
                let mut n_1: i32 = 0;
                while n_1 < bw8 {
                    *rp.offset(x as isize) = tmv_1;
                    n_1 += 1;
                    x += 1;
                }
            }
        }
        rp = rp.offset(stride as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_refmvs_init_frame"
)]
pub unsafe extern "C" fn dav1d_refmvs_init_frame(
    rf: *mut refmvs_frame,
    seq_hdr: *const Dav1dSequenceHeader,
    frm_hdr: *const Dav1dFrameHeader,
    mut ref_poc: *const u8,
    rp: *mut refmvs_temporal_block,
    mut ref_ref_poc: *const [u8; 7],
    mut rp_ref: *const *mut refmvs_temporal_block,
    n_tile_threads: i32,
    n_frame_threads: i32,
) -> i32 {
    let rp_stride: i32 = ((*frm_hdr).width[0] + 127 & !(127)) >> 3;
    let n_tile_rows: i32 = if n_tile_threads > 1 {
        (*frm_hdr).tiling.rows as i32
    } else {
        1
    };
    let n_blocks: i32 = rp_stride * n_tile_rows;
    (*rf).sbsz = 16 << (*seq_hdr).sb128 as i32;
    (*rf).frm_hdr = frm_hdr;
    (*rf).iw8 = (*frm_hdr).width[0] + 7 >> 3;
    (*rf).ih8 = (*frm_hdr).height + 7 >> 3;
    (*rf).iw4 = (*rf).iw8 << 1;
    (*rf).ih4 = (*rf).ih8 << 1;
    (*rf).rp = rp;
    (*rf).rp_stride = rp_stride as isize;
    (*rf).n_tile_threads = n_tile_threads;
    (*rf).n_frame_threads = n_frame_threads;
    if n_blocks != (*rf).n_blocks {
        let r_sz: usize = (::core::mem::size_of::<refmvs_block>() as usize)
            .wrapping_mul(35 as usize)
            .wrapping_mul(2 as usize)
            .wrapping_mul(n_blocks as usize)
            .wrapping_mul((1 + (n_frame_threads > 1) as i32) as usize);
        let rp_proj_sz: usize = (::core::mem::size_of::<refmvs_temporal_block>() as usize)
            .wrapping_mul(16 as usize)
            .wrapping_mul(n_blocks as usize);
        dav1d_free_aligned_internal((*rf).r as *mut core::ffi::c_void);
        (*rf).r = dav1d_alloc_aligned_internal(r_sz.wrapping_add(rp_proj_sz), 64 as usize)
            as *mut refmvs_block;
        if ((*rf).r).is_null() {
            (*rf).n_blocks = 0;
            return -12;
        }
        (*rf).rp_proj =
            ((*rf).r as usize).wrapping_add(r_sz as usize) as *mut refmvs_temporal_block;
        (*rf).n_blocks = n_blocks;
    }
    let poc: i32 = (*frm_hdr).frame_offset as i32;
    let mut i: i32 = 0;
    while i < 7 {
        let poc_diff: i32 = get_poc_diff(
            (*seq_hdr).order_hint_n_bits as i32,
            *ref_poc.offset(i as isize) as i32,
            poc,
        ) as i32;
        (*rf).sign_bias[i as usize] = (poc_diff > 0) as i32 as u8;
        (*rf).mfmv_sign[i as usize] = (poc_diff < 0) as i32 as u8;
        (*rf).pocdiff[i as usize] = iclip(
            get_poc_diff(
                (*seq_hdr).order_hint_n_bits as i32,
                poc,
                *ref_poc.offset(i as isize) as i32,
            ),
            -31,
            31,
        ) as i8;
        i += 1;
    }
    (*rf).n_mfmvs = 0;
    (*rf).rp_ref = rp_ref as *const *mut refmvs_temporal_block;
    if (*frm_hdr).use_ref_frame_mvs as i32 != 0 && (*seq_hdr).order_hint_n_bits as i32 != 0 {
        let mut total: i32 = 2;
        if !(*rp_ref.offset(0)).is_null()
            && (*ref_ref_poc.offset(0))[6] as i32 != *ref_poc.offset(3) as i32
        {
            let fresh0 = (*rf).n_mfmvs;
            (*rf).n_mfmvs = (*rf).n_mfmvs + 1;
            (*rf).mfmv_ref[fresh0 as usize] = 0 as u8;
            total = 3;
        }
        if !(*rp_ref.offset(4)).is_null()
            && get_poc_diff(
                (*seq_hdr).order_hint_n_bits as i32,
                *ref_poc.offset(4) as i32,
                (*frm_hdr).frame_offset as i32,
            ) > 0
        {
            let fresh1 = (*rf).n_mfmvs;
            (*rf).n_mfmvs = (*rf).n_mfmvs + 1;
            (*rf).mfmv_ref[fresh1 as usize] = 4 as u8;
        }
        if !(*rp_ref.offset(5)).is_null()
            && get_poc_diff(
                (*seq_hdr).order_hint_n_bits as i32,
                *ref_poc.offset(5) as i32,
                (*frm_hdr).frame_offset as i32,
            ) > 0
        {
            let fresh2 = (*rf).n_mfmvs;
            (*rf).n_mfmvs = (*rf).n_mfmvs + 1;
            (*rf).mfmv_ref[fresh2 as usize] = 5 as u8;
        }
        if (*rf).n_mfmvs < total
            && !(*rp_ref.offset(6)).is_null()
            && get_poc_diff(
                (*seq_hdr).order_hint_n_bits as i32,
                *ref_poc.offset(6) as i32,
                (*frm_hdr).frame_offset as i32,
            ) > 0
        {
            let fresh3 = (*rf).n_mfmvs;
            (*rf).n_mfmvs = (*rf).n_mfmvs + 1;
            (*rf).mfmv_ref[fresh3 as usize] = 6 as u8;
        }
        if (*rf).n_mfmvs < total && !(*rp_ref.offset(1)).is_null() {
            let fresh4 = (*rf).n_mfmvs;
            (*rf).n_mfmvs = (*rf).n_mfmvs + 1;
            (*rf).mfmv_ref[fresh4 as usize] = 1 as u8;
        }
        let mut n: i32 = 0;
        while n < (*rf).n_mfmvs {
            let rpoc: i32 = *ref_poc.offset((*rf).mfmv_ref[n as usize] as isize) as i32;
            let diff1: i32 = get_poc_diff(
                (*seq_hdr).order_hint_n_bits as i32,
                rpoc,
                (*frm_hdr).frame_offset as i32,
            ) as i32;
            if abs(diff1) > 31 {
                (*rf).mfmv_ref2cur[n as usize] = INVALID_REF2CUR as i8;
            } else {
                (*rf).mfmv_ref2cur[n as usize] = (if ((*rf).mfmv_ref[n as usize] as i32) < 4 {
                    -diff1
                } else {
                    diff1
                }) as i8;
                let mut m: i32 = 0;
                while m < 7 {
                    let rrpoc: i32 = (*ref_ref_poc.offset((*rf).mfmv_ref[n as usize] as isize))
                        [m as usize] as i32;
                    let diff2: i32 =
                        get_poc_diff((*seq_hdr).order_hint_n_bits as i32, rpoc, rrpoc) as i32;
                    (*rf).mfmv_ref2ref[n as usize][m as usize] =
                        (if diff2 as u32 > 31 as u32 { 0 } else { diff2 }) as u8;
                    m += 1;
                }
            }
            n += 1;
        }
    }
    (*rf).use_ref_frame_mvs = ((*rf).n_mfmvs > 0) as i32;
    return 0;
}
unsafe extern "C" fn splat_mv_c(
    mut rr: *mut *mut refmvs_block,
    rmv: *const refmvs_block,
    bx4: i32,
    bw4: i32,
    mut bh4: i32,
) {
    loop {
        let fresh17 = rr;
        rr = rr.offset(1);
        let r: *mut refmvs_block = (*fresh17).offset(bx4 as isize);
        let mut x: i32 = 0;
        while x < bw4 {
            *r.offset(x as isize) = *rmv;
            x += 1;
        }
        bh4 -= 1;
        if !(bh4 != 0) {
            break;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_refmvs_dsp_init")]
#[cold]
pub unsafe extern "C" fn dav1d_refmvs_dsp_init(c: *mut Dav1dRefmvsDSPContext) {
    (*c).load_tmvs = Some(load_tmvs_c);
    (*c).save_tmvs = Some(save_tmvs_c);
    (*c).splat_mv = Some(splat_mv_c);
}
