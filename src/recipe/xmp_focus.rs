//! Best-effort XMP extraction for `Focus::Metadata` (ADR-0045 decision 4).
//!
//! Reads IPTC Image Region (`Iptc4xmpExt:RegionBoundary`) and MWG Regions
//! (`mwg-rs:RegionList` / `stArea:x,y,w,h`) from embedded XMP packets without
//! external XML dependencies. Malformed or absent XMP never fails a transcode:
//! the caller falls back to [`super::Focus::Center`] and records
//! [`super::ResolvedFocus::MetadataFallbackCenter`].

use crate::geometry::Size;
use crate::orientation::Orientation;

/// Transformed focus center in post-transform display coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FocusCenter {
    /// Normalized `[0.0, 1.0]` center computed directly in `f64` from the
    /// source center so symmetric mirroring (e.g. `0.5 -> 0.5`) avoids
    /// floating-point drift.
    Normalized { x: f64, y: f64 },
    /// Exact pixel-space center in post-transform display coordinates (used
    /// for IPTC `rbUnit="pixel"` so mirroring never loses precision through
    /// dividing and multiplying back by image dimensions).
    DisplayPixels { x: f64, y: f64 },
}

/// A normalized `[0, 1]` focus region extracted from image XMP metadata,
/// expressed in post-transform display coordinates (`top-left` origin).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MetadataFocus {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub center: FocusCenter,
    pub source: MetadataFocusSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MetadataFocusSource {
    Iptc,
    Mwg,
}

/// Extract a focus region from raw XMP metadata bytes supplied by a decoder
/// adapter's single metadata walk (#546), mapped into the post-transform
/// display coordinate system after applying `source_orientation` (EXIF/AVIF)
/// followed by `user_orientation` (`rotate`/`flip`/`flop`, ADR-0055).
///
/// Order of preference (ADR-0045 decision 4):
/// 1. IPTC Image Region (`Iptc4xmpExt:RegionBoundary`, stored coordinates)
/// 2. MWG Region (`mwg-rs:RegionList`, EXIF-upright display coordinates,
///    preferring `Face` / `Focus` over other types)
pub(crate) fn extract_focus_from_xmp(
    xmp_bytes: &[u8],
    stored_size: Size,
    source_orientation: Orientation,
    user_orientation: Orientation,
) -> Option<MetadataFocus> {
    let xmp = std::str::from_utf8(xmp_bytes).ok()?;
    parse_xmp_focus(xmp, stored_size, source_orientation, user_orientation)
}

/// Parse IPTC Image Region or MWG Region from an XMP XML string.
pub(crate) fn parse_xmp_focus(
    xmp: &str,
    stored_size: Size,
    source_orientation: Orientation,
    user_orientation: Orientation,
) -> Option<MetadataFocus> {
    let effective_orientation = source_orientation.compose(user_orientation);
    if let Some(iptc) = parse_iptc_region(xmp, stored_size, effective_orientation) {
        return Some(iptc);
    }
    parse_mwg_region(xmp, user_orientation)
}

const IPTC_BLOCK_CAP_BYTES: usize = 2048;
const MWG_LIST_CAP_BYTES: usize = 65536;
const MWG_ITEM_CAP_BYTES: usize = 4096;

/// Parse IPTC Photo Metadata `Iptc4xmpExt:RegionBoundary` rectangle.
///
/// IPTC coordinates use top-left of stored pixels (`orientation` not applied),
/// so this transforms valid regions into upright display coordinates.
fn parse_iptc_region(
    xmp: &str,
    stored_size: Size,
    orientation: Orientation,
) -> Option<MetadataFocus> {
    const TAG: &str = "RegionBoundary";
    let mut search = xmp;
    while let Some(pos) = search.find(TAG) {
        let slice = &search[pos..];
        if let Some(qname) = opening_xml_tag_qname(search, pos, TAG.len()) {
            let window = &slice[..slice.floor_char_boundary(IPTC_BLOCK_CAP_BYTES)];
            let open_gt = window.find('>');
            let is_self_closing =
                open_gt.is_some_and(|gt| gt > 0 && window.as_bytes()[gt - 1] == b'/');
            let end = if is_self_closing {
                open_gt.map_or(window.len(), |gt| gt - 1)
            } else {
                find_closing_tag(window, qname)
                    .or_else(|| window.find("</rdf:Description>"))
                    .or_else(|| window.find("/>"))
                    .unwrap_or(window.len())
            };
            let block = &window[..end];
            if let Some(region) = parse_iptc_boundary_block(block, stored_size, orientation) {
                return Some(region);
            }
        }
        search = &slice[TAG.len()..];
    }
    None
}

