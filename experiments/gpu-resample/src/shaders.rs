//! WGSL compute shaders implementing the exact Ferrisma SDR RGBA8 linear-light
//! resampling contract (ADR-0014, ADR-0021) plus an IEEE-754 `f16` intermediate
//! precision variant.
//!
//! Each entry point lives in its own WGSL module so bindings never collide in
//! Naga module validation.

/// Horizontal pass (`f32` intermediate):
/// reads packed `u8` RGBA (`array<u32>`), transfer-decodes via exact 256-entry
/// `f32` sRGB LUT, premultiplies straight alpha, convolves precomputed
/// horizontal taps with FMA, and writes premultiplied linear `vec4<f32>`
/// without clamping.
pub const HORIZ_F32_WGSL: &str = r#"
struct HorizParams {
    src_w: u32,
    src_h: u32,
    out_w: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> h_params: HorizParams;
@group(0) @binding(1) var<storage, read> src_rgba: array<u32>;
@group(0) @binding(2) var<storage, read> srgb_decode_lut: array<f32>;
@group(0) @binding(3) var<storage, read> h_starts: array<u32>;
@group(0) @binding(4) var<storage, read> h_offsets: array<u32>;
@group(0) @binding(5) var<storage, read> h_weights: array<f32>;
@group(0) @binding(6) var<storage, read_write> inter_f32_out: array<vec4<f32>>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let sy = gid.y;
    if (ox >= h_params.out_w || sy >= h_params.src_h) {
        return;
    }

    let src_row_off = sy * h_params.src_w;
    let start_x = h_starts[ox];
    let w_begin = h_offsets[ox];
    let w_end = h_offsets[ox + 1u];

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var sx = start_x;
    for (var wi = w_begin; wi < w_end; wi = wi + 1u) {
        let px = src_rgba[src_row_off + sx];
        let r = srgb_decode_lut[px & 0xFFu];
        let g = srgb_decode_lut[(px >> 8u) & 0xFFu];
        let b = srgb_decode_lut[(px >> 16u) & 0xFFu];
        let a = f32((px >> 24u) & 0xFFu) / 255.0;
        let sample = vec4<f32>(r * a, g * a, b * a, a);
        let w = h_weights[wi];
        acc = fma(sample, vec4<f32>(w), acc);
        sx = sx + 1u;
    }

    inter_f32_out[sy * h_params.out_w + ox] = acc;
}
"#;

/// Horizontal pass (`f16` intermediate):
/// identical `f32` horizontal accumulation, packed into IEEE-754 binary16
/// (`vec2<u32>` = 8 B/px via `pack2x16float`) to halve intermediate footprint
/// and evaluate `f16` precision under ADR-0021.
pub const HORIZ_F16_WGSL: &str = r#"
struct HorizParams {
    src_w: u32,
    src_h: u32,
    out_w: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> h_params: HorizParams;
@group(0) @binding(1) var<storage, read> src_rgba: array<u32>;
@group(0) @binding(2) var<storage, read> srgb_decode_lut: array<f32>;
@group(0) @binding(3) var<storage, read> h_starts: array<u32>;
@group(0) @binding(4) var<storage, read> h_offsets: array<u32>;
@group(0) @binding(5) var<storage, read> h_weights: array<f32>;
@group(0) @binding(6) var<storage, read_write> inter_f16_out: array<vec2<u32>>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let sy = gid.y;
    if (ox >= h_params.out_w || sy >= h_params.src_h) {
        return;
    }

    let src_row_off = sy * h_params.src_w;
    let start_x = h_starts[ox];
    let w_begin = h_offsets[ox];
    let w_end = h_offsets[ox + 1u];

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var sx = start_x;
    for (var wi = w_begin; wi < w_end; wi = wi + 1u) {
        let px = src_rgba[src_row_off + sx];
        let r = srgb_decode_lut[px & 0xFFu];
        let g = srgb_decode_lut[(px >> 8u) & 0xFFu];
        let b = srgb_decode_lut[(px >> 16u) & 0xFFu];
        let a = f32((px >> 24u) & 0xFFu) / 255.0;
        let sample = vec4<f32>(r * a, g * a, b * a, a);
        let w = h_weights[wi];
        acc = fma(sample, vec4<f32>(w), acc);
        sx = sx + 1u;
    }

