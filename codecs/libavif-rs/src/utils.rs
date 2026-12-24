// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/utils.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifAlloc")]
    fn avifAlloc(size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    fn fabs(_: f64) -> f64;
    fn floorf(_: f32) -> f32;
    fn floor(_: f64) -> f64;
    fn round(_: f64) -> f64;
    fn memcpy(
        __dst: *mut core::ffi::c_void,
        __src: *const core::ffi::c_void,
        __n: usize,
    ) -> *mut core::ffi::c_void;
    fn memset(
        __b: *mut core::ffi::c_void,
        __c: i32,
        __len: usize,
    ) -> *mut core::ffi::c_void;
}
pub type avifBool = i32;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifFraction {
    pub n: i32,
    pub d: i32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSignedFraction {
    pub n: i32,
    pub d: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifUnsignedFraction {
    pub n: u32,
    pub d: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifArrayInternal {
    pub ptr: *mut u8,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const INT32_MAX: i32 = 2147483647 as i32;
pub const INT32_MIN: i32 = -INT32_MAX - 1 as i32;
pub const UINT32_MAX: u32 = 4294967295 as u32;
pub const UINTPTR_MAX: usize = usize::MAX;
pub const SIZE_MAX: usize = UINTPTR_MAX;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
#[inline(always)]
unsafe extern "C" fn __inline_isnanf(mut __x: f32) -> i32 {
    return (__x != __x) as i32;
}
#[inline(always)]
unsafe extern "C" fn __inline_isnand(mut __x: f64) -> i32 {
    return (__x != __x) as i32;
}
#[inline(always)]
unsafe extern "C" fn __inline_isnanl(mut __x: f64) -> i32 {
    return (__x != __x) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRoundf")]
pub unsafe extern "C" fn avifRoundf(mut v: f32) -> f32 {
    return floorf(v + 0.5f32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTONS")]
pub unsafe extern "C" fn avifHTONS(mut s: u16) -> u16 {
    let mut result: u16 = 0 as u16;
    let mut data: *mut u8 = &mut result as *mut u16 as *mut u8;
    *data.offset(0 as i32 as isize) = (s as i32
        >> 8 as i32 & 0xff as i32) as u8;
    *data.offset(1 as i32 as isize) = (s as i32
        >> 0 as i32 & 0xff as i32) as u8;
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOHS")]
pub unsafe extern "C" fn avifNTOHS(mut s: u16) -> u16 {
    let mut data: *const u8 = &mut s as *mut u16 as *const u8;
    return ((*data.offset(1 as i32 as isize) as i32)
        << 0 as i32
        | (*data.offset(0 as i32 as isize) as i32)
            << 8 as i32) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCTOHS")]
pub unsafe extern "C" fn avifCTOHS(mut s: u16) -> u16 {
    let mut data: *const u8 = &mut s as *mut u16 as *const u8;
    return ((*data.offset(0 as i32 as isize) as i32)
        << 0 as i32
        | (*data.offset(1 as i32 as isize) as i32)
            << 8 as i32) as u16;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTONL")]
pub unsafe extern "C" fn avifHTONL(mut l: u32) -> u32 {
    let mut result: u32 = 0 as u32;
    let mut data: *mut u8 = &mut result as *mut u32 as *mut u8;
    *data.offset(0 as i32 as isize) = (l >> 24 as i32
        & 0xff as u32) as u8;
    *data.offset(1 as i32 as isize) = (l >> 16 as i32
        & 0xff as u32) as u8;
    *data.offset(2 as i32 as isize) = (l >> 8 as i32
        & 0xff as u32) as u8;
    *data.offset(3 as i32 as isize) = (l >> 0 as i32
        & 0xff as u32) as u8;
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOHL")]
pub unsafe extern "C" fn avifNTOHL(mut l: u32) -> u32 {
    let mut data: *const u8 = &mut l as *mut u32 as *const u8;
    return (*data.offset(3 as i32 as isize) as u32)
        << 0 as i32
        | (*data.offset(2 as i32 as isize) as u32)
            << 8 as i32
        | (*data.offset(1 as i32 as isize) as u32)
            << 16 as i32
        | (*data.offset(0 as i32 as isize) as u32)
            << 24 as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCTOHL")]
pub unsafe extern "C" fn avifCTOHL(mut l: u32) -> u32 {
    let mut data: *const u8 = &mut l as *mut u32 as *const u8;
    return (*data.offset(0 as i32 as isize) as u32)
        << 0 as i32
        | (*data.offset(1 as i32 as isize) as u32)
            << 8 as i32
        | (*data.offset(2 as i32 as isize) as u32)
            << 16 as i32
        | (*data.offset(3 as i32 as isize) as u32)
            << 24 as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTON64")]
pub unsafe extern "C" fn avifHTON64(mut l: u64) -> u64 {
    let mut result: u64 = 0 as u64;
    let mut data: *mut u8 = &mut result as *mut u64 as *mut u8;
    *data.offset(0 as i32 as isize) = (l >> 56 as i32
        & 0xff as u64) as u8;
    *data.offset(1 as i32 as isize) = (l >> 48 as i32
        & 0xff as u64) as u8;
    *data.offset(2 as i32 as isize) = (l >> 40 as i32
        & 0xff as u64) as u8;
    *data.offset(3 as i32 as isize) = (l >> 32 as i32
        & 0xff as u64) as u8;
    *data.offset(4 as i32 as isize) = (l >> 24 as i32
        & 0xff as u64) as u8;
    *data.offset(5 as i32 as isize) = (l >> 16 as i32
        & 0xff as u64) as u8;
    *data.offset(6 as i32 as isize) = (l >> 8 as i32
        & 0xff as u64) as u8;
    *data.offset(7 as i32 as isize) = (l >> 0 as i32
        & 0xff as u64) as u8;
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOH64")]
pub unsafe extern "C" fn avifNTOH64(mut l: u64) -> u64 {
    let mut data: *const u8 = &mut l as *mut u64 as *const u8;
    return (*data.offset(7 as i32 as isize) as u64)
        << 0 as i32
        | (*data.offset(6 as i32 as isize) as u64)
            << 8 as i32
        | (*data.offset(5 as i32 as isize) as u64)
            << 16 as i32
        | (*data.offset(4 as i32 as isize) as u64)
            << 24 as i32
        | (*data.offset(3 as i32 as isize) as u64)
            << 32 as i32
        | (*data.offset(2 as i32 as isize) as u64)
            << 40 as i32
        | (*data.offset(1 as i32 as isize) as u64)
            << 48 as i32
        | (*data.offset(0 as i32 as isize) as u64)
            << 56 as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayCreate")]
pub unsafe extern "C" fn avifArrayCreate(
    mut arrayStruct: *mut core::ffi::c_void,
    mut elementSize: u32,
    mut initialCapacity: u32,
) -> avifBool {
    let mut arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    (*arr).elementSize = if elementSize != 0 { elementSize } else { 1 as u32 };
    (*arr).count = 0 as u32;
    (*arr).capacity = initialCapacity;
    if (*arr).capacity as usize
        > SIZE_MAX.wrapping_div((*arr).elementSize as usize)
    {
        (*arr).ptr = 0 as *mut u8;
        (*arr).capacity = 0 as u32;
        return AVIF_FALSE;
    }
    let mut byteCount: usize = ((*arr).elementSize as usize)
        .wrapping_mul((*arr).capacity as usize);
    (*arr).ptr = avifAlloc(byteCount) as *mut u8;
    if ((*arr).ptr).is_null() {
        (*arr).capacity = 0 as u32;
        return AVIF_FALSE;
    }
    memset((*arr).ptr as *mut core::ffi::c_void, 0 as i32, byteCount);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayPush")]
pub unsafe extern "C" fn avifArrayPush(
    mut arrayStruct: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let mut arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    if (*arr).count == (*arr).capacity {
        let mut oldPtr: *mut u8 = (*arr).ptr;
        let mut oldByteCount: usize = ((*arr).elementSize as usize)
            .wrapping_mul((*arr).capacity as usize);
        if oldByteCount > (SIZE_MAX as usize).wrapping_div(2 as usize)
            || (*arr).capacity > (UINT32_MAX as u32).wrapping_div(2 as u32)
        {
            return NULL;
        }
        let mut newByteCount: usize = oldByteCount.wrapping_mul(2 as usize);
        let mut newPtr: *mut u8 = avifAlloc(newByteCount) as *mut u8;
        if newPtr.is_null() {
            return NULL;
        }
        (*arr).ptr = newPtr;
        memset(
            ((*arr).ptr).offset(oldByteCount as isize) as *mut core::ffi::c_void,
            0 as i32,
            oldByteCount,
        );
        memcpy(
            (*arr).ptr as *mut core::ffi::c_void,
            oldPtr as *const core::ffi::c_void,
            oldByteCount,
        );
        (*arr).capacity = ((*arr).capacity).wrapping_mul(2 as u32);
        avifFree(oldPtr as *mut core::ffi::c_void);
    }
    (*arr).count = ((*arr).count).wrapping_add(1);
    return &mut *((*arr).ptr)
        .offset(
            (((*arr).count).wrapping_sub(1 as u32) as usize)
                .wrapping_mul((*arr).elementSize as usize) as isize,
        ) as *mut u8 as *mut core::ffi::c_void;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayPop")]
pub unsafe extern "C" fn avifArrayPop(mut arrayStruct: *mut core::ffi::c_void) {
    let mut arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    (*arr).count = ((*arr).count).wrapping_sub(1);
    memset(
        &mut *((*arr).ptr)
            .offset(
                ((*arr).count as usize).wrapping_mul((*arr).elementSize as usize)
                    as isize,
            ) as *mut u8 as *mut core::ffi::c_void,
        0 as i32,
        (*arr).elementSize as usize,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifArrayDestroy")]
pub unsafe extern "C" fn avifArrayDestroy(mut arrayStruct: *mut core::ffi::c_void) {
    let mut arr: *mut avifArrayInternal = arrayStruct as *mut avifArrayInternal;
    if !((*arr).ptr).is_null() {
        avifFree((*arr).ptr as *mut core::ffi::c_void);
        (*arr).ptr = 0 as *mut u8;
    }
    memset(
        arr as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifArrayInternal>() as usize,
    );
}
unsafe extern "C" fn calcGCD(mut a: i64, mut b: i64) -> i64 {
    if a < 0 as i64 {
        a *= -(1 as i32) as i64;
    }
    if b < 0 as i64 {
        b *= -(1 as i32) as i64;
    }
    while b != 0 as i64 {
        let mut r: i64 = a % b;
        a = b;
        b = r;
    }
    return a;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionSimplify")]
pub unsafe extern "C" fn avifFractionSimplify(mut f: *mut avifFraction) {
    let mut gcd: i64 = calcGCD((*f).n as i64, (*f).d as i64);
    if gcd > 1 as i64 {
        (*f).n = ((*f).n as i64 / gcd) as i32;
        (*f).d = ((*f).d as i64 / gcd) as i32;
    }
}
unsafe extern "C" fn overflowsInt32(mut x: i64) -> avifBool {
    return (x < INT32_MIN as i64 || x > INT32_MAX as i64) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionCD")]
pub unsafe extern "C" fn avifFractionCD(
    mut a: *mut avifFraction,
    mut b: *mut avifFraction,
) -> avifBool {
    avifFractionSimplify(a);
    avifFractionSimplify(b);
    if (*a).d != (*b).d {
        let ad: i64 = (*a).d as i64;
        let bd: i64 = (*b).d as i64;
        let anNew: i64 = (*a).n as i64 * bd;
        let adNew: i64 = (*a).d as i64 * bd;
        let bnNew: i64 = (*b).n as i64 * ad;
        let bdNew: i64 = (*b).d as i64 * ad;
        if overflowsInt32(anNew) != 0 || overflowsInt32(adNew) != 0
            || overflowsInt32(bnNew) != 0 || overflowsInt32(bdNew) != 0
        {
            return AVIF_FALSE;
        }
        (*a).n = anNew as i32;
        (*a).d = adNew as i32;
        (*b).n = bnNew as i32;
        (*b).d = bdNew as i32;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionAdd")]
pub unsafe extern "C" fn avifFractionAdd(
    mut a: avifFraction,
    mut b: avifFraction,
    mut result: *mut avifFraction,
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
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionSub")]
pub unsafe extern "C" fn avifFractionSub(
    mut a: avifFraction,
    mut b: avifFraction,
    mut result: *mut avifFraction,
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
    return AVIF_TRUE;
}
unsafe extern "C" fn avifDoubleToUnsignedFractionImpl(
    mut v: f64,
    mut maxNumerator: u32,
    mut numerator: *mut u32,
    mut denominator: *mut u32,
) -> avifBool {
    if (if ::core::mem::size_of::<f64>() as usize
        == ::core::mem::size_of::<f32>() as usize
    {
        __inline_isnanf(v as f32)
    } else {
        (if ::core::mem::size_of::<f64>() as usize
            == ::core::mem::size_of::<f64>() as usize
        {
            __inline_isnand(v)
        } else {
            __inline_isnanl(v as f64)
        })
    }) != 0 || v < 0 as i32 as f64
        || v > maxNumerator as f64
    {
        return AVIF_FALSE;
    }
    let maxD: u32 = if v <= 1 as i32 as f64 {
        UINT32_MAX as u32
    } else {
        floor(maxNumerator as f64 / v) as u32
    };
    *denominator = 1 as u32;
    let mut previousD: u32 = 0 as u32;
    let mut currentV: f64 = v - floor(v);
    let mut iter: i32 = 0 as i32;
    let maxIter: i32 = 39 as i32;
    while iter < maxIter {
        let numeratorDouble: f64 = *denominator as f64
            * v;
        *numerator = round(numeratorDouble) as u32;
        if fabs(numeratorDouble - *numerator as f64) == 0.0f64 {
            return AVIF_TRUE;
        }
        currentV = 1.0f64 / currentV;
        let newD: f64 = previousD as f64
            + floor(currentV) as f64
                * *denominator as f64;
        if newD > maxD as f64 {
            return AVIF_TRUE;
        }
        previousD = *denominator;
        *denominator = newD as u32;
        currentV -= floor(currentV);
        iter += 1;
    }
    *numerator = round(*denominator as f64 * v) as u32;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDoubleToSignedFraction")]
pub unsafe extern "C" fn avifDoubleToSignedFraction(
    mut v: f64,
    mut fraction: *mut avifSignedFraction,
) -> avifBool {
    let mut positive_numerator: u32 = 0;
    if avifDoubleToUnsignedFractionImpl(
        fabs(v),
        INT32_MAX as u32,
        &mut positive_numerator,
        &mut (*fraction).d,
    ) == 0
    {
        return AVIF_FALSE;
    }
    (*fraction).n = positive_numerator as i32;
    if v < 0 as i32 as f64 {
        (*fraction).n = ((*fraction).n as i32 * -(1 as i32))
            as i32;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDoubleToUnsignedFraction")]
pub unsafe extern "C" fn avifDoubleToUnsignedFraction(
    mut v: f64,
    mut fraction: *mut avifUnsignedFraction,
) -> avifBool {
    return avifDoubleToUnsignedFractionImpl(
        v,
        UINT32_MAX as u32,
        &mut (*fraction).n,
        &mut (*fraction).d,
    );
}