fn is_xml_prefix_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') || b >= 0x80
}

/// If `haystack[name_start..name_start + name_len]` is the local name of an
/// XML opening tag (`<local` or `<prefix:local` followed by whitespace, `>`,
/// or `/`), return its qualified tag name (`local` or `prefix:local`).
/// Rejects closing tags (`</...`), text content, and longer names.
fn opening_xml_tag_qname(haystack: &str, name_start: usize, name_len: usize) -> Option<&str> {
    let bytes = haystack.as_bytes();
    let after_name = name_start.checked_add(name_len)?;
    let valid_after = bytes
        .get(after_name)
        .is_some_and(|&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'));
    if !valid_after || name_start == 0 {
        return None;
    }
    match bytes[name_start - 1] {
        b'<' => haystack.get(name_start..after_name),
        b':' => {
            let mut i = name_start - 1;
            while i > 0 && is_xml_prefix_byte(bytes[i - 1]) {
                i -= 1;
            }
            if i < name_start - 1 && i > 0 && bytes[i - 1] == b'<' {
                haystack.get(i..after_name)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn find_closing_tag(window: &str, qname: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(rel) = window[offset..].find("</") {
        let start = offset + rel;
        let after = &window[start + 2..];
        if let Some(rest) = after.strip_prefix(qname)
            && rest.trim_start().starts_with('>')
        {
            return Some(start);
        }
        offset = start + 2;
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
    let x: f64 = xml_field(block, "rbX")?.parse().ok()?;
    let y: f64 = xml_field(block, "rbY")?.parse().ok()?;
    let w: f64 = xml_field(block, "rbW")?.parse().ok()?;
    let h: f64 = xml_field(block, "rbH")?.parse().ok()?;
    let (nx, ny, nw, nh, center) = if unit.eq_ignore_ascii_case("relative") {
        let (rx, ry, rw, rh) = validate_normalized_region_f64(x, y, w, h)?;
        let horiz_center = rx + rw * 0.5;
        let vert_center = ry + rh * 0.5;
        let (cx, cy) = orientation.display_normalized_point(horiz_center, vert_center);
        #[allow(clippy::cast_possible_truncation)]
        let (fx, fy, fw, fh) = (rx as f32, ry as f32, rw as f32, rh as f32);
        (fx, fy, fw, fh, FocusCenter::Normalized { x: cx, y: cy })
    } else if unit.eq_ignore_ascii_case("pixel") {
        let sw = f64::from(stored_size.width);
        let sh = f64::from(stored_size.height);
        if sw <= 0.0 || sh <= 0.0 {
            return None;
        }
        let (px, py, pw, ph) = validate_pixel_region_f64(x, y, w, h, sw, sh)?;
        let horiz_center = px + pw * 0.5;
        let vert_center = py + ph * 0.5;
        let (cx, cy) = orientation.display_pixel_point(horiz_center, vert_center, stored_size);
        #[allow(clippy::cast_possible_truncation)]
        let (fx, fy, fw, fh) = (
            (px / sw) as f32,
            (py / sh) as f32,
            (pw / sw) as f32,
            (ph / sh) as f32,
        );
        (fx, fy, fw, fh, FocusCenter::DisplayPixels { x: cx, y: cy })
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
        center,
        source: MetadataFocusSource::Iptc,
    })
}

/// Parse MWG Regions (`mwg-rs:RegionList`, `stArea:x/y/w/h` center-based
/// normalized coordinates). Prefers `Face` or `Focus` entries over other types.
///
/// MWG regions are defined in EXIF-oriented (upright) display coordinates, so
/// any explicit user transform (`user_orientation`, ADR-0055) is applied to
/// map the region into the final post-transform display frame.
fn parse_mwg_region(xmp: &str, user_orientation: Orientation) -> Option<MetadataFocus> {
    const LI_OPEN: &str = "<rdf:li";
    const LI_CLOSE: &str = "</rdf:li>";

    let list_start = xmp.find("RegionList")?;
    let list_slice = &xmp[list_start..];
    let list_end = list_slice
        .find("</mwg-rs:RegionList>")
        .unwrap_or_else(|| list_slice.floor_char_boundary(MWG_LIST_CAP_BYTES));
    let list = &list_slice[..list_end];

    let mut fallback: Option<MetadataFocus> = None;
    let mut cursor = list;
    while let Some(li_start) = cursor.find(LI_OPEN) {
        let rest = &cursor[li_start..];
        let window = &rest[..rest.floor_char_boundary(MWG_ITEM_CAP_BYTES)];
        let li_end = window
            .find(LI_CLOSE)
            .map_or(window.len(), |i| i + LI_CLOSE.len());
        let item = &window[..li_end];
        if let Some((mut region, preferred)) = parse_mwg_item(item) {
            let (dx, dy, dw, dh) = user_orientation.display_normalized_region(
                region.x,
                region.y,
                region.width,
                region.height,
            );
            let FocusCenter::Normalized { x: cx, y: cy } = region.center else {
                unreachable!("MWG focus always produces a normalized center");
            };
            let (center_x, center_y) = user_orientation.display_normalized_point(cx, cy);
            region.x = dx;
            region.y = dy;
            region.width = dw;
            region.height = dh;
            region.center = FocusCenter::Normalized {
                x: center_x,
                y: center_y,
            };
            if preferred {
                return Some(region);
            }
            if fallback.is_none() {
                fallback = Some(region);
            }
        }
        cursor = &rest[LI_OPEN.len()..];
    }
    fallback
}

fn parse_mwg_item(item: &str) -> Option<(MetadataFocus, bool)> {
    if let Some(unit) = xml_field(item, "unit")
        && !unit.eq_ignore_ascii_case("normalized")
    {
        return None;
    }
    let cx: f64 = xml_field(item, "x")?.parse().ok()?;
    let cy: f64 = xml_field(item, "y")?.parse().ok()?;
    let w: f64 = xml_field(item, "w")?.parse().ok()?;
    let h: f64 = xml_field(item, "h")?.parse().ok()?;
    if !cx.is_finite() || !cy.is_finite() || !w.is_finite() || !h.is_finite() {
        return None;
    }
    if w <= 0.0 || h <= 0.0 || w > 1.0 || h > 1.0 {
        return None;
    }
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let center_x = cx.clamp(half_w, 1.0 - half_w);
    let center_y = cy.clamp(half_h, 1.0 - half_h);
    #[allow(clippy::cast_possible_truncation)]
    let x = ((cx - half_w).clamp(0.0, 1.0 - w)) as f32;
    #[allow(clippy::cast_possible_truncation)]
    let y = ((cy - half_h).clamp(0.0, 1.0 - h)) as f32;
    #[allow(clippy::cast_possible_truncation)]
    let (x, y, w, h) = validate_normalized_region(x, y, w as f32, h as f32)?;
    let preferred = xml_field(item, "Type")
        .is_none_or(|ty| ty.eq_ignore_ascii_case("Face") || ty.eq_ignore_ascii_case("Focus"));
    Some((
        MetadataFocus {
            x,
            y,
            width: w,
            height: h,
            center: FocusCenter::Normalized {
                x: center_x,
                y: center_y,
            },
            source: MetadataFocusSource::Mwg,
        },
        preferred,
    ))
}

fn validate_normalized_region_f64(x: f64, y: f64, w: f64, h: f64) -> Option<(f64, f64, f64, f64)> {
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

fn validate_pixel_region_f64(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    sw: f64,
    sh: f64,
) -> Option<(f64, f64, f64, f64)> {
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() {
        return None;
    }
    if x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 || x + w > sw * 1.0001 || y + h > sh * 1.0001 {
        return None;
    }
    let w = w.min(sw - x);
    let h = h.min(sh - y);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    Some((x, y, w, h))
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
        if opening_xml_tag_qname(block, start, local_name.len()).is_some()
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
    use super::{MetadataFocusSource, parse_xmp_focus};
    use crate::geometry::Size;
    use crate::orientation::Orientation;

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
        let focus = parse_xmp_focus(
            xmp,
            Size::new(1000, 500).unwrap(),
            Orientation::IDENTITY,
            Orientation::IDENTITY,
        )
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
        let focus = parse_xmp_focus(
            xmp,
            Size::new(800, 600).unwrap(),
            Orientation::IDENTITY,
            Orientation::IDENTITY,
        )
        .expect("MWG focus");
        assert_eq!(focus.source, MetadataFocusSource::Mwg);
        assert!((focus.x - 0.6).abs() < 1e-6);
        assert!((focus.y - 0.2).abs() < 1e-6);
        assert!((focus.width - 0.2).abs() < 1e-6);
        assert!((focus.height - 0.2).abs() < 1e-6);
    }

    #[cfg(feature = "jpeg-read")]
    #[test]
    fn extracts_xmp_from_jpeg_app1_segment() {
        const PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
        let xmp = br#"<x:xmpmeta><mwg-rs:RegionList><rdf:li><mwg-rs:Type>Focus</mwg-rs:Type><mwg-rs:Area stArea:x="0.25" stArea:y="0.75" stArea:w="0.2" stArea:h="0.2"/></rdf:li></mwg-rs:RegionList></x:xmpmeta>"#;
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let payload_len = PREFIX.len() + xmp.len() + 2;
        jpeg.extend_from_slice(&u16::try_from(payload_len).unwrap().to_be_bytes());
        jpeg.extend_from_slice(PREFIX);
        jpeg.extend_from_slice(xmp);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        let metadata = crate::codecs::jpeg::scan_jpeg_metadata(&jpeg);
        assert!(
            metadata
                .discarded
                .contains(crate::discarded::Discarded::Xmp)
        );
        let focus = super::extract_focus_from_xmp(
            metadata.xmp.expect("JPEG XMP packet"),
            Size::new(400, 400).unwrap(),
            Orientation::IDENTITY,
            Orientation::IDENTITY,
        )
        .expect("JPEG XMP focus");
        assert_eq!(focus.source, MetadataFocusSource::Mwg);
        assert!((focus.x - 0.15).abs() < 1e-6);
        assert!((focus.y - 0.65).abs() < 1e-6);
    }

    #[cfg(feature = "webp-read")]
    #[test]
    fn extracts_xmp_from_webp_riff_walk_bounded_to_container() {
        use crate::test_support::containers::riff_chunk;
        let xmp = br#"<x:xmpmeta><mwg-rs:RegionList><rdf:li><mwg-rs:Type>Face</mwg-rs:Type><mwg-rs:Area stArea:x="0.5" stArea:y="0.5" stArea:w="0.4" stArea:h="0.2"/></rdf:li></mwg-rs:RegionList></x:xmpmeta>"#;
        let body = riff_chunk(*b"XMP ", xmp);
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&u32::try_from(body.len() + 4).unwrap().to_le_bytes());
        webp.extend_from_slice(b"WEBP");
        webp.extend_from_slice(&body);
        let metadata = crate::codecs::webp::scan_riff_metadata(&webp);
        assert!(
            metadata
                .discarded
                .contains(crate::discarded::Discarded::Xmp)
        );
        let focus = super::extract_focus_from_xmp(
            metadata.xmp.expect("WebP XMP packet"),
            Size::new(400, 400).unwrap(),
            Orientation::IDENTITY,
            Orientation::IDENTITY,
        )
        .expect("WebP XMP focus");
        assert_eq!(focus.source, MetadataFocusSource::Mwg);
        assert!((focus.x - 0.3).abs() < 1e-6);
        assert!((focus.y - 0.4).abs() < 1e-6);

        // An `XMP ` chunk appended past the declared RIFF container boundary
        // must be ignored (matching libwebp's bounded demuxer, #517/#546).
        let empty_body = riff_chunk(*b"VP8 ", &[0u8; 4]);
        let mut bounded_webp = b"RIFF".to_vec();
        bounded_webp.extend_from_slice(&u32::try_from(empty_body.len() + 4).unwrap().to_le_bytes());
        bounded_webp.extend_from_slice(b"WEBP");
        bounded_webp.extend_from_slice(&empty_body);
        bounded_webp.extend_from_slice(&body);
        let trailing_meta = crate::codecs::webp::scan_riff_metadata(&bounded_webp);
        assert!(
            !trailing_meta
                .discarded
                .contains(crate::discarded::Discarded::Xmp)
        );
        assert_eq!(trailing_meta.xmp, None);
    }

    /// Build a string starting with `prefix`, padded with ASCII `'a'` so that
    /// `ch` starts at `cap - lead` (straddling byte index `cap`), followed by
    /// `suffix`.
    fn straddle_cap(prefix: &str, cap: usize, ch: char, lead: usize, suffix: &str) -> String {
        assert!(
            lead >= 1 && lead < ch.len_utf8(),
            "lead ({lead}) must place `ch` across byte index {cap}"
        );
        assert!(
            prefix.len() + lead <= cap,
            "prefix ({}) + lead ({lead}) must not exceed cap ({cap})",
            prefix.len()
        );
        let pad_len = cap - lead - prefix.len();
        let mut s = String::with_capacity(cap + ch.len_utf8() + suffix.len());
        s.push_str(prefix);
        s.extend(std::iter::repeat_n('a', pad_len));
        s.push(ch);
        s.push_str(suffix);
        assert!(!s.is_char_boundary(cap));
        s
    }

    #[test]
    fn iptc_region_cap_2048_does_not_panic_on_multibyte_utf8() {
        let size = Size::new(1000, 500).unwrap();
        for ch in ['é', '日', '😀'] {
            for lead in 1..ch.len_utf8() {
                // Unclosed/long RegionBoundary straddling byte 2048 from "RegionBoundary".
                let body = straddle_cap(
                    "RegionBoundary><Iptc4xmpExt:Name>",
                    2048,
                    ch,
                    lead,
                    "</Iptc4xmpExt:Name></Iptc4xmpExt:RegionBoundary>",
                );
                let xmp = format!("<x:xmpmeta><Iptc4xmpExt:{body}</x:xmpmeta>");
                assert_eq!(
                    parse_xmp_focus(&xmp, size, Orientation::IDENTITY, Orientation::IDENTITY),
                    None
                );

                // Polygon region followed by a long localized Name whose multi-byte
                // char straddles byte 2048 from the closing `RegionBoundary` tag.
                let tail = straddle_cap(
                    "RegionBoundary><Iptc4xmpExt:Name>",
                    2048,
                    ch,
                    lead,
                    "</Iptc4xmpExt:Name>",
                );
                let xmp_polygon = format!(
                    "<x:xmpmeta><rdf:RDF><rdf:Description>\
                     <Iptc4xmpExt:RegionBoundary><Iptc4xmpExt:rbShape>polygon</Iptc4xmpExt:rbShape></Iptc4xmpExt:{tail}\
                     </rdf:Description></rdf:RDF></x:xmpmeta>"
                );
                assert_eq!(
                    parse_xmp_focus(
                        &xmp_polygon,
                        size,
                        Orientation::IDENTITY,
                        Orientation::IDENTITY,
                    ),
                    None
                );
            }
        }
    }

    #[test]
    fn iptc_closing_tag_is_not_treated_as_opening_region_boundary() {
        let size = Size::new(1000, 500).unwrap();
        // A polygon RegionBoundary followed by unrelated fields outside any
        // RegionBoundary element, and then a real rectangle RegionBoundary.
        let xmp = r#"
        <x:xmpmeta>
          <rdf:RDF>
            <rdf:Description>
              <Iptc4xmpExt:RegionBoundary>
                <Iptc4xmpExt:rbShape>polygon</Iptc4xmpExt:rbShape>
              </Iptc4xmpExt:RegionBoundary>
              <Iptc4xmpExt:Name>rbShape="rectangle" rbUnit="relative" rbX="0.01" rbY="0.02" rbW="0.03" rbH="0.04"</Iptc4xmpExt:Name>
              <Iptc4xmpExt:RegionBoundary
                Iptc4xmpExt:rbShape="rectangle"
                Iptc4xmpExt:rbUnit="relative"
                Iptc4xmpExt:rbX="0.5"
                Iptc4xmpExt:rbY="0.25"
                Iptc4xmpExt:rbW="0.2"
                Iptc4xmpExt:rbH="0.3"/>
            </rdf:Description>
          </rdf:RDF>
        </x:xmpmeta>"#;
        let focus = parse_xmp_focus(xmp, size, Orientation::IDENTITY, Orientation::IDENTITY)
            .expect("valid second IPTC");
        assert_eq!(focus.source, MetadataFocusSource::Iptc);
        assert!((focus.x - 0.5).abs() < 1e-6);
        assert!((focus.y - 0.25).abs() < 1e-6);
    }

    #[test]
    fn iptc_element_form_and_self_closing_polygon_then_rectangle_parse_cleanly() {
        let size = Size::new(1000, 500).unwrap();
        let xmp = r#"
        <x:xmpmeta>
          <rdf:RDF>
            <rdf:Description>
              <iptcExt:RegionBoundary iptcExt:rbShape="polygon"/>
              <iptcExt:RegionBoundary rdf:parseType="Resource">
                <iptcExt:rbShape>rectangle</iptcExt:rbShape>
                <iptcExt:rbUnit>pixel</iptcExt:rbUnit>
                <iptcExt:rbX>200</iptcExt:rbX>
                <iptcExt:rbY>100</iptcExt:rbY>
                <iptcExt:rbW>300</iptcExt:rbW>
                <iptcExt:rbH>150</iptcExt:rbH>
              </iptcExt:RegionBoundary>
            </rdf:Description>
          </rdf:RDF>
        </x:xmpmeta>"#;
        let focus = parse_xmp_focus(xmp, size, Orientation::IDENTITY, Orientation::IDENTITY)
            .expect("element-form IPTC focus");
        assert_eq!(focus.source, MetadataFocusSource::Iptc);
        assert!((focus.x - 0.2).abs() < 1e-6);
        assert!((focus.y - 0.2).abs() < 1e-6);
        assert!((focus.width - 0.3).abs() < 1e-6);
        assert!((focus.height - 0.3).abs() < 1e-6);
    }

    #[test]
    fn mwg_region_list_cap_65536_does_not_panic_on_multibyte_utf8() {
        let size = Size::new(800, 600).unwrap();
        for ch in ['é', '日', '😀'] {
            for lead in 1..ch.len_utf8() {
                // Unclosed RegionList straddling byte 65536 from "RegionList".
                let body = straddle_cap(
                    "RegionList><rdf:Bag><rdf:li><mwg-rs:Name>",
                    65536,
                    ch,
                    lead,
                    "</mwg-rs:Name></rdf:li></rdf:Bag>",
                );
                let xmp = format!("<x:xmpmeta><mwg-rs:{body}</x:xmpmeta>");
                assert_eq!(
                    parse_xmp_focus(&xmp, size, Orientation::IDENTITY, Orientation::IDENTITY),
                    None
                );

                // Valid MWG region early in an unclosed RegionList whose tail
                // straddles byte 65536 still parses cleanly.
                let body_with_face = straddle_cap(
                    r#"RegionList><rdf:Bag><rdf:li><mwg-rs:Type>Face</mwg-rs:Type><mwg-rs:Area stArea:x="0.5" stArea:y="0.5" stArea:w="0.2" stArea:h="0.2"/></rdf:li><rdf:li><mwg-rs:Name>"#,
                    65536,
                    ch,
                    lead,
                    "</mwg-rs:Name></rdf:li></rdf:Bag>",
                );
                let xmp_valid = format!("<x:xmpmeta><mwg-rs:{body_with_face}</x:xmpmeta>");
                let focus = parse_xmp_focus(
                    &xmp_valid,
                    size,
                    Orientation::IDENTITY,
                    Orientation::IDENTITY,
                )
                .expect("valid Face before 65536 cap");
                assert_eq!(focus.source, MetadataFocusSource::Mwg);
                assert!((focus.x - 0.4).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn mwg_rdf_li_cap_4096_does_not_panic_on_multibyte_utf8() {
        let size = Size::new(800, 600).unwrap();
        for ch in ['é', '日', '😀'] {
            for lead in 1..ch.len_utf8() {
                // Closed <rdf:li>...</rdf:li> longer than 4096 bytes (`(i + 9).min(4096)`).
                let closed_li = straddle_cap(
                    "<rdf:li><mwg-rs:Name>",
                    4096,
                    ch,
                    lead,
                    "</mwg-rs:Name></rdf:li>",
                );
                let xmp_closed = format!(
                    "<x:xmpmeta><mwg-rs:RegionList><rdf:Bag>{closed_li}\
                     <rdf:li><mwg-rs:Type>Face</mwg-rs:Type>\
                     <mwg-rs:Area stArea:x=\"0.7\" stArea:y=\"0.3\" stArea:w=\"0.2\" stArea:h=\"0.2\"/>\
                     </rdf:li></rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"
                );
                let focus = parse_xmp_focus(
                    &xmp_closed,
                    size,
                    Orientation::IDENTITY,
                    Orientation::IDENTITY,
                )
                .expect("second Face item still parses after oversized first item");
                assert_eq!(focus.source, MetadataFocusSource::Mwg);
                assert!((focus.x - 0.6).abs() < 1e-6);

                // Unclosed <rdf:li> longer than 4096 bytes (`rest.len().min(4096)`).
                let unclosed_li =
                    straddle_cap("<rdf:li><mwg-rs:Name>", 4096, ch, lead, "</mwg-rs:Name>");
                let xmp_unclosed = format!(
                    "<x:xmpmeta><mwg-rs:RegionList><rdf:Bag>{unclosed_li}</rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"
                );
                assert_eq!(
                    parse_xmp_focus(
                        &xmp_unclosed,
                        size,
                        Orientation::IDENTITY,
                        Orientation::IDENTITY,
                    ),
                    None
                );
            }
        }
    }

    #[test]
    fn iptc_and_mwg_regions_transform_through_user_geometry_transform() {
        use crate::pipeline::Rotation;

        let size = Size::new(1000, 500).unwrap();
        // IPTC region in stored coordinates at top-left (0.1, 0.2, 0.2, 0.3).
        // With EXIF 6 (90 CW) + user Deg270 (270 CW), the fused transform is
        // Identity, so the region stays at (0.1, 0.2, 0.2, 0.3).
        let iptc_xmp = r#"
        <x:xmpmeta><rdf:RDF><rdf:Description>
          <Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="relative"
            Iptc4xmpExt:rbX="0.1" Iptc4xmpExt:rbY="0.2" Iptc4xmpExt:rbW="0.2" Iptc4xmpExt:rbH="0.3"/>
        </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let cancelled = parse_xmp_focus(
            iptc_xmp,
            size,
            Orientation::from_exif(6).unwrap(),
            Orientation::from_rotation(Rotation::Deg270),
        )
        .expect("cancelled IPTC focus");
        assert!((cancelled.x - 0.1).abs() < 1e-6);
        assert!((cancelled.y - 0.2).abs() < 1e-6);
        assert!((cancelled.width - 0.2).abs() < 1e-6);
        assert!((cancelled.height - 0.3).abs() < 1e-6);

        // MWG region in EXIF-upright coordinates centered at (0.2, 0.2), size (0.2, 0.2)
        // -> box (0.1, 0.1, 0.2, 0.2) in top-left.
        // After user Deg90 (90 CW), top-left moves to top-right (0.7, 0.1, 0.2, 0.2).
        let mwg_xmp = r#"
        <x:xmpmeta><mwg-rs:RegionList><rdf:Bag><rdf:li>
          <mwg-rs:Type>Face</mwg-rs:Type>
          <mwg-rs:Area stArea:x="0.2" stArea:y="0.2" stArea:w="0.2" stArea:h="0.2" stArea:unit="normalized"/>
        </rdf:li></rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"#;
        let rotated = parse_xmp_focus(
            mwg_xmp,
            size,
            Orientation::from_exif(6).unwrap(),
            Orientation::from_rotation(Rotation::Deg90),
        )
        .expect("rotated MWG focus");
        assert_eq!(rotated.source, MetadataFocusSource::Mwg);
        assert!((rotated.x - 0.7).abs() < 1e-6);
        assert!((rotated.y - 0.1).abs() < 1e-6);
        assert!((rotated.width - 0.2).abs() < 1e-6);
        assert!((rotated.height - 0.2).abs() < 1e-6);
        let super::FocusCenter::Normalized { x: cx, y: cy } = rotated.center else {
            panic!("expected normalized MWG center");
        };
        assert!((cx - 0.8).abs() < 1e-12);
        assert!((cy - 0.2).abs() < 1e-12);
    }

    #[test]
    fn centered_mwg_region_preserves_exact_midpoint_under_mirrors_and_rotations() {
        use crate::pipeline::Rotation;

        // Regression test: an MWG region centered at x=0.5, w=0.3 has
        // top-left x = 0.35_f32; reconstructing center via (1.0 - 0.35 - 0.3) + 0.15
        // gave 0.49999997_f32 and shifted an 8px crop on a 16px image from x=4 to x=3.
        let mwg_xmp = r#"
        <x:xmpmeta><mwg-rs:RegionList><rdf:Bag><rdf:li>
          <mwg-rs:Type>Face</mwg-rs:Type>
          <mwg-rs:Area stArea:x="0.5" stArea:y="0.5" stArea:w="0.3" stArea:h="0.3" stArea:unit="normalized"/>
        </rdf:li></rdf:Bag></mwg-rs:RegionList></x:xmpmeta>"#;
        let size = Size::new(16, 8).unwrap();
        for (rotation, flip_v, flop_h) in [
            (Rotation::None, false, false),
            (Rotation::None, false, true),
            (Rotation::None, true, false),
            (Rotation::Deg180, false, false),
            (Rotation::Deg90, false, false),
            (Rotation::Deg270, false, false),
        ] {
            let user_orient = Orientation::from_user_transform(rotation, flip_v, flop_h);
            let focus = parse_xmp_focus(mwg_xmp, size, Orientation::IDENTITY, user_orient)
                .expect("centered MWG focus");
            assert_eq!(focus.source, MetadataFocusSource::Mwg);
            assert_eq!(
                focus.center,
                super::FocusCenter::Normalized { x: 0.5, y: 0.5 },
                "exact center drifted for rot={rotation:?}, flip={flip_v}, flop={flop_h}"
            );
        }
    }

    #[test]
    fn iptc_pixel_region_preserves_exact_mirrored_center_for_every_integer_offset() {
        use crate::pipeline::Rotation;

        // Regression test: on a 24×16 image with IPTC rbUnit="pixel",
        // rbX=5, rbW=16 (or rbX=2, rbW=16) under flop, normalizing by 24 and
        // multiplying back loses precision and floors to x-1.
        let size = Size::new(24, 16).unwrap();
        for rb_x in 0..=8_u32 {
            let xmp = format!(
                r#"<x:xmpmeta><rdf:RDF><rdf:Description>
                  <Iptc4xmpExt:RegionBoundary Iptc4xmpExt:rbShape="rectangle" Iptc4xmpExt:rbUnit="pixel"
                    Iptc4xmpExt:rbX="{rb_x}" Iptc4xmpExt:rbY="2" Iptc4xmpExt:rbW="16" Iptc4xmpExt:rbH="4"/>
                </rdf:Description></rdf:RDF></x:xmpmeta>"#
            );
            let stored_cx = f64::from(rb_x) + 8.0;
            let mirrored_cx = 24.0 - stored_cx;

            let horiz_mirror = parse_xmp_focus(
                &xmp,
                size,
                Orientation::IDENTITY,
                Orientation::FLOP_HORIZONTAL,
            )
            .expect("flopped IPTC pixel focus");
            assert_eq!(
                horiz_mirror.center,
                super::FocusCenter::DisplayPixels {
                    x: mirrored_cx,
                    y: 4.0,
                },
                "exact pixel center drifted under flop for rbX={rb_x}"
            );

            let vert_mirror = parse_xmp_focus(
                &xmp,
                size,
                Orientation::IDENTITY,
                Orientation::FLIP_VERTICAL,
            )
            .expect("flipped IPTC pixel focus");
            assert_eq!(
                vert_mirror.center,
                super::FocusCenter::DisplayPixels {
                    x: stored_cx,
                    y: 12.0,
                },
                "exact pixel center drifted under flip for rbX={rb_x}"
            );

            let rot90 = parse_xmp_focus(
                &xmp,
                size,
                Orientation::IDENTITY,
                Orientation::from_rotation(Rotation::Deg90),
            )
            .expect("Deg90 IPTC pixel focus");
            assert_eq!(
                rot90.center,
                super::FocusCenter::DisplayPixels {
                    x: 12.0,
                    y: stored_cx,
                }
            );

            let rot270 = parse_xmp_focus(
                &xmp,
                size,
                Orientation::IDENTITY,
                Orientation::from_rotation(Rotation::Deg270),
            )
            .expect("Deg270 IPTC pixel focus");
            assert_eq!(
                rot270.center,
                super::FocusCenter::DisplayPixels {
                    x: 4.0,
                    y: mirrored_cx,
                }
            );
        }
    }
}
