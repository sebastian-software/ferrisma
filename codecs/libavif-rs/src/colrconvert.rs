// Copyright 2023 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/colrconvert.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
use crate::platform::fabsf;

extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifColorPrimariesGetValues")]
    fn avifColorPrimariesGetValues(
        acp: avifColorPrimaries,
        outPrimaries: *mut f32,
    );
    fn fabs(_: f64) -> f64;
}
pub type avifBool = i32;
pub type avifColorPrimaries = u16;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
static mut epsilon: f64 = 1e-12f64;
unsafe extern "C" fn avifXyToXYZ(
    mut xy: *const f32,
    mut XYZ: *mut f64,
) -> avifBool {
    if (fabsf(*xy.offset(1 as i32 as isize)) as f64)
        < epsilon
    {
        return AVIF_FALSE;
    }
    let factor: f64 = 1.0f64
        / *xy.offset(1 as i32 as isize) as f64;
    *XYZ.offset(0 as i32 as isize) = *xy
        .offset(0 as i32 as isize) as f64 * factor;
    *XYZ.offset(1 as i32 as isize) = 1 as i32
        as f64;
    *XYZ.offset(2 as i32 as isize) = (1 as i32
        as f32 - *xy.offset(0 as i32 as isize)
        - *xy.offset(1 as i32 as isize)) as f64 * factor;
    return AVIF_TRUE;
}
unsafe extern "C" fn avifMatInv(
    mut M: *mut [f64; 3],
    mut I: *mut [f64; 3],
) -> avifBool {
    let mut det: f64 = (*M
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * ((*M.offset(1 as i32 as isize))[1 as i32 as usize]
            * (*M.offset(2 as i32 as isize))[2 as i32 as usize]
            - (*M.offset(2 as i32 as isize))[1 as i32 as usize]
                * (*M
                    .offset(
                        1 as i32 as isize,
                    ))[2 as i32 as usize])
        - (*M.offset(0 as i32 as isize))[1 as i32 as usize]
            * ((*M
                .offset(1 as i32 as isize))[0 as i32 as usize]
                * (*M
                    .offset(
                        2 as i32 as isize,
                    ))[2 as i32 as usize]
                - (*M
                    .offset(
                        1 as i32 as isize,
                    ))[2 as i32 as usize]
                    * (*M
                        .offset(
                            2 as i32 as isize,
                        ))[0 as i32 as usize])
        + (*M.offset(0 as i32 as isize))[2 as i32 as usize]
            * ((*M
                .offset(1 as i32 as isize))[0 as i32 as usize]
                * (*M
                    .offset(
                        2 as i32 as isize,
                    ))[1 as i32 as usize]
                - (*M
                    .offset(
                        1 as i32 as isize,
                    ))[1 as i32 as usize]
                    * (*M
                        .offset(
                            2 as i32 as isize,
                        ))[0 as i32 as usize]);
    if fabs(det) < epsilon {
        return AVIF_FALSE;
    }
    det = 1.0f64 / det;
    (*I.offset(0 as i32 as isize))[0 as i32 as usize] = ((*M
        .offset(1 as i32 as isize))[1 as i32 as usize]
        * (*M.offset(2 as i32 as isize))[2 as i32 as usize]
        - (*M.offset(2 as i32 as isize))[1 as i32 as usize]
            * (*M
                .offset(1 as i32 as isize))[2 as i32 as usize])
        * det;
    (*I.offset(0 as i32 as isize))[1 as i32 as usize] = ((*M
        .offset(0 as i32 as isize))[2 as i32 as usize]
        * (*M.offset(2 as i32 as isize))[1 as i32 as usize]
        - (*M.offset(0 as i32 as isize))[1 as i32 as usize]
            * (*M
                .offset(2 as i32 as isize))[2 as i32 as usize])
        * det;
    (*I.offset(0 as i32 as isize))[2 as i32 as usize] = ((*M
        .offset(0 as i32 as isize))[1 as i32 as usize]
        * (*M.offset(1 as i32 as isize))[2 as i32 as usize]
        - (*M.offset(0 as i32 as isize))[2 as i32 as usize]
            * (*M
                .offset(1 as i32 as isize))[1 as i32 as usize])
        * det;
    (*I.offset(1 as i32 as isize))[0 as i32 as usize] = ((*M
        .offset(1 as i32 as isize))[2 as i32 as usize]
        * (*M.offset(2 as i32 as isize))[0 as i32 as usize]
        - (*M.offset(1 as i32 as isize))[0 as i32 as usize]
            * (*M
                .offset(2 as i32 as isize))[2 as i32 as usize])
        * det;
    (*I.offset(1 as i32 as isize))[1 as i32 as usize] = ((*M
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * (*M.offset(2 as i32 as isize))[2 as i32 as usize]
        - (*M.offset(0 as i32 as isize))[2 as i32 as usize]
            * (*M
                .offset(2 as i32 as isize))[0 as i32 as usize])
        * det;
    (*I.offset(1 as i32 as isize))[2 as i32 as usize] = ((*M
        .offset(1 as i32 as isize))[0 as i32 as usize]
        * (*M.offset(0 as i32 as isize))[2 as i32 as usize]
        - (*M.offset(0 as i32 as isize))[0 as i32 as usize]
            * (*M
                .offset(1 as i32 as isize))[2 as i32 as usize])
        * det;
    (*I.offset(2 as i32 as isize))[0 as i32 as usize] = ((*M
        .offset(1 as i32 as isize))[0 as i32 as usize]
        * (*M.offset(2 as i32 as isize))[1 as i32 as usize]
        - (*M.offset(2 as i32 as isize))[0 as i32 as usize]
            * (*M
                .offset(1 as i32 as isize))[1 as i32 as usize])
        * det;
    (*I.offset(2 as i32 as isize))[1 as i32 as usize] = ((*M
        .offset(2 as i32 as isize))[0 as i32 as usize]
        * (*M.offset(0 as i32 as isize))[1 as i32 as usize]
        - (*M.offset(0 as i32 as isize))[0 as i32 as usize]
            * (*M
                .offset(2 as i32 as isize))[1 as i32 as usize])
        * det;
    (*I.offset(2 as i32 as isize))[2 as i32 as usize] = ((*M
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * (*M.offset(1 as i32 as isize))[1 as i32 as usize]
        - (*M.offset(1 as i32 as isize))[0 as i32 as usize]
            * (*M
                .offset(0 as i32 as isize))[1 as i32 as usize])
        * det;
    return AVIF_TRUE;
}
unsafe extern "C" fn avifMatMul(
    mut A: *mut [f64; 3],
    mut B: *mut [f64; 3],
    mut C: *mut [f64; 3],
) {
    (*C.offset(0 as i32 as isize))[0 as i32 as usize] = (*A
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[0 as i32 as usize]
        + (*A.offset(0 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[0 as i32 as usize]
        + (*A.offset(0 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[0 as i32 as usize];
    (*C.offset(0 as i32 as isize))[1 as i32 as usize] = (*A
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[1 as i32 as usize]
        + (*A.offset(0 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[1 as i32 as usize]
        + (*A.offset(0 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[1 as i32 as usize];
    (*C.offset(0 as i32 as isize))[2 as i32 as usize] = (*A
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[2 as i32 as usize]
        + (*A.offset(0 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[2 as i32 as usize]
        + (*A.offset(0 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[2 as i32 as usize];
    (*C.offset(1 as i32 as isize))[0 as i32 as usize] = (*A
        .offset(1 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[0 as i32 as usize]
        + (*A.offset(1 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[0 as i32 as usize]
        + (*A.offset(1 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[0 as i32 as usize];
    (*C.offset(1 as i32 as isize))[1 as i32 as usize] = (*A
        .offset(1 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[1 as i32 as usize]
        + (*A.offset(1 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[1 as i32 as usize]
        + (*A.offset(1 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[1 as i32 as usize];
    (*C.offset(1 as i32 as isize))[2 as i32 as usize] = (*A
        .offset(1 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[2 as i32 as usize]
        + (*A.offset(1 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[2 as i32 as usize]
        + (*A.offset(1 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[2 as i32 as usize];
    (*C.offset(2 as i32 as isize))[0 as i32 as usize] = (*A
        .offset(2 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[0 as i32 as usize]
        + (*A.offset(2 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[0 as i32 as usize]
        + (*A.offset(2 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[0 as i32 as usize];
    (*C.offset(2 as i32 as isize))[1 as i32 as usize] = (*A
        .offset(2 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[1 as i32 as usize]
        + (*A.offset(2 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[1 as i32 as usize]
        + (*A.offset(2 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[1 as i32 as usize];
    (*C.offset(2 as i32 as isize))[2 as i32 as usize] = (*A
        .offset(2 as i32 as isize))[0 as i32 as usize]
        * (*B.offset(0 as i32 as isize))[2 as i32 as usize]
        + (*A.offset(2 as i32 as isize))[1 as i32 as usize]
            * (*B.offset(1 as i32 as isize))[2 as i32 as usize]
        + (*A.offset(2 as i32 as isize))[2 as i32 as usize]
            * (*B
                .offset(2 as i32 as isize))[2 as i32 as usize];
}
unsafe extern "C" fn avifMatDiag(
    mut d: *const f64,
    mut M: *mut [f64; 3],
) {
    (*M.offset(0 as i32 as isize))[0 as i32 as usize] = *d
        .offset(0 as i32 as isize);
    (*M.offset(0 as i32 as isize))[1 as i32 as usize] = 0
        as i32 as f64;
    (*M.offset(0 as i32 as isize))[2 as i32 as usize] = 0
        as i32 as f64;
    (*M.offset(1 as i32 as isize))[0 as i32 as usize] = 0
        as i32 as f64;
    (*M.offset(1 as i32 as isize))[1 as i32 as usize] = *d
        .offset(1 as i32 as isize);
    (*M.offset(1 as i32 as isize))[2 as i32 as usize] = 0
        as i32 as f64;
    (*M.offset(2 as i32 as isize))[0 as i32 as usize] = 0
        as i32 as f64;
    (*M.offset(2 as i32 as isize))[1 as i32 as usize] = 0
        as i32 as f64;
    (*M.offset(2 as i32 as isize))[2 as i32 as usize] = *d
        .offset(2 as i32 as isize);
}
unsafe extern "C" fn avifVecMul(
    mut M: *mut [f64; 3],
    mut x: *const f64,
    mut y: *mut f64,
) {
    *y.offset(0 as i32 as isize) = (*M
        .offset(0 as i32 as isize))[0 as i32 as usize]
        * *x.offset(0 as i32 as isize)
        + (*M.offset(0 as i32 as isize))[1 as i32 as usize]
            * *x.offset(1 as i32 as isize)
        + (*M.offset(0 as i32 as isize))[2 as i32 as usize]
            * *x.offset(2 as i32 as isize);
    *y.offset(1 as i32 as isize) = (*M
        .offset(1 as i32 as isize))[0 as i32 as usize]
        * *x.offset(0 as i32 as isize)
        + (*M.offset(1 as i32 as isize))[1 as i32 as usize]
            * *x.offset(1 as i32 as isize)
        + (*M.offset(1 as i32 as isize))[2 as i32 as usize]
            * *x.offset(2 as i32 as isize);
    *y.offset(2 as i32 as isize) = (*M
        .offset(2 as i32 as isize))[0 as i32 as usize]
        * *x.offset(0 as i32 as isize)
        + (*M.offset(2 as i32 as isize))[1 as i32 as usize]
            * *x.offset(1 as i32 as isize)
        + (*M.offset(2 as i32 as isize))[2 as i32 as usize]
            * *x.offset(2 as i32 as isize);
}
static mut avifBradford: [[f64; 3]; 3] = [
    [0.8951f64, 0.2664f64, -0.1614f64],
    [-0.7502f64, 1.7135f64, 0.0367f64],
    [0.0389f64, -0.0685f64, 1.0296f64],
];
static mut avifLmsD50: [f64; 3] = [0.996284f64, 1.02043f64, 0.818644f64];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifColorPrimariesComputeRGBToXYZD50Matrix")]
pub unsafe extern "C" fn avifColorPrimariesComputeRGBToXYZD50Matrix(
    mut colorPrimaries: avifColorPrimaries,
    mut coeffs: *mut [f64; 3],
) -> avifBool {
    let mut primaries: [f32; 8] = [0.; 8];
    avifColorPrimariesGetValues(colorPrimaries, primaries.as_mut_ptr());
    let mut whitePointXYZ: [f64; 3] = [0.; 3];
    if avifXyToXYZ(
        &mut *primaries.as_mut_ptr().offset(6 as i32 as isize)
            as *mut f32 as *const f32,
        whitePointXYZ.as_mut_ptr(),
    ) == 0
    {
        return AVIF_FALSE;
    }
    let mut rgbPrimaries: [[f64; 3]; 3] = [
        [
            primaries[0 as i32 as usize] as f64,
            primaries[2 as i32 as usize] as f64,
            primaries[4 as i32 as usize] as f64,
        ],
        [
            primaries[1 as i32 as usize] as f64,
            primaries[3 as i32 as usize] as f64,
            primaries[5 as i32 as usize] as f64,
        ],
        [
            1.0f64 - primaries[0 as i32 as usize] as f64
                - primaries[1 as i32 as usize] as f64,
            1.0f64 - primaries[2 as i32 as usize] as f64
                - primaries[3 as i32 as usize] as f64,
            1.0f64 - primaries[4 as i32 as usize] as f64
                - primaries[5 as i32 as usize] as f64,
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
    let mut i: i32 = 0 as i32;
    while i < 3 as i32 {
        if fabs(lms[i as usize]) < epsilon {
            return AVIF_FALSE;
        }
        lms[i as usize] = avifLmsD50[i as usize] / lms[i as usize];
        i += 1;
    }
    let mut adaptation: [[f64; 3]; 3] = [[0.; 3]; 3];
    avifMatDiag(lms.as_mut_ptr() as *const f64, adaptation.as_mut_ptr());
    let mut tmp: [[f64; 3]; 3] = [[0.; 3]; 3];
    avifMatMul(adaptation.as_mut_ptr(), core::ptr::addr_of_mut!(avifBradford).cast::<[f64; 3]>(), tmp.as_mut_ptr());
    let mut bradfordInv: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifMatInv(core::ptr::addr_of_mut!(avifBradford).cast::<[f64; 3]>(), bradfordInv.as_mut_ptr()) == 0 {
        return AVIF_FALSE;
    }
    avifMatMul(bradfordInv.as_mut_ptr(), tmp.as_mut_ptr(), adaptation.as_mut_ptr());
    avifMatMul(adaptation.as_mut_ptr(), rgbXYZ.as_mut_ptr(), coeffs);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifColorPrimariesComputeXYZD50ToRGBMatrix")]
pub unsafe extern "C" fn avifColorPrimariesComputeXYZD50ToRGBMatrix(
    mut colorPrimaries: avifColorPrimaries,
    mut coeffs: *mut [f64; 3],
) -> avifBool {
    let mut rgbToXyz: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeRGBToXYZD50Matrix(colorPrimaries, rgbToXyz.as_mut_ptr())
        == 0
    {
        return AVIF_FALSE;
    }
    if avifMatInv(rgbToXyz.as_mut_ptr(), coeffs) == 0 {
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifColorPrimariesComputeRGBToRGBMatrix")]
pub unsafe extern "C" fn avifColorPrimariesComputeRGBToRGBMatrix(
    mut srcColorPrimaries: avifColorPrimaries,
    mut dstColorPrimaries: avifColorPrimaries,
    mut coeffs: *mut [f64; 3],
) -> avifBool {
    let mut srcRGBToXYZ: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeRGBToXYZD50Matrix(
        srcColorPrimaries,
        srcRGBToXYZ.as_mut_ptr(),
    ) == 0
    {
        return AVIF_FALSE;
    }
    let mut xyzToDstRGB: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeXYZD50ToRGBMatrix(
        dstColorPrimaries,
        xyzToDstRGB.as_mut_ptr(),
    ) == 0
    {
        return AVIF_FALSE;
    }
    avifMatMul(xyzToDstRGB.as_mut_ptr(), srcRGBToXYZ.as_mut_ptr(), coeffs);
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLinearRGBConvertColorSpace")]
pub unsafe extern "C" fn avifLinearRGBConvertColorSpace(
    mut rgb: *mut f32,
    mut coeffs: *mut [f64; 3],
) {
    let rgbDouble: [f64; 3] = [
        *rgb.offset(0 as i32 as isize) as f64,
        *rgb.offset(1 as i32 as isize) as f64,
        *rgb.offset(2 as i32 as isize) as f64,
    ];
    let mut converted: [f64; 3] = [0.; 3];
    avifVecMul(coeffs, rgbDouble.as_ptr(), converted.as_mut_ptr());
    *rgb.offset(0 as i32 as isize) = converted[0 as i32
        as usize] as f32;
    *rgb.offset(1 as i32 as isize) = converted[1 as i32
        as usize] as f32;
    *rgb.offset(2 as i32 as isize) = converted[2 as i32
        as usize] as f32;
}
