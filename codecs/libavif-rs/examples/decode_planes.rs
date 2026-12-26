//! Decode one still AVIF through libavif and the Rust AOM decoder and write
//! the decoded planes and RGB, the counterpart of `tools/decode_still.c` for
//! the SIMD-against-SIMD gate (`tools/check_aom_simd_original.py`).
//!
//! ```sh
//! cargo run --release --example decode_planes -- input.avif planes.raw rgb.raw
//! ```
//!
//! Settings follow `crates/ferrisma-avif-read`: the AOM decoder, one thread,
//! the primary item. `planes.raw` holds the Y, U, V and alpha planes row by row
//! without padding (two bytes per sample, native order, above 8 bits);
//! `rgb.raw` holds `avifImageYUVToRGB` with nearest chroma upsampling, RGB or
//! RGBA, 8-bit for 8-bit images and 16-bit otherwise.
use avif::safe::{
    Channel, ChromaUpsampling, CodecChoice, Decoder, DecoderSource, PixelFormat, RgbFormat,
    RgbImage,
};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [input, planes_path, rgb_path] = arguments.as_slice() else {
        panic!("usage: decode_planes input.avif planes.raw rgb.raw");
    };
    let bytes = std::fs::read(input).expect("read input");
    let mut decoder = Decoder::new().expect("decoder");
    decoder
        .set_codec_choice(CodecChoice::Aom)
        .set_max_threads(1)
        .set_image_size_limit(u32::MAX)
        .set_image_count_limit(1)
        .set_source(DecoderSource::PrimaryItem)
        .and_then(|decoder| decoder.set_io_memory(&bytes))
        .expect("settings");
    decoder.parse().expect("parse");
    decoder.nth_image(0).expect("decode");
    let image = decoder.image().expect("a decoded image");

    let mut planes = Vec::new();
    for channel in [Channel::Y, Channel::U, Channel::V, Channel::A] {
        if let Some(plane) = image.plane(channel) {
            for y in 0..plane.height() {
                planes.extend_from_slice(plane.row(y).expect("a row of the plane"));
            }
        }
    }
    std::fs::write(planes_path, planes).expect("write planes");

    let alpha = image.has_alpha_plane();
    let format = if alpha {
        RgbFormat::Rgba
    } else {
        RgbFormat::Rgb
    };
    let depth = if image.depth() > 8 { 16 } else { 8 };
    let mut rgb = RgbImage::new(image.width(), image.height(), depth, format).expect("RGB image");
    rgb.set_chroma_upsampling(ChromaUpsampling::Nearest);
    image.to_rgb(&mut rgb).expect("YUV to RGB");
    // Owned images have no padding between their rows.
    let out = match (rgb.pixels_u8(), rgb.pixels_u16()) {
        (Some(samples), _) => samples.to_vec(),
        (_, Some(samples)) => samples.iter().flat_map(|v| v.to_ne_bytes()).collect(),
        _ => unreachable!("RGB images have 8 or 16 bits"),
    };
    std::fs::write(rgb_path, out).expect("write rgb");
    println!(
        "width={} height={} depth={} format={} alpha={}",
        image.width(),
        image.height(),
        image.depth(),
        // The numbers of libavif, as `tools/decode_still.c` writes them.
        match image.yuv_format() {
            PixelFormat::None => 0,
            PixelFormat::Yuv444 => 1,
            PixelFormat::Yuv422 => 2,
            PixelFormat::Yuv420 => 3,
            PixelFormat::Yuv400 => 4,
        },
        i32::from(alpha)
    );
}
