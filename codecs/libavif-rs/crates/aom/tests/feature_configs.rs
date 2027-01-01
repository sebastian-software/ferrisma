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

#[cfg(feature = "encode")]
#[test]
fn size_changes_require_zero_lag() {
    use aom::{EncodeConfig, EncodeFlags, Encoder, ErrorCode, Frame, Packet, PixelFormat, Usage};

    let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
    cfg.set_size(32, 32).set_lag_in_frames(1);
    let mut encoder = Encoder::open(&cfg).unwrap();
    let y = [128; 32 * 32];
    let uv = [128; 16 * 16];
    let frame = Frame::from_u8(32, 32, PixelFormat::I420, [&y, &uv, &uv], [32, 16, 16]).unwrap();
    let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
    assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == 0));

    let mut smaller = cfg;
    smaller.set_size(24, 24);
    let error = encoder.set_config(&smaller).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidParam);
    assert_eq!(
        error.detail(),
        Some("Cannot change width or height after initialization")
    );
    let mut packets = encoder.encode(&frame, 1, 1, EncodeFlags::NONE).unwrap();
    assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == 1));

    cfg.set_lag_in_frames(0);
    smaller.set_lag_in_frames(0);
    let mut encoder = Encoder::open(&cfg).unwrap();
    encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
    encoder.set_config(&smaller).unwrap();
    let frame = Frame::from_u8(24, 24, PixelFormat::I420, [&y, &uv, &uv], [32, 16, 16]).unwrap();
    let mut packets = encoder.encode(&frame, 1, 1, EncodeFlags::NONE).unwrap();
    assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == 1));
}

#[cfg(feature = "encode")]
#[test]
fn allintra_deltaq_refuses_frames_outside_sequence_limits() {
    use aom::{
        EncodeConfig, EncodeFlags, Encoder, EncoderControl, ErrorCode, Frame, Packet, PixelFormat,
        Usage,
    };

    let plane = [128; 64 * 64];
    let initial = Frame::from_u8(32, 32, PixelFormat::I420, [&plane; 3], [32, 16, 16]).unwrap();
    let larger = Frame::from_u8(64, 64, PixelFormat::I420, [&plane; 3], [64, 32, 32]).unwrap();
    let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg.set_size(32, 32);
    let mut larger_cfg = cfg;
    larger_cfg.set_size(64, 64);

    for mode in [3, 4] {
        let mut encoder = Encoder::open(&cfg).unwrap();
        encoder
            .set_control(EncoderControl::DeltaqMode(mode))
            .unwrap();
        let mut packets = encoder.encode(&initial, 0, 1, EncodeFlags::NONE).unwrap();
        assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == 0));

        encoder.set_config(&larger_cfg).unwrap();
        let error = encoder
            .encode(&larger, 1, 1, EncodeFlags::NONE)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::UnsupportedBitstream);
        assert_eq!(
            error.detail(),
            Some("Frame dimensions are larger than the maximum values")
        );

        encoder.set_config(&cfg).unwrap();
        let mut packets = encoder.encode(&initial, 1, 1, EncodeFlags::NONE).unwrap();
        assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == 1));
    }
}

#[cfg(feature = "encode")]
#[test]
fn queued_frames_keep_their_chroma_subsampling() {
    use aom::{EncodeConfig, EncodeFlags, Encoder, ErrorCode, Frame, Packet, PixelFormat, Usage};

    let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
    cfg.set_size(32, 32)
        .set_lag_in_frames(19)
        .set_profile(2)
        .set_bit_depth(12);
    let mut encoder = Encoder::open(&cfg).unwrap();
    let y = [2048; 32 * 32];
    let uv = [2048; 32 * 32];
    let frame = Frame::from_u16(32, 32, PixelFormat::I420, [&y, &uv, &uv], [32, 16, 16]).unwrap();
    let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
    assert!(packets.next_packet().is_none());

    for (format, stride) in [(PixelFormat::I422, 16), (PixelFormat::I444, 32)] {
        let changed = Frame::from_u16(32, 32, format, [&y, &uv, &uv], [32, stride, stride]).unwrap();
        let error = encoder
            .encode(&changed, 1, 1, EncodeFlags::NONE)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidParam);
        assert_eq!(
            error.detail(),
            Some("Cannot change chroma subsampling while frames are queued")
        );
    }

    encoder.encode(&frame, 1, 1, EncodeFlags::NONE).unwrap();
    for pts in 0..2 {
        let mut packets = encoder.flush(2, 1, EncodeFlags::NONE).unwrap();
        assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == pts));
    }
    assert!(encoder
        .flush(2, 1, EncodeFlags::NONE)
        .unwrap()
        .next_packet()
        .is_none());
}

