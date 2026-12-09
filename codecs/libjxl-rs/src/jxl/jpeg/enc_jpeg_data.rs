// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Complete JPEG metadata and parsing bridge from `lib/jxl/jpeg/enc_jpeg_data.{h,cc}`.
//!
//! Translates `Blobs`, `DetectIccProfile`, `GetMarkerPayload`, `DetectBlobs`,
//! `ParseChunkedMarker`, `SetColorEncodingFromJpegData`,
//! `SetChromaSubsamplingFromJpegData`, `SetColorTransformFromJpegData`,
//! `EncodeJPEGData`, `ParseJPG`, and `SetBlobsFromJpegData`.
//! The `JPEGData` field bundle is in `jpeg_data_fields`.

use super::enc_jpeg_data_reader::{JpegReadMode, read_jpeg};
use super::jpeg_data::{AppMarkerType, EXIF_TAG, ICC_PROFILE_TAG, JpegData, XMP_TAG};
use crate::brotli::enc::{
    BrotliEncoderOperation, BrotliEncoderParameter, EncoderInstance,
    brotli_encoder_max_compressed_size,
};
use crate::jxl::base::status::{Status, StatusCode, StatusOr};
use crate::jxl::cms::jxl_cms::get_default_cms;
use crate::jxl::color_encoding_internal::ColorEncoding;
use crate::jxl::enc_aux_out::LayerType;
use crate::jxl::enc_bit_writer::BitWriter;
use crate::jxl::enc_fields::bundle;
use crate::jxl::enc_params::CompressParams;
use crate::jxl::frame_header::{ColorTransform, YCbCrChromaSubsampling};
use crate::jxl::memory_manager_internal::MemoryManagerPtr;

const APP1: u8 = 0xe1;
const APP2: u8 = 0xe2;

/// Optional text/EXIF metadata extracted from a JPEG stream (`jxl::jpeg::Blobs`).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Blobs {
    pub exif: Vec<u8>,
    pub iptc: Vec<u8>,
    pub jhgm: Vec<u8>,
    pub jumbf: Vec<u8>,
    pub xmp: Vec<u8>,
}

/// Detects canonically chunked ICC profiles in APP2 markers and marks them
/// `AppMarkerType::ICC` (`DetectIccProfile`).
fn detect_icc_profile(jpeg_data: &mut JpegData) -> Status {
    if jpeg_data.app_data.len() != jpeg_data.app_marker_type.len() {
        return Err(StatusCode::GenericError);
    }
    let mut num_icc = 0usize;
    let mut num_icc_jpeg = 0usize;
    for i in 0..jpeg_data.app_data.len() {
        let app = &jpeg_data.app_data[i];
        // At least APPn + size; otherwise it should be intermarker-data.
        if app.len() < 3 {
            return Err(StatusCode::GenericError);
        }
        let mut pos = 0usize;
        if app[pos] != APP2 {
            continue;
        }
        pos += 1;
        let tag_length = (usize::from(app[pos]) << 8) + usize::from(app[pos + 1]);
        pos += 2;
        if app.len() != tag_length + 1 {
            return Err(StatusCode::GenericError);
        }
        // Minimum is 2 bytes for tag length itself + signature + 2 bytes for
        // chunk_id and num_chunks.
        if tag_length < 2 + ICC_PROFILE_TAG.len() + 2 {
            continue;
        }
        if &app[pos..pos + ICC_PROFILE_TAG.len()] != ICC_PROFILE_TAG {
            continue;
        }
        pos += ICC_PROFILE_TAG.len();
        let chunk_id = app[pos];
        let num_chunks = app[pos + 1];
        if usize::from(chunk_id) != num_icc + 1 {
            continue;
        }
        if num_icc_jpeg == 0 {
            num_icc_jpeg = usize::from(num_chunks);
        }
        if num_icc_jpeg != usize::from(num_chunks) {
            continue;
        }
        num_icc += 1;
        jpeg_data.app_marker_type[i] = AppMarkerType::ICC;
    }
    if num_icc != num_icc_jpeg {
        return Err(StatusCode::GenericError);
    }
    Ok(())
}

fn get_marker_payload(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 3 {
        return None;
    }
    let hi = usize::from(data[1]);
    let lo = usize::from(data[2]);
    let internal_size = (hi << 8) | lo;
    // Second byte of marker is not counted towards size.
    if internal_size != data.len() - 1 {
        return None;
    }
    Some(&data[3..])
}

/// Detects the first Exif and XMP APP1 markers (`DetectBlobs`).
fn detect_blobs(jpeg_data: &mut JpegData) -> Status {
    if jpeg_data.app_data.len() != jpeg_data.app_marker_type.len() {
        return Err(StatusCode::GenericError);
    }
    let mut have_exif = false;
    let mut have_xmp = false;
    for i in 0..jpeg_data.app_data.len() {
        let marker = &jpeg_data.app_data[i];
        if marker.is_empty() || marker[0] != APP1 {
            continue;
        }
        let Some(payload) = get_marker_payload(marker) else {
            continue;
        };
        if !have_exif && payload.len() > EXIF_TAG.len() && payload.starts_with(EXIF_TAG) {
            jpeg_data.app_marker_type[i] = AppMarkerType::EXIF;
            have_exif = true;
        }
        if !have_xmp && payload.len() >= XMP_TAG.len() && payload.starts_with(XMP_TAG) {
            jpeg_data.app_marker_type[i] = AppMarkerType::XMP;
            have_xmp = true;
        }
    }
    Ok(())
}