    let rg = pack2x16float(acc.xy);
    let ba = pack2x16float(acc.zw);
    inter_f16_out[sy * h_params.out_w + ox] = vec2<u32>(rg, ba);
}
"#;

/// Vertical pass (`f32` intermediate -> packed `u8` RGBA):
/// convolves precomputed vertical taps in `f32`, unpremultiplies straight alpha
/// (emitting transparent black when rounded alpha byte == 0, ADR-0014), and
/// encodes via Ferrisma's exact 4097-bucket + 257-threshold sRGB8 table.
pub const VERT_F32_U8_WGSL: &str = r#"
struct VertParams {
    out_w: u32,
    src_h: u32,
    out_h: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> v_params: VertParams;
@group(0) @binding(1) var<storage, read> inter_f32_in: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> v_starts: array<u32>;
@group(0) @binding(3) var<storage, read> v_offsets: array<u32>;
@group(0) @binding(4) var<storage, read> v_weights: array<f32>;
@group(0) @binding(5) var<storage, read> srgb_bucket_code: array<u32>;
@group(0) @binding(6) var<storage, read> srgb_threshold: array<f32>;
@group(0) @binding(7) var<storage, read_write> out_rgba: array<u32>;

fn encode_linear_srgb8_exact(val: f32) -> u32 {
    let v = clamp(val, 0.0, 1.0);
    let bucket = min(u32(v * 4096.0), 4096u);
    var code = srgb_bucket_code[bucket];
    loop {
        if (v < srgb_threshold[code + 1u]) {
            break;
        }
        code = code + 1u;
    }
    return min(code, 255u);
}

fn quantize_rgba(acc: vec4<f32>) -> u32 {
    let alpha = clamp(acc.w, 0.0, 1.0);
    let alpha_byte = min(u32(floor(alpha * 255.0 + 0.5)), 255u);
    if (alpha_byte == 0u) {
        return 0u;
    }
    let r = encode_linear_srgb8_exact(acc.x / alpha);
    let g = encode_linear_srgb8_exact(acc.y / alpha);
    let b = encode_linear_srgb8_exact(acc.z / alpha);
    return r | (g << 8u) | (b << 16u) | (alpha_byte << 24u);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if (ox >= v_params.out_w || oy >= v_params.out_h) {
        return;
    }

    let start_y = v_starts[oy];
    let w_begin = v_offsets[oy];
    let w_end = v_offsets[oy + 1u];

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var sy = start_y;
    for (var wi = w_begin; wi < w_end; wi = wi + 1u) {
        let sample = inter_f32_in[sy * v_params.out_w + ox];
        let w = v_weights[wi];
        acc = fma(sample, vec4<f32>(w), acc);
        sy = sy + 1u;
    }

    out_rgba[oy * v_params.out_w + ox] = quantize_rgba(acc);
}
"#;

/// Vertical pass (`f32` intermediate -> premultiplied linear `vec4<f32>`):
/// used for exact float-level CPU vs GPU error verification.
pub const VERT_F32_LINEAR_WGSL: &str = r#"
struct VertParams {
    out_w: u32,
    src_h: u32,
    out_h: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> v_params: VertParams;
@group(0) @binding(1) var<storage, read> inter_f32_in: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> v_starts: array<u32>;
@group(0) @binding(3) var<storage, read> v_offsets: array<u32>;
@group(0) @binding(4) var<storage, read> v_weights: array<f32>;
@group(0) @binding(5) var<storage, read_write> out_linear_f32: array<vec4<f32>>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if (ox >= v_params.out_w || oy >= v_params.out_h) {
        return;
    }

    let start_y = v_starts[oy];
    let w_begin = v_offsets[oy];
    let w_end = v_offsets[oy + 1u];

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var sy = start_y;
    for (var wi = w_begin; wi < w_end; wi = wi + 1u) {
        let sample = inter_f32_in[sy * v_params.out_w + ox];
        let w = v_weights[wi];
        acc = fma(sample, vec4<f32>(w), acc);
        sy = sy + 1u;
    }

