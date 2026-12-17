//! Shared, std-only test infrastructure for Ferrisma and its codec ports.
//!
//! This crate is unpublished (`publish = false`) and exists purely to remove
//! duplicated test-plumbing code across the workspace without introducing any
//! third-party dependencies or runtime coupling:
//!
//! - [`oracle`]: skip-unless-required oracle discovery and `key=value` probe
//!   execution (`libjpeg-turbo-rs`, `libwebp-rs`, `libwebp-rs/abi`).
//! - [`line_oracle`]: line-oriented request/response oracle runner that checks
//!   child exit status before reporting stdin pipe errors (`libjxl-rs`).
//! - [`digest`]: deterministic, dependency-free FNV-1a 64, MD5, SHA-256, and
//!   lowercase hex helpers.

#![forbid(unsafe_code)]

pub mod digest;
pub mod line_oracle;
pub mod oracle;
