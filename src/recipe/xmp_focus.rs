//! Best-effort XMP extraction for `Focus::Metadata` (ADR-0045 decision 4).
//!
//! Reads IPTC Image Region (`Iptc4xmpExt:RegionBoundary`) and MWG Regions
//! (`mwg-rs:RegionList` / `stArea:x,y,w,h`) from embedded XMP packets without
//! external XML dependencies. Malformed or absent XMP never fails a transcode:
//! the caller falls back to [`super::Focus::Center`] and records
//! [`super::ResolvedFocus::MetadataFallbackCenter`].

use crate::geometry::Size;
use crate::orientation::Orientation;
use crate::pipeline::ImageFormat;

/// A normalized `[0, 1]` focus region extracted from image XMP metadata,
/// expressed in upright display coordinates (`top-left` origin).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MetadataFocus {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub source: MetadataFocusSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MetadataFocusSource {
    Iptc,
    Mwg,
}

/// Extract a focus region from `encoded` bytes if an IPTC Image Region or MWG
/// region exists in its XMP metadata.
///
/// Order of preference (ADR-0045 decision 4):
/// 1. IPTC Image Region (`Iptc4xmpExt:RegionBoundary`)
/// 2. MWG Region (`mwg-rs:RegionList`, preferring `Face` / `Focus` over other types)
pub(crate) fn extract_focus(
    encoded: &[u8],
    format: ImageFormat,
    stored_size: Size,
    orientation: Orientation,
) -> Option<MetadataFocus> {
    let xmp_bytes = extract_xmp_packet(encoded, format)?;
    let xmp = std::str::from_utf8(xmp_bytes).ok()?;
    parse_xmp_focus(xmp, stored_size, orientation)
}

/// Extract the raw XMP XML payload from JPEG APP1, WebP `XMP `, or embedded
/// `<x:xmpmeta` packets in ISOBMFF/JXL containers.
fn extract_xmp_packet(encoded: &[u8], format: ImageFormat) -> Option<&[u8]> {
    match format {
        ImageFormat::Jpeg => extract_jpeg_xmp(encoded),
        ImageFormat::WebP => extract_webp_xmp(encoded),
        ImageFormat::Avif | ImageFormat::JpegXl => extract_embedded_xmp_packet(encoded),
    }
}

const JPEG_XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

