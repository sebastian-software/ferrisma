# ADR-0027: Tier validation and use Rust test orchestration

- **Status:** Accepted
- **Date:** 2026-11-10
- **Last reviewed:** 2026-12-29
- **Supersedes:** The cadence requirement in [0026](0026-codecs-in-one-repository-and-workspace.md), decision 7; the ordinary PR C++ oracle and every-change local macOS requirements in JXL's imported ADR-0002 and PR #61, as described below
- **Superseded in part by:** [0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md) (the binding platforms for the v1.0 quality gate)
- **Related:** [0025](0025-codec-selection-reference-conformance-and-image-scope.md), [0026](0026-codecs-in-one-repository-and-workspace.md)

## Context

The consolidated workspace needs useful feedback for a scoped change without
running every multi-hour reference suite on every iteration. The independent
references, architecture coverage, and provenance remain essential evidence.
The maintainer chose a shared Rust control plane and a tiered cadence on
2026-11-10. A roughly ten-minute PR feedback budget is a target, not a measured
result; a 20-minute per-job timeout is a safety boundary, not proof of speed.

## Decision

An always-running changed-path detector fails closed. It selects affected codecs
and engine/adapter checks; changes to common configuration fan out to all
components, and documentation-only changes skip heavy checks. PR checks use
native Linux x86-64 and Linux ARM for JPEG, WebP, and JXL Rust SIMD regressions;
AVIF runs only on supported GNU Linux x86-64, with local macOS evidence as
appropriate. They include optimized checked Rust unit and retained reference
fixture tests without fresh live C/C++ builds, stable Clippy for handwritten
code, MSRV, provenance and license checks, 62 C-confirmed AVIF AOM goldens,
and 2,880 SharpYUV cross-port cases. JXL's retained captures, public decoder,
effect fixtures, and release-only test binaries provide reference coverage
without the C++ oracle. A live differential feature still fails if its required
oracle is missing; it must never silently skip comparisons.

A central daily nightly and manually selected branch runs exercise the same
commit, with at most two codec families in parallel. Nightly covers both
architectures, all source profiles, sanitizers, larger corpora, and audits where
supported. When all components are selected, the central run also includes the
macOS workspace, M1 fuzz and performance smokes, and kernel benchmarks.
Existing exhaustive AOM original-consumer, recovery, and translation
workflows remain manual: their absence is not full nightly certification.
Changes to oracle pins, goldens, unsafe ABI, SIMD, or floating-point semantics
require a relevant deep branch run or equivalent recorded native evidence before
acceptance. Routine iterations do not require all long suites. Nightly failures
block release and prompt a minimal regression fixture for the PR suite. Never
silently refresh goldens. Existing M1, license, and codec adoption gates remain.

Use the standard-library Rust `tools/xtask` as the shared control plane; use
TypeScript where warranted. Do not add a Python orchestrator. Existing Python
oracle harnesses remain compatibility assets until incrementally ported with
evidence: preserve probe protocol, fixtures, provenance, and error semantics,
and compare results before replacement. The ten engine, adapter, and codec
packages remain separate; the tooling crate is an additional workspace member.

**Validation scope (decided 2026-12-18):** Ferrisma validates its pinned
workspace crate combination and its own three-tier Rust/C-oracle CI matrix
directly rather than reproducing upstream `libavif`'s external C dependency
version grid or CMake CI matrix (`#151` and `#153` closed as `wontfix`).
Platform CI expansion follows Ferrisma's native target roadmap (`#627`, `#158`,
`#159`) rather than upstream C matrix parity.

## Consequences

Scoped feedback avoids unrelated expensive work, but retained fixtures cannot
replace live differential checks for high-risk changes. Nightly and branch-run
results must be visible and acted upon. An explicit fail-closed detector and
oracle contract prevent a missing suite from appearing successful.

## Alternatives considered

Running all references on every PR provides immediate breadth but makes ordinary
iteration impractical. Replacing references with fixtures permanently loses
independent evidence. Rewriting all Python harnesses immediately risks changing
protocols and losing provenance; incremental verified ports preserve both.

## Validation

