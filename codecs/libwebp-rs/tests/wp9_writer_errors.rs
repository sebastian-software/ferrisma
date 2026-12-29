//! WP9 differential test: `WebPMemoryWriter` (`WebPMemoryWriterInit`, `WebPMemoryWrite`
//! and `WebPMemoryWriterClear`, `src/enc/picture_enc.c`), `WebPEncodingSetError` and
//! `WebPReportProgress` (`src/enc/webp_enc.c`). The probe
//! `tools/oracle/probes/wp9/writer_errors.c` runs one sequence of commands in one
//! process, so the writer, the picture and the hook persist across the commands. The
//! test runs the same sequence on the Rust translation.
//!
//! The writes cross the 8192-byte minimum and the doubling, the error setter keeps
//! the oldest error, and the progress hook aborts while it is below its threshold.

#[path = "support/oracle.rs"]
mod oracle;

use std::cell::Cell;
use std::rc::Rc;

use ferrisma_testkit::digest::{FNV1A64_OFFSET_BASIS, fnv1a64, fnv1a64_update};
use oracle::{Fields, Oracle};
use webp::enc::picture_csp_enc::{
    webp_picture_argb_to_yuva, webp_picture_argb_to_yuva_dithered, webp_picture_has_transparency,
    webp_picture_import_bgr, webp_picture_import_bgra, webp_picture_import_bgrx,
    webp_picture_import_rgb, webp_picture_import_rgba, webp_picture_import_rgbx,
    webp_picture_sharp_argb_to_yuva, webp_picture_smart_argb_to_yuva, webp_picture_yuva_to_argb,
};
use webp::enc::picture_enc::{
    webp_memory_write, webp_memory_writer_clear, webp_memory_writer_init, webp_picture_alloc,
    webp_picture_free,
};
use webp::enc::picture_psnr_enc::{webp_picture_distortion, webp_plane_distortion};
use webp::enc::picture_rescale_enc::{
    webp_picture_copy, webp_picture_crop, webp_picture_is_view, webp_picture_rescale,
    webp_picture_view,
};
use webp::enc::picture_tools_enc::{webp_blend_alpha, webp_cleanup_transparent_area};
use webp::enc::webp_enc::{webp_encode, webp_encoding_set_error, webp_report_progress};
use webp::webp::encode::{
    WebPConfig, WebPEncCSP, WebPEncodingError, WebPMemoryWriter, WebPPicture, webp_config_init,
    webp_picture_init,
};
use webp::webp::types::{PlaneOffset, PlaneStorage};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn writer_errors_and_progress_match_the_c_functions() {
    let Some(oracle) = Oracle::locate("writer_errors_and_progress_match_the_c_functions") else {
        return;
    };
    let probe = oracle.probe("wp9", "writer_errors");

    let mut stdin = String::new();
    let mut expected = Fields::new();

    let mut writer = WebPMemoryWriter::default();
    let mut picture = WebPPicture::default();
    let hook_calls = Rc::new(Cell::new(0_i32));
    let threshold = Rc::new(Cell::new(0_i32));

    // The writer starts empty, and the first write allocates the 8192-byte minimum.
    stdin.push_str("writer_init\n");
    webp_memory_writer_init(&mut writer);
    expected = expected
        .with("size", writer.size)
        .with("max_size", writer.max_size)
        .with("mem_null", i32::from(writer.mem.is_empty()));

    let writes: [&[u8]; 6] = [
        &[1, 2, 3],
        &[4, 5],
        &[],
        &[6; 8189],
        &[7; 10],
        &[8, 9, 10, 11],
    ];
    for data in writes {
        let text = if data.is_empty() {
            "-".to_owned()
        } else {
            hex(data)
        };
        stdin.push_str(&format!("write {} {text}\n", data.len()));
        let ret = webp_memory_write(&mut writer, data);
        expected = expected
            .with("ret", i32::from(ret))
            .with("size", writer.size)
            .with("max_size", writer.max_size);
        if !writer.mem.is_empty() {
            expected = expected.hex("mem", &writer.mem[..writer.size]);
        }
    }

    stdin.push_str("writer_clear\n");
    webp_memory_writer_clear(&mut writer);
    expected = expected
        .with("size", writer.size)
        .with("max_size", writer.max_size)
        .with("mem_null", i32::from(writer.mem.is_empty()));

    // The picture's error code keeps the oldest error (ADR 0003).
    stdin.push_str("picture_init\n");
    let _ = webp_picture_init(&mut picture);
    expected = expected.with("error", picture.error_code.0);

    for code in [0_u32, 0, 5, 3, 1] {
        stdin.push_str(&format!("set {code}\n"));
        let held = webp_encoding_set_error(&mut picture, WebPEncodingError(code));
        // The C setter returns 0; the Rust one returns the code the picture holds.
        expected = expected.with("ret", 0).with("error", picture.error_code.0);
        assert_eq!(held, picture.error_code);
    }

    // The hook continues while the percent is below the threshold, and each call
    // counts. The store changes only when the percent does.
    stdin.push_str("hook 50\n");
    threshold.set(50);
    let counter = Rc::clone(&hook_calls);
    let limit = Rc::clone(&threshold);
    picture.progress_hook = Some(Box::new(move |percent| {
        counter.set(counter.get() + 1);
        percent < limit.get()
    }));
    expected = expected.with("hook", 1);

    for (store, percent) in [(0_i32, 0_i32), (0, 20), (20, 20), (20, 60), (60, 70)] {
        stdin.push_str(&format!("progress {store} {percent}\n"));
        hook_calls.set(0);
        let mut value = store;
        let result = webp_report_progress(&mut picture, percent, Some(&mut value));
        expected = expected
            .with("ret", i32::from(result.is_ok()))
            .with("store", value)
            .with("error", picture.error_code.0)
            .with("hook_calls", hook_calls.get());
    }

    stdin.push_str("progress_null 10\n");
    hook_calls.set(0);
    let result = webp_report_progress(&mut picture, 10, None);
    expected = expected
        .with("ret", i32::from(result.is_ok()))
        .with("error", picture.error_code.0)
        .with("hook_calls", hook_calls.get());

    let c_output = probe.run::<&str>(&[], stdin.as_bytes()).success().fields();
    assert_eq!(c_output, expected);
}

//------------------------------------------------------------------------------
// Migrated from the former `abi/tests/wp13_abi.rs`: extended WebPMemoryWriter
// sequences (including 100,000-byte write and growth beyond doubling) and
// seeded picture-operation + WebPPlaneDistortion sequences compared directly
// against `tools/oracle/probes/wp13/api.c`.

