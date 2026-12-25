//! The C entry points of the modules that are safe Rust.
//!
//! Each function turns the pointers of the C API into references and slices and
//! calls the safe function that does the work. Rust code calls that function
//! directly.
//!
//! # Safety
//!
//! The functions keep the contract of the C headers. Pointers are valid for the
//! accesses that the C function documents, no other thread accesses their targets
//! during the call, and a pointer with a size of zero may be null.

#![warn(unused, unsafe_op_in_unsafe_fn, clippy::all)]
#![allow(clippy::missing_safety_doc)] // See the module documentation.

use core::ffi::c_char;

use crate::colr::{self, Primaries};
use crate::colrconvert::{self, Mat3};
use crate::exif::{self, InvalidExif};
use crate::plane::Planes;
use crate::rawdata::{avifRWDataSet, slice_from_raw};
use crate::types::*;
use crate::utils::{self, avifArrayCreate, avifArrayPush};
use crate::{obu, properties, sampletransform};

/// Stores a value if there is one, and returns whether there was.
///
/// # Safety
///
/// `out` must be valid for a write.
unsafe fn store<T>(out: *mut T, value: Option<T>) -> avifBool {
    match value {
        Some(value) => {
            // SAFETY: the caller guarantees it.
            unsafe { out.write(value) };
            AVIF_TRUE
        }
        None => AVIF_FALSE,
    }
}

// colr.c

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesGetValues"
)]
pub unsafe extern "C" fn avifColorPrimariesGetValues(
    acp: avifColorPrimaries,
    outPrimaries: *mut f32,
) {
    // SAFETY: see the module documentation.
    unsafe {
        outPrimaries
            .cast::<Primaries>()
            .write(*colr::primaries_values(acp));
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesFind"
)]
pub unsafe extern "C" fn avifColorPrimariesFind(
    inPrimaries: *const f32,
    outName: *mut *const c_char,
) -> avifColorPrimaries {
    // SAFETY: see the module documentation.
    let known = colr::find_primaries(unsafe { &*inPrimaries.cast::<Primaries>() });
    if !outName.is_null() {
        let name = known.map_or(core::ptr::null(), |(_, name)| name.as_ptr());
        // SAFETY: see the module documentation.
        unsafe { outName.write(name) };
    }
    known.map_or(AVIF_COLOR_PRIMARIES_UNKNOWN, |(id, _)| id)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetGamma"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGamma(
    atc: avifTransferCharacteristics,
    gamma: *mut f32,
) -> avifResult {
    if gamma.is_null() {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    // SAFETY: see the module documentation.
    match unsafe { store(gamma, colr::gamma_value(atc)) } {
        AVIF_FALSE => AVIF_RESULT_NOT_IMPLEMENTED,
        _ => AVIF_RESULT_OK,
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsFindByGamma"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsFindByGamma(
    gamma: f32,
) -> avifTransferCharacteristics {
    colr::find_transfer_by_gamma(gamma)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCalcYUVCoefficients"
)]
pub unsafe extern "C" fn avifCalcYUVCoefficients(
    image: *const avifImage,
    outR: *mut f32,
    outG: *mut f32,
    outB: *mut f32,
) {
    // SAFETY: see the module documentation.
    unsafe {
        let [r, g, b] =
            colr::yuv_coefficients((*image).matrixCoefficients, (*image).colorPrimaries);
        outR.write(r);
        outG.write(g);
        outB.write(b);
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetGammaToLinearFunction"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGammaToLinearFunction(
    atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    Some(colr::gamma_to_linear(atc))
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetLinearToGammaFunction"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetLinearToGammaFunction(
    atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    Some(colr::linear_to_gamma(atc))
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesComputeYCoeffs"
)]
pub unsafe extern "C" fn avifColorPrimariesComputeYCoeffs(
    colorPrimaries: avifColorPrimaries,
    coeffs: *mut f32,
) {
    let values = colr::y_coefficients(colorPrimaries);
    // SAFETY: see the module documentation.
    unsafe { coeffs.cast::<[f32; 3]>().write(values) };
}

// colrconvert.c

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesComputeRGBToXYZD50Matrix"
)]
pub unsafe extern "C" fn avifColorPrimariesComputeRGBToXYZD50Matrix(
    colorPrimaries: avifColorPrimaries,
    coeffs: *mut [f64; 3],
) -> avifBool {
    let matrix = colrconvert::rgb_to_xyz_d50_matrix(colorPrimaries);
    // SAFETY: see the module documentation.
    unsafe { store(coeffs.cast::<Mat3>(), matrix) }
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
    let matrix = colrconvert::xyz_d50_to_rgb_matrix(colorPrimaries);
    // SAFETY: see the module documentation.
    unsafe { store(coeffs.cast::<Mat3>(), matrix) }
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
    let matrix = colrconvert::rgb_to_rgb_matrix(srcColorPrimaries, dstColorPrimaries);
    // SAFETY: see the module documentation.
    unsafe { store(coeffs.cast::<Mat3>(), matrix) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifLinearRGBConvertColorSpace"
)]
pub unsafe extern "C" fn avifLinearRGBConvertColorSpace(rgb: *mut f32, coeffs: *mut [f64; 3]) {
    // SAFETY: see the module documentation.
    let (rgb, matrix) = unsafe { (&mut *rgb.cast::<[f32; 3]>(), &*coeffs.cast::<Mat3>()) };
    colrconvert::convert_linear_rgb(rgb, matrix);
}

