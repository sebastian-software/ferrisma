# Preserve preprocessor branches as complete generated module variants

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-24: superseded by [ADR 0007](0007-optional-codec-boundaries.md).** The features `mini` and `extended-pixi` and the generated module variants are removed.

Translate each supported experimental preprocessor combination independently
and select changed Rust modules with Cargo `cfg` attributes. Keep unchanged
modules shared byte-for-byte and retain complete generated variants where the
C source differs; this avoids manually reconstructing conditionals inside large
parser and writer functions while preserving independent Mini and Extended-PIXI
feature switches and their original test configurations.
