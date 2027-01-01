# The Foundry edition (2026-12-23)

The homepage follows the Foundry Homepage Playbook in the Ferramenta repository
(`docs/foundry-homepage-playbook.md`). Only `/` is dark. This section replaces the
responsive photo edition below wherever the two differ.

- **Compare engines (`/compare`)**: dedicated paper explainer
  page comparing when to reach for Ferrisma vs. Sharp (libvips), `@napi-rs/image`,
  a DIY Rust stack (`image` + `fast_image_resize`), and ImageMagick 7 (`magick-wasm`),
  with interleaved 5-engine cross-platform batch benchmarks backed by a committed
  record in `docs/benchmarks/` and a 5-way `MonoComparisonTable`. Linked from
  the homepage race chapter and the Guide navigation.
- **0.4.0 updates**: `PORTS` reflects the published `ferrisma-lib*` crates while
  keeping the 4 translated-port structure intact; the homepage layer stack names
  PNG, JPEG output, and the 0.4.0 pipeline ops; `/quality-calibration` includes
  the committed `ferrisma-jpeg-enc` SSIMULACRA 2 calibration (`2026-12-22`).

The order: opening, one recipe with its files, capability cards, the race against
Sharp and libvips, the four layers, the workbench, reports and memory, the ports'
checks, installation, and the light closing band with the codec authors.

- The headline claims Rust down to the codecs, which the repository enforces. The
  race stays out of the opening because its machine was busy.
- The race shows all four independent large photographs of the record. Its three
  dialogs hold every figure, the differences between the tools, and the Rust ports
  against their C and C++ originals, including the slower results.
- The linear-light chart is a real CLI output. The gamma-encoded picture beside it
  is arithmetic from our own script and is labeled so.
- The full-width landscape between the layers and the workbench is one of the
  recipe's files. It separates two heavy panels.
- Every aside about a port links the record that proves it.
- Site CSS holds only the specimens (`fx-`).

# The responsive photo edition

The opening, masking frame and loupe come from Ferramenta's photography package.
The contact sheet, square crops and comparison use real outputs from the
[standalone crate consumer](recipe/README.md). The source is a generated
landscape. Keep illustrative photography separate from codec evidence.
The page switches between saved runs. No encoder or image upload runs in
the browser. The format switch changes the preview only.

Keep the recipe pin in sync with the preview shown in the header. Check both
runs, every image link, focus changes and keyboard control of the comparison
when replacing assets. Reuse the kit's MonoImageCompare for aligned images.
The technical pages retain the earlier diagrams.

Chapters follow the magazine rules of Ferramenta ADR 0013 (amendment
2026-12-17): labels without numbers, a one-sentence bridge from the chapter
before, paper with the pale steel plate only for the art direction and
installation chapters, and chapters without a photograph alternating sides.
The page never inverts. The bridges restate only what the page already shows.
Layout, heading sizes and spacing belong to the package; add site CSS only for
Ferrisma's own specimens.

The opening is the 21:9 banner from the photography package, with the
headline on its dark left side. Below it, four figures each lead to the
chapter that shows them: the files of the first recipe run
(`app/recipe-runs.json`), the quality levels, the codec ports and the three
outcomes of ADR-0042 (`app/ferrisma.ts`). Every figure is computed from those
modules, so it changes with them; add one only if a chapter on the page proves
it. The install commands lie on the cast iron bench, the header's "Get
started" leads to them, and a closing line in the product's words leads into
the guide.

Each chapter lead has two short paragraphs: first a situation the reader
recognizes, then what Ferrisma does about it, how, and where it stops. Every
statement in them traces to the README, the guides, ADR-0045 or the recipe
source; keep it that way when the facts change.

# Homepage design notes · original edition

The first complete version of an overview page for Ferrisma, on the
Ferramenta family's page system. It is a version for the owner to react to,
not a final one. This note covers the arc, what each drawing is for, the copy
decisions, what is provisional, and the open questions.

## The design system: Monografie, not the 2.x landing kit