/// Matches `Fill` in `tools/oracle/probes/wp13/api.c`.
fn api_fill(size: usize, seed: u32, amode: i32) -> Vec<u8> {
    let mut s = seed | 1;
    (0..size)
        .map(|i| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let mut byte = s as u8;
            if i & 3 == 3 {
                if amode == 1 {
                    byte = 0xff;
                }
                if amode == 2 {
                    byte = if byte & 0x10 != 0 { 0xff } else { 0 };
                }
            }
            byte
        })
        .collect()
}

/// SplitMix64 generator matching `Seq` in the former `abi/tests/wp13_abi.rs`.
struct Seq(u64);

impl Seq {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: i64) -> i64 {
        (self.next() % bound as u64) as i64
    }
}

/// Safe sentinel plane offset representing the unread `JUNK8`/`JUNK32`
/// addresses of `tools/oracle/probes/wp13/api.c` (`junk` command): its region
/// index is out of bounds so any accidental read panics immediately.
const JUNK_PLANE: PlaneOffset = PlaneOffset {
    region: usize::MAX,
    offset: 0,
};

fn format_plane_u8(
    storage: &PlaneStorage<'_, u8>,
    plane: Option<PlaneOffset>,
    stride: i32,
    width: i32,
    height: i32,
    samples: bool,
) -> String {
    let Some(plane) = plane else {
        return "-".to_owned();
    };
    if plane == JUNK_PLANE {
        return "j".to_owned();
    }
    if !samples {
        return "+".to_owned();
    }
    let slice = storage.region(plane.region).unwrap();
    let mut hash = FNV1A64_OFFSET_BASIS;
    let w = width.max(0) as usize;
    for y in 0..height.max(0) {
        let start = plane
            .offset
            .checked_add_signed((i64::from(y) * i64::from(stride)) as isize)
            .unwrap();
        hash = fnv1a64_update(hash, &slice[start..start + w]);
    }
    format!("{hash:016x}")
}

fn format_plane_argb(
    storage: &PlaneStorage<'_, u32>,
    plane: Option<PlaneOffset>,
    stride: i32,
    width: i32,
    height: i32,
    samples: bool,
) -> String {
    let Some(plane) = plane else {
        return "-".to_owned();
    };
    if plane == JUNK_PLANE {
        return "j".to_owned();
    }
    if !samples {
        return "+".to_owned();
    }
    let slice = storage.region(plane.region).unwrap();
    let mut hash = FNV1A64_OFFSET_BASIS;
    let w = width.max(0) as usize;
    for y in 0..height.max(0) {
        let start = plane
            .offset
            .checked_add_signed((i64::from(y) * i64::from(stride)) as isize)
            .unwrap();
        for &v in &slice[start..start + w] {
            hash = fnv1a64_update(hash, &v.to_le_bytes());
        }
    }
    format!("{hash:016x}")
}

/// Formats `PrintPicture` matching `tools/oracle/probes/wp13/api.c`.
fn format_picture(pic: &WebPPicture<'_>, samples: bool) -> String {
    let w = pic.width.max(0);
    let h = pic.height.max(0);
    let uv_w = (w + 1) >> 1;
    let uv_h = (h + 1) >> 1;
    format!(
        "{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        pic.use_argb,
        pic.colorspace.0,
        pic.width,
        pic.height,
        pic.y_stride,
        pic.uv_stride,
        pic.a_stride,
        pic.argb_stride,
        i32::from(webp_picture_is_view(pic)),
        format_plane_u8(&pic.yuva, pic.y, pic.y_stride, w, h, samples),
        format_plane_u8(&pic.yuva, pic.u, pic.uv_stride, uv_w, uv_h, samples),
        format_plane_u8(&pic.yuva, pic.v, pic.uv_stride, uv_w, uv_h, samples),
        format_plane_u8(&pic.yuva, pic.a, pic.a_stride, w, h, samples),
        format_plane_argb(&pic.argb_storage, pic.argb, pic.argb_stride, w, h, samples),
    )
}

fn copy_plane_padded(
    storage: &PlaneStorage<'_, u8>,
    plane: PlaneOffset,
    src_stride: i32,
    width: usize,
    height: usize,
    dst_stride: usize,
) -> Vec<u8> {
    let src = storage.region(plane.region).unwrap();
    let mut dst = vec![0x5a_u8; dst_stride * height + 1];
    for y in 0..height {
        let s = plane
            .offset
            .checked_add_signed((y as i64 * i64::from(src_stride)) as isize)
            .unwrap();
        dst[y * dst_stride..y * dst_stride + width].copy_from_slice(&src[s..s + width]);
    }
    dst
}

/// Moves `pic`'s planes into caller-owned padded storage
/// (`PlaneStorage::External`, so `webp_picture_is_view` reports `true`),
/// matching `ToCaller` in `api.c`.
fn to_caller(pic: &mut WebPPicture<'static>, pad: usize) {
    let w = pic.width as usize;
    let h = pic.height as usize;
    let (old_y_stride, old_uv_stride, old_a_stride, old_argb_stride) =
        (pic.y_stride, pic.uv_stride, pic.a_stride, pic.argb_stride);
    if pic.use_argb != 0 {
        let stride = w + pad;
        let plane = pic.argb.unwrap();
        let src = pic.argb_storage.region(plane.region).unwrap();
        let mut argb = vec![0x5a5a_5a5a_u32; stride * h + 1];
        for y in 0..h {
            let s = plane.offset + y * pic.argb_stride as usize;
            argb[y * stride..y * stride + w].copy_from_slice(&src[s..s + w]);
        }
        webp_picture_free(pic);
        pic.argb_storage = PlaneStorage::External(vec![Box::leak(argb.into_boxed_slice())]);
        pic.argb = Some(PlaneOffset {
            region: 0,
            offset: 0,
        });
        pic.argb_stride = stride as i32;
        pic.y_stride = old_y_stride;
        pic.uv_stride = old_uv_stride;
        pic.a_stride = old_a_stride;
        pic.y = None;
        pic.u = None;
        pic.v = None;
        pic.a = None;
    } else {
        let uv_w = w.div_ceil(2);
        let uv_h = h.div_ceil(2);
        let y_buf = copy_plane_padded(&pic.yuva, pic.y.unwrap(), pic.y_stride, w, h, w + pad);
        let u_buf = copy_plane_padded(
            &pic.yuva,
            pic.u.unwrap(),
            pic.uv_stride,
            uv_w,
            uv_h,
            uv_w + pad,
        );
        let v_buf = copy_plane_padded(
            &pic.yuva,
            pic.v.unwrap(),
            pic.uv_stride,
            uv_w,
            uv_h,
            uv_w + pad,
        );
        let a_buf = pic
            .a
            .map(|a| copy_plane_padded(&pic.yuva, a, pic.a_stride, w, h, w + pad));
        webp_picture_free(pic);
        let mut regions: Vec<&'static mut [u8]> = vec![
            Box::leak(y_buf.into_boxed_slice()),
            Box::leak(u_buf.into_boxed_slice()),
            Box::leak(v_buf.into_boxed_slice()),
        ];
        pic.y = Some(PlaneOffset {
            region: 0,
            offset: 0,
        });
        pic.u = Some(PlaneOffset {
            region: 1,
            offset: 0,
        });
        pic.v = Some(PlaneOffset {
            region: 2,
            offset: 0,
        });
        pic.y_stride = (w + pad) as i32;
        pic.uv_stride = (uv_w + pad) as i32;
        pic.a_stride = old_a_stride;
        pic.argb_stride = old_argb_stride;
        if let Some(a) = a_buf {
            regions.push(Box::leak(a.into_boxed_slice()));
            pic.a = Some(PlaneOffset {
                region: 3,
                offset: 0,
            });
            pic.a_stride = (w + pad) as i32;
        }
        pic.yuva = PlaneStorage::External(regions);
        pic.argb = None;
    }
}

