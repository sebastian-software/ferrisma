//! MD5 (RFC 1321) for the bit tests, which compare outputs with upstream's
//! MD5 sums. Backed by the unpublished workspace `ferrisma-testkit` crate
//! (ADR 0003 amendment, #551). Include it next to `support/djpeg.rs`.

#![allow(dead_code, reason = "each test binary uses part of the support")]

#[allow(
    unused_imports,
    reason = "each test binary uses a different subset of the support helpers"
)]
pub use ferrisma_testkit::digest::md5_hex;
