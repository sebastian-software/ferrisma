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

use core::ffi::{c_char, c_void, CStr, VaList};

use crate::colr::{self, Primaries};
use crate::colrconvert::{self, Mat3};
use crate::exif::{self, InvalidExif};
use crate::plane::Planes;
use crate::rawdata::{avifRWDataSet, slice_from_raw, GrowableBuffer};
use crate::stream::{ReadError, Reader, Writer};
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

// diag.c

extern "C" {
    fn vsnprintf(buffer: *mut c_char, size: usize, format: *const c_char, args: VaList) -> i32;
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDiagnosticsClearError"
)]
pub unsafe extern "C" fn avifDiagnosticsClearError(diag: *mut avifDiagnostics) {
    // SAFETY: see the module documentation.
    unsafe { (*diag).clear() };
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDiagnosticsPrintf")]
pub unsafe extern "C" fn avifDiagnosticsPrintf(
    diag: *mut avifDiagnostics,
    format: *const c_char,
    args: ...
) {
    // SAFETY: see the module documentation.
    let Some(diag) = (unsafe { diag.as_mut() }) else {
        return;
    };
    if diag.has_message() {
        return;
    }
    let size = diag.error.len();
    // SAFETY: see the module documentation. The buffer has `size` elements.
    unsafe { vsnprintf(diag.error.as_mut_ptr(), size, format, args) };
    diag.error[size - 1] = 0;
}

// stream.c

/// Calls `read` with a reader for the bytes of a C stream, and stores the position
/// and the message of an error in the stream.
///
/// # Safety
///
/// As for the functions of this module.
unsafe fn with_reader<'a, T>(
    stream: *mut avifROStream,
    read: impl FnOnce(&mut Reader<'a>) -> Result<T, ReadError>,
) -> Option<T> {
    // SAFETY: the caller guarantees it.
    let (stream, data) = unsafe {
        (
            &mut *stream,
            slice_from_raw((*(*stream).raw).data, (*(*stream).raw).size),
        )
    };
    let mut reader = Reader {
        data,
        offset: stream.offset,
        used_bits: stream.numUsedBitsInPartialByte,
    };
    let result = read(&mut reader);
    stream.offset = reader.offset;
    stream.numUsedBitsInPartialByte = reader.used_bits;
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            // SAFETY: the caller guarantees it.
            if let Some(diag) = unsafe { stream.diag.as_mut() } {
                // SAFETY: the caller guarantees it.
                let context = unsafe { CStr::from_ptr(stream.diagContext) };
                diag.set(format_args!("{}: {error}", context.to_string_lossy()));
            }
            None
        }
    }
}

/// Calls `write` with a writer for the buffer of a C stream, and stores the position
/// in the stream.
///
/// # Safety
///
/// As for the functions of this module.
unsafe fn with_writer<T>(stream: *mut avifRWStream, write: impl FnOnce(&mut Writer) -> T) -> T {
    // SAFETY: the caller guarantees it. Only `write_bits` calls `byte_mut`, and it
    // names the byte that it wrote last.
    let (stream, buffer) = unsafe {
        let buffer = GrowableBuffer::new(&mut *(*stream).raw);
        (&mut *stream, buffer)
    };
    let mut writer = Writer {
        buffer,
        offset: stream.offset,
        used_bits: stream.numUsedBitsInPartialByte,
    };
    let result = write(&mut writer);
    stream.offset = writer.offset;
    stream.numUsedBitsInPartialByte = writer.used_bits;
    result
}

