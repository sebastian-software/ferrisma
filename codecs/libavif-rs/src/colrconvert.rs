// Copyright 2023 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/colrconvert.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::colr::avifColorPrimariesGetValues;
use crate::types::*;

use crate::platform::fabsf;

extern "C" {
    fn fabs(_: f64) -> f64;
}
static mut epsilon: f64 = 1e-12f64;
unsafe extern "C" fn avifXyToXYZ(xy: *const f32, XYZ: *mut f64) -> avifBool {
    if (fabsf(*xy.add(1)) as f64) < epsilon {
        return AVIF_FALSE;
    }
    let factor: f64 = 1.0f64 / *xy.add(1) as f64;
    *XYZ = *xy as f64 * factor;
    *XYZ.add(1) = 1.0;
    *XYZ.add(2) = (1.0 - *xy - *xy.add(1)) as f64 * factor;
    AVIF_TRUE
}
unsafe extern "C" fn avifMatInv(M: *mut [f64; 3], I: *mut [f64; 3]) -> avifBool {
    let mut det: f64 = (*M)[0]
        * ((*M.add(1))[1] * (*M.add(2))[2] - (*M.add(2))[1] * (*M.add(1))[2])
        - (*M)[1] * ((*M.add(1))[0] * (*M.add(2))[2] - (*M.add(1))[2] * (*M.add(2))[0])
        + (*M)[2] * ((*M.add(1))[0] * (*M.add(2))[1] - (*M.add(1))[1] * (*M.add(2))[0]);
    if fabs(det) < epsilon {
        return AVIF_FALSE;
    }
    det = 1.0f64 / det;
    (*I)[0] = ((*M.add(1))[1] * (*M.add(2))[2] - (*M.add(2))[1] * (*M.add(1))[2]) * det;
    (*I)[1] = ((*M)[2] * (*M.add(2))[1] - (*M)[1] * (*M.add(2))[2]) * det;
    (*I)[2] = ((*M)[1] * (*M.add(1))[2] - (*M)[2] * (*M.add(1))[1]) * det;
    (*I.add(1))[0] = ((*M.add(1))[2] * (*M.add(2))[0] - (*M.add(1))[0] * (*M.add(2))[2]) * det;
    (*I.add(1))[1] = ((*M)[0] * (*M.add(2))[2] - (*M)[2] * (*M.add(2))[0]) * det;
    (*I.add(1))[2] = ((*M.add(1))[0] * (*M)[2] - (*M)[0] * (*M.add(1))[2]) * det;
    (*I.add(2))[0] = ((*M.add(1))[0] * (*M.add(2))[1] - (*M.add(2))[0] * (*M.add(1))[1]) * det;
    (*I.add(2))[1] = ((*M.add(2))[0] * (*M)[1] - (*M)[0] * (*M.add(2))[1]) * det;
    (*I.add(2))[2] = ((*M)[0] * (*M.add(1))[1] - (*M.add(1))[0] * (*M)[1]) * det;
    AVIF_TRUE
}
unsafe extern "C" fn avifMatMul(A: *mut [f64; 3], B: *mut [f64; 3], C: *mut [f64; 3]) {
    (*C)[0] = (*A)[0] * (*B)[0] + (*A)[1] * (*B.add(1))[0] + (*A)[2] * (*B.add(2))[0];
    (*C)[1] = (*A)[0] * (*B)[1] + (*A)[1] * (*B.add(1))[1] + (*A)[2] * (*B.add(2))[1];
    (*C)[2] = (*A)[0] * (*B)[2] + (*A)[1] * (*B.add(1))[2] + (*A)[2] * (*B.add(2))[2];
    (*C.add(1))[0] = (*A.add(1))[0] * (*B)[0]
        + (*A.add(1))[1] * (*B.add(1))[0]
        + (*A.add(1))[2] * (*B.add(2))[0];
    (*C.add(1))[1] = (*A.add(1))[0] * (*B)[1]
        + (*A.add(1))[1] * (*B.add(1))[1]
        + (*A.add(1))[2] * (*B.add(2))[1];
    (*C.add(1))[2] = (*A.add(1))[0] * (*B)[2]
        + (*A.add(1))[1] * (*B.add(1))[2]
        + (*A.add(1))[2] * (*B.add(2))[2];
    (*C.add(2))[0] = (*A.add(2))[0] * (*B)[0]
        + (*A.add(2))[1] * (*B.add(1))[0]
        + (*A.add(2))[2] * (*B.add(2))[0];
    (*C.add(2))[1] = (*A.add(2))[0] * (*B)[1]
        + (*A.add(2))[1] * (*B.add(1))[1]
        + (*A.add(2))[2] * (*B.add(2))[1];
    (*C.add(2))[2] = (*A.add(2))[0] * (*B)[2]
        + (*A.add(2))[1] * (*B.add(1))[2]
        + (*A.add(2))[2] * (*B.add(2))[2];
}
unsafe extern "C" fn avifMatDiag(d: *const f64, M: *mut [f64; 3]) {
    (*M)[0] = *d;
    (*M)[1] = 0.0;
    (*M)[2] = 0.0;
    (*M.add(1))[0] = 0.0;
    (*M.add(1))[1] = *d.add(1);
    (*M.add(1))[2] = 0.0;
    (*M.add(2))[0] = 0.0;
    (*M.add(2))[1] = 0.0;
    (*M.add(2))[2] = *d.add(2);
}
unsafe extern "C" fn avifVecMul(M: *mut [f64; 3], x: *const f64, y: *mut f64) {
    *y = (*M)[0] * *x + (*M)[1] * *x.add(1) + (*M)[2] * *x.add(2);
    *y.add(1) = (*M.add(1))[0] * *x + (*M.add(1))[1] * *x.add(1) + (*M.add(1))[2] * *x.add(2);
    *y.add(2) = (*M.add(2))[0] * *x + (*M.add(2))[1] * *x.add(1) + (*M.add(2))[2] * *x.add(2);
}
static mut avifBradford: [[f64; 3]; 3] = [
    [0.8951f64, 0.2664f64, -0.1614f64],
    [-0.7502f64, 1.7135f64, 0.0367f64],
    [0.0389f64, -0.0685f64, 1.0296f64],
];
static mut avifLmsD50: [f64; 3] = [0.996284f64, 1.02043f64, 0.818644f64];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesComputeRGBToXYZD50Matrix"
)]
pub unsafe extern "C" fn avifColorPrimariesComputeRGBToXYZD50Matrix(
    colorPrimaries: avifColorPrimaries,
    coeffs: *mut [f64; 3],
) -> avifBool {
    let mut primaries: [f32; 8] = [0.; 8];
    avifColorPrimariesGetValues(colorPrimaries, primaries.as_mut_ptr());
    let mut whitePointXYZ: [f64; 3] = [0.; 3];
    if avifXyToXYZ(
        &mut primaries[6] as *mut f32 as *const f32,
        whitePointXYZ.as_mut_ptr(),
    ) == 0
    {
        return AVIF_FALSE;
    }
    let mut rgbPrimaries: [[f64; 3]; 3] = [
        [
            primaries[0] as f64,
            primaries[2] as f64,
            primaries[4] as f64,
        ],
        [
            primaries[1] as f64,
            primaries[3] as f64,
            primaries[5] as f64,
        ],
        [
            1.0f64 - primaries[0] as f64 - primaries[1] as f64,
            1.0f64 - primaries[2] as f64 - primaries[3] as f64,
            1.0f64 - primaries[4] as f64 - primaries[5] as f64,
        ],
    ];
    let mut rgbPrimariesInv: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifMatInv(rgbPrimaries.as_mut_ptr(), rgbPrimariesInv.as_mut_ptr()) == 0 {
        return AVIF_FALSE;
    }
    let mut rgbCoefficients: [f64; 3] = [0.; 3];
    avifVecMul(
        rgbPrimariesInv.as_mut_ptr(),
        whitePointXYZ.as_mut_ptr() as *const f64,
        rgbCoefficients.as_mut_ptr(),
    );
    let mut rgbCoefficientsMat: [[f64; 3]; 3] = [[0.; 3]; 3];
    avifMatDiag(
        rgbCoefficients.as_mut_ptr() as *const f64,
        rgbCoefficientsMat.as_mut_ptr(),
    );
    let mut rgbXYZ: [[f64; 3]; 3] = [[0.; 3]; 3];
    avifMatMul(
        rgbPrimaries.as_mut_ptr(),
        rgbCoefficientsMat.as_mut_ptr(),
        rgbXYZ.as_mut_ptr(),
    );
    let mut lms: [f64; 3] = [0.; 3];
    avifVecMul(
        core::ptr::addr_of_mut!(avifBradford).cast::<[f64; 3]>(),
        whitePointXYZ.as_mut_ptr() as *const f64,
        lms.as_mut_ptr(),
    );
    let mut i: i32 = 0;
    while i < 3 {
        if fabs(lms[i as usize]) < epsilon {
            return AVIF_FALSE;
        }
        lms[i as usize] = avifLmsD50[i as usize] / lms[i as usize];
        i += 1;
    }
    let mut adaptation: [[f64; 3]; 3] = [[0.; 3]; 3];
    avifMatDiag(lms.as_mut_ptr() as *const f64, adaptation.as_mut_ptr());
    let mut tmp: [[f64; 3]; 3] = [[0.; 3]; 3];
    avifMatMul(
        adaptation.as_mut_ptr(),
        core::ptr::addr_of_mut!(avifBradford).cast::<[f64; 3]>(),
        tmp.as_mut_ptr(),
    );
    let mut bradfordInv: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifMatInv(
        core::ptr::addr_of_mut!(avifBradford).cast::<[f64; 3]>(),
        bradfordInv.as_mut_ptr(),
    ) == 0
    {
        return AVIF_FALSE;
    }
    avifMatMul(
        bradfordInv.as_mut_ptr(),
        tmp.as_mut_ptr(),
        adaptation.as_mut_ptr(),
    );
    avifMatMul(adaptation.as_mut_ptr(), rgbXYZ.as_mut_ptr(), coeffs);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesComputeXYZD50ToRGBMatrix"
)]
pub unsafe extern "C" fn avifColorPrimariesComputeXYZD50ToRGBMatrix(
    colorPrimaries: avifColorPrimaries,
    coeffs: *mut [f64; 3],
) -> avifBool {
    let mut rgbToXyz: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeRGBToXYZD50Matrix(colorPrimaries, rgbToXyz.as_mut_ptr()) == 0 {
        return AVIF_FALSE;
    }
    if avifMatInv(rgbToXyz.as_mut_ptr(), coeffs) == 0 {
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesComputeRGBToRGBMatrix"
)]
pub unsafe extern "C" fn avifColorPrimariesComputeRGBToRGBMatrix(
    srcColorPrimaries: avifColorPrimaries,
    dstColorPrimaries: avifColorPrimaries,
    coeffs: *mut [f64; 3],
) -> avifBool {
    let mut srcRGBToXYZ: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeRGBToXYZD50Matrix(srcColorPrimaries, srcRGBToXYZ.as_mut_ptr()) == 0
    {
        return AVIF_FALSE;
    }
    let mut xyzToDstRGB: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeXYZD50ToRGBMatrix(dstColorPrimaries, xyzToDstRGB.as_mut_ptr()) == 0
    {
        return AVIF_FALSE;
    }
    avifMatMul(xyzToDstRGB.as_mut_ptr(), srcRGBToXYZ.as_mut_ptr(), coeffs);
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifLinearRGBConvertColorSpace"
)]
pub unsafe extern "C" fn avifLinearRGBConvertColorSpace(rgb: *mut f32, coeffs: *mut [f64; 3]) {
    let rgbDouble: [f64; 3] = [*rgb as f64, *rgb.add(1) as f64, *rgb.add(2) as f64];
    let mut converted: [f64; 3] = [0.; 3];
    avifVecMul(coeffs, rgbDouble.as_ptr(), converted.as_mut_ptr());
    *rgb = converted[0] as f32;
    *rgb.add(1) = converted[1] as f32;
    *rgb.add(2) = converted[2] as f32;
}
