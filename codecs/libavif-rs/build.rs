fn main() {
    println!("cargo:rustc-check-cfg=cfg(libavif_rs_asan)");
    println!("cargo:rerun-if-changed=build.rs");
}
