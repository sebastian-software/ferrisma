//! Minimal Rust consumer of the safe `ferrisma-libaom` encoder API.
use aom::{EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat, Usage, VERSION};

fn main() {
    let mut config = EncodeConfig::default_for(Usage::AllIntra).expect("default config");
    config.set_size(32, 32).set_limit(1).set_lag_in_frames(0);

    let mut encoder = Encoder::open(&config).expect("open encoder");

    let y = vec![128u8; 32 * 32];
    let u = vec![128u8; 16 * 16];
    let v = vec![128u8; 16 * 16];
    let frame =
        Frame::from_u8(32, 32, PixelFormat::I420, [&y, &u, &v], [32, 16, 16]).expect("valid frame");

    let mut bytes = 0usize;
    {
        let mut packets = encoder
            .encode(&frame, 0, 1, EncodeFlags::NONE)
            .expect("encode");
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(frame_pkt) = pkt {
                bytes += frame_pkt.data.len();
            }
        }
    }
    {
        let mut packets = encoder.flush(-1, 0, EncodeFlags::NONE).expect("flush");
        while let Some(pkt) = packets.next_packet() {
            if let Packet::Frame(frame_pkt) = pkt {
                bytes += frame_pkt.data.len();
            }
        }
    }
    assert!(bytes > 0, "expected non-empty AV1 packet");
    println!("libaom {VERSION} Rust API encoded 32x32 frame into {bytes} bytes");
}
