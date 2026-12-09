// Copyright 2026 Ferrisma Contributors.
// Distributed under the MIT license in licenses/BROTLI-MIT.txt.

//! Differential and unit tests for the pinned Brotli encoder port
//! (`third_party/brotli/c/enc` at `db24a98aed38a16de78cc05ca15cdd8dc2a0d92d`).
//!
//! Verifies 100% byte-for-byte compressed output parity against the pinned
//! upstream C Brotli encoder across ALL qualities `0..=11`, diverse corpora,
//! window sizes, size hints, streaming operations, `brob` box compression,
//! dual-decoder round-trips, custom allocator accounting & OOM checkpoints,
//! and API/state validation.

use jxl::brotli::compound_dictionary::CompoundDictionaryBindings;
use jxl::brotli::enc::{
    BROTLI_DEFAULT_WINDOW, BROTLI_ENCODER_VERSION, BrotliEncoderMode, BrotliEncoderOperation,
    BrotliEncoderParameter, EncoderInstance, brotli_compress_box, brotli_encoder_compress,
    brotli_encoder_compress_stream, brotli_encoder_create_instance,
    brotli_encoder_create_instance_default, brotli_encoder_destroy_instance,
    brotli_encoder_has_more_output, brotli_encoder_is_finished, brotli_encoder_max_compressed_size,
    brotli_encoder_set_parameter, brotli_encoder_take_output, brotli_encoder_version,
};
use jxl::brotli::instance::{BROTLI_DECODER_PARAM_LARGE_WINDOW, DecoderInstance};
use jxl::brotli::one_shot;
use jxl::brotli::status::{BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT, BROTLI_DECODER_RESULT_SUCCESS};
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

struct OracleProcess {
    _child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl OracleProcess {
    fn spawn(bin: &Path) -> Self {
        let mut child = Command::new(bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn pinned C Brotli oracle");
        let stdin = child.stdin.take().expect("oracle stdin");
        let stdout = child.stdout.take().expect("oracle stdout");
        Self {
            _child: child,
            stdin,
            stdout,
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.stdin.write_all(&[v]).expect("write u8");
    }

    fn write_u32(&mut self, v: u32) {
        self.stdin.write_all(&v.to_le_bytes()).expect("write u32");
    }

    fn read_u8(&mut self) -> u8 {
        let mut b = [0u8; 1];
        self.stdout.read_exact(&mut b).expect("read u8");
        b[0]
    }

    fn read_u32(&mut self) -> u32 {
        let mut b = [0u8; 4];
        self.stdout.read_exact(&mut b).expect("read u32");
        u32::from_le_bytes(b)
    }

    fn read_bytes(&mut self, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        if len > 0 {
            self.stdout.read_exact(&mut buf).expect("read bytes");
        }
        buf
    }

    fn encode_stream(
        &mut self,
        params: &[(BrotliEncoderParameter, u32)],
        steps: &[(BrotliEncoderOperation, usize, &[u8])],
    ) -> (bool, Vec<u8>, bool, bool) {
        self.write_u8(1);
        self.write_u32(params.len() as u32);
        for &(p, v) in params {
            self.write_u32(p as u32);
            self.write_u32(v);
        }
        self.write_u32(steps.len() as u32);
        for &(op, out_chunk, data) in steps {
            self.write_u8(op as u8);
            self.write_u32(out_chunk as u32);
            self.write_u32(data.len() as u32);
            self.stdin.write_all(data).expect("write step input");
        }
        self.stdin.flush().expect("flush oracle");

        let ok = self.read_u8() != 0;
        let len = self.read_u32() as usize;
        let data = self.read_bytes(len);
        let is_fin = self.read_u8() != 0;
        let has_more = self.read_u8() != 0;
        (ok, data, is_fin, has_more)
    }

    fn encode_oneshot(
        &mut self,
        quality: i32,
        lgwin: i32,
        mode: BrotliEncoderMode,
        out_cap: usize,
        input: &[u8],
    ) -> Option<Vec<u8>> {
        self.write_u8(2);
        self.write_u32(quality as u32);
        self.write_u32(lgwin as u32);
        self.write_u32(mode as u32);
        self.write_u32(out_cap as u32);
        self.write_u32(input.len() as u32);
        self.stdin.write_all(input).expect("write oneshot input");
        self.stdin.flush().expect("flush oracle");

        let ok = self.read_u8() != 0;
        let len = self.read_u32() as usize;
        let data = self.read_bytes(len);
        ok.then_some(data)
    }

    fn decode_oneshot(&mut self, large_window: bool, compressed: &[u8]) -> Option<Vec<u8>> {
        self.write_u8(3);
        self.write_u8(u8::from(large_window));
        self.write_u32(compressed.len() as u32);
        self.stdin
            .write_all(compressed)
            .expect("write decode input");
        self.stdin.flush().expect("flush oracle");

        let ok = self.read_u8() != 0;
        let len = self.read_u32() as usize;
        let data = self.read_bytes(len);
        ok.then_some(data)
    }

    fn encode_brob(&mut self, quality: u32, input: &[u8]) -> Option<Vec<u8>> {
        self.write_u8(5);
        self.write_u32(quality);
        self.write_u32(input.len() as u32);
        self.stdin.write_all(input).expect("write brob input");
        self.stdin.flush().expect("flush oracle");

        let ok = self.read_u8() != 0;
        let len = self.read_u32() as usize;
        let data = self.read_bytes(len);
        ok.then_some(data)
    }

    fn encoder_version(&mut self) -> u32 {
        self.write_u8(6);
        self.stdin.flush().expect("flush oracle");
        self.read_u32()
    }
}

fn oracle_binary() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        if let Ok(path) = std::env::var("BROTLI_ENC_ORACLE_BIN") {
            return PathBuf::from(path);
        }
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let script = manifest_dir.join("tools").join("brotli_enc_reference.py");
        let arch_tag = std::env::consts::ARCH;
        let out_bin = std::env::temp_dir().join(format!(
            "ferrisma_brotli_enc_oracle_{}_{}",
            arch_tag,
            std::process::id()
        ));
        let mut cmd = Command::new("python3");
        cmd.arg(&script).arg("--build-only").arg(&out_bin);
        if cfg!(target_os = "macos") {
            let mac_arch = if cfg!(target_arch = "x86_64") {
                "x86_64"
            } else {
                "arm64"
            };
            cmd.arg("--arch").arg(mac_arch);
        }
        let status = cmd
            .status()
            .expect("invoke tools/brotli_enc_reference.py --build-only");
        assert!(status.success(), "building pinned C Brotli oracle failed");
        out_bin
    })
    .clone()
}

