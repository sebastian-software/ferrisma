fn main() {
    // Default builds emit `rlib` only (issue #497). Callers that explicitly
    // link a Linux `cdylib` via `cargo rustc --features c-abi --crate-type cdylib`
    // pass `-C link-arg=-Wl,-Bsymbolic` directly so `rlib`-only builds emit no
    // Cargo `rustc-link-arg-cdylib` warnings.
}