// exif.c

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetExifTiffHeaderOffset"
)]
pub unsafe extern "C" fn avifGetExifTiffHeaderOffset(
    exif: *const u8,
    exifSize: usize,
    offset: *mut usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    let found = exif::tiff_header_offset(unsafe { slice_from_raw(exif, exifSize) });
    let (Ok(position) | Err(position)) = found;
    // SAFETY: see the module documentation.
    unsafe { offset.write(position) };
    match found {
        Ok(_) => AVIF_RESULT_OK,
        Err(_) => AVIF_RESULT_INVALID_EXIF_PAYLOAD,
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetExifOrientationOffset"
)]
pub unsafe extern "C" fn avifGetExifOrientationOffset(
    exif: *const u8,
    exifSize: usize,
    offset: *mut usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    let exif = unsafe { slice_from_raw(exif, exifSize) };
    let tiff_header = exif::tiff_header_offset(exif);
    // This stays the output if the rest is invalid.
    let (Ok(position) | Err(position)) = tiff_header;
    // SAFETY: see the module documentation.
    unsafe { offset.write(position) };
    let Ok(tiff_offset) = tiff_header else {
        return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
    };
    match exif::orientation_offset_in_tiff(exif, tiff_offset) {
        Ok(orientation) => {
            // SAFETY: see the module documentation.
            unsafe { offset.write(orientation.unwrap_or(exifSize)) };
            AVIF_RESULT_OK
        }
        Err(InvalidExif) => AVIF_RESULT_INVALID_EXIF_PAYLOAD,
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageExtractExifOrientationToIrotImir"
)]
pub unsafe extern "C" fn avifImageExtractExifOrientationToIrotImir(
    image: *mut avifImage,
) -> avifResult {
    // SAFETY: see the module documentation. The payload is not part of the image
    // structure, and nothing writes to it.
    let (exif, image) = unsafe {
        (
            slice_from_raw((*image).exif.data, (*image).exif.size),
            &mut *image,
        )
    };
    match exif::orientation_offset(exif) {
        Ok(offset) => {
            exif::set_orientation(image, offset.map(|offset| exif[offset]));
            AVIF_RESULT_OK
        }
        Err(InvalidExif) => AVIF_RESULT_INVALID_EXIF_PAYLOAD,
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageSetMetadataExif"
)]
pub unsafe extern "C" fn avifImageSetMetadataExif(
    image: *mut avifImage,
    exif: *const u8,
    exifSize: usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    unsafe {
        let result = avifRWDataSet(&mut (*image).exif, exif, exifSize);
        if result == AVIF_RESULT_OK {
            // Exif without a valid orientation is no error.
            avifImageExtractExifOrientationToIrotImir(image);
        }
        result
    }
}