fn with_oracle<R>(f: impl FnOnce(&mut OracleProcess) -> R) -> R {
    static ORACLE: OnceLock<Mutex<OracleProcess>> = OnceLock::new();
    let mutex = ORACLE.get_or_init(|| Mutex::new(OracleProcess::spawn(&oracle_binary())));
    let mut guard = mutex.lock().expect("oracle mutex");
    f(&mut guard)
}

fn rust_encode_stream(
    params: &[(BrotliEncoderParameter, u32)],
    steps: &[(BrotliEncoderOperation, usize, &[u8])],
) -> (bool, Vec<u8>, bool, bool) {
    let mut enc = brotli_encoder_create_instance_default().expect("create encoder");
    let mut ok = true;
    for &(p, v) in params {
        if !brotli_encoder_set_parameter(&mut enc, p, v) {
            ok = false;
        }
    }
    let mut out = Vec::new();
    for &(op, out_chunk, data) in steps {
        if !ok {
            break;
        }
        let mut next_in = data;
        if out_chunk == 0 {
            loop {
                let mut empty_out: &mut [u8] = &mut [];
                if !brotli_encoder_compress_stream(&mut enc, op, &mut next_in, &mut empty_out, None)
                {
                    ok = false;
                    break;
                }
                let mut took_any = false;
                while brotli_encoder_has_more_output(&enc) {
                    let mut take = 0usize;
                    let slice = brotli_encoder_take_output(&mut enc, &mut take);
                    assert_eq!(slice.len(), take);
                    if take > 0 {
                        took_any = true;
                    }
                    out.extend_from_slice(slice);
                }
                if next_in.is_empty() && !took_any && !brotli_encoder_has_more_output(&enc) {
                    if op == BrotliEncoderOperation::Finish && !brotli_encoder_is_finished(&enc) {
                        continue;
                    }
                    break;
                }
            }
        } else {
            let mut tmp = vec![0u8; out_chunk];
            loop {
                let mut next_out: &mut [u8] = tmp.as_mut_slice();
                if !brotli_encoder_compress_stream(&mut enc, op, &mut next_in, &mut next_out, None)
                {
                    ok = false;
                    break;
                }
                let produced = out_chunk - next_out.len();
                out.extend_from_slice(&tmp[..produced]);
                if next_in.is_empty() && !brotli_encoder_has_more_output(&enc) {
                    if op == BrotliEncoderOperation::Finish && !brotli_encoder_is_finished(&enc) {
                        continue;
                    }
                    break;
                }
            }
        }
    }
    let is_fin = brotli_encoder_is_finished(&enc);
    let has_more = brotli_encoder_has_more_output(&enc);
    brotli_encoder_destroy_instance(Some(enc));
    (ok, out, is_fin, has_more)
}

fn rust_decode_all(large_window: bool, compressed: &[u8]) -> Vec<u8> {
    if !large_window {
        // Test the one-shot Rust decoder when standard window is used.
        let mut cap = (compressed.len().saturating_mul(8)).max(1024);
        for _ in 0..10 {
            let mut out = vec![0u8; cap];
            let (status, decoded_size) = one_shot::decompress(compressed, &mut out);
            if status == BROTLI_DECODER_RESULT_SUCCESS {
                out.truncate(decoded_size);
                return out;
            }
            cap *= 4;
        }
    }
    let mut dec = DecoderInstance::new().expect("create rust decoder");
    let bindings = CompoundDictionaryBindings::default();
    if large_window {
        assert!(dec.set_parameter(BROTLI_DECODER_PARAM_LARGE_WINDOW, 1));
    }
    let mut avail_in = compressed.len();
    let mut next_in = compressed.as_ptr();
    let mut out = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        let mut avail_out = chunk.len();
        let mut next_out = chunk.as_mut_ptr();
        let mut total_out = 0usize;
        // SAFETY: Valid input/output pointers for the advertised byte lengths.
        let status = unsafe {
            dec.decompress_stream_raw(
                &bindings,
                &mut avail_in,
                &mut next_in,
                &mut avail_out,
                &mut next_out,
                &mut total_out,
            )
        };
        let written = chunk.len() - avail_out;
        out.extend_from_slice(&chunk[..written]);
        if status == BROTLI_DECODER_RESULT_SUCCESS {
            return out;
        }
        assert_eq!(
            status,
            BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT,
            "Rust Brotli decoder failed with status {status} (error_code={})",
            dec.get_error_code()
        );
    }
}

