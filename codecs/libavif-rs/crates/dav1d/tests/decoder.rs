//! The interface of the decoder, with images of libavif's tests. The comparison with the original
//! is in `ferrisma-libavif-oracle`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use dav1d::{
    parse_sequence_header, Decoder, Error, Events, Picture, PixelLayout, Settings, MAX_THREADS,
};

/// With 8, 10 and 12 bits
const IMAGES: [(&str, u8); 3] = [
    ("colors_sdr_srgb.avif", 8),
    ("colors_hdr_p3.avif", 10),
    ("weld_sato_12B_8B_q0.avif", 12),
];

/// The data of all images in a file
fn image_data(name: &str) -> Vec<u8> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/libavif/tests/data");
    let file = std::fs::read(directory.join(name)).unwrap();
    let mut rest = &file[..];
    loop {
        let size = match u32::from_be_bytes(rest[..4].try_into().unwrap()) {
            0 => rest.len(),
            size => size as usize,
        };
        let (data, next) = rest.split_at(size);
        if &data[4..8] == b"mdat" {
            return data[8..].to_vec();
        }
        rest = next;
    }
}

fn one_thread() -> Settings {
    Settings {
        threads: 1,
        ..Settings::default()
    }
}

fn decode(packets: &[Vec<u8>], settings: Settings) -> Vec<Picture> {
    let mut decoder = Decoder::open(settings).unwrap();
    let mut pictures = Vec::new();
    for (index, packet) in packets.iter().enumerate() {
        while !decoder.send(packet, index as i64).unwrap() {
            pictures.extend(decoder.picture().unwrap());
        }
    }
    while let Some(picture) = decoder.drain().unwrap() {
        pictures.push(picture);
    }
    pictures
}

fn samples(picture: &Picture) -> Vec<u8> {
    let mut samples = Vec::new();
    for index in 0..3 {
        let rows = picture.plane(index).map_or(0, |plane| plane.height);
        for row in 0..rows {
            samples.extend_from_slice(picture.row(index, row).unwrap());
        }
    }
    samples
}

#[test]
fn threads_do_not_change_the_pictures() {
    for (name, depth) in IMAGES {
        let packets = vec![image_data(name); 5];
        let expected = decode(&packets, one_thread());
        assert_eq!(expected.len(), packets.len());
        assert_eq!(expected[0].bit_depth(), depth);
        for (threads, max_frame_delay) in [(2, 1), (2, 2), (4, 2), (4, 4)] {
            let settings = Settings {
                threads,
                max_frame_delay,
                ..Settings::default()
            };
            let pictures = decode(&packets, settings);
            assert_eq!(pictures.len(), packets.len());
            for (index, (picture, expected)) in pictures.iter().zip(&expected).enumerate() {
                assert_eq!(picture.timestamp(), index as i64);
                assert_eq!(picture.frame_header(), expected.frame_header());
                assert!(samples(picture) == samples(expected), "{name}");
            }
        }
    }
}

#[test]
fn drain_returns_all_pictures() {
    let packets = vec![image_data(IMAGES[0].0); 8];
    for max_frame_delay in [0, 1, 2, 4] {
        for count in 1..=packets.len() {
            let settings = Settings {
                threads: 4,
                max_frame_delay,
                ..Settings::default()
            };
            assert_eq!(decode(&packets[..count], settings).len(), count);
        }
    }
}

#[test]
fn only_drain_waits_for_the_threads() {
    let mut decoder = Decoder::open(Settings {
        threads: 4,
        max_frame_delay: 4,
        ..Settings::default()
    })
    .unwrap();
    assert_eq!(decoder.send(&image_data(IMAGES[0].0), 5), Ok(true));
    for _ in 0..3 {
        assert!(decoder.picture().unwrap().is_none());
    }
    assert_eq!(decoder.drain().unwrap().unwrap().timestamp(), 5);
    assert!(decoder.drain().unwrap().is_none());
}

#[test]
fn a_picture_does_not_need_the_decoder() {
    let packet = image_data(IMAGES[0].0);
    let picture = decode(std::slice::from_ref(&packet), one_thread())
        .pop()
        .unwrap();
    let expected = decode(&[packet], one_thread()).pop().unwrap();
    assert_eq!(picture.sequence_header(), expected.sequence_header());
    let samples_of_picture = thread::spawn(move || samples(&picture)).join().unwrap();
    assert!(samples_of_picture == samples(&expected));
}

