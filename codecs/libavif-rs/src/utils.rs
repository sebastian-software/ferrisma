// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::mem::{avifAlloc, avifFree};
use crate::types::*;
use libc::{memcpy, memset};

extern "C" {
    fn fabs(_: f64) -> f64;
    fn floorf(_: f32) -> f32;
    fn floor(_: f64) -> f64;
    fn round(_: f64) -> f64;
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifArrayInternal {
    pub ptr: *mut u8,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[inline(always)]
unsafe extern "C" fn __inline_isnanf(mut __x: f32) -> i32 {
    (__x != __x) as i32
}
#[inline(always)]
unsafe extern "C" fn __inline_isnand(mut __x: f64) -> i32 {
    (__x != __x) as i32
}
#[inline(always)]
unsafe extern "C" fn __inline_isnanl(mut __x: f64) -> i32 {
    (__x != __x) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRoundf")]
pub unsafe extern "C" fn avifRoundf(v: f32) -> f32 {
    floorf(v + 0.5f32)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTONS")]
pub unsafe extern "C" fn avifHTONS(s: u16) -> u16 {
    let mut result: u16 = 0;
    let data: *mut u8 = &mut result as *mut u16 as *mut u8;
    *data = (s as i32 >> 8 & 0xff) as u8;
    *data.add(1) = ((s as i32) & 0xff) as u8;
    result
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOHS")]
pub unsafe extern "C" fn avifNTOHS(mut s: u16) -> u16 {
    let data: *const u8 = &mut s as *mut u16 as *const u8;
    ((*data.add(1) as i32) | (*data as i32) << 8) as u16
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCTOHS")]
pub unsafe extern "C" fn avifCTOHS(mut s: u16) -> u16 {
    let data: *const u8 = &mut s as *mut u16 as *const u8;
    ((*data as i32) | (*data.add(1) as i32) << 8) as u16
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTONL")]
pub unsafe extern "C" fn avifHTONL(l: u32) -> u32 {
    let mut result: u32 = 0;
    let data: *mut u8 = &mut result as *mut u32 as *mut u8;
    *data = (l >> 24 & 0xff) as u8;
    *data.add(1) = (l >> 16 & 0xff) as u8;
    *data.add(2) = (l >> 8 & 0xff) as u8;
    *data.add(3) = (l & 0xff) as u8;
    result
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOHL")]
pub unsafe extern "C" fn avifNTOHL(mut l: u32) -> u32 {
    let data: *const u8 = &mut l as *mut u32 as *const u8;
    (*data.add(3) as u32)
        | (*data.add(2) as u32) << 8
        | (*data.add(1) as u32) << 16
        | (*data as u32) << 24
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCTOHL")]
pub unsafe extern "C" fn avifCTOHL(mut l: u32) -> u32 {
    let data: *const u8 = &mut l as *mut u32 as *const u8;
    (*data as u32)
        | (*data.add(1) as u32) << 8
        | (*data.add(2) as u32) << 16
        | (*data.add(3) as u32) << 24
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTON64")]
pub unsafe extern "C" fn avifHTON64(l: u64) -> u64 {
    let mut result: u64 = 0;
    let data: *mut u8 = &mut result as *mut u64 as *mut u8;
    *data = (l >> 56 & 0xff) as u8;
    *data.add(1) = (l >> 48 & 0xff) as u8;
    *data.add(2) = (l >> 40 & 0xff) as u8;
    *data.add(3) = (l >> 32 & 0xff) as u8;
    *data.add(4) = (l >> 24 & 0xff) as u8;
    *data.add(5) = (l >> 16 & 0xff) as u8;
    *data.add(6) = (l >> 8 & 0xff) as u8;
    *data.add(7) = (l & 0xff) as u8;
    result
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOH64")]
pub unsafe extern "C" fn avifNTOH64(mut l: u64) -> u64 {
    let data: *const u8 = &mut l as *mut u64 as *const u8;
    (*data.add(7) as u64)
        | (*data.add(6) as u64) << 8
        | (*data.add(5) as u64) << 16
        | (*data.add(4) as u64) << 24
        | (*data.add(3) as u64) << 32
        | (*data.add(2) as u64) << 40
        | (*data.add(1) as u64) << 48
        | (*data as u64) << 56
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayCreate")]
pub unsafe extern "C" fn avifArrayCreate(
    arrayStruct: *mut core::ffi::c_void,
    elementSize: u32,
    initialCapacity: u32,
) -> avifBool {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    (*arr).elementSize = if elementSize != 0 { elementSize } else { 1 };
    (*arr).count = 0;
    (*arr).capacity = initialCapacity;
    if (*arr).capacity as usize > usize::MAX.wrapping_div((*arr).elementSize as usize) {
        (*arr).ptr = core::ptr::null_mut();
        (*arr).capacity = 0;
        return AVIF_FALSE;
    }
    let byteCount: usize = ((*arr).elementSize as usize).wrapping_mul((*arr).capacity as usize);
    (*arr).ptr = avifAlloc(byteCount) as *mut u8;
    if (*arr).ptr.is_null() {
        (*arr).capacity = 0;
        return AVIF_FALSE;
    }
    memset((*arr).ptr as *mut core::ffi::c_void, 0, byteCount);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayPush")]
pub unsafe extern "C" fn avifArrayPush(
    arrayStruct: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    if (*arr).count == (*arr).capacity {
        let oldPtr: *mut u8 = (*arr).ptr;
        let oldByteCount: usize =
            ((*arr).elementSize as usize).wrapping_mul((*arr).capacity as usize);
        if oldByteCount > usize::MAX.wrapping_div(2) || (*arr).capacity > u32::MAX.wrapping_div(2) {
            return core::ptr::null_mut();
        }
        let newByteCount: usize = oldByteCount.wrapping_mul(2);
        let newPtr: *mut u8 = avifAlloc(newByteCount) as *mut u8;
        if newPtr.is_null() {
            return core::ptr::null_mut();
        }
        (*arr).ptr = newPtr;
        memset(
            (*arr).ptr.add(oldByteCount) as *mut core::ffi::c_void,
            0,
            oldByteCount,
        );
        memcpy(
            (*arr).ptr as *mut core::ffi::c_void,
            oldPtr as *const core::ffi::c_void,
            oldByteCount,
        );
        (*arr).capacity = (*arr).capacity.wrapping_mul(2);
        avifFree(oldPtr as *mut core::ffi::c_void);
    }
    (*arr).count = (*arr).count.wrapping_add(1);
    (*arr)
        .ptr
        .add(((*arr).count.wrapping_sub(1) as usize).wrapping_mul((*arr).elementSize as usize))
        as *mut core::ffi::c_void
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayPop")]
pub unsafe extern "C" fn avifArrayPop(arrayStruct: *mut core::ffi::c_void) {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    (*arr).count = (*arr).count.wrapping_sub(1);
    memset(
        (*arr)
            .ptr
            .add(((*arr).count as usize).wrapping_mul((*arr).elementSize as usize))
            as *mut core::ffi::c_void,
        0,
        (*arr).elementSize as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayDestroy")]
pub unsafe extern "C" fn avifArrayDestroy(arrayStruct: *mut core::ffi::c_void) {
    let arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    if !(*arr).ptr.is_null() {
        avifFree((*arr).ptr as *mut core::ffi::c_void);
        (*arr).ptr = core::ptr::null_mut();
    }
    memset(
        arr as *mut core::ffi::c_void,
        0,
        size_of::<avifArrayInternal>(),
    );
}
unsafe extern "C" fn calcGCD(mut a: i64, mut b: i64) -> i64 {
    if a < 0 {
        a *= -1_i64;
    }
    if b < 0 {
        b *= -1_i64;
    }
    while b != 0 {
        let r: i64 = a % b;
        a = b;
        b = r;
    }
    a
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionSimplify")]
pub unsafe extern "C" fn avifFractionSimplify(f: *mut avifFraction) {
    let gcd: i64 = calcGCD((*f).n as i64, (*f).d as i64);
    if gcd > 1 {
        (*f).n = ((*f).n as i64 / gcd) as i32;
        (*f).d = ((*f).d as i64 / gcd) as i32;
    }
}
unsafe extern "C" fn overflowsInt32(x: i64) -> avifBool {
    (x < i32::MIN as i64 || x > i32::MAX as i64) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionCD")]
pub unsafe extern "C" fn avifFractionCD(a: *mut avifFraction, b: *mut avifFraction) -> avifBool {
    avifFractionSimplify(a);
    avifFractionSimplify(b);
    if (*a).d != (*b).d {
        let ad: i64 = (*a).d as i64;
        let bd: i64 = (*b).d as i64;
        let anNew: i64 = (*a).n as i64 * bd;
        let adNew: i64 = (*a).d as i64 * bd;
        let bnNew: i64 = (*b).n as i64 * ad;
        let bdNew: i64 = (*b).d as i64 * ad;
        if overflowsInt32(anNew) != 0
            || overflowsInt32(adNew) != 0
            || overflowsInt32(bnNew) != 0
            || overflowsInt32(bdNew) != 0
        {
            return AVIF_FALSE;
        }
        (*a).n = anNew as i32;
        (*a).d = adNew as i32;
        (*b).n = bnNew as i32;
        (*b).d = bdNew as i32;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionAdd")]
pub unsafe extern "C" fn avifFractionAdd(
    mut a: avifFraction,
    mut b: avifFraction,
    result: *mut avifFraction,
) -> avifBool {
    if avifFractionCD(&mut a, &mut b) == 0 {
        return AVIF_FALSE;
    }
    let resultN: i64 = a.n as i64 + b.n as i64;
    if overflowsInt32(resultN) != 0 {
        return AVIF_FALSE;
    }
    (*result).n = resultN as i32;
    (*result).d = a.d;
    avifFractionSimplify(result);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionSub")]
pub unsafe extern "C" fn avifFractionSub(
    mut a: avifFraction,
    mut b: avifFraction,
    result: *mut avifFraction,
) -> avifBool {
    if avifFractionCD(&mut a, &mut b) == 0 {
        return AVIF_FALSE;
    }
    let resultN: i64 = a.n as i64 - b.n as i64;
    if overflowsInt32(resultN) != 0 {
        return AVIF_FALSE;
    }
    (*result).n = resultN as i32;
    (*result).d = a.d;
    avifFractionSimplify(result);
    AVIF_TRUE
}
unsafe extern "C" fn avifDoubleToUnsignedFractionImpl(
    v: f64,
    maxNumerator: u32,
    numerator: *mut u32,
    denominator: *mut u32,
) -> avifBool {
    if (if size_of::<f64>() == size_of::<f32>() {
        __inline_isnanf(v as f32)
    } else if size_of::<f64>() == size_of::<f64>() {
        __inline_isnand(v)
    } else {
        __inline_isnanl(v)
    }) != 0
        || v < 0.0
        || v > maxNumerator as f64
    {
        return AVIF_FALSE;
    }
    let maxD: u32 = if v <= 1.0 {
        u32::MAX
    } else {
        floor(maxNumerator as f64 / v) as u32
    };
    *denominator = 1;
    let mut previousD: u32 = 0;
    let mut currentV: f64 = v - floor(v);
    let mut iter: i32 = 0;
    let maxIter: i32 = 39;
    while iter < maxIter {
        let numeratorDouble: f64 = *denominator as f64 * v;
        *numerator = round(numeratorDouble) as u32;
        if fabs(numeratorDouble - *numerator as f64) == 0.0f64 {
            return AVIF_TRUE;
        }
        currentV = 1.0f64 / currentV;
        let newD: f64 = previousD as f64 + floor(currentV) * *denominator as f64;
        if newD > maxD as f64 {
            return AVIF_TRUE;
        }
        previousD = *denominator;
        *denominator = newD as u32;
        currentV -= floor(currentV);
        iter += 1;
    }
    *numerator = round(*denominator as f64 * v) as u32;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDoubleToSignedFraction"
)]
pub unsafe extern "C" fn avifDoubleToSignedFraction(
    v: f64,
    fraction: *mut avifSignedFraction,
) -> avifBool {
    let mut positive_numerator: u32 = 0;
    if avifDoubleToUnsignedFractionImpl(
        fabs(v),
        i32::MAX as u32,
        &mut positive_numerator,
        &mut (*fraction).d,
    ) == 0
    {
        return AVIF_FALSE;
    }
    (*fraction).n = positive_numerator as i32;
    if v < 0.0 {
        (*fraction).n = ((*fraction).n * -(1));
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDoubleToUnsignedFraction"
)]
pub unsafe extern "C" fn avifDoubleToUnsignedFraction(
    v: f64,
    fraction: *mut avifUnsignedFraction,
) -> avifBool {
    avifDoubleToUnsignedFractionImpl(v, u32::MAX, &mut (*fraction).n, &mut (*fraction).d)
}