fn push_result(out: &mut Fields, ret: bool, pic: &WebPPicture<'_>, samples: bool) {
    out.0.push(("ret".to_owned(), i32::from(ret).to_string()));
    out.0
        .push(("error".to_owned(), pic.error_code.0.to_string()));
    out.0.push(("pic".to_owned(), format_picture(pic, samples)));
}

fn import_generated(
    pic: &mut WebPPicture<'_>,
    kind: i32,
    stride: i32,
    seed: u32,
    amode: i32,
) -> bool {
    let rows = pic.height.max(1) as usize;
    let row = stride.unsigned_abs() as usize;
    let buf = api_fill(rows * row + 64, seed, amode);
    let (data, eff_stride) = if stride < 0 {
        let mut reversed = vec![0u8; rows * row];
        for y in 0..rows {
            let src_start = (rows - 1 - y) * row;
            reversed[y * row..(y + 1) * row].copy_from_slice(&buf[src_start..src_start + row]);
        }
        (reversed, row as i32)
    } else {
        (buf, stride)
    };
    match kind {
        0 => webp_picture_import_rgb(pic, &data, eff_stride),
        1 => webp_picture_import_rgba(pic, &data, eff_stride),
        2 => webp_picture_import_rgbx(pic, &data, eff_stride),
        3 => webp_picture_import_bgr(pic, &data, eff_stride),
        4 => webp_picture_import_bgra(pic, &data, eff_stride),
        5 => webp_picture_import_bgrx(pic, &data, eff_stride),
        _ => unreachable!(),
    }
}

fn storage_slices_mut<'a, T>(storage: &'a mut PlaneStorage<'_, T>) -> Vec<&'a mut [T]> {
    match storage {
        PlaneStorage::Internal(v) => vec![v.as_mut_slice()],
        PlaneStorage::External(regions) => regions.iter_mut().map(|r| &mut **r).collect(),
        PlaneStorage::Shared(_) => panic!("expected mutable plane storage"),
    }
}

/// Applies `cleanup` or `blend` to a sub-rectangle view of `src` through safe
/// `PlaneStorage::External` borrowing `src`'s mutable planes in place (matching
/// C's writable `WebPPictureView`), returning the formatted `pic` line of the
/// view after the operation.
fn mutate_view_in_place(
    src: &mut WebPPicture<'_>,
    meta: &WebPPicture<'_>,
    blend_rgb: Option<u32>,
) -> String {
    let mut mut_view = WebPPicture::default();
    assert!(webp_picture_init(&mut mut_view));
    mut_view.use_argb = meta.use_argb;
    mut_view.colorspace = meta.colorspace;
    mut_view.width = meta.width;
    mut_view.height = meta.height;
    mut_view.y = meta.y;
    mut_view.u = meta.u;
    mut_view.v = meta.v;
    mut_view.a = meta.a;
    mut_view.argb = meta.argb;
    mut_view.y_stride = meta.y_stride;
    mut_view.uv_stride = meta.uv_stride;
    mut_view.a_stride = meta.a_stride;
    mut_view.argb_stride = meta.argb_stride;
    mut_view.error_code = meta.error_code;
    if meta.use_argb != 0 {
        mut_view.argb_storage = PlaneStorage::External(storage_slices_mut(&mut src.argb_storage));
    } else {
        match &mut src.yuva {
            PlaneStorage::Internal(v) => {
                // Split the single internal YUVA allocation into one mutable
                // region per plane so `PlaneStorage::External` has distinct
                // regions for Y, U, V (and A).
                let y0 = src.y.map_or(0, |p| p.offset);
                let u0 = src.u.map_or(v.len(), |p| p.offset);
                let v0 = src.v.map_or(v.len(), |p| p.offset);
                let a0 = src.a.map_or(v.len(), |p| p.offset);
                let (y_slice, rest) = v.split_at_mut(u0);
                let (u_slice, rest) = rest.split_at_mut(v0 - u0);
                let mut regions = vec![y_slice, u_slice];
                if src.a.is_some() {
                    let (v_slice, a_slice) = rest.split_at_mut(a0 - v0);
                    regions.push(v_slice);
                    regions.push(a_slice);
                } else {
                    regions.push(rest);
                }
                mut_view.y = meta.y.map(|p| PlaneOffset {
                    region: 0,
                    offset: p.offset - y0,
                });
                mut_view.u = meta.u.map(|p| PlaneOffset {
                    region: 1,
                    offset: p.offset - u0,
                });
                mut_view.v = meta.v.map(|p| PlaneOffset {
                    region: 2,
                    offset: p.offset - v0,
                });
                mut_view.a = meta.a.map(|p| PlaneOffset {
                    region: 3,
                    offset: p.offset - a0,
                });
                mut_view.yuva = PlaneStorage::External(regions);
            }
            PlaneStorage::External(regions) => {
                mut_view.yuva =
                    PlaneStorage::External(regions.iter_mut().map(|r| &mut **r).collect());
            }
            PlaneStorage::Shared(_) => panic!("expected mutable YUVA storage"),
        }
    }
    match blend_rgb {
        None => webp_cleanup_transparent_area(&mut mut_view),
        Some(rgb) => webp_blend_alpha(&mut mut_view, rgb),
    }
    format_picture(&mut_view, true)
}

