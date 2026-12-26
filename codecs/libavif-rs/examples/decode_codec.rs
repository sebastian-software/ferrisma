//! Decode one still AVIF through the libavif port with a decoder chosen by
//! name: the Rust counterpart of the C `decode_still.c` that
//! `scripts/bench/ci-perf/codec_avif.sh` writes, call for call.
//!
//! ```sh
//! cargo run --release -p ferrisma-libavif --example decode_codec -- aom|dav1d THREADS input.avif output.ppm
//! ```
//!
//! The benchmark uses it for the `port-dav1d` column: the port's dav1d,
//! with the kernels rebuilt so far (ADR 0062); the engine's default AVIF
//! decoder since 2026-11-22 (ADR-0031 amendment; it selected libaom before). Settings: the primary item, one image, nearest chroma
//! upsampling to 8-bit RGB. `elapsed_ms` covers decoder creation, parse,
//! decode and YUV to RGB; reading the input and writing the PPM are outside.
use std::time::Instant;

use avif::safe::{
    ChromaUpsampling, CodecChoice, Decoder, DecoderSource, Result, RgbFormat, RgbImage,
};

fn fail(message: &str) -> ! {
    eprintln!("decode_codec: {message}");
    std::process::exit(1);
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [codec, threads, input, output] = arguments.as_slice() else {
        fail("usage: decode_codec aom|dav1d THREADS input.avif output.ppm");
    };
    let choice = match codec.as_str() {
        "aom" => CodecChoice::Aom,
        "dav1d" => CodecChoice::Dav1d,
        _ => fail("codec must be aom or dav1d"),
    };
    let threads: u32 = threads.parse().unwrap_or_else(|_| fail("threads"));
    let data = std::fs::read(input).unwrap_or_else(|_| fail("read input"));

    let start = Instant::now();
    let rgb = decode(&data, choice, threads).unwrap_or_else(|error| fail(&error.to_string()));
    let elapsed = start.elapsed();

    let (width, height) = (rgb.width(), rgb.height());
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    let rows = rgb.pixels_u8().expect("8 bits");
    for row in rows.chunks(rgb.row_bytes() as usize) {
        ppm.extend_from_slice(&row[..width as usize * 3]);
    }
    std::fs::write(output, ppm).unwrap_or_else(|_| fail("write output"));
    println!(
        "elapsed_ms={:.3} width={width} height={height} codec={codec} threads={threads}",
        elapsed.as_secs_f64() * 1000.0,
    );
}

fn decode(data: &[u8], choice: CodecChoice, threads: u32) -> Result<RgbImage<'static>> {
    let mut decoder = Decoder::new()?;
    decoder
        .set_codec_choice(choice)
        .set_max_threads(threads)
        .set_image_size_limit(u32::MAX)
        .set_image_count_limit(1)
        .set_source(DecoderSource::PrimaryItem)?
        .set_io_memory(data)?;
    decoder.parse()?;
    decoder.nth_image(0)?;
    let image = decoder.image().expect("a decoded image");
    let mut rgb = RgbImage::new(image.width(), image.height(), 8, RgbFormat::Rgb)?;
    rgb.set_chroma_upsampling(ChromaUpsampling::Nearest);
    image.to_rgb(&mut rgb)?;
    Ok(rgb)
}