The brief for this page named the family's 2.x landing kit (`ProjectHero`,
`Plate`, steel, oak and rust, `tokens.css` … `chrome.css`). That kit is gone:
ferramenta-family 3.0 removed it, ADR-0012 in the Ferramenta repository makes
Monografie the one page system for every engine homepage and its
documentation, and the package this site already pins
(`70d696962356af5a100c970f0f4b0187fdafcccf`) carries only Monografie. The page
is therefore built on Monografie, as the kit's sample engine page shows it:
the instrument as the opening plate, one reading column, margin notes, wide
specimens on light sheets, oxide as the one accent, rust only on the primary
action. The lockfile and the pin are unchanged.

## The arc

1. **Opening.** The instrument, then what Ferrisma is and does in plain
   words: it reads four formats, turns, crops and resizes in linear light, and
   writes three; its codecs are translations of the originals. Who it is for.
   The facts row names inputs, outputs, the standard (bit for bit) and the
   status (experimental, no release).
2. **The pipeline** — *One pass from file to file.* How one image travels,
   with the report beside the file. Four short terms: depth follows the input,
   the memory budget, panics as errors, parallel and batch work.
3. **The ports** — *Four codecs, translated from the originals.* The lineage
   in ADR-0004's register: honor the originals, state that each port is a
   translation at a pinned version, give the why (memory safety, one
   toolchain, no C compiler). Then the anatomy drawing, and the plain truth on
   assembly (the rule, the scalar fallback, and that no inline assembly sites
   remain—the six Brotli sites originally noted here were replaced on
   2026-11-16; see ADR-0044).
4. **The gate** — *The same bytes as the original, or it is not done.* What
   bit-identical means and how it is proven, the gate drawing, and where each
   port stands, dated, with the honest sentence that no port meets the whole
   gate on both targets yet.
5. **Refuse or report** — *Nothing disappears quietly.* The three outcomes,
   the decision drawing, and the rule that formats behave alike.
6. **Speed** — *Measured against the originals, gaps included.* A table of
   port time against the original's SIMD build, one thread, with the two far
   gaps kept in and the AVIF/dav1d gap said in words.
7. **Status** — *Experimental, and plain about it.* What works today, what is
   not there yet, the first command, what comes next.
8. Colophon (the family, licenses, the instrument) and the closing: *Build it.
   Check it. Tell us what breaks.*

The order moves from what it does (pipeline), to what it is made of (ports),
to why you can trust it (gate, refuse or report), to what it costs (speed),
to what you can do today (status). The gate is the story; it sits in the
middle, where the first two sections have earned the reader's attention.

## The drawings

All four are inline SVG components in `app/drawings/`, drawn from data, in
two layouts each: a wide one (from 1000px) and a narrow one, so labels stay
13–17px instead of shrinking with the viewBox. Every color is a `--mono-`
token (`drawings.css`); oxide marks the one element each drawing is about.
Nothing moves. No drawing shows a figure that is not in a committed record,
and none draws the family's members.

- **The pipeline in cross-section** (`Pipeline.tsx`). Five files enter one
  channel; five stations (decode, linear light, geometry, quantize, encode)
  under one memory-budget bracket; the image and the report (oxide) leave
  side by side. It shows what text cannot: that the route is the same for
  every format and that the report is a product of the run, not a log.
