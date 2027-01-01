# ADR-0060: Responsive Vite imports through the build worker

- **Status:** Accepted
- **Date:** 2026-12-27
- **Last reviewed:** 2026-12-28
- **Supersedes:** None
- **Related:** ADR-0042, ADR-0058, ADR-0059, #744, #746, #752

## Context

Sites need reproducible image URLs, source sets and upright crop dimensions during
both development and production builds. Ardo already plans crops and needs a way
to render those same rectangles without delegating its HTML or asset layout to
another plugin. The existing N-API package does not expose the responsive worker
contract or its per-variant cache. Serializing every import also leaves
independent masters waiting on hosts with spare CPU and memory.

## Decision

Add two experimental ESM subpaths to the Node package. `ferrisma/responsive`
sends one versioned request over stdin to a locally provisioned worker. It checks
the reply shape, completeness, requested geometry and output signatures and
returns bytes and processing reports. The Rust worker owns codec policy, crop
planning, orientation and cache identity.

`ferrisma/vite` accepts explicit `?responsive` imports from local raster files
outside the public directory. It tracks each master, uses data URLs in
development and emits original encoded rendition bytes through Vite's asset
API in production. The default output is AVIF. Consumers select formats in
preference order, with the last one as fallback. Each usage owns its alt text.
The image module exposes discarded metadata names and omits machine-local
paths and cache state.

By default, the plugin processes one master at a time. Each plugin instance
has its own FIFO queue. A host can opt into overlapping independent imports
by setting `concurrency` from 1 to 16. The queue also enforces a reservation
budget (`memoryBudgetBytes`, default 2 GiB). It charges 1 GiB per active
master, allowing 512 MiB for the worker's managed raster limit and another
512 MiB for the source, encoded bytes, JSON and base64 copies. Admission
precedes opening the master. The plugin hands the slot to the next waiter
after rendering and asset emission or after any failure. The worker protocol,
cache identity and the ordering of variants within an import stay unchanged.

## Consequences

The existing addon stays independent. Users provision the worker separately.
Process startup and base64 copies add overhead. Data URLs can increase dev
module size and require a compatible content security policy. A malformed
response or missing executable fails the import. The adapter checks headers,
while decoding and color validation remain engine responsibilities.

The queue reserves an allowance without preallocating it. Opaque codec
allocations, Vite's retained modules and other plugin instances can raise
process RSS above the admission budget. Each worker can use multiple threads.
Distinct imports can complete in a different order than they arrived.

## Alternatives considered

Extending the native addon would remove interprocess copies but require shipping
a compatible native build for each target before testing the integration.
Reimplementing transformations in a Vite-only plugin would duplicate cache and
image policy and leave non-Vite consumers without a shared boundary.
Unrestricted parallelism multiplies the number of large buffers. Charging by
compressed input size would underestimate highly compressible large rasters.
Reading dimensions in Node would duplicate part of the worker's inspection
logic. A fixed allowance also works before any pixels have been read.

## Validation

The Node suite exercises invalid worker replies, local file boundaries, duplicate
asset references, dev imports and a production build with a deployment prefix.
With a cache-enabled binary, an EXIF-rotated JPEG produces upright dimensions,
and adding a width reuses the previous WebP and JPEG variants. See the
[Node instructions](../../bindings/node/README.md) for reproduction. The
`responsive` job of [CI](../../.github/workflows/ci.yml) runs the suite against
a worker built on Linux x86-64. It does not certify platform distribution.

The queue tests hold individual worker replies to check both limits, delayed
master reads, FIFO admission and recovery after read, worker and emission
failures. The [high-resolution check](../../bindings/node/vite-scheduling.md)
compares cold and warm Vite builds against a serial worker and measures
combined process memory on Linux.

## Review when

Revisit the transport when profiling shows process startup or memory pressure
dominates real sites, when an official worker distribution is available, or
when Vite changes asset URL or module hooks. Review the reservation when
the worker's per-request limits change or measurements justify more precise
per-image accounting.

## Amendment log

- 2026-12-27 — Initial decision for the experimental local adapter and plugin.
- 2026-12-28 — Use AVIF by default in both ESM entry points and test real AVIF headers in a production build. WebP or JPEG fallbacks require explicit selection.
- 2026-12-28 — Keep imports serial by default and add opt-in, budgeted concurrency for independent masters (#752).
- 2027-01-01 — CI runs the Node suite against the real worker on Linux x86-64 (#858). Before, it ran only locally.
