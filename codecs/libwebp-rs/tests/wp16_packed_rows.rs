//! The bounded packed-row API uses the same conversion as complete decoding.

use webp::api::decode::{
    ColorMode, Config, DecodeError, Output, Plane, decode, decode_into, decode_lossy_rows,
    lossy_rows_scratch_size,
};
use webp::api::encode::{
    Config as EncodeConfig, Encoder, Picture, PixelLayout, PixelRows, SampleForm,
};

const WIDTH: u32 = 545;
const HEIGHT: u32 = 73;

fn fixture(alpha: bool, compressed: bool) -> Vec<u8> {
    let (layout, channels) = if alpha {
        (PixelLayout::Rgba, 4)
    } else {
        (PixelLayout::Rgb, 3)
    };
    let mut samples = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            samples.extend([
                u8::try_from((x * 7 + y * 13) % 256).unwrap(),
                u8::try_from((x * y) % 256).unwrap(),
                u8::try_from((x * 17 + y * 19) % 256).unwrap(),
            ]);
            if alpha {
                samples.push(u8::try_from((x + 2 * y) % 8 * 32).unwrap());
            }
        }
    }
    let mut picture = Picture::import(
        PixelRows {
            layout,
            data: &samples,
            width: WIDTH,
            height: HEIGHT,
            stride: WIDTH as usize * channels,
        },
        SampleForm::Yuva,
    )
    .unwrap();
    let mut raw = *EncodeConfig::new().as_raw();
    raw.alpha_compression = i32::from(compressed);
    Encoder::new(&EncodeConfig::from(raw))
        .encode(&mut picture)
        .unwrap()
}

#[test]
fn packed_rows_match_complete_decode_and_reuse_a_bounded_block() {
    for (alpha, compressed, mode) in [
        (false, false, ColorMode::Rgb),
        (false, false, ColorMode::Rgba),
        (true, false, ColorMode::Rgba),
        (true, true, ColorMode::Rgba),
    ] {
        let file = fixture(alpha, compressed);
        for multithreaded in [false, true] {
            let mut scratch = vec![0; lossy_rows_scratch_size(WIDTH, mode).unwrap()];
            for height in [1, 2, 15, 16, 17, 24, 25, 55, HEIGHT] {
                let config = Config::new(mode)
                    .crop(0, 0, WIDTH, height)
                    .multithreaded(multithreaded);
                let reference = decode(&file, &config).unwrap();
                let reference = reference.rows().unwrap();
                let mut next = 0;
                let mut first_address = usize::MAX;
                let mut last_address = 0;
                decode_lossy_rows(
                    &file,
                    mode,
                    height,
                    multithreaded,
                    &mut scratch,
                    |y, samples| {
                        assert_eq!(y, next);
                        assert_eq!(
                            samples,
                            reference.row(y).unwrap(),
                            "{mode:?} alpha={alpha} compressed={compressed} height={height} row={y}"
                        );
                        next += 1;
                        let address = samples.as_ptr() as usize;
                        first_address = first_address.min(address);
                        last_address = last_address.max(address);
                        true
                    },
                )
                .unwrap();
                assert_eq!(next, height);
                assert!(last_address - first_address < 26 * reference.row_len());
            }
        }
    }
}

#[test]
fn cancelling_prevents_further_rows_and_returns_user_abort() {
    for (alpha, mode) in [(false, ColorMode::Rgb), (true, ColorMode::Rgba)] {
        let file = fixture(alpha, true);
        let mut scratch = vec![0; lossy_rows_scratch_size(WIDTH, mode).unwrap()];
        for multithreaded in [false, true] {
            for stop in [0, 17, HEIGHT - 1] {
                let mut seen = 0;
                let error =
                    decode_lossy_rows(&file, mode, HEIGHT, multithreaded, &mut scratch, |y, _| {
                        assert_eq!(y, seen);
                        seen += 1;
                        y < stop
                    });
                assert_eq!(error, Err(DecodeError::UserAbort));
                assert_eq!(seen, stop + 1);
            }
        }
    }
}

#[test]
fn invalid_inputs_match_decode_into_and_validate_scratch() {
    let mode = ColorMode::Rgb;
    let file = fixture(false, false);
    let stride = WIDTH as usize * 3;
    let required = lossy_rows_scratch_size(WIDTH, mode).unwrap();
    let mut scratch = vec![0; required];
    let mut output = vec![0; stride * HEIGHT as usize];
    let animated = include_bytes!("../../../tests/fixtures/decoder-work/animated.webp");
    for (data, height) in [
        (file.as_slice(), 0),
        (file.as_slice(), HEIGHT + 1),
        (file.as_slice(), u32::MAX),
        (&file[..3], HEIGHT),
        (&file[..file.len() - 3], HEIGHT),
        (animated.as_slice(), HEIGHT),
    ] {
        let config = Config::new(mode).crop(0, 0, WIDTH, height);
        let error = decode_into(
            data,
            &config,
            Output::Rows {
                data: &mut output,
                stride,
            },
        )
        .unwrap_err();
        assert_eq!(
            decode_lossy_rows(data, mode, height, false, &mut scratch, |_, _| {
                unreachable!("invalid input reached the callback");
            }),
            Err(error)
        );
    }
    let too_short = required - 1;
    assert_eq!(
        decode_lossy_rows(
            &file,
            mode,
            HEIGHT,
            false,
            &mut scratch[..too_short],
            |_, _| true
        ),
        Err(DecodeError::BufferTooShort {
            plane: Plane::Rows,
            len: too_short,
            needed: required
        })
    );
    assert_eq!(
        lossy_rows_scratch_size(16_384, mode),
        Err(DecodeError::InvalidParameter { name: "width" })
    );
    assert_eq!(
        lossy_rows_scratch_size(WIDTH, ColorMode::Yuv),
        Err(DecodeError::InvalidParameter { name: "mode" })
    );
}