    out_linear_f32[oy * v_params.out_w + ox] = acc;
}
"#;

/// Vertical pass (`f16` intermediate -> packed `u8` RGBA):
/// unpacks IEEE-754 `f16` via `unpack2x16float` into `f32`, accumulates in
/// `f32`, unpremultiplies, and encodes via Ferrisma's exact sRGB8 table.
pub const VERT_F16_U8_WGSL: &str = r#"
struct VertParams {
    out_w: u32,
    src_h: u32,
    out_h: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> v_params: VertParams;
@group(0) @binding(1) var<storage, read> inter_f16_in: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> v_starts: array<u32>;
@group(0) @binding(3) var<storage, read> v_offsets: array<u32>;
@group(0) @binding(4) var<storage, read> v_weights: array<f32>;
@group(0) @binding(5) var<storage, read> srgb_bucket_code: array<u32>;
@group(0) @binding(6) var<storage, read> srgb_threshold: array<f32>;
@group(0) @binding(7) var<storage, read_write> out_rgba: array<u32>;

fn encode_linear_srgb8_exact(val: f32) -> u32 {
    let v = clamp(val, 0.0, 1.0);
    let bucket = min(u32(v * 4096.0), 4096u);
    var code = srgb_bucket_code[bucket];
    loop {
        if (v < srgb_threshold[code + 1u]) {
            break;
        }
        code = code + 1u;
    }
    return min(code, 255u);
}

fn quantize_rgba(acc: vec4<f32>) -> u32 {
    let alpha = clamp(acc.w, 0.0, 1.0);
    let alpha_byte = min(u32(floor(alpha * 255.0 + 0.5)), 255u);
    if (alpha_byte == 0u) {
        return 0u;
    }
    let r = encode_linear_srgb8_exact(acc.x / alpha);
    let g = encode_linear_srgb8_exact(acc.y / alpha);
    let b = encode_linear_srgb8_exact(acc.z / alpha);
    return r | (g << 8u) | (b << 16u) | (alpha_byte << 24u);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if (ox >= v_params.out_w || oy >= v_params.out_h) {
        return;
    }

    let start_y = v_starts[oy];
    let w_begin = v_offsets[oy];
    let w_end = v_offsets[oy + 1u];

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var sy = start_y;
    for (var wi = w_begin; wi < w_end; wi = wi + 1u) {
        let packed = inter_f16_in[sy * v_params.out_w + ox];
        let rg = unpack2x16float(packed.x);
        let ba = unpack2x16float(packed.y);
        let sample = vec4<f32>(rg.x, rg.y, ba.x, ba.y);
        let w = v_weights[wi];
        acc = fma(sample, vec4<f32>(w), acc);
        sy = sy + 1u;
    }

    out_rgba[oy * v_params.out_w + ox] = quantize_rgba(acc);
}
"#;

/// Vertical pass (`f16` intermediate -> premultiplied linear `vec4<f32>`):
/// used for exact float-level `f16` precision measurement under ADR-0021.
pub const VERT_F16_LINEAR_WGSL: &str = r#"
struct VertParams {
    out_w: u32,
    src_h: u32,
    out_h: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> v_params: VertParams;
@group(0) @binding(1) var<storage, read> inter_f16_in: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> v_starts: array<u32>;
@group(0) @binding(3) var<storage, read> v_offsets: array<u32>;
@group(0) @binding(4) var<storage, read> v_weights: array<f32>;
@group(0) @binding(5) var<storage, read_write> out_linear_f32: array<vec4<f32>>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if (ox >= v_params.out_w || oy >= v_params.out_h) {
        return;
    }

    let start_y = v_starts[oy];
    let w_begin = v_offsets[oy];
    let w_end = v_offsets[oy + 1u];

    var acc = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var sy = start_y;
    for (var wi = w_begin; wi < w_end; wi = wi + 1u) {
        let packed = inter_f16_in[sy * v_params.out_w + ox];
        let rg = unpack2x16float(packed.x);
        let ba = unpack2x16float(packed.y);
        let sample = vec4<f32>(rg.x, rg.y, ba.x, ba.y);
        let w = v_weights[wi];
        acc = fma(sample, vec4<f32>(w), acc);
        sy = sy + 1u;
    }

    out_linear_f32[oy * v_params.out_w + ox] = acc;
}
"#;