#[cfg(feature = "encode")]
#[test]
fn queued_frames_keep_their_profile_and_monochrome_configuration() {
    use aom::{EncodeConfig, EncodeFlags, Encoder, ErrorCode, Frame, Packet, PixelFormat, Usage};

    let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
    cfg.set_size(32, 32).set_lag_in_frames(19).set_profile(1);
    let mut encoder = Encoder::open(&cfg).unwrap();
    let plane = [128; 32 * 32];
    let frame = Frame::from_u8(32, 32, PixelFormat::I444, [&plane; 3], [32; 3]).unwrap();
    let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
    assert!(packets.next_packet().is_none());

    let mut other_profile = cfg;
    other_profile.set_profile(0);
    let mut monochrome = cfg;
    monochrome.set_monochrome(true);
    for changed in [other_profile, monochrome] {
        let error = encoder.set_config(&changed).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidParam);
        assert_eq!(
            error.detail(),
            Some("Cannot change profile or monochrome while frames are queued")
        );
    }

    let mut packets = encoder.flush(1, 1, EncodeFlags::NONE).unwrap();
    assert!(matches!(packets.next_packet(), Some(Packet::Frame(frame)) if frame.pts == 0));
    assert!(encoder
        .flush(1, 1, EncodeFlags::NONE)
        .unwrap()
        .next_packet()
        .is_none());
    encoder.set_config(&other_profile).unwrap();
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
    let decoded = decoder.next_picture().unwrap().expect("decoded picture");
    assert_eq!(decoded.width(), 16);
    assert_eq!(decoded.height(), 16);
    assert_eq!(decoded.format(), Some(PixelFormat::I420));
    let y_plane = decoded.plane(0).expect("Y plane");
    assert_eq!(y_plane.width(), 16);
    assert_eq!(y_plane.height(), 16);
    assert!(y_plane.stride() >= 16);
    assert_eq!(y_plane.sample_bytes(), 1);
    assert!(!y_plane.is_high_bit_depth());
    assert_eq!(y_plane.row(0).len(), 16);
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn monochrome_i400_roundtrip_and_format_mismatch_rejection() {
    use aom::{
        DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, ErrorCode, Frame, Packet,
        PixelFormat, Usage,
    };

    let y = vec![180u8; 32 * 32];
    let u = vec![128u8; 16 * 16];
    let v = vec![128u8; 16 * 16];
    let mono_frame = Frame::from_u8(32, 32, PixelFormat::I400, [&y, &[], &[]], [32, 0, 0]).unwrap();
    let color_frame =
        Frame::from_u8(32, 32, PixelFormat::I420, [&y, &u, &v], [32, 16, 16]).unwrap();

    // Default color config (monochrome == false) must reject I400 instead of silently
    // corrupting it into I420 with zeroed chroma planes.
    let mut color_cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    color_cfg.set_size(32, 32).set_limit(2).set_lag_in_frames(0);
    assert!(!color_cfg.monochrome());
    let mut encoder = Encoder::open(&color_cfg).unwrap();
    let err = encoder
        .encode(&mono_frame, 0, 1, EncodeFlags::NONE)
        .err()
        .expect("I400 frame must be rejected when monochrome == false");
    assert_eq!(err.code(), ErrorCode::InvalidParam);

    // A matching color frame succeeds before reconfiguration.
    {
        let mut packets = encoder.encode(&color_frame, 0, 1, EncodeFlags::NONE).unwrap();
        while packets.next_packet().is_some() {}
    }

    // Reconfiguring the encoder to monochrome == true flips which frame format is accepted.
    color_cfg.set_monochrome(true);
    encoder.set_config(&color_cfg).unwrap();
    let err = encoder
        .encode(&color_frame, 1, 1, EncodeFlags::NONE)
        .err()
        .expect("I420 frame must be rejected after set_config(monochrome = true)");
    assert_eq!(err.code(), ErrorCode::InvalidParam);
    {
        let mut packets = encoder.encode(&mono_frame, 1, 1, EncodeFlags::NONE).unwrap();
        while packets.next_packet().is_some() {}
    }
    drop(encoder);

    // Monochrome encoder opened with monochrome == true rejects color frames and round-trips I400.
    for bit_depth in [8u32, 10u32] {
        let mut mono_cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
        mono_cfg
            .set_size(32, 32)
            .set_bit_depth(bit_depth)
            .set_monochrome(true)
            .set_limit(1)
            .set_lag_in_frames(0);
        let mut enc = Encoder::open(&mono_cfg).unwrap();

        if bit_depth == 8 {
            let err = enc
                .encode(&color_frame, 0, 1, EncodeFlags::NONE)
                .err()
                .expect("I420 frame must be rejected when monochrome == true");
            assert_eq!(err.code(), ErrorCode::InvalidParam);
        } else {
            let y16 = vec![600u16; 32 * 32];
            let u16p = vec![512u16; 16 * 16];
            let v16p = vec![512u16; 16 * 16];
            let color10 =
                Frame::from_u16(32, 32, PixelFormat::I420, [&y16, &u16p, &v16p], [32, 16, 16])
                    .unwrap();
            let err = enc
                .encode(&color10, 0, 1, EncodeFlags::NONE)
                .err()
                .expect("10-bit I420 frame must be rejected when monochrome == true");
            assert_eq!(err.code(), ErrorCode::InvalidParam);
        }

        let mut bitstream = Vec::new();
        if bit_depth == 8 {
            let mut packets = enc.encode(&mono_frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    bitstream.extend_from_slice(fp.data);
                }
            }
        } else {
            let y16 = vec![600u16; 32 * 32];
            let mono10 =
                Frame::from_u16(32, 32, PixelFormat::I400, [&y16, &[], &[]], [32, 0, 0]).unwrap();
            let mut packets = enc.encode(&mono10, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    bitstream.extend_from_slice(fp.data);
                }
            }
        }
        {
            let mut packets = enc.flush(-1, 0, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    bitstream.extend_from_slice(fp.data);
                }
            }
        }
        assert!(!bitstream.is_empty());

        let mut dec = Decoder::open(DecodeConfig::default()).unwrap();
        dec.decode(&bitstream).unwrap();
        let pic = dec
            .next_picture()
            .unwrap()
            .expect("decoded monochrome picture");
        assert!(pic.monochrome());
        assert_eq!(pic.format(), Some(PixelFormat::I400));
        assert_eq!(pic.bit_depth(), bit_depth);
        assert!(pic.plane(1).is_none());
        assert!(pic.plane(2).is_none());
        let y_plane = pic.plane(0).expect("monochrome Y plane");
        assert_eq!(y_plane.width(), 32);
        assert_eq!(y_plane.height(), 32);
        assert_eq!(y_plane.is_high_bit_depth(), bit_depth > 8);
        assert_eq!(y_plane.sample_bytes(), if bit_depth > 8 { 2 } else { 1 });
        assert_eq!(y_plane.row(31).len(), 32 * y_plane.sample_bytes());
    }
}