fn parse_chunked_marker(
    src: &JpegData,
    marker_type: u8,
    tag: &[u8],
    output: &mut Vec<u8>,
    allow_permutations: bool,
) -> Status {
    output.clear();
    let mut chunks: Vec<&[u8]> = Vec::new();
    let mut presence: Vec<bool> = Vec::new();
    let mut expected_number_of_parts = 0usize;
    let mut is_first_chunk = true;
    let mut ordinal = 0usize;

    for marker in &src.app_data {
        if marker.is_empty() || marker[0] != marker_type {
            continue;
        }
        let Some(mut payload) = get_marker_payload(marker) else {
            continue;
        };
        if payload.len() < tag.len() || &payload[..tag.len()] != tag {
            continue;
        }
        payload = &payload[tag.len()..];
        if payload.len() < 2 {
            return Err(StatusCode::GenericError);
        }
        let index = usize::from(payload[0]);
        let total = usize::from(payload[1]);
        ordinal += 1;
        if !allow_permutations && index != ordinal {
            return Err(StatusCode::GenericError);
        }
        payload = &payload[2..];
        if total == 0 {
            return Err(StatusCode::GenericError);
        }
        if is_first_chunk {
            is_first_chunk = false;
            expected_number_of_parts = total;
            // 1-based indices; 0-th element is unused.
            chunks.resize(total + 1, &[]);
            presence.resize(total + 1, false);
        } else if expected_number_of_parts != total {
            return Err(StatusCode::GenericError);
        }
        if index == 0 || index > total {
            return Err(StatusCode::GenericError);
        }
        if presence[index] {
            return Err(StatusCode::GenericError);
        }
        presence[index] = true;
        chunks[index] = payload;
    }

    for index in 1..=expected_number_of_parts {
        if !presence[index] {
            return Err(StatusCode::GenericError);
        }
        output.extend_from_slice(chunks[index]);
    }
    Ok(())
}

#[inline]
fn is_jpg(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0xd8
}

/// Sets `*color_encoding` from an embedded ICC profile in `jpg`, or defaults
/// to sRGB (gray or RGB depending on component count).
pub fn set_color_encoding_from_jpeg_data(
    jpg: &JpegData,
    color_encoding: &mut ColorEncoding,
) -> Status {
    let mut icc_profile = Vec::new();
    if parse_chunked_marker(jpg, APP2, ICC_PROFILE_TAG, &mut icc_profile, false).is_err() {
        icc_profile.clear();
    }
    if icc_profile.is_empty() {
        let is_gray = jpg.components.len() == 1;
        *color_encoding = ColorEncoding::srgb(is_gray).clone();
    } else {
        // SAFETY: `get_default_cms()` returns a valid `'static` CMS table.
        unsafe { color_encoding.set_icc(&mut icc_profile, Some(get_default_cms())) }?;
    }
    Ok(())
}

pub fn set_chroma_subsampling_from_jpeg_data(
    jpg: &JpegData,
    cs: &mut YCbCrChromaSubsampling,
) -> Status {
    let n = jpg.components.len();
    if n != 1 && n != 3 {
        return Err(StatusCode::GenericError);
    }
    let h = std::array::from_fn(|i| jpg.components[if n == 1 { 0 } else { i }].h_samp_factor as u8);
    let v = std::array::from_fn(|i| jpg.components[if n == 1 { 0 } else { i }].v_samp_factor as u8);
    cs.set(&h, &v)
}

pub fn set_color_transform_from_jpeg_data(
    jpg: &JpegData,
    transform: &mut ColorTransform,
) -> Status {
    let n = jpg.components.len();
    if n != 1 && n != 3 {
        return Err(StatusCode::Unsupported);
    }
    let mut rgb = false;
    if !jpg.marker_order.contains(&0xE0) {
        let mut app_markers = 0;
        let mut i = 0;
        while i < jpg.marker_order.len() {
            if jpg.marker_order[i] & 0xF0 == 0xE0 {
                if app_markers >= jpg.app_data.len() {
                    return Err(StatusCode::GenericError);
                }
                if jpg.marker_order[i] == 0xEE {
                    let data = &jpg.app_data[app_markers];
                    if data.len() == 15 && data[3..8] == *b"Adobe" {
                        rgb = data[14] == 0;
                        break;
                    }
                }
                app_markers += 1;
            }
            i += 1;
        }
        if i == jpg.marker_order.len() {
            rgb = n == 3
                && jpg.components[0].id == u32::from(b'R')
                && jpg.components[1].id == u32::from(b'G')
                && jpg.components[2].id == u32::from(b'B');
        }
    }
    *transform = if !rgb || n == 1 {
        ColorTransform::YCBCR
    } else {
        ColorTransform::NONE
    };
    Ok(())
}