fn assert_stream_parity(
    label: &str,
    params: &[(BrotliEncoderParameter, u32)],
    steps: &[(BrotliEncoderOperation, usize, &[u8])],
    expected_decoded: Option<&[u8]>,
) {
    let (r_ok, r_bytes, r_fin, r_more) = rust_encode_stream(params, steps);
    let (c_ok, c_bytes, c_fin, c_more) = with_oracle(|o| o.encode_stream(params, steps));
    assert_eq!(r_ok, c_ok, "{label}: ok mismatch");
    assert_eq!(r_fin, c_fin, "{label}: is_finished mismatch");
    assert_eq!(r_more, c_more, "{label}: has_more_output mismatch");
    if r_bytes != c_bytes {
        let first_diff = r_bytes
            .iter()
            .zip(c_bytes.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| r_bytes.len().min(c_bytes.len()));
        panic!(
            "{label}: compressed bytes differ! rust_len={} c_len={} first_diff={} \
             rust[diff..]={:02x?} c[diff..]={:02x?}",
            r_bytes.len(),
            c_bytes.len(),
            first_diff,
            &r_bytes[first_diff..r_bytes.len().min(first_diff + 16)],
            &c_bytes[first_diff..c_bytes.len().min(first_diff + 16)],
        );
    }
    if let Some(expected) = expected_decoded {
        assert!(r_ok, "{label}: expected successful encode");
        assert!(r_fin, "{label}: expected finished stream");
        let large_window = params
            .iter()
            .any(|&(p, v)| p == BrotliEncoderParameter::LargeWindow && v != 0);
        let c_dec = with_oracle(|o| o.decode_oneshot(large_window, &r_bytes))
            .unwrap_or_else(|| panic!("{label}: C decoder failed"));
        assert_eq!(c_dec, expected, "{label}: C decoder round-trip mismatch");
        let r_dec = rust_decode_all(large_window, &r_bytes);
        assert_eq!(r_dec, expected, "{label}: Rust decoder round-trip mismatch");
    }
}

// Deterministic pseudo-random generator (xorshift64*).
fn prng_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.max(1);
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        out.push((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8);
    }
    out
}

fn english_text(target_len: usize) -> Vec<u8> {
    const PARAGRAPH: &str = "The quick brown fox jumps over the lazy dog while testing \
        byte-exact Brotli compression across all twelve quality levels, including static \
        dictionary transforms, UTF-8 literal context modeling, block splitting, Huffman \
        clustering, and Zopfli optimal parsing. In JPEG XL containers, brob boxes wrap \
        EXIF, XMP, and ICC profile metadata using standard Brotli streams! Café naïve résumé — \
        日本語とΕλληνικά also exercise multi-byte UTF-8 continuation contexts.\n";
    let mut out = Vec::with_capacity(target_len + 64);
    let mut counter = 0u32;
    while out.len() < target_len {
        out.extend_from_slice(PARAGRAPH.as_bytes());
        out.extend_from_slice(format!("[section-{counter:04}] ").as_bytes());
        counter += 1;
    }
    out.truncate(target_len);
    out
}

fn synthetic_exif_blob() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"Exif\0\0MM\x00\x2A\x00\x00\x00\x08\x00\x06");
    for i in 0..64u16 {
        out.extend_from_slice(&(0x0100 + i).to_be_bytes());
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&(0x1000u32 + u32::from(i) * 16).to_be_bytes());
    }
    out.extend_from_slice(
        b"Canon EOS R5\0\0\0\x002026:12:09 12:34:56\0Ferrisma JXL Encoder Test Camera\0",
    );
    for i in 0..256u32 {
        out.extend_from_slice(&i.to_be_bytes());
    }
    out
}

fn synthetic_xmp_blob() -> Vec<u8> {
    let xmp = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Ferrisma 1.0">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
      xmlns:dc="http://purl.org/dc/elements/1.1/"
      xmlns:xmp="http://ns.adobe.com/xap/1.0/"
      xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/">
      <dc:format>image/jxl</dc:format>
      <xmp:CreatorTool>Ferrisma Brotli Encoder Parity Suite</xmp:CreatorTool>
      <photoshop:ColorMode>3</photoshop:ColorMode>
      <photoshop:ICCProfile>Display P3</photoshop:ICCProfile>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;
    let mut out = Vec::new();
    for _ in 0..8 {
        out.extend_from_slice(xmp.as_bytes());
        out.push(b'\n');
    }
    out
}

fn synthetic_icc_blob() -> Vec<u8> {
    let mut out = vec![0u8; 4096];
    out[0..4].copy_from_slice(&(4096u32).to_be_bytes());
    out[4..8].copy_from_slice(b"ferr");
    out[12..16].copy_from_slice(b"mntr");
    out[16..20].copy_from_slice(b"RGB ");
    out[20..24].copy_from_slice(b"XYZ ");
    out[36..40].copy_from_slice(b"acsp");
    for (i, slot) in out.iter_mut().enumerate().skip(128) {
        // Smooth TRC-like curve + structured tag table data.
        let t = (i - 128) as f64 / 3968.0;
        let v = (t.powf(2.2) * 65535.0) as u16;
        *slot = if i % 2 == 0 {
            (v >> 8) as u8
        } else {
            (v & 0xFF) as u8
        };
    }
    out
}