- **The anatomy** (`Anatomy.tsx`). Your code, the engine (no unsafe code)
  with its kernels, the safe bridges, the four ports with what each
  translates, the shared SharpYUV core, the originals standing outside as
  references only, and a dashed box of what is absent by design (a C compiler
  in the build, assembly kernels, the originals' code in a package).
- **The quality gate** (`Gate.tsx`). One input into both sides, per target,
  build kind against build kind (scalar/scalar, NEON/NEON, AVX2/AVX2), each
  pair meeting in an oxide ring. Under it, the comparison rules and "no speed
  gate".
- **Refuse or report** (`RefuseOrReport.tsx`). Two questions, three outcomes,
  the report outcome in oxide, and "There is no fourth outcome."

The speed comparison is a table, not a drawing: the figures carry the
argument, and a table keeps them exact and accessible.

## Copy decisions

- Say what it is first: the h1 names the job ("Read, crop, resize and write
  images in Rust"); the italic second line names the difference ("on codecs
  translated from the originals, and held to them bit for bit").
- The originals are named in prose (libjpeg-turbo, libwebp, libjxl, libavif
  with libaom); today's crate names appear nowhere in the copy. All port facts,
  including the planned package names, live in `app/ferrisma.ts`.
- "Held to them bit for bit" describes the standard, not a finished result;
  the gate section says plainly that no port meets the whole gate yet.
- Figures appear only in the speed table and come from two committed records,
  named and linked with their dates. The AVIF decode gap against libavif with
  dav1d is said in words only: its factor is in `docs/status.md` and the ADRs,
  but not in a record under `docs/benchmarks/`.
- The brief's "roughly 1.0 to 1.3 times in most cells" is not what the record
  says; the page says "between one and one and a half times" for most
  operations, which the table supports, and names the two far gaps.
- No social proof, no superlatives, no "fast". The family register: honor the
  original, state the succession, give the why.

## Shared shell and identity

`MonoArdoLayout` supplies the document and Ferrisma's icons. `MonoArdoSite`
supplies the header, footer, search, and documentation layout. The homepage
and the two illustrated explainers keep their full-width layout. The guide
and codec pages pass their sections to the shared sidebar. The opening's
plate uses the shared `ferra-instrument` asset and retains the homepage's
chapter navigation. The registry supplies Ferrisma's name, repository, and
release shown in the header.

## What is provisional

- **Figures that will move.** The speed table is a snapshot of the records of
  November 13 and 14, 2026; the JPEG XL rows predate the encoder's SIMD work;
  there is no x86-64 JPEG XL decode figure in a record yet, and the JPEG XL
  lossy encode row predates the encoder's SIMD default of November 16.
- **The gate state** is generated at build time from the table "Where each
  port stands (date)" in `docs/quality-gate.md` (its column "In short"),
  by `scripts/gate-state.ts`; the build fails if the table is missing or
  changes shape. Update the guide, and the homepage follows.
- **Crate names** of the ports will change (`plannedCrate` in
  `app/ferrisma.ts`).
- The ferrisma.dev domain has served this site since 2026-11-20 (before that it
  answered with a GitHub Pages page that was not ours, #251). The Homepage
  workflow deploys `main` to GitHub Pages; the custom domain is set in the
  repository's Pages settings.

## Two guide pages added

`docs/quality-gate.md` and `docs/supported-matrix.md` are now synchronized
into the guide (`/guide/quality-gate`, `/guide/supported-matrix`), so the
homepage can link its central claims to pages on the site. `sync-docs.ts`
now rewrites a GitHub-style anchor into a guide page to the anchor Ardo
renders (`#…-v10` becomes `#…-v1-0`); a test covers it.

## Open questions for the owner

1. **The headline.** "Read, crop, resize and write images in Rust" is plain
   and says the job; the gate lives in the second line. Should the gate lead
   instead ("Image codecs that are the originals, in Rust")?
2. **How loud the experimental status is.** Today: the header tag, the last
   fact in the opening, and a whole status section. Enough, or a short notice
   above the fold?
3. **Which figures to show.** All ten rows, or only the decoders and the
   lossless paths, with the encoder gaps in words? Should the AVIF/dav1d
   factor get a record under `docs/benchmarks/` so the page can print it?
4. **The gate state per port.** Keep a dated table on the homepage, or link
   to the quality gate guide only, so the homepage cannot go stale?
5. **The six inline assembly sites (closed 2026-11-16).** The initial draft
   named them; all six Brotli sites were replaced with plain Rust on
   2026-11-16 (ADR-0044), so `/how-it-is-built` now states that no inline
   assembly remains and `cargo xtask assembly` guards against regressions.

## Decisions of round two (2026-11-16)

The owner approved the direction. Working answers to the questions above:
the headline stays; "experimental" stays as prominent as it is until a 0.x
exists; the speed table shows every operation, gaps included, and no dav1d
comparison until its kernels are complete on both targets; the dated
per-port gate state stays, with the link to the guide; the sentence about the
remaining assembly stays as long as it is true (resolved later on 2026-11-16
when the six sites became zero).

## Round three (2026-11-16)

- **How one port is made** (`/how-a-port-is-made`, `app/routes/how-a-port-is-made.tsx`):
  one page and one drawing (`PortMaking.tsx`, two lanes, the original above
  and the port below, six steps), with the JPEG XL decoder as the worked
  example. Every statement comes from libjxl-rs's `upstream.json`,
  `PROVENANCE.md`, ADR 0001 and ADR 0004, and the quality gate guide. It is
  linked from the ports section and the guide navigation. Who does the
  translating (people, tools, agents) is not documented in the repository,
  so the page does not say.
- **Gate state from data**: see "What is provisional" above.

## Round six (2026-11-17): the new speed record

The speed summary on the homepage and the full table on `/how-it-is-built`
now come from `docs/benchmarks/v1.0-three-column-2026-11-17.md` (run
43978421716, `main` at `f4be1596`): column (b) 0.91 to 1.63 over 104 cells,
91 at or below 1.35; the slowest WebP lossy encode on x86-64 and JPEG XL
lossless decode on Linux ARM64. The dav1d context columns stay in the record
only.

## Round five (2026-11-17): the headline

The owner chose candidate B: "One image pipeline for Rust, every codec
included", second line "JPEG, WebP, JPEG XL and AVIF through one API, built
by Cargo alone". It is in the page title, the meta description and the site
description in `ardo.config.ts`, which Ardo also writes into `llms.txt`. The
site has no Open Graph tags. The lead no longer repeats the formats and "one
API": it says what the headline does not (crop and resize, the sharp
comparison, no C library underneath, the originals' pictures), and the first
section's standfirst starts from the outputs.

## Round four (2026-11-16): the benefit first

Owner feedback: the port is a good technical story but belongs on a sub-page;
the homepage leads with what a user gets. The homepage now follows his order:

1. **Opening.** "Image processing for Rust, written in Rust", second line
   "down to the codecs, with the originals' pictures". The lead names the
   job and compares with sharp only in what is true of both (one interface for
   reading, resizing and writing the web's formats); it says there is no C
   library underneath, and the status block says there is no Node.js binding.
2. **One pipeline for every format** (`#use`): the thumbnail call from
   `examples/thumbnail.rs` (verbatim minus argument parsing; CI compiles every
   example with `--all-targets --all-features`), the CLI line from
   `docs/getting-started.md`, then the pipeline drawing.
3. **All Rust, one build** (`#rust`) with a new drawing (`OneBuild.tsx`):
   binding the C and C++ originals (compilers, CMake, NASM) beside Ferrisma
   (Cargo). The supported matrix lists the
   [native targets](../docs/supported-matrix.md#native-targets).
4. **Memory safety where the files come in** (`#safety`): exactly what
   `docs/unsafe-review.md` backs, including that the JPEG XL and AVIF ports
   still carry much unsafe code behind documented bridges. No claim that the
   stack is memory-safe; no statistics.
5. **The same pictures as the originals** (`#originals`): the port work as a
   benefit, three sentences and links.
6. **You know what happened to every image** (`#report`): four terms.
7. **The cost: close to the originals' speed** (`#speed`): the range of the
   committed record and the named outliers, with a link to the full table.
   The owner's "10 to 20 percent" is an expectation, not a measurement, and is
   not printed.
8. Status, colophon, closing.

The depth moved to `/how-it-is-built` (the anatomy with the originals, the
gate drawing and per-port state, refuse or report, the full speed table) and
`/how-a-port-is-made`. The header's "Quality gate" link became "How it is
built"; the guide navigation lists both pages.

Headline candidates considered:
- "Image processing for Rust, written in Rust" / "down to the codecs, with the
  originals' pictures" (built).
- "One image pipeline for Rust, every codec included" / "JPEG, WebP, JPEG XL
  and AVIF through one API, built by Cargo alone".
- "Read, resize and write images in pure Rust" / "the originals' codecs,
  translated and held to them bit for bit".
