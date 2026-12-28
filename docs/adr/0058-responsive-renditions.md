# ADR-0058: Plan responsive renditions in a build-time adapter

- **Status:** Accepted
- **Date:** 2026-12-27
- **Last reviewed:** 2026-12-28
- **Supersedes:** None
- **Related:** [0034](0034-thumbnail-geometry.md), [0042](0042-no-silent-loss-refuse-or-report.md), [0045](0045-recipe-api.md)

## Context

A responsive page can use one photograph in several slots. A center crop can
cut out its subject. Ardo already describes a required square, a preferred
frame and a margin. Other clients can supply a resolved rectangle. A Node
build and a Rust caller need to agree on which replacement image is safe.

## Decision

Keep the planning policy in an unpublished workspace adapter,
[ferrisma-responsive](../../crates/ferrisma-responsive/README.md).
Version 1 accepts one local still as bytes. It inspects upright dimensions,
validates a single crop or resolves a normalized composition, shrinks requested
widths to fit, deduplicates them and stages the complete result before writing
any response. Failure to retain a required subject rejects the request.
A margin is a preference.
A host can spawn the JSON executable or call the Rust adapter. Filenames,
captions, HTML, and asset publication belong to the host.

Use the engine's existing SDR policies. For this adapter callers agree that
untagged source material is sRGB. Honor a sole rendered ICC through the CMS.
Do not resolve conflicting color signals by guessing. Preserve the engine's
refusal and discard information. This adds no codec capability, encoder
setting or published API.

The worker builds the AVIF encoder by default. Omitted formats request a
single AVIF. WebP and JPEG remain explicit choices. A reduced build refuses
an implicit or explicit AVIF request, preserving the requested asset type.

## Consequences

The request and output budgets bound work and serialized data. The binary
holds the input and staged base64 results in memory in addition to the
engine's per-transform allocations and opaque codec memory. Each variant
uses its own transcode. This keeps individual targets independent at the
cost of repeating source work. The separate binary allows a client using
another Rust version or panic profile to consume the same geometry.

## Alternatives considered

- Center cover cannot express a hard subject constraint.
- Implementing the policy separately in each build tool risks different
  crops for the same source.
- A shared multi-output Recipe can reduce repeated work. Revisit after
  profiling actual build inputs and the proportion of reusable targets.

## Validation

Compare hand-computed, edge-constrained and impossible frames. Verify EXIF
orientation and resulting sizes by inspecting actual encoded output. Check
that an unsupported output or failed transform leaves stdout empty. See
the adapter tests and its README for reproduction.

## Review when

Review if clients require independent frames for one width family, the
request size hinders adoption, or repeated decoding dominates real builds.

## Amendment log

- 2026-12-27 — Added the opt-in adapter and the first version of its local protocol.
- 2026-12-28 — Aligned the default output and worker features with the engine's AVIF preference. Verified explicit WebP/JPEG and the reduced build separately.