Migration evidence on macOS ARM includes JPEG SIMD, JXL C++ oracle, WebP SIMD
and scalar profiles, SharpYUV cross-port and C comparisons, AOM goldens,
provenance hashes, MSRV, engine, and adapter checks. These results predate this
policy and do not validate its cadence or runtime target.

On 2026-11-10, `cargo check --workspace --all-targets --locked --offline`
passed for all 11 workspace members. The Rust orchestrator passed seven unit
tests, one CLI test, and strict Clippy; its tests cover actual Git rename,
deletion, and invalid-revision failure paths. All four codec PR stages passed
locally on a warm macOS ARM checkout. Actionlint passed for all 27 workflow
YAML files. These local results do not establish hosted timing or coverage.

Hosted PR runs [42805567476](https://github.com/sebastian-software/ferrisma/actions/runs/42805567476) and [42819064673](https://github.com/sebastian-software/ferrisma/actions/runs/42819064673) completed successfully on 2026-11-10. These runs demonstrate their tested revisions and scopes, not a timing guarantee for all PRs. Continue validating representative documentation, codec, common-configuration, and high-risk changes, including missing-oracle failure and native architecture coverage. Record timings and failures before claiming the budget is met.

## Review when

Review when selection misses a dependency, PR timing or nightly coverage is
measured, a supported host changes, or fixture and live oracle results diverge.

## Amendment log

- 2026-11-10 — Accepted the maintainer's scoped PR and deep-validation policy;
  the earlier cadence retained the imported workflows during migration and is
  superseded only where specified above.

- 2026-11-10 — Recorded local orchestration and workflow-lint evidence; hosted fast CI validation remains pending.

- 2026-11-10 — Recorded two successful hosted PR runs; broad timing and deep-tier evidence remain separate.

- 2026-11-12 — Issue #119: the JXL nightly shard `Tests (ubuntu-latest,
  sanitized oracle, 3/4)` was cancelled after the hosted 360-minute job limit
  on 2026-11-08 and 2026-11-11. The retained 2026-11-11 log shows
  `thread_parallel_runner_test_pool` still running after its last output,
  consistent with the duplicate-wake race in the Rust thread runner's
  readiness barrier that commit `592a6b8b` fixed (libjxl-rs ADR 0003). The
  2026-11-08 log is no longer retrievable. Both failing commits predate the
  fix, and the shard passed at `90b638dd`. The JXL parity jobs now set a 120-minute timeout so a hang
  fails fast. The remaining JXL nightly failure, the decoder-state audit, ran
  workspace Clippy with the pinned nightly; it now uses the port's stable
  Clippy like `tools/check.py`.
- 2026-11-12 — Sanitizer lanes that link the generated AVIF ports must pass
  `--cfg libavif_rs_asan`, as the codec's own tooling does. The M1 fuzz
  campaign omitted it, and all three macOS ASan lanes of
  [run 43117625746](https://github.com/sebastian-software/ferrisma/actions/runs/43117625746)
  failed to link `libavif-dav1d`/`libavif-aom` (`initializer pointer has no
  target`). With the cfg, all three lanes build and run locally on macOS ARM64
  ([fuzzing](../fuzzing.md#campaign-results)); a hosted rerun is pending.
- 2026-11-12 — Stable Rust 1.100.0 was released today. The codec PR job
  installs an unpinned `stable` for the JPEG, WebP and JXL static stages, and
  the x86-64 jobs of
  [run 43279859860](https://github.com/sebastian-software/ferrisma/actions/runs/43279859860)
  failed without a source change: Clippy 1.100 widens `needless_range_loop`
  (loops that index several tables), extends `needless_bool` to a trailing
  `if cond { return false; } true`, reports `used_underscore_items` for
  constants, and no longer fires `needless_range_loop` where some
  `#[expect]` attributes relied on it. The ports now pass under both Clippy
  1.99 and 1.100 with attribute-only changes: a lint whose result differs
  between the two versions uses a function-scoped `#[allow(..., reason)]`
  rather than `#[expect]`, because an expectation that only one version
  fulfills fails the other. The AVIF stage uses the pinned nightly and is
  unaffected. Options for the owner: pin the stable version used by the static
  stages and raise it deliberately with its lint fixes, or keep floating
  stable and accept drift fixes like this one when a release lands. The choice
  remains the owner's; the workflow is unchanged.
