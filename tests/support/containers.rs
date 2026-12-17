//! Shared RIFF/WebP and TIFF/EXIF container builders for engine unit and
//! integration tests (#542).
#![allow(dead_code)]

/// Build a single RIFF chunk with its 4-byte tag, little-endian payload length,
/// payload bytes, and optional even-length padding byte.
pub fn riff_chunk(tag: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
    out.extend_from_slice(payload);
    if !payload.len().is_multiple_of(2) {
        out.push(0);
    }
    out
}

/// Wrap a simple (`VP8 ` or `VP8L`) WebP into an extended `VP8X` file carrying
/// an `ICCP` chunk.
pub fn webp_with_icc(simple: &[u8], width: u32, height: u32, icc: &[u8]) -> Vec<u8> {
    let mut vp8x = vec![0x20, 0, 0, 0];
    vp8x.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    let mut body = riff_chunk(*b"VP8X", &vp8x);
    body.extend(riff_chunk(*b"ICCP", icc));
    body.extend_from_slice(&simple[12..]);
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&u32::try_from(body.len() + 4).unwrap().to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend(body);
    out
}

/// Build a little- or big-endian TIFF payload with a single IFD0 tag entry.
pub fn tiff_single_tag(little: bool, tag: u16, kind: u16, count: u32, value: u16) -> Vec<u8> {
    let put16 = |data: &mut Vec<u8>, v: u16| {
        data.extend_from_slice(&if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    };
    let put32 = |data: &mut Vec<u8>, v: u32| {
        data.extend_from_slice(&if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        });
    };
    let mut data = if little {
        b"II".to_vec()
    } else {
        b"MM".to_vec()
    };
    put16(&mut data, 42);
    put32(&mut data, 8);
    put16(&mut data, 1);
    put16(&mut data, tag);
    put16(&mut data, kind);
    put32(&mut data, count);
    put16(&mut data, value);
    data.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    data
}

/// Build a little-endian TIFF payload carrying an IFD0 `Orientation` (`0x0112`)
/// `SHORT` entry with `value`.
pub fn tiff_orientation(value: u16) -> Vec<u8> {
    tiff_single_tag(true, 0x0112, 3, 1, value)
}