/// Encodes `jpeg_data` into a `jbrd` box payload (`EncodeJPEGData`).
pub fn encode_jpeg_data(
    memory_manager: MemoryManagerPtr,
    jpeg_data: &mut JpegData,
    bytes: &mut Vec<u8>,
    cparams: &CompressParams<'_>,
) -> Status {
    bytes.clear();
    jpeg_data
        .app_marker_type
        .resize(jpeg_data.app_data.len(), AppMarkerType::UNKNOWN);
    detect_icc_profile(jpeg_data)?;
    detect_blobs(jpeg_data)?;

    let mut total_data = 0usize;
    for i in 0..jpeg_data.app_data.len() {
        if jpeg_data.app_marker_type[i] != AppMarkerType::UNKNOWN {
            continue;
        }
        total_data += jpeg_data.app_data[i].len();
    }
    for data in &jpeg_data.com_data {
        total_data += data.len();
    }
    for data in &jpeg_data.inter_marker_data {
        total_data += data.len();
    }
    total_data += jpeg_data.tail_data.len();
    let brotli_capacity = brotli_encoder_max_compressed_size(total_data);

    let mut writer = BitWriter::new_in(memory_manager);
    bundle::write(jpeg_data, &mut writer, LayerType::Header, None)?;
    writer.zero_pad_to_byte();
    {
        let serialized_jpeg_data = writer.take_bytes();
        bytes.reserve(serialized_jpeg_data.len() + brotli_capacity);
        bytes.extend_from_slice(serialized_jpeg_data.as_slice());
    }

    let mut brotli_enc = EncoderInstance::new().ok_or(StatusCode::GenericError)?;
    let mut effort = cparams.brotli_effort;
    if effort < 0 {
        effort = 11 - (cparams.speed_tier as i32);
    }
    brotli_enc.set_parameter(BrotliEncoderParameter::Quality, effort as u32);
    let initial_size = bytes.len();
    brotli_enc.set_parameter(BrotliEncoderParameter::SizeHint, total_data as u32);
    bytes.resize(initial_size + brotli_capacity, 0);
    let mut enc_size = 0usize;

    let mut br_append = |data: &[u8], last: bool| -> Status {
        let mut next_in = data;
        let op = if last {
            BrotliEncoderOperation::Finish
        } else {
            BrotliEncoderOperation::Process
        };
        loop {
            if initial_size + enc_size >= bytes.len() {
                // Guard against upstream's infinite loop if streaming PROCESS+FINISH
                // at q0/q1 exceeds BrotliEncoderMaxCompressedSize.
                bytes.resize(bytes.len() + 64, 0);
            }
            let mut next_out = &mut bytes[initial_size + enc_size..];
            if !brotli_enc.compress_stream(op, &mut next_in, &mut next_out, Some(&mut enc_size)) {
                return Err(StatusCode::GenericError);
            }
            if !brotli_enc.has_more_output() && next_in.is_empty() {
                break;
            }
        }
        Ok(())
    };

    for i in 0..jpeg_data.app_data.len() {
        if jpeg_data.app_marker_type[i] != AppMarkerType::UNKNOWN {
            continue;
        }
        br_append(&jpeg_data.app_data[i], false)?;
    }
    for data in &jpeg_data.com_data {
        br_append(data, false)?;
    }
    for data in &jpeg_data.inter_marker_data {
        br_append(data, false)?;
    }
    br_append(&jpeg_data.tail_data, true)?;
    bytes.resize(initial_size + enc_size, 0);
    Ok(())
}

/// Decodes bytes containing a JPEG codestream into coefficients and metadata
/// for lossless JPEG transcoding (`ParseJPG`).
pub fn parse_jpg(bytes: &[u8]) -> StatusOr<Box<JpegData>> {
    if !is_jpg(bytes) {
        return Err(StatusCode::GenericError);
    }
    let mut jpeg_data = Box::new(JpegData::default());
    read_jpeg(bytes, JpegReadMode::ReadAll, &mut jpeg_data)?;
    Ok(jpeg_data)
}

/// Extracts Exif and XMP blobs from APP1 markers (`SetBlobsFromJpegData`).
pub fn set_blobs_from_jpeg_data(jpeg_data: &JpegData, blobs: &mut Blobs) -> Status {
    for marker in &jpeg_data.app_data {
        if marker.is_empty() || marker[0] != APP1 {
            continue;
        }
        let Some(payload) = get_marker_payload(marker) else {
            continue;
        };
        if payload.len() >= EXIF_TAG.len() && payload.starts_with(EXIF_TAG) && blobs.exif.is_empty()
        {
            blobs.exif.clear();
            blobs.exif.extend_from_slice(&payload[EXIF_TAG.len()..]);
        }
        if payload.len() >= XMP_TAG.len() && payload.starts_with(XMP_TAG) && blobs.xmp.is_empty() {
            blobs.xmp.clear();
            blobs.xmp.extend_from_slice(&payload[XMP_TAG.len()..]);
        }
    }
    Ok(())
}
