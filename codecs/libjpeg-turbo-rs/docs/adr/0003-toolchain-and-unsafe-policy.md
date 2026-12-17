# Build on stable Rust with unsafe code denied by default

- Status: accepted
- Created: 2026-11-06
- Updated: 2026-12-17

## Context

Ferrisma's core is stable Rust without `unsafe` and accepts codec `unsafe` only
in isolated, audited places. libwebp-rs shows that a mechanical decoder port
can stay in safe Rust except for its exported C ABI, which this port does not
have: it serves Rust programs, and C compatibility is not a goal.

## Decision

- `rust-version = "1.95"`, edition 2024, stable toolchain
  (compatibility requirement; development placement is amended below). Raise the minimum deliberately, in its own change.
- `src/lib.rs` declares `#![deny(unsafe_code)]`. A module that needs `unsafe`
  gets an ADR that names the module, the operations and the local safety
  argument, and an item-level `#[allow(unsafe_code, reason = ...)]`; inside it,
  one unsafe operation per block with a `// SAFETY:` comment. One such ADR is
  expected, for the SIMD kernels
  ([ADR 0004](0004-simd-after-the-portable-port.md)).
- The library exports no C ABI. Should a test harness ever need a C
  interface, it lives in a separate crate of the workspace that the library's
  consumers never link, with its own ADR.
- `src/lib.rs` declares `#![warn(clippy::all, clippy::pedantic)]`; CI runs
  Clippy with `-D warnings`. In translated code, keep the source's form and add
  an item-scoped `#[expect(clippy::<lint>, reason = "...")]` naming the C
  construct. Use `expect`, not `allow`, so a stale exception fails the check.
- No runtime dependencies. Development dependencies need an amendment of this
  record; there are none.
- The fuzz target lives in `fuzz/`, a separate crate (amended 2026-11-12,
  [ADR 0009](0009-coverage-guided-fuzzing.md)). It declares its own workspace,
  is never a dependency of the library, and depends only on the library and
  `libfuzzer-sys` 0.4. cargo-fuzz builds it with the workspace's pinned
  nightly; the library's stable, MSRV and oracle checks do not compile it.

## Consequences

The decoder builds with `cargo +stable build`, and the crate
that consumers link contains no `unsafe` until the SIMD packages add theirs.
Without a C ABI, no C application's `longjmp` ever crosses Rust frames.

## Review triggers

Revisit when a unit cannot be expressed in safe Rust, before the SIMD
packages start, or when the minimum Rust version is raised.

## Monorepo amendment, 2026-11-10

[Ferrisma ADR-0026](../../../../docs/adr/0026-codecs-in-one-repository-and-workspace.md)
supersedes the former repository-local workspace, profile and development
toolchain placement. This package uses the root workspace and lockfile. The
original compiler compatibility promises and independent reference comparisons
remain; handwritten ports explicitly use stable Clippy and their MSRV jobs.
Shared profiles retain the numeric and unwinding requirements of each port.
Active workflows now live at the Ferrisma repository root.

Amended 2026-11-15 (owner decision, [Ferrisma ADR-0040](../../../../docs/adr/0040-stable-public-contract-and-compatibility-policy.md)
amendment): `rust-version = "1.93"`, the measured floor of the published
crate. Rust 1.88 rejects the x86 SIMD modules' `_mm_sfence` calls outside an
`unsafe` block (`E0133`); 1.93 accepts them. The rule for raising it is the
engine's: deliberately, in its own change with a changelog note, to a release
at least three months old.

## Workspace testkit amendment, 2026-12-17

Issue #551 permits a single unpublished, workspace-internal `[dev-dependencies]`
entry: `ferrisma-testkit` (`crates/ferrisma-testkit`), a std-only crate with
`#![forbid(unsafe_code)]`, zero external dependencies, and `rust-version = "1.93"`.
It shares the `key=value` oracle probe runner, skip-unless-required oracle
locator, and test digest/hex helpers across the workspace's integration tests.
Because the dependency is path-only (no `version`) and integration tests are
excluded from `include`, Cargo strips it on publish; the published crate keeps
zero runtime dependencies and zero external dependencies. Any other runtime or
development dependency still requires an amendment of this record.

## First-party `ferrisma-simd` amendment, 2026-12-17

Issue #552 permits a single first-party workspace runtime dependency:
`ferrisma-simd` (`crates/ferrisma-simd`, `MIT OR Apache-2.0`,
`rust-version = "1.93"`, zero third-party dependencies; see
[Ferrisma ADR-0020](../../../../docs/adr/0020-kernel-crate-and-isa-dispatch.md)).
It supplies the checked array unaligned loads and stores re-exported by
`src/x86.rs` and `src/neon.rs` and the cached raw CPU feature snapshot read by
`src/jsimdcpu.rs` (keeping this port's exact upstream `avx2 && avx` predicate).
External dependencies remain none; any other dependency still requires an
amendment of this record.