#[test]
fn wp13_memory_writer_sequences_match_c() {
    let test = "wp13_memory_writer_sequences_match_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let sequences: &[&[usize]] = &[
        &[0, 1, 8191, 1, 8192, 100_000],
        &[10_000],
        &[0],
        &[5, 5, 5, 5, 5, 5, 5],
        &[8192, 0, 16_384, 1],
    ];
    let mut stdin = String::new();
    let mut expected = Fields::new();
    for sizes in sequences {
        stdin.push_str("writer");
        for &s in *sizes {
            stdin.push_str(&format!(" {s}"));
        }
        stdin.push('\n');

        expected.0.push(("cmd".to_owned(), "writer".to_owned()));
        let mut writer = WebPMemoryWriter::default();
        webp_memory_writer_init(&mut writer);
        for (i, &sz) in sizes.iter().enumerate() {
            let data = api_fill(sz + 1, (i + 7) as u32, 0);
            let ret = webp_memory_write(&mut writer, &data[..sz]);
            let digest = fnv1a64(&writer.mem[..writer.size]);
            expected.0.push((
                "write".to_owned(),
                format!(
                    "{},{},{},{digest:016x}",
                    i32::from(ret),
                    writer.size,
                    writer.max_size
                ),
            ));
        }
        webp_memory_writer_clear(&mut writer);
        expected.0.push((
            "clear".to_owned(),
            format!(
                "{},{},{}",
                writer.size,
                writer.max_size,
                i32::from(writer.mem.is_empty())
            ),
        ));
    }
    let raw_c = oracle
        .probe("wp13", "api")
        .run::<&str>(&[], stdin.as_bytes())
        .success()
        .fields();
    // Drop C-only `write.null` (`custom_ptr == NULL`) and `writer.pad[0]`
    // (uninitialized 0xa5 pattern preserved by C `WebPMemoryWriterInit`).
    let c_output = Fields(
        raw_c
            .0
            .into_iter()
            .filter(|(k, _)| k != "write.null")
            .map(|(k, v)| {
                if k == "write" {
                    let trimmed = v.rsplit_once(',').map_or(v.as_str(), |(head, _)| head);
                    (k, trimmed.to_owned())
                } else {
                    (k, v)
                }
            })
            .collect(),
    );
    assert_eq!(c_output, expected, "{test}: memory writer mismatch");
}

