//! What the crate needs from the platform.

// `vsnprintf` is an inline function in the headers of MSVC, so it needs this library.
#[cfg(all(target_os = "windows", target_env = "msvc"))]
#[link(name = "legacy_stdio_definitions")]
extern "C" {}