fn status(result: Result<(), avifResult>) -> avifResult {
    match result {
        Ok(()) => AVIF_RESULT_OK,
        Err(error) => error,
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamCurrent")]
pub unsafe extern "C" fn avifROStreamCurrent(stream: *mut avifROStream) -> *const u8 {
    // SAFETY: see the module documentation.
    unsafe { (*(*stream).raw).data.add((*stream).offset) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamStart")]
pub unsafe extern "C" fn avifROStreamStart(
    stream: *mut avifROStream,
    raw: *mut avifROData,
    diag: *mut avifDiagnostics,
    diagContext: *const c_char,
) {
    // SAFETY: see the module documentation.
    unsafe {
        stream.write(avifROStream {
            raw,
            offset: 0,
            numUsedBitsInPartialByte: 0,
            diag,
            diagContext,
        });
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamHasBytesLeft"
)]
pub unsafe extern "C" fn avifROStreamHasBytesLeft(
    stream: *const avifROStream,
    byteCount: usize,
) -> avifBool {
    // SAFETY: see the module documentation.
    (byteCount <= unsafe { avifROStreamRemainingBytes(stream) }).into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamRemainingBytes"
)]
pub unsafe extern "C" fn avifROStreamRemainingBytes(stream: *const avifROStream) -> usize {
    // SAFETY: see the module documentation.
    unsafe { (*(*stream).raw).size - (*stream).offset }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamOffset")]
pub unsafe extern "C" fn avifROStreamOffset(stream: *const avifROStream) -> usize {
    // SAFETY: see the module documentation.
    unsafe { (*stream).offset }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSetOffset")]
pub unsafe extern "C" fn avifROStreamSetOffset(stream: *mut avifROStream, offset: usize) {
    // SAFETY: see the module documentation.
    unsafe {
        with_reader(stream, |reader| {
            reader.set_offset(offset);
            Ok(())
        })
    };
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSkip")]
pub unsafe extern "C" fn avifROStreamSkip(stream: *mut avifROStream, byteCount: usize) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { with_reader(stream, |reader| reader.skip(byteCount)) }
        .is_some()
        .into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamRead")]
pub unsafe extern "C" fn avifROStreamRead(
    stream: *mut avifROStream,
    data: *mut u8,
    size: usize,
) -> avifBool {
    // SAFETY: see the module documentation.
    let Some(bytes) = (unsafe { with_reader(stream, |reader| reader.read(size)) }) else {
        return AVIF_FALSE;
    };
    // SAFETY: see the module documentation.
    unsafe { data.copy_from_nonoverlapping(bytes.as_ptr(), size) };
    AVIF_TRUE
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadUX8")]
pub unsafe extern "C" fn avifROStreamReadUX8(
    stream: *mut avifROStream,
    v: *mut u64,
    factor: u64,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(v, with_reader(stream, |reader| reader.read_uint(factor))) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU16")]
pub unsafe extern "C" fn avifROStreamReadU16(stream: *mut avifROStream, v: *mut u16) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(v, with_reader(stream, Reader::read_u16)) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadU16Endianness"
)]
pub unsafe extern "C" fn avifROStreamReadU16Endianness(
    stream: *mut avifROStream,
    v: *mut u16,
    littleEndian: avifBool,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe {
        store(
            v,
            with_reader(stream, |reader| {
                let value = reader.read_u16()?;
                Ok(if littleEndian != AVIF_FALSE {
                    value.swap_bytes()
                } else {
                    value
                })
            }),
        )
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU32")]
pub unsafe extern "C" fn avifROStreamReadU32(stream: *mut avifROStream, v: *mut u32) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(v, with_reader(stream, Reader::read_u32)) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadU32Endianness"
)]
pub unsafe extern "C" fn avifROStreamReadU32Endianness(
    stream: *mut avifROStream,
    v: *mut u32,
    littleEndian: avifBool,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe {
        store(
            v,
            with_reader(stream, |reader| {
                let value = reader.read_u32()?;
                Ok(if littleEndian != AVIF_FALSE {
                    value.swap_bytes()
                } else {
                    value
                })
            }),
        )
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamReadU64")]
pub unsafe extern "C" fn avifROStreamReadU64(stream: *mut avifROStream, v: *mut u64) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(v, with_reader(stream, Reader::read_u64)) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifROStreamSkipBits")]
pub unsafe extern "C" fn avifROStreamSkipBits(
    stream: *mut avifROStream,
    bitCount: usize,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { with_reader(stream, |reader| reader.skip_bits(bitCount)) }
        .is_some()
        .into()
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBitsU8"
)]
pub unsafe extern "C" fn avifROStreamReadBitsU8(
    stream: *mut avifROStream,
    v: *mut u8,
    bitCount: usize,
) -> avifBool {
    if bitCount > 8 {
        return AVIF_FALSE;
    }
    // SAFETY: see the module documentation.
    unsafe {
        store(
            v,
            with_reader(stream, |reader| reader.read_bits(bitCount)).map(|bits| bits as u8),
        )
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBitsU16"
)]
pub unsafe extern "C" fn avifROStreamReadBitsU16(
    stream: *mut avifROStream,
    v: *mut u16,
    bitCount: usize,
) -> avifBool {
    if bitCount > 16 {
        return AVIF_FALSE;
    }
    // SAFETY: see the module documentation.
    unsafe {
        store(
            v,
            with_reader(stream, |reader| reader.read_bits(bitCount)).map(|bits| bits as u16),
        )
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBitsU32"
)]
pub unsafe extern "C" fn avifROStreamReadBitsU32(
    stream: *mut avifROStream,
    v: *mut u32,
    bitCount: usize,
) -> avifBool {
    if bitCount > 32 {
        return AVIF_FALSE;
    }
    // SAFETY: see the module documentation.
    unsafe { store(v, with_reader(stream, |reader| reader.read_bits(bitCount))) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadString"
)]
pub unsafe extern "C" fn avifROStreamReadString(
    stream: *mut avifROStream,
    output: *mut c_char,
    outputSize: usize,
) -> avifBool {
    // SAFETY: see the module documentation.
    let Some(string) = (unsafe { with_reader(stream, Reader::read_string) }) else {
        return AVIF_FALSE;
    };
    if !output.is_null() && outputSize != 0 {
        // A string that is too long is cut.
        let length = string.len().min(outputSize - 1);
        // SAFETY: see the module documentation. The output has room for `length`
        // characters and the terminator.
        unsafe {
            output.copy_from_nonoverlapping(string.as_ptr().cast(), length);
            output.add(length).write(0);
        }
    }
    AVIF_TRUE
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBoxHeaderPartial"
)]
pub unsafe extern "C" fn avifROStreamReadBoxHeaderPartial(
    stream: *mut avifROStream,
    header: *mut avifBoxHeader,
    topLevel: avifBool,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe {
        let read = |reader: &mut Reader| reader.read_box_header_partial(topLevel != AVIF_FALSE);
        store(header, with_reader(stream, read))
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadBoxHeader"
)]
pub unsafe extern "C" fn avifROStreamReadBoxHeader(
    stream: *mut avifROStream,
    header: *mut avifBoxHeader,
) -> avifBool {
    // SAFETY: see the module documentation.
    unsafe { store(header, with_reader(stream, Reader::read_box_header)) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadVersionAndFlags"
)]
pub unsafe extern "C" fn avifROStreamReadVersionAndFlags(
    stream: *mut avifROStream,
    version: *mut u8,
    flags: *mut u32,
) -> avifBool {
    // SAFETY: see the module documentation.
    let Some((readVersion, readFlags)) =
        (unsafe { with_reader(stream, Reader::read_version_and_flags) })
    else {
        return AVIF_FALSE;
    };
    // SAFETY: see the module documentation.
    unsafe {
        if !version.is_null() {
            version.write(readVersion);
        }
        if !flags.is_null() {
            flags.write(readFlags);
        }
    }
    AVIF_TRUE
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifROStreamReadAndEnforceVersion"
)]
pub unsafe extern "C" fn avifROStreamReadAndEnforceVersion(
    stream: *mut avifROStream,
    enforcedVersion: u8,
    flags: *mut u32,
) -> avifBool {
    let read = |reader: &mut Reader| reader.read_flags_of_version(enforcedVersion);
    // SAFETY: see the module documentation.
    let Some(readFlags) = (unsafe { with_reader(stream, read) }) else {
        return AVIF_FALSE;
    };
    if !flags.is_null() {
        // SAFETY: see the module documentation.
        unsafe { flags.write(readFlags) };
    }
    AVIF_TRUE
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamStart")]
pub unsafe extern "C" fn avifRWStreamStart(stream: *mut avifRWStream, raw: *mut avifRWData) {
    // SAFETY: see the module documentation.
    unsafe {
        stream.write(avifRWStream {
            raw,
            offset: 0,
            numUsedBitsInPartialByte: 0,
        });
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamOffset")]
pub unsafe extern "C" fn avifRWStreamOffset(stream: *const avifRWStream) -> usize {
    // SAFETY: see the module documentation.
    unsafe { (*stream).offset }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamSetOffset")]
pub unsafe extern "C" fn avifRWStreamSetOffset(stream: *mut avifRWStream, offset: usize) {
    // SAFETY: see the module documentation.
    unsafe { with_writer(stream, |writer| writer.set_offset(offset)) };
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamFinishWrite"
)]
pub unsafe extern "C" fn avifRWStreamFinishWrite(stream: *mut avifRWStream) {
    // SAFETY: see the module documentation.
    unsafe { with_writer(stream, |writer| writer.finish()) };
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWrite")]
pub unsafe extern "C" fn avifRWStreamWrite(
    stream: *mut avifRWStream,
    data: *const c_void,
    size: usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe {
        let data = slice_from_raw(data.cast(), size);
        with_writer(stream, |writer| writer.write(data))
    })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamWriteChars"
)]
pub unsafe extern "C" fn avifRWStreamWriteChars(
    stream: *mut avifRWStream,
    chars: *const c_char,
    size: usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    unsafe { avifRWStreamWrite(stream, chars.cast(), size) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteBox")]
pub unsafe extern "C" fn avifRWStreamWriteBox(
    stream: *mut avifRWStream,
    type_0: *const c_char,
    contentSize: usize,
    marker: *mut avifBoxMarker,
) -> avifResult {
    // SAFETY: see the module documentation.
    unsafe { avifRWStreamWriteFullBox(stream, type_0, contentSize, -1, 0, marker) }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamWriteFullBox"
)]
pub unsafe extern "C" fn avifRWStreamWriteFullBox(
    stream: *mut avifRWStream,
    type_0: *const c_char,
    contentSize: usize,
    version: i32,
    flags: u32,
    marker: *mut avifBoxMarker,
) -> avifResult {
    let versionAndFlags = (version != -1).then_some((version as u8, flags));
    // SAFETY: see the module documentation. The type has four characters.
    let started = unsafe {
        let boxType = type_0.cast::<[u8; 4]>().read();
        with_writer(stream, |writer| {
            writer.start_box(boxType, contentSize, versionAndFlags)
        })
    };
    match started {
        Ok(start) => {
            if !marker.is_null() {
                // SAFETY: see the module documentation.
                unsafe { marker.write(start) };
            }
            AVIF_RESULT_OK
        }
        Err(error) => error,
    }
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamFinishBox")]
pub unsafe extern "C" fn avifRWStreamFinishBox(
    stream: *mut avifRWStream,
    marker: avifBoxMarker,
) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.finish_box(marker)) })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU8")]
pub unsafe extern "C" fn avifRWStreamWriteU8(stream: *mut avifRWStream, v: u8) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.write(&v.to_be_bytes())) })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU16")]
pub unsafe extern "C" fn avifRWStreamWriteU16(stream: *mut avifRWStream, v: u16) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.write(&v.to_be_bytes())) })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU32")]
pub unsafe extern "C" fn avifRWStreamWriteU32(stream: *mut avifRWStream, v: u32) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.write(&v.to_be_bytes())) })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteU64")]
pub unsafe extern "C" fn avifRWStreamWriteU64(stream: *mut avifRWStream, v: u64) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.write(&v.to_be_bytes())) })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRWStreamWriteZeros"
)]
pub unsafe extern "C" fn avifRWStreamWriteZeros(
    stream: *mut avifRWStream,
    byteCount: usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.write_zeros(byteCount)) })
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRWStreamWriteBits")]
pub unsafe extern "C" fn avifRWStreamWriteBits(
    stream: *mut avifRWStream,
    v: u32,
    bitCount: usize,
) -> avifResult {
    // SAFETY: see the module documentation.
    status(unsafe { with_writer(stream, |writer| writer.write_bits(v, bitCount)) })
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
    status(sampletransform::apply(&output, bitDepth, tokens, &inputs))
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
