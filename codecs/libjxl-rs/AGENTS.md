# Working in libjxl-rs

- Use US English for code, documentation, ADRs, comments, and commit messages.
- Use Conventional Commits, for example `feat(bitstream): port the bit reader`.
- Create unsigned commits with `git commit --no-gpg-sign`.
- Phase one is a mechanical, behavior-preserving port of the pinned libjxl
  source. Preserve algorithms, field order, constants, numeric widths, and
  existing optimizations. Do not combine translation with redesign or tuning.
- Read [the porting contract](docs/PORTING.md) and the accepted
  [living ADRs](docs/adr/README.md) before changing a ported boundary. Update the
  relevant ADR in place when its decision changes, including its update date.
- Keep `upstream/libjxl` and its dependencies unmodified. Its Git submodule
  commit is the reference revision. Do not advance it during a porting batch.
- Identify the source file and any language-required deviations in each ported
  module. Preserve upstream copyright notices, LICENSE, and PATENTS.
- Do not add stubs, fallbacks to C++, skipped parity cases, changed expected
  outputs, or blanket warning suppressions to make checks pass.
- Keep C++ in the explicit test oracle. Ordinary Rust builds must not compile
  or link C/C++ code. Every unsafe operation needs a local safety argument.
- Run `python3 tools/check.py` before committing implementation changes. See
  [CONTRIBUTING.md](CONTRIBUTING.md) for focused checks and prerequisites.
- Keep no planning or status document in the repository. Open work lives in
  GitHub issues, decisions in the ADRs, evidence in the pull request, and what
  a unit translates or leaves out in its module doc comment. Passing a slice's
  tests is not evidence that an image codec or the entire library has been
  ported.
- Do not publish crates, push commits, or create remote repositories unless
  explicitly requested.

## Monorepo placement

[Root ADR-0026](../../docs/adr/0026-codecs-in-one-repository-and-workspace.md) supersedes repository-local workspace, toolchain, and workflow placement. Use the root lockfile and shared verification entry point. Original porting, provenance, numeric, and oracle contracts still apply; changes may span codec and engine directories in one review.