#[test]
fn planes_have_the_size_of_the_layout() {
    for (name, depth) in IMAGES {
        let picture = decode(&[image_data(name)], one_thread()).pop().unwrap();
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let luma = picture.plane(0).unwrap();
        assert_eq!((luma.width, luma.height), (width, height));
        let bytes = if depth > 8 { 2 } else { 1 };
        assert_eq!(picture.row(0, height - 1).unwrap().len(), width * bytes);
        let expected = match picture.layout() {
            PixelLayout::I400 => None,
            PixelLayout::I420 => Some((width.div_ceil(2), height.div_ceil(2))),
            PixelLayout::I422 => Some((width.div_ceil(2), height)),
            PixelLayout::I444 => Some((width, height)),
        };
        for index in [1, 2] {
            let size = picture
                .plane(index)
                .map(|plane| (plane.width, plane.height));
            assert_eq!(size, expected, "{name}");
        }
    }
}

#[test]
fn data_with_two_pictures_waits_for_the_first_one() {
    let mut packet = image_data(IMAGES[0].0);
    packet.extend(packet.clone());
    let mut decoder = Decoder::open(one_thread()).unwrap();
    assert_eq!(decoder.send(&packet, 1), Ok(true));
    // This is not lost, because the decoder does not take it.
    assert_eq!(decoder.send(&packet, 2), Ok(false));
    assert_eq!(decoder.picture().unwrap().unwrap().timestamp(), 1);
    assert_eq!(decoder.picture().unwrap().unwrap().timestamp(), 1);
    assert!(decoder.picture().unwrap().is_none());
    assert_eq!(decoder.send(&packet, 2), Ok(true));
    assert_eq!(decoder.picture().unwrap().unwrap().timestamp(), 2);

    decoder.flush();
    assert!(decoder.picture().unwrap().is_none());
    assert_eq!(decoder.send(&packet, 3), Ok(true));
    assert_eq!(decoder.picture().unwrap().unwrap().timestamp(), 3);
}

#[test]
fn events_belong_to_the_stream() {
    let packet = image_data(IMAGES[0].0);
    let mut decoder = Decoder::open(one_thread()).unwrap();
    for new_sequence in [true, false] {
        assert_eq!(decoder.send(&packet, 0), Ok(true));
        assert!(decoder.picture().unwrap().is_some());
        let events = Events {
            new_sequence,
            new_operating_parameters: false,
        };
        assert_eq!(decoder.take_events(), events);
        assert_eq!(decoder.take_events(), Events::default());
    }
}

#[test]
fn errors_say_what_is_wrong() {
    let is_invalid = |settings| Decoder::open(settings).err() == Some(Error::Invalid);
    assert!(is_invalid(Settings {
        threads: MAX_THREADS + 1,
        ..Settings::default()
    }));
    assert!(is_invalid(Settings {
        max_frame_delay: MAX_THREADS + 1,
        ..Settings::default()
    }));
    assert!(is_invalid(Settings {
        operating_point: 32,
        ..Settings::default()
    }));

    let messages = Arc::new(Mutex::new(String::new()));
    let log = Arc::clone(&messages);
    let mut decoder = Decoder::open(Settings {
        frame_size_limit: 1,
        logger: Some(Box::new(move |message| {
            log.lock().unwrap().push_str(message);
        })),
        ..one_thread()
    })
    .unwrap();
    assert_eq!(decoder.send(&[], 0), Err(Error::Invalid));
    let packet = image_data(IMAGES[0].0);
    assert_eq!(decoder.send(&packet, 0), Err(Error::TooLarge));
    assert_eq!(decoder.take_error_timestamp(), None);
    // A sequence header that is not complete
    assert_eq!(decoder.send(&[0x0a, 5], 7), Err(Error::Invalid));
    assert_eq!(decoder.take_error_timestamp(), Some(7));
    assert_eq!(decoder.take_error_timestamp(), None);
    drop(decoder);
    let messages = messages.lock().unwrap();
    assert!(messages.contains("exceeds limit 1\n"), "{messages}");
}

#[test]
fn a_sequence_header_needs_no_decoder() {
    let packet = image_data(IMAGES[1].0);
    let header = parse_sequence_header(&packet).unwrap();
    let picture = decode(&[packet], one_thread()).pop().unwrap();
    assert_eq!(&header, picture.sequence_header());
    // Only a temporal delimiter
    assert_eq!(parse_sequence_header(&[0x12, 0]), Err(Error::NotFound));
    assert_eq!(parse_sequence_header(&[]), Err(Error::Invalid));
}