fn structured_binary(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let block = i / 256;
        let byte = match block % 4 {
            0 => ((i * 7 + block * 13) & 0xFF) as u8,
            1 => (i % 19) as u8,
            2 => 0xAAu8 ^ ((i & 0x0F) as u8),
            _ => ((i >> 2) & 0xFF) as u8,
        };
        out.push(byte);
    }
    out
}

fn repetitive_pattern(len: usize) -> Vec<u8> {
    let pat = b"ABCDE12345ABCDE12345_long_repeating_header_segment_0123456789_";
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let take = pat.len().min(len - out.len());
        out.extend_from_slice(&pat[..take]);
    }
    out
}

#[test]
fn version_matches_pinned_c() {
    let c_ver = with_oracle(|o| o.encoder_version());
    assert_eq!(brotli_encoder_version(), c_ver);
    assert_eq!(BROTLI_ENCODER_VERSION, c_ver);
}

#[test]
fn byte_exact_all_qualities_0_to_11_diverse_corpus() {
    let corpus: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("1byte", vec![0x42]),
        ("2bytes", vec![0x42, 0x43]),
        ("3bytes", b"abc".to_vec()),
        ("4bytes", b"abcd".to_vec()),
        ("15bytes", b"0123456789abcde".to_vec()),
        ("16bytes", b"0123456789abcdef".to_vec()),
        ("64bytes_rle", vec![b'Z'; 64]),
        (
            "tiny_text",
            b"Hello, Brotli encoder world! Hello, Brotli!".to_vec(),
        ),
        ("english_4k", english_text(4096)),
        ("english_40k", english_text(40_000)),
        ("repetitive_20k", repetitive_pattern(20_000)),
        ("rle_70k", vec![0x5Au8; 70_000]),
        ("random_1k", prng_bytes(0xDEAD_BEEF_1234_5678, 1024)),
        ("random_40k", prng_bytes(0xCAFE_BABE_9999_0001, 40_000)),
        ("binary_32k", structured_binary(32_768)),
        ("exif_blob", synthetic_exif_blob()),
        ("xmp_blob", synthetic_xmp_blob()),
        ("icc_blob", synthetic_icc_blob()),
    ];

    for quality in 0..=11u32 {
        for (name, data) in &corpus {
            let label = format!("q={quality} input={name} len={}", data.len());
            let params = [
                (BrotliEncoderParameter::Quality, quality),
                (BrotliEncoderParameter::SizeHint, data.len() as u32),
            ];
            let steps = [(BrotliEncoderOperation::Finish, 65536, data.as_slice())];
            assert_stream_parity(&label, &params, &steps, Some(data));
        }
    }
}

#[test]
fn byte_exact_large_inputs_and_complex_hashers() {
    // Exercises >64 KiB, >128 KiB two-pass multi-block, >192 KiB one-pass merge
    // & block boundaries, and >=1 MiB size_hint (H54 at q=4, H6/H68 at q=5..9,
    // and Complex Static UTF-8 Context Map!).
    let large_text = english_text(220_000);
    let large_rand = prng_bytes(0x1122_3344_5566_7788, 180_000);
    let large_rep = repetitive_pattern(260_000);

    for quality in 0..=11u32 {
        let params_hint_1m = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::SizeHint, 1u32 << 20),
        ];
        assert_stream_parity(
            &format!("large_text_1m_hint q={quality}"),
            &params_hint_1m,
            &[(BrotliEncoderOperation::Finish, 65536, &large_text)],
            Some(&large_text),
        );
    }

    // Incompressible >128 KiB triggers uncompressed metablock paths in q=0, q=1, and q>=2.
    for quality in [0u32, 1, 2, 3, 4, 6, 9, 10, 11] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::SizeHint, large_rand.len() as u32),
        ];
        assert_stream_parity(
            &format!("large_rand q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 65536, &large_rand)],
            Some(&large_rand),
        );
    }

    // Large repetitive across qualities 0..=11.
    for quality in [0u32, 1, 2, 4, 5, 7, 10, 11] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::SizeHint, large_rep.len() as u32),
        ];
        assert_stream_parity(
            &format!("large_rep q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 65536, &large_rep)],
            Some(&large_rep),
        );
    }
}