#[test]
fn wp13_picture_functions_match_c() {
    let test = "wp13_picture_functions_match_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let mut stdin = String::new();
    let mut expected = Fields::new();
    let mut pics: [WebPPicture<'static>; 4] = std::array::from_fn(|_| {
        let mut p = WebPPicture::default();
        assert!(webp_picture_init(&mut p));
        p
    });
    let mut seq = Seq(0x13a2);

    // Allocation, including invalid dimensions and colorspaces.
    for (use_argb, cs, w, h) in [
        (0, 0, 7, 5),
        (0, 4, 7, 5),
        (1, 0, 7, 5),
        (0, 0, 0, 5),
        (1, 0, 5, -1),
        (0, 1, 4, 4),
        (0, 4, 1, 1),
        (1, 4, 16384, 2),
    ] {
        stdin.push_str("init 3\n");
        expected.0.push(("cmd".into(), "init".into()));
        let ok = webp_picture_init(&mut pics[3]);
        expected.0.push(("ret".into(), i32::from(ok).to_string()));

        stdin.push_str(&format!("set 3 {use_argb} {cs} {w} {h}\n"));
        expected.0.push(("cmd".into(), "set".into()));
        pics[3].use_argb = use_argb;
        pics[3].colorspace = WebPEncCSP(cs);
        pics[3].width = w;
        pics[3].height = h;

        stdin.push_str("alloc 3\n");
        expected.0.push(("cmd".into(), "alloc".into()));
        let ret = webp_picture_alloc(&mut pics[3]).is_ok();
        push_result(&mut expected, ret, &pics[3], false);

        stdin.push_str("isview 3\n");
        expected.0.push(("cmd".into(), "isview".into()));
        expected.0.push((
            "ret".into(),
            i32::from(webp_picture_is_view(&pics[3])).to_string(),
        ));

        stdin.push_str("alloc 3\n");
        expected.0.push(("cmd".into(), "alloc".into()));
        let ret = webp_picture_alloc(&mut pics[3]).is_ok();
        push_result(&mut expected, ret, &pics[3], false);

        stdin.push_str("free 3\n");
        expected.0.push(("cmd".into(), "free".into()));
        webp_picture_free(&mut pics[3]);
        expected
            .0
            .push(("pic".into(), format_picture(&pics[3], true)));

        stdin.push_str("isview 3\n");
        expected.0.push(("cmd".into(), "isview".into()));
        expected.0.push((
            "ret".into(),
            i32::from(webp_picture_is_view(&pics[3])).to_string(),
        ));
    }

    // 160 seeded picture-operation sequences (matching `abi_picture_functions_match_c`).
    for _ in 0..160 {
        let (w, h) = (1 + seq.below(40), 1 + seq.below(30));
        let use_argb = seq.below(2) as i32;
        let kind = seq.below(6) as i32;
        let step = if kind == 0 || kind == 3 { 3 } else { 4 };
        let mut stride = match seq.below(4) {
            0 => step * w,
            1 => step * w + 1 + seq.below(9),
            2 => -(step * w + seq.below(5)),
            _ => step * w + 4 * seq.below(3),
        };
        if kind == 1 && use_argb == 1 && h > 1 && stride % 4 != 0 {
            stride = stride.signum() * ((stride.abs() + 3) / 4 * 4);
        }

        stdin.push_str("init 0\n");
        expected.0.push(("cmd".into(), "init".into()));
        let ok = webp_picture_init(&mut pics[0]);
        expected.0.push(("ret".into(), i32::from(ok).to_string()));

        stdin.push_str(&format!("set 0 {use_argb} 0 {w} {h}\n"));
        expected.0.push(("cmd".into(), "set".into()));
        pics[0].use_argb = use_argb;
        pics[0].colorspace = WebPEncCSP(0);
        pics[0].width = w as i32;
        pics[0].height = h as i32;

        let seed = seq.below(1 << 30) as u32;
        let amode = seq.below(3) as i32;
        stdin.push_str(&format!("import 0 {kind} {stride} {seed} {amode}\n"));
        expected.0.push(("cmd".into(), "import".into()));
        let ret = import_generated(&mut pics[0], kind, stride as i32, seed, amode);
        push_result(&mut expected, ret, &pics[0], true);

        if seq.below(3) == 0 {
            let pad = seq.below(6) as usize;
            stdin.push_str(&format!("caller 0 {pad}\n"));
            expected.0.push(("cmd".into(), "caller".into()));
            to_caller(&mut pics[0], pad);
            expected
                .0
                .push(("pic".into(), format_picture(&pics[0], true)));
        }

        for _ in 0..1 + seq.below(5) {
            match seq.below(13) {
                0 => {
                    stdin.push_str("copy 0 1\n");
                    expected.0.push(("cmd".into(), "copy".into()));
                    let [p0, p1, ..] = &mut pics;
                    let ret = webp_picture_copy(p0, p1).is_ok();
                    push_result(&mut expected, ret, p1, true);

                    let metric = seq.below(3) as i32;
                    stdin.push_str(&format!("distortion 0 1 {metric}\n"));
                    expected.0.push(("cmd".into(), "distortion".into()));
                    let mut res = [0.0f32; 5];
                    let ret = webp_picture_distortion(&pics[0], &pics[1], metric, &mut res);
                    expected.0.push(("ret".into(), i32::from(ret).to_string()));
                    if ret {
                        expected.0.push((
                            "result".into(),
                            format!(
                                "{:08x},{:08x},{:08x},{:08x},{:08x}",
                                res[0].to_bits(),
                                res[1].to_bits(),
                                res[2].to_bits(),
                                res[3].to_bits(),
                                res[4].to_bits()
                            ),
                        ));
                    }

                    stdin.push_str("free 1\n");
                    expected.0.push(("cmd".into(), "free".into()));
                    webp_picture_free(&mut pics[1]);
                    expected
                        .0
                        .push(("pic".into(), format_picture(&pics[1], true)));
                }
                1 => {
                    let (l, t) = ((seq.below(w + 2) - 1) as i32, (seq.below(h + 2) - 1) as i32);
                    let (vw, vh) = ((1 + seq.below(w)) as i32, (1 + seq.below(h)) as i32);
                    stdin.push_str("init 2\n");
                    expected.0.push(("cmd".into(), "init".into()));
                    let mut view_pic = WebPPicture::default();
                    let ok = webp_picture_init(&mut view_pic);
                    expected.0.push(("ret".into(), i32::from(ok).to_string()));

                    stdin.push_str(&format!("view 0 {l} {t} {vw} {vh} 2\n"));
                    expected.0.push(("cmd".into(), "view".into()));
                    let ret = match webp_picture_view(&pics[0], l, t, vw, vh) {
                        Some(v) => {
                            view_pic = v;
                            true
                        }
                        None => false,
                    };
                    push_result(&mut expected, ret, &view_pic, true);

                    stdin.push_str("isview 2\n");
                    expected.0.push(("cmd".into(), "isview".into()));
                    expected.0.push((
                        "ret".into(),
                        i32::from(webp_picture_is_view(&view_pic)).to_string(),
                    ));

                    stdin.push_str("transparent 2\n");
                    expected.0.push(("cmd".into(), "transparent".into()));
                    expected.0.push((
                        "ret".into(),
                        i32::from(webp_picture_has_transparency(&view_pic)).to_string(),
                    ));

                    // Exact 4-way draw matching `abi_picture_functions_match_c`:
                    // `cleanup` and `blend` mutate `pics[0]` in place through a
                    // safe `PlaneStorage::External` sub-rectangle view.
                    let free_line = match seq.below(4) {
                        0 => {
                            stdin.push_str("cleanup 2\n");
                            expected.0.push(("cmd".into(), "cleanup".into()));
                            let mut meta = WebPPicture::default();
                            assert!(webp_picture_init(&mut meta));
                            meta.use_argb = view_pic.use_argb;
                            meta.colorspace = view_pic.colorspace;
                            meta.width = view_pic.width;
                            meta.height = view_pic.height;
                            meta.y = view_pic.y;
                            meta.u = view_pic.u;
                            meta.v = view_pic.v;
                            meta.a = view_pic.a;
                            meta.argb = view_pic.argb;
                            meta.y_stride = view_pic.y_stride;
                            meta.uv_stride = view_pic.uv_stride;
                            meta.a_stride = view_pic.a_stride;
                            meta.argb_stride = view_pic.argb_stride;
                            meta.error_code = view_pic.error_code;
                            drop(view_pic);
                            let line = if ret {
                                mutate_view_in_place(&mut pics[0], &meta, None)
                            } else {
                                webp_cleanup_transparent_area(&mut meta);
                                format_picture(&meta, true)
                            };
                            expected.0.push(("pic".into(), line));
                            webp_picture_free(&mut meta);
                            format_picture(&meta, true)
                        }
                        1 => {
                            let rgb = seq.below(1 << 24) as u32;
                            stdin.push_str(&format!("blend 2 {rgb}\n"));
                            expected.0.push(("cmd".into(), "blend".into()));
                            let mut meta = WebPPicture::default();
                            assert!(webp_picture_init(&mut meta));
                            meta.use_argb = view_pic.use_argb;
                            meta.colorspace = view_pic.colorspace;
                            meta.width = view_pic.width;
                            meta.height = view_pic.height;
                            meta.y = view_pic.y;
                            meta.u = view_pic.u;
                            meta.v = view_pic.v;
                            meta.a = view_pic.a;
                            meta.argb = view_pic.argb;
                            meta.y_stride = view_pic.y_stride;
                            meta.uv_stride = view_pic.uv_stride;
                            meta.a_stride = view_pic.a_stride;
                            meta.argb_stride = view_pic.argb_stride;
                            meta.error_code = view_pic.error_code;
                            drop(view_pic);
                            let line = if ret {
                                mutate_view_in_place(&mut pics[0], &meta, Some(rgb))
                            } else {
                                webp_blend_alpha(&mut meta, rgb);
                                format_picture(&meta, true)
                            };
                            expected.0.push(("pic".into(), line));
                            webp_picture_free(&mut meta);
                            format_picture(&meta, true)
                        }
                        2 => {
                            stdin.push_str("yuva2argb 2\n");
                            expected.0.push(("cmd".into(), "yuva2argb".into()));
                            let ok = webp_picture_yuva_to_argb(&mut view_pic).is_ok();
                            push_result(&mut expected, ok, &view_pic, true);
                            webp_picture_free(&mut view_pic);
                            format_picture(&view_pic, true)
                        }
                        _ => {
                            stdin.push_str("argb2yuva 2 0 -1\n");
                            expected.0.push(("cmd".into(), "argb2yuva".into()));
                            let ok =
                                webp_picture_argb_to_yuva(&mut view_pic, WebPEncCSP(0)).is_ok();
                            push_result(&mut expected, ok, &view_pic, true);
                            webp_picture_free(&mut view_pic);
                            format_picture(&view_pic, true)
                        }
                    };

                    stdin.push_str("print 0\n");
                    expected.0.push(("cmd".into(), "print".into()));
                    expected
                        .0
                        .push(("pic".into(), format_picture(&pics[0], true)));

                    stdin.push_str("free 2\n");
                    expected.0.push(("cmd".into(), "free".into()));
                    expected.0.push(("pic".into(), free_line));
                }
                2 => {
                    let (l, t) = (seq.below(w + 1) as i32, seq.below(h + 1) as i32);
                    let (cw, ch) = (seq.below(w + 1) as i32, seq.below(h + 1) as i32);
                    stdin.push_str(&format!("crop 0 {l} {t} {cw} {ch}\n"));
                    expected.0.push(("cmd".into(), "crop".into()));
                    let ret = webp_picture_crop(&mut pics[0], l, t, cw, ch);
                    push_result(&mut expected, ret, &pics[0], true);
                    break;
                }
                3 => {
                    let (rw, rh) = (seq.below(2 * w + 2) as i32, seq.below(2 * h + 2) as i32);
                    stdin.push_str(&format!("rescale 0 {rw} {rh}\n"));
                    expected.0.push(("cmd".into(), "rescale".into()));
                    let ret = webp_picture_rescale(&mut pics[0], rw, rh).is_ok();
                    push_result(&mut expected, ret, &pics[0], true);
                    break;
                }
                4 => {
                    let dithering_bits = [
                        -1_i32,
                        0,
                        0.5_f32.to_bits() as i32,
                        1.0_f32.to_bits() as i32,
                    ][seq.below(4) as usize];
                    let cs = [0u32, 4, 1][seq.below(3) as usize];
                    stdin.push_str(&format!("argb2yuva 0 {cs} {dithering_bits}\n"));
                    expected.0.push(("cmd".into(), "argb2yuva".into()));
                    let ret = if dithering_bits < 0 {
                        webp_picture_argb_to_yuva(&mut pics[0], WebPEncCSP(cs)).is_ok()
                    } else {
                        webp_picture_argb_to_yuva_dithered(
                            &mut pics[0],
                            WebPEncCSP(cs),
                            f32::from_bits(dithering_bits as u32),
                        )
                        .is_ok()
                    };
                    push_result(&mut expected, ret, &pics[0], true);
                }
                5 => {
                    stdin.push_str("sharp 0\n");
                    expected.0.push(("cmd".into(), "sharp".into()));
                    let ret = webp_picture_sharp_argb_to_yuva(&mut pics[0]).is_ok();
                    push_result(&mut expected, ret, &pics[0], true);
                }
                6 => {
                    stdin.push_str("smart 0\n");
                    expected.0.push(("cmd".into(), "smart".into()));
                    let ret = webp_picture_smart_argb_to_yuva(&mut pics[0]).is_ok();
                    push_result(&mut expected, ret, &pics[0], true);
                }
                7 => {
                    stdin.push_str("yuva2argb 0\n");
                    expected.0.push(("cmd".into(), "yuva2argb".into()));
                    let ret = webp_picture_yuva_to_argb(&mut pics[0]).is_ok();
                    push_result(&mut expected, ret, &pics[0], true);
                }
                8 => {
                    stdin.push_str("cleanup 0\n");
                    expected.0.push(("cmd".into(), "cleanup".into()));
                    webp_cleanup_transparent_area(&mut pics[0]);
                    expected
                        .0
                        .push(("pic".into(), format_picture(&pics[0], true)));
                }
                9 => {
                    let rgb = seq.below(1 << 24) as u32;
                    stdin.push_str(&format!("blend 0 {rgb}\n"));
                    expected.0.push(("cmd".into(), "blend".into()));
                    webp_blend_alpha(&mut pics[0], rgb);
                    expected
                        .0
                        .push(("pic".into(), format_picture(&pics[0], true)));
                }
                10 => {
                    stdin.push_str("transparent 0\n");
                    expected.0.push(("cmd".into(), "transparent".into()));
                    expected.0.push((
                        "ret".into(),
                        i32::from(webp_picture_has_transparency(&pics[0])).to_string(),
                    ));
                    stdin.push_str("isview 0\n");
                    expected.0.push(("cmd".into(), "isview".into()));
                    expected.0.push((
                        "ret".into(),
                        i32::from(webp_picture_is_view(&pics[0])).to_string(),
                    ));
                }
                11 => {
                    stdin.push_str("copy 0 1\n");
                    expected.0.push(("cmd".into(), "copy".into()));
                    let [p0, p1, ..] = &mut pics;
                    let ret = webp_picture_copy(p0, p1).is_ok();
                    push_result(&mut expected, ret, p1, true);

                    let rw = (1 + seq.below(w)) as i32;
                    stdin.push_str(&format!("rescale 1 {rw} 0\n"));
                    expected.0.push(("cmd".into(), "rescale".into()));
                    let ret = webp_picture_rescale(&mut pics[1], rw, 0).is_ok();
                    push_result(&mut expected, ret, &pics[1], true);

                    let metric = seq.below(3) as i32;
                    stdin.push_str(&format!("distortion 0 1 {metric}\n"));
                    expected.0.push(("cmd".into(), "distortion".into()));
                    let mut res = [0.0f32; 5];
                    let ret = webp_picture_distortion(&pics[0], &pics[1], metric, &mut res);
                    expected.0.push(("ret".into(), i32::from(ret).to_string()));
                    if ret {
                        expected.0.push((
                            "result".into(),
                            format!(
                                "{:08x},{:08x},{:08x},{:08x},{:08x}",
                                res[0].to_bits(),
                                res[1].to_bits(),
                                res[2].to_bits(),
                                res[3].to_bits(),
                                res[4].to_bits()
                            ),
                        ));
                    }

                    stdin.push_str("free 1\n");
                    expected.0.push(("cmd".into(), "free".into()));
                    webp_picture_free(&mut pics[1]);
                    expected
                        .0
                        .push(("pic".into(), format_picture(&pics[1], true)));
                }
                _ => {
                    let pad = seq.below(4) as usize;
                    stdin.push_str(&format!("caller 0 {pad}\n"));
                    expected.0.push(("cmd".into(), "caller".into()));
                    to_caller(&mut pics[0], pad);
                    expected
                        .0
                        .push(("pic".into(), format_picture(&pics[0], true)));
                }
            }
        }
        stdin.push_str("print 0\n");
        expected.0.push(("cmd".into(), "print".into()));
        expected
            .0
            .push(("pic".into(), format_picture(&pics[0], true)));

        stdin.push_str("free 0\n");
        expected.0.push(("cmd".into(), "free".into()));
        webp_picture_free(&mut pics[0]);
        expected
            .0
            .push(("pic".into(), format_picture(&pics[0], true)));
    }

    // 60 `WebPPlaneDistortion` draws (exact 54 non-excluded commands matching
    // `abi_picture_functions_match_c`).
    let mut planedist_count = 0usize;
    for _ in 0..60 {
        let (w, h) = (seq.below(20) as i32, seq.below(12) as i32);
        let x_step = [1usize, 1, 2, 4][seq.below(4) as usize];
        let stride = (x_step as i64 * i64::from(w) + seq.below(4) - 1) as i32;
        if x_step != 1 && (w == 0 || h == 0) {
            continue;
        }
        planedist_count += 1;
        let metric = seq.below(3) as i32;
        let seed1 = seq.below(1 << 30) as u32;
        let seed2 = seq.below(1 << 30) as u32;
        stdin.push_str(&format!(
            "planedist {w} {h} {stride} {x_step} {metric} {seed1} {seed2}\n"
        ));
        expected.0.push(("cmd".into(), "planedist".into()));
        let size = (stride.max(0) as usize) * (h.max(1) as usize) + 64;
        let src = api_fill(size, seed1, 0);
        let reference = api_fill(size, seed2, 0);
        let mut distortion = -1.0f32;
        let mut result = -1.0f32;
        let ret = webp_plane_distortion(
            &src,
            stride as usize,
            &reference,
            stride as usize,
            w,
            h,
            x_step,
            metric,
            &mut distortion,
            &mut result,
        );
        expected.0.push(("ret".into(), i32::from(ret).to_string()));
        expected.0.push((
            "result".into(),
            format!("{:08x},{:08x}", distortion.to_bits(), result.to_bits()),
        ));
    }

    assert_eq!(
        planedist_count, 54,
        "{test}: expected exact 54 planedist commands"
    );
    let c_output = oracle
        .probe("wp13", "api")
        .run::<&str>(&[], stdin.as_bytes())
        .success()
        .fields();
    for (index, (c, r)) in c_output.0.iter().zip(&expected.0).enumerate() {
        assert_eq!(c, r, "{test}: line {index} differs");
    }
    assert_eq!(c_output.0.len(), expected.0.len(), "{test}: length differs");
}

