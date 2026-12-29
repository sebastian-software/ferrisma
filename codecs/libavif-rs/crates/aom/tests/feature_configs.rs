//! Integration tests validating `ferrisma-libaom` under encode-only,
//! decode-only, and combined feature configurations (issue #152).

use aom::{BUILD_CONFIG, VERSION, VERSION_CODE};

#[test]
fn version_and_build_config_are_always_available() {
    assert!(VERSION_CODE > 0);
    assert!(!VERSION.is_empty());
    assert!(!BUILD_CONFIG.is_empty());
}

#[cfg(feature = "encode")]
#[test]
fn encode_interface_initializes_and_emits_frame_packet() {
    use aom::{EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat, Usage};

    let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg.set_size(16, 16).set_limit(1).set_lag_in_frames(0);
    let mut encoder = Encoder::open(&cfg).unwrap();

    let y = vec![128u8; 16 * 16];
    let u = vec![128u8; 8 * 8];
    let v = vec![128u8; 8 * 8];
    let frame = Frame::from_u8(16, 16, PixelFormat::I420, [&y, &u, &v], [16, 8, 8]).unwrap();

    let mut packet_bytes = 0usize;
    {
        let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(frame_pkt) = pkt {
                packet_bytes += frame_pkt.data.len();
            }
        }
    }
    {
        let mut packets = encoder.flush(-1, 0, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(frame_pkt) = pkt {
                packet_bytes += frame_pkt.data.len();
            }
        }
    }
    assert!(packet_bytes > 0, "expected non-empty encoded AV1 frame");
}

#[cfg(feature = "decode")]
#[test]
fn decode_interface_initializes_cleanly() {
    use aom::{DecodeConfig, Decoder};

    let _decoder = Decoder::open(DecodeConfig {
        threads: 1,
        allow_lowbitdepth: true,
    })
    .unwrap();
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn combined_encode_then_decode_roundtrip() {
    use aom::{
        DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat,
        Usage,
    };

    let mut enc_cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    enc_cfg.set_size(16, 16).set_limit(1).set_lag_in_frames(0);
    let mut encoder = Encoder::open(&enc_cfg).unwrap();

    let y = vec![200u8; 16 * 16];
    let u = vec![128u8; 8 * 8];
    let v = vec![128u8; 8 * 8];
    let frame = Frame::from_u8(16, 16, PixelFormat::I420, [&y, &u, &v], [16, 8, 8]).unwrap();

    let mut bitstream = Vec::new();
    {
        let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(frame_pkt) = pkt {
                bitstream.extend_from_slice(frame_pkt.data);
            }
        }
    }
    {
        let mut packets = encoder.flush(-1, 0, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(frame_pkt) = pkt {
                bitstream.extend_from_slice(frame_pkt.data);
            }
        }
    }
    assert!(!bitstream.is_empty());
    drop(encoder);

    let mut decoder = Decoder::open(DecodeConfig {
        threads: 1,
        allow_lowbitdepth: true,
    })
    .unwrap();
    decoder.decode(&bitstream).unwrap();
    let decoded = decoder.next_picture().expect("decoded picture");
    assert_eq!(decoded.width(), 16);
    assert_eq!(decoded.height(), 16);
    assert_eq!(decoded.format(), Some(PixelFormat::I420));
}