// obu.c

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSequenceHeaderParse"
)]
pub unsafe extern "C" fn avifSequenceHeaderParse(
    header: *mut avifSequenceHeader,
    sample: *const avifROData,
    codecType: avifCodecType,
) -> avifBool {
    // As in C, the pointers do not matter for other codecs.
    if codecType != AVIF_CODEC_TYPE_AV1 {
        return AVIF_FALSE;
    }
    // SAFETY: see the module documentation.
    unsafe {
        let parsed = obu::parse_sequence_header((*sample).as_slice(), codecType);
        store(header, parsed)
    }
}

// properties.c

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifIsKnownPropertyType"
)]
pub unsafe extern "C" fn avifIsKnownPropertyType(boxtype: *const u8) -> avifBool {
    // SAFETY: see the module documentation.
    properties::is_known_property_type(unsafe { *boxtype.cast() }).into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIsValidUUID")]
pub unsafe extern "C" fn avifIsValidUUID(uuid: *const u8) -> avifBool {
    // SAFETY: see the module documentation.
    properties::is_valid_uuid(unsafe { *uuid.cast() }).into()
}

// utils.c

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRoundf")]
pub unsafe extern "C" fn avifRoundf(v: f32) -> f32 {
    utils::round_half_up(v)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTONS")]
pub unsafe extern "C" fn avifHTONS(v: u16) -> u16 {
    v.to_be()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOHS")]
pub unsafe extern "C" fn avifNTOHS(v: u16) -> u16 {
    u16::from_be(v)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCTOHS")]
pub unsafe extern "C" fn avifCTOHS(v: u16) -> u16 {
    u16::from_le(v)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTONL")]
pub unsafe extern "C" fn avifHTONL(v: u32) -> u32 {
    v.to_be()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOHL")]
pub unsafe extern "C" fn avifNTOHL(v: u32) -> u32 {
    u32::from_be(v)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCTOHL")]
pub unsafe extern "C" fn avifCTOHL(v: u32) -> u32 {
    u32::from_le(v)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifHTON64")]
pub unsafe extern "C" fn avifHTON64(v: u64) -> u64 {
    v.to_be()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifNTOH64")]
pub unsafe extern "C" fn avifNTOH64(v: u64) -> u64 {
    u64::from_be(v)
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionSimplify")]
pub unsafe extern "C" fn avifFractionSimplify(f: *mut avifFraction) {
    // SAFETY: see the module documentation.
    unsafe { *f = (*f).simplified() };
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionCD")]
pub unsafe extern "C" fn avifFractionCD(a: *mut avifFraction, b: *mut avifFraction) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe {
        // Both stay simplified if there is no common denominator.
        *a = (*a).simplified();
        *b = (*b).simplified();
        match (*a).with_common_denominator(*b) {
            Some((scaled_a, scaled_b)) => {
                *a = scaled_a;
                *b = scaled_b;
                AVIF_TRUE
            }
            None => AVIF_FALSE,
        }
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionAdd")]
pub unsafe extern "C" fn avifFractionAdd(
    a: avifFraction,
    b: avifFraction,
    result: *mut avifFraction,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(result, a.checked_add(b)) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFractionSub")]
pub unsafe extern "C" fn avifFractionSub(
    a: avifFraction,
    b: avifFraction,
    result: *mut avifFraction,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(result, a.checked_sub(b)) }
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
    // SAFETY: see the module documentation.
    unsafe { store(fraction, avifSignedFraction::from_f64(v)) }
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
    // SAFETY: see the module documentation.
    unsafe { store(fraction, avifUnsignedFraction::from_f64(v)) }
}

// sampletransform.c

/// The tokens of an expression.
///
/// # Safety
///
/// The array of the expression must be valid for reads during `'a`.
unsafe fn tokens<'a>(
    expression: *const avifSampleTransformExpression,
) -> &'a [avifSampleTransformToken] {
    // SAFETY: the caller guarantees it.
    unsafe { slice_from_raw((*expression).tokens, (*expression).count as usize) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformExpressionIsValid"
)]
pub unsafe extern "C" fn avifSampleTransformExpressionIsValid(
    expression: *const avifSampleTransformExpression,
    numInputImageItems: u32,
) -> avifBool {
    // SAFETY: see the module documentation.
    sampletransform::is_valid(unsafe { tokens(expression) }, numInputImageItems as usize).into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformExpressionIsEquivalentTo"
)]
pub unsafe extern "C" fn avifSampleTransformExpressionIsEquivalentTo(
    a: *const avifSampleTransformExpression,
    b: *const avifSampleTransformExpression,
) -> avifBool {
    // SAFETY: see the module documentation.
    let (a, b) = unsafe { (tokens(a), tokens(b)) };
    sampletransform::is_equivalent(a, b).into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformRecipeToExpression"
)]
pub unsafe extern "C" fn avifSampleTransformRecipeToExpression(
    recipe: avifSampleTransformRecipe,
    expression: *mut avifSampleTransformExpression,
) -> avifResult {
    let Some(tokens) = sampletransform::recipe_tokens(recipe) else {
        return AVIF_RESULT_INVALID_ARGUMENT;
    };
    let size = size_of::<avifSampleTransformToken>() as u32;
    // SAFETY: see the module documentation. The expression has the layout of an array.
    unsafe {
        if avifArrayCreate(expression.cast(), size, tokens.len() as u32) == AVIF_FALSE {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        for token in tokens {
            let slot = avifArrayPush(expression.cast()).cast::<avifSampleTransformToken>();
            if slot.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            slot.write(*token);
        }
    }
    AVIF_RESULT_OK
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifSampleTransformExpressionToRecipe"
)]
pub unsafe extern "C" fn avifSampleTransformExpressionToRecipe(
    expression: *const avifSampleTransformExpression,
    recipe: *mut avifSampleTransformRecipe,
) -> avifResult {
    // SAFETY: see the module documentation.
    unsafe { recipe.write(sampletransform::find_recipe(tokens(expression))) };
    AVIF_RESULT_OK
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageApplyExpression"
)]
pub unsafe extern "C" fn avifImageApplyExpression(
    dstImage: *mut avifImage,
    bitDepth: avifSampleTransformBitDepth,
    expression: *const avifSampleTransformExpression,
    numInputImageItems: u8,
    inputImageItems: *mut *const avifImage,
    planes: avifPlanesFlags,
) -> avifResult {
    // SAFETY: see the module documentation.
    unsafe {
        avifImageApplyOperations(
            dstImage,
            bitDepth,
            (*expression).count,
            (*expression).tokens,
            numInputImageItems,
            inputImageItems,
            planes,
        )
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageApplyOperations"
)]
pub unsafe extern "C" fn avifImageApplyOperations(
    dstImage: *mut avifImage,
    bitDepth: avifSampleTransformBitDepth,
    numTokens: u32,
    tokens: *const avifSampleTransformToken,
    numInputImageItems: u8,
    inputImageItems: *mut *const avifImage,
    planes: avifPlanesFlags,
) -> avifResult {
    // SAFETY: see the module documentation. The planes may overlap because the safe
    // code accesses them as cells.
    let (tokens, output, inputs) = unsafe {
        let inputs = slice_from_raw(inputImageItems, numInputImageItems.into());
        let inputs: Vec<Planes> = inputs.iter().map(|&i| (*i).planes(planes)).collect();
        let tokens = slice_from_raw(tokens, numTokens as usize);
        (tokens, (*dstImage).planes(planes), inputs)
    };
    match sampletransform::apply(&output, bitDepth, tokens, &inputs) {
        Ok(()) => AVIF_RESULT_OK,
        Err(error) => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::{null, null_mut};

    #[test]
    fn sequence_header_parse_ignores_the_pointers_of_other_codecs() {
        // SAFETY: the function does not access the pointers for this codec type.
        let parsed =
            unsafe { avifSequenceHeaderParse(null_mut(), null(), AVIF_CODEC_TYPE_UNKNOWN) };
        assert_eq!(parsed, AVIF_FALSE);
    }

    #[test]
    fn exif_offset_keeps_the_tiff_header_of_an_invalid_payload() {
        let exif = *b"\0\0MM\0\x2a\0\0";
        let mut offset = 0;
        // SAFETY: the pointers are valid for the payload and the offset.
        let result =
            unsafe { avifGetExifOrientationOffset(exif.as_ptr(), exif.len(), &mut offset) };
        assert_eq!((result, offset), (AVIF_RESULT_INVALID_EXIF_PAYLOAD, 2));
    }
}
