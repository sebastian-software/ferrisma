// Copyright 2023 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/gainmap.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
use crate::raw_diag::avifDiagnosticsPrintf;
use crate::types::*;
use libc::memcmp;

pub unsafe fn avifGainMapValidateMetadata(
    gainMap: *const avifGainMap,
    diag: *mut avifDiagnostics,
) -> avifResult {
    let mut i: i32 = 0;
    while i < 3 {
        if (*gainMap).gainMapMin[i as usize].d == 0
            || (*gainMap).gainMapMax[i as usize].d == 0
            || (*gainMap).gainMapGamma[i as usize].d == 0
            || (*gainMap).baseOffset[i as usize].d == 0
            || (*gainMap).alternateOffset[i as usize].d == 0
        {
            avifDiagnosticsPrintf(
                diag,
                c"Per-channel denominator is 0 in gain map metadata".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if ((*gainMap).gainMapMax[i as usize].n as i64 * (*gainMap).gainMapMin[i as usize].d as i64)
            < (*gainMap).gainMapMin[i as usize].n as i64
                * (*gainMap).gainMapMax[i as usize].d as i64
        {
            avifDiagnosticsPrintf(
                diag,
                c"Per-channel max is less than per-channel min in gain map metadata".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*gainMap).gainMapGamma[i as usize].n == 0 {
            avifDiagnosticsPrintf(
                diag,
                c"Per-channel gamma is 0 in gain map metadata".as_ptr(),
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        i += 1;
    }
    if (*gainMap).baseHdrHeadroom.d == 0 || (*gainMap).alternateHdrHeadroom.d == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"Headroom denominator is 0 in gain map metadata".as_ptr(),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*gainMap).useBaseColorSpace != 0 && (*gainMap).useBaseColorSpace != 1 {
        avifDiagnosticsPrintf(
            diag,
            c"useBaseColorSpace is %d in gain map metadata".as_ptr(),
            (*gainMap).useBaseColorSpace,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    AVIF_RESULT_OK
}
pub unsafe fn avifSameGainMapMetadata(a: *const avifGainMap, b: *const avifGainMap) -> avifBool {
    if (*a).baseHdrHeadroom.n != (*b).baseHdrHeadroom.n
        || (*a).baseHdrHeadroom.d != (*b).baseHdrHeadroom.d
        || (*a).alternateHdrHeadroom.n != (*b).alternateHdrHeadroom.n
        || (*a).alternateHdrHeadroom.d != (*b).alternateHdrHeadroom.d
    {
        return AVIF_FALSE;
    }
    let mut c: i32 = 0;
    while c < 3 {
        if (*a).gainMapMin[c as usize].n != (*b).gainMapMin[c as usize].n
            || (*a).gainMapMin[c as usize].d != (*b).gainMapMin[c as usize].d
            || (*a).gainMapMax[c as usize].n != (*b).gainMapMax[c as usize].n
            || (*a).gainMapMax[c as usize].d != (*b).gainMapMax[c as usize].d
            || (*a).gainMapGamma[c as usize].n != (*b).gainMapGamma[c as usize].n
            || (*a).gainMapGamma[c as usize].d != (*b).gainMapGamma[c as usize].d
            || (*a).baseOffset[c as usize].n != (*b).baseOffset[c as usize].n
            || (*a).baseOffset[c as usize].d != (*b).baseOffset[c as usize].d
            || (*a).alternateOffset[c as usize].n != (*b).alternateOffset[c as usize].n
            || (*a).alternateOffset[c as usize].d != (*b).alternateOffset[c as usize].d
        {
            return AVIF_FALSE;
        }
        c += 1;
    }
    AVIF_TRUE
}
pub unsafe fn avifSameGainMapAltMetadata(a: *const avifGainMap, b: *const avifGainMap) -> avifBool {
    if (*a).altICC.size != (*b).altICC.size
        || (*a).altICC.size > 0
            && memcmp(
                (*a).altICC.data as *const core::ffi::c_void,
                (*b).altICC.data as *const core::ffi::c_void,
                (*a).altICC.size,
            ) != 0
        || (*a).altColorPrimaries != (*b).altColorPrimaries
        || (*a).altTransferCharacteristics != (*b).altTransferCharacteristics
        || (*a).altMatrixCoefficients != (*b).altMatrixCoefficients
        || (*a).altYUVRange != (*b).altYUVRange
        || (*a).altDepth != (*b).altDepth
        || (*a).altPlaneCount != (*b).altPlaneCount
        || (*a).altCLLI.maxCLL != (*b).altCLLI.maxCLL
        || (*a).altCLLI.maxPALL != (*b).altCLLI.maxPALL
    {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