fn extract_jpeg_xmp(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut pos = 2;
    while pos + 2 <= data.len() {
        while pos < data.len() && data[pos] != 0xFF {
            pos += 1;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        // Start of Scan or End of Image ends header markers.
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        // Standalone markers have no length field.
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if pos + 2 > data.len() {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
        if seg_len < 2 || pos + seg_len > data.len() {
            break;
        }
        let payload = &data[pos + 2..pos + seg_len];
        if marker == 0xE1 && payload.starts_with(JPEG_XMP_PREFIX) {
            return Some(&payload[JPEG_XMP_PREFIX.len()..]);
        }
        pos += seg_len;
    }
    None
}

fn extract_webp_xmp(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return None;
    }
    let mut pos = 12;
    while pos + 8 <= data.len() {
        let fourcc = &data[pos..pos + 4];
        let chunk_len = usize::try_from(u32::from_le_bytes([
            data[pos + 4],
            data[pos + 5],
            data[pos + 6],
            data[pos + 7],
        ]))
        .ok()?;
        let start = pos + 8;
        let end = start.checked_add(chunk_len)?;
        if end > data.len() {
            break;
        }
        if fourcc == b"XMP " {
            return Some(&data[start..end]);
        }
        // RIFF chunks are padded to even byte boundaries.
        pos = end.saturating_add(chunk_len & 1);
    }
    None
}

/// Scan an uncompressed container payload (such as AVIF `mime` / JXL `xml `
/// box) for an embedded `<x:xmpmeta` ... `</x:xmpmeta>` packet.
fn extract_embedded_xmp_packet(data: &[u8]) -> Option<&[u8]> {
    let start_tag = b"<x:xmpmeta";
    let end_tag = b"</x:xmpmeta>";
    let start = data.windows(start_tag.len()).position(|w| w == start_tag)?;
    let rest = &data[start..];
    let end_rel = rest.windows(end_tag.len()).position(|w| w == end_tag)?;
    Some(&rest[..end_rel + end_tag.len()])
}

/// Parse IPTC Image Region or MWG Region from an XMP XML string.
pub(crate) fn parse_xmp_focus(
    xmp: &str,
    stored_size: Size,
    orientation: Orientation,
) -> Option<MetadataFocus> {
    if let Some(iptc) = parse_iptc_region(xmp, stored_size, orientation) {
        return Some(iptc);
    }
    parse_mwg_region(xmp)
}

/// Parse IPTC Photo Metadata `Iptc4xmpExt:RegionBoundary` rectangle.
///
/// IPTC coordinates use top-left of stored pixels (`orientation` not applied),
/// so this transforms valid regions into upright display coordinates.
fn parse_iptc_region(
    xmp: &str,
    stored_size: Size,
    orientation: Orientation,
) -> Option<MetadataFocus> {
    let mut search = xmp;
    while let Some(pos) = search.find("RegionBoundary") {
        let slice = &search[pos..];
        let end = slice
            .find("</Iptc4xmpExt:RegionBoundary>")
            .or_else(|| slice.find("/>"))
            .or_else(|| slice.find("</rdf:Description>"))
            .map_or(slice.len().min(2048), |idx| idx.min(2048));
        let block = &slice[..end];
        if let Some(region) = parse_iptc_boundary_block(block, stored_size, orientation) {
            return Some(region);
        }
        search = &slice["RegionBoundary".len()..];
    }
    None
}

fn parse_iptc_boundary_block(
    block: &str,
    stored_size: Size,
    orientation: Orientation,
) -> Option<MetadataFocus> {
    let shape = xml_field(block, "rbShape")?;
    if !shape.eq_ignore_ascii_case("rectangle") {
        return None;
    }
    let unit = xml_field(block, "rbUnit")?;
    let x: f32 = xml_field(block, "rbX")?.parse().ok()?;
    let y: f32 = xml_field(block, "rbY")?.parse().ok()?;
    let w: f32 = xml_field(block, "rbW")?.parse().ok()?;
    let h: f32 = xml_field(block, "rbH")?.parse().ok()?;
    let (nx, ny, nw, nh) = if unit.eq_ignore_ascii_case("relative") {
        (x, y, w, h)
    } else if unit.eq_ignore_ascii_case("pixel") {
        #[allow(clippy::cast_precision_loss)]
        let sw = stored_size.width as f32;
        #[allow(clippy::cast_precision_loss)]
        let sh = stored_size.height as f32;
        if sw <= 0.0 || sh <= 0.0 {
            return None;
        }
        (x / sw, y / sh, w / sw, h / sh)
    } else {
        return None;
    };
    let (nx, ny, nw, nh) = validate_normalized_region(nx, ny, nw, nh)?;
    let (dx, dy, dw, dh) = orientation.display_normalized_region(nx, ny, nw, nh);
    Some(MetadataFocus {
        x: dx,
        y: dy,
        width: dw,
        height: dh,
        source: MetadataFocusSource::Iptc,
    })
}

/// Parse MWG Regions (`mwg-rs:RegionList`, `stArea:x/y/w/h` center-based
/// normalized coordinates). Prefers `Face` or `Focus` entries over other types.
fn parse_mwg_region(xmp: &str) -> Option<MetadataFocus> {
    let list_start = xmp.find("RegionList")?;
    let list_slice = &xmp[list_start..];
    let list_end = list_slice
        .find("</mwg-rs:RegionList>")
        .unwrap_or_else(|| list_slice.len().min(65536));
    let list = &list_slice[..list_end];

    let mut fallback: Option<MetadataFocus> = None;
    let mut cursor = list;
    while let Some(li_start) = cursor.find("<rdf:li") {
        let rest = &cursor[li_start..];
        let li_end = rest
            .find("</rdf:li>")
            .map_or_else(|| rest.len().min(4096), |i| (i + 9).min(4096));
        let item = &rest[..li_end];
        if let Some((region, preferred)) = parse_mwg_item(item) {
            if preferred {
                return Some(region);
            }
            if fallback.is_none() {
                fallback = Some(region);
            }
        }
        cursor = &rest[7..];
    }
    fallback
}

fn parse_mwg_item(item: &str) -> Option<(MetadataFocus, bool)> {
    if let Some(unit) = xml_field(item, "unit")
        && !unit.eq_ignore_ascii_case("normalized")
    {
        return None;
    }
    let cx: f32 = xml_field(item, "x")?.parse().ok()?;
    let cy: f32 = xml_field(item, "y")?.parse().ok()?;
    let w: f32 = xml_field(item, "w")?.parse().ok()?;
    let h: f32 = xml_field(item, "h")?.parse().ok()?;
    if !cx.is_finite() || !cy.is_finite() || !w.is_finite() || !h.is_finite() {
        return None;
    }
    if w <= 0.0 || h <= 0.0 || w > 1.0 || h > 1.0 {
        return None;
    }
    let x = (cx - w * 0.5).clamp(0.0, 1.0 - w);
    let y = (cy - h * 0.5).clamp(0.0, 1.0 - h);
    let (x, y, w, h) = validate_normalized_region(x, y, w, h)?;
    let preferred = xml_field(item, "Type")
        .is_none_or(|ty| ty.eq_ignore_ascii_case("Face") || ty.eq_ignore_ascii_case("Focus"));
    Some((
        MetadataFocus {
            x,
            y,
            width: w,
            height: h,
            source: MetadataFocusSource::Mwg,
        },
        preferred,
    ))
}

fn validate_normalized_region(x: f32, y: f32, w: f32, h: f32) -> Option<(f32, f32, f32, f32)> {
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() {
        return None;
    }
    if x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 || x + w > 1.0001 || y + h > 1.0001 {
        return None;
    }
    let w = w.min(1.0 - x);
    let h = h.min(1.0 - y);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    Some((x, y, w, h))
}

/// Extract either an XML attribute (`prefix:local="value"` or `local="value"`)
/// or an XML element body (`<prefix:local>value</prefix:local>`).
fn xml_field<'a>(block: &'a str, local_name: &str) -> Option<&'a str> {
    if let Some(value) = xml_attr(block, local_name) {
        return Some(value);
    }
    xml_element_text(block, local_name)
}

