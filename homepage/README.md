# Ferrisma homepage

The Ardo site takes its header, footer, search, documentation layout, and
Ferrisma identity assets from the Ferramenta family's Monografie package, pinned
in `package.json` to a commit of Ferramenta's `main` that carries the Foundry
Edition (`ddf9da4e56e718fcb0f444c401c884c2b6c1d56d`). The root README frame keeps
its own pin in `mdtheme.yaml`. The
original render recipes and their provenance remain in [artwork/](artwork/README.md).

From `homepage/`, run `pnpm install --frozen-lockfile`, then `pnpm dev`.
`pnpm test` checks the Markdown link and anchor translation, the recorded recipe
runs and the recorded diagnostics. `pnpm typecheck` and `pnpm build` synchronize
the guide pages from the root Markdown documentation and highlight the homepage's
Rust samples before checking or building. The generated routes must
not be edited by hand. The site uses the root base path `/` and the canonical
URL `https://ferrisma.dev`. Pages end with a slash (`trailingSlash: true`), the
spelling GitHub Pages serves a folder's `index.html` under; `path()` in
`app/ferrisma.ts` writes internal links the same way. `pnpm preview` serves the
built site at `/`.

The Homepage workflow checks the generated root README, checks types, tests
link translation, builds every route, and uploads the static site as a GitHub Pages artifact on every run. A
push to `main`, or a manual run started from `main`, then deploys it to GitHub
Pages; pull requests and other branches stop after the build. Only the deploy
job holds `pages: write` and `id-token: write`, in the `github-pages`
environment. An Actions deployment ignores `public/CNAME`: the custom domain
`ferrisma.dev` must be set in the repository's Pages settings, and the deploy job
fails before publishing if Pages does not serve the repository at that domain's
root.

The site describes an experimental project. Keep codec-port capabilities
separate from the engine's implemented adapters, and source performance claims
to reproducible evidence.

The homepage (`app/routes/home.tsx`) wears the family's dark Foundry Edition
(`homeTheme` in `app/root.tsx`); the explainers and the guides stay on light
Monografie. Its interactive parts are in `app/home/`. Its facts (the ports, their
originals and pinned versions, the speed figures) live in `app/ferrisma.ts`, each
with the repository document it comes from; update the document first, then that
file. The displayed version comes from `.release-please-manifest.json`. The
drawings of the explainers are inline SVG components in `app/drawings/`, in a wide
and a narrow layout. The per-port gate state is generated from the table "Where each port
stands" in `docs/quality-gate.md` (`scripts/gate-state.ts`, run with the docs
sync); `/how-a-port-is-made` explains the making of one port. `DESIGN-NOTES.md` records the page's arc, the copy decisions, and the details of the shared shell. Current
component status remains owned by `docs/status.md`. Guides are derived from
canonical Markdown, including the quality gate guide, the supported matrix,
the color contract, codec development and the M1 acceptance register.

## Recorded results

Nothing on the homepage is computed in the browser. After a release, renew both
records with the published version and review the pictures:

- [recipe/](recipe/README.md) writes `public/recipe/` and `app/recipe-runs.json`.
- `scripts/build-foundry-specimens.py` writes `public/specimens/` and
  `app/diagnostics.json` from real CLI runs:

  ```sh
  cargo install --locked --version '=0.4.0' --features cli --root /tmp/ferrisma ferrisma
  python3 -I scripts/build-foundry-specimens.py /tmp/ferrisma/bin/ferrisma
  ```

The install commands name Cargo features because release 0.4.0 has no default
formats. Shorten them only when a published release changes that.