#[test]
fn byte_exact_window_sizes_modes_and_parameters() {
    let text = english_text(24_000);
    let bin = structured_binary(24_000);

    // Small windows (lgwin <= 16 triggers ForgetfulChain H40/H41/H42 for q=5..9).
    for lgwin in [10u32, 16, 17, 18, 22, 24] {
        for quality in [0u32, 1, 2, 4, 5, 7, 9, 10, 11] {
            let params = [
                (BrotliEncoderParameter::Quality, quality),
                (BrotliEncoderParameter::LgWin, lgwin),
                (BrotliEncoderParameter::SizeHint, text.len() as u32),
            ];
            assert_stream_parity(
                &format!("lgwin={lgwin} q={quality}"),
                &params,
                &[(BrotliEncoderOperation::Finish, 32768, &text)],
                Some(&text),
            );
        }
    }

    // Large Window Brotli (lgwin=26 triggers H35/H55/H65 composite rolling hashers).
    for quality in [3u32, 4, 5, 6, 9, 10, 11] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::LargeWindow, 1),
            (BrotliEncoderParameter::LgWin, 26),
            (BrotliEncoderParameter::SizeHint, 1u32 << 20),
        ];
        assert_stream_parity(
            &format!("large_window lgwin=26 q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 32768, &text)],
            Some(&text),
        );
    }

    // Modes: Generic, Text, Font (Font sets npostfix=1, ndirect=12 for q>=4).
    for mode in [
        BrotliEncoderMode::Generic,
        BrotliEncoderMode::Text,
        BrotliEncoderMode::Font,
    ] {
        for quality in [2u32, 4, 6, 10, 11] {
            let params = [
                (BrotliEncoderParameter::Quality, quality),
                (BrotliEncoderParameter::Mode, mode as u32),
                (BrotliEncoderParameter::SizeHint, bin.len() as u32),
            ];
            assert_stream_parity(
                &format!("mode={mode:?} q={quality}"),
                &params,
                &[(BrotliEncoderOperation::Finish, 32768, &bin)],
                Some(&bin),
            );
        }
    }

    // Explicit lgblock, disable_literal_context_modeling, npostfix, ndirect.
    for &(q, lgblock, disable_lcm, npostfix, ndirect) in &[
        (6u32, 16u32, 1u32, 0u32, 0u32),
        (8, 17, 0, 2, 16),
        (10, 16, 1, 3, 24),
        (11, 18, 0, 1, 8),
        // Invalid ndirect/npostfix combination (clamped to 0,0 by ChooseDistanceParams).
        (6, 16, 0, 2, 7),
    ] {
        let params = [
            (BrotliEncoderParameter::Quality, q),
            (BrotliEncoderParameter::LgBlock, lgblock),
            (
                BrotliEncoderParameter::DisableLiteralContextModeling,
                disable_lcm,
            ),
            (BrotliEncoderParameter::NPostfix, npostfix),
            (BrotliEncoderParameter::NDirect, ndirect),
            (BrotliEncoderParameter::SizeHint, text.len() as u32),
        ];
        assert_stream_parity(
            &format!(
                "custom_params q={q} lgb={lgblock} dlcm={disable_lcm} np={npostfix} nd={ndirect}"
            ),
            &params,
            &[(BrotliEncoderOperation::Finish, 32768, &text)],
            Some(&text),
        );
    }

    // StreamOffset (flint workflow; note stream omits header so we verify exact
    // byte parity against C without standalone decoding).
    for quality in [2u32, 4, 6, 10, 11] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::StreamOffset, 4096),
            (BrotliEncoderParameter::SizeHint, text.len() as u32),
        ];
        assert_stream_parity(
            &format!("stream_offset=4096 q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 4096, &text)],
            None,
        );
    }
}

#[test]
fn byte_exact_streaming_chunks_flush_metadata_and_take_output() {
    let text = english_text(18_000);

    // Tiny input & output chunking across qualities 0..=11.
    for quality in 0..=11u32 {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::SizeHint, text.len() as u32),
        ];
        let mut steps: Vec<(BrotliEncoderOperation, usize, &[u8])> = Vec::new();
        let mut pos = 0usize;
        let chunk_sizes = [1usize, 7, 13, 251, 1024, 4093];
        let mut idx = 0usize;
        while pos < text.len() {
            let sz = chunk_sizes[idx % chunk_sizes.len()].min(text.len() - pos);
            let out_sz = if idx.is_multiple_of(3) { 13 } else { 257 };
            steps.push((
                BrotliEncoderOperation::Process,
                out_sz,
                &text[pos..pos + sz],
            ));
            pos += sz;
            idx += 1;
        }
        steps.push((BrotliEncoderOperation::Finish, 19, &[]));
        assert_stream_parity(
            &format!("chunked_stream q={quality}"),
            &params,
            &steps,
            Some(&text),
        );
    }

    // PROCESS + FLUSH + PROCESS + EMIT_METADATA + PROCESS + FINISH (both buffered and TakeOutput).
    let p1 = &text[0..3000];
    let p2 = &text[3000..7500];
    let meta_small = b"metadata-payload-for-brotli-parity";
    let meta_empty: &[u8] = &[];
    let meta_large = vec![0x77u8; 300];
    let p3 = &text[7500..12000];
    let mut expected = Vec::new();
    expected.extend_from_slice(p1);
    expected.extend_from_slice(p2);
    expected.extend_from_slice(p3);

    for quality in [0u32, 1, 2, 4, 6, 10, 11] {
        for out_chunk in [0usize, 17, 4096] {
            let params = [(BrotliEncoderParameter::Quality, quality)];
            let steps = [
                (BrotliEncoderOperation::Process, out_chunk, p1),
                (BrotliEncoderOperation::Flush, out_chunk, &[][..]),
                (BrotliEncoderOperation::Process, out_chunk, p2),
                (
                    BrotliEncoderOperation::EmitMetadata,
                    out_chunk,
                    meta_small.as_slice(),
                ),
                (BrotliEncoderOperation::EmitMetadata, out_chunk, meta_empty),
                (
                    BrotliEncoderOperation::EmitMetadata,
                    out_chunk,
                    meta_large.as_slice(),
                ),
                (BrotliEncoderOperation::Process, out_chunk, p3),
                (BrotliEncoderOperation::Finish, out_chunk, &[][..]),
            ];
            assert_stream_parity(
                &format!("flush_meta q={quality} out_chunk={out_chunk}"),
                &params,
                &steps,
                Some(&expected),
            );
        }
    }
}

