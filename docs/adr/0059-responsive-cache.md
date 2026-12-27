# ADR-0059: Cache each encoded responsive variant separately

- **Status:** Accepted
- **Date:** 2026-12-27
- **Last reviewed:** 2026-12-27
- **Supersedes:** None
- **Related:** [0058](0058-responsive-renditions.md), #747

## Context

Adding one output width to a page should cost one encode. A different page
or locale may need the same bytes. In-memory decode reuse within one job
cannot help an independent build process.

## Decision

Let the caller opt in to a trusted local directory. Derive a SHA-256 key
from the original bytes, resolved upright crop, output dimensions and format,
fixed encoding policy revision, package version, AVIF feature and digests
of the root manifest and lockfile. Bump the policy revision whenever engine
behavior changes without a version or dependency change. This adapter has
no caller-controlled quality options. Include any future encoder settings
in the key before accepting them.

Store the full variant and original transcode report behind a bounded read
and a checksum bound to its destination. Write to a temporary file in the
same directory and atomically replace the final name. Validation, crop
planning and output budgets apply to warm builds. An invalid cache location
fails explicitly. A corrupt or incomplete record triggers a new encode.

## Consequences

The checksum detects corruption. The operator must trust all writers and
keep the directory private. Old entries require external cleanup. Two
parallel misses may duplicate work. A later error in the same request can
leave valid entries for earlier widths. Only complete responses reach stdout.
An unrelated lockfile change can invalidate entries conservatively.

## Alternatives considered

- Caching the entire request invalidates earlier widths when one is added.
- Caching by file path or output URL can mix different source revisions.
- A shared cache service adds identity, authorization and retention concerns.

## Validation

Run the [measurement script](../../crates/ferrisma-responsive/measure_cache.py)
with the release worker as its only argument. Seven pairs of independent
processes on Linux x86-64, a 257 × 129 progressive JPEG and three WebP widths
gave median wall times of 22.15 ms cold and 2.16 ms warm. Peak managed
transcode memory was 1,586,403 bytes. The highest child RSS observed by
Python across both runs was 12,160 KiB, including process startup. This
small fixture checks reuse and byte equality. Measure actual build inputs
separately. Integration tests also cover invalidation, corruption and races.

## Review when

Review if retention, duplicate encodes on concurrent builds or the cost of
transferring JSON becomes material, or if callers need untrusted shared storage.

## Amendment log

- 2026-12-27 — Added per-variant persistence and a repeatable measurement.