#[cfg(all(feature = "encode", feature = "decode"))]
#[test]
fn tightly_sized_padded_stride_frames_encode_and_decode_cleanly() {
    use aom::{
        DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat,
        Usage,
    };

    // 8-bit 17x13 I420 with stride > width and exact minimal slice lengths:
    // (height - 1) * stride + width (no trailing padding after the final row).
    let (w, h) = (17usize, 13usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let (y_stride, uv_stride) = (23usize, 13usize);
    let y8 = vec![140u8; (h - 1) * y_stride + w];
    let u8p = vec![128u8; (ch - 1) * uv_stride + cw];
    let v8p = vec![128u8; (ch - 1) * uv_stride + cw];
    let frame8 = Frame::from_u8(
        w as u32,
        h as u32,
        PixelFormat::I420,
        [&y8, &u8p, &v8p],
        [y_stride, uv_stride, uv_stride],
    )
    .unwrap();

    let mut cfg8 = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg8.set_size(w as u32, h as u32)
        .set_limit(1)
        .set_lag_in_frames(0);
    let mut enc8 = Encoder::open(&cfg8).unwrap();
    let mut bs8 = Vec::new();
    {
        let mut packets = enc8.encode(&frame8, 0, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bs8.extend_from_slice(fp.data);
            }
        }
    }
    {
        let mut packets = enc8.flush(-1, 0, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bs8.extend_from_slice(fp.data);
            }
        }
    }
    let mut dec8 = Decoder::open(DecodeConfig::default()).unwrap();
    dec8.decode(&bs8).unwrap();
    let pic8 = dec8
        .next_picture()
        .unwrap()
        .expect("decoded 8-bit tight frame");
    assert_eq!((pic8.width(), pic8.height()), (w as u32, h as u32));

    // 10-bit 17x13 I420 with stride > width and exact minimal u16 slice lengths.
    let (y_stride16, uv_stride16) = (20usize, 12usize);
    let y16 = vec![512u16; (h - 1) * y_stride16 + w];
    let u16p = vec![512u16; (ch - 1) * uv_stride16 + cw];
    let v16p = vec![512u16; (ch - 1) * uv_stride16 + cw];
    let frame10 = Frame::from_u16(
        w as u32,
        h as u32,
        PixelFormat::I420,
        [&y16, &u16p, &v16p],
        [y_stride16, uv_stride16, uv_stride16],
    )
    .unwrap();

    let mut cfg10 = EncodeConfig::default_for(Usage::AllIntra).unwrap();
    cfg10
        .set_size(w as u32, h as u32)
        .set_bit_depth(10)
        .set_limit(1)
        .set_lag_in_frames(0);
    let mut enc10 = Encoder::open(&cfg10).unwrap();
    let mut bs10 = Vec::new();
    {
        let mut packets = enc10.encode(&frame10, 0, 1, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bs10.extend_from_slice(fp.data);
            }
        }
    }
    {
        let mut packets = enc10.flush(-1, 0, EncodeFlags::NONE).unwrap();
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(fp) = pkt {
                bs10.extend_from_slice(fp.data);
            }
        }
    }
    let mut dec10 = Decoder::open(DecodeConfig::default()).unwrap();
    dec10.decode(&bs10).unwrap();
    let pic10 = dec10
        .next_picture()
        .unwrap()
        .expect("decoded 10-bit tight frame");
    assert_eq!((pic10.width(), pic10.height()), (w as u32, h as u32));
    assert!(pic10.plane(0).unwrap().is_high_bit_depth());
}