#[test]
fn byte_exact_jpeg_metadata_stream_for_step_12() {
    // Mirrors libjxl/lib/jxl/jpeg/enc_jpeg_data.cc:
    // Streams APP markers, COM, inter-marker data, and tail data with
    // SIZE_HINT = total_data across multiple PROCESS calls and a final FINISH.
    let app0 = b"\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00\x48\x00\x48\x00\x00".to_vec();
    let app1_exif = synthetic_exif_blob();
    let app1_xmp = synthetic_xmp_blob();
    let app2_icc = synthetic_icc_blob();
    let com = b"Created by Ferrisma JPEG-XL lossless JPEG recompression test".to_vec();
    let inter_marker = vec![0xFF, 0xFF, 0x00, 0x01, 0x02, 0x03];
    let tail = prng_bytes(0x9876_5432, 512);

    let segments: Vec<&[u8]> = vec![
        &app0,
        &app1_exif,
        &app1_xmp,
        &app2_icc,
        &com,
        &inter_marker,
        &tail,
    ];
    let mut all_data = Vec::new();
    for seg in &segments {
        all_data.extend_from_slice(seg);
    }

    for quality in [1u32, 4, 7, 11] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::SizeHint, all_data.len() as u32),
        ];
        let mut steps: Vec<(BrotliEncoderOperation, usize, &[u8])> = segments
            .iter()
            .map(|&seg| (BrotliEncoderOperation::Process, 1024, seg))
            .collect();
        steps.push((BrotliEncoderOperation::Finish, 1024, &[]));
        assert_stream_parity(
            &format!("jpeg_metadata_stream q={quality}"),
            &params,
            &steps,
            Some(&all_data),
        );
    }
}

#[test]
fn byte_exact_brotli_compress_box_and_oneshot() {
    let blobs: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        ("tiny", b"Exif\0\0".to_vec()),
        ("exif", synthetic_exif_blob()),
        ("xmp", synthetic_xmp_blob()),
        ("icc", synthetic_icc_blob()),
        ("text_30k", english_text(30_000)),
        ("rand_16k", prng_bytes(0xABCDEF, 16_384)),
    ];

    for quality in 0..=11u32 {
        for (name, data) in &blobs {
            let rust_box = brotli_compress_box(quality, data).expect("rust brotli_compress_box");
            let c_box =
                with_oracle(|o| o.encode_brob(quality, data)).expect("c brotli_compress_box");
            assert_eq!(
                rust_box, c_box,
                "brotli_compress_box mismatch at q={quality} blob={name}"
            );
            let dec = rust_decode_all(false, &rust_box);
            assert_eq!(dec, *data, "brotli_compress_box rust decode mismatch");

            // One-shot BrotliEncoderCompress parity.
            let max_out = brotli_encoder_max_compressed_size(data.len()) + 1024;
            let mut rust_buf = vec![0u8; max_out];
            let rust_len = brotli_encoder_compress(
                quality as i32,
                BROTLI_DEFAULT_WINDOW,
                BrotliEncoderMode::Generic,
                data,
                &mut rust_buf,
            )
            .expect("rust one-shot compress");
            rust_buf.truncate(rust_len);
            let c_oneshot = with_oracle(|o| {
                o.encode_oneshot(
                    quality as i32,
                    BROTLI_DEFAULT_WINDOW,
                    BrotliEncoderMode::Generic,
                    max_out,
                    data,
                )
            })
            .expect("c one-shot compress");
            assert_eq!(
                rust_buf, c_oneshot,
                "one-shot compress mismatch at q={quality} blob={name}"
            );
        }
    }

    // One-shot too-small output buffer returns None.
    let big = english_text(4096);
    let mut tiny = [0u8; 4];
    assert!(brotli_encoder_compress(4, 22, BrotliEncoderMode::Generic, &big, &mut tiny).is_none());
    assert!(brotli_encoder_compress(4, 22, BrotliEncoderMode::Generic, &big, &mut []).is_none());
    // One-shot fallback to uncompressed stream when output buffer == MaxCompressedSize.
    let rand_in = prng_bytes(0x7777, 1024);
    let exact_max = brotli_encoder_max_compressed_size(rand_in.len());
    let mut out_exact = vec![0u8; exact_max];
    let rust_len =
        brotli_encoder_compress(0, 22, BrotliEncoderMode::Generic, &rand_in, &mut out_exact)
            .expect("exact max buffer must succeed");
    out_exact.truncate(rust_len);
    let c_exact =
        with_oracle(|o| o.encode_oneshot(0, 22, BrotliEncoderMode::Generic, exact_max, &rand_in))
            .expect("c exact max");
    assert_eq!(out_exact, c_exact);
    assert_eq!(rust_decode_all(false, &out_exact), rand_in);
}

// --- Custom allocator accounting & OOM injection tests ---

struct AllocTracker {
    alloc_calls: usize,
    free_calls: usize,
    live: HashMap<usize, usize>,
    fail_on_call: Option<usize>,
}

impl AllocTracker {
    fn new(fail_on_call: Option<usize>) -> Self {
        Self {
            alloc_calls: 0,
            free_calls: 0,
            live: HashMap::new(),
            fail_on_call,
        }
    }
}