- 2026-11-13 — Owner decision D7, recorded in [ADR-0041](0041-v1-quality-gate-equivalence-with-the-ported-original.md) section 5: validation for the v1.0 quality gate is **local first**. The binding proof is AArch64 natively and x86-64 under Rosetta 2 on the development Mac (`--target x86_64-apple-darwin`, originals built with `-arch x86_64`, `ROSETTA_ADVERTISE_AVX=1` so that run-time detection reports AVX2/FMA/BMI2/F16C). One hosted Linux x86-64 run per release candidate is the cross-check; Blacksmith and CI benchmark runs are for performance only. Every port's original must therefore build as an x86-64 oracle, scalar and SIMD. The tiers above (scoped PR checks, nightly and branch deep runs, manual exhaustive checks) and the rule against refreshing goldens are unchanged; they guard regressions between the local proofs. Where this record or a port ADR names native Linux x86-64 CI as the only x86 evidence (for example libavif-rs ADR 0058, "no emulation is used"), Rosetta is now an accepted x86-64 target for the gate; the hosted Linux run remains the release-candidate cross-check. [Quality gate guide](../quality-gate.md) lists the local commands per port.
- 2026-11-15 — Owner decision on issue #235: **pin**. The static stages' Clippy
  runs at one explicitly named stable version, the same in CI and locally,
  recorded in one file, `tools/lint-toolchain` (1.100.0, the stable CI used
  when this was decided). Every caller reads it: the `check.py` static stage of
  the JPEG, WebP and JXL ports, the JXL box-content reference script, the
  ports' `prepare` actions, `jpeg-check.yml` and the codec job of `ci.yml`.
  Why: the unpinned stable broke work nobody had touched twice (Rust 1.100 on
  2026-11-12, about 100 findings; and a branch clean on a local 1.98 but red
  in CI on 1.100). Raising the version is a deliberate change of its own: edit
  `tools/lint-toolchain` in a commit that also carries the lint fixes the new
  version needs, so that no unrelated branch meets them. The 2026-11-12 rule
  about a function-scoped `#[allow(..., reason)]` instead of `#[expect]` for a
  lint that differs between Clippy versions no longer applies to ordinary work:
  there is one version. It applies only in a version-raising change, where the
  old and the new version must both pass until the file is edited.
  **Canary:** the `clippy-canary` job of `nightly.yml` runs the three ports'
  static Clippy commands with the latest stable. It is `continue-on-error` and
  not in the nightly gate's `needs`, so it cannot turn the required result red
  or hide another failure. Read it as a forecast: a red step in that job (the
  run itself stays green) means the next raise of `tools/lint-toolchain` will
  need those fixes; it is not a regression of `main`. Unchanged: build and test
  lanes still run at each port's declared minimum and at the latest stable, the
  engine's Clippy stays on the pinned nightly, and the MSRV Clippy of
  `libsharpyuv-core` stays at its own `rust-version`. The AVIF port's
  `x86_c2r/assemble.py` formats generated output with `rustup run stable
  rustfmt`; that is a generator, not a static stage, and is unchanged.