fn flip_offset(plane: &mut Option<PlaneOffset>, stride: &mut i32, rows: i32) {
    if let Some(p) = plane.as_mut()
        && rows > 0
    {
        p.offset = p
            .offset
            .checked_add_signed((i64::from(rows - 1) * i64::from(*stride)) as isize)
            .unwrap();
        *stride = -*stride;
    }
}

/// Mirrors `Flip` in `tools/oracle/probes/wp13/api.c`.
fn flip_planes(pic: &mut WebPPicture<'_>, mask: i32) {
    let uv_h = (pic.height + 1) >> 1;
    if (mask & 1) != 0 {
        flip_offset(&mut pic.y, &mut pic.y_stride, pic.height);
    }
    if (mask & 2) != 0 {
        let mut stride = pic.uv_stride;
        flip_offset(&mut pic.u, &mut stride, uv_h);
        let mut v_stride = pic.uv_stride;
        flip_offset(&mut pic.v, &mut v_stride, uv_h);
        pic.uv_stride = v_stride;
    }
    if (mask & 4) != 0 {
        flip_offset(&mut pic.a, &mut pic.a_stride, pic.height);
    }
    if (mask & 8) != 0 && pic.argb.is_some() && pic.height > 0 {
        flip_offset(&mut pic.argb, &mut pic.argb_stride, pic.height);
    }
}