unsafe extern "C" fn tracked_alloc(opaque: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: `opaque` points to a live `AllocTracker` owned by the test.
    let tracker = unsafe { &mut *opaque.cast::<AllocTracker>() };
    let call_idx = tracker.alloc_calls;
    tracker.alloc_calls += 1;
    if tracker.fail_on_call == Some(call_idx) {
        return std::ptr::null_mut();
    }
    let alloc_size = size.max(1);
    let layout = std::alloc::Layout::from_size_align(alloc_size, 16).expect("valid layout");
    // SAFETY: Non-zero layout.
    let ptr = unsafe { std::alloc::alloc(layout) };
    if !ptr.is_null() {
        tracker.live.insert(ptr as usize, alloc_size);
    }
    ptr.cast::<c_void>()
}

unsafe extern "C" fn tracked_free(opaque: *mut c_void, address: *mut c_void) {
    if address.is_null() {
        return;
    }
    // SAFETY: `opaque` points to a live `AllocTracker` owned by the test.
    let tracker = unsafe { &mut *opaque.cast::<AllocTracker>() };
    tracker.free_calls += 1;
    let size = tracker
        .live
        .remove(&(address as usize))
        .expect("freed pointer was never allocated or double-freed");
    let layout = std::alloc::Layout::from_size_align(size, 16).expect("valid layout");
    // SAFETY: Matches the layout passed to `std::alloc::alloc`.
    unsafe { std::alloc::dealloc(address.cast::<u8>(), layout) };
}

fn run_tracked_encode(quality: u32, input: &[u8], fail_on: Option<usize>) -> (bool, usize, usize) {
    let mut tracker = AllocTracker::new(fail_on);
    let opaque = (&mut tracker as *mut AllocTracker).cast::<c_void>();
    // SAFETY: `tracked_alloc` and `tracked_free` obey the C allocator contract
    // and `tracker` outlives the encoder instance.
    let inst =
        unsafe { brotli_encoder_create_instance(Some(tracked_alloc), Some(tracked_free), opaque) };
    let mut ok = false;
    if let Some(mut enc) = inst {
        assert!(enc.set_parameter(BrotliEncoderParameter::Quality, quality));
        assert!(enc.set_parameter(BrotliEncoderParameter::SizeHint, input.len() as u32));
        let mut next_in = input;
        let mut buf = vec![0u8; 16384];
        ok = true;
        loop {
            let mut next_out: &mut [u8] = buf.as_mut_slice();
            if !enc.compress_stream(
                BrotliEncoderOperation::Finish,
                &mut next_in,
                &mut next_out,
                None,
            ) {
                ok = false;
                break;
            }
            if enc.is_finished() {
                break;
            }
        }
        brotli_encoder_destroy_instance(Some(enc));
    }
    assert!(
        tracker.live.is_empty(),
        "memory leak detected for q={quality} fail_on={fail_on:?}: {} live blocks",
        tracker.live.len()
    );
    (ok, tracker.alloc_calls, tracker.free_calls)
}

#[test]
fn custom_allocator_accounting_and_oom_checkpoints() {
    let sample = english_text(10_000);

    // Normal teardown: zero leaks across all qualities 0..=11.
    for quality in 0..=11u32 {
        let (ok, allocs, frees) = run_tracked_encode(quality, &sample, None);
        assert!(ok, "tracked encode failed at q={quality}");
        assert!(allocs > 0, "expected allocator calls at q={quality}");
        assert_eq!(allocs, frees, "alloc/free count mismatch at q={quality}");
    }

    // Inject OOM at every single allocation point across representative qualities
    // covering one-pass (0), two-pass (1), static/trivial (2, 3), greedy/block-split
    // (4, 6), and Zopfli/HQ-Zopfli (10, 11).
    let small_sample = english_text(3000);
    for quality in [0u32, 1, 2, 3, 4, 6, 10, 11] {
        let (ok, total_allocs, _) = run_tracked_encode(quality, &small_sample, None);
        assert!(ok);
        for fail_idx in 0..total_allocs {
            let (ok_oom, _, _) = run_tracked_encode(quality, &small_sample, Some(fail_idx));
            assert!(
                !ok_oom,
                "expected OOM failure at q={quality} fail_idx={fail_idx}/{total_allocs}"
            );
        }
    }
}

