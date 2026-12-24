# Release automation with Release Please (decision D10)

Status: **active (configuration A, shared version, activated 2026-12-08).**
The active configuration lives at [`release-please-config.json`](../release-please-config.json),
[`.release-please-manifest.json`](../.release-please-manifest.json),
[`.github/workflows/publish.yml`](../.github/workflows/publish.yml), and
[`.github/workflows/conventional-commits.yml`](../.github/workflows/conventional-commits.yml).
The release helper, verification, test, and rehearsal scripts live under
[`scripts/release/`](../scripts/release/). Configuration B remains documented
below only as a historical alternative that would require a workspace change.

Related: [publishing](publishing.md) (the crates.io chain, order, and manual
procedure, #137), [ADR-0040](adr/0040-stable-public-contract-and-compatibility-policy.md)
(SemVer and compatibility policy), [ADR-0026](adr/0026-codecs-in-one-repository-and-workspace.md)
(one workspace), [`publishing/ferrisma`](../publishing/ferrisma/README.md)
(the 0.0.0 placeholders).

## The organization blueprint

Read on 2026-11-13 with read-only GitHub API calls.

| Convention | What the organization does | Source |
| --- | --- | --- |
| Tool and trigger | Release Please runs on every push to `main` as the first job of one `publish.yml`; it keeps one release pull request open. **Merging that pull request publishes**: it writes the version commit, creates the tag and the GitHub release, and the publish jobs run from that commit. `workflow_dispatch` only retries an existing tag. | ferromark `docs/arch/ADR-0020-standards-release-blueprint.md`, `.github/workflows/publish.yml`; ferrugo and ferriki `.github/workflows/publish.yml`; ferromark `docs/releasing.md` |
| Release type | `release-type: rust`. Versions are concrete in every `Cargo.toml`; `version.workspace = true` is not used because the Rust updater cannot replace it. The `simple` strategy with a version file is only for workspaces that inherit one version. | ferromark ADR-0020 ("One root package"); project-infra v0.3.0 `skills/project-infra/references/ci-and-releases.md` |
| Workspace shapes | One root package with one component (ferromark, ferriki), or `cargo-workspace` plus `linked-versions` with one component per crate (ferrugo: ten crates on one version, `separate-pull-requests: false`, `updateAllPackages: true`). | ferromark and ferriki `release-please-config.json` / `.release-please-config.json`; ferrugo `.release-please-config.json`, `.release-please-manifest.json`, `docs/packaging.md` |
| Tag format | `include-component-in-tag` decides `<component>-v<version>` or `v<version>`. Guidance: use a component tag whenever the repository can ever hold a second versioned artifact. ferromark and ferriki use `v<version>` for historical continuity; ferrugo produces `<crate>-v<version>` per crate. | project-infra `ci-and-releases.md` ("Configure Release Please"); ferrugo tags |
| Changelog | Release Please writes it. One `CHANGELOG.md` per component (root for a single component, one per crate in ferrugo). Curated narrative goes above the generated entry in a separate `docs:` commit. | ferromark `docs/releasing.md`; ferrugo `crates/*/CHANGELOG.md`; project-infra `ci-and-releases.md` |
| Pre-1.0 versions | `bump-minor-pre-major: true` "keeps a breaking change from declaring 1.0"; `bump-patch-for-minor-pre-major` optionally keeps a feature a patch. ferriki used `bump-minor-pre-major` through 0.x. ferrugo does not set it. | project-infra `ci-and-releases.md`; ferriki `.release-please-config.json` |
| Deliberate versions | A `Release-As: X.Y.Z` commit footer forces a version for one release (first release, leaving a candidate series, a stable 1.0). Never a permanent forced version in configuration. Candidate series use `versioning: prerelease`, `prerelease-type: rc`, `prerelease: true`, removed again with the stable `Release-As`. | ferromark `docs/arch/ADR-0016-coordinated-workspace-releases.md`, ADR-0020 amendment 2026-09-18, `docs/releasing.md` |
| GitHub prerelease flag | Release Please marks a GitHub release as prerelease only when `prerelease: true` **and** the version has a prerelease part or major 0 (`release-please` 17.6.0 `src/manifest.ts`). ferrugo's 0.x releases are therefore ordinary releases. | release-please v17.6.0 `src/manifest.ts`; ferrugo releases |
| Action pin | `googleapis/release-please-action@0dfd8538845b8e92600d271a895a5372865d4062 # v5` in ferromark and ferriki. That SHA is the annotated `v5` **tag object**; it peels to commit `45996ed1f6d02564a971a2fa1b5860e934307cf7` (v5.0.0), which locks `release-please` 17.6.0. project-infra asks for the peeled commit (`git ls-remote … 'refs/tags/<tag>^{}'`). ferrugo still uses the floating `@v5`. | ferromark, ferriki `publish.yml`; release-please-action `package-lock.json` at v5.0.0; project-infra `ci-and-releases.md` |
| Release pull request token | `token: ${{ secrets.RELEASE_PLEASE_TOKEN \|\| secrets.GITHUB_TOKEN }}`: a pull request opened with `GITHUB_TOKEN` starts no workflow runs, so it would show no CI checks. | ferromark ADR-0016 amendment, `publish.yml`; project-infra `assets/ci/release-please/release.yml` |
| crates.io authentication | **Trusted Publishing** (OIDC, `permissions: id-token: write`) through `sebastian-software/project-infra/.github/actions/publish-crates@c97d8db475ce5abb7e7ab7b0ac22e249346b9fab # v0.3.0`, which wraps `rust-lang/crates-io-auth-action`. A first-ever publish of a crate cannot use it; pass a `token` input for that release only, enable Trusted Publishing per crate, then remove the token. ferrugo uses `rust-lang/crates-io-auth-action@v1` directly with a local script. | project-infra `.github/actions/publish-crates/action.yml`, `ci-and-releases.md`; ferromark, ferriki, ferrugo `publish.yml` |
| Publish order and retries | The shared action takes an ordered list (leaves first), skips versions already in the sparse index, retries once, and waits for index propagation, so a re-run is idempotent. | project-infra `publish-crates/action.yml`; ferrugo `scripts/publish_crates.sh` |
| Rehearsal | ferromark runs the pinned `release-please` 17.6.0 `Manifest`, strategies and updaters against its own files and a synthetic commit history, with no GitHub client and no publishing method, including negative cases (inherited member version, path dependency without version). A second step writes the candidate files and runs `cargo metadata --locked` on them, and a third builds the real `.crate` and a consumer against it. Changing the action pin requires repeating the rehearsal. | ferromark ADR-0016 (contract), ADR-0020 "Validation", `scripts/test-release-rehearsal.mjs`, `scripts/lib/release-rehearsal.mjs` |
| Org-wide rules | Pin every action to a full commit SHA with a version comment; job timeouts; read-only default permissions; serialize publication (`cancel-in-progress: false`); validate Conventional Commit subjects (every subject in a repository that does not squash); keep every file that carries a version in the strategy or `extra-files`, including secondary lockfiles; check out the release tag, never `main`, in publish jobs; an optional committed "publication hold" (`minimumMajor`, `publicationEnabled`, `reason`) blocks release pull requests and publication while set. | project-infra `ci-and-releases.md` |

## How the blueprint maps onto Ferrisma

Ferrisma differs from the blueprint repositories in four ways that matter:

1. **The workspace root is also the engine package** (`ferrisma`), and it
   lists `"."` in `members`. ferromark has the same root-package shape but
   does not list `"."`; ferrugo has a virtual root.
2. **Fifteen packages ship** in the order in
   [the bootstrap script](../scripts/publish-initial-crates.py). Three members
   stay internal (`ferrisma-xtask`, `ferrisma-unsafe-ratchet` and
   `ferrisma-avif-adapter`).
3. **Several first-party dependencies were renamed** when these drafts were
   written: `webp = { package = "libwebp-rs" }` and
   `jxl = { package = "libjxl-rs" }` in the engine, `jxl = { package =
   "libjxl-rs" }` in both JPEG XL bridges, and `sharpyuv`/`dav1d`/`aom` in
   `libavif-rs`. Release Please matches dependencies by key, not by
   `package` (see [known limits](#known-limits-measured)). Since `86f9e0df`
   (2026-11-13, #248) every manifest keys them by package name; no
   `package =` entry is left, and the rehearsal of 2026-11-14 is clean for
   both configurations against those manifests.
4. **The AVIF packages needed the pinned nightly** (ADR-0026) when this was
   written. Since 2026-11-15 they build on stable Rust 1.99, the engine's
   minimum ([ADR-0040](adr/0040-stable-public-contract-and-compatibility-policy.md)
   amendment); the publish job may use `stable` (1.99 or later) or
   `rust-toolchain.toml`.

Existing version state (2026-11-13): every member is `0.1.0` except
`ferrisma-avif-read`, `ferrisma-avif-write`, and `ferrisma-libavif` (`0.0.0`).
Every package is `publish = false`. First-party requirements are **caret**
requirements (`version = "0.1.0"`, and `"0.0.0"` for the two AVIF bridges,
which under Cargo's 0.0.x rule is effectively exact). There was **no** `=` pin
between first-party crates until 2026-11-16; since then `ferrisma` requires
its kernels and its four bridges exactly (see "Pins" under configuration A). The external exact pins `libc = "=0.2.191"`
(four AVIF packages) and `c2rust-bitfields = "=0.3.0"` (`libavif-aom`,
`libavif-dav1d`) became caret requirements with the same minimum on
2026-11-14 (branch `v1/release-plumbing`, #209); the ports dropped
`c2rust-bitfields` on 2026-12-24. Six secondary lockfiles carry first-party versions: `fuzz/Cargo.lock` (all
fifteen), `codecs/libjpeg-turbo-rs/fuzz/Cargo.lock`,
`codecs/libwebp-rs/fuzz/Cargo.lock`, `codecs/libjxl-rs/fuzz/Cargo.lock`,
`codecs/libavif-rs/crates/dav1d/fuzz/Cargo.lock`, and
`scripts/bench/ci-perf/jxl_decode_bench/Cargo.lock`; both drafts update them as
`toml` extra files with the jsonpath form ferriki uses.

Common settings in both drafts: `release-type: rust`, component tags
(`include-component-in-tag: true`, following project-infra because the
repository already holds several versioned artifacts), `bump-minor-pre-major:
true`, `bump-patch-for-minor-pre-major: false`, `prerelease: true` (so 0.x
GitHub releases are marked as pre-releases, matching D10's wording), and a
`bootstrap-sha` so the first changelog does not list the whole history. The
`bootstrap-sha` in the drafts is `e4038a4a`, the head of `main` when the
drafts were written (2026-11-12, 23:15 +0100); replace it with the activation
commit.

## Configuration A: one shared version (decided 2026-11-15)

Every first-party package (published or not) carries the same version, one
`CHANGELOG.md` at the root, one tag `ferrisma-v<version>`, one GitHub release.
Mechanically this is ferromark's shape: one root package with the `rust`
strategy, which already rewrites **every** workspace member to the root's
version, the members' path requirements, and `Cargo.lock`. It reaches what
ferrugo reaches with `cargo-workspace` plus `linked-versions`, without
fourteen tags and fourteen GitHub releases per release.

File: [`release-please-config.json`](../release-please-config.json) and
[`.release-please-manifest.json`](../.release-please-manifest.json) (active at
the repository root).

The active configuration tracks from the published `ferrisma-v0.2.0` release
and updates all six secondary `Cargo.lock` files (`fuzz/Cargo.lock`,
`codecs/libjpeg-turbo-rs/fuzz/Cargo.lock`,
`codecs/libjxl-rs/fuzz/Cargo.lock`, `codecs/libwebp-rs/fuzz/Cargo.lock`,
`codecs/libavif-rs/crates/dav1d/fuzz/Cargo.lock`, and
`scripts/bench/ci-perf/jxl_decode_bench/Cargo.lock`).

What A implies:

- **Pins.** All requirements move in lockstep, but a caret requirement
  still admits a later patch release: a published `ferrisma` 0.2.0 with
  `ferrisma-jxl-decoder = "0.2.0"` would resolve to a bridge 0.2.1 whose API
  changed, because the bridges are internal and follow no SemVer of their
  own (API review of 2026-11-16, section 2.2). Since 2026-11-16 `ferrisma`
  therefore requires `ferrisma-kernels`, `ferrisma-avif-read`,
  `ferrisma-avif-write`, `ferrisma-jxl-decoder` and `ferrisma-jxl-encoder`
  with `=` (working decision, delegated, revisable by the owner; ADR-0040
  problem 7). The Rust updater writes a plain version and drops the `=`
  (rehearsed: all five pins lose it on every proposed release), so
  [`.github/workflows/publish.yml`](../.github/workflows/publish.yml) runs
  [`scripts/release/preserve-exact-pins.mjs`](../scripts/release/preserve-exact-pins.mjs)
  on the release branch after Release Please and pushes the correction, as
  ferromark does with `scripts/preserve-exact-transform-pin.mjs`. The
  script refuses a pin whose version disagrees with its package instead of
  repairing it. The other first-party requirements (the ports, which have
  their own SemVer as standalone crates) stay caret.
- **Publish order.** Each new shared version publishes all 16 crates in the
  [documented order](publishing.md#packages) (`ferrisma-simd` was added after
  `0.2.0` as the first leaf crate; its `0.0.0` placeholder upload and
  crates.io Trusted Publishing setup were completed on 2026-12-17, so the full
  16-crate OIDC chain is ready for the next release). Any future crate added to
  the chain requires the same one-time initial upload and Trusted Publishing
  configuration before the first automated release that includes it. A release
  for a one-line fix therefore also versions unchanged codec crates.
- **SemVer.** A breaking change anywhere bumps everyone's minor (in 0.x),
  including ports whose API did not change. ADR-0040 problem 7
  (`ferrisma-kernels` as a public dependency) is solved by construction.
- **Changelog.** One root `CHANGELOG.md`; commit scopes (`fix(webp):`,
  `feat(jxl):`) show which component changed.

## Configuration B: engine and bridges on one version, each port its own

The engine group (`ferrisma`, `ferrisma-kernels`, the four bridges, and the
internal `ferrisma-libavif`) is one `linked-versions` group; the AVIF family
(`libavif-rs` and its `aom`, `dav1d`, `sharpyuv` crates) is a second group;
`libjpeg-turbo-rs`, `libwebp-rs`, `libjxl-rs`, and `libsharpyuv-core` are
independent components. `cargo-workspace` propagates dependency bumps. Each
component has its own `CHANGELOG.md` in its directory and its own
`<component>-v<version>` tag and GitHub release; one merged release pull request
carries all of them (`separate-pull-requests: false`).

**B requires a virtual workspace root.** With the engine package at the
repository root, the `rust` strategy for path `.` sees `[workspace].members`
and rewrites every member's version to the engine's (release-please 17.6.0
`src/strategies/rust.ts`), which collides with per-port versions. The rehearsal
reproduced it with an earlier draft that kept the engine at `.`: a fix in
`libwebp-rs` set every package to 0.1.1, left six root `Cargo.lock` entries
behind, and produced 23 findings in total. B therefore assumes the
engine moves to `crates/ferrisma` (ferrugo's layout), reversing the choice
ferromark made in its ADR-0020 for the `rust` strategy. That move is a
workspace change (shared root `Cargo.toml`, CI paths, `cargo xtask`, docs) and
needs its own decision.

Historical design sketch (removed from `publishing/release-please/` when
configuration A was finalized):

```json
{
  "$schema": "https://raw.githubusercontent.com/googleapis/release-please/main/schemas/config.json",
  "release-type": "rust",
  "include-component-in-tag": true,
  "bump-minor-pre-major": true,
  "bump-patch-for-minor-pre-major": false,
  "prerelease": true,
  "bootstrap-sha": "e4038a4a9adb4a4b92b9a9ba4c6441f58bbcbfbf",
  "separate-pull-requests": false,
  "plugins": [
    {"type": "cargo-workspace", "merge": false},
    {
      "type": "linked-versions",
      "groupName": "ferrisma",
      "components": ["ferrisma", "ferrisma-kernels", "ferrisma-avif-read", "ferrisma-avif-write", "ferrisma-jxl-decoder", "ferrisma-jxl-encoder", "ferrisma-libavif"],
      "merge": false
    },
    {
      "type": "linked-versions",
      "groupName": "libavif-rs",
      "components": ["libavif-rs", "libavif-aom", "libavif-dav1d", "libavif-sharpyuv"],
      "merge": false
    }
  ],
  "packages": {
    "crates/ferrisma": {
      "component": "ferrisma",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='ferrisma' && !@.source)].version"}
      ]
    },
    "crates/ferrisma-kernels": {
      "component": "ferrisma-kernels",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='ferrisma-kernels' && !@.source)].version"}
      ]
    },
    "crates/ferrisma-avif-read": {
      "component": "ferrisma-avif-read",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='ferrisma-avif-read' && !@.source)].version"}
      ]
    },
    "crates/ferrisma-avif-write": {
      "component": "ferrisma-avif-write",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='ferrisma-avif-write' && !@.source)].version"}
      ]
    },
    "crates/ferrisma-jxl-decoder": {
      "component": "ferrisma-jxl-decoder",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='ferrisma-jxl-decoder' && !@.source)].version"}
      ]
    },
    "crates/ferrisma-jxl-encoder": {
      "component": "ferrisma-jxl-encoder",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='ferrisma-jxl-encoder' && !@.source)].version"}
      ]
    },
    "crates/libsharpyuv-core": {
      "component": "libsharpyuv-core",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libsharpyuv-core' && !@.source)].version"}
      ]
    },
    "codecs/libjpeg-turbo-rs": {
      "component": "libjpeg-turbo-rs",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libjpeg-turbo-rs' && !@.source)].version"},
        {"type": "toml", "path": "/codecs/libjpeg-turbo-rs/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libjpeg-turbo-rs' && !@.source)].version"}
      ]
    },
    "codecs/libwebp-rs": {
      "component": "libwebp-rs",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libwebp-rs' && !@.source)].version"},
        {"type": "toml", "path": "/codecs/libwebp-rs/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libwebp-rs' && !@.source)].version"}
      ]
    },
    "codecs/libjxl-rs": {
      "component": "libjxl-rs",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libjxl-rs' && !@.source)].version"}
      ]
    },
    "codecs/libavif-rs": {
      "component": "libavif-rs",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libavif-rs' && !@.source)].version"}
      ]
    },
    "codecs/libavif-rs/crates/aom": {
      "component": "libavif-aom",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libavif-aom' && !@.source)].version"}
      ]
    },
    "codecs/libavif-rs/crates/dav1d": {
      "component": "libavif-dav1d",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libavif-dav1d' && !@.source)].version"}
      ]
    },
    "codecs/libavif-rs/crates/sharpyuv": {
      "component": "libavif-sharpyuv",
      "extra-files": [
        {"type": "toml", "path": "/fuzz/Cargo.lock", "jsonpath": "$.package[?(@.name.value=='libavif-sharpyuv' && !@.source)].version"}
      ]
    },
    "crates/ferrisma-libavif": {"component": "ferrisma-libavif", "skip-github-release": true, "skip-changelog": true}
  }
}
```

Manifest sketch:

```json
{
  "crates/ferrisma": "0.0.0",
  "crates/ferrisma-kernels": "0.0.0",
  "crates/ferrisma-avif-read": "0.0.0",
  "crates/ferrisma-avif-write": "0.0.0",
  "crates/ferrisma-jxl-decoder": "0.0.0",
  "crates/ferrisma-jxl-encoder": "0.0.0",
  "crates/libsharpyuv-core": "0.0.0",
  "codecs/libjpeg-turbo-rs": "0.0.0",
  "codecs/libwebp-rs": "0.0.0",
  "codecs/libjxl-rs": "0.0.0",
  "codecs/libavif-rs": "0.0.0",
  "codecs/libavif-rs/crates/aom": "0.0.0",
  "codecs/libavif-rs/crates/dav1d": "0.0.0",
  "codecs/libavif-rs/crates/sharpyuv": "0.0.0",
  "crates/ferrisma-libavif": "0.0.0"
}
```

`ferrisma-libavif` is internal but depends on the engine, so `cargo-workspace`
would bump it on its own (the rehearsal showed `0.0.1`, `0.0.2`); listing it
in the engine group with `skip-github-release` and `skip-changelog` keeps it on
the engine version without a tag or release. `ferrisma-xtask` and
`ferrisma-unsafe-ratchet` have no first-party dependency and are never
touched in B.

What B implies:

- **Pins.** Requirements differ per component, and `cargo-workspace` rewrites
  each dependent's requirement and gives it a dependency-only patch release.
  Under 0.x, a minor bump of a port (0.1 → 0.2) is breaking for its dependents,
  and the plugin answers it with a patch release of the dependent (rehearsal:
  `libjxl-rs` 0.2.0, `ferrisma` 0.1.1). That is correct only because codec
  types never appear in `ferrisma`'s public signatures (ADR-0040 decision 5);
  `ferrisma-kernels` is public and stays in the engine group. Exact `=` pins
  would again need a post-step.
- **Publish order.** Unchanged (dependency order from
  [publishing](publishing.md)); the shared action skips every version already
  on crates.io, so the same fourteen-name list publishes only what the release
  changed.
- **Linked groups are commit-linked, not dependency-linked.** In the rehearsal,
  a `libwebp-rs` fix produced `ferrisma` 0.1.1 and `ferrisma-avif-read` 0.1.1
  but left `ferrisma-kernels` and the JPEG XL bridges at 0.1.0, and moved
  `libavif-rs` and `libavif-sharpyuv` to 0.1.1 while `libavif-aom` and
  `libavif-dav1d` stayed at 0.1.0. `linked-versions` aligns versions from the
  commit history; bumps that `cargo-workspace` adds for dependents are not
  propagated to the rest of the group (plugin order does not change this). The
  requirements stay consistent, but "one engine version" holds only for
  releases with an engine commit. ferrugo avoids this with
  `updateAllPackages: true`, which would also bump every port and defeat B.
- **Dev-dependencies count.** The plugin's dependency graph includes
  dev-dependencies: `libavif-sharpyuv` has a dev-dependency on `libwebp-rs`,
  so a WebP fix releases half of the AVIF family.
- **Changelogs.** One per component, in each package directory (ferrugo
  style); the engine group's dependency-only releases get "workspace
  dependencies were updated" entries.

## Known limits (measured)

Measured with the offline rehearsal below, release-please 17.6.0 (the version
release-please-action v5.0.0 locks), on 2026-11-13. "Findings" are first-party
requirements, package versions, or lockfile entries that disagree after a
proposed release.

| Limit | Evidence | Consequence |
| --- | --- | --- |
| The Rust updater (`CargoToml`) and the `cargo-workspace` graph match path dependencies by their **key**, not by `package = …`. | The manifests before `86f9e0df`: A 24 findings, B 6 findings, all on the eight renamed entries (`webp`, `jxl`×4, `sharpyuv`, `dav1d`, `aom`). The first release looked clean only because everything is already 0.1.0. | Key those dependencies by package name: done on `main` in `86f9e0df` (#248). Re-rehearsed on 2026-11-14 against the committed manifests (`776747fd` plus the packaging metadata of branch `v1/release-plumbing`): A and B 0 findings, exit 0; `--key-by-package` is now a no-op and gives the same result. The library target names (`webp`, `jxl`, `sharpyuv`, `dav1d`, `aom`) stayed, so no Rust source changed; `dep:webp`/`dep:jxl` in the engine's features became `dep:libwebp-rs`/`dep:libjxl-rs`. Before that, applied temporarily on 2026-11-13: `cargo metadata --offline --locked` passed and `cargo check --offline --locked -p ferrisma --no-default-features --features webp-read,webp-write,jpeg-xl-write,jpeg-xl-own-read` passed (AArch64; the AVIF crates were not built). With it, both configurations rehearse with 0 findings. |
| A path dependency without `version` is skipped. | release-please `src/updaters/rust/cargo-toml.ts`; ferromark rehearsal negative case. | Affects only `ferrisma-libavif → ferrisma` and dev-only `libavif-sharpyuv → libwebp-rs`, neither published. Every published requirement already has a `version`. |
| `version.workspace = true` cannot be updated. | ferromark ADR-0020; its rehearsal negative case. | Not used in Ferrisma; keep it that way. |
| A root package that is also a workspace root makes the `rust` strategy rewrite every member. | release-please `src/strategies/rust.ts`; B on today's layout. | Fine for A (that is A's mechanism). B needs a virtual root. |
| `"."` in `[workspace].members` | Rehearsal warning "member . declared but did not find Cargo.toml"; no effect on the result. | Harmless in the rehearsal; not verified against the GitHub API. Removing `"."` from `members` (Cargo includes the root package anyway) would make it moot. |
| `=` requirements are rewritten without `=`. | ferromark `docs/releasing.md`, `scripts/preserve-exact-transform-pin.mjs`; rehearsal of 2026-11-16 (`--without-post-step`: 20 findings per configuration, the five engine pins in each of the four proposals). | The engine's five exact pins (since 2026-11-16) are restored by `preserve-exact-pins.mjs`, run by the publish draft on the release branch and by the rehearsal on every proposal; the rehearsal fails on a pin without `=`. |
| Secondary lockfiles are not part of the strategy. | Three lockfiles carry first-party versions (see above). | Covered by `toml` extra files in both drafts; the rehearsal checks them. |
| Linked groups and dependency-only bumps (B). | See configuration B. | Accept, or move to A. |

## Pre-1.0 versions and the reserved 1.0

- **Starting version.** The offline rehearsal covers a synthetic first
  release with `Release-As: 0.1.0`. The real 0.1.0 crates are already
  published. The active configuration starts at the `ferrisma-v0.1.0` tag
  and manifest version 0.1.0.
- **0.x cycle.** `fix:` → 0.1.1, `feat:` → 0.2.0, breaking (`!` or
  `BREAKING CHANGE:`) → 0.2.0, never 1.0.0. Rehearsed; the negative control
  confirms that without `bump-minor-pre-major` a breaking change proposes
  1.0.0. If the owner prefers features as patches while the API moves, set
  `bump-patch-for-minor-pre-major: true` (ferriki did not).
- **1.0.0** comes only from an explicit `Release-As: 1.0.0` footer on the
  commit that completes the quality gate (D4–D6, D8). Nothing in the
  configuration can propose it on its own. Ferrisma does not use a manual
  publication hold file (`minimumMajor` / `publicationEnabled` JSON); instead,
  [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) and
  [`.github/workflows/publish.yml`](../.github/workflows/publish.yml) enforce
  the Nightly and Deep validation gate automatically (see below).
- **Release candidates** are not needed for 0.x. If wanted before 1.0, use the
  ferromark recipe: `versioning: prerelease`, `prerelease-type: rc`,
  `prerelease: true` for the series, started with `Release-As: 1.0.0-rc.1` and
  removed by the commit carrying `Release-As: 1.0.0`.
- **Changelog sections.** ADR-0040 decision 6 asks for *Breaking*, *Added*,
  *Changed*, *Output changes*, and *Toolchain*. Release Please's defaults are
  "⚠ BREAKING CHANGES", "Features", "Bug Fixes", "Performance Improvements",
  and so on. `changelog-sections` can rename and hide types, but "Output
  changes" and "Toolchain" have no Conventional Commit type; they need either
  new types (and the commit-subject check to accept them) or curated notes
  above the generated entry. Owner decision; the drafts keep the defaults.

## Publishing (`.github/workflows/publish.yml`)

[`.github/workflows/publish.yml`](../.github/workflows/publish.yml) implements
the organization blueprint for crates publication (no npm or native matrix yet):

1. `release-gate` runs first on every push to `main` (read-only permissions:
   `actions: read`, `contents: read`, `issues: read`, `pull-requests: read`)
   and invokes
   [`scripts/release/verify-release-validation.mjs`](../scripts/release/verify-release-validation.mjs)
   (`--mode push`). Ordinary pushes to `main` (no merged `autorelease: pending`
   PRs targeting `main` and `.release-please-manifest.json` unchanged) pass
   immediately so Release Please keeps updating the open release PR. When a
   release PR has been merged (or `.release-please-manifest.json` changed), the
   gate blocks before `release-please` runs unless full
   [`nightly.yml`](../.github/workflows/nightly.yml) and
   [`deep.yml`](../.github/workflows/deep.yml) runs both succeeded on the
   release commit or, for metadata-only Release Please bumps (including an
   optional `chore: preserve exact internal dependency pins` follow-up commit),
   on its pre-release `main` parent commit, with no newer failing or
   in-progress run. Any non-release file modification or partial
   `workflow_dispatch` fails closed.
2. `release-please` runs after `release-gate` succeeds on `push` to `main`
   (action pinned to the peeled v5.0.1 commit, `RELEASE_PLEASE_TOKEN` with
   `GITHUB_TOKEN` fallback) and runs
   [`scripts/release/preserve-exact-pins.mjs`](../scripts/release/preserve-exact-pins.mjs)
   whenever a release PR is created or updated (`prs_created == 'true'`).
   When Release Please creates a release, it dispatches `publish.yml` on
   the release tag and supplies the same tag as the `tag` input. Use
   `gh workflow run publish.yml --ref <tag> -f tag=<tag>` to retry.
3. `validate-release` requires the input to match the dispatched tag,
   checks out the workflow commit (`github.workflow_sha`), and runs
   [`scripts/release/verify-release-source.mjs`](../scripts/release/verify-release-source.mjs)
   to require a published GitHub release on that exact commit from `main`.
   It enforces the same
   Nightly and Deep validation gate on `source_sha`
   (`verify-release-validation.mjs --mode commit`, covering both automatic
   releases and `workflow_dispatch` retries), and verifies all 22 workspace
   manifests, the 16 publishable crates, the 5 exact internal pins, and all 8
   secondary `Cargo.lock` files at that exact commit.
4. `publish-crates` checks out `source_sha`, overrides `rust-toolchain.toml`
   with `RUSTUP_TOOLCHAIN=stable` (`dtolnay/rust-toolchain`), packages all 16
   crates up front with `cargo package --locked --no-verify --registry
   crates-io`, and publishes them in dependency order through
   `sebastian-software/project-infra/.github/actions/publish-crates` using
   crates.io Trusted Publishing (`id-token: write`) in the `crates-release`
   environment, which accepts release tags without a reviewer gate.

Pull request titles and every non-merge commit subject in a pull request are
validated by
[`.github/workflows/conventional-commits.yml`](../.github/workflows/conventional-commits.yml)
(`validateSingleCommit: true` plus
[`scripts/release/check-conventional-commits.mjs`](../scripts/release/check-conventional-commits.mjs)).
`release-please-config.json` excludes non-crate paths (`homepage`, `docs`,
`.github`, `scripts/bench`, `scripts/ci`, `experiments`) so website,
documentation, CI, benchmark, and research commits do not bump crate versions or
enter `CHANGELOG.md`; `renovate.json` likewise assigns `ci` and `chore` commit
types to GitHub Actions, `mise`, and homepage npm updates.
On `release-please--*` pull requests targeting `main`,
[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs a `release-gate`
job (`verify-release-validation.mjs --mode pr`, wired into `Checks passed`) so
a release PR visibly fails CI whenever its base `main` commit lacks passing
full Nightly and Deep runs or the branch modifies non-release files.
[`scripts/release/test-release-scripts.mjs`](../scripts/release/test-release-scripts.mjs)
runs in [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) to ensure
workspace manifests, exact pins, secondary lockfiles,
`release-please-config.json`, `.github/workflows/publish.yml`, and
`.github/workflows/ci.yml` stay in sync.

## The one exception to "push to main, no pull requests"

Ferrisma's working rule is to rebase onto `origin/main` and push directly,
without pull requests. Release Please works only through its release pull
request. Activating D10 therefore adds **one** exception: the bot's release
pull request (branch `release-please--branches--main…`, label
`autorelease: pending`). The owner reviews and merges it; merging is the
release decision. All other work keeps pushing to `main`. Two consequences:

- Every commit subject on `main` must be a valid Conventional Commit, because
  without squash merges each subject is release input; project-infra asks
  repositories that do not squash to check every non-merge subject against the
  configured types.
- Edits to the release branch by hand are overwritten on the next push to
  `main`; change the version with a `Release-As` footer instead.

## Rehearsal procedure (local, offline)

Nothing below needs GitHub or crates.io credentials.

1. Install the library pinned by the action, outside the repository:

   ```sh
   npm install --prefix "$TMPDIR/rp-17.6.0" release-please@17.6.0
   ```

2. Run the release proposals with the real Manifest, strategies, plugins, and
   updaters against the active root configuration and a synthetic history
   (patch fix, minor feature, breaking change below 1.0, plus both negative
   controls):

   ```sh
   node scripts/release/rehearse.mjs "$TMPDIR/rp-17.6.0/node_modules"
   node scripts/release/rehearse.mjs "$TMPDIR/rp-17.6.0/node_modules" --without-post-step
   ```

   Rehearsed on 2026-12-08 against `release-please` 17.6.0 from the active
   `0.2.0` manifest across all 19 workspace packages and all 6 secondary
   lockfiles: clean (exit 0), zero `"member ."` warnings, all five `=` pins
   restored after Release Please dropped them, and both negative controls
   confirmed.

3. Validate the drafts against the Release Please schema (`schemas/config.json`
   and `schemas/manifest.json` at v17.6.0 and at `main`), for example with Ajv
   8. Result on 2026-11-13: all four files valid against both; a misspelled
   key is rejected (negative control).

4. After applying a real manifest change (dependency keys, versions,
   `publish`), check the result with Cargo: `cargo metadata --offline --locked`
   and the multi-package `cargo package` dry run from
   [publishing](publishing.md).

5. Repeat steps 1–3 whenever the action pin, the release-please version, the
   workspace members, or a dependency edge changes (ferromark ADR-0016
   contract).

Not rehearsable locally: Trusted Publishing, the `autorelease:` label
lifecycle, the GitHub tag and release creation, CI on the release pull request,
and the real `cargo publish` uploads.

## Blockers before a first 0.1.0

State on 2026-11-14; the evidence is in [publishing](publishing.md#blockers-before-the-first-functional-publication).

| # | Blocker | State | Waits for | Issue |
| --- | --- | --- | --- | --- |
| 1 | The JPEG port's package name `libjpeg-turbo-rs` belonged to an unrelated crates.io crate. | **Renamed on 2026-11-20** (`tools/rename_ports.py --sub-crates`, merged at `4265cdfd`): every package now carries the `ferrisma-` prefix (names in [publishing](publishing.md#1-the-jpeg-ports-package-name-207)); both drafts, the workflow list and the jsonpaths follow, and `ferrisma-dav1d-kernels` was added to them on 2026-11-21 | Nobody | #207 |
| 2 | `libavif-aom` is 16.6 MiB compressed, above crates.io's 10 MiB limit. | Decided (owner, 2026-11-15): consolidation step (b), then measure; above about 9 MiB the owner chooses between step (c) and a limit request; no split crates | Codec: step (b) | #208 |
| 3 | AVIF packages and the dependent's build profile. | Decided (owner, 2026-11-15): option (a), `unwind` required, overflow overrides recommended | The README block with the rename; codec owners: an AOM test run with overflow checks | #209 |
| 4 | Exact `libc = "=0.2.191"` and `c2rust-bitfields = "=0.3.0"` pins. | Fixed on branch `v1/release-plumbing`: caret requirements, same minimum, lockfile unchanged | Codec owners: ABI checks against a newer `libc` | #209 |
| 5 | Renamed first-party dependency keys broke Release Please's version updates. | Fixed on `main` (`86f9e0df`); rehearsal clean for A and B on 2026-11-14 | Nobody | #248 |
| 6 | Prepare the shared version and publishable crates | The 15 crates are enabled for crates.io at 0.1.0 (configuration A) | Manual upload | #137 |
| 7 | License review gates for redistributing source crates (IJG terms, `simd_helpers` notice, independent review). Per-crate license files and `include` lists are complete (the JPEG port's since 2026-11-14). | Decided (owner, 2026-11-15): policy confirmed, documented self-review accepted for 1.0, patent-grant scope named as not assessed; `simd_helpers` left the lockfile with rav1e | Done: inventory and bundles regenerated (2026-11-21), JPEG evidence re-bound (2026-11-22) | #66, #136 |
| 8 | Configuration B only: move the engine package out of the workspace root. | Not needed: O3 chose configuration A | Nobody, unless B is chosen later | none |
| 9 | Repository and registry setup outside Git: `RELEASE_PLEASE_TOKEN`, the crates.io team as co-owner, a one-time token for the first publish, Trusted Publishing per crate, branch protection that lets the release pull request run CI. | Open | Owner | #137 |
| 10 | Release artifacts beyond crates. The CLI has `--version` since 2026-11-13; it prints the build identity only when `FERRISMA_BUILD_ID` is set at compile time, and no release workflow sets it yet (not needed for a crates-only 0.1.0). | Open, not blocking a crates-only 0.1.0 | Owner | #237, #196 |

## Decisions the owner still has to make

Items 1 and 2 were decided on 2026-11-15. Items 3 to 8 are open; they are
to be presented to the owner later in one batch, with defaults.

1. **O3: one shared version (A) or engine group plus per-port versions (B).**
   Decided by the owner on 2026-11-15: A. The recommendation had been
   (best estimate): A for the 0.x series. It matches the
   existing root-package layout, rehearses clean once the dependency keys are
   fixed, gives one tag and one changelog, and makes ADR-0040 problem 7 moot;
   its cost is re-publishing unchanged ports. Revisit B when a port gets
   outside consumers who need independent versions; switching later keeps
   `ferrisma-v<version>` tags valid because both drafts use component tags.
2. The JPEG port's new name and the `libavif-aom` size path. Decided by
   the owner on 2026-11-15 ([publishing](publishing.md), sections 1
   and 2): the `ferrisma-` prefix for all four ports (#207), and
   consolidation step (b) before anything else for the size (#208).
3. Whether to drop `"."` from `[workspace].members` (the dependency keys are
   settled by #248).
4. `bump-patch-for-minor-pre-major` (features as 0.x minors or patches), and
   whether to flag 0.x GitHub releases as prereleases (`prerelease: true`).
5. Changelog sections versus ADR-0040 decision 6.
6. Whether to add a manual publication hold file in addition to the automated
   Nightly and Deep validation gate (resolved in #487: automated validation
   gate enforces release readiness without a manual hold file).
7. The `bootstrap-sha` (activation commit) and whether to keep the action pin
   at the peeled commit (project-infra) or the tag object (ferromark, ferriki).
8. Approving the release-pull-request exception to the push-to-main rule.

## Activation after the manual 0.1.0 release

1. Complete the [0.1.0 release record and registry setup](publishing.md#finish-the-010-release-record-and-enable-future-automation),
   including the `ferrisma-v0.1.0` tag at the exact published commit.
2. Copy `config-shared-version.json` to `release-please-config.json` and
   `manifest-shared-version.json` to `.release-please-manifest.json` at the
   repository root. Set the active manifest's `"."` entry to `"0.1.0"` and
   remove the historical `bootstrap-sha`. Release Please starts from the
   existing `ferrisma-v0.1.0` tag.
3. Move `publish.workflow.yml.draft` to `.github/workflows/publish.yml`.
   Check that the first generated release PR starts from 0.1.0 and runs CI
   before merging it. Future releases authenticate through Trusted Publishing.

## Review when

The owner switches to configuration B; a package is added to or removed from the published set; a
package is renamed (#207) or split (#208); the action pin or the release-please
version changes; the organization's blueprint (project-infra) changes its
release guidance.