/// Migrates `abi_accepts_the_layouts_that_c_never_reads` (`Seq(0x13a3)`,
/// 80 rounds) from the deleted `abi/tests/wp13_abi.rs`: verifies that
/// operations ignoring unselected storage (with safe sentinel `JUNK_PLANE` and
/// negative strides) and upside-down flipped planes (`flip` + `view` /
/// `transparent`) match `probes/wp13/api` bit-identically.
#[test]
#[allow(clippy::too_many_lines)]
fn wp13_unselected_storage_and_flipped_views_match_c() {
    let test = "wp13_unselected_storage_and_flipped_views_match_c";
    let Some(oracle) = Oracle::locate(test) else {
        return;
    };
    let mut stdin = String::new();
    let mut expected = Fields::new();
    let mut pics: [WebPPicture<'static>; 4] = std::array::from_fn(|_| {
        let mut p = WebPPicture::default();
        assert!(webp_picture_init(&mut p));
        p
    });
    let mut seq = Seq(0x13a3);

    for round in 0..80 {
        let (w, h) = (1 + seq.below(40), 1 + seq.below(30));
        let use_argb = seq.below(2) as i32;
        let kind = seq.below(6) as i32;
        let step = if kind == 0 || kind == 3 { 3 } else { 4 };
        let mut stride = match seq.below(4) {
            0 => step * w,
            1 => step * w + 1 + seq.below(9),
            2 => -(step * w + seq.below(5)),
            _ => step * w + 4 * seq.below(3),
        };
        if kind == 1 && use_argb == 1 && h > 1 && stride % 4 != 0 {
            stride = stride.signum() * ((stride.abs() + 3) / 4 * 4);
        }

        stdin.push_str("init 0\n");
        expected.0.push(("cmd".into(), "init".into()));
        let ok = webp_picture_init(&mut pics[0]);
        expected.0.push(("ret".into(), i32::from(ok).to_string()));

        stdin.push_str(&format!("set 0 {use_argb} 0 {w} {h}\n"));
        expected.0.push(("cmd".into(), "set".into()));
        pics[0].use_argb = use_argb;
        pics[0].colorspace = WebPEncCSP(0);
        pics[0].width = w as i32;
        pics[0].height = h as i32;

        let seed = seq.below(1 << 30) as u32;
        let amode = seq.below(3) as i32;
        stdin.push_str(&format!("import 0 {kind} {stride} {seed} {amode}\n"));
        expected.0.push(("cmd".into(), "import".into()));
        let ret = import_generated(&mut pics[0], kind, stride as i32, seed, amode);
        push_result(&mut expected, ret, &pics[0], true);

        if seq.below(3) == 0 {
            let pad = seq.below(6) as usize;
            stdin.push_str(&format!("caller 0 {pad}\n"));
            expected.0.push(("cmd".into(), "caller".into()));
            to_caller(&mut pics[0], pad);
            expected
                .0
                .push(("pic".into(), format_picture(&pics[0], true)));
        }

        if round % 2 == 0 {
            stdin.push_str("junk 0\n");
            expected.0.push(("cmd".into(), "junk".into()));
            if pics[0].use_argb != 0 {
                pics[0].y = Some(JUNK_PLANE);
                pics[0].u = Some(JUNK_PLANE);
                pics[0].v = Some(JUNK_PLANE);
                pics[0].a = Some(JUNK_PLANE);
                pics[0].y_stride = -7;
                pics[0].uv_stride = -3;
                pics[0].a_stride = -5;
            } else {
                pics[0].argb = Some(JUNK_PLANE);
                pics[0].argb_stride = -9;
            }
            expected
                .0
                .push(("pic".into(), format_picture(&pics[0], true)));

            stdin.push_str("transparent 0\n");
            expected.0.push(("cmd".into(), "transparent".into()));
            expected.0.push((
                "ret".into(),
                i32::from(webp_picture_has_transparency(&pics[0])).to_string(),
            ));

            stdin.push_str("isview 0\n");
            expected.0.push(("cmd".into(), "isview".into()));
            expected.0.push((
                "ret".into(),
                i32::from(webp_picture_is_view(&pics[0])).to_string(),
            ));

            let (l, t) = (seq.below(w) as i32, seq.below(h) as i32);
            let (vw, vh) = ((w as i32) - l, (h as i32) - t);
            stdin.push_str("init 2\n");
            expected.0.push(("cmd".into(), "init".into()));
            let mut view_pic = WebPPicture::default();
            let ok = webp_picture_init(&mut view_pic);
            expected.0.push(("ret".into(), i32::from(ok).to_string()));

            stdin.push_str(&format!("view 0 {l} {t} {vw} {vh} 2\n"));
            expected.0.push(("cmd".into(), "view".into()));
            let ret = match webp_picture_view(&pics[0], l, t, vw, vh) {
                Some(v) => {
                    view_pic = v;
                    true
                }
                None => false,
            };
            push_result(&mut expected, ret, &view_pic, true);

            stdin.push_str("free 2\n");
            expected.0.push(("cmd".into(), "free".into()));
            webp_picture_free(&mut view_pic);
            expected
                .0
                .push(("pic".into(), format_picture(&view_pic, true)));
            drop(view_pic);

            stdin.push_str("copy 0 1\n");
            expected.0.push(("cmd".into(), "copy".into()));
            let [p0, p1, ..] = &mut pics;
            let ret = webp_picture_copy(p0, p1).is_ok();
            push_result(&mut expected, ret, p1, true);

            stdin.push_str("free 1\n");
            expected.0.push(("cmd".into(), "free".into()));
            webp_picture_free(&mut pics[1]);
            expected
                .0
                .push(("pic".into(), format_picture(&pics[1], true)));

            let mut run_encode = |lossless: i32, method: i32| {
                stdin.push_str(&format!("encode 0 {lossless} {method}\n"));
                expected.0.push(("cmd".into(), "encode".into()));
                let mut config = WebPConfig::default();
                assert!(webp_config_init(&mut config));
                config.lossless = lossless;
                config.method = method;
                let mut mem = WebPMemoryWriter::default();
                webp_memory_writer_init(&mut mem);
                let out_buf: Rc<std::cell::RefCell<Vec<u8>>> =
                    Rc::new(std::cell::RefCell::new(Vec::new()));
                let out_handle = Rc::clone(&out_buf);
                pics[0].writer = Some(Box::new(move |data| {
                    out_handle.borrow_mut().extend_from_slice(data);
                    true
                }));
                let ret = webp_encode(&config, &mut pics[0]);
                pics[0].writer = None;
                let encoded = out_buf.borrow();
                expected.0.push(("ret".into(), i32::from(ret).to_string()));
                expected
                    .0
                    .push(("error".into(), pics[0].error_code.0.to_string()));
                expected.0.push((
                    "out".into(),
                    format!("{},{:016x}", encoded.len(), fnv1a64(&encoded)),
                ));
                expected
                    .0
                    .push(("pic".into(), format_picture(&pics[0], true)));
                webp_memory_writer_clear(&mut mem);
            };
            if use_argb == 1 {
                let m = seq.below(7) as i32;
                run_encode(1, m);
            }
            let m = seq.below(7) as i32;
            run_encode(0, m);

            if use_argb == 0 {
                match seq.below(3) {
                    0 => {
                        stdin.push_str("cleanup 0\n");
                        expected.0.push(("cmd".into(), "cleanup".into()));
                        webp_cleanup_transparent_area(&mut pics[0]);
                        expected
                            .0
                            .push(("pic".into(), format_picture(&pics[0], true)));
                    }
                    1 => {
                        let rgb = seq.below(1 << 24) as u32;
                        stdin.push_str(&format!("blend 0 {rgb}\n"));
                        expected.0.push(("cmd".into(), "blend".into()));
                        webp_blend_alpha(&mut pics[0], rgb);
                        expected
                            .0
                            .push(("pic".into(), format_picture(&pics[0], true)));
                    }
                    _ => {
                        let (cw, ch) = ((w.max(2) - 1) as i32, (h.max(2) - 1) as i32);
                        stdin.push_str(&format!("crop 0 1 1 {cw} {ch}\n"));
                        expected.0.push(("cmd".into(), "crop".into()));
                        let ret = webp_picture_crop(&mut pics[0], 1, 1, cw, ch);
                        push_result(&mut expected, ret, &pics[0], true);
                    }
                }
            }
        } else {
            let mask = if use_argb == 1 { 8 } else { 3 };
            stdin.push_str(&format!("flip 0 {mask}\n"));
            expected.0.push(("cmd".into(), "flip".into()));
            flip_planes(&mut pics[0], mask);
            expected
                .0
                .push(("pic".into(), format_picture(&pics[0], true)));

            if use_argb == 0 {
                stdin.push_str("transparent 0\n");
                expected.0.push(("cmd".into(), "transparent".into()));
                expected.0.push((
                    "ret".into(),
                    i32::from(webp_picture_has_transparency(&pics[0])).to_string(),
                ));
            }

            let (l, t) = (seq.below(w) as i32, seq.below(h) as i32);
            let (vw, vh) = ((w as i32) - l, (h as i32) - t);
            stdin.push_str("init 2\n");
            expected.0.push(("cmd".into(), "init".into()));
            let mut view_pic = WebPPicture::default();
            let ok = webp_picture_init(&mut view_pic);
            expected.0.push(("ret".into(), i32::from(ok).to_string()));

            stdin.push_str(&format!("view 0 {l} {t} {vw} {vh} 2\n"));
            expected.0.push(("cmd".into(), "view".into()));
            let ret = match webp_picture_view(&pics[0], l, t, vw, vh) {
                Some(v) => {
                    view_pic = v;
                    true
                }
                None => false,
            };
            push_result(&mut expected, ret, &view_pic, true);

            stdin.push_str("print 2\n");
            expected.0.push(("cmd".into(), "print".into()));
            expected
                .0
                .push(("pic".into(), format_picture(&view_pic, true)));

            stdin.push_str("free 2\n");
            expected.0.push(("cmd".into(), "free".into()));
            webp_picture_free(&mut view_pic);
            expected
                .0
                .push(("pic".into(), format_picture(&view_pic, true)));
        }

        stdin.push_str("free 0\n");
        expected.0.push(("cmd".into(), "free".into()));
        webp_picture_free(&mut pics[0]);
        expected
            .0
            .push(("pic".into(), format_picture(&pics[0], true)));
    }

    let c_output = oracle
        .probe("wp13", "api")
        .run::<&str>(&[], stdin.as_bytes())
        .success()
        .fields();
    for (index, (c, r)) in c_output.0.iter().zip(&expected.0).enumerate() {
        assert_eq!(c, r, "{test}: line {index} differs");
    }
    assert_eq!(c_output.0.len(), expected.0.len(), "{test}: length differs");
    eprintln!(
        "{test}: compared all 80 Seq(0x13a3) sequences ({} output fields)",
        expected.0.len()
    );
}