#[test]
fn api_validation_and_state_transitions() {
    // Mixed Some/None allocator callbacks rejected without calling either.
    let mut tracker = AllocTracker::new(None);
    let opaque = (&mut tracker as *mut AllocTracker).cast::<c_void>();
    // SAFETY: Mixed pairs must fail before invoking any callback.
    assert!(unsafe { EncoderInstance::create(Some(tracked_alloc), None, opaque) }.is_none());
    // SAFETY: Mixed pairs must fail before invoking any callback.
    assert!(unsafe { EncoderInstance::create(None, Some(tracked_free), opaque) }.is_none());
    assert_eq!(tracker.alloc_calls, 0);
    assert_eq!(tracker.free_calls, 0);

    // Destroy None is a no-op.
    brotli_encoder_destroy_instance(None);

    let mut enc = EncoderInstance::new().expect("default encoder");
    // Invalid parameter values & unknown discriminant.
    assert!(!enc.set_parameter_raw(99, 0));
    assert!(!enc.set_parameter(BrotliEncoderParameter::DisableLiteralContextModeling, 2));
    assert!(!enc.set_parameter(BrotliEncoderParameter::StreamOffset, (1u32 << 30) + 1));
    assert!(enc.set_parameter(BrotliEncoderParameter::StreamOffset, 1u32 << 30));
    assert!(enc.set_parameter(BrotliEncoderParameter::StreamOffset, 0));
    assert!(enc.set_parameter(BrotliEncoderParameter::Quality, 4));

    // Trigger initialization with a FINISH call on empty input.
    let mut in_slice: &[u8] = &[];
    let mut out_buf = [0u8; 64];
    let mut out_slice: &mut [u8] = &mut out_buf;
    assert!(enc.compress_stream(
        BrotliEncoderOperation::Finish,
        &mut in_slice,
        &mut out_slice,
        None
    ));
    assert!(enc.is_finished());
    assert!(!enc.has_more_output());

    // Setting parameters after initialization fails.
    assert!(!enc.set_parameter(BrotliEncoderParameter::Quality, 5));

    // Providing more input after FINISH fails.
    let mut extra_in: &[u8] = b"more";
    let mut out_slice2: &mut [u8] = &mut out_buf;
    assert!(!enc.compress_stream(
        BrotliEncoderOperation::Process,
        &mut extra_in,
        &mut out_slice2,
        None
    ));

    // Metadata larger than 16 MiB fails cleanly.
    let mut enc2 = EncoderInstance::new().expect("encoder 2");
    let huge_meta = vec![0u8; (1usize << 24) + 1];
    let mut meta_in: &[u8] = &huge_meta;
    let mut out_slice3: &mut [u8] = &mut out_buf;
    assert!(!enc2.compress_stream(
        BrotliEncoderOperation::EmitMetadata,
        &mut meta_in,
        &mut out_slice3,
        None
    ));

    // BrotliEncoderMaxCompressedSize edge cases.
    assert_eq!(brotli_encoder_max_compressed_size(0), 2);
    assert_eq!(brotli_encoder_max_compressed_size(1), 7);
    assert_eq!(brotli_encoder_max_compressed_size(16384), 16384 + 10);
    assert_eq!(brotli_encoder_max_compressed_size(usize::MAX), 0);
}

#[test]
fn byte_exact_ringbuffer_wrap_extend_last_command_and_complex_context_map() {
    // 1. Ringbuffer wrap-around with small lgwin=10 across 90 KiB of mixed data.
    let mut mixed = Vec::with_capacity(90_000);
    mixed.extend_from_slice(&english_text(30_000));
    mixed.extend_from_slice(&structured_binary(30_000));
    mixed.extend_from_slice(&repetitive_pattern(30_000));

    for quality in 0..=11u32 {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::LgWin, 10),
            (BrotliEncoderParameter::SizeHint, mixed.len() as u32),
        ];
        assert_stream_parity(
            &format!("ringbuffer_wrap_lgwin10 q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 16384, &mixed)],
            Some(&mixed),
        );
    }

    // 2. Long match crossing 64 KiB input block boundary to exercise ExtendLastCommand.
    let unit = english_text(1024);
    let mut cross_block = Vec::with_capacity(200_000);
    while cross_block.len() < 200_000 {
        let take = unit.len().min(200_000 - cross_block.len());
        cross_block.extend_from_slice(&unit[..take]);
    }
    for quality in [2u32, 3, 4, 5, 6, 7, 8, 9, 10, 11] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::LgWin, 18),
            (BrotliEncoderParameter::LgBlock, 16),
            (BrotliEncoderParameter::SizeHint, cross_block.len() as u32),
        ];
        assert_stream_parity(
            &format!("extend_last_command q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 32768, &cross_block)],
            Some(&cross_block),
        );
    }

    // 3. >1 MiB English text triggering ShouldUseComplexStaticContextMap (13 contexts)
    //    and multi-metablock streaming.
    let huge_text = english_text(1_100_000);
    for quality in [4u32, 5, 6, 7, 9] {
        let params = [
            (BrotliEncoderParameter::Quality, quality),
            (BrotliEncoderParameter::SizeHint, huge_text.len() as u32),
        ];
        assert_stream_parity(
            &format!("complex_static_context_map_1mb q={quality}"),
            &params,
            &[(BrotliEncoderOperation::Finish, 131_072, &huge_text)],
            Some(&huge_text),
        );
    }

    // 4. Small non-zero TakeOutput chunks (size = 1, 7, 64) + compress_stream_slices.
    let text = english_text(8192);
    let mut enc = EncoderInstance::new().expect("encoder");
    assert!(enc.set_parameter(BrotliEncoderParameter::Quality, 5));
    assert!(enc.set_parameter(BrotliEncoderParameter::SizeHint, text.len() as u32));
    let mut out_take = Vec::new();
    let mut pos = 0usize;
    let take_sizes = [1usize, 7, 64, 0];
    let mut ti = 0usize;
    loop {
        let step = enc
            .compress_stream_slices(BrotliEncoderOperation::Finish, &text[pos..], &mut [])
            .expect("compress_stream_slices");
        pos += step.consumed_in;
        while enc.has_more_output() {
            let max_sz = take_sizes[ti % take_sizes.len()];
            ti += 1;
            let chunk = enc.take_output(max_sz);
            if max_sz > 0 {
                assert!(chunk.len() <= max_sz);
            }
            out_take.extend_from_slice(chunk);
        }
        if enc.is_finished() {
            break;
        }
    }
    let expected = brotli_compress_box(5, &text).expect("box");
    assert_eq!(out_take, expected);
}
