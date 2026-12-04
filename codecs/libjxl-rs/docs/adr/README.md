# Living architecture decision records

Each numbered file contains the current decision for one topic. Accepted
records are edited in place; update their `Updated` date when their meaning
changes. Git history preserves previous decisions. This makes the current
direction easier to find, at the cost of relying on Git history for the audit
trail. Do not create a successor merely to amend the same decision.

Use `proposed`, `accepted`, `rejected`, or `deprecated` as the status. Since 2026-11-26 (owner decision) ADRs are living records: every one here is `accepted` (or `superseded` where noted in the record); `proposed` is used only for a draft before it is merged. Keep
context, decision, consequences, and review triggers concise. Implementation
status and open work belong in GitHub issues and pull requests, not in an ADR
or another document in the repository.

- [0001: Preserve pinned upstream behavior before redesign](0001-mechanical-port.md)
- [0002: Compare against the original C++ implementation](0002-differential-oracle.md)
- [0003: Map ownership and storage explicitly](0003-rust-representation.md)
- [0004: Port the original's Highway SIMD paths per target](0004-simd-paths.md)
