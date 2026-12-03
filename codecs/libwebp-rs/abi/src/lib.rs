//! C ABI export of libwebp's public headers over the `webp` library
//! (`ferrisma-libwebp`), for the port's upstream test harnesses only.
//!
//! The unmodified upstream tools and the oracle's consumer probes link this
//! crate's static library in place of libwebp (ADR 0004); Rust programs use
//! the library's safe API and never link this crate. Each module mirrors one
//! header's structs with `repr(C)`, exports its functions under their C names
//! and converts to the safe representations at the boundary. This crate is
//! where the port's C boundary `unsafe` code lives: every unsafe operation
//! sits in its own `unsafe` block with a `// SAFETY:` comment that argues
//! locally why it is sound. The lints below enforce that shape.
//!
//! Each module exports the public header of the same name; its header names the
//! header and the work package that owns it. `tools/units.json` fixes the
//! module list, and `tools/units.py` checks it.

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block
)]
#![warn(clippy::all, clippy::pedantic)]

pub mod decode;
pub mod demux;
pub mod encode;
pub mod mux;
pub mod types;

#[cfg(test)]
mod tests {
    /// Every exported function starts by bringing the library's CPU-query
    /// selection in line with the `VP8GetCPUInfo` pointer
    /// (`decode::sync_cpu_query`, ADR 0004): the library does not read the
    /// pointer, so an export without that call would run with the selection of
    /// an earlier call.
    #[test]
    fn every_exported_function_syncs_the_cpu_query() {
        let sources = [
            ("decode.rs", include_str!("decode.rs")),
            ("demux.rs", include_str!("demux.rs")),
            ("encode.rs", include_str!("encode.rs")),
            ("mux.rs", include_str!("mux.rs")),
            ("types.rs", include_str!("types.rs")),
        ];
        let mut functions = 0;
        for (file, source) in sources {
            for export in source.split("\n#[unsafe(export_name = \"").skip(1) {
                let name = export.split('"').next().expect("the exported name");
                let item = export
                    .lines()
                    .skip(1)
                    .find(|line| !line.starts_with("#[") && !line.starts_with("//"))
                    .expect("the exported item");
                if item.starts_with("static ") {
                    continue;
                }
                assert!(item.contains("extern \"C\" fn "), "{file}: {name}: {item}");
                let body = export
                    .split_once("{\n")
                    .expect("the function body")
                    .1
                    .trim_start();
                assert!(
                    body.starts_with("sync_cpu_query();")
                        || body.starts_with("crate::decode::sync_cpu_query();"),
                    "{file}: {name} does not call sync_cpu_query() first"
                );
                functions += 1;
            }
        }
        assert_eq!(functions, 120, "the exported functions of the four headers");
    }
}
