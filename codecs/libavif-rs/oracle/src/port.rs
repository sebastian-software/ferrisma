//! The same view of the port as of the original, through its public interface.

use avif::safe::*;

use crate::{Look, Plane};

pub const FORMATS: [PixelFormat; 5] = [
    PixelFormat::None,
    PixelFormat::Yuv444,
    PixelFormat::Yuv422,
    PixelFormat::Yuv420,
    PixelFormat::Yuv400,
];
pub const POSITIONS: [ChromaSamplePosition; 4] = [
    ChromaSamplePosition::Unknown,
    ChromaSamplePosition::Vertical,
    ChromaSamplePosition::Colocated,
    ChromaSamplePosition::Reserved,
];
const CHANNELS: [Channel; 4] = [Channel::Y, Channel::U, Channel::V, Channel::A];

/// The number that the original has for a value.
fn number<T: PartialEq>(values: &[T], value: T) -> u32 {
    values.iter().position(|other| *other == value).unwrap() as u32
}

/// An image with the samples and properties of `look`.
pub fn image(look: &Look) -> Image {
    let (width, height) = look.size;
    let mut image = Image::new(width, height, look.depth, FORMATS[look.format as usize]).unwrap();
    if look.planes[0].is_some() {
        image.allocate_planes(Planes::YUV).unwrap();
    }
    if look.planes[3].is_some() {
        image.allocate_planes(Planes::ALPHA).unwrap();
    }
    image
        .set_yuv_range([YuvRange::Limited, YuvRange::Full][look.range as usize])
        .set_chroma_sample_position(POSITIONS[look.position as usize])
        .set_cicp(Cicp {
            color_primaries: ColorPrimaries(look.cicp.0),
            transfer_characteristics: TransferCharacteristics(look.cicp.1),
            matrix_coefficients: MatrixCoefficients(look.cicp.2),
        })
        .set_alpha_premultiplied(look.premultiplied)
        .set_clli(ContentLightLevelInfo {
            max_cll: look.light.0,
            max_pall: look.light.1,
        });
    if let Some(icc) = &look.icc {
        image.set_icc_profile(icc).unwrap();
    }
    if let Some(exif) = &look.exif {
        image.set_exif(exif).unwrap();
    }
    if let Some(xmp) = &look.xmp {
        image.set_xmp(xmp).unwrap();
    }
    for (channel, plane) in CHANNELS.into_iter().zip(&look.planes) {
        let Some(plane) = plane else { continue };
        let width = image.plane_width(channel) as usize;
        for (y, row) in (0..).zip(plane.chunks_exact(width)) {
            if look.depth > 8 {
                let target = image.plane_row_u16_mut(channel, y).unwrap();
                target.copy_from_slice(row);
            } else {
                let target = image.plane_row_u8_mut(channel, y).unwrap();
                for (target, &sample) in target.iter_mut().zip(row) {
                    *target = sample as u8;
                }
            }
        }
    }
    image
}

/// See [`original::look`](crate::original::look).
pub fn look(image: ImageRef<'_>, rows: u32) -> Look {
    let cicp = image.cicp();
    let light = image.clli();
    Look {
        size: (image.width(), image.height()),
        depth: image.depth(),
        format: number(&FORMATS, image.yuv_format()),
        range: number(&[YuvRange::Limited, YuvRange::Full], image.yuv_range()),
        position: number(&POSITIONS, image.chroma_sample_position()),
        cicp: (
            cicp.color_primaries.0,
            cicp.transfer_characteristics.0,
            cicp.matrix_coefficients.0,
        ),
        light: (light.max_cll, light.max_pall),
        premultiplied: image.alpha_premultiplied(),
        transforms: image.transform_flags().bits(),
        rotation: image.rotation(),
        mirror: image.mirror(),
        icc: image.icc_profile().map(<[u8]>::to_vec),
        exif: image.exif().map(<[u8]>::to_vec),
        xmp: image.xmp().map(<[u8]>::to_vec),
        planes: CHANNELS.map(|channel| plane(image, channel, rows)),
    }
}

fn plane(image: ImageRef<'_>, channel: Channel, rows: u32) -> Option<Plane> {
    if image.plane_width(channel) == 0 || image.plane_row_bytes(channel) == 0 {
        return None;
    }
    let mut samples = Vec::new();
    for y in 0..crate::plane_rows(image.plane_height(channel), image.height(), rows) {
        if image.uses_u16() {
            samples.extend_from_slice(image.plane_row_u16(channel, y).unwrap());
        } else {
            let row = image.plane_row_u8(channel, y).unwrap();
            samples.extend(row.iter().map(|&sample| u16::from(sample)));
        }
    }
    Some(samples)
}

pub fn check<T>(result: &Result<T>) -> crate::Outcome {
    match result {
        Ok(_) => Ok(()),
        Err(error) => Err((error.raw_result(), error.diagnostics().map(Into::into))),
    }
}