fn xml_attr<'a>(block: &'a str, local_name: &str) -> Option<&'a str> {
    let mut offset = 0;
    while let Some(rel) = block[offset..].find(local_name) {
        let start = offset + rel;
        let after_name = start + local_name.len();
        let valid_prefix = start == 0
            || matches!(
                block.as_bytes()[start - 1],
                b':' | b' ' | b'\t' | b'\n' | b'\r'
            );
        if valid_prefix && after_name < block.len() {
            let rest = block[after_name..].trim_start();
            if let Some(after_eq) = rest.strip_prefix('=') {
                let after_eq = after_eq.trim_start();
                if let Some(quote) = after_eq.as_bytes().first().copied()
                    && (quote == b'"' || quote == b'\'')
                {
                    let inner = &after_eq[1..];
                    if let Some(end) = inner.find(char::from(quote)) {
                        return Some(inner[..end].trim());
                    }
                }
            }
        }
        offset = after_name;
    }
    None
}

fn xml_element_text<'a>(block: &'a str, local_name: &str) -> Option<&'a str> {
    let mut offset = 0;
    while let Some(rel) = block[offset..].find(local_name) {
        let start = offset + rel;
        let after_name = start + local_name.len();
        let valid_prefix = start > 0 && matches!(block.as_bytes()[start - 1], b':' | b'<');
        if valid_prefix
            && block.as_bytes().get(after_name) == Some(&b'>')
            && let Some(close_rel) = block[after_name + 1..].find("</")
        {
            return Some(block[after_name + 1..after_name + 1 + close_rel].trim());
        }
        offset = after_name;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{MetadataFocusSource, extract_focus, parse_xmp_focus};
    use crate::geometry::Size;
    use crate::orientation::Orientation;
    use crate::pipeline::ImageFormat;

    #[test]
    fn parses_iptc_relative_and_pixel_regions() {
        let xmp = r#"
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/">
              <Iptc4xmpExt:ImageRegion><rdf:Bag><rdf:li rdf:parseType="Resource">
                <Iptc4xmpExt:RegionBoundary
                  Iptc4xmpExt:rbShape="rectangle"
                  Iptc4xmpExt:rbUnit="relative"
                  Iptc4xmpExt:rbX="0.2"
                  Iptc4xmpExt:rbY="0.1"
                  Iptc4xmpExt:rbW="0.3"
                  Iptc4xmpExt:rbH="0.4"/>
              </rdf:li></rdf:Bag></Iptc4xmpExt:ImageRegion>
            </rdf:Description>
          </rdf:RDF>
        </x:xmpmeta>"#;
        let focus = parse_xmp_focus(xmp, Size::new(1000, 500).unwrap(), Orientation::IDENTITY)
            .expect("IPTC focus");
        assert_eq!(focus.source, MetadataFocusSource::Iptc);
        assert!((focus.x - 0.2).abs() < 1e-6);
        assert!((focus.y - 0.1).abs() < 1e-6);
        assert!((focus.width - 0.3).abs() < 1e-6);
        assert!((focus.height - 0.4).abs() < 1e-6);
    }

    #[test]
    fn parses_mwg_face_region_and_prefers_face_over_barcode() {
        let xmp = r#"
        <x:xmpmeta xmlns:x="adobe:ns:meta/">
          <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description
              xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/"
              xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#">
              <mwg-rs:Regions><mwg-rs:RegionList><rdf:Bag>
                <rdf:li rdf:parseType="Resource">
                  <mwg-rs:Type>BarCode</mwg-rs:Type>
                  <mwg-rs:Area stArea:x="0.1" stArea:y="0.1" stArea:w="0.1" stArea:h="0.1" stArea:unit="normalized"/>
                </rdf:li>
                <rdf:li rdf:parseType="Resource">
                  <mwg-rs:Type>Face</mwg-rs:Type>
                  <mwg-rs:Area stArea:x="0.7" stArea:y="0.3" stArea:w="0.2" stArea:h="0.2" stArea:unit="normalized"/>
                </rdf:li>
              </rdf:Bag></mwg-rs:RegionList></mwg-rs:Regions>
            </rdf:Description>
          </rdf:RDF>
        </x:xmpmeta>"#;
        let focus = parse_xmp_focus(xmp, Size::new(800, 600).unwrap(), Orientation::IDENTITY)
            .expect("MWG focus");
        assert_eq!(focus.source, MetadataFocusSource::Mwg);
        assert!((focus.x - 0.6).abs() < 1e-6);
        assert!((focus.y - 0.2).abs() < 1e-6);
        assert!((focus.width - 0.2).abs() < 1e-6);
        assert!((focus.height - 0.2).abs() < 1e-6);
    }

    #[test]
    fn extracts_xmp_from_jpeg_app1_segment() {
        let xmp = br#"<x:xmpmeta><mwg-rs:RegionList><rdf:li><mwg-rs:Type>Focus</mwg-rs:Type><mwg-rs:Area stArea:x="0.25" stArea:y="0.75" stArea:w="0.2" stArea:h="0.2"/></rdf:li></mwg-rs:RegionList></x:xmpmeta>"#;
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let payload_len = super::JPEG_XMP_PREFIX.len() + xmp.len() + 2;
        jpeg.extend_from_slice(&u16::try_from(payload_len).unwrap().to_be_bytes());
        jpeg.extend_from_slice(super::JPEG_XMP_PREFIX);
        jpeg.extend_from_slice(xmp);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        let focus = extract_focus(
            &jpeg,
            ImageFormat::Jpeg,
            Size::new(400, 400).unwrap(),
            Orientation::IDENTITY,
        )
        .expect("JPEG XMP focus");
        assert_eq!(focus.source, MetadataFocusSource::Mwg);
        assert!((focus.x - 0.15).abs() < 1e-6);
        assert!((focus.y - 0.65).abs() < 1e-6);
    }
}