- 2026-11-17 / 2026-11-18 — Owner decisions D1–D5 on three tiers with time
  budgets, asked for on 2026-11-16 ("a golden pass in bounded time; deep
  checks out of the way, regressions still reported"). This replaces the
  two-level cadence above where it differs:

  | Tier | When | Budget | Blocks |
  |---|---|---|---|
  | 1 Change | every branch merged to `main` | ≤ 15 min per job (D1) | the merge |
  | 2 Nightly | daily on `main` (`nightly.yml`, `tier: nightly`) | ≤ 60 min per job, ≤ 3 h wall | a release |
  | 3 Deep | Sunday and before every release candidate (`deep.yml`, `tier: deep`) | the hosted job limit | a release |

  Rules: a check moves to a lower tier only with evidence that the tier above
  keeps its code reachable or names the data property it adds; nothing is
  deleted without that evidence and an owner decision. A job over its budget
  is a defect of the tier: shard it, move it with evidence, or record why it
  stays. Every tier selection fails closed (each listed test must exist and
  report a result; the shards together must be the whole tier). A red
  scheduled nightly or deep job opens or updates one issue per job with the
  failing test names and the run link (D5,
  `scripts/ci/report_failed_jobs.py`); the fix adds the smallest
  reproducing case to tier 1 or 2. A release needs the last nightly and deep
  runs green on the release commit ([publishing](../publishing.md)). The
  local-first binding proof of ADR-0041 (D7) is unchanged.

  Evidence for JXL: source-based region and branch coverage of
  `libjxl-rs/src`, each of the 41 large-image tests in its own process
  (local ARM64): none reaches code the rest of the suite misses, apart from
  two settings-driven tests (3 and 17 branch outcomes). The large images add
  data properties instead: 2×2 DC groups (2049×2049 is the smallest image
  with them), photograph scale (4000×3000), lossless codestreams over
  several 4 MiB chunks. The 2048×1536 parts add neither. Decisions: the
  2048×1536 parts (D2), the 4000×3000 lossy parts and
  `enc_public_photographs` run in the deep tier (`DEEP_TESTS` in
  `tools/check.py`); the photographs test now compares four photographs
  from libjxl's pinned test data (CC0, CC BY 4.0; provenance in
  `tests/data/photographs/`) and fails if none is named (D3); the macOS
  sanitized matrix runs in deep (D4), and, by owner acknowledgement of
  2026-11-18, so do the macOS decoder and public-decoder audits (73 and
  108 min; the Linux audits stay nightly). Thin shapes 2049×257, 257×2049,
  4097×9 and 9×4097 join the nightly gates: one DC-group boundary per
  direction, three DC groups in a row, and the first whole encode with a
  side above 4096. By owner acknowledgement of 2026-11-18 the ARM
  `simd_vardct_lanes8` test binary (11.5 min to compile at `rust-version`)
  runs nightly on `ubuntu-24.04-arm` instead of per change, and fails if
  missing.

  Other families: the WebP and JPEG oracle jobs are dealt into partitions
  of whole test targets (`tools/partition.py` per port, verified complete by
  an `oracle-complete` job); the hosted macOS ARM64 dav1d job gains the NEON
  per-kernel and whole-image gates against the original's assembly.

  Measured (hosted): tier-1 JXL jobs 5.7–11.8 min (CI
  [44230179272](https://github.com/sebastian-software/ferrisma/actions/runs/44230179272),
  before 21 and 36 min). Nightly JXL
  ([44239581174](https://github.com/sebastian-software/ferrisma/actions/runs/44239581174)):
  test shards 24–51 min, audits 15–43 min, except the Linux public-decoder
  audit at 53–78 min over three runs (its replay script alone takes 21–37
  min; splitting it is open). Deep JXL
  ([44239585109](https://github.com/sebastian-software/ferrisma/actions/runs/44239585109)):
  at most 69.8 min per job. JPEG macOS oracle 30.0–35.7 min per shard
  (before 107; [44195926506](https://github.com/sebastian-software/ferrisma/actions/runs/44195926506));
  WebP at most 44.8 min per shard (before 163 Linux, 218 macOS;
  [44195922283](https://github.com/sebastian-software/ferrisma/actions/runs/44195922283));
  dav1d NEON 987/987 at `neon` and scalar
  ([44171995555](https://github.com/sebastian-software/ferrisma/actions/runs/44171995555)).
  Not met: the ≤ 3 h nightly wall time. Linux jobs finished within 1 h 49
  min, but macOS jobs queued up to 3.5 h for runners shared with the
  organization's other runs, so the JXL run took about 4 h and the WebP
  family 5 h. A hosted deep run is pending until `deep.yml` is on `main`.
- 2026-12-03 — Issue #130: AVIF joins the deep tier. Its deep check is the
  complete Linux libaom compile run of `avif-aom-translate-linux.yml`
  (independent C oracles in two parallel jobs, the allocation and
  worker-creation fault sweeps, the named ABI layouts), called with
  `mode: compile` from `nightly-family.yml`. Its jobs took 95, 89 and 46
  min in run 45056762022, over the nightly budget, so it moves to the deep
  tier rather than the nightly that libavif-rs ADR 0059 named; see that
  ADR's amendment of this date. The remaining AOM original-consumer and
  recovery workflows stay manual.
- 2026-12-08 — Owner decision (lean hosted macOS diff + JXL deep Linux OOM fix,
  issues #360–#365):
  - **JXL deep Linux OOM and sharding:** After the 77 encoder runner-gate tests
    (`RUNNER_GATE_TESTS`) joined `DEEP_TESTS` (PR #346), all five `ubuntu-latest`
    deep shards failed in scheduled deep run
    [47672832382](https://github.com/sebastian-software/ferrisma/actions/runs/47672832382)
    with Linux runner shutdown/OOM (`exit 143` / unreadable logs; `sanitized 1/3`
    ran 299 min before dying), while all ten `macos-latest` shards passed.
    `compare_with_runners` (`codecs/libjxl-rs/tests/parity/encoder_public.rs`)
    now runs one history at a time instead of buffering all histories × 8
    runners at once; `codecs/libjxl-rs/tools/check.py` runs `RUNNER_GATE_TESTS`
    with `--test-threads=1` (each test already runs C++ and Rust concurrently
    with up to 8 worker threads) and non-runner deep tests with
    `--test-threads=2`, deals `public_encoder_lossless_gate_sizes_match_original`
    and `public_encoder_lossless_gate_2049_matches_original` in `HEAVY_TESTS`,
    and increases Linux deep shards to 4 ordinary and 8 sanitized.
  - **Lean hosted macOS validation across all four codec families:** Scheduled
    GitHub-hosted macOS jobs had grown to 958 min/day in nightly run
    [47735406749](https://github.com/sebastian-software/ferrisma/actions/runs/47735406749)
    and ~2,280 min/week in deep run
    [47672832382](https://github.com/sebastian-software/ferrisma/actions/runs/47672832382)
    (~150 h/week total), mostly duplicating platform-independent scalar and C++
    sanitized oracles that already run on Linux. By owner decision on
    2026-12-08, hosted CI separates AArch64/NEON architecture parity
    (`ubuntu-24.04-arm`) from the macOS OS/toolchain diff (Apple Clang/`libc++`,
    Darwin ABI, pthreads, linking), matching ADR-0041's local-first release
    proof on Apple Silicon:
    - **JXL:** `ubuntu-latest` keeps 100% of the scalar, sanitized, and audit
      matrices across nightly and deep. `ubuntu-24.04-arm` and `macos-latest`
      each run the NEON SIMD parity tiers (`simd-nightly` daily, `simd-deep`
      weekly); `macos-latest` keeps `static` (including x86-64 O9 cross
      codegen). The full macOS scalar/sanitized/audit matrices (former D4)
      remain available via `jxl-check.yml`'s `macos_full: true` input for
      pre-RC dispatches.
    - **JPEG:** The partitioned ARM64 release + `asan-ubsan` scalar oracles
      move from `macos-latest` to `ubuntu-24.04-arm` (2 partitions);
      `macos-latest` keeps `checks` and `simd` (NEON + scalar + T.83 against
      Apple Clang).
    - **WebP:** The ARM64 C oracle suite (`release`, `asan-ubsan`,
      `release-simd`, `debug`) moves from `macos-latest` to `ubuntu-24.04-arm`;
      `macos-latest` keeps `checks` (NEON + `--no-simd` Rust builds and tests).
    - **AVIF:** Daily `avif-root.yml` (`tier: nightly`) runs the full Linux
      matrix plus `default` development and production builds on `macos-26`;
      Linux optional-engine AddressSanitizer parity (`linux-asan-deep`:
      `libgav1-rav1e-svt-libyuv`, `mini-extended-pixi-libgav1-rav1e-svt-libyuv`
      in Release, issue #162 / libavif-rs ADRs 0052 and 0053), the extra macOS
      feature variants (`mini`, `extended-pixi`, `mini-extended-pixi`), and
      macOS root AddressSanitizer parity (`macos-asan-deep`: `default`, `mini`,
      `extended-pixi`, `mini-extended-pixi` in Release, issue #160 / libavif-rs
      ADR 0052) run in weekly `deep` (`avif-root-deep` in `nightly-family.yml`,
      and on manual `tier: all` dispatches). `dav1d` NEON, `sharpyuv`, and AOM
      macOS goldens (plus `release` and `checked` Neon kernel tests in the same
      `macos-26` job, issue #130) stay daily.
- 2026-12-11 — Issue #504: Integrate the five weekly codec sanitizer, fuzz,
  golden, and bitstream-compliance workflows into tier 3 (`deep.yml` →
  `nightly.yml` with `tier: deep` → `nightly-family.yml`):
  - **Tier placement and schedule consolidation:** `.github/workflows/jxl-sanitizers.yml`
    (JXL Rust ASan/LSan/TSan/UBSan, Miri, cross-target C ABI compilation matrix,
    and direct `jxl_decode` libFuzzer smoke in `mode: full`),
    `.github/workflows/avif-sanitizers.yml` (AVIF TSan/LSan/UBSan plus
    `linux-msan-deep` MSan and VMAF instrumentation plan in `mode: full`),
    `.github/workflows/avif-fuzztest.yml` (upstream libavif Google FuzzTest
    suite in `mode: unit`, `profile: release`),
    `.github/workflows/avif-mp4box-golden.yml` (upstream MP4Box golden box-dump
    suite in `profile: release`), and
    `.github/workflows/avif-compliance-warden.yml` (upstream ComplianceWarden
    bitstream-conformance suite in `profile: release` with upstream GTest
    enabled) now expose `workflow_call` and are called from
    `.github/workflows/nightly-family.yml` when `tier == 'deep'` under the `jxl`
    and `avif` families. Their five standalone Sunday crons (`30 6 * * 0`,
    `30 5 * * 0`, `0 4 * * 0`, `30 4 * * 0`, `0 5 * * 0`) are removed so
    `deep.yml` (`17 7 * * 0`) drives them once per week and before every release
    candidate; `workflow_dispatch` remains available on each workflow for
    targeted runs.
  - **D5 reporting and release-gate coverage:** Calling all five workflows
    through `nightly-family.yml` and requiring each in `nightly-family.yml`'s
    `gate` ensures that `nightly.yml`'s `report` job
    (`scripts/ci/report_failed_jobs.py --tier Deep --strip-prefix 'deep / '`)
    opens or updates one `Deep: <job> failed` issue per failed job on scheduled
    runs, and that `scripts/release/verify-release-validation.mjs` (which
    requires `deep / families (jxl) / gate` and `deep / families (avif) / gate`
    to succeed) blocks releases whenever any of the five fails or is skipped.
  - **PR path filters:** `jxl-sanitizers.yml` already triggered on
    `codecs/libjxl-rs/**` and `fuzz/**` in `smoke` mode. The four AVIF
    workflows previously matched only runner scripts, test harnesses, and CMake
    overlays, skipping port-source PRs. Their `pull_request.paths` filters now
    also cover `codecs/libavif-rs/Cargo.toml`, `codecs/libavif-rs/build.rs`,
    `codecs/libavif-rs/src/**`, `codecs/libavif-rs/crates/{aom,dav1d,dav1d-kernels,sharpyuv}/**`,
    and `crates/libsharpyuv-core/**` (plus `codecs/libavif-rs/tests/safe_api.rs`
    and `codecs/libavif-rs/tests/aom_feature_configs.rs` for
    `avif-sanitizers.yml`). On PRs, `jxl-sanitizers.yml` and
    `avif-sanitizers.yml` stay in bounded `smoke` mode, and
    `avif-sanitizers.yml`'s `linux-msan-deep` job remains deep/dispatch-only
    because `-Zbuild-std` MSan exceeds ordinary PR budgets.
- 2026-12-16 — Owner decision on D5 failure reporting (`scripts/ci/report_failed_jobs.py`):
  add automatic recovery closing and duplicate suppression so the tracker stays
  actionable without manual cleanup:
  - **Auto-close on recovery:** When any non-ignored job ends with
    `conclusion == "success"` in the same tier (`Nightly` or `Deep`) and has
    no failing sibling under the same title, the reporter posts a short
    recovery comment naming the passing job, run, and commit, and closes all
    matching open `<Tier>: <job> failed` issues as `completed`. Skipped or
    unexecuted jobs never close open issues.
  - **Duplicate suppression:** Every failure body/comment carries a
    deterministic HTML fingerprint (`sha` and normalized failure signature over
    conclusion, failing test names, or PID/address-normalized error context).
    If an open issue's latest recorded signature already matches (or, for
    legacy issues without a marker, the same commit was already reported), the
    reporter skips posting a redundant comment; a changed failure signature
    still posts an update. If multiple open issues share the exact same title,
    the oldest stays canonical and duplicates are closed as `not planned`.
- 2026-12-18 — Recorded in Decision that Ferrisma validates its pinned workspace crate combination and three-tier CI matrix rather than upstream `libavif`'s C dependency-version grid or CMake matrix (`#151`, `#153` closed `wontfix`; platform expansion follows `#627`, `#158`, `#159`).
- 2026-12-20 — Increased Linux JXL sanitized deep sharding from 8 to 16 shards (`codecs/libjxl-rs/tools/check.py`, `max-parallel: 16` in `.github/workflows/jxl-check.yml`) after `deep.yml` run [50539659614](https://github.com/sebastian-software/ferrisma/actions/runs/50539659614) observed sanitized deep shards `3/8` (320 min), `4/8` (321 min), and `7/8` (325 min) approaching the 330-minute timeout and shard `6/8` timing out at 330 min on its 10th of 11 runner-gate tests.
- 2026-12-24 — `avif-root.yml` runs one configuration, because the optional features of `ferrisma-libavif` are removed ([libavif-rs ADR 0007](../../codecs/libavif-rs/docs/adr/0007-optional-codec-boundaries.md)): daily Release and Debug parity on Linux and `macos-26` plus Linux AddressSanitizer parity, weekly macOS AddressSanitizer parity. `linux-asan-deep` only tested removed engines. `macos-production-nightly` repeated the Release half of `macos-nightly` and is gone too.
- 2026-12-26 — libavif has no C interface any more ([libavif-rs ADR 0059](../../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)), so the runs that linked C and C++ programs with it are gone: `avif-root.yml` (nightly parity and ASan, weekly macOS ASan), `avif-fuzztest.yml`, `avif-mp4box-golden.yml`, and `avif-compliance-warden.yml`. The nightly job `oracle` in `nightly-avif.yml` replaces them with random comparisons with the original on Linux x86-64, Linux ARM64, and `macos-26`, once normally and once under AddressSanitizer; ordinary pull requests run the same tests with fewer cases. `avif-deep` and `avif-sanitizers` stay in the deep tier.
- 2026-12-27 — The nightly job `oracle` also compares `ferrisma-dav1d` with the original dav1d, and `avif-dav1d.yml` runs these comparisons against the original's assembly and with the port's portable build. They need no C program that calls the port, so they can replace the ones that do ([libavif-rs ADR 0059](../../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)). Until then both run.
- 2026-12-27 — The C interface of dav1d is removed, so the runs that linked C programs with the port are gone from `avif-dav1d.yml`: the original's test programs, layouts, API and linkage checks, whole images against the assembly, and the fault fuzzer with its job `linux-fault-asan`. The comparisons of the job `oracle` replace them, and failing memory and threads are tested in its AddressSanitizer run on all three targets instead of only on Linux x86-64 ([libavif-rs ADR 0059](../../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)).
- 2026-12-29 — The PR and nightly `oracle` runs also build the original portable C `libaom` and compare `ferrisma-libaom` directly against it (scalar vs scalar by default, or SIMD vs SIMD via `ORACLE_AOM`), and link the original `libavif` in `oracle` against original C `libaom` instead of `ferrisma-libaom` ([libavif-rs ADR 0059](../../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md), #743). Until libaom's C interface is removed, its existing C programs and golden/SIMD checks stay alongside `oracle`.
