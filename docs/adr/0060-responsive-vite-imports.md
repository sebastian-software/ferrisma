# ADR-0060: Responsive Vite imports through the build worker

- **Status:** Accepted
- **Date:** 2026-12-27
- **Last reviewed:** 2026-12-28
- **Supersedes:** None
- **Related:** ADR-0042, ADR-0058, ADR-0059, #744, #746

## Context

Sites need reproducible image URLs, source sets and upright crop dimensions during
both development and production builds. Ardo already plans crops and needs a way
to render those same rectangles without delegating its HTML or asset layout to
another plugin. The existing N-API package does not expose the responsive worker
contract or its per-variant cache.

## Decision

Add two experimental ESM subpaths to the Node package. `ferrisma/responsive`
sends one versioned request over stdin to a locally provisioned worker. It checks
the reply shape, completeness, requested geometry and output signatures and
returns bytes and processing reports. The Rust worker owns codec policy, crop
planning, orientation and cache identity.

`ferrisma/vite` accepts explicit `?responsive` imports from local raster files
outside the public directory. It serializes transformations per plugin instance,
tracks each master, uses data URLs in development and emits original encoded
rendition bytes through Vite's asset API in production. The default output is AVIF. Consumers select formats
in preference order, with the last one as fallback. Each usage owns its alt text.
The image module exposes discarded metadata names and omits machine-local
paths and cache state.

## Consequences

The existing addon stays independent. Users provision the worker separately.
Process startup and base64 copies add overhead. Data URLs can increase dev
module size and require a compatible content security policy. A malformed
response or missing executable fails the import. The adapter checks headers,
while decoding and color validation remain engine responsibilities.

## Alternatives considered

Extending the native addon would remove interprocess copies but require shipping
a compatible native build for each target before testing the integration.
Reimplementing transformations in a Vite-only plugin would duplicate cache and
image policy and leave non-Vite consumers without a shared boundary.

## Validation

The Node suite exercises invalid worker replies, local file boundaries, duplicate
asset references, dev imports and a production build with a deployment prefix.
With a cache-enabled binary, an EXIF-rotated JPEG produces upright dimensions,
and adding a width reuses the previous WebP and JPEG variants. See the
[Node instructions](../../bindings/node/README.md) for reproduction. This is
local integration evidence. It does not certify platform distribution.

## Review when

Revisit the transport when profiling shows process startup or memory pressure
dominates real sites, when an official worker distribution is available, or
when Vite changes asset URL or module hooks.

## Amendment log

- 2026-12-27 — Initial decision for the experimental local adapter and plugin.
- 2026-12-28 — Use AVIF by default in both ESM entry points and test real AVIF headers in a production build. WebP or JPEG fallbacks require explicit selection.
